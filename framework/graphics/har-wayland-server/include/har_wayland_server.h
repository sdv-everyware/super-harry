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

#ifndef HAR_WAYLAND_SERVER_H
#define HAR_WAYLAND_SERVER_H

/*
 * Thin C shim over libwayland-server for the HAR master.
 *
 * The master harry is the Wayland server of the multi-process display design:
 * clients submit dmabuf buffers, the master draws each one into a node of its
 * own document. This shim owns the wl_display, the globals and every protocol
 * object; the Rust side (wayland_bridge in har-gl-context) only sees opaque
 * zones and buffers plus a queue of events it drains after each dispatch.
 *
 * Globals served:
 *   wl_compositor v4                         surfaces, attach/commit/frame
 *   wl_shm v1                                CPU buffers (ARGB/XRGB/ABGR/XBGR8888)
 *   zwp_linux_dmabuf_v1 v3                   dmabuf import with modifiers
 *   zwp_linux_explicit_synchronization_v1 v2 acquire and release fences
 *   har_zone_manager v1                      surface -> document node tag
 *   wl_seat v5                               touch only (hws_zone_touch)
 *   xdg_wm_base v3                           windows of ordinary apps as zones
 *   wl_output v3                             the panel's size
 *   wl_drm v2                                the render node, for Mesa clients
 *
 * Not served: wl_subcompositor, wl_data_device_manager, pointer and keyboard
 * input (a client that asks gets inert objects).
 *
 * Ownership rules, so the Rust side never guesses:
 *   - A zone pointer is valid from HWS_EVENT_ZONE_BOUND until the
 *     HWS_EVENT_ZONE_UNBOUND carrying it has been returned by hws_next_event.
 *   - A buffer pointer is valid from the first HWS_EVENT_ZONE_COMMIT carrying
 *     it until the HWS_EVENT_BUFFER_DESTROYED carrying it has been returned.
 *     Its plane fds (hws_buffer_get_info) are owned by the shim and stay open
 *     exactly that long; dup them if they must outlive the buffer.
 *   - An acquire fence fd in HWS_EVENT_ZONE_COMMIT is owned by the caller.
 *   - The release fence fd passed to hws_buffer_release is owned by the shim.
 *
 * Threading: every function must be called from one thread, the bridge's
 * thread (wayland_bridge), which serves the clients next to the looper's.
 * libwayland-server is not thread safe.
 */

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct hws_server hws_server;
typedef struct hws_zone hws_zone;
typedef struct hws_buffer hws_buffer;

/* DRM_FORMAT_MOD_INVALID and DRM_FORMAT_MOD_LINEAR, as libdrm defines them. */
#define HWS_MODIFIER_INVALID 0x00ffffffffffffffULL
#define HWS_MODIFIER_LINEAR 0x0ULL

#define HWS_MAX_PLANES 4u
#define HWS_MAX_TAG 128u

/* hws_buffer_info.kind */
#define HWS_BUFFER_DMABUF 0u
/* wl_shm: CPU pixels, read with hws_buffer_shm_read; planes[0].stride is the row pitch. */
#define HWS_BUFFER_SHM 1u

/* hws_event.type */
#define HWS_EVENT_NONE 0u
/* A client bound a surface to a document node. zone, tag. */
#define HWS_EVENT_ZONE_BOUND 1u
/* The binding is gone (destroy request or client disconnect). zone. */
#define HWS_EVENT_ZONE_UNBOUND 2u
/*
 * The client committed. buffer is the buffer attached since the last commit: a
 * new frame. It is NULL when the client attached no buffer since then (a commit
 * for a frame callback or damage only) or attached NULL (unmap); the node then
 * keeps its last frame. acquire_fence_fd is the fence to wait for before
 * sampling the buffer, or -1. frame_requested is 1 when the client asked for a
 * frame callback; answer it with hws_zone_frame_done once the frame is on
 * screen. A commit without a new buffer is reported only when it asks for one.
 */
#define HWS_EVENT_ZONE_COMMIT 3u
/* The client destroyed the wl_buffer (or disconnected). buffer, buffer_serial. */
#define HWS_EVENT_BUFFER_DESTROYED 4u

typedef struct hws_event {
    uint32_t type;
    hws_zone* zone;
    hws_buffer* buffer;
    /* The buffer's serial (hws_buffer_info.serial), 0 without a buffer. */
    uint64_t buffer_serial;
    int32_t acquire_fence_fd;
    uint32_t frame_requested;
    char tag[HWS_MAX_TAG];
} hws_event;

typedef struct hws_plane {
    int32_t fd;
    uint32_t offset;
    uint32_t stride;
} hws_plane;

typedef struct hws_buffer_info {
    uint32_t width;
    uint32_t height;
    uint32_t fourcc;
    uint64_t modifier;
    uint32_t num_planes;
    uint32_t flags; /* zwp_linux_buffer_params_v1 flags (y_invert, interlaced, bottom_first) */
    hws_plane planes[HWS_MAX_PLANES];
    uint32_t kind; /* HWS_BUFFER_DMABUF or HWS_BUFFER_SHM */
    /*
     * Names the buffer for the server's life, from 1: a buffer that gets the
     * address of a destroyed one gets another serial. Key what is kept per
     * buffer by it, not by the address.
     */
    uint64_t serial;
} hws_buffer_info;

/*
 * Creates the display and listens on the socket `name` in $XDG_RUNTIME_DIR
 * (NULL: "wayland-0"). Returns NULL on failure. On Android the master's init
 * service should set XDG_RUNTIME_DIR to a directory it owns, or use
 * hws_create_fd with a socket from init instead.
 */
hws_server* hws_create(const char* name);

