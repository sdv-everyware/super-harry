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

#define LOG_TAG "har_wayland_server"

#include "har_wayland_server.h"

#include <errno.h>
#include <log/log.h>
#include <stdarg.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
#include <wayland-server.h>

#include "har-zone-server-protocol.h"
#include "linux-dmabuf-unstable-v1-server-protocol.h"
#include "linux-explicit-synchronization-unstable-v1-server-protocol.h"
#include "xdg-shell-server-protocol.h"
#include "wayland-drm-server-protocol.h"

#define COMPOSITOR_VERSION 4
#define DMABUF_VERSION 3
#define SYNC_VERSION 2
#define HAR_ZONE_VERSION 1
/* wl_touch.frame/cancel are v1, release v3; shape/orientation (v6) are not sent. */
#define SEAT_VERSION 5
/* xdg-shell as generated in the tree: v3 (popup reposition), no configure_bounds. */
#define XDG_WM_BASE_VERSION 3
#define OUTPUT_VERSION 3
#define MAX_XDG_MAPS 16
/* wl_touch ids are seat slots, 0..N-1, reused once the finger lifts (as libinput
 * and Weston number them); clients size tables by it (Cog drops ids >= 10). */
#define TOUCH_SLOTS 10
/* wl_drm v2: capabilities(PRIME); only for device discovery by Mesa. */
#define WL_DRM_VERSION 2
#define DEFAULT_RENDER_NODE "/dev/dri/renderD128"
/* A surface that shows nothing (no zone: an xdg window the server has no tag for, or one
 * whose zone went away) gets its frame callbacks this long after it asked: a client that draws
 * frame by frame then renders at 20 fps instead of in a busy loop. The bridge does the same
 * for hidden zones. */
#define IDLE_FRAME_MS 50

/* wl_shm names ARGB8888 and XRGB8888 0 and 1; every other format is its DRM fourcc. */
#define DRM_FOURCC_ARGB8888 0x34325241u
#define DRM_FOURCC_XRGB8888 0x34325258u
#define DRM_FOURCC_ABGR8888 0x34324241u
#define DRM_FOURCC_XBGR8888 0x34324258u

static uint32_t shm_to_fourcc(uint32_t shm) {
    if (shm == WL_SHM_FORMAT_ARGB8888) return DRM_FOURCC_ARGB8888;
    if (shm == WL_SHM_FORMAT_XRGB8888) return DRM_FOURCC_XRGB8888;
    return shm;
}

/* ------------------------------------------------------------------------- */
/* Types                                                                      */
/* ------------------------------------------------------------------------- */

struct hws_format {
    uint32_t fourcc;
    uint64_t modifier;
};

struct event_node {
    struct wl_list link;
    hws_event ev;
};

struct hws_surface;
struct hws_xdg;

struct hws_server {
    struct wl_display* display;
    struct wl_event_loop* loop;
    struct wl_global* compositor_global;
    struct wl_global* dmabuf_global;
    struct wl_global* sync_global;
    struct wl_global* zone_manager_global;
    struct wl_global* seat_global;
    struct wl_list touches;  /* wl_touch resources, via wl_resource_get_link */
    struct wl_list touch_clients; /* hws_touch_client.link */
    struct wl_global* xdg_global;
    struct wl_global* output_global;
    /* xdg_toplevel app_id -> zone tag; unmapped app_ids go to xdg_default_tag (or nowhere). */
    char xdg_app_ids[MAX_XDG_MAPS][HWS_MAX_TAG];
    char xdg_tags[MAX_XDG_MAPS][HWS_MAX_TAG];
    size_t num_xdg_maps;
    char xdg_default_tag[HWS_MAX_TAG];
    int32_t output_width;
    int32_t output_height;
    struct wl_global* drm_global;
    char render_node[64];
    struct hws_format* formats;
    size_t num_formats;
    size_t cap_formats;
    struct wl_list events;   /* event_node.link */
    struct wl_list surfaces; /* hws_surface.link */
    struct wl_list zones;    /* hws_zone.link */
    struct wl_list buffers;  /* hws_buffer.link */
    /* Answers the idle callbacks of every surface (IDLE_FRAME_MS); armed while any wait. */
    struct wl_event_source* idle_timer;
    int idle_timer_armed;
    uint64_t next_buffer_serial; /* hws_buffer_info.serial of the next buffer, from 1 */
};

struct hws_buffer {
    struct wl_list link;
    hws_server* server;
    struct wl_resource* resource; /* wl_buffer; NULL once the client destroyed it */
    struct wl_listener shm_destroy; /* wl_shm buffers: libwayland owns the resource */
    hws_buffer_info info;
    struct wl_resource* release; /* zwp_linux_buffer_release_v1 for the current commit */
    int released;                /* release already sent for the current commit */
    int announced;               /* appeared in a COMMIT event: DESTROYED must follow */
    int destroy_queued;
    int destroy_drained;
    void* user_data;
};

struct hws_zone {
    struct wl_list link;
    hws_server* server;
    struct wl_resource* resource;  /* har_zone; NULL once destroyed */
    struct hws_surface* surface;   /* NULL once the surface is gone */
    char tag[HWS_MAX_TAG];
    struct wl_list frame_callbacks; /* wl_callback resources, via wl_resource_get_link */
    struct hws_xdg* xdg;           /* owner when the zone came from an xdg_toplevel */
    int unbound_queued;
    int unbound_drained;
    void* user_data;
};

struct hws_surface {
    struct wl_list link;
    hws_server* server;
    struct wl_resource* resource; /* wl_surface */
    struct hws_zone* zone;
    struct hws_xdg* xdg; /* xdg_surface role, or NULL */
    struct wl_resource* sync; /* zwp_linux_surface_synchronization_v1 or NULL */
    /* Pending state, applied on commit. */
    int pending_attached;
    struct hws_buffer* pending_buffer;
    int pending_acquire_fd;
    struct wl_resource* pending_release;
    struct wl_list pending_callbacks; /* wl_callback resources */
    /* Committed callbacks of the surface while it has no zone, for the idle timer. */
    struct wl_list idle_callbacks;
};

struct hws_params {
    hws_server* server;
    struct wl_resource* resource;
    hws_plane planes[HWS_MAX_PLANES];
    int plane_set[HWS_MAX_PLANES];
    uint64_t modifier;
    int modifier_set;
    int used;
    int wl_drm; /* a wl_drm prime buffer: errors go out as wl_drm's */
};

/* The role object an xdg_surface took. */
enum hws_xdg_role {
    HWS_XDG_ROLE_NONE,
    HWS_XDG_ROLE_TOPLEVEL,
    HWS_XDG_ROLE_POPUP,
};

/* xdg_surface role of a wl_surface (xdg-shell): the toplevel becomes a zone. The xdg_surface
 * has one role object at a time (get_toplevel or get_popup); a second one is a protocol
 * error. Its role object points back at it until either of them is destroyed, in any order. */
struct hws_xdg {
    hws_server* server;
    struct hws_surface* surface;  /* NULL once the wl_surface is gone */
    struct wl_resource* resource; /* xdg_surface */
    enum hws_xdg_role role;       /* the type of the role object, kept after it is destroyed */
    struct wl_resource* toplevel; /* xdg_toplevel while it lives, or NULL */
    struct wl_resource* popup;    /* xdg_popup while it lives, or NULL */
    char app_id[HWS_MAX_TAG];
    int bound_once;               /* a zone was made (or refused) at the first commit */
};

static void xdg_bind_zone(struct hws_xdg* xdg);
static void xdg_surface_gone(struct hws_xdg* xdg);
static void xdg_send_configure(struct hws_xdg* xdg, int32_t width, int32_t height);

/* ------------------------------------------------------------------------- */
/* Helpers                                                                    */
/* ------------------------------------------------------------------------- */

static void close_fd(int* fd) {
    if (*fd >= 0) {
        close(*fd);
        *fd = -1;
    }
}

/* Queues an event of `type` with every other field empty, for the caller to fill in before it
 * returns to the event loop. NULL when out of memory. The event lives in the queue, not on the
 * stack of a request handler. */
static hws_event* new_event(hws_server* server, uint32_t type) {
    struct event_node* node = calloc(1, sizeof(*node));
    if (node == NULL) {
        ALOGE("out of memory queueing event %u", type);
        return NULL;
    }
    node->ev.type = type;
    node->ev.acquire_fence_fd = -1;
    wl_list_insert(server->events.prev, &node->link);
    return &node->ev;
}

static uint32_t now_ms(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint32_t)((uint64_t)ts.tv_sec * 1000u + (uint64_t)ts.tv_nsec / 1000000u);
}

static void send_done_and_destroy(struct wl_list* callbacks, uint32_t time_ms) {
    struct wl_resource* cb;
    struct wl_resource* tmp;
    wl_resource_for_each_safe(cb, tmp, callbacks) {
        wl_callback_send_done(cb, time_ms);
        wl_resource_destroy(cb); /* destroy handler unlinks it */
    }
}

static int idle_timer_fired(void* data) {
    hws_server* server = data;
    server->idle_timer_armed = 0;
    uint32_t time_ms = now_ms();
    struct hws_surface* s;
    wl_list_for_each(s, &server->surfaces, link) {
        send_done_and_destroy(&s->idle_callbacks, time_ms);
    }
    return 0;
}

/* Moves `callbacks` (wl_callback resources) to the surface's idle callbacks, which the idle
 * timer answers. */
static void surface_add_idle_callbacks(struct hws_surface* surface, struct wl_list* callbacks) {
    if (wl_list_empty(callbacks)) {
        return;
    }
    wl_list_insert_list(surface->idle_callbacks.prev, callbacks);
    wl_list_init(callbacks);
    hws_server* server = surface->server;
    if (!server->idle_timer_armed) {
        wl_event_source_timer_update(server->idle_timer, IDLE_FRAME_MS);
        server->idle_timer_armed = 1;
    }
}

static int format_supported(const hws_server* server, uint32_t fourcc) {
    if (server->num_formats == 0) {
        return 1; /* nothing advertised: accept everything, EGL decides later */
    }
    for (size_t i = 0; i < server->num_formats; i++) {
        if (server->formats[i].fourcc == fourcc) {
            return 1;
        }
    }
    return 0;
}

/* ------------------------------------------------------------------------- */
/* Zones                                                                      */
/* ------------------------------------------------------------------------- */

static void zone_try_free(struct hws_zone* zone) {
    if (zone->resource != NULL || zone->xdg != NULL || !zone->unbound_drained) {
        return;
    }
    wl_list_remove(&zone->link);
    free(zone);
}

static void zone_drop_callbacks(struct hws_zone* zone) {
    struct wl_resource* cb;
    struct wl_resource* tmp;
    wl_resource_for_each_safe(cb, tmp, &zone->frame_callbacks) {
        wl_resource_destroy(cb); /* destroy handler unlinks it */
    }
}

static void touch_zone_gone(struct hws_zone* zone);

