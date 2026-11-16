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

use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, CString};
use std::os::fd::{BorrowedFd, FromRawFd, IntoRawFd, OwnedFd};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use har_platform_api::looper::{
    DisplayId, ExternalRendererMessage, HarGlDisplay, LooperMessage, RedrawTarget,
};
use har_wayland_server_bindgen as hws;
use log::{debug, error, info, warn};

use super::zone_image::{Backing, ImportedImage, ReleaseNote, ZoneImage};
use crate::direct_rendering::zone_plane::{self, ClientBuffer, KmsFb, PlaneFrame, Want};
use crate::egl::display::Display;

/// Where the server listens.
#[derive(Debug, Clone)]
pub enum SocketSource {
    /// A socket name. Resolved in this order: an init-provided socket of that name
    /// (`ANDROID_SOCKET_<name>` in the environment, the `socket` option of an init
    /// service), then `$XDG_RUNTIME_DIR/<name>`. Without `XDG_RUNTIME_DIR` the socket is
    /// made in [`DEFAULT_RUNTIME_DIR`].
    Name(String),
    /// An already bound and listening unix socket. The bridge owns it afterwards.
    Fd(i32),
}

/// Runtime directory used when the environment names none (manual adb shell runs).
#[cfg(target_os = "android")]
pub const DEFAULT_RUNTIME_DIR: &str = "/data/local/tmp";
#[cfg(not(target_os = "android"))]
pub const DEFAULT_RUNTIME_DIR: &str = "/tmp";

/// Everything the bridge thread needs to know.
#[derive(Debug, Clone)]
pub struct BridgeConfig {
    /// Where the server listens.
    pub socket: SocketSource,
    /// Displays whose documents may contain zone nodes.
    pub display_ids: Vec<DisplayId>,
    /// Identifies the bridge to the looper; any stable string.
    pub context_id: String,
    /// Ordinary Wayland apps (xdg-shell, e.g. a browser): app_id -> zone tag.
    pub xdg_app_zones: Vec<(String, String)>,
    /// Zone of xdg windows whose app_id is not in `xdg_app_zones`; None: not shown.
    pub xdg_default_tag: Option<String>,
    /// Most frame callbacks a second a zone's client gets (the client renders at that rate,
    /// and the master redraws once per client frame). None: a callback after every redraw.
    pub zone_max_fps: Option<u32>,
    /// Show zones with dmabuf clients on display planes of their own, under the dashboard
    /// (the renderer draws a transparent hole there), when the display has a free plane that
    /// takes the buffer: a client frame then costs one plane commit instead of a redraw of
    /// the dashboard. The dashboard's plane must be above (display param `z_order` 1), and
    /// `listen_for_zone_planes` must have come before the looper was created.
    pub zone_plane: bool,
}

/// How long one server poll may block. Bounds the latency of looper and release messages,
/// which arrive on channels the server loop cannot wait on.
const POLL_MS: i32 = 4;
/// The largest side of a wl_shm buffer a client may commit: no display this runs on is larger.
const MAX_SHM_SIDE: u32 = 8192;
/// How many bytes a wl_shm row may be longer than its pixels (alignment padding).
const MAX_SHM_ROW_PADDING: u64 = 256;
/// A zone that asked for a frame callback but is not drawn (hidden, or the master is idle)
/// gets its callback after this: a client never stalls on the master, and a hidden one renders
/// no faster than 20 fps.
const FRAME_FALLBACK: Duration = Duration::from_millis(50);

struct Zone {
    ptr: *mut hws::hws_zone,
    tag: String,
    /// Set when the client asked for a frame callback with its last commit.
    frame_pending: Option<Instant>,
    /// The master has shown the zone since the callback was asked for.
    shown: bool,
    /// When the last frame callback went out.
    last_done: Option<Instant>,
}

#[derive(Clone, Copy)]
struct SceneState {
    visible: bool,
    width: u32,
    height: u32,
}

struct Bridge {
    server: *mut hws::hws_server,
    display: Arc<Display>,
    looper_tx: Sender<LooperMessage>,
    context_id: String,
    started: Instant,
    /// Shortest time between two frame callbacks of a zone; None: no limit.
    min_frame_interval: Option<Duration>,
    /// Shim zone address -> zone. The address is the key the shim hands back in events.
    zones: HashMap<usize, Zone>,
    /// The client buffers by serial (`hws_buffer_info::serial`), from their first commit until
    /// their HWS_EVENT_BUFFER_DESTROYED. What is kept per buffer is keyed by the serial: a new
    /// buffer may get the address of a destroyed one, never its serial.
    buffers: HashMap<u64, *mut hws::hws_buffer>,
    /// Buffer serial -> imported image, dropped on HWS_EVENT_BUFFER_DESTROYED.
    images: HashMap<u64, Arc<ImportedImage>>,
    /// Last visibility and size the looper reported per tag; applied to late binders.
    scenes: HashMap<String, SceneState>,
    /// Tags already registered with the looper (a tag registers once per process).
    registered: HashSet<String>,
    release_tx: Sender<ReleaseNote>,
    /// Buffer serial -> the buffer as a KMS framebuffer (zones on planes).
    fbs: HashMap<u64, Arc<KmsFb>>,
    /// Releases held back: until their fence signals (ReleaseNote::defer), and while a plane
    /// may still scan the buffer out (`zone_plane::in_scanout`).
    deferred: Vec<Deferred>,
    /// The shim's calls on buffers (`Shim`; a stand-in in tests).
    calls: Box<dyn BufferCalls>,
}

/// The shim's calls on a client buffer. A trait, so that tests can stand in for the shim with
/// buffers that no client made.
trait BufferCalls {
    /// The buffer's planes, size, format and serial.
    ///
    /// # Safety
    ///
    /// `buffer` is live: its HWS_EVENT_BUFFER_DESTROYED has not been drained.
    unsafe fn info(&self, buffer: *mut hws::hws_buffer) -> hws::hws_buffer_info;

    /// Gives the buffer back to its client, after `fence` (-1: none), which the callee owns.
    ///
    /// # Safety
    ///
    /// As `info`.
    unsafe fn release(&self, buffer: *mut hws::hws_buffer, fence: i32);
}

