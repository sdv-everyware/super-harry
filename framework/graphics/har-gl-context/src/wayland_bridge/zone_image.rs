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

use std::os::fd::{AsRawFd, FromRawFd, IntoRawFd, OwnedFd};
use std::ptr;
use std::sync::mpsc::Sender;
use std::sync::Arc;

use external_image::{Error as ImageError, ExternalImage};
use har_wayland_server_bindgen as hws;
use log::{debug, warn};

use crate::direct_rendering::zone_plane::{self, ScreenRect};
use crate::egl::display::Display;
use crate::har_gl_error::{ErrorKind, HarGlError};
use crate::{EGL, EGLEXT, GLEXT};

// EGL_EXT_image_dma_buf_import and EGL_EXT_image_dma_buf_import_modifiers. Same values as in
// the wayland_surface backend; duplicated so neither module reaches into the other.
const EGL_LINUX_DMA_BUF_EXT: khronos_egl::Enum = 0x3270;
const EGL_LINUX_DRM_FOURCC_EXT: khronos_egl::Attrib = 0x3271;
const EGL_DMA_BUF_PLANE0_FD_EXT: khronos_egl::Attrib = 0x3272;
const EGL_DMA_BUF_PLANE0_OFFSET_EXT: khronos_egl::Attrib = 0x3273;
const EGL_DMA_BUF_PLANE0_PITCH_EXT: khronos_egl::Attrib = 0x3274;
const EGL_DMA_BUF_PLANE0_MODIFIER_LO_EXT: khronos_egl::Attrib = 0x3443;
const EGL_DMA_BUF_PLANE0_MODIFIER_HI_EXT: khronos_egl::Attrib = 0x3444;

// EGL_ANDROID_native_fence_sync.
const EGL_SYNC_NATIVE_FENCE_ANDROID: khronos_egl::Enum = 0x3144;
const EGL_SYNC_NATIVE_FENCE_FD_ANDROID: khronos_egl::Attrib = 0x3145;
const EGL_NO_NATIVE_FENCE_FD_ANDROID: i32 = -1;

/// A client dmabuf imported once as an EGLImage. Shared between the bridge's buffer cache
/// and every [`ZoneImage`] that presented it; the EGLImage is destroyed with the last owner.
pub(crate) struct ImportedImage {
    display: Arc<Display>,
    image: khronos_egl::Image,
}

impl ImportedImage {
    /// Imports plane 0 of `info` on `display`. EGL duplicates the fd; the shim keeps its own.
    pub(crate) fn import(
        display: Arc<Display>,
        info: &hws::hws_buffer_info,
    ) -> Result<ImportedImage, HarGlError> {
        if info.num_planes != 1 {
            return Err(HarGlError::new(
                ErrorKind::Unknown,
                format!("{}-plane buffers are not supported", info.num_planes),
            ));
        }
        let plane = &info.planes[0];
        let mut attrs: Vec<khronos_egl::Attrib> = vec![
            khronos_egl::WIDTH as khronos_egl::Attrib,
            info.width as khronos_egl::Attrib,
            khronos_egl::HEIGHT as khronos_egl::Attrib,
            info.height as khronos_egl::Attrib,
            EGL_LINUX_DRM_FOURCC_EXT,
            info.fourcc as khronos_egl::Attrib,
            EGL_DMA_BUF_PLANE0_FD_EXT,
            plane.fd as khronos_egl::Attrib,
            EGL_DMA_BUF_PLANE0_OFFSET_EXT,
            plane.offset as khronos_egl::Attrib,
            EGL_DMA_BUF_PLANE0_PITCH_EXT,
            plane.stride as khronos_egl::Attrib,
        ];
        if info.modifier != hws::HWS_MODIFIER_INVALID {
            attrs.extend_from_slice(&[
                EGL_DMA_BUF_PLANE0_MODIFIER_LO_EXT,
                (info.modifier & 0xffff_ffff) as khronos_egl::Attrib,
                EGL_DMA_BUF_PLANE0_MODIFIER_HI_EXT,
                (info.modifier >> 32) as khronos_egl::Attrib,
            ]);
        }
        attrs.push(khronos_egl::ATTRIB_NONE);

        // SAFETY: EGL_LINUX_DMA_BUF_EXT requires EGL_NO_CONTEXT and a null client buffer; the
        // attribute list is well formed and terminated above.
        let (no_context, no_buffer) = unsafe {
            (
                khronos_egl::Context::from_ptr(khronos_egl::NO_CONTEXT),
                khronos_egl::ClientBuffer::from_ptr(ptr::null_mut()),
            )
        };
        let image = EGL
            .create_image(
                display.as_egl_display(),
                no_context,
                EGL_LINUX_DMA_BUF_EXT,
                no_buffer,
                &attrs,
            )
            .map_err(HarGlError::prefixed_with("Failed to import client dmabuf as EGLImage"))?;
        debug!(
            "imported client buffer {}x{} fourcc 0x{:08x} modifier 0x{:x} as {:?}",
            info.width, info.height, info.fourcc, info.modifier, image
        );
        Ok(ImportedImage { display, image })
    }
}