static void zone_unbind(struct hws_zone* zone) {
    if (zone->unbound_queued) {
        return;
    }
    zone->unbound_queued = 1;
    touch_zone_gone(zone);
    if (zone->surface != NULL) {
        /* The surface lives on without a zone: its callbacks are answered as an idle one's,
         * not dropped unanswered (its client would wait for them for ever). */
        surface_add_idle_callbacks(zone->surface, &zone->frame_callbacks);
        zone->surface->zone = NULL;
        zone->surface = NULL;
    }
    zone_drop_callbacks(zone);
    hws_event* ev = new_event(zone->server, HWS_EVENT_ZONE_UNBOUND);
    if (ev == NULL) {
        /* Without the event the caller never learns; mark drained so the
         * zone is still freed when the resource goes. */
        zone->unbound_drained = 1;
        return;
    }
    ev->zone = zone;
}

static void har_zone_destroy_request(struct wl_client* client, struct wl_resource* resource) {
    (void)client;
    wl_resource_destroy(resource);
}

static const struct har_zone_interface har_zone_implementation = {
    .destroy = har_zone_destroy_request,
};

static void har_zone_resource_destroy(struct wl_resource* resource) {
    struct hws_zone* zone = wl_resource_get_user_data(resource);
    if (zone == NULL) {
        return;
    }
    zone->resource = NULL;
    zone_unbind(zone);
    zone_try_free(zone);
}

static void zone_manager_bind_request(struct wl_client* client, struct wl_resource* resource,
                                      uint32_t id, struct wl_resource* surface_resource,
                                      const char* tag) {
    hws_server* server = wl_resource_get_user_data(resource);
    struct hws_surface* surface = wl_resource_get_user_data(surface_resource);
    if (surface == NULL) {
        wl_client_post_implementation_error(client, "wl_surface without its state");
        return;
    }
    if (surface->xdg != NULL) {
        wl_resource_post_error(resource, HAR_ZONE_MANAGER_ERROR_ALREADY_BOUND,
                               "surface has an xdg_surface role");
        return;
    }
    if (surface->zone != NULL) {
        wl_resource_post_error(resource, HAR_ZONE_MANAGER_ERROR_ALREADY_BOUND,
                               "surface already has a har_zone");
        return;
    }
    if (tag == NULL || tag[0] == '\0' || strlen(tag) >= HWS_MAX_TAG) {
        wl_resource_post_error(resource, HAR_ZONE_MANAGER_ERROR_BAD_TAG, "bad zone tag");
        return;
    }
    struct hws_zone* zone = calloc(1, sizeof(*zone));
    if (zone == NULL) {
        wl_client_post_no_memory(client);
        return;
    }
    zone->resource = wl_resource_create(client, &har_zone_interface,
                                        wl_resource_get_version(resource), id);
    if (zone->resource == NULL) {
        free(zone);
        wl_client_post_no_memory(client);
        return;
    }
    zone->server = server;
    zone->surface = surface;
    strncpy(zone->tag, tag, HWS_MAX_TAG - 1);
    wl_list_init(&zone->frame_callbacks);
    wl_list_insert(&server->zones, &zone->link);
    surface->zone = zone;
    wl_resource_set_implementation(zone->resource, &har_zone_implementation, zone,
                                   har_zone_resource_destroy);

    hws_event* ev = new_event(server, HWS_EVENT_ZONE_BOUND);
    if (ev == NULL) {
        wl_client_post_no_memory(client);
        return;
    }
    ev->zone = zone;
    strncpy(ev->tag, zone->tag, HWS_MAX_TAG - 1);
    ALOGI("zone bound: tag=%s surface=%p", zone->tag, (void*)surface);
}

static void zone_manager_destroy_request(struct wl_client* client, struct wl_resource* resource) {
    (void)client;
    wl_resource_destroy(resource);
}

static const struct har_zone_manager_interface zone_manager_implementation = {
    .bind = zone_manager_bind_request,
    .destroy = zone_manager_destroy_request,
};