/// The calls of the shim itself.
struct Shim;

impl BufferCalls for Shim {
    unsafe fn info(&self, buffer: *mut hws::hws_buffer) -> hws::hws_buffer_info {
        // SAFETY: the caller's contract: `buffer` is live; `info` is a valid out pointer.
        unsafe {
            let mut info: hws::hws_buffer_info = std::mem::zeroed();
            hws::hws_buffer_get_info(buffer, &mut info);
            info
        }
    }

    unsafe fn release(&self, buffer: *mut hws::hws_buffer, fence: i32) {
        // SAFETY: the caller's contract: `buffer` is live; the shim owns `fence` from here on.
        unsafe { hws::hws_buffer_release(buffer, fence) };
    }
}

/// A release the bridge holds back.
struct Deferred {
    serial: u64,
    fence: Option<OwnedFd>,
    /// Wait for `fence` to signal before the release (a buffer that was on a plane).
    wait_for_fence: bool,
}

/// Starts the bridge thread. `display` must be the looper's EGL display
/// (`Looper::get_egl_display`), so the imported images can be sampled by the renderer.
///
/// # Safety
///
/// `display` must wrap a live EGLDisplay that outlives the bridge thread.
pub unsafe fn start(
    display: HarGlDisplay,
    looper_tx: Sender<LooperMessage>,
    config: BridgeConfig,
) -> JoinHandle<()> {
    thread::Builder::new()
        .name("har-wayland-bridge".to_string())
        .spawn(move || {
            // SAFETY: the caller's contract: a live EGLDisplay for the thread's lifetime.
            let egl_display = unsafe { khronos_egl::Display::from_ptr(display.as_ptr() as *mut _) };
            let display = Display::from_egl_display(egl_display);
            if let Err(e) = run(display, looper_tx, config) {
                error!("wayland bridge stopped: {e}");
            }
        })
        .expect("spawn wayland bridge thread")
}

fn create_server(socket: &SocketSource) -> Result<*mut hws::hws_server, String> {
    let server = match socket {
        SocketSource::Fd(fd) => {
            // SAFETY: the caller hands over a listening socket fd; the shim owns it now.
            unsafe { hws::hws_create_fd(*fd) }
        }
        SocketSource::Name(name) => {
            let env_key = format!("ANDROID_SOCKET_{name}");
            if let Some(fd) = std::env::var(&env_key).ok().and_then(|v| v.parse::<i32>().ok()) {
                info!("wayland bridge: using init socket {name} (fd {fd})");
                // SAFETY: init created this listening socket for us; the shim owns it now.
                unsafe { hws::hws_create_fd(fd) }
            } else {
                // The shim resolves a relative name in XDG_RUNTIME_DIR. Without it the socket
                // is named by its whole path: the environment is not changed, as other
                // threads may read it.
                let dir = std::env::var("XDG_RUNTIME_DIR").ok();
                let path = socket_path(name, dir.as_deref());
                let cname = CString::new(path.as_str()).map_err(|e| e.to_string())?;
                info!(
                    "wayland bridge: listening on {}",
                    dir.map_or(path, |d| format!("{d}/{name}"))
                );
                // SAFETY: `cname` is a valid C string for the duration of the call.
                unsafe { hws::hws_create(cname.as_ptr()) }
            }
        }
    };
    if server.is_null() {
        return Err(format!("cannot create the Wayland server on {socket:?}"));
    }
    Ok(server)
}

fn run(
    display: Arc<Display>,
    looper_tx: Sender<LooperMessage>,
    config: BridgeConfig,
) -> Result<(), String> {
    let server = create_server(&config.socket)?;

    // Formats clients may allocate: linear only. With the implicit layout (MOD_INVALID)
    // each side let its own driver pick, and two Mesa builds do not agree: the browser's
    // (Debian, freedreno) allocated a tiled/compressed buffer that this side read as linear,
    // a screen of blocks. Linear is what every driver can write and import. Modifier
    // feedback (tiled zero-copy) is a later version.
    const DRM_FORMAT_MOD_LINEAR: u64 = 0;
    for fourcc in
        [gbm::Format::Argb8888, gbm::Format::Xrgb8888, gbm::Format::Abgr8888, gbm::Format::Xbgr8888]
    {
        // SAFETY: `server` is a live server returned by create_server.
        unsafe { hws::hws_add_format(server, fourcc as u32, DRM_FORMAT_MOD_LINEAR) };
    }

    // Ordinary Wayland apps (xdg_toplevel): which zone their windows go to.
    for (app_id, tag) in &config.xdg_app_zones {
        match (CString::new(app_id.as_str()), CString::new(tag.as_str())) {
            (Ok(a), Ok(t)) => {
                // SAFETY: `server` is live; both strings are NUL-terminated for the call.
                match unsafe { hws::hws_map_app_id(server, a.as_ptr(), t.as_ptr()) } {
                    0 => info!("wayland bridge: xdg app_id {app_id} -> {tag}"),
                    rc => warn!("wayland bridge: cannot map app_id {app_id} ({rc})"),
                }
            }
            _ => warn!("wayland bridge: app_id or tag with a NUL byte: {app_id:?} {tag:?}"),
        }
    }
    if let Some(tag) = &config.xdg_default_tag {
        match CString::new(tag.as_str()) {
            Ok(t) => {
                // SAFETY: `server` is live; `t` is NUL-terminated for the call.
                unsafe { hws::hws_set_default_xdg_tag(server, t.as_ptr()) };
                info!("wayland bridge: other xdg windows -> {tag}");
            }
            Err(_) => warn!("wayland bridge: default xdg tag with a NUL byte: {tag:?}"),
        }
    }

    if config.zone_plane {
        zone_plane::enable();
    }

    let (sync_tx, sync_rx) = channel::<ExternalRendererMessage>();
    looper_tx
        .send(LooperMessage::RegisterExternalRenderer(
            config.display_ids.clone(),
            config.context_id.clone(),
            sync_tx,
        ))
        .map_err(|e| format!("register external renderer: {e}"))?;

    let (release_tx, release_rx) = channel::<ReleaseNote>();
    let mut bridge = Bridge {
        server,
        display,
        looper_tx,
        context_id: config.context_id,
        started: Instant::now(),
        min_frame_interval: config
            .zone_max_fps
            .filter(|fps| *fps > 0)
            .map(|fps| Duration::from_secs_f64(1.0 / f64::from(fps))),
        zones: HashMap::new(),
        buffers: HashMap::new(),
        images: HashMap::new(),
        scenes: HashMap::new(),
        registered: HashSet::new(),
        release_tx,
        fbs: HashMap::new(),
        deferred: Vec::new(),
        calls: Box::new(Shim),
    };
    info!("wayland bridge: registered as '{}', serving clients", bridge.context_id);

    let result = bridge.serve(&sync_rx, &release_rx);

    // SAFETY: `server` is live and no other thread uses it; every zone and buffer pointer
    // in `bridge` becomes invalid with it, and `bridge` is dropped right after.
    unsafe { hws::hws_destroy(server) };
    bridge.zones.clear();
    result
}

