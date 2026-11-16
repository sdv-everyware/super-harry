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

use std::ffi::CString;
use std::os::fd::{AsRawFd, FromRawFd, IntoRawFd, OwnedFd};
use std::ptr;

use gl::types::GLuint;
use har_platform_api::graphics::{GLContext, GLContextError, HarWaylandSurfaceContextId};
use har_platform_api::looper::HarGlDisplay;
use har_wayland_client_bindgen as hwc;
use log::{error, info, warn};

use crate::direct_rendering::drm_card::{DrmCard, GbmDevice};
use crate::egl::context::SurfacelessContext;
use crate::egl::display::Display;
use crate::framebuffer::{create_offscreen_framebuffer, verify_framebuffer_complete};
use crate::har_gl_error::{ErrorKind, HarGlError};
use crate::{HarGlContext, EGL, EGLEXT, GLEXT};

// Attribute names of EGL_EXT_image_dma_buf_import(_modifiers), for importing a ring buffer.
const EGL_LINUX_DMA_BUF_EXT: khronos_egl::Enum = 0x3270;
const EGL_LINUX_DRM_FOURCC_EXT: khronos_egl::Attrib = 0x3271;
const EGL_DMA_BUF_PLANE0_FD_EXT: khronos_egl::Attrib = 0x3272;
const EGL_DMA_BUF_PLANE0_OFFSET_EXT: khronos_egl::Attrib = 0x3273;
const EGL_DMA_BUF_PLANE0_PITCH_EXT: khronos_egl::Attrib = 0x3274;
const EGL_DMA_BUF_PLANE0_MODIFIER_LO_EXT: khronos_egl::Attrib = 0x3443;
const EGL_DMA_BUF_PLANE0_MODIFIER_HI_EXT: khronos_egl::Attrib = 0x3444;

// EGL_ANDROID_native_fence_sync: the acquire fence sent with a frame, the release fence the
// master sends back.
const EGL_SYNC_NATIVE_FENCE_ANDROID: khronos_egl::Enum = 0x3144;
const EGL_SYNC_NATIVE_FENCE_FD_ANDROID: khronos_egl::Attrib = 0x3145;
const EGL_NO_NATIVE_FENCE_FD_ANDROID: i32 = -1;

/// Buffers in the ring: the master shows one, holds one queued, and the client fills the third.
const NUM_BUFFERS: usize = 3;
/// The one dmabuf format: what the renderer draws and what the master imports.
const FOURCC: gbm::Format = gbm::Format::Argb8888;
/// RGBA in memory (DRM ABGR8888): the byte order glReadPixels(GL_RGBA) writes, for wl_shm.
const DRM_FOURCC_ABGR8888: u32 = 0x3432_4241;
/// One wait on the socket for the master, and how many of them before a frame is given up.
const MASTER_WAIT_MS: i32 = 100;
const MASTER_WAIT_ROUNDS: u32 = 5;
/// The master answers a bind with the zone's size; this is how long the client waits for it.
const CONFIGURE_WAIT_MS: i32 = 50;
const CONFIGURE_WAIT_ROUNDS: u32 = 10;

/// GPU side of a dmabuf ring buffer: the GBM buffer as an EGLImage, bound to a texture that is
/// the color attachment of a framebuffer, the target of the blit at swap.
struct GpuTarget {
    /// Owns the memory that the EGLImage and the master's wl_buffer point into.
    _bo: gbm::BufferObject<()>,
    image: khronos_egl::Image,
    fbo: GLuint,
}

/// One buffer of the ring, with its wl_buffer. A dmabuf has a `GpuTarget`; a wl_shm buffer
/// (a client whose EGL cannot import dmabufs) has mapped memory that the frame is copied into.
struct ZoneBuffer {
    gpu: Option<GpuTarget>,
    /// wl_shm: the mapped pixels, rows of `width * 4` bytes, top row first. Null for a dmabuf.
    shm: *mut u8,
    /// The shim's buffer; destroyed with `hwc_buffer_destroy`.
    wl: *mut hwc::hwc_buffer,
}