/*
 * Creates the display on an already bound and listening unix socket, for
 * example one created by init through the `socket` option of the service.
 * The fd is owned by the shim afterwards.
 */
hws_server* hws_create_fd(int listen_fd);

/* Disconnects every client and frees everything. Pending events are dropped. */
void hws_destroy(hws_server* server);

/*
 * Advertises one (format, modifier) pair to dmabuf clients. Call before the
 * first client connects; later calls reach only clients that bind afterwards.
 * Use HWS_MODIFIER_INVALID when the modifier is unknown (clients then import
 * with implicit layout). Returns 0 or -ENOMEM.
 */
int hws_add_format(hws_server* server, uint32_t fourcc, uint64_t modifier);

/* Fd of the server event loop, for the caller's own poll. */
int hws_get_fd(const hws_server* server);

/*
 * Runs the event loop once: accepts connections, reads and dispatches client
 * requests, then flushes pending events to clients. `timeout_ms` 0 returns
 * immediately, -1 blocks until something arrives. Returns 0 (also when a
 * signal ended the wait), or a negative errno when the event loop failed.
 */
int hws_dispatch(hws_server* server, int timeout_ms);

/* Flushes pending events to clients without dispatching. */
void hws_flush(hws_server* server);

/*
 * Pops the oldest queued event. Returns 1 and fills `out`, or 0 when the
 * queue is empty. Drain it after every hws_dispatch.
 */
int hws_next_event(hws_server* server, hws_event* out);

/* Per-zone and per-buffer slot for the caller (a node id, a texture id). */
void hws_zone_set_user_data(hws_zone* zone, void* data);
void* hws_zone_get_user_data(const hws_zone* zone);
void hws_buffer_set_user_data(hws_buffer* buffer, void* data);
void* hws_buffer_get_user_data(const hws_buffer* buffer);

/* Document node tag the zone is bound to. Valid as long as the zone is. */
const char* hws_zone_tag(const hws_zone* zone);

/* Sends har_zone.configure(width, height). */
void hws_zone_configure(hws_zone* zone, int32_t width, int32_t height);

/* Sends har_zone.visible(state), 1 shown, 0 hidden. */
void hws_zone_set_visible(hws_zone* zone, uint32_t state);

/*
 * Completes every frame callback the zone has collected since the last call:
 * sends wl_callback.done(time_ms) and destroys them. Call once per frame in
 * which the zone's current buffer was shown. No-op when nothing is pending.
 */
void hws_zone_frame_done(hws_zone* zone, uint32_t time_ms);

/*
 * xdg-shell (ordinary Wayland apps, a browser): an xdg_toplevel becomes a zone
 * at its first commit, with the tag mapped from its app_id, else the default
 * tag. Without either it is configured but not shown. The zone then behaves
 * like a har_zone one (BOUND/COMMIT/UNBOUND events, hws_zone_configure sends
 * an xdg configure: node size, fullscreen, activated). Call before clients
 * connect. Return 0 or a negative errno (-ENOSPC: 16 mappings at most).
 */
int hws_map_app_id(hws_server* server, const char* app_id, const char* tag);
/* NULL clears it. */
int hws_set_default_xdg_tag(hws_server* server, const char* tag);
/* Render node wl_drm names to Mesa EGL clients (default /dev/dri/renderD128).
 * The path is opened by the client, inside its own root. */
void hws_set_render_node(hws_server* server, const char* path);
/* Mode wl_output reports (default 1920x1080). */
void hws_set_output_size(hws_server* server, int32_t width, int32_t height);

/* Touch phases for hws_zone_touch. */
#define HWS_TOUCH_DOWN 0u
#define HWS_TOUCH_MOTION 1u
#define HWS_TOUCH_UP 2u
#define HWS_TOUCH_CANCEL 3u

/*
 * Sends one touch point to the zone's client over wl_seat/wl_touch (down,
 * motion or up, each followed by frame, or cancel). x and y are in the zone's
 * own pixels (0,0 = top left of the node). id names the finger across a
 * down..up sequence (any int: the client sees the lowest slot 0..9 free among
 * its touches instead). A finger down on one zone of a client already does
 * not go to its other zones. Cancel ends every touch of the zone's client, and
 * so does a zone that goes away mid-touch. No-op when the zone has no surface
 * or its client did not ask for wl_touch. Flushes the clients right away.
 */
void hws_zone_touch(hws_zone* zone, uint32_t phase, int32_t id, double x, double y,
                    uint32_t time_ms);


/* Planes, size, format, modifier of a buffer. Fds are owned by the shim. */
void hws_buffer_get_info(const hws_buffer* buffer, hws_buffer_info* out);

/*
 * Copies the pixels of a wl_shm buffer (stride * height bytes, row 0 on top)
 * into `dst`, at most `dst_len` bytes. Returns the number of bytes copied, or
 * -1 for a dmabuf buffer or one the client already destroyed. Call it right
 * after the commit event and release the buffer: the client may not touch the
 * memory before that.
 */
int32_t hws_buffer_shm_read(hws_buffer* buffer, void* dst, uint32_t dst_len);

/*
 * Tells the client it may reuse the buffer. If the client asked for a release
 * object (explicit sync) and `release_fence_fd` is >= 0 the shim sends
 * fenced_release(fd), with -1 immediate_release. wl_buffer.release follows in
 * either case, as the protocol wants; without a release object the fd is
 * closed. Ownership of the fd passes to the shim. Safe to call once per commit
 * of that buffer; later calls are ignored until the buffer is committed again.
 */
void hws_buffer_release(hws_buffer* buffer, int release_fence_fd);

#ifdef __cplusplus
}
#endif

#endif /* HAR_WAYLAND_SERVER_H */
