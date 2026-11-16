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

//! Zones on hardware planes ("underlay").
//!
//! A zone whose client sends dmabufs can be scanned out by a display plane of its own, under
//! the dashboard's plane, instead of being drawn into the dashboard as a texture. The renderer
//! then draws a transparent hole where the zone is (see `ExternalImage::on_plane`), and the
//! display blends the two planes. A client frame then costs one atomic commit of the zone's
//! plane instead of a redraw of the whole dashboard.
//!
//! Three threads meet here, all through one lock:
//! - the renderer reports, while it builds a frame, where each zone is on the screen (`place`)
//!   and asks whether to draw a hole (`on_plane`);
//! - the dashboard's KMS context puts the zone planes into each of its flips, through the
//!   scanout listener that `listen` registers (`MergedCommit`). Only these flips move a plane
//!   or switch it on or off where a hole comes or goes, so the hole and the plane change in the
//!   same frame. A flip also takes a zone's new frame;
//! - the bridge imports client buffers as KMS framebuffers, activates a zone (picks a free
//!   plane with a TEST_ONLY commit) and commits the new frames of zones on planes on its own
//!   (`pump`), at the place they have on screen, while no frame of the dashboard is being
//!   built. A zone's first frame goes on its plane under the texture the dashboard draws, and
//!   the next frame of the dashboard draws the hole.
//!
//! No commit waits for a client: a frame goes to the screen once its acquire fence signaled,
//! so a slow client delays its own frames only.
//!
//! A zone leaves its plane when it is hidden, its client goes away, a commit or an import
//! fails, or the renderer draws it with a transform a plane cannot show (a rotation, a flip:
//! `place` with None). The bridge then hands the frame the plane shows to the looper as the
//! zone's texture
//! (`take_shown`) before the zone is drawn as a texture again (`left`), and the first commit
//! whose frame draws no hole for the zone switches the plane off. Until that commit is on
//! screen the client does not get the buffer back (`in_scanout`).
//!
//! Limits of this first step: one display (the first KMS context that comes up after
//! `listen`), and the hole is drawn at full opacity, so a zone on a plane does not fade.

use std::collections::HashMap;
use std::os::fd::{BorrowedFd, OwnedFd};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use drm::buffer::{DrmFourcc, DrmModifier, Handle as GemHandle, PlanarBuffer};
use drm::control::atomic::AtomicModeReq;
use drm::control::{
    crtc, framebuffer, plane, property, AtomicCommitFlags, Device as ControlDevice, FbCmd2Flags,
};
use log::{debug, info, warn};

use super::drm_card::GbmDevice;
use super::scanout::{set_scanout_listener, MergedCommit, ScanoutListener, ScanoutPlane};

/// How long `pump` leaves the planes to a frame the renderer is building. A frame flips within
/// a vblank or two; one whose swap failed before its flip must not stop the planes for good.
const BUILD_TIMEOUT: Duration = Duration::from_millis(100);

/// Where a zone is on the screen, in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScreenRect {
    /// Left edge; may be negative (partly off screen).
    pub x: i32,
    /// Top edge; may be negative.
    pub y: i32,
    /// Width.
    pub width: u32,
    /// Height.
    pub height: u32,
}

/// The display a zone plane goes to: the plane of the KMS context that took the listener.
struct Owner {
    gbm: Arc<Mutex<GbmDevice>>,
    crtc: crtc::Handle,
    primary: plane::Handle,
    out_fence_ptr: Option<property::Handle>,
    screen: (u32, u32),
}

/// A client buffer as a KMS framebuffer, removed with the last reference. Never dropped while
/// the device lock is held (the drop takes it).
pub(crate) struct KmsFb {
    /// The device the framebuffer is on; None for a framebuffer of a test, which has none.
    gbm: Option<Arc<Mutex<GbmDevice>>>,
    fb: framebuffer::Handle,
    width: u32,
    height: u32,
    fourcc: u32,
}

impl Drop for KmsFb {
    fn drop(&mut self) {
        let Some(gbm) = &self.gbm else { return };
        // Removing a framebuffer that the committed state no longer uses is safe: a scanout
        // still in flight keeps its own reference in the kernel.
        match gbm.lock() {
            Ok(gbm) => {
                if let Err(e) = gbm.destroy_framebuffer(self.fb) {
                    warn!("zone plane: cannot remove framebuffer {:?}: {e}", self.fb);
                }
            }
            Err(e) => warn!("zone plane: device lock poisoned, framebuffer leaked: {e}"),
        }
    }
}

/// Called once with the fence after which the client may reuse the buffer (None: at once).
pub(crate) type Release = Box<dyn FnOnce(Option<OwnedFd>) + Send>;

/// One client frame for a zone plane.
pub(crate) struct PlaneFrame {
    fb: Arc<KmsFb>,
    /// The client buffer's serial (`hws_buffer_info::serial`).
    serial: u64,
    acquire: Option<OwnedFd>,
    release: Option<Release>,
}

impl PlaneFrame {
    /// A frame showing `fb`, the buffer `serial`; `acquire` signals when the client finished
    /// drawing it.
    pub(crate) fn new(
        fb: Arc<KmsFb>,
        serial: u64,
        acquire: Option<OwnedFd>,
        release: Release,
    ) -> PlaneFrame {
        PlaneFrame { fb, serial, acquire, release: Some(release) }
    }

    /// The client buffer's serial.
    pub(crate) fn serial(&self) -> u64 {
        self.serial
    }

    /// Drops the frame without giving the buffer back: whoever draws it now (the looper, as
    /// the zone's texture) does that.
    pub(crate) fn disarm(mut self) {
        self.release = None;
    }

    /// The client's acquire fence, for a texture made of the frame.
    pub(crate) fn take_acquire(&mut self) -> Option<OwnedFd> {
        self.acquire.take()
    }

    /// The client finished drawing the frame: its acquire fence signaled, or it has none.
    fn ready(&self) -> bool {
        self.acquire.as_ref().is_none_or(|fence| fence_signaled(fence, Duration::ZERO))
    }

    fn release(mut self, fence: Option<OwnedFd>) {
        if let Some(release) = self.release.take() {
            release(fence);
        }
    }
}

impl Drop for PlaneFrame {
    fn drop(&mut self) {
        // A frame dropped without `release` never reached the screen.
        if let Some(release) = self.release.take() {
            release(None);
        }
    }
}

/// Property handles of one plane.
#[derive(Clone, Copy)]
struct PlaneProps {
    fb_id: property::Handle,
    crtc_id: property::Handle,
    src_x: property::Handle,
    src_y: property::Handle,
    src_w: property::Handle,
    src_h: property::Handle,
    crtc_x: property::Handle,
    crtc_y: property::Handle,
    crtc_w: property::Handle,
    crtc_h: property::Handle,
    zpos: Option<property::Handle>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    /// Drawn into the dashboard as a texture (not on a plane yet, or hidden).
    Texture,
    /// Has a plane of its own.
    Active,
    /// Activation, an import or a commit failed: texture from now on.
    Failed,
}