impl Bridge {
    fn serve(
        &mut self,
        sync_rx: &Receiver<ExternalRendererMessage>,
        release_rx: &Receiver<ReleaseNote>,
    ) -> Result<(), String> {
        loop {
            // SAFETY: `self.server` is live for the whole loop.
            let rc = unsafe { hws::hws_dispatch(self.server, POLL_MS) };
            if rc < 0 {
                return Err(format!("server event loop failed ({rc})"));
            }
            self.drain_server_events();
            if !self.drain_looper_messages(sync_rx) {
                info!("wayland bridge: looper gone, stopping");
                return Ok(());
            }
            self.drain_releases(release_rx);
            self.drain_deferred();
            // Zones on planes: commit their new frames.
            self.on_pumped(zone_plane::pump());
            self.answer_stale_frames();
            // SAFETY: `self.server` is live.
            unsafe { hws::hws_flush(self.server) };
        }
    }

    fn drain_server_events(&mut self) {
        // SAFETY: an all-zero hws_event is a valid "no event" value; every field is plain data.
        let mut ev: hws::hws_event = unsafe { std::mem::zeroed() };
        // SAFETY: `self.server` is live; `ev` is a valid out pointer.
        while unsafe { hws::hws_next_event(self.server, &mut ev) } == 1 {
            match ev.type_ {
                hws::HWS_EVENT_ZONE_BOUND => self.on_zone_bound(ev.zone, &ev.tag),
                hws::HWS_EVENT_ZONE_UNBOUND => self.on_zone_unbound(ev.zone),
                hws::HWS_EVENT_ZONE_COMMIT => {
                    let acquire = if ev.acquire_fence_fd >= 0 {
                        // SAFETY: the shim handed us ownership of this fd with the event.
                        Some(unsafe { OwnedFd::from_raw_fd(ev.acquire_fence_fd) })
                    } else {
                        None
                    };
                    self.on_zone_commit(
                        ev.zone,
                        ev.buffer,
                        ev.buffer_serial,
                        acquire,
                        ev.frame_requested != 0,
                    );
                }
                hws::HWS_EVENT_BUFFER_DESTROYED => self.on_buffer_destroyed(ev.buffer_serial),
                other => warn!("unknown server event {other}"),
            }
        }
    }

    /// What the zone planes did: a zone's new frame on its plane counts as shown, a plane's
    /// first frame needs a redraw for its hole, and a zone whose commit failed or that the
    /// renderer cannot place leaves its plane.
    fn on_pumped(&mut self, pumped: zone_plane::Pumped) {
        for tag in &pumped.shown {
            for z in self.zones.values_mut().filter(|z| &z.tag == tag && z.frame_pending.is_some())
            {
                z.shown = true;
            }
        }
        if !pumped.lit.is_empty() {
            // A plane shows its zone's first frame: the next frame draws the hole over it.
            let _ = self.looper_tx.send(LooperMessage::RequestRedraw(RedrawTarget::AllDisplays));
        }
        for tag in &pumped.failed {
            self.leave_plane(tag, true);
        }
        for tag in &pumped.leave {
            self.leave_plane(tag, false);
        }
    }

    /// The client destroyed the buffer `serial`: what is kept for it goes.
    fn on_buffer_destroyed(&mut self, serial: u64) {
        self.buffers.remove(&serial);
        self.fbs.remove(&serial);
        if self.images.remove(&serial).is_some() {
            debug!("client buffer {serial} destroyed");
        }
    }

    fn on_zone_bound(&mut self, zone: *mut hws::hws_zone, tag: &[std::os::raw::c_char]) {
        // SAFETY: the shim guarantees a NUL-terminated tag within HWS_MAX_TAG bytes.
        let tag = unsafe { CStr::from_ptr(tag.as_ptr()) }.to_string_lossy().into_owned();
        info!("zone bound: {tag}");
        if self.registered.insert(tag.clone()) {
            if let Err(e) = self
                .looper_tx
                .send(LooperMessage::RegisterExternalScene(self.context_id.clone(), tag.clone()))
            {
                error!("cannot register scene {tag}: {e}");
            }
        }
        if let Some(state) = self.scenes.get(&tag).copied() {
            apply_scene_state(zone, state);
        }
        self.zones.insert(
            zone as usize,
            Zone { ptr: zone, tag, frame_pending: None, shown: false, last_done: None },
        );
    }

    fn on_zone_unbound(&mut self, zone: *mut hws::hws_zone) {
        if let Some(z) = self.zones.remove(&(zone as usize)) {
            // The looper keeps showing the last frame of the tag until a new client binds;
            // there is no message to unload an external image. A zone on a plane hands that
            // frame to the looper first.
            info!("zone unbound: {}", z.tag);
            self.leave_plane(&z.tag, false);
        }
    }

