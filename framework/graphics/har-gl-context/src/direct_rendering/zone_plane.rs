/*
 * Copyright (C) 2026 The Android Open Source Project
 *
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
//! - the bridge imports client buffers as KMS framebuffers, activates a zone (picks a free
//!   plane with a TEST_ONLY commit) and commits new frames of active zones on their own
//!   (`pump`), when the dashboard is idle;
//! - the renderer reports where each zone is on the screen (`place`) and asks whether to draw
//!   a hole (`on_plane`);
//! - the dashboard's KMS context puts the zones' planes into each of its flips, through the
//!   scanout listener that `listen` registers (`MergedCommit`), so the hole and the plane move
//!   together, and waits for a commit of the bridge to finish first (two nonblocking commits on
//!   one CRTC: EBUSY).
//!
//! Limits of this first step: one display (the first KMS context that comes up after
//! `listen`), a zone falls back to the texture only when its activation fails, and a zone
//! whose client goes away leaves a hole (black) until a new client binds.

use std::collections::HashMap;
use std::os::fd::{AsRawFd, BorrowedFd, OwnedFd};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::Duration;

use drm::buffer::{DrmFourcc, DrmModifier, Handle as GemHandle, PlanarBuffer};
use drm::control::atomic::AtomicModeReq;
use drm::control::{
    crtc, framebuffer, plane, property, AtomicCommitFlags, Device as ControlDevice, FbCmd2Flags,
};
use log::{debug, info, warn};

use super::drm_card::GbmDevice;
use super::scanout::{set_scanout_listener, MergedCommit, ScanoutListener, ScanoutPlane};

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
    gbm: Arc<Mutex<GbmDevice>>,
    fb: framebuffer::Handle,
    width: u32,
    height: u32,
    fourcc: u32,
}

impl Drop for KmsFb {
    fn drop(&mut self) {
        // Removing a framebuffer that the committed state no longer uses is safe: a scanout
        // still in flight keeps its own reference in the kernel.
        match self.gbm.lock() {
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
    acquire: Option<OwnedFd>,
    release: Option<Release>,
}

impl PlaneFrame {
    /// A frame showing `fb`; `acquire` signals when the client finished drawing it.
    pub(crate) fn new(fb: Arc<KmsFb>, acquire: Option<OwnedFd>, release: Release) -> PlaneFrame {
        PlaneFrame { fb, acquire, release: Some(release) }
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
    in_fence_fd: Option<property::Handle>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    /// Drawn into the dashboard as a texture (not tried yet, or hidden).
    Texture,
    /// On its own plane.
    Active,
    /// Activation or a commit failed: texture from now on.
    Failed,
}

struct Zone {
    rect: Option<ScreenRect>,
    mode: Mode,
    plane: Option<(plane::Handle, PlaneProps)>,
    /// Newest frame not yet committed.
    pending: Option<PlaneFrame>,
    /// Frame on screen (or committed to be).
    shown: Option<PlaneFrame>,
    /// The rect changed since the last commit.
    moved: bool,
    /// The plane is to be switched off with the next commit.
    disable: bool,
    /// The looper reported the zone hidden: no activation until it is shown again.
    hidden: bool,
}

impl Zone {
    fn new() -> Zone {
        Zone {
            rect: None,
            mode: Mode::Texture,
            plane: None,
            pending: None,
            shown: None,
            moved: false,
            disable: false,
            hidden: false,
        }
    }

    fn has_work(&self) -> bool {
        self.disable || (self.mode == Mode::Active && (self.pending.is_some() || self.moved))
    }
}

/// What the bridge does with a zone's new frame.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Want {
    /// Send it to the looper as a texture, as without planes.
    Texture,
    /// Try `activate`: the zone is placed and has no plane yet.
    Activate,
    /// `queue` it: the zone is on its plane.
    Plane,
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
    /// Zones whose pending frame went into the commit being made.
    in_commit: Vec<String>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| {
    Mutex::new(State {
        owner: None,
        enabled: false,
        no_z_order: false,
        zones: HashMap::new(),
        last_fence: None,
        in_commit: Vec::new(),
    })
});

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
        // A commit of the bridge in flight makes this one fail with EBUSY.
        if !self.state.wait_idle(Duration::from_millis(50)) {
            warn!("zone plane: the previous commit did not finish within 50 ms");
        }
        self.state.add_to_request(request);
        self.with_planes = true;
    }

    fn committed(&mut self, fence: Option<OwnedFd>) {
        if self.with_planes {
            // The zones' replaced frames are released behind the flip's fence.
            self.state.committed(fence);
        }
    }

    fn failed(&mut self, _error: &std::io::Error) {
        if self.with_planes {
            self.state.commit_failed();
        }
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

/// Where the renderer drew the zone `tag` this frame.
pub fn place(tag: &str, rect: ScreenRect) {
    let mut state = lock();
    if !state.enabled {
        return;
    }
    let zone = state.zones.entry(tag.to_string()).or_insert_with(Zone::new);
    if zone.rect != Some(rect) {
        debug!("zone plane {tag}: at {rect:?}");
        zone.rect = Some(rect);
        zone.moved = true;
    }
}

/// True when the zone `tag` is shown by its plane: draw a hole instead of its texture.
pub fn on_plane(tag: &str) -> bool {
    lock().zones.get(tag).is_some_and(|z| z.mode == Mode::Active)
}

/// What to do with a new frame of `tag`.
pub(crate) fn want(tag: &str) -> Want {
    let state = lock();
    if !state.enabled || state.owner.is_none() {
        return Want::Texture;
    }
    match state.zones.get(tag) {
        Some(z) if z.mode == Mode::Active => Want::Plane,
        Some(z) if z.mode == Mode::Texture && z.rect.is_some() && !z.hidden => Want::Activate,
        _ => Want::Texture,
    }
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
    // The framebuffer holds its own reference to the buffer object.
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
        gbm,
        fb,
        width: buffer.width,
        height: buffer.height,
        fourcc: buffer.fourcc,
    }))
}

/// Picks a free plane that takes `fb` at the zone's rect (TEST_ONLY), and puts the zone on it.
/// False: the zone stays a texture for good.
pub(crate) fn activate(tag: &str, fb: &KmsFb) -> bool {
    let mut state = lock();
    let State { owner, zones, .. } = &mut *state;
    let (Some(owner), Some(zone)) = (owner.as_ref(), zones.get_mut(tag)) else {
        return false;
    };
    let Some(rect) = zone.rect else {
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
            zone.moved = true;
            zone.disable = false;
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
        if !add_plane(&mut req, owner, handle, &props, Some(fb), rect, None) {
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
        in_fence_fd: get("IN_FENCE_FD"),
    })
}

/// Adds the plane at `rect` showing `fb` (None: switched off). The part of `rect` outside the
/// screen is cut off on both sides (SRC and CRTC). False when nothing of it is on screen.
fn add_plane(
    req: &mut AtomicModeReq,
    owner: &Owner,
    handle: plane::Handle,
    props: &PlaneProps,
    fb: Option<&KmsFb>,
    rect: ScreenRect,
    acquire: Option<&OwnedFd>,
) -> bool {
    let Some(fb) = fb else {
        req.add_property(handle, props.fb_id, property::Value::Framebuffer(None));
        req.add_property(handle, props.crtc_id, property::Value::CRTC(None));
        return true;
    };
    let (sw, sh) = (owner.screen.0 as i64, owner.screen.1 as i64);
    let (x0, y0) = (i64::from(rect.x).max(0), i64::from(rect.y).max(0));
    let x1 = (i64::from(rect.x) + i64::from(rect.width)).min(sw);
    let y1 = (i64::from(rect.y) + i64::from(rect.height)).min(sh);
    if x1 <= x0 || y1 <= y0 || rect.width == 0 || rect.height == 0 {
        return false;
    }
    // Source in 16.16 fixed point, scaled from screen pixels to buffer pixels.
    let scale_x = (i64::from(fb.width) << 16) / i64::from(rect.width);
    let scale_y = (i64::from(fb.height) << 16) / i64::from(rect.height);
    let src_x = (x0 - i64::from(rect.x)) * scale_x;
    let src_y = (y0 - i64::from(rect.y)) * scale_y;
    let src_w = ((x1 - x0) * scale_x).min((i64::from(fb.width) << 16) - src_x);
    let src_h = ((y1 - y0) * scale_y).min((i64::from(fb.height) << 16) - src_y);
    use property::Value::{SignedRange, UnsignedRange};
    req.add_property(handle, props.fb_id, property::Value::Framebuffer(Some(fb.fb)));
    req.add_property(handle, props.crtc_id, property::Value::CRTC(Some(owner.crtc)));
    req.add_property(handle, props.src_x, UnsignedRange(src_x as u64));
    req.add_property(handle, props.src_y, UnsignedRange(src_y as u64));
    req.add_property(handle, props.src_w, UnsignedRange(src_w as u64));
    req.add_property(handle, props.src_h, UnsignedRange(src_h as u64));
    req.add_property(handle, props.crtc_x, SignedRange(x0));
    req.add_property(handle, props.crtc_y, SignedRange(y0));
    req.add_property(handle, props.crtc_w, UnsignedRange((x1 - x0) as u64));
    req.add_property(handle, props.crtc_h, UnsignedRange((y1 - y0) as u64));
    // Under the dashboard: the primary plane is raised to zpos 1 (display param z_order).
    if let Some(zpos) = props.zpos {
        req.add_property(handle, zpos, UnsignedRange(0));
    }
    if let (Some(prop), Some(fd)) = (props.in_fence_fd, acquire) {
        req.add_property(handle, prop, SignedRange(i64::from(fd.as_raw_fd())));
    }
    true
}

/// A new frame of an active zone; replaces one not committed yet.
pub(crate) fn queue(tag: &str, frame: PlaneFrame) {
    let mut state = lock();
    match state.zones.get_mut(tag) {
        Some(zone) if zone.mode == Mode::Active => {
            // A replaced pending frame never reached the screen: released at once (drop).
            zone.pending = Some(frame);
        }
        _ => drop(frame),
    }
}

/// The zone is hidden or its client went away: its plane goes off with the next commit, and
/// the zone is a texture again until it is activated anew.
pub(crate) fn hide(tag: &str) {
    let mut state = lock();
    if let Some(zone) = state.zones.get_mut(tag) {
        zone.hidden = true;
        if zone.mode == Mode::Active {
            info!("zone plane {tag}: off");
            zone.disable = true;
        }
        if zone.mode != Mode::Failed {
            zone.mode = Mode::Texture;
        }
        zone.pending = None;
    }
}

/// The zone is shown again: its next frame may activate it.
pub(crate) fn show(tag: &str) {
    if let Some(zone) = lock().zones.get_mut(tag) {
        zone.hidden = false;
    }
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
    /// True when the dashboard's commits have to carry zone planes.
    pub(crate) fn in_use(&self) -> bool {
        self.enabled && self.zones.values().any(|z| z.mode == Mode::Active || z.disable)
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

    /// Adds every zone plane that changed to a commit.
    pub(crate) fn add_to_request(&mut self, req: &mut AtomicModeReq) {
        self.in_commit.clear();
        let Some(owner) = self.owner.as_ref() else { return };
        for (tag, zone) in &mut self.zones {
            let Some((handle, props)) = zone.plane else { continue };
            if zone.disable {
                add_plane(
                    req,
                    owner,
                    handle,
                    &props,
                    None,
                    ScreenRect { x: 0, y: 0, width: 0, height: 0 },
                    None,
                );
                self.in_commit.push(tag.clone());
                continue;
            }
            if zone.mode != Mode::Active || !(zone.pending.is_some() || zone.moved) {
                continue;
            }
            let Some(rect) = zone.rect else { continue };
            let frame = zone.pending.as_ref().or(zone.shown.as_ref());
            let Some(frame) = frame else { continue };
            let fb = frame.fb.clone();
            let acquire = zone.pending.as_ref().and_then(|f| f.acquire.as_ref());
            if !add_plane(req, owner, handle, &props, Some(&fb), rect, acquire) {
                // Scrolled off screen: switch the plane off, it comes back when it moves in.
                add_plane(req, owner, handle, &props, None, rect, None);
            }
            self.in_commit.push(tag.clone());
        }
    }

    /// The commit with `add_to_request`'s planes went through; `out_fence` signals when it is
    /// on screen. Frames it replaced are released behind that fence.
    pub(crate) fn committed(&mut self, out_fence: Option<OwnedFd>) {
        for tag in std::mem::take(&mut self.in_commit) {
            let Some(zone) = self.zones.get_mut(&tag) else { continue };
            zone.moved = false;
            if zone.disable {
                zone.disable = false;
                zone.plane = None;
                if let Some(old) = zone.shown.take() {
                    old.release(out_fence.as_ref().and_then(|f| f.try_clone().ok()));
                }
                continue;
            }
            if let Some(mut new) = zone.pending.take() {
                new.acquire = None; // the kernel took its reference
                if let Some(old) = zone.shown.replace(new) {
                    old.release(out_fence.as_ref().and_then(|f| f.try_clone().ok()));
                }
            }
        }
        self.last_fence = out_fence;
    }

    /// The commit failed: nothing of it applies. Zones keep their pending frames.
    pub(crate) fn commit_failed(&mut self) {
        self.in_commit.clear();
    }
}

/// Commits the zone planes with new frames on their own, when the newest commit has finished.
/// Returns the zones whose frame went to the screen (their clients may draw the next one).
/// Called on the bridge thread.
pub(crate) fn pump() -> Vec<String> {
    let mut state = lock();
    if !state.enabled || !state.zones.values().any(Zone::has_work) {
        return Vec::new();
    }
    if !state.wait_idle(Duration::ZERO) {
        return Vec::new();
    }
    let Some((gbm, crtc, out_fence_ptr)) =
        state.owner.as_ref().map(|o| (o.gbm.clone(), o.crtc, o.out_fence_ptr))
    else {
        return Vec::new();
    };
    let mut req = AtomicModeReq::new();
    state.add_to_request(&mut req);
    if state.in_commit.is_empty() {
        return Vec::new();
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
            return Vec::new();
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
            let tags = state.in_commit.clone();
            state.committed(fence);
            tags
        }
        Err(e) if e.raw_os_error() == Some(rustix::io::Errno::BUSY.raw_os_error()) => {
            state.commit_failed();
            Vec::new() // a flip of the dashboard is in flight: next poll
        }
        Err(e) => {
            warn!("zone plane: commit failed ({e}); zones fall back to textures");
            let tags = std::mem::take(&mut state.in_commit);
            for tag in &tags {
                if let Some(zone) = state.zones.get_mut(tag) {
                    zone.mode = Mode::Failed;
                    zone.pending = None;
                }
            }
            Vec::new()
        }
    }
}
