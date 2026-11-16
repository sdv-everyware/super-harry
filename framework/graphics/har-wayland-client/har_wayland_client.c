/*
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *      http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

#define LOG_TAG "har_wayland_client"
/* memfd_create: bionic declares it always; mkostemp (host builds, for tests) needs it in glibc. */
#define _GNU_SOURCE 1

#include "har_wayland_client.h"

#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <log/log.h>
#include <poll.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>
#include <wayland-client.h>

#include "har-zone-client-protocol.h"
#include "linux-dmabuf-unstable-v1-client-protocol.h"
#include "linux-explicit-synchronization-unstable-v1-client-protocol.h"

/* Protocol versions this shim understands. Bound as min(ours, server's). */
#define COMPOSITOR_VERSION 4u /* wl_surface.damage_buffer */
#define DMABUF_VERSION 3u     /* modifier events, create_immed */
#define SEAT_VERSION 5u       /* wl_touch.release; shape/orientation (v6) not needed */
#define SYNC_VERSION 2u
#define HAR_ZONE_VERSION 1u

struct hwc_format {
    uint32_t fourcc;
    uint64_t modifier;
};

struct hwc_connection {
    struct wl_display* display;
    struct wl_registry* registry;
    struct wl_compositor* compositor;
    struct zwp_linux_dmabuf_v1* dmabuf;
    struct zwp_linux_explicit_synchronization_v1* sync;
    struct har_zone_manager* zone_manager;
    struct wl_shm* shm;
    uint32_t compositor_version;
    struct hwc_format* formats;
    uint32_t n_formats;
    uint32_t cap_formats;
    uint32_t* shm_formats; /* as DRM fourcc */
    uint32_t n_shm_formats;
    uint32_t cap_shm_formats;
    /* Input: wl_seat and wl_touch live on their own queue, read by input_thread, so
     * a touch arrives while the renderer is idle (the default queue is only read
     * in swap and configure waits). */
    struct wl_event_queue* input_queue;
    struct wl_seat* seat;
    struct wl_touch* touch;
    pthread_t input_thread;
    int input_started;
    atomic_int input_stop;
    hwc_touch_cb touch_cb;
    void* touch_user;
    /* Last position per finger: wl_touch.up carries none. */
    double touch_x[HWC_MAX_TOUCH_POINTS];
    double touch_y[HWC_MAX_TOUCH_POINTS];
};

struct hwc_zone {
    hwc_connection* conn;
    struct wl_surface* surface;
    struct har_zone* zone;
    struct zwp_linux_surface_synchronization_v1* sync;
    struct wl_callback* frame;
    int frame_pending;
    uint32_t cfg_width;
    uint32_t cfg_height;
    int cfg_new;
    int visible;
};

struct hwc_buffer {
    hwc_connection* conn;
    struct wl_buffer* buffer;
    struct zwp_linux_buffer_release_v1* release;
    int busy;
    int release_fence;
    /* wl_shm buffers only. */
    struct wl_shm_pool* pool;
    void* shm_data;
    size_t shm_size;
    int shm_fd;
};

/* wl_shm names ARGB8888 and XRGB8888 0 and 1; every other format is its DRM fourcc. */
#define DRM_FOURCC_ARGB8888 0x34325241u
#define DRM_FOURCC_XRGB8888 0x34325258u

static uint32_t fourcc_to_shm(uint32_t fourcc) {
    if (fourcc == DRM_FOURCC_ARGB8888) return WL_SHM_FORMAT_ARGB8888;
    if (fourcc == DRM_FOURCC_XRGB8888) return WL_SHM_FORMAT_XRGB8888;
    return fourcc;
}

static uint32_t shm_to_fourcc(uint32_t shm) {
    if (shm == WL_SHM_FORMAT_ARGB8888) return DRM_FOURCC_ARGB8888;
    if (shm == WL_SHM_FORMAT_XRGB8888) return DRM_FOURCC_XRGB8888;
    return shm;
}

/* ---- connection ------------------------------------------------------- */