    fn on_zone_commit(
        &mut self,
        zone: *mut hws::hws_zone,
        buffer: *mut hws::hws_buffer,
        serial: u64,
        acquire: Option<OwnedFd>,
        frame_requested: bool,
    ) {
        let key = zone as usize;
        let Some(tag) = self.zones.get(&key).map(|z| z.tag.clone()) else {
            warn!("commit on unknown zone {key:#x}");
            return;
        };
        if frame_requested {
            if let Some(z) = self.zones.get_mut(&key) {
                z.frame_pending = Some(Instant::now());
            }
        }
        if buffer.is_null() {
            // No new frame (a commit for a frame callback only, or an unmap): the last frame
            // stays (see on_zone_unbound), and the callback goes out with the next frame the
            // master shows, or after FRAME_FALLBACK.
            return;
        }

        // SAFETY: `buffer` is live until its HWS_EVENT_BUFFER_DESTROYED is drained.
        let info = unsafe { self.calls.info(buffer) };
        self.buffers.insert(serial, buffer);

        if info.kind == hws::HWS_BUFFER_SHM {
            // CPU path: copy the pixels out now and hand the buffer straight back; the looper
            // uploads the copy into the node's texture.
            let stride = info.planes[0].stride;
            if !shm_buffer_usable(info.width, info.height, stride) {
                // once: a client that keeps committing such a buffer does so at its frame rate
                static LOGGED: std::sync::Once = std::sync::Once::new();
                LOGGED.call_once(|| {
                    warn!(
                        "zone {tag}: shm buffer {}x{} with stride {stride} refused",
                        info.width, info.height
                    )
                });
                // SAFETY: `buffer` is live (see above); -1 means no release fence.
                unsafe { self.calls.release(buffer, -1) };
                return;
            }
            let mut data = vec![0u8; stride as usize * info.height as usize];
            // SAFETY: `buffer` is live (see above); `data` has the length passed.
            let n = unsafe {
                hws::hws_buffer_shm_read(buffer, data.as_mut_ptr().cast(), data.len() as u32)
            };
            // SAFETY: `buffer` is live; -1 means no release fence.
            unsafe { self.calls.release(buffer, -1) };
            drop(acquire);
            if n < 0 {
                warn!("zone {tag}: shm buffer vanished before it could be read");
                return;
            }
            let frame = ZoneImage::new(
                tag.clone(),
                info.width,
                info.height,
                Backing::Pixels { data, stride, fourcc: info.fourcc },
                None,
                0,
                self.release_tx.clone(),
            );
            if let Err(e) = self.looper_tx.send(LooperMessage::Render(
                self.context_id.clone(),
                Box::new(frame),
                !self.hidden(&tag),
            )) {
                error!("zone {tag}: cannot send frame to the looper: {e}");
            }
            return;
        }

        // A zone on its own display plane: the frame goes there, not to the looper.
        let mut acquire = acquire;
        match zone_plane::want(&tag) {
            Want::Texture => {}
            Want::Plane => {
                if let Some(fb) = self.plane_fb(serial, &info, &tag) {
                    zone_plane::queue(&tag, self.plane_frame(fb, serial, acquire.take()));
                    return;
                }
                // The buffer cannot go on the plane: the zone leaves it for good, and this
                // frame is its texture.
                self.leave_plane(&tag, true);
            }
            Want::Activate => match self.plane_fb(serial, &info, &tag) {
                Some(fb) if zone_plane::activate(&tag, &fb) => {
                    // The frame is the zone's texture too, until its plane shows it: a frame
                    // of the same buffer that releases nothing (the plane frame does), and
                    // that waits for the client's GPU as the plane does.
                    let texture_acquire = acquire.as_ref().and_then(|f| f.try_clone().ok());
                    zone_plane::queue(&tag, self.plane_frame(fb, serial, acquire.take()));
                    self.send_image_frame(&tag, &info, serial, texture_acquire, false);
                    return;
                }
                // No plane takes it (activate marked the zone failed).
                Some(_) => {}
                // Not importable: not tried again with every frame.
                None => zone_plane::left(&tag, true),
            },
        }

        self.send_image_frame(&tag, &info, serial, acquire, true);
    }

    /// The buffer `serial` as a KMS framebuffer, imported once.
    fn plane_fb(
        &mut self,
        serial: u64,
        info: &hws::hws_buffer_info,
        tag: &str,
    ) -> Option<Arc<KmsFb>> {
        if let Some(fb) = self.fbs.get(&serial) {
            return Some(fb.clone());
        }
        if info.num_planes != 1 {
            return None;
        }
        let plane = &info.planes[0];
        let buffer = ClientBuffer {
            width: info.width,
            height: info.height,
            fourcc: info.fourcc,
            modifier: (info.modifier != hws::HWS_MODIFIER_INVALID).then_some(info.modifier),
            // SAFETY: the shim owns this fd and keeps it open until the buffer's
            // HWS_EVENT_BUFFER_DESTROYED is drained; the import only reads it.
            fd: unsafe { BorrowedFd::borrow_raw(plane.fd) },
            offset: plane.offset,
            stride: plane.stride,
        };
        match zone_plane::import(&buffer) {
            Ok(fb) => {
                self.fbs.insert(serial, fb.clone());
                Some(fb)
            }
            Err(e) => {
                warn!("zone {tag}: client buffer not usable on a plane ({e}); drawn as a texture");
                None
            }
        }
    }

    /// Takes the zone `tag` off its plane, if it is on one: the frame the plane shows becomes
    /// the zone's texture (the looper draws it and gives the buffer back when a newer frame
    /// replaces it), then the zone is drawn as a texture (`failed`: for good).
    fn leave_plane(&mut self, tag: &str, failed: bool) {
        if let Some(mut frame) = zone_plane::take_shown(tag) {
            let serial = frame.serial();
            if let Some(&buffer) = self.buffers.get(&serial) {
                // SAFETY: `buffer` is live (in `buffers`).
                let info = unsafe { self.calls.info(buffer) };
                // A frame the plane did not show yet may not be drawn by its client yet.
                let acquire = frame.take_acquire();
                frame.disarm();
                self.send_image_frame(tag, &info, serial, acquire, true);
            }
        }
        zone_plane::left(tag, failed);
    }