/// A GL context that presents into a zone of a HAR master over Wayland (`har_zone`).
///
/// The renderer draws every frame into one framebuffer of the context's own (the framebuffer
/// contract of this crate: it never changes while the context lives). `swap_buffers` copies
/// the frame into a free buffer of a ring of three, a GBM dmabuf the GPU blits into or a
/// wl_shm buffer the CPU copies into, and presents it to the master with an acquire fence. The
/// master's frame callback paces the client as a page flip paces a KMS context.
pub struct HarWaylandSurfaceContext {
    width: u32,
    height: u32,
    /// The framebuffer the renderer draws into (`create_offscreen_framebuffer`).
    frame_fbo: GLuint,
    /// wl_shm: the frame read back from `frame_fbo`, one row after the other.
    readback: Vec<u8>,
    buffers: Vec<ZoneBuffer>,
    /// The ring buffer that the next frame goes to.
    current: usize,
    frames: u64,
    zone: *mut hwc::hwc_zone,
    conn: *mut hwc::hwc_connection,
    /// Allocates the dmabufs on the render node; after `buffers`, which hold its buffers.
    gbm: GbmDevice,
    /// Declared last: the GL objects above are destroyed with it.
    context: SurfacelessContext,
}

impl HarWaylandSurfaceContext {
    /// Connects to the master, binds the zone `id.tag`, takes the size the master configures,
    /// and sets up the ring and the draw framebuffer. The context is current on the calling
    /// thread when this returns, with the draw framebuffer bound.
    pub fn init(id: &HarWaylandSurfaceContextId) -> Result<Self, HarGlError> {
        let display = Display::create_surfaceless()
            // SAFETY: `khronos_egl::DEFAULT_DISPLAY` is a valid EGL native display handle.
            .or_else(|_| unsafe { Display::create_native(khronos_egl::DEFAULT_DISPLAY) })
            .map_err(HarGlError::prefixed_with("Failed to open EGL display"))?;
        let context = SurfacelessContext::new(display)?;
        let gbm = DrmCard::open_as_gbm_device(&id.render_node)?;

        let socket =
            id.socket.as_deref().map(CString::new).transpose().map_err(|e| {
                HarGlError::new(ErrorKind::Unknown, format!("bad socket name: {e}"))
            })?;
        // SAFETY: The name is null (the shim reads $WAYLAND_DISPLAY) or a C string that lives
        // until the call returns.
        let conn = unsafe { hwc::hwc_connect(socket.as_ref().map_or(ptr::null(), |s| s.as_ptr())) };
        if conn.is_null() {
            return Err(HarGlError::new(
                ErrorKind::NotFound,
                format!("Cannot connect to HAR master on Wayland socket {:?}", id.socket),
            ));
        }
        let mut surface = HarWaylandSurfaceContext {
            width: id.width,
            height: id.height,
            frame_fbo: 0,
            readback: Vec::new(),
            buffers: Vec::with_capacity(NUM_BUFFERS),
            current: 0,
            frames: 0,
            zone: ptr::null_mut(),
            conn,
            gbm,
            context,
        };
        // An error drops `surface`, and Drop takes down what was set up so far.
        surface.bind_and_allocate(id)?;
        // The master's touches on the zone come on a thread of the shim and go to the app
        // through zone_input::subscribe. A master without a wl_seat only means no touch.
        // SAFETY: `conn` stays connected until Drop, where hwc_disconnect joins the input
        // thread first. The callback uses nothing of `surface`.
        let input = unsafe {
            hwc::hwc_input_start(surface.conn, Some(super::zone_input::on_touch), ptr::null_mut())
        };
        if input != 0 {
            warn!("zone {}: no touch input from the master ({input})", id.tag);
        }
        // SAFETY: SurfacelessContext::new made the context current on this thread.
        unsafe { surface.bind_frame_fbo() };
        Ok(surface)
    }

    /// Wrapper for init to simplify mocking.
    pub fn init_boxed(id: &HarWaylandSurfaceContextId) -> Result<Box<dyn GLContext>, HarGlError> {
        Ok(Box::new(Self::init(id)?))
    }

