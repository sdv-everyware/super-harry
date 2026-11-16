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

#ifndef HAR_WAYLAND_CLIENT_H
#define HAR_WAYLAND_CLIENT_H

/*
 * Thin C shim over libwayland-client for the HAR wayland_surface backend.
 *
 * libwayland's generated client API is static inline functions over varargs
 * marshalling, which bindgen cannot expose to Rust. This header is the whole
 * surface the Rust side needs: connect, bind a zone, register dmabuf buffers,
 * present with a fence, and pump events. It deliberately includes nothing
 * from Wayland so that bindgen only needs <stdint.h>.
 *
 * Threading: every function must be called from one thread, the thread that
 * owns the GL context of the zone. The input thread (hwc_input_start) reads
 * the same connection for the touch events, with libwayland's prepare_read
 * and read_events, which let two threads read one connection. What it reads
 * for this thread is dispatched by this thread's next hwc_dispatch_*.
 */

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct hwc_connection hwc_connection;
typedef struct hwc_zone hwc_zone;
typedef struct hwc_buffer hwc_buffer;

/* Server globals found at connect time. */
#define HWC_CAP_DMABUF 1u        /* zwp_linux_dmabuf_v1 */
#define HWC_CAP_EXPLICIT_SYNC 2u /* zwp_linux_explicit_synchronization_v1 */
#define HWC_CAP_HAR_ZONE 4u      /* har_zone_manager */
#define HWC_CAP_SHM 8u           /* wl_shm: CPU buffers, used when dmabuf import fails */

/* DRM_FORMAT_MOD_INVALID: "no modifier known", as libdrm defines it. */
#define HWC_MODIFIER_INVALID 0x00ffffffffffffffULL

/*
 * Connects to the Wayland socket `name` (NULL: $WAYLAND_DISPLAY, then
 * "wayland-0"), binds the globals and waits for the dmabuf format list.
 * Returns NULL if the connection fails or a required global is missing
 * (wl_compositor, zwp_linux_dmabuf_v1, har_zone_manager).
 */
hwc_connection* hwc_connect(const char* name);
void hwc_disconnect(hwc_connection* conn);

/* Bitmask of HWC_CAP_*. */
uint32_t hwc_capabilities(const hwc_connection* conn);

/* Socket fd, for callers that want to poll it themselves. */
int hwc_get_fd(const hwc_connection* conn);

/*
 * Modifiers the server advertised for `fourcc`. Writes up to `max` entries
 * and returns the number advertised (which may exceed `max`). A server that
 * speaks dmabuf v1/v2 only reports HWC_MODIFIER_INVALID.
 */
uint32_t hwc_modifiers_for_format(const hwc_connection* conn, uint32_t fourcc,
                                  uint64_t* out, uint32_t max);

/*
 * Creates a wl_surface, binds it to the document node `tag` and, when the
 * server supports it, attaches explicit synchronization. `width`/`height`
 * are the size the client intends to render; the server answers with
 * configure (see hwc_zone_take_configure).
 */
hwc_zone* hwc_zone_create(hwc_connection* conn, const char* tag, uint32_t width,
                          uint32_t height);
void hwc_zone_destroy(hwc_zone* zone);

/*
 * Returns 1 and writes the size if a configure event arrived since the last
 * call, 0 otherwise.
 */
int hwc_zone_take_configure(hwc_zone* zone, uint32_t* width, uint32_t* height);

/* 1 visible, 0 hidden, -1 if the server never said. */
int hwc_zone_visible(const hwc_zone* zone);

/* 1 between a present and the server's frame.done for it. */
int hwc_zone_frame_pending(const hwc_zone* zone);

/*
 * Registers one single-plane dmabuf as a wl_buffer. The caller keeps
 * ownership of `dmabuf_fd` (libwayland duplicates it while marshalling).
 * `modifier` is the DRM format modifier of the buffer, HWC_MODIFIER_INVALID
 * if unknown; it must be one the server advertised for `fourcc`.
 */