static void add_format(hwc_connection* conn, uint32_t fourcc, uint64_t modifier) {
    for (uint32_t i = 0; i < conn->n_formats; i++) {
        if (conn->formats[i].fourcc == fourcc && conn->formats[i].modifier == modifier) {
            return;
        }
    }
    if (conn->n_formats == conn->cap_formats) {
        uint32_t cap = conn->cap_formats ? conn->cap_formats * 2 : 32;
        struct hwc_format* grown = realloc(conn->formats, cap * sizeof(*grown));
        if (!grown) {
            ALOGE("out of memory growing the format list");
            return;
        }
        conn->formats = grown;
        conn->cap_formats = cap;
    }
    conn->formats[conn->n_formats].fourcc = fourcc;
    conn->formats[conn->n_formats].modifier = modifier;
    conn->n_formats++;
}

static void dmabuf_format(void* data, struct zwp_linux_dmabuf_v1* dmabuf, uint32_t format) {
    (void)dmabuf;
    /* v1/v2 servers list formats without modifiers. */
    add_format(data, format, HWC_MODIFIER_INVALID);
}

static void dmabuf_modifier(void* data, struct zwp_linux_dmabuf_v1* dmabuf, uint32_t format,
                            uint32_t modifier_hi, uint32_t modifier_lo) {
    (void)dmabuf;
    add_format(data, format, ((uint64_t)modifier_hi << 32) | modifier_lo);
}

static const struct zwp_linux_dmabuf_v1_listener dmabuf_listener = {
    .format = dmabuf_format,
    .modifier = dmabuf_modifier,
};

static void shm_format(void* data, struct wl_shm* shm, uint32_t format) {
    (void)shm;
    hwc_connection* conn = data;
    uint32_t fourcc = shm_to_fourcc(format);
    for (uint32_t i = 0; i < conn->n_shm_formats; i++) {
        if (conn->shm_formats[i] == fourcc) {
            return;
        }
    }
    if (conn->n_shm_formats == conn->cap_shm_formats) {
        uint32_t cap = conn->cap_shm_formats ? conn->cap_shm_formats * 2 : 16;
        uint32_t* grown = realloc(conn->shm_formats, cap * sizeof(*grown));
        if (!grown) {
            return;
        }
        conn->shm_formats = grown;
        conn->cap_shm_formats = cap;
    }
    conn->shm_formats[conn->n_shm_formats++] = fourcc;
}

static const struct wl_shm_listener shm_listener = {
    .format = shm_format,
};

static uint32_t min_u32(uint32_t a, uint32_t b) {
    return a < b ? a : b;
}

/* ---- touch input (runs on input_thread) --------------------------------- */

static void touch_emit(hwc_connection* conn, uint32_t phase, int32_t id) {
    if (conn->touch_cb == NULL || id < 0 || id >= HWC_MAX_TOUCH_POINTS) {
        return;
    }
    conn->touch_cb(conn->touch_user, phase, id, conn->touch_x[id], conn->touch_y[id]);
}

static void touch_down(void* data, struct wl_touch* touch, uint32_t serial, uint32_t time,
                       struct wl_surface* surface, int32_t id, wl_fixed_t x, wl_fixed_t y) {
    (void)touch;
    (void)serial;
    (void)time;
    (void)surface; /* one zone surface per connection */
    hwc_connection* conn = data;
    if (id < 0 || id >= HWC_MAX_TOUCH_POINTS) {
        return;
    }
    conn->touch_x[id] = wl_fixed_to_double(x);
    conn->touch_y[id] = wl_fixed_to_double(y);
    touch_emit(conn, HWC_TOUCH_DOWN, id);
}

static void touch_up(void* data, struct wl_touch* touch, uint32_t serial, uint32_t time,
                     int32_t id) {
    (void)touch;
    (void)serial;
    (void)time;
    touch_emit(data, HWC_TOUCH_UP, id);
}

static void touch_motion(void* data, struct wl_touch* touch, uint32_t time, int32_t id,
                         wl_fixed_t x, wl_fixed_t y) {
    (void)touch;
    (void)time;
    hwc_connection* conn = data;
    if (id < 0 || id >= HWC_MAX_TOUCH_POINTS) {
        return;
    }
    conn->touch_x[id] = wl_fixed_to_double(x);
    conn->touch_y[id] = wl_fixed_to_double(y);
    touch_emit(conn, HWC_TOUCH_MOTION, id);
}

static void touch_frame(void* data, struct wl_touch* touch) {
    (void)data;
    (void)touch;
}