    /// Binds the zone, follows the master's configure, and allocates the ring: dmabufs where
    /// this EGL imports them, wl_shm buffers where it does not.
    fn bind_and_allocate(&mut self, id: &HarWaylandSurfaceContextId) -> Result<(), HarGlError> {
        let tag = CString::new(id.tag.as_str())
            .map_err(|e| HarGlError::new(ErrorKind::Unknown, format!("bad zone tag: {e}")))?;
        // SAFETY: `conn` is connected; `tag` lives until the call returns.
        self.zone =
            unsafe { hwc::hwc_zone_create(self.conn, tag.as_ptr(), self.width, self.height) };
        if self.zone.is_null() {
            return Err(HarGlError::new(
                ErrorKind::Unknown,
                format!("Master refused zone {}", id.tag),
            ));
        }
        // The node's size in the master's layout decides the buffer size. The configure comes
        // once the master's looper has seen the zone, a few milliseconds after the bind.
        let (mut w, mut h) = (0u32, 0u32);
        let mut configured = false;
        for _ in 0..CONFIGURE_WAIT_ROUNDS {
            // SAFETY: `zone` was just created; `w` and `h` are locals.
            if unsafe { hwc::hwc_zone_take_configure(self.zone, &mut w, &mut h) } == 1 {
                configured = true;
                break;
            }
            // SAFETY: `conn` is connected.
            if unsafe { hwc::hwc_dispatch_timeout(self.conn, CONFIGURE_WAIT_MS) } < 0 {
                return Err(HarGlError::new(
                    ErrorKind::Unknown,
                    "connection lost while waiting for configure",
                ));
            }
        }
        if !configured {
            warn!(
                "zone {}: no configure from the master within {} ms, rendering {}x{}",
                id.tag,
                CONFIGURE_WAIT_MS * CONFIGURE_WAIT_ROUNDS as i32,
                self.width,
                self.height
            );
        } else if (w, h) != (self.width, self.height) && w > 0 && h > 0 {
            info!(
                "zone {} configured {}x{} (requested {}x{})",
                id.tag, w, h, self.width, self.height
            );
            self.width = w;
            self.height = h;
        }

        // The modifiers the master takes for the format: a buffer allocated with one of them is
        // read with the tiling it was written with.
        let mut mods = [0u64; 64];
        // SAFETY: `conn` is connected; `mods` holds the number of entries passed.
        let n = unsafe {
            hwc::hwc_modifiers_for_format(
                self.conn,
                FOURCC as u32,
                mods.as_mut_ptr(),
                mods.len() as u32,
            )
        } as usize;
        if n == 0 {
            return Err(HarGlError::new(
                ErrorKind::NotFound,
                "Master does not accept ARGB8888 dmabuf buffers",
            ));
        }
        let explicit: Vec<gbm::Modifier> = mods[..n.min(mods.len())]
            .iter()
            .filter(|&&m| m != hwc::HWC_MODIFIER_INVALID)
            .map(|&m| gbm::Modifier::from(m))
            .collect();

        // SAFETY: The context is current on this thread (init).
        self.frame_fbo =
            unsafe { create_offscreen_framebuffer(self.width, self.height, 1, gl::RGBA8)? };

        // HAR_WAYLAND_FORCE_SHM=1: wl_shm also where dmabufs import, to tell a dmabuf problem
        // (tiling, fences, the master's import) from a rendering one.
        if std::env::var("HAR_WAYLAND_FORCE_SHM").as_deref() == Ok("1") {
            warn!("zone {}: HAR_WAYLAND_FORCE_SHM=1, using wl_shm", id.tag);
            return self.allocate_shm(id);
        }

        for i in 0..NUM_BUFFERS {
            // The modifier the buffer goes out with when GBM cannot tell it.
            let mut known_modifier: Option<u64> = None;
            let bo = if explicit.is_empty() {
                // No explicit modifier offered: GBM chooses, and the buffer goes out as INVALID.
                self.gbm.create_buffer_object::<()>(
                    self.width,
                    self.height,
                    FOURCC,
                    gbm::BufferObjectFlags::RENDERING,
                )
            } else {
                self.gbm
                    .create_buffer_object_with_modifiers2::<()>(
                        self.width,
                        self.height,
                        FOURCC,
                        explicit.iter().copied(),
                        gbm::BufferObjectFlags::RENDERING,
                    )
                    .or_else(|e| {
                        // minigbm (Android's libgbm) cannot allocate from a list of modifiers.
                        // A master that takes linear buffers gets one through the LINEAR flag.
                        if !explicit.contains(&gbm::Modifier::Linear) {
                            return Err(e);
                        }
                        if i == 0 {
                            info!(
                                "zone {}: GBM cannot allocate by modifier ({e}), using the LINEAR flag",
                                id.tag
                            );
                        }
                        known_modifier = Some(u64::from(gbm::Modifier::Linear));
                        self.gbm.create_buffer_object::<()>(
                            self.width,
                            self.height,
                            FOURCC,
                            gbm::BufferObjectFlags::RENDERING | gbm::BufferObjectFlags::LINEAR,
                        )
                    })
            }
            .map_err(HarGlError::prefixed_with("Failed to allocate GBM buffer"))?;

            let fd: OwnedFd = bo.fd_for_plane(0).map_err(|e| {
                HarGlError::new(ErrorKind::Gbm, format!("cannot export buffer {i}: {e}"))
            })?;
            let stride = bo.stride_for_plane(0)?;
            let offset = bo.offset(0)?;
            let modifier: u64 = match known_modifier {
                Some(modifier) => modifier,
                None => bo.modifier()?.into(),
            };

            // SAFETY: `conn` is connected; the shim duplicates `fd`, which stays ours.
            let wl = unsafe {
                hwc::hwc_buffer_create(
                    self.conn,
                    fd.as_raw_fd(),
                    self.width,
                    self.height,
                    FOURCC as u32,
                    stride,
                    offset,
                    modifier,
                )
            };
            if wl.is_null() {
                return Err(HarGlError::new(
                    ErrorKind::Unknown,
                    format!("Master rejected buffer {i} (modifier 0x{modifier:x})"),
                ));
            }

            let image = match self.import_image(&fd, stride, offset, modifier) {
                Ok(image) => image,
                Err(e) => {
                    // SAFETY: `wl` was created above and is in no list yet.
                    unsafe { hwc::hwc_buffer_destroy(wl) };
                    if i == 0 {
                        warn!(
                            "this EGL cannot import dmabufs ({e}); zone {} falls back to wl_shm",
                            id.tag
                        );
                        return self.allocate_shm(id);
                    }
                    return Err(e);
                }
            };
            // SAFETY: The context is current on this thread (init).
            let fbo = match unsafe { self.wrap_as_fbo(image) } {
                Ok(fbo) => fbo,
                Err(e) => {
                    // SAFETY: `wl` and `image` were created above and are in no list yet.
                    unsafe { hwc::hwc_buffer_destroy(wl) };
                    if let Err(e) = EGL.destroy_image(self.egl_display(), image) {
                        warn!("failed to destroy the EGLImage of buffer {i}: {e}");
                    }
                    return Err(e);
                }
            };
            self.buffers.push(ZoneBuffer {
                gpu: Some(GpuTarget { _bo: bo, image, fbo }),
                shm: ptr::null_mut(),
                wl,
            });
        }
        info!(
            "wayland_surface ready: zone {}, {}x{}, {} buffers, modifiers {:?}",
            id.tag,
            self.width,
            self.height,
            NUM_BUFFERS,
            explicit.iter().map(|m| u64::from(*m)).collect::<Vec<_>>()
        );
        Ok(())
    }