struct Zone {
    /// Where the frame being built draws the zone (`place`); None: not drawn in it.
    placed: Option<ScreenRect>,
    /// The frame being built draws a hole for the zone (`on_plane` said so).
    hole: bool,
    /// Where the dashboard frame on screen draws the zone, and whether it draws a hole there.
    flipped: Option<ScreenRect>,
    hole_flipped: bool,
    mode: Mode,
    plane: Option<(plane::Handle, PlaneProps)>,
    /// Where the plane shows the zone; None: the plane is off.
    on_screen: Option<ScreenRect>,
    /// A frame went to the plane since the zone got it: the renderer draws a hole for it.
    lit: bool,
    /// Newest frame not yet committed.
    pending: Option<PlaneFrame>,
    /// Frame on screen (or committed to be).
    shown: Option<PlaneFrame>,
    /// The buffer of a frame handed to the looper (`take_shown`), which the plane shows until
    /// it is switched off.
    leaving: Option<u64>,
    /// The plane goes off with the first commit whose frame draws no hole for the zone.
    disable: bool,
    /// The looper reported the zone hidden: no activation until it is shown again.
    hidden: bool,
    /// The renderer could not place the zone on its plane: the bridge takes it off.
    leave_asked: bool,
}

impl Zone {
    fn new() -> Zone {
        Zone {
            placed: None,
            hole: false,
            flipped: None,
            hole_flipped: false,
            mode: Mode::Texture,
            plane: None,
            on_screen: None,
            lit: false,
            pending: None,
            shown: None,
            leaving: None,
            disable: false,
            hidden: false,
            leave_asked: false,
        }
    }

    /// The pending frame is there and its client finished drawing it.
    fn pending_ready(&self) -> bool {
        self.pending.as_ref().is_some_and(PlaneFrame::ready)
    }
}

/// What a commit does to the plane of one zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Change {
    /// The plane goes off.
    Off,
    /// The plane shows the zone at `rect`: its pending frame when `new_frame`, else the frame
    /// it showed.
    Show { rect: ScreenRect, new_frame: bool },
}

/// What the bridge does with a zone's new frame.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Want {
    /// Send it to the looper as a texture, as without planes.
    Texture,
    /// Try `activate`: the zone is drawn and has no plane yet.
    Activate,
    /// `queue` it: the zone is on its plane.
    Plane,
}

/// What a commit of the bridge (`pump`) did.
#[derive(Default, Debug, PartialEq, Eq)]
pub(crate) struct Pumped {
    /// Zones whose new frame went to the screen: their clients may draw the next one.
    pub(crate) shown: Vec<String>,
    /// Zones whose plane got its first frame: the dashboard has to draw their holes now.
    pub(crate) lit: Vec<String>,
    /// Zones whose commit failed: they leave their planes for good.
    pub(crate) failed: Vec<String>,
    /// Zones the renderer cannot place on their planes: they leave them.
    pub(crate) leave: Vec<String>,
}

/// Shared state; see the module docs for who takes the lock.
pub(crate) struct State {
    owner: Option<Owner>,
    enabled: bool,
    /// The display's plane has no zpos above 0: no zone can go under it.
    no_z_order: bool,
    zones: HashMap<String, Zone>,
    /// Out fence of the newest commit, until it signals.
    last_fence: Option<OwnedFd>,
    /// What the commit being made does, zone by zone.
    in_commit: Vec<(String, Change)>,
    /// Since when the renderer builds a frame that has not flipped yet.
    building: Option<Instant>,
    /// Buffers a commit took off a plane, with that commit's fence: scanned out until it
    /// signals. Without a fence (a driver without OUT_FENCE_PTR): until the next commit went
    /// through, which it can only once this one is done.
    retiring: Vec<(u64, Option<OwnedFd>)>,
    /// Zones whose new frame a flip of the dashboard showed, for the bridge's next `pump`.
    flip_shown: Vec<String>,
}

impl State {
    fn new() -> State {
        State {
            owner: None,
            enabled: false,
            no_z_order: false,
            zones: HashMap::new(),
            last_fence: None,
            in_commit: Vec::new(),
            building: None,
            retiring: Vec::new(),
            flip_shown: Vec::new(),
        }
    }
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State::new()));

fn lock() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Registers the zone planes with the next KMS context that comes up: they go to its CRTC,
/// under its plane, and into its flips. Call it before the display is added, that is before
/// the looper is created; `BridgeConfig::zone_plane` then lets zones go on planes.
pub(crate) fn listen() {
    set_scanout_listener(Arc::new(ZonePlaneListener));
}

/// The scanout listener of the zone planes (`listen`).
struct ZonePlaneListener;

impl ScanoutListener for ZonePlaneListener {
    fn scanout_started(&self, plane: &ScanoutPlane) {
        let mut state = lock();
        state.owner = Some(Owner {
            gbm: plane.device.clone(),
            crtc: plane.crtc,
            primary: plane.plane,
            out_fence_ptr: plane.out_fence_ptr,
            screen: (u32::from(plane.mode_size.0), u32::from(plane.mode_size.1)),
        });
        // Zones go under the display's plane, at zpos 0. A plane without zpos (virtio-gpu
        // has none), or one left at 0, keeps the driver's order, and a zone could cover it.
        if plane.zpos.is_none_or(|zpos| zpos == 0) {
            warn!("zone plane: the display's plane has no zpos above 0; zones stay textures");
            state.no_z_order = true;
            state.enabled = false;
        }
    }

    fn begin_commit(&self) -> Box<dyn MergedCommit + '_> {
        Box::new(DashboardFlip { state: lock(), with_planes: false })
    }
}

/// The zone planes' part of one flip of the dashboard. Holds the lock until the flip is done.
struct DashboardFlip {
    state: MutexGuard<'static, State>,
    /// The flip carries zone planes.
    with_planes: bool,
}

impl MergedCommit for DashboardFlip {
    fn add_to_request(&mut self, request: &mut AtomicModeReq) {
        if !self.state.in_use() {
            return;
        }
        // A commit of the bridge in flight makes this one fail with EBUSY. The bridge commits
        // only frames whose clients finished drawing them: this waits for a vblank at most.
        if !self.state.wait_idle(Duration::from_millis(50)) {
            warn!("zone plane: the previous commit did not finish within 50 ms");
        }
        let changes = self.state.plan_flip();
        self.state.add_changes(request, changes);
        self.with_planes = true;
    }

    fn committed(&mut self, fence: Option<OwnedFd>) {
        if self.with_planes {
            // The zones' replaced frames are released behind the flip's fence.
            self.state.flip_committed(fence);
        }
        self.state.frame_flipped(true);
    }

    fn failed(&mut self, _error: &std::io::Error) {
        if self.with_planes {
            self.state.commit_failed();
        }
        self.state.frame_flipped(false);
    }
}

/// Lets zones go on planes (`BridgeConfig::zone_plane`), unless the display's plane cannot be
/// above them.
pub(crate) fn enable() {
    let mut state = lock();
    if state.no_z_order {
        warn!(
            "zone plane: off, the display's plane has no zpos above 0; zones are drawn as textures"
        );
        return;
    }
    if state.owner.is_none() {
        warn!(
            "zone plane: off, no display plane is known (wayland_bridge::listen_for_zone_planes \
            comes before the looper); zones are drawn as textures"
        );
        return;
    }
    state.enabled = true;
    info!("zone plane: on (primary plane {:?})", state.owner.as_ref().map(|o| o.primary));
}