static void touch_cancel(void* data, struct wl_touch* touch) {
    (void)touch;
    hwc_connection* conn = data;
    for (int32_t id = 0; id < HWC_MAX_TOUCH_POINTS; id++) {
        touch_emit(conn, HWC_TOUCH_CANCEL, id);
    }
}

static void touch_shape(void* data, struct wl_touch* touch, int32_t id, wl_fixed_t major,
                        wl_fixed_t minor) {
    (void)data;
    (void)touch;
    (void)id;
    (void)major;
    (void)minor;
}

static void touch_orientation(void* data, struct wl_touch* touch, int32_t id,
                              wl_fixed_t orientation) {
    (void)data;
    (void)touch;
    (void)id;
    (void)orientation;
}

static const struct wl_touch_listener touch_listener = {
    .down = touch_down,
    .up = touch_up,
    .motion = touch_motion,
    .frame = touch_frame,
    .cancel = touch_cancel,
    .shape = touch_shape,
    .orientation = touch_orientation,
};

static void seat_capabilities(void* data, struct wl_seat* seat, uint32_t caps) {
    hwc_connection* conn = data;
    if ((caps & WL_SEAT_CAPABILITY_TOUCH) && conn->touch == NULL) {
        /* Created from the seat: on the input queue as well. */
        conn->touch = wl_seat_get_touch(seat);
        wl_touch_add_listener(conn->touch, &touch_listener, conn);
    }
}

static void seat_name(void* data, struct wl_seat* seat, const char* name) {
    (void)data;
    (void)seat;
    (void)name;
}

static const struct wl_seat_listener seat_listener = {
    .capabilities = seat_capabilities,
    .name = seat_name,
};

/* Reads the socket for the input queue only; libwayland's prepare_read/read_events
 * protocol lets it run next to the renderer thread's reads of the default queue. */
static void* input_thread_main(void* arg) {
    hwc_connection* conn = arg;
    struct wl_display* d = conn->display;
    struct pollfd pfd = {.fd = wl_display_get_fd(d), .events = POLLIN};
    while (!atomic_load(&conn->input_stop)) {
        while (wl_display_prepare_read_queue(d, conn->input_queue) != 0) {
            if (wl_display_dispatch_queue_pending(d, conn->input_queue) < 0) {
                ALOGE("input: dispatch failed: %s", strerror(errno));
                return NULL;
            }
        }
        wl_display_flush(d);
        /* Short timeout: the stop flag is checked between polls. */
        int rc = poll(&pfd, 1, 100);
        if (rc > 0 && (pfd.revents & POLLIN)) {
            if (wl_display_read_events(d) < 0) {
                ALOGE("input: read failed: %s", strerror(errno));
                return NULL;
            }
        } else {
            wl_display_cancel_read(d);
            if (rc < 0 && errno != EINTR) {
                ALOGE("input: poll failed: %s", strerror(errno));
                return NULL;
            }
            /* A closed socket polls ready at once, for ever, without data to read. */
            if (rc > 0 && (pfd.revents & (POLLERR | POLLHUP | POLLNVAL))) {
                ALOGE("input: the connection to the master is closed");
                return NULL;
            }
        }
        if (wl_display_dispatch_queue_pending(d, conn->input_queue) < 0) {
            ALOGE("input: dispatch failed: %s", strerror(errno));
            return NULL;
        }
    }
    return NULL;
}

int hwc_input_start(hwc_connection* conn, hwc_touch_cb cb, void* user) {
    if (conn == NULL || cb == NULL) {
        return -EINVAL;
    }
    if (conn->seat == NULL) {
        return -ENOTSUP;
    }
    if (conn->input_started) {
        return -EALREADY;
    }
    conn->touch_cb = cb;
    conn->touch_user = user;
    atomic_store(&conn->input_stop, 0);
    int err = pthread_create(&conn->input_thread, NULL, input_thread_main, conn);
    if (err != 0) {
        ALOGE("input: pthread_create failed: %s", strerror(err));
        return -err;
    }
    conn->input_started = 1;
    ALOGI("input: touch from the master's wl_seat");
    return 0;
}