    /// The ring as wl_shm buffers, for an EGL that cannot import dmabufs: each frame is read
    /// back from the draw framebuffer and copied into the next free buffer.
    fn allocate_shm(&mut self, id: &HarWaylandSurfaceContextId) -> Result<(), HarGlError> {
        // SAFETY: `conn` is connected.
        let caps = unsafe { hwc::hwc_capabilities(self.conn) };
        let rgba_shm = if caps & hwc::HWC_CAP_SHM == 0 {
            false
        } else {
            // SAFETY: `conn` is connected.
            let supported = unsafe { hwc::hwc_shm_supports(self.conn, DRM_FOURCC_ABGR8888) };
            supported != 0
        };
        if !rgba_shm {
            return Err(HarGlError::new(
                ErrorKind::NotFound,
                "EGL cannot import dmabufs and the master offers no wl_shm ABGR8888",
            ));
        }
        let stride = self.width * 4;
        self.readback = vec![0u8; stride as usize * self.height as usize];
        for i in 0..NUM_BUFFERS {
            // SAFETY: `conn` is connected.
            let wl = unsafe {
                hwc::hwc_shm_buffer_create(
                    self.conn,
                    self.width,
                    self.height,
                    DRM_FOURCC_ABGR8888,
                    stride,
                )
            };
            if wl.is_null() {
                return Err(HarGlError::new(
                    ErrorKind::Unknown,
                    format!("cannot create shm buffer {i}"),
                ));
            }
            // SAFETY: `wl` is a wl_shm buffer; its mapping lives until hwc_buffer_destroy.
            let shm = unsafe { hwc::hwc_buffer_map(wl) }.cast::<u8>();
            self.buffers.push(ZoneBuffer { gpu: None, shm, wl });
        }
        info!(
            "wayland_surface ready (wl_shm): zone {}, {}x{}, {} buffers",
            id.tag, self.width, self.height, NUM_BUFFERS
        );
        Ok(())
    }