/// Where the frame the renderer builds draws the zone `tag`; None: with a transform that a
/// plane cannot show.
pub fn place(tag: &str, rect: Option<ScreenRect>) {
    lock().place(tag, rect);
}

/// True when the zone `tag` is shown by its plane in the frame the renderer builds: draw a
/// hole instead of its texture.
pub fn on_plane(tag: &str) -> bool {
    lock().on_plane(tag)
}

/// What to do with a new frame of `tag`.
pub(crate) fn want(tag: &str) -> Want {
    let state = lock();
    if state.owner.is_none() {
        return Want::Texture;
    }
    state.want(tag)
}

/// A plane-mapped client buffer: what `import` needs from it.
pub(crate) struct ClientBuffer<'a> {
    /// Size in pixels.
    pub width: u32,
    /// Size in pixels.
    pub height: u32,
    /// DRM fourcc.
    pub fourcc: u32,
    /// DRM modifier; None: implicit.
    pub modifier: Option<u64>,
    /// The dmabuf of plane 0.
    pub fd: BorrowedFd<'a>,
    /// Plane 0 offset.
    pub offset: u32,
    /// Plane 0 stride.
    pub stride: u32,
}

struct Planar {
    size: (u32, u32),
    format: DrmFourcc,
    modifier: Option<DrmModifier>,
    pitch: u32,
    offset: u32,
    handle: GemHandle,
}

impl PlanarBuffer for Planar {
    fn size(&self) -> (u32, u32) {
        self.size
    }
    fn format(&self) -> DrmFourcc {
        self.format
    }
    fn modifier(&self) -> Option<DrmModifier> {
        self.modifier
    }
    fn pitches(&self) -> [u32; 4] {
        [self.pitch, 0, 0, 0]
    }
    fn handles(&self) -> [Option<GemHandle>; 4] {
        [Some(self.handle), None, None, None]
    }
    fn offsets(&self) -> [u32; 4] {
        [self.offset, 0, 0, 0]
    }
}

/// Makes a KMS framebuffer of a client's dmabuf.
pub(crate) fn import(buffer: &ClientBuffer<'_>) -> Result<Arc<KmsFb>, String> {
    let gbm = lock().owner.as_ref().map(|o| o.gbm.clone()).ok_or("no display registered")?;
    let format = DrmFourcc::try_from(buffer.fourcc).map_err(|e| format!("fourcc: {e:?}"))?;
    let modifier = buffer.modifier.map(DrmModifier::from);
    let device = gbm.lock().map_err(|e| e.to_string())?;
    let handle = device.prime_fd_to_buffer(buffer.fd).map_err(|e| format!("prime import: {e}"))?;
    let planar = Planar {
        size: (buffer.width, buffer.height),
        format,
        modifier,
        pitch: buffer.stride,
        offset: buffer.offset,
        handle,
    };
    let flags = if modifier.is_some() { FbCmd2Flags::MODIFIERS } else { FbCmd2Flags::empty() };
    let fb = device.add_planar_framebuffer(&planar, flags);
    // The framebuffer holds its own reference to the buffer object. The handle is this device
    // fd's alone as long as EGL opens a DRM fd of its own (the Android platform display does):
    // an EGL on this very fd (a GBM platform display) would share it, and lose it here.
    if let Err(e) = device.close_buffer(handle) {
        warn!("zone plane: cannot close the imported handle: {e}");
    }
    drop(device);
    let fb = fb.map_err(|e| format!("AddFB2: {e}"))?;
    debug!(
        "zone plane: client buffer {}x{} {format:?} as framebuffer {fb:?}",
        buffer.width, buffer.height
    );
    Ok(Arc::new(KmsFb {
        gbm: Some(gbm),
        fb,
        width: buffer.width,
        height: buffer.height,
        fourcc: buffer.fourcc,
    }))
}

/// Picks a free plane that takes `fb` where the frame on screen draws the zone (TEST_ONLY), and
/// gives it to the zone. False: the zone stays a texture for good.
pub(crate) fn activate(tag: &str, fb: &KmsFb) -> bool {
    let mut state = lock();
    let State { owner, zones, .. } = &mut *state;
    let (Some(owner), Some(zone)) = (owner.as_ref(), zones.get(tag)) else {
        return false;
    };
    let Some(rect) = zone.flipped else {
        return false;
    };
    let taken: Vec<plane::Handle> = zones_planes(zones);
    let Some(zone) = zones.get_mut(tag) else {
        return false;
    };
    match pick_plane(owner, fb, rect, &taken) {
        Some((handle, props)) => {
            info!("zone plane {tag}: on plane {handle:?} at {rect:?}");
            zone.plane = Some((handle, props));
            zone.mode = Mode::Active;
            zone.lit = false;
            zone.on_screen = None;
            true
        }
        None => {
            warn!(
                "zone plane {tag}: no plane takes a {}x{} buffer at {rect:?}; drawn as a texture",
                fb.width, fb.height
            );
            zone.mode = Mode::Failed;
            false
        }
    }
}

fn zones_planes(zones: &HashMap<String, Zone>) -> Vec<plane::Handle> {
    zones.values().filter_map(|z| z.plane.map(|(h, _)| h)).collect()
}

fn pick_plane(
    owner: &Owner,
    fb: &KmsFb,
    rect: ScreenRect,
    taken: &[plane::Handle],
) -> Option<(plane::Handle, PlaneProps)> {
    let device = owner.gbm.lock().ok()?;
    let resources = device.resource_handles().ok()?;
    for handle in device.plane_handles().ok()? {
        if handle == owner.primary || taken.contains(&handle) {
            continue;
        }
        let Ok(info) = device.get_plane(handle) else { continue };
        if info.crtc().is_some()
            || !resources.filter_crtcs(info.possible_crtcs()).contains(&owner.crtc)
            || !info.formats().contains(&fb.fourcc)
        {
            continue;
        }
        let Some(props) = plane_props(&*device, handle) else { continue };
        let mut req = AtomicModeReq::new();
        if !add_plane(&mut req, owner, handle, &props, fb, rect) {
            return None; // entirely off screen: no plane would do
        }
        match device.atomic_commit(AtomicCommitFlags::TEST_ONLY, req) {
            Ok(()) => return Some((handle, props)),
            Err(e) => debug!("zone plane: plane {handle:?} refused: {e}"),
        }
    }
    None
}

fn plane_props<D: ControlDevice>(device: &D, handle: plane::Handle) -> Option<PlaneProps> {
    let props = device.get_properties(handle).ok()?.as_hashmap(device).ok()?;
    let get = |name: &str| props.get(name).map(|p| p.handle());
    Some(PlaneProps {
        fb_id: get("FB_ID")?,
        crtc_id: get("CRTC_ID")?,
        src_x: get("SRC_X")?,
        src_y: get("SRC_Y")?,
        src_w: get("SRC_W")?,
        src_h: get("SRC_H")?,
        crtc_x: get("CRTC_X")?,
        crtc_y: get("CRTC_Y")?,
        crtc_w: get("CRTC_W")?,
        crtc_h: get("CRTC_H")?,
        zpos: get("zpos"),
    })
}

/// Where a plane takes its pixels from and where it puts them: source in 16.16 fixed point
/// buffer pixels, destination in screen pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PlaneGeometry {
    src_x: u64,
    src_y: u64,
    src_w: u64,
    src_h: u64,
    crtc_x: i64,
    crtc_y: i64,
    crtc_w: u64,
    crtc_h: u64,
}