#[cfg(test)]
impl ImportedImage {
    /// An image of no buffer, for tests that never bind it.
    pub(crate) fn for_test(display: Arc<Display>) -> ImportedImage {
        // SAFETY: a null image is never bound; destroying it fails with an EGL error only.
        let image = unsafe { khronos_egl::Image::from_ptr(ptr::null_mut()) };
        ImportedImage { display, image }
    }
}

impl Drop for ImportedImage {
    fn drop(&mut self) {
        // The image was created on this display and no ZoneImage references it any more
        // (they hold the Arc). Textures that still use it keep their storage.
        if let Err(e) = EGL.destroy_image(self.display.as_egl_display(), self.image) {
            warn!("failed to destroy client EGLImage: {e}");
        }
    }
}

// SAFETY: EGLImage handles are not bound to a thread; the display outlives every image.
unsafe impl Send for ImportedImage {}
// SAFETY: the handle is only read after construction.
unsafe impl Sync for ImportedImage {}

/// Sent to the bridge thread when the looper dropped a frame: the client may reuse the
/// buffer once `fence` (if any) signals.
pub(crate) struct ReleaseNote {
    /// The buffer's serial (`hws_buffer_info::serial`). Not its address: a buffer the client
    /// creates after destroying this one may get the same address, and a late note must not
    /// release it.
    pub serial: u64,
    pub fence: Option<OwnedFd>,
    /// Hold the release until `fence` signals. A buffer that was on a display plane: a client
    /// without explicit sync gets a plain wl_buffer.release (the fence is dropped) and would
    /// draw into it while it is still scanned out.
    pub defer: bool,
}

/// How many pending GL errors a binding reads away before it goes on (a context keeps one flag
/// per error kind, so a handful is all there can be).
const MAX_PENDING_GL_ERRORS: usize = 16;

/// What backs a presented frame.
pub(crate) enum Backing {
    /// A client dmabuf imported as an EGLImage: zero copy.
    Image(Arc<ImportedImage>),
    /// Pixels copied out of a wl_shm buffer (a client whose GPU cannot import dmabufs).
    /// Uploaded with glTexImage2D when bound. `fourcc` says the byte order.
    Pixels { data: Vec<u8>, stride: u32, fourcc: u32 },
}

/// DRM fourcc of the only byte order glTexImage2D(GL_RGBA) takes as is.
const DRM_FOURCC_ABGR8888: u32 = 0x3432_4241;
const DRM_FOURCC_XBGR8888: u32 = 0x3432_4258;
/// B,G,R,A / B,G,R,X in memory: wl_shm's own two formats.
const DRM_FOURCC_ARGB8888: u32 = 0x3432_5241;
const DRM_FOURCC_XRGB8888: u32 = 0x3432_5258;