    /// The display the context and the ring's EGLImages are on.
    fn egl_display(&self) -> khronos_egl::Display {
        self.context.display().as_egl_display()
    }

    /// Binds the draw framebuffer and sets the viewport to it.
    ///
    /// # Safety
    ///
    /// The context must be current on the calling thread.
    unsafe fn bind_frame_fbo(&self) {
        // SAFETY: The caller makes the context current; the framebuffer belongs to it.
        unsafe {
            gl::BindFramebuffer(gl::FRAMEBUFFER, self.frame_fbo);
            gl::Viewport(0, 0, self.width as i32, self.height as i32);
        }
    }

    /// dmabuf: blits the frame from the draw framebuffer into the current ring buffer, row for
    /// row. The renderer draws its framebuffer top row first, so the buffer has row 0 at the
    /// top, as every Wayland buffer has, and the master draws it unflipped
    /// (ExternalImage::top_down).
    ///
    /// # Safety
    ///
    /// The context must be current on the calling thread.
    unsafe fn blit_frame_to_buffer(&self) {
        let Some(target) = self.buffers[self.current].gpu.as_ref() else { return };
        let (w, h) = (self.width as i32, self.height as i32);
        // SAFETY: The caller makes the context current; both framebuffers are the context's
        // and have the same size.
        unsafe {
            gl::BindFramebuffer(gl::READ_FRAMEBUFFER, self.frame_fbo);
            gl::BindFramebuffer(gl::DRAW_FRAMEBUFFER, target.fbo);
            gl::BlitFramebuffer(0, 0, w, h, 0, 0, w, h, gl::COLOR_BUFFER_BIT, gl::NEAREST);
        }
    }

    /// wl_shm: reads the frame back and copies it into the current ring buffer as it is: the
    /// renderer draws top row first, so the read is in Wayland's row order already.
    ///
    /// # Safety
    ///
    /// The context must be current on the calling thread.
    unsafe fn copy_frame_to_shm(&mut self) {
        let (w, h) = (self.width as usize, self.height as usize);
        let stride = w * 4;
        // SAFETY: The caller makes the context current. `readback` has `h` rows of `stride`
        // bytes, which is what a pack alignment of 1 writes.
        unsafe {
            gl::BindFramebuffer(gl::READ_FRAMEBUFFER, self.frame_fbo);
            gl::PixelStorei(gl::PACK_ALIGNMENT, 1);
            gl::ReadPixels(
                0,
                0,
                w as i32,
                h as i32,
                gl::RGBA,
                gl::UNSIGNED_BYTE,
                self.readback.as_mut_ptr().cast(),
            );
        }
        // SAFETY: The buffer was mapped with `stride * h` bytes, and the master does not read
        // it before it is presented.
        let dst =
            unsafe { std::slice::from_raw_parts_mut(self.buffers[self.current].shm, stride * h) };
        dst.copy_from_slice(&self.readback[..stride * h]);
    }

    /// Imports a ring buffer as an EGLImage on the context's display. EGL takes its own
    /// reference to the dmabuf; `fd` stays the caller's.
    fn import_image(
        &self,
        fd: &OwnedFd,
        stride: u32,
        offset: u32,
        modifier: u64,
    ) -> Result<khronos_egl::Image, HarGlError> {
        let mut attrs: Vec<khronos_egl::Attrib> = vec![
            khronos_egl::WIDTH as khronos_egl::Attrib,
            self.width as khronos_egl::Attrib,
            khronos_egl::HEIGHT as khronos_egl::Attrib,
            self.height as khronos_egl::Attrib,
            EGL_LINUX_DRM_FOURCC_EXT,
            FOURCC as u32 as khronos_egl::Attrib,
            EGL_DMA_BUF_PLANE0_FD_EXT,
            fd.as_raw_fd() as khronos_egl::Attrib,
            EGL_DMA_BUF_PLANE0_OFFSET_EXT,
            offset as khronos_egl::Attrib,
            EGL_DMA_BUF_PLANE0_PITCH_EXT,
            stride as khronos_egl::Attrib,
        ];
        if modifier != hwc::HWC_MODIFIER_INVALID {
            attrs.extend_from_slice(&[
                EGL_DMA_BUF_PLANE0_MODIFIER_LO_EXT,
                (modifier & 0xffff_ffff) as khronos_egl::Attrib,
                EGL_DMA_BUF_PLANE0_MODIFIER_HI_EXT,
                (modifier >> 32) as khronos_egl::Attrib,
            ]);
        }
        attrs.push(khronos_egl::ATTRIB_NONE);

        // SAFETY: A dmabuf import takes no context and no client buffer: both handles are
        // null, which is what these constructors make of the null pointers.
        let (no_context, no_buffer) = unsafe {
            (
                khronos_egl::Context::from_ptr(khronos_egl::NO_CONTEXT),
                khronos_egl::ClientBuffer::from_ptr(ptr::null_mut()),
            )
        };
        EGL.create_image(self.egl_display(), no_context, EGL_LINUX_DMA_BUF_EXT, no_buffer, &attrs)
            .map_err(HarGlError::prefixed_with("Failed to import dmabuf as EGLImage"))
    }