/// The geometry of a plane that shows a buffer of `fb_size` at `rect` on a screen of
/// `screen`: the part of `rect` outside the screen is cut off on both sides, the source scaled
/// from screen pixels to buffer pixels. None when nothing of `rect` is on screen.
fn plane_geometry(
    screen: (u32, u32),
    rect: ScreenRect,
    fb_size: (u32, u32),
) -> Option<PlaneGeometry> {
    let (sw, sh) = (i64::from(screen.0), i64::from(screen.1));
    let (x0, y0) = (i64::from(rect.x).max(0), i64::from(rect.y).max(0));
    let x1 = (i64::from(rect.x) + i64::from(rect.width)).min(sw);
    let y1 = (i64::from(rect.y) + i64::from(rect.height)).min(sh);
    if x1 <= x0 || y1 <= y0 || rect.width == 0 || rect.height == 0 {
        return None;
    }
    let (fw, fh) = (i64::from(fb_size.0) << 16, i64::from(fb_size.1) << 16);
    let scale_x = fw / i64::from(rect.width);
    let scale_y = fh / i64::from(rect.height);
    let src_x = (x0 - i64::from(rect.x)) * scale_x;
    let src_y = (y0 - i64::from(rect.y)) * scale_y;
    Some(PlaneGeometry {
        src_x: src_x as u64,
        src_y: src_y as u64,
        src_w: ((x1 - x0) * scale_x).min(fw - src_x) as u64,
        src_h: ((y1 - y0) * scale_y).min(fh - src_y) as u64,
        crtc_x: x0,
        crtc_y: y0,
        crtc_w: (x1 - x0) as u64,
        crtc_h: (y1 - y0) as u64,
    })
}

/// Adds the plane at `rect` showing `fb`. False when nothing of it is on screen.
fn add_plane(
    req: &mut AtomicModeReq,
    owner: &Owner,
    handle: plane::Handle,
    props: &PlaneProps,
    fb: &KmsFb,
    rect: ScreenRect,
) -> bool {
    let Some(g) = plane_geometry(owner.screen, rect, (fb.width, fb.height)) else {
        return false;
    };
    use property::Value::{SignedRange, UnsignedRange};
    req.add_property(handle, props.fb_id, property::Value::Framebuffer(Some(fb.fb)));
    req.add_property(handle, props.crtc_id, property::Value::CRTC(Some(owner.crtc)));
    req.add_property(handle, props.src_x, UnsignedRange(g.src_x));
    req.add_property(handle, props.src_y, UnsignedRange(g.src_y));
    req.add_property(handle, props.src_w, UnsignedRange(g.src_w));
    req.add_property(handle, props.src_h, UnsignedRange(g.src_h));
    req.add_property(handle, props.crtc_x, SignedRange(g.crtc_x));
    req.add_property(handle, props.crtc_y, SignedRange(g.crtc_y));
    req.add_property(handle, props.crtc_w, UnsignedRange(g.crtc_w));
    req.add_property(handle, props.crtc_h, UnsignedRange(g.crtc_h));
    // Under the dashboard: the primary plane is raised to zpos 1 (display param z_order).
    if let Some(zpos) = props.zpos {
        req.add_property(handle, zpos, UnsignedRange(0));
    }
    true
}

/// Switches the plane off.
fn add_plane_off(req: &mut AtomicModeReq, handle: plane::Handle, props: &PlaneProps) {
    req.add_property(handle, props.fb_id, property::Value::Framebuffer(None));
    req.add_property(handle, props.crtc_id, property::Value::CRTC(None));
}

/// A new frame of a zone on its plane; replaces one not committed yet, which never reached the
/// screen and is given back at once.
pub(crate) fn queue(tag: &str, frame: PlaneFrame) {
    lock().queue(tag, frame);
}

/// The zone `tag` is hidden: no activation until `show`. The bridge takes it off its plane.
pub(crate) fn hide(tag: &str) {
    if let Some(zone) = lock().zones.get_mut(tag) {
        zone.hidden = true;
    }
}

/// The zone is shown again: its next frame may activate it.
pub(crate) fn show(tag: &str) {
    if let Some(zone) = lock().zones.get_mut(tag) {
        zone.hidden = false;
    }
}

/// First step of taking a zone off its plane: the frame for the looper to draw as the zone's
/// texture from now on. That is the frame the plane shows, which it keeps showing, with the
/// hole, until `left`; or, before the plane showed any, the zone's first frame for it, which
/// the looper draws already (sent without a release at activation).
pub(crate) fn take_shown(tag: &str) -> Option<PlaneFrame> {
    lock().take_shown(tag)
}

/// Second step: the zone is drawn as a texture again (`failed`: for good), and its plane goes
/// off with the first commit whose frame draws no hole for it.
pub(crate) fn left(tag: &str, failed: bool) {
    lock().left(tag, failed);
}

/// True while a plane may still scan out the buffer `serial`: it is not given back before.
pub(crate) fn in_scanout(serial: u64) -> bool {
    lock().in_scanout(serial)
}

/// True when the fence is gone or signals within `timeout`.
pub(crate) fn fence_signaled(fence: &OwnedFd, timeout: Duration) -> bool {
    let ts = rustix::event::Timespec {
        tv_sec: timeout.as_secs() as _,
        tv_nsec: timeout.subsec_nanos() as _,
    };
    let mut fds = [rustix::event::PollFd::new(fence, rustix::event::PollFlags::IN)];
    match rustix::event::poll(&mut fds, Some(&ts)) {
        Ok(n) => n > 0,
        Err(e) => {
            warn!("zone plane: poll on a commit fence failed: {e}");
            true
        }
    }
}

impl State {
    /// True when the dashboard's flips have to carry zone planes.
    pub(crate) fn in_use(&self) -> bool {
        self.enabled && self.zones.values().any(|z| z.plane.is_some())
    }

    /// Waits for the newest commit (possibly the bridge's) to finish. False on timeout.
    pub(crate) fn wait_idle(&mut self, timeout: Duration) -> bool {
        match &self.last_fence {
            Some(fence) if !fence_signaled(fence, timeout) => false,
            _ => {
                self.last_fence = None;
                true
            }
        }
    }

    fn place(&mut self, tag: &str, rect: Option<ScreenRect>) {
        if !self.enabled {
            return;
        }
        self.building.get_or_insert_with(Instant::now);
        let zone = self.zones.entry(tag.to_string()).or_insert_with(Zone::new);
        if zone.flipped != rect {
            debug!("zone plane {tag}: at {rect:?}");
        }
        zone.placed = rect;
        // Its plane stays where it is (with the hole drawn as the frame says) until the bridge
        // took it off.
        if rect.is_none() && zone.mode == Mode::Active && !zone.leave_asked {
            info!("zone plane {tag}: drawn with a transform a plane cannot show");
            zone.leave_asked = true;
        }
    }

    fn on_plane(&mut self, tag: &str) -> bool {
        let Some(zone) = self.zones.get_mut(tag) else {
            return false;
        };
        zone.hole = zone.mode == Mode::Active && zone.lit;
        zone.hole
    }