/// One presented client frame, handed to the looper as an external image.
pub struct ZoneImage {
    tag: String,
    width: u32,
    height: u32,
    backing: Backing,
    /// The client's acquire fence. Kept for the frame's life: every context that binds the
    /// frame waits for it (the looper binds it once per display of the bridge).
    acquire: Option<OwnedFd>,
    /// Serial of the buffer for the release note; 0 when nothing is to be released.
    serial: u64,
    release_tx: Sender<ReleaseNote>,
}

impl std::fmt::Debug for ZoneImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut d = f.debug_struct("ZoneImage");
        d.field("tag", &self.tag).field("width", &self.width).field("height", &self.height);
        match &self.backing {
            Backing::Image(image) => d.field("image", &image.image),
            Backing::Pixels { data, stride, .. } => {
                d.field("pixels", &data.len()).field("stride", stride)
            }
        };
        d.field("serial", &self.serial).finish()
    }
}

impl ZoneImage {
    pub(crate) fn new(
        tag: String,
        width: u32,
        height: u32,
        backing: Backing,
        acquire: Option<OwnedFd>,
        serial: u64,
        release_tx: Sender<ReleaseNote>,
    ) -> ZoneImage {
        ZoneImage { tag, width, height, backing, acquire, serial, release_tx }
    }

    /// A copy of the acquire fence for one wait. A wait is queued in the command stream of
    /// the context that makes it: a second context that binds the frame (another display)
    /// has to wait as well, so the frame keeps its fence and each wait takes a duplicate.
    fn acquire_fence_for_wait(&self) -> Option<OwnedFd> {
        let fence = self.acquire.as_ref()?;
        match fence.try_clone() {
            Ok(copy) => Some(copy),
            Err(e) => {
                warn!("zone {}: cannot duplicate the acquire fence, no wait: {e}", self.tag);
                None
            }
        }
    }

    /// Makes the current context wait for the client's acquire fence.
    ///
    /// # Safety
    ///
    /// A context on the image's display must be current on the calling thread.
    unsafe fn wait_acquire(&self) {
        let Backing::Image(image) = &self.backing else {
            return;
        };
        let Some(fd) = self.acquire_fence_for_wait() else {
            return;
        };
        let egl_display = image.display.as_egl_display();
        let raw_fd = fd.into_raw_fd();
        // ownership passes to EGL when the sync is created
        let attrs = [
            EGL_SYNC_NATIVE_FENCE_FD_ANDROID,
            raw_fd as khronos_egl::Attrib,
            khronos_egl::ATTRIB_NONE,
        ];
        // SAFETY: the fd is valid; attrs is well formed.
        match unsafe { EGL.create_sync(egl_display, EGL_SYNC_NATIVE_FENCE_ANDROID, &attrs) } {
            Ok(sync) => {
                if let Err(e) = EGL.wait_sync(egl_display, sync, 0) {
                    warn!("eglWaitSync on client acquire fence failed: {e}");
                }
                // SAFETY: `sync` is valid; the wait is already queued in the command stream.
                unsafe {
                    let _ = EGL.destroy_sync(egl_display, sync);
                }
            }
            Err(e) => {
                warn!("cannot wrap client acquire fence: {e}");
                // SAFETY: EGL takes the fd only when it creates the sync; it is still ours.
                drop(unsafe { OwnedFd::from_raw_fd(raw_fd) });
            }
        }
    }