    /// Makes `image` the color attachment of a new framebuffer, through a texture.
    ///
    /// # Safety
    ///
    /// The context must be current on the calling thread.
    unsafe fn wrap_as_fbo(&self, image: khronos_egl::Image) -> Result<GLuint, HarGlError> {
        let mut texture: GLuint = 0;
        let mut fbo: GLuint = 0;
        // SAFETY: The caller makes the context current. The texture and the framebuffer are
        // new objects of it, and `image` was made on its display.
        unsafe {
            gl::GenTextures(1, &mut texture);
            gl::BindTexture(gl::TEXTURE_2D, texture);
            GLEXT.egl_image_target_texture_2d_oes(gl::TEXTURE_2D, image);
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::NEAREST as i32);
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::NEAREST as i32);
            gl::BindTexture(gl::TEXTURE_2D, 0);

            gl::GenFramebuffers(1, &mut fbo);
            gl::BindFramebuffer(gl::FRAMEBUFFER, fbo);
            gl::FramebufferTexture2D(
                gl::FRAMEBUFFER,
                gl::COLOR_ATTACHMENT0,
                gl::TEXTURE_2D,
                texture,
                0,
            );
            let complete = verify_framebuffer_complete();
            gl::BindFramebuffer(gl::FRAMEBUFFER, 0);
            if let Err(e) = complete {
                gl::DeleteFramebuffers(1, &fbo);
                gl::DeleteTextures(1, &texture);
                return Err(HarGlError::prefixed_with("dmabuf framebuffer")(e));
            }
        }
        Ok(fbo)
    }

    /// A native fence that signals when the GPU has done everything issued so far, or None
    /// when the driver makes none (the caller then finishes on the CPU).
    ///
    /// # Safety
    ///
    /// The context must be current on the calling thread.
    unsafe fn export_acquire_fence(&self) -> Option<OwnedFd> {
        let egl_display = self.egl_display();
        // SAFETY: A native fence sync without an fd attribute makes a new fence; the attribute
        // list is terminated.
        let sync = unsafe {
            EGL.create_sync(egl_display, EGL_SYNC_NATIVE_FENCE_ANDROID, &[khronos_egl::ATTRIB_NONE])
                .ok()?
        };
        // The fence only gets its fd once the flush puts it into the command stream.
        // SAFETY: The caller makes the context current.
        unsafe { gl::Flush() };
        // SAFETY: `sync` is a sync of `egl_display`.
        let raw = unsafe { EGLEXT.dup_native_fence_fd_android(egl_display, sync) };
        // SAFETY: `sync` is not used after this; the duplicated fd is independent of it.
        if let Err(e) = unsafe { EGL.destroy_sync(egl_display, sync) } {
            warn!("failed to destroy the acquire fence's sync: {e}");
        }
        // SAFETY: A valid fd from eglDupNativeFenceFDANDROID is a new one that nobody else owns.
        (raw > EGL_NO_NATIVE_FENCE_FD_ANDROID).then(|| unsafe { OwnedFd::from_raw_fd(raw) })
    }

    /// Queues a GPU wait for the master's release fence before the next draw into the buffer.
    ///
    /// # Safety
    ///
    /// The context must be current on the calling thread.
    unsafe fn wait_release_fence(&self, fence: OwnedFd) {
        let egl_display = self.egl_display();
        let raw = fence.into_raw_fd();
        let attrs = [
            EGL_SYNC_NATIVE_FENCE_FD_ANDROID,
            raw as khronos_egl::Attrib,
            khronos_egl::ATTRIB_NONE,
        ];
        // SAFETY: `raw` is an open fence fd; EGL owns it once the sync exists.
        match unsafe { EGL.create_sync(egl_display, EGL_SYNC_NATIVE_FENCE_ANDROID, &attrs) } {
            Ok(sync) => {
                if let Err(e) = EGL.wait_sync(egl_display, sync, 0) {
                    warn!("eglWaitSync on the release fence failed: {e}");
                }
                // SAFETY: The wait is in the command stream; the sync is not needed for it.
                if let Err(e) = unsafe { EGL.destroy_sync(egl_display, sync) } {
                    warn!("failed to destroy the release fence's sync: {e}");
                }
            }
            Err(e) => {
                warn!("cannot wait for the release fence: {e}");
                // SAFETY: Without a sync EGL did not take the fd: it is still ours to close.
                drop(unsafe { OwnedFd::from_raw_fd(raw) });
            }
        }
    }

    /// Reads the socket until the master answered the previous frame's callback, for at most
    /// `MASTER_WAIT_ROUNDS` waits. False when the connection is gone.
    fn wait_for_frame_done(&self) -> bool {
        for _ in 0..MASTER_WAIT_ROUNDS {
            // SAFETY: `zone` lives as long as `self`.
            if unsafe { hwc::hwc_zone_frame_pending(self.zone) } == 0 {
                return true;
            }
            // SAFETY: `conn` lives as long as `self`.
            let rc = unsafe { hwc::hwc_dispatch_timeout(self.conn, MASTER_WAIT_MS) };
            if rc < 0 {
                error!("wayland connection lost while waiting for frame.done ({rc})");
                return false;
            }
        }
        warn!(
            "master did not answer frame.done for {} ms, presenting anyway",
            MASTER_WAIT_MS * MASTER_WAIT_ROUNDS as i32
        );
        true
    }

    /// Makes a buffer the master has released the current one, after the master's release
    /// fence. False when none is free.
    ///
    /// # Safety
    ///
    /// The context must be current on the calling thread.
    unsafe fn take_free_buffer(&mut self) -> bool {
        let Some(next) = self.next_free_buffer() else {
            return false;
        };
        // SAFETY: The buffer lives as long as `self`; a fence fd it returns is ours.
        let release = unsafe { hwc::hwc_buffer_take_release_fence(self.buffers[next].wl) };
        if release >= 0 {
            // SAFETY: The caller makes the context current; `release` was handed to us.
            unsafe { self.wait_release_fence(OwnedFd::from_raw_fd(release)) };
        }
        self.current = next;
        // SAFETY: The caller makes the context current.
        unsafe { self.bind_frame_fbo() };
        true
    }

    /// A ring buffer the master has released, reading the socket while none is.
    fn next_free_buffer(&self) -> Option<usize> {
        for round in 0..=MASTER_WAIT_ROUNDS {
            for (i, b) in self.buffers.iter().enumerate() {
                // SAFETY: `b.wl` lives as long as `self`.
                if i != self.current && unsafe { hwc::hwc_buffer_is_busy(b.wl) } == 0 {
                    return Some(i);
                }
            }
            if round == MASTER_WAIT_ROUNDS {
                break;
            }
            // SAFETY: `conn` lives as long as `self`.
            if unsafe { hwc::hwc_dispatch_timeout(self.conn, MASTER_WAIT_MS) } < 0 {
                return None;
            }
        }
        None
    }

    /// A later configure is only logged: the ring keeps its size and the master scales.
    fn log_configure_changes(&self) {
        let (mut w, mut h) = (0u32, 0u32);
        // SAFETY: `zone` lives as long as `self`; `w` and `h` are locals.
        if unsafe { hwc::hwc_zone_take_configure(self.zone, &mut w, &mut h) } == 1
            && (w, h) != (self.width, self.height)
        {
            warn!(
                "zone resized to {}x{} by the master, still rendering {}x{}",
                w, h, self.width, self.height
            );
        }
    }
}