    fn want(&self, tag: &str) -> Want {
        if !self.enabled {
            return Want::Texture;
        }
        match self.zones.get(tag) {
            Some(z) if z.mode == Mode::Active => Want::Plane,
            // Not while the plane it had is still on: a plane picked now would leave that one
            // on for good.
            Some(z)
                if z.mode == Mode::Texture
                    && z.plane.is_none()
                    && !z.hidden
                    && z.flipped.is_some()
                    && !z.hole_flipped =>
            {
                Want::Activate
            }
            _ => Want::Texture,
        }
    }

    fn queue(&mut self, tag: &str, frame: PlaneFrame) {
        match self.zones.get_mut(tag) {
            // The zone's first frame for the plane is also its texture (the bridge sent it
            // without a release) until the plane shows it: it is kept, and the newer one is
            // given back, so that the texture's buffer stays with the master.
            Some(zone) if zone.mode == Mode::Active && !zone.lit && zone.pending.is_some() => {
                drop(frame)
            }
            Some(zone) if zone.mode == Mode::Active => zone.pending = Some(frame),
            _ => drop(frame),
        }
    }

    fn take_shown(&mut self, tag: &str) -> Option<PlaneFrame> {
        let zone = self.zones.get_mut(tag)?;
        if zone.mode == Mode::Active && !zone.lit {
            // Its buffer is the looper's texture: it goes back to the client with the texture,
            // not when the dropped frame would give it back now.
            return zone.pending.take();
        }
        zone.pending = None;
        let frame = zone.shown.take()?;
        if zone.plane.is_some() {
            zone.leaving = Some(frame.serial);
        }
        Some(frame)
    }

    fn left(&mut self, tag: &str, failed: bool) {
        let Some(zone) = self.zones.get_mut(tag) else {
            return;
        };
        if zone.mode == Mode::Active {
            info!("zone plane {tag}: off");
        }
        if failed || zone.mode == Mode::Failed {
            zone.mode = Mode::Failed;
        } else {
            zone.mode = Mode::Texture;
        }
        zone.lit = false;
        zone.pending = None;
        zone.leave_asked = false;
        zone.disable = zone.plane.is_some();
    }

    fn in_scanout(&mut self, serial: u64) -> bool {
        self.retiring
            .retain(|(_, fence)| fence.as_ref().is_none_or(|f| !fence_signaled(f, Duration::ZERO)));
        self.retiring.iter().any(|(s, _)| *s == serial)
            || self.zones.values().any(|z| {
                z.leaving == Some(serial) || z.shown.as_ref().is_some_and(|f| f.serial == serial)
            })
    }

    /// False while the renderer builds a frame: its flip carries the planes then.
    fn may_pump(&self) -> bool {
        self.building.is_none_or(|since| since.elapsed() >= BUILD_TIMEOUT)
    }

    /// The flip of the frame the renderer built: a plane goes where the frame draws its hole,
    /// on where a hole comes and off where one goes, and a zone's new frame goes with it once
    /// its client finished drawing it.
    fn plan_flip(&self) -> Vec<(String, Change)> {
        let mut changes = Vec::new();
        for (tag, z) in &self.zones {
            if z.plane.is_none() {
                continue;
            }
            if z.disable || z.mode != Mode::Active || !z.hole {
                // Off once the frame draws no hole for it: nothing may show through then. A
                // plane being switched off waits for a frame without its hole.
                if (z.disable || z.on_screen.is_some()) && !z.hole {
                    changes.push((tag.clone(), Change::Off));
                }
                continue;
            }
            let Some(rect) = z.placed else { continue };
            let new_frame = z.pending_ready();
            if !new_frame && (z.shown.is_none() || z.on_screen == Some(rect)) {
                continue;
            }
            changes.push((tag.clone(), Change::Show { rect, new_frame }));
        }
        changes
    }

    /// A commit of the bridge between two flips: new frames at the places the planes have on
    /// screen, a zone's first frame where the frame on screen draws it as a texture, and
    /// planes off whose zones the frame on screen draws no hole for.
    fn plan_pump(&self) -> Vec<(String, Change)> {
        let mut changes = Vec::new();
        for (tag, z) in &self.zones {
            if z.plane.is_none() {
                continue;
            }
            if z.disable {
                if !z.hole_flipped {
                    changes.push((tag.clone(), Change::Off));
                }
                continue;
            }
            if z.mode != Mode::Active || !z.pending_ready() {
                continue;
            }
            let rect = if z.lit { z.on_screen } else { z.flipped.filter(|_| !z.hole_flipped) };
            if let Some(rect) = rect {
                changes.push((tag.clone(), Change::Show { rect, new_frame: true }));
            }
        }
        changes
    }

    /// Adds `changes` to `req`, and keeps them for `committed`.
    fn add_changes(&mut self, req: &mut AtomicModeReq, changes: Vec<(String, Change)>) {
        self.in_commit.clear();
        let Some(owner) = self.owner.as_ref() else { return };
        for (tag, change) in changes {
            let Some(zone) = self.zones.get(&tag) else { continue };
            let Some((handle, props)) = zone.plane else { continue };
            let change = match change {
                Change::Off => {
                    add_plane_off(req, handle, &props);
                    change
                }
                Change::Show { rect, new_frame } => {
                    let frame = if new_frame { zone.pending.as_ref() } else { zone.shown.as_ref() };
                    let Some(frame) = frame else { continue };
                    if add_plane(req, owner, handle, &props, &frame.fb, rect) {
                        change
                    } else if zone.on_screen.is_some() {
                        // Moved off screen: off, back when it moves in.
                        add_plane_off(req, handle, &props);
                        Change::Off
                    } else {
                        continue;
                    }
                }
            };
            self.in_commit.push((tag, change));
        }
    }

    /// The commit with `add_changes`' planes went through; `out_fence` signals when it is on
    /// screen. The frames it replaced are released behind that fence. Returns what it showed.
    fn committed(&mut self, out_fence: Option<OwnedFd>) -> Pumped {
        let dup = |fence: &Option<OwnedFd>| fence.as_ref().and_then(|f| f.try_clone().ok());
        let mut done = Pumped::default();
        let State { zones, retiring, in_commit, .. } = self;
        // This commit went through: the one before it is done, and what it took off a plane
        // without a fence is no longer scanned out.
        retiring.retain(|(_, fence)| fence.is_some());
        for (tag, change) in std::mem::take(in_commit) {
            let Some(zone) = zones.get_mut(&tag) else { continue };
            match change {
                Change::Off => {
                    zone.on_screen = None;
                    if zone.disable {
                        zone.disable = false;
                        zone.plane = None;
                        if let Some(serial) = zone.leaving.take() {
                            retiring.push((serial, dup(&out_fence)));
                        }
                        if let Some(old) = zone.shown.take() {
                            old.release(dup(&out_fence));
                        }
                    }
                }
                Change::Show { rect, new_frame } => {
                    zone.on_screen = Some(rect);
                    let Some(mut new) = zone.pending.take().filter(|_| new_frame) else {
                        continue;
                    };
                    new.acquire = None; // the kernel took its reference
                    if let Some(old) = zone.shown.replace(new) {
                        if out_fence.is_none() {
                            // No fence to wait for: scanned out until the next commit.
                            retiring.push((old.serial, None));
                        }
                        old.release(dup(&out_fence));
                    }
                    if !zone.lit {
                        zone.lit = true;
                        done.lit.push(tag.clone());
                    }
                    done.shown.push(tag);
                }
            }
        }
        self.last_fence = out_fence;
        done
    }