static void registry_global(void* data, struct wl_registry* registry, uint32_t name,
                            const char* interface, uint32_t version) {
    hwc_connection* conn = data;
    if (strcmp(interface, wl_seat_interface.name) == 0 && conn->seat == NULL) {
        conn->seat = wl_registry_bind(registry, name, &wl_seat_interface,
                                      min_u32(version, SEAT_VERSION));
        /* Before any dispatch: the seat's events (and its wl_touch's) go to the
         * input queue, never to the renderer's. */
        wl_proxy_set_queue((struct wl_proxy*)conn->seat, conn->input_queue);
        wl_seat_add_listener(conn->seat, &seat_listener, conn);
    } else if (strcmp(interface, wl_compositor_interface.name) == 0) {
        conn->compositor_version = min_u32(version, COMPOSITOR_VERSION);
        conn->compositor =
            wl_registry_bind(registry, name, &wl_compositor_interface, conn->compositor_version);
    } else if (strcmp(interface, zwp_linux_dmabuf_v1_interface.name) == 0) {
        conn->dmabuf = wl_registry_bind(registry, name, &zwp_linux_dmabuf_v1_interface,
                                        min_u32(version, DMABUF_VERSION));
        zwp_linux_dmabuf_v1_add_listener(conn->dmabuf, &dmabuf_listener, conn);
    } else if (strcmp(interface, zwp_linux_explicit_synchronization_v1_interface.name) == 0) {
        conn->sync = wl_registry_bind(registry, name,
                                      &zwp_linux_explicit_synchronization_v1_interface,
                                      min_u32(version, SYNC_VERSION));
    } else if (strcmp(interface, har_zone_manager_interface.name) == 0) {
        conn->zone_manager = wl_registry_bind(registry, name, &har_zone_manager_interface,
                                              min_u32(version, HAR_ZONE_VERSION));
    } else if (strcmp(interface, wl_shm_interface.name) == 0) {
        conn->shm = wl_registry_bind(registry, name, &wl_shm_interface, 1);
        wl_shm_add_listener(conn->shm, &shm_listener, conn);
    }
}

static void registry_global_remove(void* data, struct wl_registry* registry, uint32_t name) {
    (void)data;
    (void)registry;
    (void)name;
    /* Globals of a HAR master do not go away while it lives. */
}

static const struct wl_registry_listener registry_listener = {
    .global = registry_global,
    .global_remove = registry_global_remove,
};

hwc_connection* hwc_connect(const char* name) {
    hwc_connection* conn = calloc(1, sizeof(*conn));
    if (!conn) {
        return NULL;
    }
    conn->display = wl_display_connect(name);
    if (!conn->display) {
        ALOGE("wl_display_connect(%s) failed: %s", name ? name : "$WAYLAND_DISPLAY",
              strerror(errno));
        free(conn);
        return NULL;
    }
    conn->input_queue = wl_display_create_queue(conn->display);
    if (!conn->input_queue) {
        ALOGE("wl_display_create_queue failed");
        wl_display_disconnect(conn->display);
        free(conn);
        return NULL;
    }
    conn->registry = wl_display_get_registry(conn->display);
    wl_registry_add_listener(conn->registry, &registry_listener, conn);
    /* First roundtrip: globals. Second: the format list the dmabuf bind triggered. */
    if (wl_display_roundtrip(conn->display) < 0 || wl_display_roundtrip(conn->display) < 0) {
        ALOGE("initial roundtrip failed: %s", strerror(errno));
        hwc_disconnect(conn);
        return NULL;
    }
    if (!conn->compositor || !conn->dmabuf || !conn->zone_manager) {
        ALOGE("server lacks required globals: compositor=%d dmabuf=%d har_zone=%d",
              conn->compositor != NULL, conn->dmabuf != NULL, conn->zone_manager != NULL);
        hwc_disconnect(conn);
        return NULL;
    }
    ALOGI("connected: %u dmabuf formats, %u shm formats, explicit sync %s", conn->n_formats,
          conn->n_shm_formats, conn->sync ? "yes" : "no");
    return conn;
}