// SAFETY: See the notes on the individual methods.
unsafe impl GLContext for HarWaylandSurfaceContext {
    // SAFETY: The pointer is a GL function that EGL resolved, or null.
    fn resolve_symbol(&self, name: &str) -> *const std::ffi::c_void {
        crate::get_gl_proc_address(name)
    }

    /// Makes the context current and binds the draw framebuffer.
    ///
    /// # Safety
    ///
    /// The context must not be in use on another thread.
    unsafe fn make_current(&self) -> Result<(), GLContextError> {
        // SAFETY: The caller ensures that no other thread uses the context.
        unsafe {
            self.context.make_current()?;
            self.bind_frame_fbo();
        }
        Ok(())
    }

    /// Presents the frame in the next ring buffer and moves on to a buffer the master has
    /// released.
    ///
    /// # Safety
    ///
    /// The context must be current on the calling thread.
    unsafe fn swap_buffers(&mut self) -> bool {
        // One frame at a time: the master's frame callback for the last one first.
        if !self.wait_for_frame_done() {
            return false;
        }
        // The current buffer is still the master's when the last swap found none free: the
        // frame is not copied into a buffer the master may be showing. Another one, or no
        // frame this time.
        // SAFETY: The buffer lives as long as `self`.
        let busy = unsafe { hwc::hwc_buffer_is_busy(self.buffers[self.current].wl) } != 0;
        // SAFETY: The caller makes the context current.
        if busy && !unsafe { self.take_free_buffer() } {
            warn!("no buffer released by the master, frame {} dropped", self.frames + 1);
            return false;
        }

        let shm = self.buffers[self.current].gpu.is_none();
        let fence = if shm {
            // SAFETY: The caller makes the context current.
            unsafe { self.copy_frame_to_shm() };
            None
        } else {
            // SAFETY: The caller makes the context current. The fence comes after the blit
            // in the command stream, so it signals when the blit is done.
            unsafe {
                self.blit_frame_to_buffer();
                self.export_acquire_fence()
            }
        };
        let fence_fd = match fence {
            Some(fence) => fence.into_raw_fd(),
            None => {
                // Without a fence the frame has to be complete before the master reads it.
                // A read back already waited for it.
                if !shm {
                    // SAFETY: The caller makes the context current.
                    unsafe { gl::Finish() };
                }
                -1
            }
        };

        // SAFETY: `zone` and the buffer live as long as `self`; the shim owns `fence_fd`.
        let rc =
            unsafe { hwc::hwc_zone_present(self.zone, self.buffers[self.current].wl, fence_fd) };
        if rc < 0 {
            error!("present of buffer {} failed ({rc})", self.current);
            return false;
        }
        self.frames += 1;
        self.log_configure_changes();

        // SAFETY: The caller makes the context current.
        if !unsafe { self.take_free_buffer() } {
            // The presented buffer stays current; the next swap looks for a free one first.
            error!(
                "no buffer released by the master after {} ms",
                MASTER_WAIT_MS * (MASTER_WAIT_ROUNDS as i32 + 1)
            );
            return false;
        }
        true
    }