    /// The commit failed: nothing of it applies. Zones keep their frames.
    pub(crate) fn commit_failed(&mut self) {
        self.in_commit.clear();
    }

    /// The renderer's frame went to the screen (`flipped`), or its flip failed: the next frame
    /// places the zones anew.
    fn frame_flipped(&mut self, flipped: bool) {
        for zone in self.zones.values_mut() {
            if flipped {
                zone.flipped = zone.placed;
                zone.hole_flipped = zone.hole;
            }
            zone.placed = None;
            zone.hole = false;
        }
        self.building = None;
    }
}

/// Commits the zone planes' new frames on their own, and switches planes off that no frame on
/// screen needs, while the renderer builds no frame and the newest commit has finished.
/// Called on the bridge thread.
pub(crate) fn pump() -> Pumped {
    let mut state = lock();
    let leave: Vec<String> =
        state.zones.iter().filter(|(_, z)| z.leave_asked).map(|(tag, _)| tag.clone()).collect();
    let flipped = std::mem::take(&mut state.flip_shown);
    let mut done = state.pump();
    done.shown.extend(flipped);
    Pumped { leave, ..done }
}

/// True when the zone `tag` has a plane of its own: its frames go there, and its client's
/// frame callbacks follow the plane's commits (`Pumped::shown`), not the dashboard's.
pub(crate) fn active(tag: &str) -> bool {
    lock().zones.get(tag).is_some_and(|z| z.mode == Mode::Active)
}

impl State {
    /// A flip of the dashboard with zone planes went through: as `committed`, and the zones
    /// whose new frame it showed go to the bridge with its next `pump`.
    fn flip_committed(&mut self, fence: Option<OwnedFd>) {
        let done = self.committed(fence);
        self.flip_shown.extend(done.shown);
    }

    /// `pump` without the zones to take off.
    fn pump(&mut self) -> Pumped {
        let state = self;
        if !state.enabled || !state.may_pump() {
            return Pumped::default();
        }
        let changes = state.plan_pump();
        if changes.is_empty() || !state.wait_idle(Duration::ZERO) {
            return Pumped::default();
        }
        let Some((gbm, crtc, out_fence_ptr)) =
            state.owner.as_ref().map(|o| (o.gbm.clone(), o.crtc, o.out_fence_ptr))
        else {
            return Pumped::default();
        };
        let mut req = AtomicModeReq::new();
        state.add_changes(&mut req, changes);
        if state.in_commit.is_empty() {
            return Pumped::default();
        }
        let mut out_fence_64: u64 = !0;
        if let Some(prop) = out_fence_ptr {
            req.add_property(
                crtc,
                prop,
                property::Value::UnsignedRange(&mut out_fence_64 as *mut u64 as u64),
            );
        }
        let result = match gbm.lock() {
            Ok(device) => device.atomic_commit(AtomicCommitFlags::NONBLOCK, req),
            Err(e) => {
                warn!("zone plane: device lock poisoned: {e}");
                state.commit_failed();
                return Pumped::default();
            }
        };
        match result {
            Ok(()) => {
                // Some drivers write only 4 bytes of the fd (see extract_kms_fence).
                let raw = out_fence_64 as i32;
                let fence = (raw >= 0).then(|| {
                    // SAFETY: the commit succeeded and handed us this new fd.
                    unsafe { <OwnedFd as std::os::fd::FromRawFd>::from_raw_fd(raw) }
                });
                state.committed(fence)
            }
            Err(e) if e.raw_os_error() == Some(rustix::io::Errno::BUSY.raw_os_error()) => {
                state.commit_failed();
                Pumped::default() // a flip of the dashboard is in flight: next poll
            }
            Err(e) => {
                warn!("zone plane: commit failed ({e}); its zones fall back to textures");
                let failed = std::mem::take(&mut state.in_commit);
                Pumped {
                    failed: failed.into_iter().map(|(tag, _)| tag).collect(),
                    ..Pumped::default()
                }
            }
        }
    }
}

/// The process-wide state for tests of the bridge, which calls the functions of this module.
#[cfg(test)]
pub(crate) mod test_state {
    use super::*;

    /// Held by every test that uses the process-wide state: tests run in parallel.
    pub(crate) static LOCK: Mutex<()> = Mutex::new(());

    /// Zone planes switched on, without a display and without zones.
    pub(crate) fn reset() {
        *lock() = State { enabled: true, ..State::new() };
    }

    /// A framebuffer of no device.
    pub(crate) fn framebuffer() -> Arc<KmsFb> {
        Arc::new(KmsFb {
            gbm: None,
            fb: drm::control::from_u32(1).expect("a handle"),
            width: 4,
            height: 4,
            fourcc: 0x3432_5258,
        })
    }

    /// `tag` on its plane, which shows `frame` (`lit`), or which waits for its first frame
    /// `frame` (not `lit`, as right after `activate`).
    pub(crate) fn put_zone(tag: &str, frame: PlaneFrame, lit: bool) {
        let mut state = lock();
        let mut zone = Zone::new();
        zone.mode = Mode::Active;
        let id = drm::control::from_u32(50).expect("a handle");
        let props = PlaneProps {
            fb_id: id,
            crtc_id: id,
            src_x: id,
            src_y: id,
            src_w: id,
            src_h: id,
            crtc_x: id,
            crtc_y: id,
            crtc_w: id,
            crtc_h: id,
            zpos: None,
        };
        zone.plane = Some((drm::control::from_u32(60).expect("a handle"), props));
        zone.lit = lit;
        if lit {
            zone.shown = Some(frame);
        } else {
            zone.pending = Some(frame);
        }
        state.zones.insert(tag.to_string(), zone);
    }

    /// The zone `tag` is on a plane (Mode::Active).
    pub(crate) fn active(tag: &str) -> bool {
        lock().zones.get(tag).is_some_and(|z| z.mode == Mode::Active)
    }