void hwc_disconnect(hwc_connection* conn) {
    if (!conn) {
        return;
    }
    if (conn->input_started) {
        atomic_store(&conn->input_stop, 1);
        pthread_join(conn->input_thread, NULL);
        conn->input_started = 0;
    }
    if (conn->touch) {
        wl_touch_destroy(conn->touch);
    }
    if (conn->seat) {
        wl_seat_destroy(conn->seat);
    }
    if (conn->zone_manager) {
        har_zone_manager_destroy(conn->zone_manager);
    }
    if (conn->sync) {
        zwp_linux_explicit_synchronization_v1_destroy(conn->sync);
    }
    if (conn->dmabuf) {
        zwp_linux_dmabuf_v1_destroy(conn->dmabuf);
    }
    if (conn->shm) {
        wl_shm_destroy(conn->shm);
    }
    free(conn->shm_formats);
    if (conn->compositor) {
        wl_compositor_destroy(conn->compositor);
    }
    if (conn->registry) {
        wl_registry_destroy(conn->registry);
    }
    if (conn->input_queue) {
        wl_event_queue_destroy(conn->input_queue);
    }
    if (conn->display) {
        wl_display_flush(conn->display);
        wl_display_disconnect(conn->display);
    }
    free(conn->formats);
    free(conn);
}

uint32_t hwc_capabilities(const hwc_connection* conn) {
    uint32_t caps = 0;
    if (conn->dmabuf) caps |= HWC_CAP_DMABUF;
    if (conn->sync) caps |= HWC_CAP_EXPLICIT_SYNC;
    if (conn->zone_manager) caps |= HWC_CAP_HAR_ZONE;
    if (conn->shm) caps |= HWC_CAP_SHM;
    return caps;
}

int hwc_shm_supports(const hwc_connection* conn, uint32_t fourcc) {
    for (uint32_t i = 0; i < conn->n_shm_formats; i++) {
        if (conn->shm_formats[i] == fourcc) {
            return 1;
        }
    }
    return 0;
}

int hwc_get_fd(const hwc_connection* conn) {
    return wl_display_get_fd(conn->display);
}

uint32_t hwc_modifiers_for_format(const hwc_connection* conn, uint32_t fourcc, uint64_t* out,
                                  uint32_t max) {
    uint32_t n = 0;
    for (uint32_t i = 0; i < conn->n_formats; i++) {
        if (conn->formats[i].fourcc != fourcc) {
            continue;
        }
        if (n < max) {
            out[n] = conn->formats[i].modifier;
        }
        n++;
    }
    return n;
}

/* ---- zone ------------------------------------------------------------- */

static void zone_configure(void* data, struct har_zone* zone, int32_t width, int32_t height) {
    (void)zone;
    hwc_zone* z = data;
    if (width <= 0 || height <= 0) {
        ALOGW("ignoring configure %dx%d", width, height);
        return;
    }
    z->cfg_width = (uint32_t)width;
    z->cfg_height = (uint32_t)height;
    z->cfg_new = 1;
}

static void zone_visible(void* data, struct har_zone* zone, uint32_t state) {
    (void)zone;
    hwc_zone* z = data;
    z->visible = state ? 1 : 0;
}

static const struct har_zone_listener zone_listener = {
    .configure = zone_configure,
    .visible = zone_visible,
};

static void frame_done(void* data, struct wl_callback* callback, uint32_t time) {
    (void)time;
    hwc_zone* z = data;
    /* A newer present may have replaced the callback; only clear for the current one. */
    if (z->frame == callback) {
        z->frame = NULL;
        z->frame_pending = 0;
    }
    wl_callback_destroy(callback);
}

static const struct wl_callback_listener frame_listener = {
    .done = frame_done,
};

hwc_zone* hwc_zone_create(hwc_connection* conn, const char* tag, uint32_t width,
                          uint32_t height) {
    if (!tag || !*tag) {
        ALOGE("zone tag must not be empty");
        return NULL;
    }
    hwc_zone* z = calloc(1, sizeof(*z));
    if (!z) {
        return NULL;
    }
    z->conn = conn;
    z->visible = -1;
    z->cfg_width = width;
    z->cfg_height = height;
    z->surface = wl_compositor_create_surface(conn->compositor);
    if (!z->surface) {
        ALOGE("wl_compositor_create_surface failed");
        free(z);
        return NULL;
    }
    z->zone = har_zone_manager_bind(conn->zone_manager, z->surface, tag);
    har_zone_add_listener(z->zone, &zone_listener, z);
    if (conn->sync) {
        z->sync = zwp_linux_explicit_synchronization_v1_get_synchronization(conn->sync,
                                                                             z->surface);
    }
    /* Let the master answer with configure before the first buffer is sized. */
    if (wl_display_roundtrip(conn->display) < 0) {
        ALOGE("roundtrip after bind failed: %s", strerror(errno));
        hwc_zone_destroy(z);
        return NULL;
    }
    ALOGI("zone %s bound, configured %ux%u, visible %d", tag, z->cfg_width, z->cfg_height,
          z->visible);
    return z;
}