    /// Creates a native fence behind everything the current context issued so far. `None`
    /// when no context is current or the driver has no native fences.
    fn export_release_fence(&self) -> Option<OwnedFd> {
        EGL.get_current_context()?;
        let Backing::Image(image) = &self.backing else {
            return None;
        };
        let egl_display = image.display.as_egl_display();
        // SAFETY: attrs is a terminated list; a context is current (checked above).
        let sync = unsafe {
            EGL.create_sync(egl_display, EGL_SYNC_NATIVE_FENCE_ANDROID, &[khronos_egl::ATTRIB_NONE])
                .ok()?
        };
        // SAFETY: a context is current; the fence enters the command stream with the flush.
        unsafe { gl::Flush() };
        // SAFETY: `sync` was created on `egl_display` just above.
        let raw = unsafe { EGLEXT.dup_native_fence_fd_android(egl_display, sync) };
        // SAFETY: `sync` is valid and no longer needed; the fd (if any) outlives it.
        unsafe {
            let _ = EGL.destroy_sync(egl_display, sync);
        }
        if raw > EGL_NO_NATIVE_FENCE_FD_ANDROID {
            // SAFETY: `dup_native_fence_fd_android` returned a new fd that we now own.
            Some(unsafe { OwnedFd::from_raw_fd(raw) })
        } else {
            None
        }
    }
}

impl ExternalImage for ZoneImage {
    fn width(&self) -> u32 {
        self.width
    }

    fn height(&self) -> u32 {
        self.height
    }

    fn tag(&self) -> &str {
        &self.tag
    }

    /// A Wayland buffer: row 0 is the top (wl_shm and dmabuf alike, from any client).
    fn top_down(&self) -> bool {
        true
    }

    fn place(&self, at: Option<(f32, f32, f32, f32)>) {
        zone_plane::place(
            &self.tag,
            at.map(|(x, y, width, height)| ScreenRect {
                x: x.round() as i32,
                y: y.round() as i32,
                width: width.round().max(0.0) as u32,
                height: height.round().max(0.0) as u32,
            }),
        );
    }

    fn on_plane(&self) -> bool {
        zone_plane::on_plane(&self.tag)
    }

    unsafe fn bind_texture_backing(&self) -> Result<(), ImageError> {
        // The entry points of the binding, in case no context of this crate loaded them in
        // this process yet (a no-op after the first load).
        crate::load_gl_entry_points()
            .map_err(|e| ImageError::Msg(format!("zone {}: {e}", self.tag)))?;
        // glGetError is sticky: an error the renderer left earlier in the frame would be
        // reported below as this zone's. Only what the binding itself raises counts.
        // Bounded: a lost context answers GL_CONTEXT_LOST to every call, for ever.
        for _ in 0..MAX_PENDING_GL_ERRORS {
            // SAFETY: a context is current (trait contract).
            let stale = unsafe { gl::GetError() };
            if stale == gl::NO_ERROR {
                break;
            }
            // once per process: the renderer's error repeats in every frame
            static LOGGED: std::sync::Once = std::sync::Once::new();
            LOGGED.call_once(|| {
                warn!("zone {}: GL error 0x{stale:X} was pending before the binding", self.tag)
            });
        }
        match &self.backing {
            Backing::Image(image) => {
                // SAFETY: the trait contract gives us a current context on the calling thread.
                unsafe {
                    self.wait_acquire();
                    GLEXT.egl_image_target_texture_2d_oes(gl::TEXTURE_2D, image.image);
                }
            }
            Backing::Pixels { data, stride, fourcc } => {
                // glTexImage2D(GL_RGBA) reads bytes R,G,B,A: that is DRM ABGR8888 as is.
                // ARGB/XRGB8888 (what ordinary Wayland clients send, B,G,R,A in memory)
                // get red and blue swapped, and the X formats an opaque alpha: their fourth
                // byte is undefined and showed the zone transparent.
                let (swap, opaque) = match *fourcc {
                    DRM_FOURCC_ABGR8888 => (false, false),
                    DRM_FOURCC_XBGR8888 => (false, true),
                    DRM_FOURCC_ARGB8888 => (true, false),
                    DRM_FOURCC_XRGB8888 => (true, true),
                    other => {
                        warn!("zone {}: shm fourcc 0x{other:08x} uploaded as RGBA", self.tag);
                        (false, false)
                    }
                };
                // Row order stays: row 0 is the top, as in every Wayland buffer, and the
                // renderer draws zone images unflipped (ExternalImage::top_down).
                let converted;
                let data: &[u8] = if swap || opaque {
                    let mut px = data.to_vec();
                    for p in px.chunks_exact_mut(4) {
                        if swap {
                            p.swap(0, 2);
                        }
                        if opaque {
                            p[3] = 0xff;
                        }
                    }
                    converted = px;
                    &converted
                } else {
                    data
                };
                let row_pixels = stride / 4;
                // SAFETY: the trait contract gives us a current context on the calling thread
                // with the target texture bound; `data` holds stride * height bytes.
                unsafe {
                    gl::PixelStorei(gl::UNPACK_ALIGNMENT, 1);
                    gl::PixelStorei(gl::UNPACK_ROW_LENGTH, row_pixels as i32);
                    gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::LINEAR as i32);
                    gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::LINEAR as i32);
                    gl::TexImage2D(
                        gl::TEXTURE_2D,
                        0,
                        gl::RGBA8 as i32,
                        self.width as i32,
                        self.height as i32,
                        0,
                        gl::RGBA,
                        gl::UNSIGNED_BYTE,
                        data.as_ptr() as *const std::ffi::c_void,
                    );
                    gl::PixelStorei(gl::UNPACK_ROW_LENGTH, 0);
                }
            }
        }
        // SAFETY: a context is current (trait contract).
        let e = unsafe { gl::GetError() };
        if e != gl::NO_ERROR {
            return Err(ImageError::Msg(format!(
                "binding the client frame of zone {} failed: 0x{e:X}",
                self.tag
            )));
        }
        Ok(())
    }
}