    /// A plane frame of the buffer `serial`: once replaced on screen, the buffer goes back to
    /// the client when the replacing commit is on screen.
    fn plane_frame(&self, fb: Arc<KmsFb>, serial: u64, acquire: Option<OwnedFd>) -> PlaneFrame {
        let release_tx = self.release_tx.clone();
        PlaneFrame::new(
            fb,
            serial,
            acquire,
            Box::new(move |fence| {
                let _ = release_tx.send(ReleaseNote { serial, fence, defer: true });
            }),
        )
    }

    /// Sends the buffer `serial` to the looper as the zone's texture. `release`: the looper
    /// gives the buffer back when a newer frame replaces it (false: someone else does).
    fn send_image_frame(
        &mut self,
        tag: &str,
        info: &hws::hws_buffer_info,
        serial: u64,
        acquire: Option<OwnedFd>,
        release: bool,
    ) {
        let image = match self.images.get(&serial) {
            Some(image) => image.clone(),
            None => match ImportedImage::import(self.display.clone(), info) {
                Ok(image) => {
                    let image = Arc::new(image);
                    self.images.insert(serial, image.clone());
                    image
                }
                Err(e) => {
                    error!("zone {tag}: cannot import client buffer: {e}");
                    drop(acquire);
                    if let Some(&buffer) = self.buffers.get(&serial).filter(|_| release) {
                        // SAFETY: `buffer` is live (in `buffers`); -1: no release fence.
                        unsafe { self.calls.release(buffer, -1) };
                    }
                    return;
                }
            },
        };

        let frame = ZoneImage::new(
            tag.to_string(),
            info.width,
            info.height,
            Backing::Image(image),
            acquire,
            if release { serial } else { 0 },
            self.release_tx.clone(),
        );
        // force_redraw: the node's texture object does not change, only its backing, so the
        // looper has to be told that there is something new to draw. A hidden zone's frame is
        // only loaded: it is drawn when the zone shows again, which redraws anyway.
        if let Err(e) = self.looper_tx.send(LooperMessage::Render(
            self.context_id.clone(),
            Box::new(frame),
            !self.hidden(tag),
        )) {
            error!("zone {tag}: cannot send frame to the looper: {e}");
        }
    }

    /// Returns false when the looper is gone.
    fn drain_looper_messages(&mut self, sync_rx: &Receiver<ExternalRendererMessage>) -> bool {
        loop {
            match sync_rx.try_recv() {
                Ok(ExternalRendererMessage::SceneVisible(tag, _display, visible, w, h)) => {
                    debug!("scene {tag}: visible={visible} {w}x{h}");
                    let state = SceneState { visible, width: w, height: h };
                    self.scenes.insert(tag.clone(), state);
                    if visible {
                        zone_plane::show(&tag);
                    } else {
                        zone_plane::hide(&tag);
                        self.leave_plane(&tag, false);
                    }
                    for z in self.zones.values().filter(|z| z.tag == tag) {
                        apply_scene_state(z.ptr, state);
                    }
                }
                Ok(ExternalRendererMessage::SwapComplete) => {
                    // The callback itself goes out in answer_stale_frames, which paces it. A
                    // zone on its own plane is shown by the plane's commits (on_pumped), not
                    // by the dashboard's: a callback with every flip of an animating dashboard
                    // let its client send frames faster than the plane took them, and each
                    // replaced the last one before it was ready.
                    for z in self.zones.values_mut().filter(|z| z.frame_pending.is_some()) {
                        if !zone_plane::active(&z.tag) {
                            z.shown = true;
                        }
                    }
                }
                Ok(ExternalRendererMessage::RenderStart) => {}
                Ok(ExternalRendererMessage::Touch { tag, event_type, pointer_id, x, y }) => {
                    use har_platform_api::user_input::RawInputEventType as T;
                    let phase = match event_type {
                        T::TouchStart | T::MouseDown => hws::HWS_TOUCH_DOWN,
                        T::TouchMove | T::MouseMove => hws::HWS_TOUCH_MOTION,
                        T::TouchEnd | T::MouseUp => hws::HWS_TOUCH_UP,
                    };
                    let now = self.now_ms();
                    // wl_touch ids are int32; the evdev slot (or 0) fits.
                    let id = pointer_id.min(i32::MAX as u64) as i32;
                    for z in self.zones.values().filter(|z| z.tag == tag) {
                        // SAFETY: zone pointers in `self.zones` are live until unbound.
                        unsafe { hws::hws_zone_touch(z.ptr, phase, id, x, y, now) };
                    }
                }
                Err(TryRecvError::Empty) => return true,
                Err(TryRecvError::Disconnected) => return false,
            }
        }
    }

    fn drain_releases(&mut self, release_rx: &Receiver<ReleaseNote>) {
        while let Ok(note) = release_rx.try_recv() {
            let Some(buffer) = live_buffer(&self.buffers, note.serial) else {
                // The client destroyed the buffer already; nothing to release.
                continue;
            };
            let wait_for_fence = note.defer && note.fence.is_some();
            if wait_for_fence || zone_plane::in_scanout(note.serial) {
                self.deferred.push(Deferred {
                    serial: note.serial,
                    fence: note.fence,
                    wait_for_fence,
                });
                continue;
            }
            let fd = note.fence.map_or(-1, |f| f.into_raw_fd());
            // SAFETY: the buffer is live: its destroy event has not been drained (it is still
            // in `self.buffers`). The shim owns `fd` from here on.
            unsafe { self.calls.release(buffer, fd) };
        }
    }

    /// Releases held back whose fence signaled and whose buffer no plane scans out any more.
    fn drain_deferred(&mut self) {
        let mut i = 0;
        while i < self.deferred.len() {
            let d = &self.deferred[i];
            let fence_pending = d.wait_for_fence
                && d.fence.as_ref().is_some_and(|f| !zone_plane::fence_signaled(f, Duration::ZERO));
            if fence_pending || zone_plane::in_scanout(d.serial) {
                i += 1;
                continue;
            }
            let d = self.deferred.swap_remove(i);
            let Some(buffer) = live_buffer(&self.buffers, d.serial) else {
                continue; // destroyed meanwhile
            };
            let fd = d.fence.map_or(-1, |f| f.into_raw_fd());
            // SAFETY: the buffer is live: its destroy event has not been drained (it is still
            // in `self.buffers`). The shim owns `fd` from here on.
            unsafe { self.calls.release(buffer, fd) };
        }
    }