void hwc_zone_destroy(hwc_zone* zone) {
    if (!zone) {
        return;
    }
    if (zone->frame) {
        wl_callback_destroy(zone->frame);
    }
    if (zone->sync) {
        zwp_linux_surface_synchronization_v1_destroy(zone->sync);
    }
    if (zone->zone) {
        har_zone_destroy(zone->zone);
    }
    if (zone->surface) {
        wl_surface_destroy(zone->surface);
    }
    wl_display_flush(zone->conn->display);
    free(zone);
}

int hwc_zone_take_configure(hwc_zone* zone, uint32_t* width, uint32_t* height) {
    if (!zone->cfg_new) {
        return 0;
    }
    zone->cfg_new = 0;
    *width = zone->cfg_width;
    *height = zone->cfg_height;
    return 1;
}

int hwc_zone_visible(const hwc_zone* zone) {
    return zone->visible;
}

int hwc_zone_frame_pending(const hwc_zone* zone) {
    return zone->frame_pending;
}

/* ---- buffer ----------------------------------------------------------- */

static void buffer_release(void* data, struct wl_buffer* buffer) {
    (void)buffer;
    hwc_buffer* b = data;
    b->busy = 0;
}

static const struct wl_buffer_listener buffer_listener = {
    .release = buffer_release,
};

static void set_release_fence(hwc_buffer* b, int fd) {
    if (b->release_fence >= 0) {
        close(b->release_fence);
    }
    b->release_fence = fd;
}

static void fenced_release(void* data, struct zwp_linux_buffer_release_v1* release, int32_t fence) {
    hwc_buffer* b = data;
    set_release_fence(b, fence);
    b->busy = 0;
    if (b->release == release) {
        b->release = NULL;
    }
    zwp_linux_buffer_release_v1_destroy(release);
}

static void immediate_release(void* data, struct zwp_linux_buffer_release_v1* release) {
    hwc_buffer* b = data;
    set_release_fence(b, -1);
    b->busy = 0;
    if (b->release == release) {
        b->release = NULL;
    }
    zwp_linux_buffer_release_v1_destroy(release);
}

static const struct zwp_linux_buffer_release_v1_listener release_listener = {
    .fenced_release = fenced_release,
    .immediate_release = immediate_release,
};

hwc_buffer* hwc_buffer_create(hwc_connection* conn, int dmabuf_fd, uint32_t width,
                              uint32_t height, uint32_t fourcc, uint32_t stride,
                              uint32_t offset, uint64_t modifier) {
    hwc_buffer* b = calloc(1, sizeof(*b));
    if (!b) {
        return NULL;
    }
    b->conn = conn;
    b->release_fence = -1;

    struct zwp_linux_buffer_params_v1* params = zwp_linux_dmabuf_v1_create_params(conn->dmabuf);
    zwp_linux_buffer_params_v1_add(params, dmabuf_fd, 0, offset, stride,
                                   (uint32_t)(modifier >> 32), (uint32_t)(modifier & 0xffffffffu));
    b->buffer = zwp_linux_buffer_params_v1_create_immed(params, (int32_t)width, (int32_t)height,
                                                        fourcc, 0);
    zwp_linux_buffer_params_v1_destroy(params);
    if (!b->buffer) {
        ALOGE("create_immed failed for %ux%u fourcc 0x%08x", width, height, fourcc);
        free(b);
        return NULL;
    }
    wl_buffer_add_listener(b->buffer, &buffer_listener, b);
    /* A protocol error from create_immed arrives asynchronously; surface it now. */
    if (wl_display_roundtrip(conn->display) < 0) {
        ALOGE("server rejected the dmabuf (fourcc 0x%08x, modifier 0x%llx): %s", fourcc,
              (unsigned long long)modifier, strerror(errno));
        wl_buffer_destroy(b->buffer);
        free(b);
        return NULL;
    }
    return b;
}