impl Drop for ZoneImage {
    fn drop(&mut self) {
        if self.serial == 0 {
            return; // shm frames were released when copied
        }
        // Dropped on the looper thread when a newer frame replaced this one (context current:
        // the fence then covers the last draw that sampled it), or on the bridge thread when
        // the send failed (no context: no fence, the client gets an immediate release).
        let fence = self.export_release_fence();
        if let Some(fd) = &fence {
            debug!("release fence {} for buffer {}", fd.as_raw_fd(), self.serial);
        }
        if self.release_tx.send(ReleaseNote { serial: self.serial, fence, defer: false }).is_err() {
            debug!("bridge gone, release of buffer {} dropped", self.serial);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    /// A frame of pixels with `acquire` as its fence. Its buffer is 0: dropping it releases
    /// nothing.
    fn frame(acquire: Option<OwnedFd>) -> ZoneImage {
        let (release_tx, _) = channel();
        let backing = Backing::Pixels { data: vec![0; 16], stride: 8, fourcc: DRM_FOURCC_ABGR8888 };
        ZoneImage::new("#zone/test".to_string(), 2, 2, backing, acquire, 0, release_tx)
    }

    #[test]
    fn every_binding_waits_for_the_acquire_fence() {
        let fence: OwnedFd = std::fs::File::open("/dev/null").unwrap().into();
        let fence_fd = fence.as_raw_fd();
        let image = frame(Some(fence));
        // Two displays bind the frame, each in its own context: two waits.
        let first = image.acquire_fence_for_wait().expect("no fence for the first binding");
        let second = image.acquire_fence_for_wait().expect("no fence for the second binding");
        assert_ne!(first.as_raw_fd(), second.as_raw_fd());
        assert!(![first.as_raw_fd(), second.as_raw_fd()].contains(&fence_fd));
        // The frame keeps its own fence for the bindings to come.
        assert_eq!(image.acquire.as_ref().map(|f| f.as_raw_fd()), Some(fence_fd));
    }

    #[test]
    fn a_frame_without_a_fence_waits_for_nothing() {
        let image = frame(None);
        assert!(image.acquire_fence_for_wait().is_none());
        assert!(image.acquire_fence_for_wait().is_none());
    }
}