    fn get_egl_display(&self) -> Option<HarGlDisplay> {
        // SAFETY: The context holds its display, so the handle stays valid while the context
        // lives.
        Some(unsafe { HarGlDisplay::from_ptr(self.context.display().as_egl_display().as_ptr()) })
    }

    /// The size the master configured, which may differ from the size asked for.
    fn size(&self) -> Option<(u32, u32)> {
        Some((self.width, self.height))
    }
}

impl HarGlContext for HarWaylandSurfaceContext {
    fn width(&self) -> u32 {
        self.width
    }

    fn height(&self) -> u32 {
        self.height
    }

    /// The master's frame callback is the page flip of this context.
    fn is_pending_page_flip(&self) -> Result<bool, HarGlError> {
        // SAFETY: `zone` lives as long as `self`.
        Ok(unsafe { hwc::hwc_zone_frame_pending(self.zone) } != 0)
    }
}

impl Drop for HarWaylandSurfaceContext {
    fn drop(&mut self) {
        // The GL objects go with the context (dropped after this); the EGLImages belong to the
        // display and are destroyed here.
        let egl_display = self.egl_display();
        for target in self.buffers.iter().filter_map(|b| b.gpu.as_ref()) {
            if let Err(e) = EGL.destroy_image(egl_display, target.image) {
                warn!("failed to destroy a ring buffer's EGLImage: {e}");
            }
        }
        for buffer in &self.buffers {
            // SAFETY: Each buffer was made by the shim and is destroyed once, here.
            unsafe { hwc::hwc_buffer_destroy(buffer.wl) };
        }
        if !self.zone.is_null() {
            // SAFETY: The zone was made by the shim and is destroyed once, here.
            unsafe { hwc::hwc_zone_destroy(self.zone) };
        }
        // SAFETY: The connection was made by the shim and is closed once, after its zone and
        // buffers.
        unsafe { hwc::hwc_disconnect(self.conn) };
        info!("wayland_surface closed after {} frames", self.frames);
    }
}