    /// True when the looper reported the zone `tag` hidden. A tag it said nothing of yet
    /// counts as shown, so that the first frame of a new zone is drawn.
    fn hidden(&self, tag: &str) -> bool {
        self.scenes.get(tag).is_some_and(|s| !s.visible)
    }

    /// Frame callbacks, see `frame_due`.
    fn answer_stale_frames(&mut self) {
        let now = self.now_ms();
        let interval = self.min_frame_interval;
        for z in self.zones.values_mut() {
            let Some(since) = z.frame_pending else { continue };
            let visible = self.scenes.get(&z.tag).is_some_and(|s| s.visible);
            let since_done = z.last_done.map(|t| t.elapsed());
            if frame_due(visible, z.shown, since.elapsed(), since_done, interval) {
                z.frame_pending = None;
                z.shown = false;
                z.last_done = Some(Instant::now());
                // SAFETY: zone pointers in `self.zones` are live until unbound.
                unsafe { hws::hws_zone_frame_done(z.ptr, now) };
            }
        }
    }

    fn now_ms(&self) -> u32 {
        self.started.elapsed().as_millis() as u32
    }
}

/// The name to give the shim for the socket `name`: as it is when XDG_RUNTIME_DIR
/// (`runtime_dir`) is set or it is a path already, else its path in DEFAULT_RUNTIME_DIR.
fn socket_path(name: &str, runtime_dir: Option<&str>) -> String {
    if runtime_dir.is_some() || name.starts_with('/') {
        name.to_string()
    } else {
        format!("{DEFAULT_RUNTIME_DIR}/{name}")
    }
}

/// Whether a wl_shm buffer of `width` x `height` with rows of `stride` bytes may be copied and
/// uploaded. The compositor library checks only stride >= width. The upload reads 4 bytes a
/// pixel from rows of `stride` bytes, and the copy is made for every commit: a client's numbers
/// must not make that read past the copy or the copy huge.
fn shm_buffer_usable(width: u32, height: u32, stride: u32) -> bool {
    let row = u64::from(width) * 4;
    width > 0
        && height > 0
        && width <= MAX_SHM_SIDE
        && height <= MAX_SHM_SIDE
        && u64::from(stride) >= row
        && u64::from(stride) <= row + MAX_SHM_ROW_PADDING
        && stride.is_multiple_of(4)
}

/// The live buffer a release note of `serial` is for, None when that buffer is gone. A new
/// buffer at the address of the gone one has another serial and is not found.
fn live_buffer(
    buffers: &HashMap<u64, *mut hws::hws_buffer>,
    serial: u64,
) -> Option<*mut hws::hws_buffer> {
    buffers.get(&serial).copied()
}

/// Whether a zone's frame callback goes out now. A visible zone that the master showed is
/// answered at once, or, with a frame rate cap (`interval`), once that long has passed since
/// its last callback (`since_done`): the client then renders no faster. A hidden zone, and one
/// the master did not show (it is idle, or the commit brought no new frame), is answered
/// FRAME_FALLBACK after it asked (`requested`): late rather than never, and no faster.
fn frame_due(
    visible: bool,
    shown: bool,
    requested: Duration,
    since_done: Option<Duration>,
    interval: Option<Duration>,
) -> bool {
    let paced = interval.is_none_or(|i| since_done.is_none_or(|d| d >= i));
    (visible && shown && paced) || requested >= FRAME_FALLBACK
}