hwc_buffer* hwc_buffer_create(hwc_connection* conn, int dmabuf_fd, uint32_t width,
                              uint32_t height, uint32_t fourcc, uint32_t stride,
                              uint32_t offset, uint64_t modifier);
void hwc_buffer_destroy(hwc_buffer* buffer);

/* 1 if the server accepts wl_shm buffers of DRM fourcc `fourcc`. */
int hwc_shm_supports(const hwc_connection* conn, uint32_t fourcc);

/*
 * Creates a wl_shm buffer of `width` x `height` with the given DRM fourcc and row
 * stride in bytes, backed by anonymous shared memory the shim allocates. The
 * pixels are reachable through hwc_buffer_map until hwc_buffer_destroy. Used
 * when the GL driver cannot import dmabufs (a virtual GPU): the client renders
 * offscreen and copies the rows in. Row 0 is the top row.
 */
hwc_buffer* hwc_shm_buffer_create(hwc_connection* conn, uint32_t width, uint32_t height,
                                  uint32_t fourcc, uint32_t stride);

/* Pixel memory of a wl_shm buffer, NULL for a dmabuf one. Size is stride * height. */
void* hwc_buffer_map(const hwc_buffer* buffer);

/* 1 from present until the server released the buffer. */
int hwc_buffer_is_busy(const hwc_buffer* buffer);

/*
 * Release fence the server sent with the last release, or -1. Ownership of
 * the fd passes to the caller; a second call returns -1.
 */
int hwc_buffer_take_release_fence(hwc_buffer* buffer);

/*
 * Presents `buffer` on `zone`: acquire fence, attach, full damage, frame
 * request, commit, flush. Ownership of `acquire_fence_fd` passes to the
 * shim; pass -1 when the rendering is already complete. Without explicit
 * sync support on the server the shim waits for the fence on the CPU.
 * Returns 0, -EBUSY if the buffer is still held by the server, or a negative
 * errno on a connection error.
 */
int hwc_zone_present(hwc_zone* zone, hwc_buffer* buffer, int acquire_fence_fd);

/*
 * Event pump. Reads and dispatches what the server sent, without blocking
 * (`hwc_dispatch_pending`) or waiting up to `timeout_ms` for something to
 * arrive (`hwc_dispatch_timeout`). Events read already (by the input thread)
 * are dispatched without a wait. Returns 0 when events were dispatched, 1 on
 * timeout, a negative errno when the connection is broken.
 */
int hwc_dispatch_pending(hwc_connection* conn);
int hwc_dispatch_timeout(hwc_connection* conn, int timeout_ms);

/* Flushes requests and waits until the server has processed them. */
int hwc_roundtrip(hwc_connection* conn);

/* Touch input from the master's wl_seat. */
#define HWC_TOUCH_DOWN 0u
#define HWC_TOUCH_MOTION 1u
#define HWC_TOUCH_UP 2u
#define HWC_TOUCH_CANCEL 3u
/* Fingers tracked at once; higher wl_touch ids are dropped. */
#define HWC_MAX_TOUCH_POINTS 10

/*
 * One touch point in the zone's own pixels (0,0 = top left of the zone). Called
 * on the input thread, never on the renderer's; up and cancel repeat the last
 * position of the finger. Cancel is sent for every id.
 */
typedef void (*hwc_touch_cb)(void* user, uint32_t phase, int32_t id, double x, double y);

/*
 * Starts the input thread: it reads the connection for wl_seat/wl_touch events
 * (a queue of their own) and calls `cb` for each touch point. The thread ends in
 * hwc_disconnect. Returns 0, -ENOTSUP when the master offers no wl_seat,
 * -EALREADY when started before, or a negative errno.
 */
int hwc_input_start(hwc_connection* conn, hwc_touch_cb cb, void* user);

#ifdef __cplusplus
}
#endif

#endif /* HAR_WAYLAND_CLIENT_H */