static void bind_zone_manager(struct wl_client* client, void* data, uint32_t version, uint32_t id) {
    hws_server* server = data;
    struct wl_resource* resource =
            wl_resource_create(client, &har_zone_manager_interface, (int)version, id);
    if (resource == NULL) {
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(resource, &zone_manager_implementation, server, NULL);
}

/* ------------------------------------------------------------------------- */
/* Buffers (zwp_linux_dmabuf_v1)                                              */
/* ------------------------------------------------------------------------- */

static void buffer_close_fds(struct hws_buffer* buffer) {
    for (uint32_t i = 0; i < buffer->info.num_planes; i++) {
        close_fd(&buffer->info.planes[i].fd);
    }
}

static void buffer_try_free(struct hws_buffer* buffer) {
    if (buffer->resource != NULL) {
        return;
    }
    if (buffer->announced && !buffer->destroy_drained) {
        return;
    }
    buffer_close_fds(buffer);
    wl_list_remove(&buffer->link);
    free(buffer);
}

static void buffer_send_release(struct hws_buffer* buffer, int release_fence_fd) {
    if (buffer->release != NULL) {
        if (release_fence_fd >= 0) {
            zwp_linux_buffer_release_v1_send_fenced_release(buffer->release, release_fence_fd);
        } else {
            zwp_linux_buffer_release_v1_send_immediate_release(buffer->release);
        }
        wl_resource_destroy(buffer->release);
        buffer->release = NULL;
    }
    /* Also with a release object: explicit sync does not replace wl_buffer.release. */
    if (buffer->resource != NULL) {
        wl_buffer_send_release(buffer->resource);
    }
    close_fd(&release_fence_fd);
    buffer->released = 1;
}

static void wl_buffer_destroy_request(struct wl_client* client, struct wl_resource* resource) {
    (void)client;
    wl_resource_destroy(resource);
}

static const struct wl_buffer_interface wl_buffer_implementation = {
    .destroy = wl_buffer_destroy_request,
};

static void buffer_resource_gone(struct hws_buffer* buffer) {
    hws_server* server = buffer->server;
    buffer->resource = NULL;
    /* Nobody may keep pointing at it from a surface. */
    struct hws_surface* s;
    wl_list_for_each(s, &server->surfaces, link) {
        if (s->pending_buffer == buffer) {
            s->pending_buffer = NULL;
        }
    }
    if (buffer->release != NULL) {
        /* The release object has no destroy request; finish it so it does
         * not leak until disconnect. */
        zwp_linux_buffer_release_v1_send_immediate_release(buffer->release);
        wl_resource_destroy(buffer->release);
        buffer->release = NULL;
    }
    if (buffer->announced && !buffer->destroy_queued) {
        buffer->destroy_queued = 1;
        hws_event* ev = new_event(server, HWS_EVENT_BUFFER_DESTROYED);
        if (ev != NULL) {
            ev->buffer = buffer;
            ev->buffer_serial = buffer->info.serial;
        } else {
            buffer->destroy_drained = 1;
        }
    }
    buffer_try_free(buffer);
}

static void wl_buffer_resource_destroy(struct wl_resource* resource) {
    struct hws_buffer* buffer = wl_resource_get_user_data(resource);
    if (buffer != NULL) {
        buffer_resource_gone(buffer);
    }
}

static void shm_buffer_destroy_notify(struct wl_listener* listener, void* data) {
    (void)data;
    struct hws_buffer* buffer = wl_container_of(listener, buffer, shm_destroy);
    wl_list_remove(&buffer->shm_destroy.link);
    wl_list_init(&buffer->shm_destroy.link);
    buffer_resource_gone(buffer);
}

/* Finds or wraps the hws_buffer behind a wl_shm wl_buffer resource. */
static struct hws_buffer* shm_buffer_for_resource(hws_server* server,
                                                  struct wl_resource* resource,
                                                  struct wl_shm_buffer* shm) {
    struct hws_buffer* b;
    wl_list_for_each(b, &server->buffers, link) {
        if (b->resource == resource) {
            return b;
        }
    }
    b = calloc(1, sizeof(*b));
    if (b == NULL) {
        return NULL;
    }
    b->server = server;
    b->resource = resource;
    b->info.serial = server->next_buffer_serial++;
    b->info.kind = HWS_BUFFER_SHM;
    b->info.width = (uint32_t)wl_shm_buffer_get_width(shm);
    b->info.height = (uint32_t)wl_shm_buffer_get_height(shm);
    b->info.fourcc = shm_to_fourcc(wl_shm_buffer_get_format(shm));
    b->info.modifier = HWS_MODIFIER_LINEAR;
    b->info.num_planes = 0;
    b->info.planes[0].stride = (uint32_t)wl_shm_buffer_get_stride(shm);
    for (uint32_t i = 0; i < HWS_MAX_PLANES; i++) {
        b->info.planes[i].fd = -1;
    }
    b->shm_destroy.notify = shm_buffer_destroy_notify;
    wl_resource_add_destroy_listener(resource, &b->shm_destroy);
    wl_list_insert(&server->buffers, &b->link);
    return b;
}

static void params_destroy_request(struct wl_client* client, struct wl_resource* resource) {
    (void)client;
    wl_resource_destroy(resource);
}

static void params_add_request(struct wl_client* client, struct wl_resource* resource, int32_t fd,
                               uint32_t plane_idx, uint32_t offset, uint32_t stride,
                               uint32_t modifier_hi, uint32_t modifier_lo) {
    (void)client;
    struct hws_params* params = wl_resource_get_user_data(resource);
    uint64_t modifier = ((uint64_t)modifier_hi << 32) | modifier_lo;
    if (params->used) {
        close(fd);
        wl_resource_post_error(resource, ZWP_LINUX_BUFFER_PARAMS_V1_ERROR_ALREADY_USED,
                               "params already used to create a buffer");
        return;
    }
    if (plane_idx >= HWS_MAX_PLANES) {
        close(fd);
        wl_resource_post_error(resource, ZWP_LINUX_BUFFER_PARAMS_V1_ERROR_PLANE_IDX,
                               "plane index %u out of range", plane_idx);
        return;
    }
    if (params->plane_set[plane_idx]) {
        close(fd);
        wl_resource_post_error(resource, ZWP_LINUX_BUFFER_PARAMS_V1_ERROR_PLANE_SET,
                               "plane %u already set", plane_idx);
        return;
    }
    if (params->modifier_set && params->modifier != modifier) {
        close(fd);
        wl_resource_post_error(resource, ZWP_LINUX_BUFFER_PARAMS_V1_ERROR_INVALID_FORMAT,
                               "planes with different modifiers");
        return;
    }
    params->modifier = modifier;
    params->modifier_set = 1;
    params->planes[plane_idx].fd = fd;
    params->planes[plane_idx].offset = offset;
    params->planes[plane_idx].stride = stride;
    params->plane_set[plane_idx] = 1;
}

/* Posts a buffer creation error (a ZWP_LINUX_BUFFER_PARAMS_V1_ERROR_* code) on the object that
 * asked for the buffer. wl_drm knows only invalid_format and invalid_name: a prime buffer gets
 * the closer of the two. */
__attribute__((format(printf, 3, 4))) static void params_error(struct hws_params* params,
                                                               uint32_t code, const char* fmt,
                                                               ...) {
    char message[256];
    va_list args;
    va_start(args, fmt);
    vsnprintf(message, sizeof(message), fmt, args);
    va_end(args);
    if (params->wl_drm) {
        code = code == ZWP_LINUX_BUFFER_PARAMS_V1_ERROR_INVALID_FORMAT
                       ? WL_DRM_ERROR_INVALID_FORMAT
                       : WL_DRM_ERROR_INVALID_NAME;
    }
    wl_resource_post_error(params->resource, code, "%s", message);
}

/* True when every plane lies inside its dmabuf: plane 0 with all its rows, the others with one
 * row at least (their rows may be subsampled). A file whose size cannot be told is left to the
 * importer. Posts the error otherwise. */
static bool params_in_bounds(struct hws_params* params, uint32_t num_planes, int32_t height) {
    for (uint32_t i = 0; i < num_planes; i++) {
        off_t size = lseek(params->planes[i].fd, 0, SEEK_END);
        if (size < 0) {
            continue;
        }
        uint64_t offset = params->planes[i].offset;
        uint64_t stride = params->planes[i].stride;
        uint64_t end = offset + stride * (i == 0 ? (uint64_t)height : 1u);
        if (offset >= (uint64_t)size || end > (uint64_t)size) {
            params_error(params, ZWP_LINUX_BUFFER_PARAMS_V1_ERROR_OUT_OF_BOUNDS,
                         "plane %u ends at byte %llu of a %lld byte dmabuf", i,
                         (unsigned long long)end, (long long)size);
            return false;
        }
    }
    return true;
}

/*
 * Builds the wl_buffer for `params`. `id` 0 means server allocated (the
 * `create` request, answered with the created event). Returns NULL after
 * posting a protocol error or the failed event.
 */
static struct hws_buffer* params_make_buffer(struct wl_client* client, struct hws_params* params,
                                             uint32_t id, int32_t width, int32_t height,
                                             uint32_t format, uint32_t flags) {
    struct wl_resource* resource = params->resource;
    if (params->used) {
        params_error(params, ZWP_LINUX_BUFFER_PARAMS_V1_ERROR_ALREADY_USED,
                     "params already used to create a buffer");
        return NULL;
    }
    params->used = 1;
    uint32_t num_planes = 0;
    for (uint32_t i = 0; i < HWS_MAX_PLANES; i++) {
        if (params->plane_set[i]) {
            if (i != num_planes) {
                params_error(params, ZWP_LINUX_BUFFER_PARAMS_V1_ERROR_INCOMPLETE,
                             "plane %u set but plane %u missing", i, num_planes);
                return NULL;
            }
            num_planes++;
        }
    }
    if (num_planes == 0) {
        params_error(params, ZWP_LINUX_BUFFER_PARAMS_V1_ERROR_INCOMPLETE, "no planes");
        return NULL;
    }
    if (width <= 0 || height <= 0) {
        params_error(params, ZWP_LINUX_BUFFER_PARAMS_V1_ERROR_INVALID_DIMENSIONS,
                     "invalid size %dx%d", width, height);
        return NULL;
    }
    if (!format_supported(params->server, format)) {
        if (id == 0 && !params->wl_drm) {
            zwp_linux_buffer_params_v1_send_failed(resource);
        } else {
            params_error(params, ZWP_LINUX_BUFFER_PARAMS_V1_ERROR_INVALID_FORMAT,
                         "format 0x%08x not advertised", format);
        }
        return NULL;
    }
    if (!params_in_bounds(params, num_planes, height)) {
        return NULL;
    }
    struct hws_buffer* buffer = calloc(1, sizeof(*buffer));
    if (buffer == NULL) {
        wl_client_post_no_memory(client);
        return NULL;
    }
    buffer->resource = wl_resource_create(client, &wl_buffer_interface, 1, id);
    if (buffer->resource == NULL) {
        free(buffer);
        wl_client_post_no_memory(client);
        return NULL;
    }
    buffer->server = params->server;
    wl_list_init(&buffer->shm_destroy.link);
    buffer->info.serial = buffer->server->next_buffer_serial++;
    buffer->info.kind = HWS_BUFFER_DMABUF;
    buffer->info.width = (uint32_t)width;
    buffer->info.height = (uint32_t)height;
    buffer->info.fourcc = format;
    buffer->info.modifier = params->modifier;
    buffer->info.flags = flags;
    buffer->info.num_planes = num_planes;
    for (uint32_t i = 0; i < num_planes; i++) {
        buffer->info.planes[i] = params->planes[i];
        params->planes[i].fd = -1; /* ownership moved */
    }
    for (uint32_t i = num_planes; i < HWS_MAX_PLANES; i++) {
        buffer->info.planes[i].fd = -1;
    }
    wl_list_insert(&buffer->server->buffers, &buffer->link);
    wl_resource_set_implementation(buffer->resource, &wl_buffer_implementation, buffer,
                                   wl_buffer_resource_destroy);
    return buffer;
}

static void params_create_request(struct wl_client* client, struct wl_resource* resource,
                                  int32_t width, int32_t height, uint32_t format,
                                  uint32_t flags) {
    struct hws_params* params = wl_resource_get_user_data(resource);
    struct hws_buffer* buffer = params_make_buffer(client, params, 0, width, height, format, flags);
    if (buffer != NULL) {
        zwp_linux_buffer_params_v1_send_created(resource, buffer->resource);
    }
}

static void params_create_immed_request(struct wl_client* client, struct wl_resource* resource,
                                        uint32_t id, int32_t width, int32_t height,
                                        uint32_t format, uint32_t flags) {
    struct hws_params* params = wl_resource_get_user_data(resource);
    (void)params_make_buffer(client, params, id, width, height, format, flags);
}

static const struct zwp_linux_buffer_params_v1_interface params_implementation = {
    .destroy = params_destroy_request,
    .add = params_add_request,
    .create = params_create_request,
    .create_immed = params_create_immed_request,
};

static void params_resource_destroy(struct wl_resource* resource) {
    struct hws_params* params = wl_resource_get_user_data(resource);
    if (params == NULL) {
        return;
    }
    for (uint32_t i = 0; i < HWS_MAX_PLANES; i++) {
        close_fd(&params->planes[i].fd);
    }
    free(params);
}

static void dmabuf_destroy_request(struct wl_client* client, struct wl_resource* resource) {
    (void)client;
    wl_resource_destroy(resource);
}

static void dmabuf_create_params_request(struct wl_client* client, struct wl_resource* resource,
                                         uint32_t id) {
    hws_server* server = wl_resource_get_user_data(resource);
    struct hws_params* params = calloc(1, sizeof(*params));
    if (params == NULL) {
        wl_client_post_no_memory(client);
        return;
    }
    for (uint32_t i = 0; i < HWS_MAX_PLANES; i++) {
        params->planes[i].fd = -1;
    }
    params->server = server;
    params->resource = wl_resource_create(client, &zwp_linux_buffer_params_v1_interface,
                                          wl_resource_get_version(resource), id);
    if (params->resource == NULL) {
        free(params);
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(params->resource, &params_implementation, params,
                                   params_resource_destroy);
}

static const struct zwp_linux_dmabuf_v1_interface dmabuf_implementation = {
    .destroy = dmabuf_destroy_request,
    .create_params = dmabuf_create_params_request,
    /* get_default_feedback / get_surface_feedback are v4; we serve v3. */
};

static void bind_dmabuf(struct wl_client* client, void* data, uint32_t version, uint32_t id) {
    hws_server* server = data;
    struct wl_resource* resource =
            wl_resource_create(client, &zwp_linux_dmabuf_v1_interface, (int)version, id);
    if (resource == NULL) {
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(resource, &dmabuf_implementation, server, NULL);
    /* Advertise formats. `format` for every unique fourcc (v1+), `modifier`
     * for every pair (v3+). */
    for (size_t i = 0; i < server->num_formats; i++) {
        int seen = 0;
        for (size_t j = 0; j < i; j++) {
            if (server->formats[j].fourcc == server->formats[i].fourcc) {
                seen = 1;
                break;
            }
        }
        if (!seen) {
            zwp_linux_dmabuf_v1_send_format(resource, server->formats[i].fourcc);
        }
        if (version >= 3) {
            zwp_linux_dmabuf_v1_send_modifier(resource, server->formats[i].fourcc,
                                              (uint32_t)(server->formats[i].modifier >> 32),
                                              (uint32_t)(server->formats[i].modifier &
                                                         0xffffffffu));
        }
    }
}

/* ------------------------------------------------------------------------- */
/* Explicit synchronization                                                   */
/* ------------------------------------------------------------------------- */

static void surface_sync_destroy_request(struct wl_client* client, struct wl_resource* resource) {
    (void)client;
    wl_resource_destroy(resource);
}

static void surface_sync_set_acquire_fence_request(struct wl_client* client,
                                                   struct wl_resource* resource, int32_t fd) {
    (void)client;
    struct hws_surface* surface = wl_resource_get_user_data(resource);
    if (surface == NULL) {
        close(fd);
        wl_resource_post_error(resource, ZWP_LINUX_SURFACE_SYNCHRONIZATION_V1_ERROR_NO_SURFACE,
                               "surface is gone");
        return;
    }
    if (surface->pending_acquire_fd >= 0) {
        close(fd);
        wl_resource_post_error(resource, ZWP_LINUX_SURFACE_SYNCHRONIZATION_V1_ERROR_DUPLICATE_FENCE,
                               "acquire fence already set for this commit");
        return;
    }
    surface->pending_acquire_fd = fd;
}

static void buffer_release_resource_destroy(struct wl_resource* resource) {
    /* Reached from buffer_send_release (we destroy it) or from client
     * disconnect. Forget it wherever it is referenced. */
    hws_server* server = wl_resource_get_user_data(resource);
    if (server == NULL) {
        return;
    }
    struct hws_surface* s;
    wl_list_for_each(s, &server->surfaces, link) {
        if (s->pending_release == resource) {
            s->pending_release = NULL;
        }
    }
    struct hws_buffer* b;
    wl_list_for_each(b, &server->buffers, link) {
        if (b->release == resource) {
            b->release = NULL;
        }
    }
}

static void surface_sync_get_release_request(struct wl_client* client, struct wl_resource* resource,
                                             uint32_t id) {
    struct hws_surface* surface = wl_resource_get_user_data(resource);
    if (surface == NULL) {
        wl_resource_post_error(resource, ZWP_LINUX_SURFACE_SYNCHRONIZATION_V1_ERROR_NO_SURFACE,
                               "surface is gone");
        return;
    }
    if (surface->pending_release != NULL) {
        wl_resource_post_error(resource,
                               ZWP_LINUX_SURFACE_SYNCHRONIZATION_V1_ERROR_DUPLICATE_RELEASE,
                               "release object already requested for this commit");
        return;
    }
    struct wl_resource* release = wl_resource_create(client, &zwp_linux_buffer_release_v1_interface,
                                                     wl_resource_get_version(resource), id);
    if (release == NULL) {
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(release, NULL, surface->server, buffer_release_resource_destroy);
    surface->pending_release = release;
}

static const struct zwp_linux_surface_synchronization_v1_interface surface_sync_implementation = {
    .destroy = surface_sync_destroy_request,
    .set_acquire_fence = surface_sync_set_acquire_fence_request,
    .get_release = surface_sync_get_release_request,
};

static void surface_sync_resource_destroy(struct wl_resource* resource) {
    struct hws_surface* surface = wl_resource_get_user_data(resource);
    if (surface != NULL && surface->sync == resource) {
        surface->sync = NULL;
        /* A fence set since the last commit is discarded with the object, as the protocol
         * says; kept, it would go with the next buffer as its acquire fence. */
        close_fd(&surface->pending_acquire_fd);
    }
}

static void sync_destroy_request(struct wl_client* client, struct wl_resource* resource) {
    (void)client;
    wl_resource_destroy(resource);
}

static void sync_get_synchronization_request(struct wl_client* client, struct wl_resource* resource,
                                             uint32_t id, struct wl_resource* surface_resource) {
    struct hws_surface* surface = wl_resource_get_user_data(surface_resource);
    if (surface == NULL || surface->sync != NULL) {
        wl_resource_post_error(resource,
                               ZWP_LINUX_EXPLICIT_SYNCHRONIZATION_V1_ERROR_SYNCHRONIZATION_EXISTS,
                               "surface already has a synchronization object");
        return;
    }
    struct wl_resource* sync =
            wl_resource_create(client, &zwp_linux_surface_synchronization_v1_interface,
                               wl_resource_get_version(resource), id);
    if (sync == NULL) {
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(sync, &surface_sync_implementation, surface,
                                   surface_sync_resource_destroy);
    surface->sync = sync;
}

static const struct zwp_linux_explicit_synchronization_v1_interface sync_implementation = {
    .destroy = sync_destroy_request,
    .get_synchronization = sync_get_synchronization_request,
};

static void bind_sync(struct wl_client* client, void* data, uint32_t version, uint32_t id) {
    hws_server* server = data;
    struct wl_resource* resource = wl_resource_create(
            client, &zwp_linux_explicit_synchronization_v1_interface, (int)version, id);
    if (resource == NULL) {
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(resource, &sync_implementation, server, NULL);
}

/* ------------------------------------------------------------------------- */
/* Surfaces (wl_compositor, wl_surface, wl_region, wl_callback)               */
/* ------------------------------------------------------------------------- */

static void frame_callback_resource_destroy(struct wl_resource* resource) {
    wl_list_remove(wl_resource_get_link(resource));
}

static void surface_destroy_request(struct wl_client* client, struct wl_resource* resource) {
    (void)client;
    wl_resource_destroy(resource);
}

static void surface_attach_request(struct wl_client* client, struct wl_resource* resource,
                                   struct wl_resource* buffer_resource, int32_t x, int32_t y) {
    (void)x;
    (void)y;
    struct hws_surface* surface = wl_resource_get_user_data(resource);
    struct hws_buffer* buffer = NULL;
    if (buffer_resource != NULL) {
        struct wl_shm_buffer* shm = wl_shm_buffer_get(buffer_resource);
        if (shm != NULL) {
            buffer = shm_buffer_for_resource(surface->server, buffer_resource, shm);
            if (buffer == NULL) {
                wl_client_post_no_memory(client);
                return;
            }
        } else if (wl_resource_instance_of(buffer_resource, &wl_buffer_interface,
                                           &wl_buffer_implementation)) {
            buffer = wl_resource_get_user_data(buffer_resource);
        }
        if (buffer == NULL) {
            /* wl_surface has no error for it: the buffer is an object this server cannot use. */
            wl_resource_post_error(wl_client_get_object(client, 1), WL_DISPLAY_ERROR_INVALID_OBJECT,
                                   "wl_buffer@%u is neither a dmabuf nor a wl_shm buffer",
                                   wl_resource_get_id(buffer_resource));
            return;
        }
    }
    surface->pending_attached = 1;
    surface->pending_buffer = buffer;
}

static void surface_damage_request(struct wl_client* client, struct wl_resource* resource,
                                   int32_t x, int32_t y, int32_t width, int32_t height) {
    (void)client;
    (void)resource;
    (void)x;
    (void)y;
    (void)width;
    (void)height;
    /* Whole buffers are always resampled; damage is accepted and ignored. */
}

static void surface_frame_request(struct wl_client* client, struct wl_resource* resource,
                                  uint32_t callback) {
    struct hws_surface* surface = wl_resource_get_user_data(resource);
    struct wl_resource* cb = wl_resource_create(client, &wl_callback_interface, 1, callback);
    if (cb == NULL) {
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(cb, NULL, NULL, frame_callback_resource_destroy);
    wl_list_insert(surface->pending_callbacks.prev, wl_resource_get_link(cb));
}

static void surface_set_region_request(struct wl_client* client, struct wl_resource* resource,
                                       struct wl_resource* region) {
    (void)client;
    (void)resource;
    (void)region;
}

static void surface_commit_request(struct wl_client* client, struct wl_resource* resource) {
    (void)client;
    struct hws_surface* surface = wl_resource_get_user_data(resource);
    hws_server* server = surface->server;

    if (surface->pending_acquire_fd >= 0 && surface->sync != NULL &&
        (!surface->pending_attached || surface->pending_buffer == NULL)) {
        close_fd(&surface->pending_acquire_fd);
        wl_resource_post_error(surface->sync, ZWP_LINUX_SURFACE_SYNCHRONIZATION_V1_ERROR_NO_BUFFER,
                               "acquire fence set without a buffer");
        return;
    }

    /* An xdg toplevel becomes a zone at its first commit: app_id is set by then. */
    if (surface->xdg != NULL && surface->zone == NULL) {
        xdg_bind_zone(surface->xdg);
    }

    struct hws_zone* zone = surface->zone;
    int frame_requested = !wl_list_empty(&surface->pending_callbacks);

    if (zone == NULL) {
        /* Nothing to show this on. Drop the pending state so the client is not blocked for
         * ever, and answer its frame callbacks late rather than never (IDLE_FRAME_MS). */
        surface_add_idle_callbacks(surface, &surface->pending_callbacks);
        close_fd(&surface->pending_acquire_fd);
        if (surface->pending_release != NULL) {
            zwp_linux_buffer_release_v1_send_immediate_release(surface->pending_release);
            wl_resource_destroy(surface->pending_release);
            surface->pending_release = NULL;
        }
        if (surface->pending_attached && surface->pending_buffer != NULL) {
            wl_buffer_send_release(surface->pending_buffer->resource);
        }
        surface->pending_attached = 0;
        surface->pending_buffer = NULL;
        return;
    }

    /* Move frame callbacks to the zone; the master completes them. */
    wl_list_insert_list(zone->frame_callbacks.prev, &surface->pending_callbacks);
    wl_list_init(&surface->pending_callbacks);

    if (!surface->pending_attached) {
        /* Commit without attach: no new frame, maybe new damage or only a frame request
         * (a toolkit that waits for the next frame). The buffer on screen stays committed and
         * is not reported again: a second report of it would be taken for a new frame, and
         * the first one released while it is still sampled. The event only carries the
         * frame request. */
        close_fd(&surface->pending_acquire_fd);
        if (surface->pending_release != NULL) {
            zwp_linux_buffer_release_v1_send_immediate_release(surface->pending_release);
            wl_resource_destroy(surface->pending_release);
            surface->pending_release = NULL;
        }
        hws_event* ev = frame_requested ? new_event(server, HWS_EVENT_ZONE_COMMIT) : NULL;
        if (ev != NULL) {
            ev->zone = zone;
            ev->frame_requested = 1;
        }
        return;
    }

    struct hws_buffer* buffer = surface->pending_buffer;
    surface->pending_attached = 0;
    surface->pending_buffer = NULL;

    if (buffer != NULL) {
        if (buffer->release != NULL) {
            /* Re-committed before the previous release was sent: the client
             * gave up on waiting; finish the old release object. */
            zwp_linux_buffer_release_v1_send_immediate_release(buffer->release);
            wl_resource_destroy(buffer->release);
            buffer->release = NULL;
        }
        buffer->release = surface->pending_release;
        buffer->released = 0;
        buffer->announced = 1;
    } else if (surface->pending_release != NULL) {
        zwp_linux_buffer_release_v1_send_immediate_release(surface->pending_release);
        wl_resource_destroy(surface->pending_release);
    }
    surface->pending_release = NULL;

    hws_event* ev = new_event(server, HWS_EVENT_ZONE_COMMIT);
    if (ev == NULL) {
        close_fd(&surface->pending_acquire_fd);
        return;
    }
    ev->zone = zone;
    ev->buffer = buffer;
    ev->buffer_serial = buffer != NULL ? buffer->info.serial : 0;
    ev->acquire_fence_fd = surface->pending_acquire_fd; /* ownership to the caller */
    surface->pending_acquire_fd = -1;
    ev->frame_requested = (uint32_t)frame_requested;
}

static void surface_set_buffer_transform_request(struct wl_client* client,
                                                 struct wl_resource* resource, int32_t transform) {
    (void)client;
    (void)resource;
    (void)transform;
}

static void surface_set_buffer_scale_request(struct wl_client* client, struct wl_resource* resource,
                                             int32_t scale) {
    (void)client;
    (void)resource;
    (void)scale;
}

static void surface_damage_buffer_request(struct wl_client* client, struct wl_resource* resource,
                                          int32_t x, int32_t y, int32_t width, int32_t height) {
    (void)client;
    (void)resource;
    (void)x;
    (void)y;
    (void)width;
    (void)height;
}

static const struct wl_surface_interface surface_implementation = {
    .destroy = surface_destroy_request,
    .attach = surface_attach_request,
    .damage = surface_damage_request,
    .frame = surface_frame_request,
    .set_opaque_region = surface_set_region_request,
    .set_input_region = surface_set_region_request,
    .commit = surface_commit_request,
    .set_buffer_transform = surface_set_buffer_transform_request,
    .set_buffer_scale = surface_set_buffer_scale_request,
    .damage_buffer = surface_damage_buffer_request,
    /* offset (v5) is not reachable: wl_compositor is served at v4. */
};

static void surface_resource_destroy(struct wl_resource* resource) {
    struct hws_surface* surface = wl_resource_get_user_data(resource);
    if (surface == NULL) {
        return;
    }
    if (surface->zone != NULL) {
        struct hws_zone* zone = surface->zone;
        zone_unbind(zone); /* clears surface->zone */
        if (zone->xdg != NULL) {
            /* An xdg zone has no resource of its own: without its surface it is
             * over, free it once the UNBOUND event is drained. */
            zone->xdg = NULL;
            zone_try_free(zone);
        }
    }
    if (surface->xdg != NULL) {
        xdg_surface_gone(surface->xdg);
        surface->xdg = NULL;
    }
    if (surface->sync != NULL) {
        wl_resource_set_user_data(surface->sync, NULL);
        surface->sync = NULL;
    }
    struct wl_resource* cb;
    struct wl_resource* tmp;
    wl_resource_for_each_safe(cb, tmp, &surface->pending_callbacks) {
        wl_resource_destroy(cb);
    }
    wl_resource_for_each_safe(cb, tmp, &surface->idle_callbacks) {
        wl_resource_destroy(cb);
    }
    close_fd(&surface->pending_acquire_fd);
    if (surface->pending_release != NULL) {
        zwp_linux_buffer_release_v1_send_immediate_release(surface->pending_release);
        wl_resource_destroy(surface->pending_release);
        surface->pending_release = NULL;
    }
    wl_list_remove(&surface->link);
    free(surface);
}

static void region_destroy_request(struct wl_client* client, struct wl_resource* resource) {
    (void)client;
    wl_resource_destroy(resource);
}

static void region_add_request(struct wl_client* client, struct wl_resource* resource, int32_t x,
                               int32_t y, int32_t width, int32_t height) {
    (void)client;
    (void)resource;
    (void)x;
    (void)y;
    (void)width;
    (void)height;
}

static const struct wl_region_interface region_implementation = {
    .destroy = region_destroy_request,
    .add = region_add_request,
    .subtract = region_add_request,
};

static void compositor_create_surface_request(struct wl_client* client,
                                              struct wl_resource* resource, uint32_t id) {
    hws_server* server = wl_resource_get_user_data(resource);
    struct hws_surface* surface = calloc(1, sizeof(*surface));
    if (surface == NULL) {
        wl_client_post_no_memory(client);
        return;
    }
    surface->resource =
            wl_resource_create(client, &wl_surface_interface,
                               wl_resource_get_version(resource), id);
    if (surface->resource == NULL) {
        free(surface);
        wl_client_post_no_memory(client);
        return;
    }
    surface->server = server;
    surface->pending_acquire_fd = -1;
    wl_list_init(&surface->pending_callbacks);
    wl_list_init(&surface->idle_callbacks);
    wl_list_insert(&server->surfaces, &surface->link);
    wl_resource_set_implementation(surface->resource, &surface_implementation, surface,
                                   surface_resource_destroy);
}

static void compositor_create_region_request(struct wl_client* client, struct wl_resource* resource,
                                             uint32_t id) {
    struct wl_resource* region =
            wl_resource_create(client, &wl_region_interface, wl_resource_get_version(resource), id);
    if (region == NULL) {
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(region, &region_implementation, NULL, NULL);
}

static const struct wl_compositor_interface compositor_implementation = {
    .create_surface = compositor_create_surface_request,
    .create_region = compositor_create_region_request,
};

static void bind_compositor(struct wl_client* client, void* data, uint32_t version, uint32_t id) {
    hws_server* server = data;
    struct wl_resource* resource =
            wl_resource_create(client, &wl_compositor_interface, (int)version, id);
    if (resource == NULL) {
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(resource, &compositor_implementation, server, NULL);
}

/* ------------------------------------------------------------------------- */
/* wl_seat: touch only                                                        */
/* ------------------------------------------------------------------------- */

/* The master owns the panel's input. A touch that starts on a zone is sent to
 * the zone's client as wl_touch, in the zone's own coordinates; the standard
 * seat so that foreign clients (a browser) get input the same way as harry
 * clients. Pointer and keyboard are not offered (capabilities = touch). */

static void resource_destroy_request(struct wl_client* client, struct wl_resource* resource) {
    (void)client;
    wl_resource_destroy(resource);
}

static void touch_resource_destroy(struct wl_resource* resource) {
    wl_list_remove(wl_resource_get_link(resource));
}

static const struct wl_touch_interface touch_implementation = {
        .release = resource_destroy_request,
};

/* No pointer is ever over a surface: there is no cursor to set. */
static void pointer_set_cursor(struct wl_client* client, struct wl_resource* resource,
                               uint32_t serial, struct wl_resource* surface, int32_t hotspot_x,
                               int32_t hotspot_y) {
    (void)client;
    (void)resource;
    (void)serial;
    (void)surface;
    (void)hotspot_x;
    (void)hotspot_y;
}

/* Every request of every object a client can reach at the versions served has a handler:
 * libwayland aborts the whole process on a request whose handler is NULL. */
static const struct wl_pointer_interface pointer_implementation = {
        .set_cursor = pointer_set_cursor,
        .release = resource_destroy_request,
};

static const struct wl_keyboard_interface keyboard_implementation = {
        .release = resource_destroy_request,
};

static void seat_get_touch(struct wl_client* client, struct wl_resource* seat, uint32_t id) {
    hws_server* server = wl_resource_get_user_data(seat);
    struct wl_resource* touch =
            wl_resource_create(client, &wl_touch_interface, wl_resource_get_version(seat), id);
    if (touch == NULL) {
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(touch, &touch_implementation, server, touch_resource_destroy);
    wl_list_insert(&server->touches, wl_resource_get_link(touch));
}

/* Without the capability a client should not ask, but a request must still get
 * a live object: an inert one that never sends anything. */
static void seat_get_pointer(struct wl_client* client, struct wl_resource* seat, uint32_t id) {
    struct wl_resource* r =
            wl_resource_create(client, &wl_pointer_interface, wl_resource_get_version(seat), id);
    if (r == NULL) {
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(r, &pointer_implementation, NULL, NULL);
}

static void seat_get_keyboard(struct wl_client* client, struct wl_resource* seat, uint32_t id) {
    struct wl_resource* r =
            wl_resource_create(client, &wl_keyboard_interface, wl_resource_get_version(seat), id);
    if (r == NULL) {
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(r, &keyboard_implementation, NULL, NULL);
}

static const struct wl_seat_interface seat_implementation = {
        .get_pointer = seat_get_pointer,
        .get_keyboard = seat_get_keyboard,
        .get_touch = seat_get_touch,
        .release = resource_destroy_request,
};

static void bind_seat(struct wl_client* client, void* data, uint32_t version, uint32_t id) {
    hws_server* server = data;
    struct wl_resource* seat = wl_resource_create(client, &wl_seat_interface, (int)version, id);
    if (seat == NULL) {
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(seat, &seat_implementation, server, NULL);
    wl_seat_send_capabilities(seat, WL_SEAT_CAPABILITY_TOUCH);
    if (version >= WL_SEAT_NAME_SINCE_VERSION) {
        wl_seat_send_name(seat, "har");
    }
}

/* The touches the master sends to one client. wl_touch ids name the touch points of the seat
 * for a client, across its surfaces: slot i (the id) carries the master's pointer id ids[i] on
 * the zone zones[i] while zones[i] is set. */
struct hws_touch_client {
    struct wl_list link; /* hws_server.touch_clients */
    struct wl_client* client;
    struct wl_listener destroyed;
    int32_t ids[TOUCH_SLOTS];
    struct hws_zone* zones[TOUCH_SLOTS];
};

static void touch_client_destroyed(struct wl_listener* listener, void* data) {
    (void)data;
    struct hws_touch_client* tc = wl_container_of(listener, tc, destroyed);
    wl_list_remove(&tc->destroyed.link);
    wl_list_remove(&tc->link);
    free(tc);
}

/* The touch slots of `client`, made when `create`. NULL when it has none. */
static struct hws_touch_client* touch_client(hws_server* server, struct wl_client* client,
                                             bool create) {
    struct hws_touch_client* tc;
    wl_list_for_each(tc, &server->touch_clients, link) {
        if (tc->client == client) {
            return tc;
        }
    }
    if (!create) {
        return NULL;
    }
    tc = calloc(1, sizeof(*tc));
    if (tc == NULL) {
        ALOGE("out of memory for the touches of a client");
        return NULL;
    }
    tc->client = client;
    tc->destroyed.notify = touch_client_destroyed;
    wl_client_add_destroy_listener(client, &tc->destroyed);
    wl_list_insert(&server->touch_clients, &tc->link);
    return tc;
}

/* The client's slot that carries the master's pointer id, or -1. */
static int touch_slot_find(const struct hws_touch_client* tc, int32_t id) {
    for (int i = 0; i < TOUCH_SLOTS; i++) {
        if (tc->zones[i] != NULL && tc->ids[i] == id) {
            return i;
        }
    }
    return -1;
}

/* Ends every touch of the client, when it has any: wl_touch.cancel is for all of a client's
 * touch points, on all its surfaces. Not followed by frame. */
static void touch_client_cancel(hws_server* server, struct hws_touch_client* tc) {
    bool busy = false;
    for (int i = 0; i < TOUCH_SLOTS; i++) {
        busy |= tc->zones[i] != NULL;
        tc->zones[i] = NULL;
    }
    if (!busy) {
        return;
    }
    struct wl_resource* touch;
    wl_resource_for_each(touch, &server->touches) {
        if (wl_resource_get_client(touch) == tc->client) {
            wl_touch_send_cancel(touch);
        }
    }
}

/* A zone that goes away mid-touch: its client is told that its touches ended, as no up will
 * come for the surface. */
static void touch_zone_gone(struct hws_zone* zone) {
    struct hws_touch_client* tc;
    wl_list_for_each(tc, &zone->server->touch_clients, link) {
        for (int i = 0; i < TOUCH_SLOTS; i++) {
            if (tc->zones[i] == zone) {
                touch_client_cancel(zone->server, tc);
                break;
            }
        }
    }
}

/* Sends one touch event to every wl_touch of the zone's client: id < 0 is a cancel. */
static void touch_send(struct hws_zone* zone, uint32_t phase, int32_t id, double x, double y,
                       uint32_t time_ms) {
    if (zone->surface == NULL || zone->surface->resource == NULL) {
        return;
    }
    hws_server* server = zone->server;
    struct wl_resource* surface = zone->surface->resource;
    struct wl_client* owner = wl_resource_get_client(surface);
    wl_fixed_t fx = wl_fixed_from_double(x);
    wl_fixed_t fy = wl_fixed_from_double(y);
    struct wl_resource* touch;
    wl_resource_for_each(touch, &server->touches) {
        if (wl_resource_get_client(touch) != owner) {
            continue;
        }
        switch (phase) {
            case HWS_TOUCH_DOWN:
                wl_touch_send_down(touch, wl_display_next_serial(server->display), time_ms,
                                   surface, id, fx, fy);
                break;
            case HWS_TOUCH_MOTION:
                wl_touch_send_motion(touch, time_ms, id, fx, fy);
                break;
            case HWS_TOUCH_UP:
                wl_touch_send_up(touch, wl_display_next_serial(server->display), time_ms, id);
                break;
            default:
                /* cancel ends every touch of the client; it is not followed by frame */
                wl_touch_send_cancel(touch);
                continue;
        }
        wl_touch_send_frame(touch);
    }
}

/* The master's pointer ids are evdev tracking ids: they grow with every touch (295, 296,
 * ...), and a client that keeps 10 slots ignores them. A down takes the lowest slot free among
 * the client's touches, an up gives it back, a cancel gives back all of the client's. The
 * bridge sends every touch of a tag to each zone of the tag: a finger that is down on one zone
 * of a client already does not go to its other zones. */
void hws_zone_touch(hws_zone* zone, uint32_t phase, int32_t pointer_id, double x, double y,
                    uint32_t time_ms) {
    if (zone == NULL || zone->surface == NULL || zone->surface->resource == NULL) {
        return;
    }
    hws_server* server = zone->server;
    struct wl_client* client = wl_resource_get_client(zone->surface->resource);
    struct hws_touch_client* tc = touch_client(server, client, phase == HWS_TOUCH_DOWN);
    if (tc == NULL) {
        return;
    }
    if (phase == HWS_TOUCH_CANCEL) {
        touch_client_cancel(server, tc);
        wl_display_flush_clients(server->display);
        return;
    }
    int slot = touch_slot_find(tc, pointer_id);
    if (phase == HWS_TOUCH_DOWN) {
        if (slot >= 0) {
            return; /* down on another zone of this client already */
        }
        for (int i = 0; i < TOUCH_SLOTS && slot < 0; i++) {
            if (tc->zones[i] == NULL) {
                slot = i;
            }
        }
        if (slot < 0) {
            /* More fingers than slots: the client is told that its touches ended before the
             * slots start over. */
            ALOGW("wl_touch: no free slot for touch %d on zone %s, cancelling the others",
                  pointer_id, zone->tag);
            touch_client_cancel(server, tc);
            slot = 0;
        }
        tc->ids[slot] = pointer_id;
        tc->zones[slot] = zone;
    } else if (slot < 0 || tc->zones[slot] != zone) {
        return; /* a touch this zone did not get the down of */
    }
    if (phase == HWS_TOUCH_UP) {
        tc->zones[slot] = NULL;
    }
    touch_send(zone, phase, slot, x, y, time_ms);
    /* Input is latency bound: do not wait for the next pass of the event loop. */
    wl_display_flush_clients(server->display);
}

/* ------------------------------------------------------------------------- */
/* xdg-shell: ordinary Wayland apps (a browser) as zones                      */
/* ------------------------------------------------------------------------- */

/* A foreign client does not speak har_zone; it asks for a window with
 * xdg_wm_base and names itself with xdg_toplevel.set_app_id. At the first
 * commit the toplevel becomes a zone whose tag comes from the app_id map
 * (hws_map_app_id) or the default tag. From then on it is a zone like any
 * other: configure carries the node size, fullscreen and activated, so the
 * app draws no decorations. Popups are dismissed at once (no menus on the
 * panel), move/resize/minimize requests are ignored. */

static void xdg_destroy_request(struct wl_client* client, struct wl_resource* resource) {
    (void)client;
    wl_resource_destroy(resource);
}

/* -- xdg_positioner: kept only so popups can be created and dismissed -- */
static void pos_set_size(struct wl_client* c, struct wl_resource* r, int32_t w, int32_t h) {
    (void)c; (void)r; (void)w; (void)h;
}
static void pos_set_anchor_rect(struct wl_client* c, struct wl_resource* r, int32_t x, int32_t y,
                                int32_t w, int32_t h) {
    (void)c; (void)r; (void)x; (void)y; (void)w; (void)h;
}
static void pos_set_u32(struct wl_client* c, struct wl_resource* r, uint32_t v) {
    (void)c; (void)r; (void)v;
}
static void pos_set_offset(struct wl_client* c, struct wl_resource* r, int32_t x, int32_t y) {
    (void)c; (void)r; (void)x; (void)y;
}
static void pos_set_reactive(struct wl_client* c, struct wl_resource* r) {
    (void)c; (void)r;
}

static const struct xdg_positioner_interface positioner_implementation = {
        .destroy = xdg_destroy_request,
        .set_size = pos_set_size,
        .set_anchor_rect = pos_set_anchor_rect,
        .set_anchor = pos_set_u32,
        .set_gravity = pos_set_u32,
        .set_constraint_adjustment = pos_set_u32,
        .set_offset = pos_set_offset,
        .set_reactive = pos_set_reactive,
        .set_parent_size = pos_set_size,
        .set_parent_configure = pos_set_u32,
};

/* -- xdg_popup: dismissed right away -- */
static void popup_grab(struct wl_client* c, struct wl_resource* r, struct wl_resource* seat,
                       uint32_t serial) {
    (void)c; (void)r; (void)seat; (void)serial;
}
static void popup_reposition(struct wl_client* c, struct wl_resource* r,
                             struct wl_resource* positioner, uint32_t token) {
    (void)c; (void)r; (void)positioner; (void)token;
}

static const struct xdg_popup_interface popup_implementation = {
        .destroy = xdg_destroy_request,
        .grab = popup_grab,
        .reposition = popup_reposition,
};

static void popup_resource_destroy(struct wl_resource* resource) {
    struct hws_xdg* xdg = wl_resource_get_user_data(resource);
    if (xdg != NULL && xdg->popup == resource) {
        xdg->popup = NULL;
    }
}

/* -- xdg_toplevel -- */
static void toplevel_set_parent(struct wl_client* c, struct wl_resource* r,
                                struct wl_resource* parent) {
    (void)c; (void)r; (void)parent;
}
static void toplevel_set_title(struct wl_client* c, struct wl_resource* r, const char* title) {
    (void)c; (void)r; (void)title;
}
static void toplevel_set_app_id(struct wl_client* client, struct wl_resource* resource,
                                const char* app_id) {
    (void)client;
    struct hws_xdg* xdg = wl_resource_get_user_data(resource);
    if (xdg == NULL || app_id == NULL) {
        return;
    }
    strncpy(xdg->app_id, app_id, HWS_MAX_TAG - 1);
    xdg->app_id[HWS_MAX_TAG - 1] = '\0';
}
static void toplevel_show_window_menu(struct wl_client* c, struct wl_resource* r,
                                      struct wl_resource* seat, uint32_t serial, int32_t x,
                                      int32_t y) {
    (void)c; (void)r; (void)seat; (void)serial; (void)x; (void)y;
}
static void toplevel_move(struct wl_client* c, struct wl_resource* r, struct wl_resource* seat,
                          uint32_t serial) {
    (void)c; (void)r; (void)seat; (void)serial;
}
static void toplevel_resize(struct wl_client* c, struct wl_resource* r, struct wl_resource* seat,
                            uint32_t serial, uint32_t edges) {
    (void)c; (void)r; (void)seat; (void)serial; (void)edges;
}
static void toplevel_set_size(struct wl_client* c, struct wl_resource* r, int32_t w, int32_t h) {
    (void)c; (void)r; (void)w; (void)h;
}
static void toplevel_no_arg(struct wl_client* c, struct wl_resource* r) {
    (void)c; (void)r;
}
static void toplevel_set_fullscreen(struct wl_client* c, struct wl_resource* r,
                                    struct wl_resource* output) {
    (void)c; (void)r; (void)output;
}

static const struct xdg_toplevel_interface toplevel_implementation = {
        .destroy = xdg_destroy_request,
        .set_parent = toplevel_set_parent,
        .set_title = toplevel_set_title,
        .set_app_id = toplevel_set_app_id,
        .show_window_menu = toplevel_show_window_menu,
        .move = toplevel_move,
        .resize = toplevel_resize,
        .set_max_size = toplevel_set_size,
        .set_min_size = toplevel_set_size,
        .set_maximized = toplevel_no_arg,
        .unset_maximized = toplevel_no_arg,
        .set_fullscreen = toplevel_set_fullscreen,
        .unset_fullscreen = toplevel_no_arg,
        .set_minimized = toplevel_no_arg,
};

/* The zone this xdg surface is shown in, or NULL. */
static struct hws_zone* xdg_zone(struct hws_xdg* xdg) {
    return xdg->surface != NULL ? xdg->surface->zone : NULL;
}

static void toplevel_resource_destroy(struct wl_resource* resource) {
    struct hws_xdg* xdg = wl_resource_get_user_data(resource);
    if (xdg == NULL) {
        return;
    }
    xdg->toplevel = NULL;
    /* A new xdg_toplevel of this xdg_surface becomes a zone at its own first commit. */
    xdg->bound_once = 0;
    xdg->app_id[0] = '\0';
    struct hws_zone* zone = xdg_zone(xdg);
    if (zone != NULL && zone->xdg == xdg) {
        zone->xdg = NULL;
        zone_unbind(zone);
        zone_try_free(zone);
    }
}

static void xdg_send_configure(struct hws_xdg* xdg, int32_t width, int32_t height) {
    if (xdg->toplevel == NULL || xdg->resource == NULL) {
        return;
    }
    struct wl_array states;
    wl_array_init(&states);
    uint32_t* st = wl_array_add(&states, 2 * sizeof(uint32_t));
    if (st != NULL) {
        st[0] = XDG_TOPLEVEL_STATE_FULLSCREEN;
        st[1] = XDG_TOPLEVEL_STATE_ACTIVATED;
    }
    xdg_toplevel_send_configure(xdg->toplevel, width, height, &states);
    wl_array_release(&states);
    xdg_surface_send_configure(xdg->resource, wl_display_next_serial(xdg->server->display));
}

static const char* xdg_tag_for(hws_server* server, const char* app_id) {
    for (size_t i = 0; i < server->num_xdg_maps; i++) {
        if (strcmp(server->xdg_app_ids[i], app_id) == 0) {
            return server->xdg_tags[i];
        }
    }
    return server->xdg_default_tag[0] != '\0' ? server->xdg_default_tag : NULL;
}

static void xdg_bind_zone(struct hws_xdg* xdg) {
    if (xdg->bound_once || xdg->toplevel == NULL || xdg->surface == NULL) {
        return;
    }
    xdg->bound_once = 1;
    hws_server* server = xdg->server;
    const char* tag = xdg_tag_for(server, xdg->app_id);
    if (tag == NULL) {
        ALOGW("xdg toplevel app_id=\"%s\": no zone for it, not shown", xdg->app_id);
        /* Still configure: a client waits for it before drawing. */
        xdg_send_configure(xdg, 0, 0);
        return;
    }
    struct hws_zone* zone = calloc(1, sizeof(*zone));
    if (zone == NULL) {
        wl_client_post_no_memory(wl_resource_get_client(xdg->resource));
        return;
    }
    zone->server = server;
    zone->surface = xdg->surface;
    zone->xdg = xdg;
    strncpy(zone->tag, tag, HWS_MAX_TAG - 1);
    wl_list_init(&zone->frame_callbacks);
    wl_list_insert(&server->zones, &zone->link);
    xdg->surface->zone = zone;

    hws_event* ev = new_event(server, HWS_EVENT_ZONE_BOUND);
    if (ev == NULL) {
        wl_client_post_no_memory(wl_resource_get_client(xdg->resource));
        return;
    }
    ev->zone = zone;
    strncpy(ev->tag, zone->tag, HWS_MAX_TAG - 1);
    ALOGI("xdg toplevel app_id=\"%s\" -> zone %s", xdg->app_id, zone->tag);
    /* The node size follows from the bridge (hws_zone_configure) once the scene
     * is known; until then 0x0 lets the client pick its own size. */
    xdg_send_configure(xdg, 0, 0);
}

/* -- xdg_surface -- */

/* True when `xdg` may take a role object of type `role`. Otherwise the error is posted: an
 * xdg_surface has one role object at a time, and keeps the type of its first one. */
static bool xdg_take_role(struct hws_xdg* xdg, enum hws_xdg_role role) {
    if (xdg->toplevel != NULL || xdg->popup != NULL ||
        (xdg->role != HWS_XDG_ROLE_NONE && xdg->role != role)) {
        wl_resource_post_error(xdg->resource, XDG_SURFACE_ERROR_ALREADY_CONSTRUCTED,
                               "xdg_surface already has a role object");
        return false;
    }
    return true;
}

static void xdg_surface_get_toplevel(struct wl_client* client, struct wl_resource* resource,
                                     uint32_t id) {
    struct hws_xdg* xdg = wl_resource_get_user_data(resource);
    if (!xdg_take_role(xdg, HWS_XDG_ROLE_TOPLEVEL)) {
        return;
    }
    struct wl_resource* toplevel = wl_resource_create(client, &xdg_toplevel_interface,
                                                      wl_resource_get_version(resource), id);
    if (toplevel == NULL) {
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(toplevel, &toplevel_implementation, xdg,
                                   toplevel_resource_destroy);
    xdg->role = HWS_XDG_ROLE_TOPLEVEL;
    xdg->toplevel = toplevel;
}

static void xdg_surface_get_popup(struct wl_client* client, struct wl_resource* resource,
                                  uint32_t id, struct wl_resource* parent,
                                  struct wl_resource* positioner) {
    (void)parent;
    (void)positioner;
    struct hws_xdg* xdg = wl_resource_get_user_data(resource);
    if (!xdg_take_role(xdg, HWS_XDG_ROLE_POPUP)) {
        return;
    }
    struct wl_resource* popup = wl_resource_create(client, &xdg_popup_interface,
                                                   wl_resource_get_version(resource), id);
    if (popup == NULL) {
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(popup, &popup_implementation, xdg, popup_resource_destroy);
    xdg->role = HWS_XDG_ROLE_POPUP;
    xdg->popup = popup;
    /* Not shown: tell the client the popup is gone. */
    xdg_popup_send_popup_done(popup);
}

static void xdg_surface_set_window_geometry(struct wl_client* c, struct wl_resource* r, int32_t x,
                                            int32_t y, int32_t w, int32_t h) {
    (void)c; (void)r; (void)x; (void)y; (void)w; (void)h;
}

static void xdg_surface_ack_configure(struct wl_client* c, struct wl_resource* r,
                                      uint32_t serial) {
    (void)c; (void)r; (void)serial;
}

static const struct xdg_surface_interface xdg_surface_implementation = {
        .destroy = xdg_destroy_request,
        .get_toplevel = xdg_surface_get_toplevel,
        .get_popup = xdg_surface_get_popup,
        .set_window_geometry = xdg_surface_set_window_geometry,
        .ack_configure = xdg_surface_ack_configure,
};

static void xdg_surface_resource_destroy(struct wl_resource* resource) {
    struct hws_xdg* xdg = wl_resource_get_user_data(resource);
    if (xdg == NULL) {
        return;
    }
    /* The role object must go first, but a disconnecting client destroys its objects in any
     * order: release the zone now and detach the role object, so that its requests and its
     * destructor later find no xdg_surface instead of freed memory. (The destructor clears
     * xdg->toplevel, hence the copy.) */
    if (xdg->toplevel != NULL) {
        struct wl_resource* toplevel = xdg->toplevel;
        toplevel_resource_destroy(toplevel);
        wl_resource_set_user_data(toplevel, NULL);
    }
    if (xdg->popup != NULL) {
        wl_resource_set_user_data(xdg->popup, NULL);
        xdg->popup = NULL;
    }
    if (xdg->surface != NULL) {
        xdg->surface->xdg = NULL;
    }
    free(xdg);
}

/* The wl_surface went first: the role object outlives it until destroyed. */
static void xdg_surface_gone(struct hws_xdg* xdg) {
    xdg->surface = NULL;
}

/* -- xdg_wm_base -- */
static void wm_base_create_positioner(struct wl_client* client, struct wl_resource* resource,
                                      uint32_t id) {
    struct wl_resource* pos = wl_resource_create(client, &xdg_positioner_interface,
                                                 wl_resource_get_version(resource), id);
    if (pos == NULL) {
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(pos, &positioner_implementation, NULL, NULL);
}

static void wm_base_get_xdg_surface(struct wl_client* client, struct wl_resource* resource,
                                    uint32_t id, struct wl_resource* surface_resource) {
    hws_server* server = wl_resource_get_user_data(resource);
    struct hws_surface* surface = wl_resource_get_user_data(surface_resource);
    if (surface == NULL || surface->xdg != NULL || surface->zone != NULL) {
        wl_resource_post_error(resource, XDG_WM_BASE_ERROR_ROLE, "surface already has a role");
        return;
    }
    struct hws_xdg* xdg = calloc(1, sizeof(*xdg));
    if (xdg == NULL) {
        wl_client_post_no_memory(client);
        return;
    }
    xdg->resource = wl_resource_create(client, &xdg_surface_interface,
                                       wl_resource_get_version(resource), id);
    if (xdg->resource == NULL) {
        free(xdg);
        wl_client_post_no_memory(client);
        return;
    }
    xdg->server = server;
    xdg->surface = surface;
    surface->xdg = xdg;
    wl_resource_set_implementation(xdg->resource, &xdg_surface_implementation, xdg,
                                   xdg_surface_resource_destroy);
}

static void wm_base_pong(struct wl_client* c, struct wl_resource* r, uint32_t serial) {
    (void)c; (void)r; (void)serial;
}

static const struct xdg_wm_base_interface wm_base_implementation = {
        .destroy = xdg_destroy_request,
        .create_positioner = wm_base_create_positioner,
        .get_xdg_surface = wm_base_get_xdg_surface,
        .pong = wm_base_pong,
};

static void bind_xdg_wm_base(struct wl_client* client, void* data, uint32_t version, uint32_t id) {
    struct wl_resource* r = wl_resource_create(client, &xdg_wm_base_interface, (int)version, id);
    if (r == NULL) {
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(r, &wm_base_implementation, data, NULL);
}

/* -- wl_output: the panel, so apps know its size and scale -- */
static void output_release(struct wl_client* client, struct wl_resource* resource) {
    (void)client;
    wl_resource_destroy(resource);
}

static const struct wl_output_interface output_implementation = {
        .release = output_release,
};

static void bind_output(struct wl_client* client, void* data, uint32_t version, uint32_t id) {
    hws_server* server = data;
    struct wl_resource* r = wl_resource_create(client, &wl_output_interface, (int)version, id);
    if (r == NULL) {
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(r, &output_implementation, server, NULL);
    wl_output_send_geometry(r, 0, 0, 0, 0, WL_OUTPUT_SUBPIXEL_UNKNOWN, "HAR", "panel",
                            WL_OUTPUT_TRANSFORM_NORMAL);
    wl_output_send_mode(r, WL_OUTPUT_MODE_CURRENT | WL_OUTPUT_MODE_PREFERRED,
                        server->output_width, server->output_height, 60000);
    if (version >= WL_OUTPUT_SCALE_SINCE_VERSION) {
        wl_output_send_scale(r, 1);
    }
    if (version >= WL_OUTPUT_DONE_SINCE_VERSION) {
        wl_output_send_done(r);
    }
}

int hws_map_app_id(hws_server* server, const char* app_id, const char* tag) {
    if (server == NULL || app_id == NULL || tag == NULL || strlen(app_id) >= HWS_MAX_TAG ||
        strlen(tag) >= HWS_MAX_TAG) {
        return -EINVAL;
    }
    if (server->num_xdg_maps == MAX_XDG_MAPS) {
        return -ENOSPC;
    }
    strcpy(server->xdg_app_ids[server->num_xdg_maps], app_id);
    strcpy(server->xdg_tags[server->num_xdg_maps], tag);
    server->num_xdg_maps++;
    return 0;
}

int hws_set_default_xdg_tag(hws_server* server, const char* tag) {
    if (server == NULL) {
        return -EINVAL;
    }
    if (tag == NULL) {
        server->xdg_default_tag[0] = '\0';
        return 0;
    }
    if (strlen(tag) >= HWS_MAX_TAG) {
        return -EINVAL;
    }
    strcpy(server->xdg_default_tag, tag);
    return 0;
}

void hws_set_output_size(hws_server* server, int32_t width, int32_t height) {
    if (server != NULL && width > 0 && height > 0) {
        server->output_width = width;
        server->output_height = height;
    }
}

/* ------------------------------------------------------------------------- */
/* wl_drm: which GPU to use, for Mesa EGL clients                             */
/* ------------------------------------------------------------------------- */

/* Mesa's Wayland EGL finds its device from zwp_linux_dmabuf v4 feedback or,
 * failing that, from wl_drm.device. The tree's linux-dmabuf is v3, so without
 * this global a browser's EGL renders in software on the CPU. Mesa sends a
 * buffer whose image has no explicit modifier with create_prime_buffer here;
 * the others come through zwp_linux_dmabuf_v1. */

static void drm_authenticate(struct wl_client* client, struct wl_resource* resource, uint32_t id) {
    (void)client;
    (void)id;
    /* A render node needs no DRM authentication. */
    wl_drm_send_authenticated(resource);
}

static void drm_create_buffer(struct wl_client* c, struct wl_resource* r, uint32_t id,
                              uint32_t name, int32_t w, int32_t h, uint32_t stride,
                              uint32_t format) {
    (void)c; (void)id; (void)name; (void)w; (void)h; (void)stride; (void)format;
    wl_resource_post_error(r, WL_DRM_ERROR_INVALID_NAME, "flink names are not supported");
}

static void drm_create_planar_buffer(struct wl_client* c, struct wl_resource* r, uint32_t id,
                                     uint32_t name, int32_t w, int32_t h, uint32_t format,
                                     int32_t o0, int32_t s0, int32_t o1, int32_t s1, int32_t o2,
                                     int32_t s2) {
    (void)c; (void)id; (void)name; (void)w; (void)h; (void)format;
    (void)o0; (void)s0; (void)o1; (void)s1; (void)o2; (void)s2;
    wl_resource_post_error(r, WL_DRM_ERROR_INVALID_NAME, "flink names are not supported");
}

/* Mesa sends a buffer here instead of through zwp_linux_dmabuf_v1 when its
 * image has no explicit modifier: one dmabuf plane, implicit layout. It
 * becomes the same hws_buffer a single-plane dmabuf would. */
static void drm_create_prime_buffer(struct wl_client* client, struct wl_resource* resource,
                                    uint32_t id, int32_t fd, int32_t w, int32_t h, uint32_t format,
                                    int32_t o0, int32_t s0, int32_t o1, int32_t s1, int32_t o2,
                                    int32_t s2) {
    (void)o1; (void)s1; (void)o2; (void)s2; /* RGB formats: one plane */
    struct hws_params params;
    memset(&params, 0, sizeof(params));
    params.server = wl_resource_get_user_data(resource);
    params.resource = resource; /* errors go to the wl_drm object */
    for (uint32_t i = 0; i < HWS_MAX_PLANES; i++) {
        params.planes[i].fd = -1;
    }
    params.planes[0].fd = fd; /* ownership passes to the buffer (or is closed below) */
    params.planes[0].offset = (uint32_t)o0;
    params.planes[0].stride = (uint32_t)s0;
    params.plane_set[0] = 1;
    params.modifier = HWS_MODIFIER_INVALID;
    params.modifier_set = 1;
    params.wl_drm = 1;
    if (params_make_buffer(client, &params, id, w, h, format, 0) == NULL) {
        close_fd(&params.planes[0].fd);
    }
}

static const struct wl_drm_interface drm_implementation = {
        .authenticate = drm_authenticate,
        .create_buffer = drm_create_buffer,
        .create_planar_buffer = drm_create_planar_buffer,
        .create_prime_buffer = drm_create_prime_buffer,
};

static void bind_drm(struct wl_client* client, void* data, uint32_t version, uint32_t id) {
    hws_server* server = data;
    struct wl_resource* r = wl_resource_create(client, &wl_drm_interface, (int)version, id);
    if (r == NULL) {
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(r, &drm_implementation, server, NULL);
    wl_drm_send_device(r, server->render_node);
    /* WL_DRM_FORMAT_* are the DRM fourccs. */
    for (size_t i = 0; i < server->num_formats; i++) {
        int seen = 0;
        for (size_t j = 0; j < i; j++) {
            seen |= server->formats[j].fourcc == server->formats[i].fourcc;
        }
        if (!seen) {
            wl_drm_send_format(r, server->formats[i].fourcc);
        }
    }
    if (version >= 2) {
        wl_drm_send_capabilities(r, WL_DRM_CAPABILITY_PRIME);
    }
}

void hws_set_render_node(hws_server* server, const char* path) {
    if (server != NULL && path != NULL && strlen(path) < sizeof(server->render_node)) {
        strcpy(server->render_node, path);
    }
}

/* ------------------------------------------------------------------------- */
/* Server lifecycle                                                           */
/* ------------------------------------------------------------------------- */

static hws_server* server_alloc(void) {
    hws_server* server = calloc(1, sizeof(*server));
    if (server == NULL) {
        return NULL;
    }
    wl_list_init(&server->events);
    wl_list_init(&server->surfaces);
    wl_list_init(&server->zones);
    wl_list_init(&server->buffers);
    wl_list_init(&server->touches);
    wl_list_init(&server->touch_clients);
    server->next_buffer_serial = 1;
    server->output_width = 1920;
    server->output_height = 1080;
    strcpy(server->render_node, DEFAULT_RENDER_NODE);
    server->display = wl_display_create();
    if (server->display == NULL) {
        ALOGE("wl_display_create failed");
        free(server);
        return NULL;
    }
    server->loop = wl_display_get_event_loop(server->display);
    server->idle_timer = wl_event_loop_add_timer(server->loop, idle_timer_fired, server);
    if (server->idle_timer == NULL) {
        ALOGE("wl_event_loop_add_timer failed");
        wl_display_destroy(server->display);
        free(server);
        return NULL;
    }
    return server;
}

static int server_add_globals(hws_server* server) {
    if (wl_display_init_shm(server->display) != 0) {
        ALOGE("wl_display_init_shm failed");
        return -ENOMEM;
    }
    /* ARGB/XRGB8888 are implied; RGBA byte order is what glReadPixels produces. */
    wl_display_add_shm_format(server->display, DRM_FOURCC_ABGR8888);
    wl_display_add_shm_format(server->display, DRM_FOURCC_XBGR8888);
    server->compositor_global = wl_global_create(server->display, &wl_compositor_interface,
                                                 COMPOSITOR_VERSION, server, bind_compositor);
    server->dmabuf_global = wl_global_create(server->display, &zwp_linux_dmabuf_v1_interface,
                                             DMABUF_VERSION, server, bind_dmabuf);
    server->sync_global =
            wl_global_create(server->display, &zwp_linux_explicit_synchronization_v1_interface,
                             SYNC_VERSION, server, bind_sync);
    server->zone_manager_global = wl_global_create(server->display, &har_zone_manager_interface,
                                                   HAR_ZONE_VERSION, server, bind_zone_manager);
    server->seat_global =
            wl_global_create(server->display, &wl_seat_interface, SEAT_VERSION, server, bind_seat);
    server->xdg_global = wl_global_create(server->display, &xdg_wm_base_interface,
                                          XDG_WM_BASE_VERSION, server, bind_xdg_wm_base);
    server->output_global = wl_global_create(server->display, &wl_output_interface,
                                             OUTPUT_VERSION, server, bind_output);
    server->drm_global =
            wl_global_create(server->display, &wl_drm_interface, WL_DRM_VERSION, server, bind_drm);
    if (server->compositor_global == NULL || server->dmabuf_global == NULL ||
        server->sync_global == NULL || server->zone_manager_global == NULL ||
        server->seat_global == NULL || server->xdg_global == NULL ||
        server->output_global == NULL || server->drm_global == NULL) {
        ALOGE("wl_global_create failed");
        return -ENOMEM;
    }
    return 0;
}

hws_server* hws_create(const char* name) {
    hws_server* server = server_alloc();
    if (server == NULL) {
        return NULL;
    }
    const char* socket_name = name != NULL ? name : "wayland-0";
    if (wl_display_add_socket(server->display, socket_name) != 0) {
        ALOGE("wl_display_add_socket(%s) failed: %s (is XDG_RUNTIME_DIR set?)", socket_name,
              strerror(errno));
        hws_destroy(server);
        return NULL;
    }
    if (server_add_globals(server) != 0) {
        hws_destroy(server);
        return NULL;
    }
    ALOGI("serving on socket %s", socket_name);
    return server;
}

hws_server* hws_create_fd(int listen_fd) {
    hws_server* server = server_alloc();
    if (server == NULL) {
        close(listen_fd);
        return NULL;
    }
    if (wl_display_add_socket_fd(server->display, listen_fd) != 0) {
        ALOGE("wl_display_add_socket_fd(%d) failed: %s", listen_fd, strerror(errno));
        close(listen_fd);
        hws_destroy(server);
        return NULL;
    }
    if (server_add_globals(server) != 0) {
        hws_destroy(server);
        return NULL;
    }
    ALOGI("serving on fd %d", listen_fd);
    return server;
}

void hws_destroy(hws_server* server) {
    if (server == NULL) {
        return;
    }
    /* Disconnecting clients runs every resource destructor, which queues
     * events; drop the queue afterwards, with any fence fds in it. */
    wl_display_destroy_clients(server->display);
    hws_event ev;
    while (hws_next_event(server, &ev)) {
        close_fd(&ev.acquire_fence_fd);
    }
    /* Zones and buffers whose events were just drained are freed by
     * hws_next_event; anything left has no resource and no event. */
    struct hws_zone* z;
    struct hws_zone* ztmp;
    wl_list_for_each_safe(z, ztmp, &server->zones, link) {
        wl_list_remove(&z->link);
        free(z);
    }
    struct hws_buffer* b;
    struct hws_buffer* btmp;
    wl_list_for_each_safe(b, btmp, &server->buffers, link) {
        buffer_close_fds(b);
        wl_list_remove(&b->link);
        free(b);
    }
    if (server->idle_timer != NULL) {
        wl_event_source_remove(server->idle_timer);
    }
    if (server->display != NULL) {
        wl_display_destroy(server->display); /* destroys the globals too */
    }
    free(server->formats);
    free(server);
}

int hws_add_format(hws_server* server, uint32_t fourcc, uint64_t modifier) {
    for (size_t i = 0; i < server->num_formats; i++) {
        if (server->formats[i].fourcc == fourcc && server->formats[i].modifier == modifier) {
            return 0;
        }
    }
    if (server->num_formats == server->cap_formats) {
        size_t cap = server->cap_formats == 0 ? 16 : server->cap_formats * 2;
        struct hws_format* grown = realloc(server->formats, cap * sizeof(*grown));
        if (grown == NULL) {
            return -ENOMEM;
        }
        server->formats = grown;
        server->cap_formats = cap;
    }
    server->formats[server->num_formats].fourcc = fourcc;
    server->formats[server->num_formats].modifier = modifier;
    server->num_formats++;
    return 0;
}

int hws_get_fd(const hws_server* server) {
    return wl_event_loop_get_fd(server->loop);
}

int hws_dispatch(hws_server* server, int timeout_ms) {
    if (wl_event_loop_dispatch(server->loop, timeout_ms) != 0) {
        int err = errno != 0 ? errno : EIO;
        if (err == EINTR) {
            /* A signal ended the wait: nothing failed. */
            wl_display_flush_clients(server->display);
            return 0;
        }
        ALOGE("wl_event_loop_dispatch failed: %s", strerror(err));
        return -err;
    }
    wl_display_flush_clients(server->display);
    return 0;
}

void hws_flush(hws_server* server) {
    wl_display_flush_clients(server->display);
}

int hws_next_event(hws_server* server, hws_event* out) {
    if (wl_list_empty(&server->events)) {
        return 0;
    }
    struct event_node* node = wl_container_of(server->events.next, node, link);
    wl_list_remove(&node->link);
    *out = node->ev;
    free(node);
    /* The caller holds the last reference to an unbound zone or a destroyed
     * buffer only until it has seen this event. */
    if (out->type == HWS_EVENT_ZONE_UNBOUND && out->zone != NULL) {
        out->zone->unbound_drained = 1;
        zone_try_free(out->zone);
    } else if (out->type == HWS_EVENT_BUFFER_DESTROYED && out->buffer != NULL) {
        out->buffer->destroy_drained = 1;
        buffer_try_free(out->buffer);
    }
    return 1;
}

/* ------------------------------------------------------------------------- */
/* Zone and buffer operations                                                 */
/* ------------------------------------------------------------------------- */

void hws_zone_set_user_data(hws_zone* zone, void* data) {
    zone->user_data = data;
}

void* hws_zone_get_user_data(const hws_zone* zone) {
    return zone->user_data;
}

void hws_buffer_set_user_data(hws_buffer* buffer, void* data) {
    buffer->user_data = data;
}

void* hws_buffer_get_user_data(const hws_buffer* buffer) {
    return buffer->user_data;
}

const char* hws_zone_tag(const hws_zone* zone) {
    return zone->tag;
}

void hws_zone_configure(hws_zone* zone, int32_t width, int32_t height) {
    if (zone->resource != NULL) {
        har_zone_send_configure(zone->resource, width, height);
    }
    if (zone->xdg != NULL) {
        xdg_send_configure(zone->xdg, width, height);
    }
}

void hws_zone_set_visible(hws_zone* zone, uint32_t state) {
    if (zone->resource != NULL) {
        har_zone_send_visible(zone->resource, state ? 1u : 0u);
    }
}

void hws_zone_frame_done(hws_zone* zone, uint32_t time_ms) {
    send_done_and_destroy(&zone->frame_callbacks, time_ms);
}


void hws_buffer_get_info(const hws_buffer* buffer, hws_buffer_info* out) {
    *out = buffer->info;
}

int32_t hws_buffer_shm_read(hws_buffer* buffer, void* dst, uint32_t dst_len) {
    if (buffer->info.kind != HWS_BUFFER_SHM || buffer->resource == NULL) {
        return -1;
    }
    struct wl_shm_buffer* shm = wl_shm_buffer_get(buffer->resource);
    if (shm == NULL) {
        return -1;
    }
    uint32_t size = buffer->info.planes[0].stride * buffer->info.height;
    if (size > dst_len) {
        size = dst_len;
    }
    wl_shm_buffer_begin_access(shm);
    memcpy(dst, wl_shm_buffer_get_data(shm), size);
    wl_shm_buffer_end_access(shm);
    return (int32_t)size;
}

void hws_buffer_release(hws_buffer* buffer, int release_fence_fd) {
    if (buffer->released || buffer->resource == NULL) {
        close_fd(&release_fence_fd);
        return;
    }
    buffer_send_release(buffer, release_fence_fd);
}