hwc_buffer* hwc_shm_buffer_create(hwc_connection* conn, uint32_t width, uint32_t height,
                                  uint32_t fourcc, uint32_t stride) {
    if (!conn->shm) {
        ALOGE("server has no wl_shm");
        return NULL;
    }
    size_t size = (size_t)stride * height;
#if defined(__ANDROID__)
    int fd = memfd_create("har-zone-shm", MFD_CLOEXEC | MFD_ALLOW_SEALING);
#else
    /* Host builds are for tests, and the host's C library may predate memfd_create. */
    char path[] = "/tmp/har-zone-shm-XXXXXX";
    int fd = mkostemp(path, O_CLOEXEC);
    if (fd >= 0) {
        unlink(path);
    }
#endif
    if (fd < 0) {
        ALOGE("cannot create the shared memory of a wl_shm buffer: %s", strerror(errno));
        return NULL;
    }
    if (ftruncate(fd, (off_t)size) < 0) {
        ALOGE("ftruncate(%zu) failed: %s", size, strerror(errno));
        close(fd);
        return NULL;
    }
    void* data = mmap(NULL, size, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    if (data == MAP_FAILED) {
        ALOGE("mmap(%zu) failed: %s", size, strerror(errno));
        close(fd);
        return NULL;
    }
    hwc_buffer* b = calloc(1, sizeof(*b));
    if (!b) {
        munmap(data, size);
        close(fd);
        return NULL;
    }
    b->conn = conn;
    b->release_fence = -1;
    b->shm_fd = fd;
    b->shm_data = data;
    b->shm_size = size;
    b->pool = wl_shm_create_pool(conn->shm, fd, (int32_t)size);
    b->buffer = wl_shm_pool_create_buffer(b->pool, 0, (int32_t)width, (int32_t)height,
                                          (int32_t)stride, fourcc_to_shm(fourcc));
    if (!b->buffer) {
        ALOGE("wl_shm_pool_create_buffer failed for %ux%u", width, height);
        hwc_buffer_destroy(b);
        return NULL;
    }
    wl_buffer_add_listener(b->buffer, &buffer_listener, b);
    return b;
}

void* hwc_buffer_map(const hwc_buffer* buffer) {
    return buffer->shm_data;
}

void hwc_buffer_destroy(hwc_buffer* buffer) {
    if (!buffer) {
        return;
    }
    if (buffer->release) {
        zwp_linux_buffer_release_v1_destroy(buffer->release);
    }
    if (buffer->buffer) {
        wl_buffer_destroy(buffer->buffer);
    }
    if (buffer->pool) {
        wl_shm_pool_destroy(buffer->pool);
    }
    if (buffer->shm_data) {
        munmap(buffer->shm_data, buffer->shm_size);
        close(buffer->shm_fd);
    }
    set_release_fence(buffer, -1);
    wl_display_flush(buffer->conn->display);
    free(buffer);
}

int hwc_buffer_is_busy(const hwc_buffer* buffer) {
    return buffer->busy;
}

int hwc_buffer_take_release_fence(hwc_buffer* buffer) {
    int fd = buffer->release_fence;
    buffer->release_fence = -1;
    return fd;
}

/* ---- present ---------------------------------------------------------- */

static int connection_error(hwc_connection* conn) {
    int err = wl_display_get_error(conn->display);
    if (err) {
        ALOGE("wayland connection error: %s", strerror(err));
        return -err;
    }
    return 0;
}

/* The connection error if there is one, otherwise a generic I/O failure. */
static int connection_error_or_eio(hwc_connection* conn) {
    int err = connection_error(conn);
    return err ? err : -EIO;
}

/* CPU wait for a sync_file fence, used when the server has no explicit sync. */
static void wait_fence_cpu(int fd) {
    struct pollfd p = {.fd = fd, .events = POLLIN};
    for (;;) {
        int r = poll(&p, 1, 1000);
        if (r > 0) {
            return;
        }
        if (r == 0) {
            ALOGW("acquire fence not signaled after 1 s, still waiting");
            continue;
        }
        if (errno != EINTR) {
            ALOGE("poll on acquire fence failed: %s", strerror(errno));
            return;
        }
    }
}

int hwc_zone_present(hwc_zone* zone, hwc_buffer* buffer, int acquire_fence_fd) {
    hwc_connection* conn = zone->conn;
    if (buffer->busy) {
        if (acquire_fence_fd >= 0) {
            close(acquire_fence_fd);
        }
        return -EBUSY;
    }

    /* wl_shm buffers carry no fences: explicit sync would be a protocol error. */
    if (zone->sync && !buffer->shm_data) {
        if (acquire_fence_fd >= 0) {
            zwp_linux_surface_synchronization_v1_set_acquire_fence(zone->sync, acquire_fence_fd);
            /* libwayland duplicated it while marshalling. */
            close(acquire_fence_fd);
        }
        if (buffer->release) {
            zwp_linux_buffer_release_v1_destroy(buffer->release);
        }
        buffer->release = zwp_linux_surface_synchronization_v1_get_release(zone->sync);
        zwp_linux_buffer_release_v1_add_listener(buffer->release, &release_listener, buffer);
    } else if (acquire_fence_fd >= 0) {
        wait_fence_cpu(acquire_fence_fd);
        close(acquire_fence_fd);
    }

    if (zone->frame) {
        /* The previous frame request was never answered; drop it. */
        wl_callback_destroy(zone->frame);
    }
    zone->frame = wl_surface_frame(zone->surface);
    wl_callback_add_listener(zone->frame, &frame_listener, zone);
    zone->frame_pending = 1;

    wl_surface_attach(zone->surface, buffer->buffer, 0, 0);
    if (conn->compositor_version >= 4) {
        wl_surface_damage_buffer(zone->surface, 0, 0, INT32_MAX, INT32_MAX);
    } else {
        wl_surface_damage(zone->surface, 0, 0, INT32_MAX, INT32_MAX);
    }
    wl_surface_commit(zone->surface);
    buffer->busy = 1;

    if (wl_display_flush(conn->display) < 0 && errno != EAGAIN) {
        ALOGE("wl_display_flush failed: %s", strerror(errno));
        return -errno;
    }
    return connection_error(conn);
}

/* ---- event pump -------------------------------------------------------- */

static int pump(hwc_connection* conn, int timeout_ms) {
    struct wl_display* d = conn->display;

    /* Events read already (by the input thread, which reads the socket for every queue, or by
     * an earlier call): dispatch them and return, as wl_display_dispatch_queue does. Waiting
     * on the socket now would wait for the master's next message, although one of these may
     * be the frame.done or the release the caller waits for. */
    if (wl_display_prepare_read(d) != 0) {
        if (wl_display_dispatch_pending(d) < 0) {
            return connection_error_or_eio(conn);
        }
        if (wl_display_flush(d) < 0 && errno != EAGAIN) {
            ALOGE("wl_display_flush failed: %s", strerror(errno));
            return -errno;
        }
        return 0;
    }
    if (wl_display_flush(d) < 0 && errno != EAGAIN) {
        wl_display_cancel_read(d);
        ALOGE("wl_display_flush failed: %s", strerror(errno));
        return -errno;
    }

    struct pollfd p = {.fd = wl_display_get_fd(d), .events = POLLIN};
    int r = poll(&p, 1, timeout_ms);
    if (r < 0) {
        wl_display_cancel_read(d);
        if (errno == EINTR) {
            return 1;
        }
        ALOGE("poll on wayland fd failed: %s", strerror(errno));
        return -errno;
    }
    if (r == 0) {
        wl_display_cancel_read(d);
        return 1;
    }
    if (p.revents & (POLLERR | POLLHUP)) {
        wl_display_cancel_read(d);
        ALOGE("wayland socket closed by the server");
        return -EPIPE;
    }
    if (wl_display_read_events(d) < 0) {
        return connection_error_or_eio(conn);
    }
    if (wl_display_dispatch_pending(d) < 0) {
        return connection_error_or_eio(conn);
    }
    return 0;
}

int hwc_dispatch_pending(hwc_connection* conn) {
    return pump(conn, 0);
}

int hwc_dispatch_timeout(hwc_connection* conn, int timeout_ms) {
    return pump(conn, timeout_ms);
}

int hwc_roundtrip(hwc_connection* conn) {
    if (wl_display_roundtrip(conn->display) < 0) {
        return connection_error_or_eio(conn);
    }
    return 0;
}