fn apply_scene_state(zone: *mut hws::hws_zone, state: SceneState) {
    // SAFETY: callers pass a live zone pointer (from `zones`, or the one just bound).
    unsafe {
        if state.visible && state.width > 0 && state.height > 0 {
            hws::hws_zone_configure(zone, state.width as i32, state.height as i32);
        }
        hws::hws_zone_set_visible(zone, u32::from(state.visible));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::direct_rendering::zone_plane::test_state;
    use external_image::ExternalImage;
    use std::sync::Mutex;

    /// A stand-in for the shim: buffers are addresses, and the releases are recorded.
    #[derive(Clone, Default)]
    struct FakeShim {
        /// (buffer address, released with a fence)
        released: Arc<Mutex<Vec<(usize, bool)>>>,
    }

    impl FakeShim {
        fn released(&self) -> Vec<(usize, bool)> {
            self.released.lock().unwrap().clone()
        }
    }

    impl BufferCalls for FakeShim {
        unsafe fn info(&self, _buffer: *mut hws::hws_buffer) -> hws::hws_buffer_info {
            // SAFETY: an all-zero hws_buffer_info is plain data.
            let mut info: hws::hws_buffer_info = unsafe { std::mem::zeroed() };
            info.width = 4;
            info.height = 4;
            info.num_planes = 1;
            info.kind = hws::HWS_BUFFER_DMABUF;
            info
        }

        unsafe fn release(&self, buffer: *mut hws::hws_buffer, fence: i32) {
            if fence >= 0 {
                // SAFETY: the fence is ours (the trait's contract).
                drop(unsafe { OwnedFd::from_raw_fd(fence) });
            }
            self.released.lock().unwrap().push((buffer as usize, fence >= 0));
        }
    }

    const TAG: &str = "#zone/test";

    /// A bridge without a server, on the host's EGL, with `shim` for the buffer calls; the
    /// looper's end of its messages and the end of its release notes.
    fn test_bridge(shim: &FakeShim) -> (Bridge, Receiver<LooperMessage>, Receiver<ReleaseNote>) {
        let (looper_tx, looper_rx) = channel();
        let (release_tx, release_rx) = channel();
        let bridge = Bridge {
            server: std::ptr::null_mut(),
            display: Display::create_surfaceless().expect("the host's EGL"),
            looper_tx,
            context_id: "test".to_string(),
            started: Instant::now(),
            min_frame_interval: None,
            zones: HashMap::new(),
            buffers: HashMap::new(),
            images: HashMap::new(),
            scenes: HashMap::new(),
            registered: HashSet::new(),
            release_tx,
            fbs: HashMap::new(),
            deferred: Vec::new(),
            calls: Box::new(shim.clone()),
        };
        (bridge, looper_rx, release_rx)
    }

    /// A zone of the bridge at the (never dereferenced) address `zone`.
    fn bind(bridge: &mut Bridge, zone: usize) -> *mut hws::hws_zone {
        let mut tag = [0 as std::os::raw::c_char; hws::HWS_MAX_TAG as usize];
        for (i, b) in TAG.bytes().enumerate() {
            tag[i] = b as std::os::raw::c_char;
        }
        let zone = zone as *mut hws::hws_zone;
        bridge.on_zone_bound(zone, &tag);
        zone
    }

    /// A buffer `serial` at `address` whose image is imported already (no EGL import).
    fn buffer(bridge: &mut Bridge, serial: u64, address: usize) -> *mut hws::hws_buffer {
        let image = Arc::new(ImportedImage::for_test(bridge.display.clone()));
        bridge.images.insert(serial, image);
        address as *mut hws::hws_buffer
    }

    /// The frames the looper got.
    fn frames(looper_rx: &Receiver<LooperMessage>) -> Vec<Box<dyn ExternalImage>> {
        looper_rx
            .try_iter()
            .filter_map(|m| match m {
                LooperMessage::Render(_, image, _) => Some(image),
                _ => None,
            })
            .collect()
    }

    /// A frame for a plane of the buffer `serial`; `released` gets the serial when the plane
    /// frame gives it back.
    fn plane_frame(serial: u64, released: &Arc<Mutex<Vec<u64>>>) -> PlaneFrame {
        let released = released.clone();
        PlaneFrame::new(
            test_state::framebuffer(),
            serial,
            None,
            Box::new(move |_| released.lock().unwrap().push(serial)),
        )
    }

    #[test]
    fn a_late_release_does_not_reach_a_new_buffer_at_the_old_address() {
        let _state = test_state::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        test_state::reset();
        let shim = FakeShim::default();
        let (mut bridge, looper_rx, release_rx) = test_bridge(&shim);
        let zone = bind(&mut bridge, 0x100);
        let address = 0x1000;
        // Buffer 1 is shown, then the client destroys it and its next buffer, 2, gets the
        // address of 1, while the looper still holds the frame of 1.
        let first = buffer(&mut bridge, 1, address);
        bridge.on_zone_commit(zone, first, 1, None, false);
        bridge.on_buffer_destroyed(1);
        let second = buffer(&mut bridge, 2, address);
        bridge.on_zone_commit(zone, second, 2, None, false);
        let mut shown = frames(&looper_rx);
        assert_eq!(shown.len(), 2);
        // The looper replaces the frame of 1 with that of 2: the note of 1 comes late.
        drop(shown.remove(0));
        bridge.drain_releases(&release_rx);
        assert!(shim.released().is_empty(), "the new buffer was released by the old note");
        drop(shown);
        bridge.drain_releases(&release_rx);
        assert_eq!(shim.released(), vec![(address, false)]);
    }

    #[test]
    fn a_release_waits_while_a_plane_may_scan_the_buffer_out() {
        let _state = test_state::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        test_state::reset();
        let shim = FakeShim::default();
        let (mut bridge, _looper_rx, release_rx) = test_bridge(&shim);
        let plane_released = Arc::new(Mutex::new(Vec::new()));
        // The plane shows buffer 3; the zone leaves the plane and hands it to the looper.
        bridge.buffers.insert(3, 0x3000 as *mut hws::hws_buffer);
        test_state::put_zone(TAG, plane_frame(3, &plane_released), true);
        let shown = zone_plane::take_shown(TAG).expect("the shown frame");
        shown.disarm();
        bridge.release_tx.send(ReleaseNote { serial: 3, fence: None, defer: false }).unwrap();
        bridge.drain_releases(&release_rx);
        bridge.drain_deferred();
        assert!(shim.released().is_empty(), "released while the plane may show it");
        // The commit that switches the plane off is on screen (its fence signaled).
        zone_plane::left(TAG, false);
        let (fence, on_screen) = std::os::unix::net::UnixStream::pair().unwrap();
        test_state::plane_switched_off(TAG, Some(fence.into()));
        bridge.drain_deferred();
        assert!(shim.released().is_empty(), "the switch off is not on screen yet");
        drop(on_screen);
        bridge.drain_deferred();
        assert_eq!(shim.released(), vec![(0x3000, false)]);
        assert!(plane_released.lock().unwrap().is_empty(), "the plane frame was disarmed");
    }

    #[test]
    fn a_plane_frame_s_release_waits_for_its_fence() {
        let _state = test_state::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        test_state::reset();
        let shim = FakeShim::default();
        let (mut bridge, _looper_rx, release_rx) = test_bridge(&shim);
        bridge.buffers.insert(4, 0x4000 as *mut hws::hws_buffer);
        let (fence, on_screen) = std::os::unix::net::UnixStream::pair().unwrap();
        let note = ReleaseNote { serial: 4, fence: Some(fence.into()), defer: true };
        bridge.release_tx.send(note).unwrap();
        bridge.drain_releases(&release_rx);
        bridge.drain_deferred();
        assert!(shim.released().is_empty());
        drop(on_screen);
        bridge.drain_deferred();
        assert_eq!(shim.released(), vec![(0x4000, true)], "released with the signaled fence");
    }

    #[test]
    fn a_zone_on_a_plane_is_shown_by_the_plane_not_by_the_dashboard_s_flips() {
        let _state = test_state::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        test_state::reset();
        let shim = FakeShim::default();
        let (mut bridge, _looper_rx, _release_rx) = test_bridge(&shim);
        let zone = bind(&mut bridge, 0x200);
        test_state::put_zone(TAG, plane_frame(7, &Arc::new(Mutex::new(Vec::new()))), true);
        bridge.zones.get_mut(&(zone as usize)).unwrap().frame_pending = Some(Instant::now());
        // The dashboard flips while the plane's new frame is not ready.
        let (sync_tx, sync_rx) = channel();
        sync_tx.send(ExternalRendererMessage::SwapComplete).unwrap();
        assert!(bridge.drain_looper_messages(&sync_rx));
        assert!(!bridge.zones[&(zone as usize)].shown, "answered by a flip that showed nothing");
        // The plane shows the frame.
        bridge.on_pumped(zone_plane::Pumped { shown: vec![TAG.to_string()], ..Default::default() });
        assert!(bridge.zones[&(zone as usize)].shown);
    }

    #[test]
    fn a_zone_that_leaves_before_its_plane_showed_a_frame_keeps_its_first_frame() {
        let _state = test_state::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        test_state::reset();
        let shim = FakeShim::default();
        let (mut bridge, looper_rx, release_rx) = test_bridge(&shim);
        let plane_released = Arc::new(Mutex::new(Vec::new()));
        // Activated: the first frame, of buffer 6, waits for the plane and is the texture.
        buffer(&mut bridge, 6, 0x6000);
        bridge.buffers.insert(6, 0x6000 as *mut hws::hws_buffer);
        test_state::put_zone(TAG, plane_frame(6, &plane_released), false);
        // Its first plane commit fails.
        bridge.leave_plane(TAG, true);
        assert!(plane_released.lock().unwrap().is_empty(), "given back while it is the texture");
        let shown = frames(&looper_rx);
        assert_eq!(shown.len(), 1, "handed to the looper with its release");
        bridge.drain_releases(&release_rx);
        assert!(shim.released().is_empty());
        drop(shown);
        bridge.drain_releases(&release_rx);
        assert_eq!(shim.released(), vec![(0x6000, false)], "given back with the texture");
    }

    #[test]
    fn a_zone_that_leaves_its_plane_hands_the_shown_frame_to_the_looper() {
        let _state = test_state::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        test_state::reset();
        let shim = FakeShim::default();
        let (mut bridge, looper_rx, release_rx) = test_bridge(&shim);
        let plane_released = Arc::new(Mutex::new(Vec::new()));
        buffer(&mut bridge, 5, 0x5000);
        bridge.buffers.insert(5, 0x5000 as *mut hws::hws_buffer);
        test_state::put_zone(TAG, plane_frame(5, &plane_released), true);
        bridge.leave_plane(TAG, false);
        assert!(!test_state::active(TAG), "a texture again");
        let shown = frames(&looper_rx);
        assert_eq!(shown.len(), 1, "the frame the plane showed is the zone's texture");
        assert!(
            plane_released.lock().unwrap().is_empty(),
            "the looper gives it back, not the plane"
        );
        // The looper gives it back once a newer frame replaces it, and the plane is off.
        drop(shown);
        let (fence, on_screen) = std::os::unix::net::UnixStream::pair().unwrap();
        test_state::plane_switched_off(TAG, Some(fence.into()));
        drop(on_screen);
        bridge.drain_releases(&release_rx);
        bridge.drain_deferred();
        assert_eq!(shim.released(), vec![(0x5000, false)]);
    }

    const NOW: Duration = Duration::ZERO;
    const MS_10: Duration = Duration::from_millis(10);

    #[test]
    fn without_a_runtime_dir_the_socket_goes_to_the_default_one() {
        assert_eq!(socket_path("wayland-har", None), format!("{DEFAULT_RUNTIME_DIR}/wayland-har"));
        assert_eq!(socket_path("wayland-har", Some("/run/har")), "wayland-har");
        assert_eq!(socket_path("/dev/socket/har", None), "/dev/socket/har");
    }

    #[test]
    fn a_wl_shm_buffer_of_whole_pixels_and_little_padding_is_usable() {
        assert!(shm_buffer_usable(640, 480, 640 * 4));
        assert!(shm_buffer_usable(641, 480, 641 * 4 + 252), "padded to an alignment");
        assert!(shm_buffer_usable(MAX_SHM_SIDE, 1, MAX_SHM_SIDE * 4));
    }

    #[test]
    fn a_wl_shm_buffer_the_upload_would_read_past_or_copy_huge_is_refused() {
        assert!(!shm_buffer_usable(640, 480, 640), "one byte a pixel: read past the copy");
        assert!(!shm_buffer_usable(640, 480, 640 * 4 - 4), "one pixel short");
        assert!(!shm_buffer_usable(640, 480, 640 * 4 + 2), "not whole pixels");
        assert!(!shm_buffer_usable(640, 480, 640 * 4 + 260), "more padding than alignment");
        assert!(!shm_buffer_usable(0, 480, 0));
        assert!(!shm_buffer_usable(640, 0, 640 * 4));
        assert!(!shm_buffer_usable(MAX_SHM_SIDE + 1, 1, (MAX_SHM_SIDE + 1) * 4), "too wide");
        assert!(!shm_buffer_usable(1, MAX_SHM_SIDE + 1, 4), "too high");
    }

    #[test]
    fn a_shown_zone_is_answered_at_once() {
        assert!(frame_due(true, true, NOW, None, None));
        assert!(!frame_due(true, false, NOW, None, None), "not shown yet");
    }

    #[test]
    fn a_frame_rate_cap_holds_the_callback_back() {
        let cap = Some(Duration::from_millis(33));
        assert!(!frame_due(true, true, NOW, Some(MS_10), cap));
        assert!(frame_due(true, true, NOW, Some(Duration::from_millis(33)), cap));
        assert!(frame_due(true, true, NOW, None, cap), "the first callback");
    }

    #[test]
    fn a_hidden_zone_waits_for_the_fallback_even_when_a_swap_marked_it_shown() {
        assert!(!frame_due(false, true, NOW, None, None));
        assert!(!frame_due(false, false, MS_10, None, None));
        assert!(frame_due(false, false, FRAME_FALLBACK, None, None));
    }

    #[test]
    fn a_zone_the_master_did_not_show_is_answered_after_the_fallback() {
        assert!(!frame_due(true, false, Duration::from_millis(49), None, None));
        assert!(frame_due(true, false, FRAME_FALLBACK, None, None));
    }
}