    /// The commit that switches the plane of `tag` off went through, with `fence`.
    pub(crate) fn plane_switched_off(tag: &str, fence: Option<OwnedFd>) {
        let mut state = lock();
        state.in_commit = vec![(tag.to_string(), Change::Off)];
        state.committed(fence);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixStream;

    const TAG: &str = "#zone/a";
    const R1: ScreenRect = ScreenRect { x: 10, y: 20, width: 100, height: 50 };
    const R2: ScreenRect = ScreenRect { x: 10, y: 80, width: 100, height: 50 };

    /// The serials of the buffers given back, in order.
    type Released = Arc<Mutex<Vec<u64>>>;

    fn handle<T: From<drm::control::RawResourceHandle>>(id: u32) -> T {
        drm::control::from_u32(id).expect("a handle")
    }

    fn props() -> PlaneProps {
        PlaneProps {
            fb_id: handle(1),
            crtc_id: handle(2),
            src_x: handle(3),
            src_y: handle(4),
            src_w: handle(5),
            src_h: handle(6),
            crtc_x: handle(7),
            crtc_y: handle(8),
            crtc_w: handle(9),
            crtc_h: handle(10),
            zpos: None,
        }
    }

    /// A fence that signals when `signal` is dropped.
    fn fence() -> (OwnedFd, UnixStream) {
        let (fence, signal) = UnixStream::pair().expect("a socket pair");
        (fence.into(), signal)
    }

    /// A frame of the buffer `serial`; `acquire`: the client's fence, None when it is done.
    fn frame(serial: u64, acquire: Option<OwnedFd>, released: &Released) -> PlaneFrame {
        let fb = Arc::new(KmsFb {
            gbm: None,
            fb: handle(100 + serial as u32),
            width: 100,
            height: 50,
            fourcc: 0x3432_5258,
        });
        let released = released.clone();
        PlaneFrame::new(
            fb,
            serial,
            acquire,
            Box::new(move |_| released.lock().unwrap().push(serial)),
        )
    }

    fn enabled() -> State {
        State { enabled: true, ..State::new() }
    }

    /// A zone on its plane that shows the buffer `serial` at `rect`, as after a few frames.
    fn lit_zone(state: &mut State, serial: u64, rect: ScreenRect, released: &Released) {
        let mut zone = Zone::new();
        zone.mode = Mode::Active;
        zone.plane = Some((handle(50), props()));
        zone.lit = true;
        zone.on_screen = Some(rect);
        zone.flipped = Some(rect);
        zone.hole_flipped = true;
        zone.shown = Some(frame(serial, None, released));
        state.zones.insert(TAG.to_string(), zone);
    }

    /// What the renderer does for one frame that draws the zone at `rect`.
    fn build_frame(state: &mut State, rect: ScreenRect) -> bool {
        state.place(TAG, Some(rect));
        state.on_plane(TAG)
    }

    /// The changes as a commit takes them (no device: they are only kept).
    fn commit(state: &mut State, changes: Vec<(String, Change)>) -> Pumped {
        state.in_commit = changes;
        state.committed(None)
    }

    #[test]
    fn a_plane_is_cut_to_the_screen_and_scaled_to_its_buffer() {
        let screen = (1920, 1080);
        // half a 400 x 300 rect left of the screen, a 800 x 600 buffer: twice the pixels
        let rect = ScreenRect { x: -100, y: 50, width: 400, height: 300 };
        assert_eq!(
            plane_geometry(screen, rect, (800, 600)),
            Some(PlaneGeometry {
                src_x: 200 << 16,
                src_y: 0,
                src_w: 600 << 16,
                src_h: 600 << 16,
                crtc_x: 0,
                crtc_y: 50,
                crtc_w: 300,
                crtc_h: 300,
            })
        );
        // past the bottom right corner, one buffer pixel a screen pixel
        let rect = ScreenRect { x: 1800, y: 1000, width: 240, height: 160 };
        assert_eq!(
            plane_geometry(screen, rect, (240, 160)),
            Some(PlaneGeometry {
                src_x: 0,
                src_y: 0,
                src_w: 120 << 16,
                src_h: 80 << 16,
                crtc_x: 1800,
                crtc_y: 1000,
                crtc_w: 120,
                crtc_h: 80,
            })
        );
        // a fractional scale: 3 buffer pixels on 2 screen pixels
        let rect = ScreenRect { x: 0, y: 0, width: 200, height: 100 };
        let g = plane_geometry(screen, rect, (300, 150)).unwrap();
        assert_eq!((g.src_w, g.src_h), (300 << 16, 150 << 16));
    }

    #[test]
    fn a_plane_off_screen_or_of_no_size_is_none() {
        let screen = (1920, 1080);
        let left = ScreenRect { x: -400, y: 0, width: 400, height: 300 };
        let below = ScreenRect { x: 0, y: 1080, width: 400, height: 300 };
        let empty = ScreenRect { x: 0, y: 0, width: 0, height: 300 };
        for rect in [left, below, empty] {
            assert_eq!(plane_geometry(screen, rect, (400, 300)), None, "{rect:?}");
        }
    }

    #[test]
    fn only_the_flip_moves_a_plane_and_pump_keeps_it_where_it_is() {
        let released = Released::default();
        let mut state = enabled();
        lit_zone(&mut state, 1, R1, &released);
        // The renderer builds a frame that scrolls the zone to R2.
        assert!(build_frame(&mut state, R2), "the hole is drawn");
        state.zones.get_mut(TAG).unwrap().pending = Some(frame(2, None, &released));
        assert!(!state.may_pump(), "pump leaves the planes to the frame being built");
        // Had it run, it would have shown the new frame where the plane is, not at R2.
        assert_eq!(
            state.plan_pump(),
            vec![(TAG.to_string(), Change::Show { rect: R1, new_frame: true })]
        );
        // The flip moves the plane with the hole, and takes the new frame along.
        assert_eq!(
            state.plan_flip(),
            vec![(TAG.to_string(), Change::Show { rect: R2, new_frame: true })]
        );
        let changes = state.plan_flip();
        let done = commit(&mut state, changes);
        state.frame_flipped(true);
        assert_eq!(done.shown, vec![TAG.to_string()]);
        assert_eq!(state.zones[TAG].on_screen, Some(R2));
        assert!(state.may_pump());
        assert_eq!(*released.lock().unwrap(), vec![1], "the replaced frame is given back");
    }

    #[test]
    fn a_new_frame_that_a_flip_shows_goes_to_the_bridge() {
        let released = Released::default();
        let mut state = enabled();
        lit_zone(&mut state, 1, R1, &released);
        state.zones.get_mut(TAG).unwrap().pending = Some(frame(2, None, &released));
        assert!(build_frame(&mut state, R1));
        state.in_commit = state.plan_flip();
        state.flip_committed(None);
        assert_eq!(state.flip_shown, vec![TAG.to_string()], "for the bridge's next pump");
    }

    #[test]
    fn a_frame_that_does_not_move_leaves_the_plane_alone() {
        let released = Released::default();
        let mut state = enabled();
        lit_zone(&mut state, 1, R1, &released);
        assert!(build_frame(&mut state, R1));
        assert!(state.plan_flip().is_empty());
    }

    #[test]
    fn a_frame_its_client_did_not_finish_waits_for_pump() {
        let released = Released::default();
        let mut state = enabled();
        lit_zone(&mut state, 1, R1, &released);
        let (acquire, signal) = fence();
        state.zones.get_mut(TAG).unwrap().pending = Some(frame(2, Some(acquire), &released));
        assert!(build_frame(&mut state, R1));
        assert!(state.plan_flip().is_empty(), "the flip does not wait for the client");
        state.frame_flipped(true);
        assert!(state.plan_pump().is_empty(), "nor does pump");
        drop(signal);
        assert_eq!(
            state.plan_pump(),
            vec![(TAG.to_string(), Change::Show { rect: R1, new_frame: true })]
        );
    }

    #[test]
    fn a_zone_s_first_frame_goes_under_its_texture_and_then_lights_the_hole() {
        let released = Released::default();
        let mut state = enabled();
        // The frame on screen draws the zone as a texture at R1.
        assert!(!build_frame(&mut state, R1));
        state.frame_flipped(true);
        assert_eq!(state.want(TAG), Want::Activate);
        // activate(), without a device
        let zone = state.zones.get_mut(TAG).unwrap();
        zone.mode = Mode::Active;
        zone.plane = Some((handle(50), props()));
        state.queue(TAG, frame(1, None, &released));
        state.queue(TAG, frame(2, None, &released));
        assert_eq!(
            *released.lock().unwrap(),
            vec![2],
            "the first frame is kept, it is the texture"
        );
        assert!(!state.on_plane(TAG), "no hole before the plane shows a frame");
        assert_eq!(
            state.plan_pump(),
            vec![(TAG.to_string(), Change::Show { rect: R1, new_frame: true })]
        );
        let changes = state.plan_pump();
        let done = commit(&mut state, changes);
        assert_eq!(done.lit, vec![TAG.to_string()], "the dashboard draws the hole now");
        assert!(build_frame(&mut state, R1));
    }

    #[test]
    fn a_zone_leaves_its_plane_after_its_frame_was_handed_over() {
        let released = Released::default();
        let mut state = enabled();
        lit_zone(&mut state, 7, R1, &released);
        // The bridge hands the shown frame to the looper; the plane still shows it.
        let shown = state.take_shown(TAG).expect("the shown frame");
        assert_eq!(shown.serial(), 7);
        shown.disarm();
        assert!(state.in_scanout(7));
        assert!(build_frame(&mut state, R1), "the hole stays until the zone has left");
        state.frame_flipped(true);
        state.left(TAG, false);
        assert_eq!(state.want(TAG), Want::Texture, "no new plane while the old one is on");
        // The frame flipped last still drew the hole: the plane stays.
        assert!(state.plan_pump().is_empty());
        // The next frame draws the texture, and its flip switches the plane off.
        assert!(!build_frame(&mut state, R1));
        assert_eq!(state.plan_flip(), vec![(TAG.to_string(), Change::Off)]);
        let (out_fence, on_screen) = fence();
        state.in_commit = state.plan_flip();
        state.committed(Some(out_fence));
        state.frame_flipped(true);
        assert!(state.zones[TAG].plane.is_none());
        assert!(state.in_scanout(7), "scanned out until the flip is on screen");
        drop(on_screen);
        assert!(!state.in_scanout(7));
        assert!(released.lock().unwrap().is_empty(), "the looper gives the buffer back");
        assert_eq!(state.want(TAG), Want::Activate, "the plane is free again");
    }

    #[test]
    fn a_zone_that_leaves_before_its_plane_showed_a_frame_hands_over_its_first_frame() {
        let released = Released::default();
        let mut state = enabled();
        let mut zone = Zone::new();
        zone.mode = Mode::Active;
        zone.plane = Some((handle(50), props()));
        state.zones.insert(TAG.to_string(), zone);
        state.queue(TAG, frame(1, None, &released));
        let first = state.take_shown(TAG).expect("the first frame, the zone's texture");
        assert_eq!(first.serial(), 1);
        first.disarm();
        state.left(TAG, true);
        assert!(released.lock().unwrap().is_empty(), "the texture's buffer was given back");
    }

    #[test]
    fn without_an_out_fence_a_plane_s_buffer_waits_for_the_next_commit() {
        let released = Released::default();
        let mut state = enabled();
        lit_zone(&mut state, 7, R1, &released);
        state.take_shown(TAG).expect("the shown frame").disarm();
        state.left(TAG, false);
        state.in_commit = vec![(TAG.to_string(), Change::Off)];
        state.committed(None);
        assert!(state.in_scanout(7), "the switch off may not be on screen yet");
        state.committed(None);
        assert!(!state.in_scanout(7), "a later commit went through");
    }

    #[test]
    fn without_an_out_fence_a_replaced_frame_waits_for_the_next_commit() {
        let released = Released::default();
        let mut state = enabled();
        lit_zone(&mut state, 1, R1, &released);
        state.zones.get_mut(TAG).unwrap().pending = Some(frame(2, None, &released));
        state.in_commit = state.plan_pump();
        state.committed(None);
        assert_eq!(*released.lock().unwrap(), vec![1]);
        assert!(state.in_scanout(1), "the new frame may not be on screen yet");
        state.committed(None);
        assert!(!state.in_scanout(1));
    }

    #[test]
    fn a_hidden_zone_s_plane_goes_off_with_pump() {
        let released = Released::default();
        let mut state = enabled();
        lit_zone(&mut state, 1, R1, &released);
        // The frame on screen no longer draws the zone.
        state.frame_flipped(true);
        hide_in(&mut state);
        let shown = state.take_shown(TAG).unwrap();
        drop(shown); // the zone is not drawn: the buffer goes back (after the plane is off)
        state.left(TAG, false);
        assert_eq!(state.plan_pump(), vec![(TAG.to_string(), Change::Off)]);
        assert_eq!(state.want(TAG), Want::Texture, "hidden");
    }

    fn hide_in(state: &mut State) {
        state.zones.get_mut(TAG).unwrap().hidden = true;
    }

    #[test]
    fn a_zone_not_drawn_in_a_frame_has_its_plane_off_until_it_is_drawn_again() {
        let released = Released::default();
        let mut state = enabled();
        lit_zone(&mut state, 1, R1, &released);
        state.building = Some(Instant::now()); // a frame without the zone
        assert_eq!(state.plan_flip(), vec![(TAG.to_string(), Change::Off)]);
        let changes = state.plan_flip();
        commit(&mut state, changes);
        state.frame_flipped(true);
        assert!(build_frame(&mut state, R1), "still lit: drawn as a hole when it is back");
        assert_eq!(
            state.plan_flip(),
            vec![(TAG.to_string(), Change::Show { rect: R1, new_frame: false })]
        );
    }

    #[test]
    fn a_failed_commit_keeps_the_frames() {
        let released = Released::default();
        let mut state = enabled();
        lit_zone(&mut state, 1, R1, &released);
        state.zones.get_mut(TAG).unwrap().pending = Some(frame(2, None, &released));
        state.in_commit = state.plan_pump();
        state.commit_failed();
        let zone = &state.zones[TAG];
        assert_eq!(zone.pending.as_ref().map(PlaneFrame::serial), Some(2));
        assert_eq!(zone.shown.as_ref().map(PlaneFrame::serial), Some(1));
        assert!(released.lock().unwrap().is_empty());
    }

    #[test]
    fn a_failed_zone_is_not_activated_again() {
        let released = Released::default();
        let mut state = enabled();
        lit_zone(&mut state, 1, R1, &released);
        drop(state.take_shown(TAG));
        state.left(TAG, true);
        commit(&mut state, vec![(TAG.to_string(), Change::Off)]);
        assert_eq!(state.want(TAG), Want::Texture);
        assert_eq!(state.zones[TAG].mode, Mode::Failed);
    }

    #[test]
    fn a_zone_drawn_with_a_transform_a_plane_cannot_show_leaves_its_plane() {
        let released = Released::default();
        let mut state = enabled();
        lit_zone(&mut state, 1, R1, &released);
        state.place(TAG, None);
        assert!(state.on_plane(TAG), "the hole stays until the bridge took the zone off");
        assert!(state.plan_flip().is_empty(), "and the plane stays where it is");
        assert!(state.zones[TAG].leave_asked);
        drop(state.take_shown(TAG));
        state.left(TAG, false);
        assert!(!state.zones[TAG].leave_asked);
        state.frame_flipped(true);
        assert_eq!(state.want(TAG), Want::Texture, "not placed: no plane");
    }
}
