/*
 * Copyright (C) 2025 The Android Open Source Project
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

use super::kms::atomically_set_mode;
use super::kms::get_kernel_mode_setting;
use super::kms::PlaneProperties;

use crate::direct_rendering::drm_card::GbmDevice;
use crate::egl::context::create_surfaceless_context;
use crate::egl::display::Display;
use crate::get_gl_proc_address;
use crate::har_gl_error::ErrorKind;
use crate::har_gl_error::HarGlError;
use crate::har_gl_metrics::{HarGlMetrics, HarGlStats};
use crate::to_gbm_format::ToGbmFormat;
use crate::HarGlContext;
use crate::EGL;
use crate::EGLEXT;
use crate::GLEXT;

use drm::control::atomic::AtomicModeReq;
use drm::control::crtc;
use drm::control::framebuffer;
use drm::control::property;
use drm::control::AtomicCommitFlags;
use drm::control::Device as ControlDevice;
use drm::control::FbCmd2Flags;
use drm::control::Mode as DrmMode;
use drm::Device;
use gbm::AsRaw;
use gl::types::GLuint;
use khronos_egl::Attrib;
use std::os::fd::AsRawFd;
use std::os::fd::FromRawFd;
use std::os::fd::IntoRawFd;
use std::os::fd::OwnedFd;
use std::sync::Arc;
use std::sync::Mutex;

use har_platform_api::graphics::GLContext;
use har_platform_api::graphics::GLContextError;
use har_platform_api::graphics::HarDirectRenderingContextId;

#[cfg(test)]
use mockall::*;

// Constants used for the EGL function eglCreateImageKHR.
// Docs in: https://registry.khronos.org/EGL/extensions/EXT/EGL_EXT_image_dma_buf_import.txt
const LINUX_DMA_BUF_EXT: khronos_egl::Enum = 0x3270;
const LINUX_DRM_FOURCC_EXT: khronos_egl::Int = 0x3271;
const EGL_DMA_BUF_PLANE0_FD_EXT: khronos_egl::Int = 0x3272;
const EGL_DMA_BUF_PLANE0_OFFSET_EXT: khronos_egl::Int = 0x3273;
const EGL_DMA_BUF_PLANE0_PITCH_EXT: khronos_egl::Int = 0x3274;

// Constants used for the EGL function eglCreateSync.
// Docs in: https://registry.khronos.org/EGL/extensions/ANDROID/EGL_ANDROID_native_fence_sync.txt
const EGL_SYNC_NATIVE_FENCE_ANDROID: u32 = 0x3144;
const EGL_SYNC_NATIVE_FENCE_FD_ANDROID: khronos_egl::Attrib = 0x3145;
const EGL_NO_NATIVE_FENCE_FD_ANDROID: i32 = -1;

/// The number of buffers used for direct rendering.
const NUM_BUFFERS: usize = 3;

/// Timeout in milliseconds when waiting for the native EGL display to initialize during startup.
const EGL_DISPLAY_INIT_TIMEOUT_MS: u64 = 5_000;
/// Polling interval in milliseconds when waiting for the native EGL display to initialize.
const EGL_DISPLAY_POLL_INTERVAL_MS: u64 = 50;

/// Context using Linux DRM (Direct Rendering Manager) to render content to a display.
///
/// This context manages DRM/GBM resources, EGL contexts, and OpenGL framebuffers
/// to enable direct rendering to a connected display. It handles buffer swapping
/// with page flips for vsync.
///
/// **Note:** `HarDirectRenderingContext` should generally not be used directly.
/// It is recommended to instantiate and manage it via `HarGlContextManager`
/// from the top level of this crate.
pub struct HarDirectRenderingContext {
    /// Reference to the GBM device associated with the DRM card.
    gbm_device_ref: Arc<Mutex<GbmDevice>>,
    /// Information about the CRTC (CRT Controller) being used.
    pub crtc: crtc::Info,
    /// The DRM display mode (resolution, refresh rate, etc.) for the CRTC.
    mode: DrmMode,
    /// The EGL display connection.
    display: Arc<Display>,
    /// The EGL rendering context.
    egl_context: khronos_egl::Context,
    /// An offscreen OpenGL framebuffer object used as the default framebuffer
    /// for drawing.
    draw_buffer: GLuint,
    /// Another offscreen framebuffer that is used to resolve the draw_buffer
    /// to a normal framebuffer when multisample anti-aliasing is enabled
    /// before copying the rendered image to the GBM framebuffer for display.
    /// This can be necessary if the OpenGL ES implementation doesn't allow blitting
    /// to an EGLImage-backed framebuffer from a multisample buffer.
    resolve_buffer: Option<GLuint>,
    /// The set of buffers used for multi-buffering.
    buffers: Vec<HarDirectRenderingBufferSet>,
    /// The index of the buffer set currently being rendered to.
    render_index: usize,
    /// The index of the buffer set currently on screen (or queued to be).
    front_index: usize,

    /// Properties of the DRM plane that is being used for rendering.
    plane_props: PlaneProperties,

    /// Sync object for the most recent commit to the CRTC. This is used to throttle the renderer
    /// and prevent EBUSY errors when the renderer is faster than the display.
    crtc_fence: Option<khronos_egl::Sync>,

    /// Metrics for tracking rendering performance (e.g., FPS).
    metrics: HarGlMetrics,
}

/// Groups resources for a single display buffer in a direct rendering context.
///
/// This includes the DRM framebuffer handle, the corresponding OpenGL framebuffer object,
/// and the EGL image that links them.
#[derive(Debug)]
struct HarDirectRenderingBufferSet {
    /// Handle to the DRM framebuffer.
    drm_buffer_handle: framebuffer::Handle,
    /// OpenGL framebuffer object (FBO) ID that is backed by the EGL image.
    /// Rendering to this FBO will render to the associated GBM buffer.
    gl_buffer: GLuint,
    /// EGLImage that links a GBM buffer to an OpenGL texture/renderbuffer.
    egl_image: khronos_egl::Image,
}

#[cfg_attr(test, automock)]
impl HarDirectRenderingContext {
    /// Initializes HAR GL Context with the given card and interface.
    ///
    /// Interface here refers to a port on the graphics card, to initialize the context for
    /// display 2, use interface_id 2 etc.
    #[allow(deprecated)]
    pub fn init(
        context_id: &HarDirectRenderingContextId,
        gbm_device_ref: Arc<Mutex<GbmDevice>>,
    ) -> Result<Self, HarGlError> {
        log::info!("HarDirectRenderingContextId configuration: {:?}", context_id);

        let gbm_device = gbm_device_ref.lock()?;
        let add_fb2_modifiers_supported =
            match gbm_device.get_driver_capability(drm::DriverCapability::AddFB2Modifiers) {
                Ok(value) => value == 1,
                Err(e) => {
                    log::error!("Error while checking fb modifiers support in DRM driver: {:?}", e);
                    false
                }
            };

        let size = if let Some(width) = context_id.width {
            context_id.height.map(|height| (width as u16, height as u16))
        } else {
            None
        };

        // We need to explicitly dereference the MutexGuard to get the GbmDevice,
        // and then borrow it. This is because MutexGuard implements Deref<Target=GbmDevice>,
        // but it doesn't implement the Device trait itself.
        // GbmDevice implements Device (via Deref to DrmCard or directly).
        // &*gbm_device gives us &GbmDevice, which satisfies the trait bound.
        let kms = get_kernel_mode_setting(
            &*gbm_device,
            context_id.connector_interface.as_deref(),
            context_id.interface_id,
            context_id.edid_hash,
            if context_id.use_exact_size { size } else { None },
            context_id.use_preferred_mode,
        )?;

        let egl_display_type = gbm_device.as_raw() as khronos_egl::NativeDisplayType;

        let mut disp = None;
        let mut last_error = None;
        let start_time = std::time::Instant::now();
        loop {
            // SAFETY: The `egl_display_type` is obtained from a valid `GbmDevice`
            // that has been successfully used to query DRM/KMS information. It is
            // therefore considered a valid native display type for EGL.
            // If gbm_device were invalid, get_kernel_mode_setting would return an error.
            match unsafe { Display::create_native(egl_display_type) } {
                Ok(d) => {
                    disp = Some(d);
                    break;
                }
                Err(e) => {
                    last_error = Some(e);
                    if start_time.elapsed().as_millis() as u64 > EGL_DISPLAY_INIT_TIMEOUT_MS {
                        log::error!(
                            "Timeout waiting for EGL display to initialize: {:?}",
                            last_error
                        );
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(
                        EGL_DISPLAY_POLL_INTERVAL_MS,
                    ));
                }
            }
        }
        let display = disp.ok_or_else(|| {
            HarGlError::new(
                crate::ErrorKind::Egl,
                format!("Timeout waiting for EGL to initialize: {:?}", last_error),
            )
        })?;

        let egl_context = create_surfaceless_context(&display)?;
        EGL.make_current(display.as_egl_display(), None, None, Some(egl_context))
            .map_err(HarGlError::prefixed_with("Failed to make OpenGL ES context current"))?;
        load_gl_fns();

        let color_format = context_id.color_format.unwrap_or_default().to_gbm_format();

        // The EGL context is made current above, which is a prerequisite for calling GL
        // functions. The calls within this block are safe because they operate on valid GL
        // objects (framebuffers, renderbuffers) and parameters derived from the validated DRM
        // mode and context ID. Error handling is in place to catch any GL errors that might
        // occur.

        let num_samples = context_id.samples.unwrap_or(1);

        // Convert the configured DRM/GBM color format to an OpenGL ES equivalent.
        let gl_format = gbm_to_gl_color_format(color_format);

        // Generate the internal buffer used for rendering.
        // SAFETY: As the EGL context was made current, this GL function call is allowed and
        // is operating on a valid GL object.
        let draw_buffer = unsafe {
            create_offscreen_framebuffer(
                kms.mode.size().0 as u32,
                kms.mode.size().1 as u32,
                num_samples,
                gl_format,
            )?
        };

        // If configured, also generate an additional buffer used to resolve the multisampled
        // render buffer to a regular framebuffer before presentation (this seems to be necessary
        // on some implementations).
        let resolve_buffer = if num_samples > 1 && context_id.use_msaa_resolve_buffer {
            log::info!("Setting up MSAA resolve buffer...");
            // SAFETY: As the EGL context was made current, this GL function call is allowed and
            // is operating on a valid GL object.
            let buffer = unsafe {
                create_offscreen_framebuffer(
                    kms.mode.size().0 as u32,
                    kms.mode.size().1 as u32,
                    1,
                    gl_format,
                )?
            };
            log::info!("Done setting up MSAA resolve buffer...");
            Some(buffer)
        } else {
            log::info!("MSAA resolve buffer not configured...");
            None
        };

        // Now, generate the hardware-backed framebuffers for display (this establishes a
        // multi-buffered rendering/display pipeline).
        let buffers = (0..NUM_BUFFERS)
            .map(|_| {
                // SAFETY: As the EGL context was made current, these GL function calls are allowed
                // and are operating on valid GL objects.
                unsafe {
                    create_buffer_set(
                        &gbm_device,
                        &kms.mode,
                        &display.as_egl_display(),
                        color_format,
                        add_fb2_modifiers_supported,
                    )
                }
            })
            .collect::<Result<Vec<_>, _>>()?;

        // Atomically associate the GBM device, mode, connector, and CRTC with
        // the framebuffers we just created.
        // Initialize indices such that we start rendering to the "last" buffer while the "first"
        // one is initially on screen. This ensures a safe startup gap for triple buffering.
        let front_index = 0;
        let render_index = NUM_BUFFERS - 1;

        let plane_props = atomically_set_mode(
            &*gbm_device,
            &kms,
            buffers[front_index].drm_buffer_handle,
            context_id.z_order,
        )?;

        drop(gbm_device);
        Ok(HarDirectRenderingContext {
            gbm_device_ref,
            crtc: kms.crtc,
            mode: kms.mode,
            display,
            egl_context,
            draw_buffer,
            resolve_buffer,
            buffers,
            render_index,
            front_index,
            plane_props,
            crtc_fence: None,
            metrics: HarGlMetrics::new(),
        })
    }

    /// Wrapper for init to simplify mocking.
    pub fn init_boxed(
        context_id: &HarDirectRenderingContextId,
        gbm_device_ref: Arc<Mutex<GbmDevice>>,
    ) -> Result<Box<dyn GLContext>, HarGlError> {
        Ok(Box::new(Self::init(context_id, gbm_device_ref)?))
    }

    /// Blocks until the provided sync object is signaled by the hardware.
    ///
    /// # Safety
    ///
    /// - The context must be current on the calling thread.
    /// - The provided `sync` object must be a valid EGL sync object created on the
    ///   same Display as the context.
    unsafe fn wait_for_sync(&mut self, sync: khronos_egl::Sync) -> bool {
        log::trace!("Sync: Waiting for hardware to release resources...");
        let wait_span = tracing::info_span!("kms_wait").entered();

        // SAFETY: `sync` is a valid EGL sync object created on the same display connection
        // (`self.display`) during a previous buffer swap, ensuring compatibility as required
        // by the EGL specification.
        let status = unsafe {
            EGL.client_wait_sync(
                self.display.as_egl_display(),
                sync,
                0,
                500_000_000, // 500ms timeout
            )
        };

        match status {
            Ok(khronos_egl::CONDITION_SATISFIED) => {
                // Success, continue.
            }
            Ok(khronos_egl::TIMEOUT_EXPIRED) => {
                log::error!("KMS Fence timeout detected (500ms)! Display hardware may be hung!");
                self.metrics.increment_fence_timeouts();
                // SAFETY: `sync` represents a valid EGL sync object created on `self.display`.
                let _ = unsafe { EGL.destroy_sync(self.display.as_egl_display(), sync) };
                return false;
            }
            Err(e) => {
                log::error!("Error waiting for KMS fence: {:?}", e);
                // SAFETY: `sync` represents a valid EGL sync object created on `self.display`.
                let _ = unsafe { EGL.destroy_sync(self.display.as_egl_display(), sync) };
                return false;
            }
            _ => {
                log::error!("Unexpected status waiting for KMS fence: {:?}", status);
                // SAFETY: `sync` represents a valid EGL sync object created on `self.display`.
                let _ = unsafe { EGL.destroy_sync(self.display.as_egl_display(), sync) };
                return false;
            }
        }

        // Also block the GPU.
        if let Err(e) = EGL.wait_sync(self.display.as_egl_display(), sync, 0) {
            log::warn!("Failed to block GPU on KMS fence: {:?}", e);
        }

        // Done with the KMS fence, so clean it up.
        // SAFETY: `sync` represents a valid EGL sync object created on `self.display`.
        unsafe {
            if let Err(e) = EGL.destroy_sync(self.display.as_egl_display(), sync) {
                log::warn!("Failed to clean up KMS fence: {:?}", e);
            }
        }

        drop(wait_span);
        true
    }

    /// Blits the contents of the draw buffer to the specified OpenGL render buffer.
    ///
    /// # Safety
    ///
    /// - The context must be current on the calling thread.
    unsafe fn blit_to_render_buffer(&self, render_buffer_gl: GLuint) {
        let w = self.width() as i32;
        let h = self.height() as i32;

        // Check if we need to resolve the multisample draw buffer before bitting to the
        // framebuffer. This is needed if multisample anti-aliasing (MSAA) is enabled and
        // the hardware doesn't support copying a multisample buffer directly to the framebuffer.
        if let Some(resolve_buffer) = &self.resolve_buffer {
            // Copy the contents of the multisample draw buffer to the resolve buffer.
            let resolve_span = tracing::info_span!("glBlitFramebuffer (resolve)").entered();
            // SAFETY: The framebuffer object handles are valid GL objects.
            unsafe {
                gl::BindFramebuffer(gl::READ_FRAMEBUFFER, self.draw_buffer);
                gl::BindFramebuffer(gl::DRAW_FRAMEBUFFER, *resolve_buffer);
                gl::BlitFramebuffer(0, 0, w, h, 0, 0, w, h, gl::COLOR_BUFFER_BIT, gl::NEAREST);
            }
            drop(resolve_span);

            // Now, copy the resolved framebuffer to the waiting GBM framebuffer for
            // presentation.
            let render_span = tracing::info_span!("glBlitFramebuffer (render)").entered();
            // SAFETY: The framebuffer object handles are valid GL objects.
            unsafe {
                gl::BindFramebuffer(gl::READ_FRAMEBUFFER, *resolve_buffer);
                gl::BindFramebuffer(gl::DRAW_FRAMEBUFFER, render_buffer_gl);
                gl::BlitFramebuffer(0, 0, w, h, 0, 0, w, h, gl::COLOR_BUFFER_BIT, gl::NEAREST);
            }
            drop(render_span);
        } else {
            // Copy the draw buffer directly to the waiting GBM framebuffer for presentation.
            let render_span = tracing::info_span!("glBlitFramebuffer (render)").entered();
            // SAFETY: The framebuffer object handles are valid GL objects.
            unsafe {
                gl::BindFramebuffer(gl::READ_FRAMEBUFFER, self.draw_buffer);
                gl::BindFramebuffer(gl::DRAW_FRAMEBUFFER, render_buffer_gl);
                gl::BlitFramebuffer(0, 0, w, h, 0, 0, w, h, gl::COLOR_BUFFER_BIT, gl::NEAREST);
            }
            drop(render_span);
        }
    }

    /// Creates a native fence to be used for synchronizing rendering with the display hardware.
    /// If `fd` is provided, the new Sync object will wrap that file descriptor. Otherwise, a
    /// new fence command will be inserted into the OpenGL command stream, and a native file
    /// descriptor will be created for that fence the next time the command buffer is flushed
    /// (e.g.: by a glFlush).
    ///
    /// # Safety
    ///
    /// - The provided `fd` must be a valid owned file descriptor for a sync file or None.
    unsafe fn create_fence(&mut self, fd: Option<OwnedFd>) -> Option<khronos_egl::Sync> {
        // Map the owned file descriptor to a raw value, or to the sentinel value which tells
        // EGL that no descriptor was provided.  Use into_raw_fd() to consume the OwnedFd (if any)
        // so that it doesn't get closed when it goes out of scope, as we're transferring ownership
        // to EGL at this point.
        let sync_fd = fd.map(|fd| fd.into_raw_fd()).unwrap_or(EGL_NO_NATIVE_FENCE_FD_ANDROID);
        let attrs = [
            EGL_SYNC_NATIVE_FENCE_FD_ANDROID,
            sync_fd as khronos_egl::Attrib,
            khronos_egl::ATTRIB_NONE,
        ];

        // SAFETY: The user ensures that the file descriptor value is valid. The attrs array is
        // properly constructed above. Support for the required ANDROID_native_fence_sync extension
        // is verified at the start of the program.
        unsafe {
            EGL.create_sync(self.display.as_egl_display(), EGL_SYNC_NATIVE_FENCE_ANDROID, &attrs)
                .ok()
        }
    }

    /// Fetches the native file descriptor from the provided GPU fence. The file descriptor
    /// is returned in an `OwnedFd` and the original EGLSync object is destroyed.
    ///
    /// # Safety
    ///
    /// - `gpu_fence` must be a valid EGL sync object.
    unsafe fn get_kms_in_fence_fd(&self, gpu_fence: khronos_egl::Sync) -> Option<OwnedFd> {
        // SAFETY: The `gpu_fence` is a valid EGLSync object.
        let kms_in_fd =
            unsafe { EGLEXT.dup_native_fence_fd_android(self.display.as_egl_display(), gpu_fence) };
        let fd = if kms_in_fd > EGL_NO_NATIVE_FENCE_FD_ANDROID {
            // SAFETY: `dup_native_fence_fd_android` returns a new file descriptor that we now
            // own. The check `kms_in_fd > EGL_NO_NATIVE_FENCE_FD_ANDROID` ensures that the
            // file descriptor is valid (not -1). `OwnedFd::from_raw_fd` is therefore safe to
            // call because we are the unique owner of a valid file descriptor.
            unsafe { Some(OwnedFd::from_raw_fd(kms_in_fd)) }
        } else {
            if let Some(err) = EGL.get_error() {
                log::error!("Failed to get file descriptor for the GPU fence!: {}", err);
            } else {
                log::error!("Failed to get file descriptor for the GPU fence with no EGL error");
            }
            None
        };

        // Destroy the EGL sync object for the GPU fence.
        // SAFETY: The `gpu_fence` is a valid EGLSync object.
        unsafe {
            if let Err(e) = EGL.destroy_sync(self.display.as_egl_display(), gpu_fence) {
                log::warn!("Failed to clean up GPU fence: {:?}", e);
            }
        }
        fd
    }

    /// Creates an atomic KMS request to perform a page flip to the specified framebuffer.
    fn create_page_flip_request(
        &self,
        fb_handle: framebuffer::Handle,
        in_fence_fd: Option<i32>,
        out_fence_fd_ptr: *mut u64,
        retire_fence_fd_ptr: *mut u64,
    ) -> AtomicModeReq {
        let mut atomic_req = AtomicModeReq::new();

        // Set the new framebuffer ID.
        atomic_req.add_property(
            self.plane_props.plane,
            self.plane_props.fb_id,
            property::Value::Framebuffer(Some(fb_handle)),
        );

        // Set the new CRTC ID.
        atomic_req.add_property(
            self.plane_props.plane,
            self.plane_props.crtc_id,
            property::Value::CRTC(Some(self.crtc.handle())),
        );

        // See if we have a valid "in-fence" file descriptor from the GPU fence.
        if let Some(fd) = in_fence_fd {
            atomic_req.add_property(
                self.plane_props.plane,
                self.plane_props.in_fence_fd,
                property::Value::SignedRange(fd as i64),
            );
        }

        // Also query the "out-fence" file descriptor from the CRTC.
        if let Some(out_fence_ptr) = self.plane_props.out_fence_ptr {
            atomic_req.add_property(
                self.crtc.handle(),
                out_fence_ptr,
                property::Value::UnsignedRange(out_fence_fd_ptr as u64),
            );
        }

        // Also query the "retire-fence" file descriptor if supported.
        if let (Some(retire_fence_ptr), Some(retire_fence_object)) =
            (self.plane_props.retire_fence_ptr, self.plane_props.retire_fence_object)
        {
            atomic_req.add_raw_property(
                retire_fence_object,
                retire_fence_ptr,
                property::Value::UnsignedRange(retire_fence_fd_ptr as u64).into(),
            );
        }

        atomic_req
    }

    /// Extracts the KMS fence from the provided 64-bit file descriptors returned by the kernel.
    ///
    /// The values for out_fence_64 and retire_fence_64 must be initialized to `!0` prior to
    /// the call to atomic_commit.  This is used to check whether the values have changed
    /// during the atomit_commit call.
    ///
    /// # Safety
    ///
    /// - This must be called after a successful atomic commit.
    unsafe fn extract_kms_fence(
        &mut self,
        out_fence_64: u64,
        retire_fence_64: u64,
    ) -> Option<khronos_egl::Sync> {
        // NOTE: We use 'as i32' here because some drivers only write 4 bytes of the FD into
        // our 8-byte target. By casting to i32, we correctly extract the FD and ignore any
        // stale high bits from our !0u64 sentinel.
        let retire_fd = if (retire_fence_64 as i32) != -1 {
            // SAFETY: The atomic commit successfully created any new sync file descriptors and
            // wrote them into our target memory. By wrapping them in 'OwnedFd', we ensure they are
            // closed properly even if we don't use them for the fence.
            unsafe { Some(OwnedFd::from_raw_fd(retire_fence_64 as i32)) }
        } else {
            None
        };

        let out_fd = if (out_fence_64 as i32) != -1 {
            // SAFETY: The atomic commit successfully created any new sync file descriptors and
            // wrote them into our target memory. By wrapping them in 'OwnedFd', we ensure they are
            // closed properly even if we don't use them for the fence.
            unsafe { Some(OwnedFd::from_raw_fd(out_fence_64 as i32)) }
        } else {
            None
        };

        // Prioritize the retire fence as it is the most authoritative signal for when a frame
        // is actually visible.
        let final_fd = retire_fd.or(out_fd);

        if let Some(fd) = final_fd {
            // Consumes the OwnedFd and creates a Sync object.
            // SAFETY: The provided `fd` is an OwnedFd that was just created from a validated
            // file descriptor value above.
            unsafe { self.create_fence(Some(fd)) }
        } else {
            // This isn't fatal, but it might lead to rendering artifacts.
            log::warn!("Failed to get an out fence or retire fence FD from atomic_commit!");
            None
        }
    }
}

// SAFETY: See individual methods for implementation safety notes.
unsafe impl GLContext for HarDirectRenderingContext {
    // SAFETY: The returned pointer will either be a valid pointer to a static OpenGL
    // library function, or null if the requested function isn't found.
    fn resolve_symbol(&self, name: &str) -> *const std::ffi::c_void {
        crate::get_gl_proc_address(name)
    }

    /// Makes the EGL context current on the calling thread.
    ///
    /// This also sets the GL viewport to the context's dimensions and binds
    /// the draw framebuffer.
    ///
    /// # Safety
    ///
    /// Callers must make sure that no other thread will access this context
    /// while it is current and in use by the calling thread.
    unsafe fn make_current(&self) -> Result<(), GLContextError> {
        EGL.make_current(self.display.as_egl_display(), None, None, Some(self.egl_context))
            .map_err(|e| GLContextError::Egl(e.to_string()))?;

        // SAFETY: The context is made current by the preceding EGL call. `gl::Viewport` sets
        // the drawing area to the context's dimensions, and `gl::BindFramebuffer` sets the
        // target for subsequent draw calls to a valid, owned framebuffer object. These are
        // standard setup calls following a `make_current`.
        unsafe {
            gl::Viewport(0, 0, self.width() as i32, self.height() as i32);
            gl::BindFramebuffer(gl::FRAMEBUFFER, self.draw_buffer);
        }
        Ok(())
    }

    /// Swaps buffer visible on the display.
    ///
    /// Schedules a page flip for the next Vsync interval, and blocks until the page
    /// flip has completed.
    ///
    /// # Safety
    ///
    /// This context must be current on the current thread (e.g.: by calling `make_current`)
    /// before calling this function, as this function makes several OpenGL ES calls to the
    /// current context (`make_current` is not called internally for performance reasons).
    unsafe fn swap_buffers(&mut self) -> bool {
        // Ensure the CRTC is ready for a new flip request. This throttles the renderer to the
        // display's refresh rate and prevents EBUSY errors.
        if let Some(sync) = self.crtc_fence.take() {
            // SAFETY: The context is current, as required by the contract for this method.
            unsafe {
                if !self.wait_for_sync(sync) {
                    return false;
                }
            }
        }

        // Blit the frame to the scanout buffer.
        let render_buffer_gl = self.buffers[self.render_index].gl_buffer;
        // SAFETY: The context is current, as required by the contract for this method.
        unsafe { self.blit_to_render_buffer(render_buffer_gl) };

        // Create a new fence that will serve as an out-fence from the graphics pipeline and
        // an in-fence to the display hardware.
        // SAFETY: Calling create_fence with None for the file descriptor, which is safe.
        let gpu_fence = unsafe { self.create_fence(None) };

        // Ensure all GL operations are complete before swapping buffers.
        let flush_span = tracing::info_span!("glFlush").entered();
        // SAFETY: The context is current, as required by the contract for this method.
        unsafe { gl::Flush() };
        drop(flush_span);

        // Rebind the draw buffer for the next frame.
        // SAFETY: The context is current, as required by the contract for this method. Also,
        // `self.draw_buffer` is a valid framebuffer object.
        unsafe {
            gl::BindFramebuffer(gl::FRAMEBUFFER, self.draw_buffer);
        }

        // Fetch the native file descriptor from the gpu_fence.
        let kms_in_fence_fd = if let Some(gpu_fence) = gpu_fence {
            // SAFETY: gpu_fence is a valid EGL sync object created above.
            unsafe { self.get_kms_in_fence_fd(gpu_fence) }
        } else {
            log::error!("Failed to create GPU fence sync object!");
            None
        };

        // Update metrics.
        self.metrics.buffer_swap();

        // Set up 64-bit file descriptors for the next frame's "out-fence" and "retire-fence"
        // from the display hardware. This ensures the kernel has 8 bytes of "landing space" for
        // the write, preventing stack corruption. We use !0u64 as a sentinel.
        let mut out_fence_fd_64: u64 = !0;
        let mut retire_fence_fd_64: u64 = !0;

        // Queue a page flip on the GBM device.
        let flip_span = tracing::info_span!("page_flip").entered();
        let atomic_req = self.create_page_flip_request(
            self.buffers[self.render_index].drm_buffer_handle,
            kms_in_fence_fd.as_ref().map(|fd| fd.as_raw_fd()),
            &mut out_fence_fd_64,
            &mut retire_fence_fd_64,
        );

        if let Err(e) = self
            .gbm_device_ref
            .lock()
            .unwrap()
            .atomic_commit(AtomicCommitFlags::NONBLOCK, atomic_req)
        {
            log::error!("Failed to swap buffers: {:?}", e);
            return false;
        }
        drop(flip_span);

        // Close the in-fence file descriptor (note that this is done automatically by the
        // OwnedFd wrapper if the atomic_commit fails).
        drop(kms_in_fence_fd);

        // Extract the new KMS fence. The atomic commit returns a fence that signals when the
        // buffer being replaced (self.front_index) has been released by the hardware and is
        // safe to reuse for rendering.
        // SAFETY: This is only called after a successful atomic commit.
        self.crtc_fence = unsafe { self.extract_kms_fence(out_fence_fd_64, retire_fence_fd_64) };

        if self.crtc_fence.is_some() {
            log::trace!("Sync: Assigned new release fence to CRTC");
        }

        // Rotate buffers.
        self.front_index = self.render_index;
        self.render_index = (self.render_index + 1) % NUM_BUFFERS;

        true
    }

    // SAFETY: The Display maintained by the context is held in an Arc, which will only be
    // dropped when all contexts relying on that display are also dropped. Hence, the
    // returned HarGlDisplay will be valid for at least as long as this context is valid.
    fn get_egl_display(&self) -> Option<har_platform_api::looper::HarGlDisplay> {
        // SAFETY: The HarGlDisplay is created from the same display used by the context and
        // will be valid for at least as long as this context is valid.
        Some(unsafe {
            har_platform_api::looper::HarGlDisplay::from_ptr(self.display.as_egl_display().as_ptr())
        })
    }
}

impl HarGlContext for HarDirectRenderingContext {
    /// Gets the display width the context is initialized with.
    fn width(&self) -> u32 {
        self.mode.size().0 as u32
    }

    /// Gets the display height the context is initialized with.
    fn height(&self) -> u32 {
        self.mode.size().1 as u32
    }

    /// Gets stats (FPS & latency) of the rendering context.
    fn stats(&self) -> Option<HarGlStats> {
        self.metrics.stats()
    }
}

impl Drop for HarDirectRenderingContext {
    fn drop(&mut self) {
        let egl_display = self.display.as_egl_display();
        match EGL.make_current(egl_display, None, None, None) {
            Ok(()) => {}
            Err(error) => log::error!("Failed to clear current OpenGL ES context, {}", error),
        }

        if let Some(sync) = self.crtc_fence.take() {
            // SAFETY: The EGL display and sync object are valid.
            unsafe {
                if let Err(e) = EGL.destroy_sync(egl_display, sync) {
                    log::error!("Failed to destroy crtc sync object: {:?}", e);
                }
            }
        }

        match EGL.destroy_context(egl_display, self.egl_context) {
            Ok(()) => {}
            Err(error) => log::error!("Failed to destroy OpenGL ES Context, {}", error),
        }
        for buf in &self.buffers {
            EGL.destroy_image(egl_display, buf.egl_image).expect("Failed to destroy EGLImage");
            match self.gbm_device_ref.lock() {
                Ok(gbm_device) => {
                    // Destroy the framebuffer associated with this buffer.
                    match gbm_device.destroy_framebuffer(buf.drm_buffer_handle) {
                        Ok(()) => {}
                        Err(error) => log::error!("Failed to destroy frame buffer, {}", error),
                    }
                }
                Err(error) => log::error!("Failed to lock gbm_device for cleanup: {}", error),
            }
        }

        // Final kernel-side cleanup.
        if let Some(blob) = self.plane_props.mode_blob.take() {
            if let Ok(gbm_device) = self.gbm_device_ref.lock() {
                if let Err(e) = gbm_device.destroy_property_blob(blob) {
                    log::error!("Failed to destroy mode property blob: {:?}", e);
                }
            }
        }
    }
}

/// Creates a (possibly multisample) offscreen framebuffer for drawing.
///
/// # Safety
///
/// An instance of this context must be current on the calling thread.
unsafe fn create_offscreen_framebuffer(
    width: u32,
    height: u32,
    samples: u32,
    gl_format: gl::types::GLenum,
) -> Result<GLuint, HarGlError> {
    let mut fbo: GLuint = 0;
    // SAFETY: The function's contract requires a current context. `gl::GenFramebuffers`
    // generates a new framebuffer object, and `gl::BindFramebuffer` makes it the active
    // target. `fbo` is a valid mutable pointer for the output.
    unsafe {
        gl::GenFramebuffers(1, &mut fbo);
        gl::BindFramebuffer(gl::FRAMEBUFFER, fbo);
    }

    let mut color_rb: GLuint = 0;
    // SAFETY: The function's contract requires a current context. `gl::GenRenderbuffers`
    // generates a new renderbuffer object, and `gl::BindRenderbuffer` makes it the active
    // one. `color_rb` is a valid mutable pointer for the output.
    unsafe {
        gl::GenRenderbuffers(1, &mut color_rb);
        gl::BindRenderbuffer(gl::RENDERBUFFER, color_rb);
    }

    // SAFETY: The function's contract requires a current context. This block allocates
    // storage for the color renderbuffer and attaches it to the currently bound
    // framebuffer. The parameters (`samples`, `width`, `height`) are validated or controlled
    // internally.
    unsafe {
        if samples > 1 {
            gl::RenderbufferStorageMultisample(
                gl::RENDERBUFFER,
                samples as i32,
                gl_format,
                width as i32,
                height as i32,
            );
        } else {
            gl::RenderbufferStorage(gl::RENDERBUFFER, gl_format, width as i32, height as i32);
        }
        gl::FramebufferRenderbuffer(
            gl::FRAMEBUFFER,
            gl::COLOR_ATTACHMENT0,
            gl::RENDERBUFFER,
            color_rb,
        );
        gl::BindRenderbuffer(gl::RENDERBUFFER, 0);
    }

    let mut depth_stencil_rb: gl::types::GLuint = 0;
    // SAFETY: The function's contract requires a current context. `gl::GenRenderbuffers`
    // generates a new renderbuffer object, and `gl::BindRenderbuffer` makes it the active
    // one. `depth_stencil_rb` is a valid mutable pointer for the output.
    unsafe {
        gl::GenRenderbuffers(1, &mut depth_stencil_rb);
        gl::BindRenderbuffer(gl::RENDERBUFFER, depth_stencil_rb);
    }

    // SAFETY: The function's contract requires a current context. This block allocates
    // storage for the depth/stencil renderbuffer and attaches it to the currently bound
    // framebuffer. The parameters are validated or controlled internally.
    unsafe {
        if samples > 1 {
            gl::RenderbufferStorageMultisample(
                gl::RENDERBUFFER,
                samples as i32,
                gl::DEPTH24_STENCIL8,
                width as i32,
                height as i32,
            );
        } else {
            gl::RenderbufferStorage(
                gl::RENDERBUFFER,
                gl::DEPTH24_STENCIL8,
                width as i32,
                height as i32,
            );
        }
        gl::FramebufferRenderbuffer(
            gl::FRAMEBUFFER,
            gl::DEPTH_ATTACHMENT,
            gl::RENDERBUFFER,
            depth_stencil_rb,
        );
        gl::FramebufferRenderbuffer(
            gl::FRAMEBUFFER,
            gl::STENCIL_ATTACHMENT,
            gl::RENDERBUFFER,
            depth_stencil_rb,
        );
        gl::BindRenderbuffer(gl::RENDERBUFFER, 0);
    }

    // SAFETY: The function's contract requires a current context. This call checks the
    // completeness of the framebuffer that was just configured.
    unsafe {
        verify_framebuffer_complete()?;
    }
    Ok(fbo)
}

/// Creates a GBM Buffer and a connected GL framebuffer object and EGLImage.
///
/// # Safety
///
/// An instance of this context must be current on the calling thread.
unsafe fn create_buffer_set(
    gbm_device: &GbmDevice,
    mode: &DrmMode,
    egl_display: &khronos_egl::Display,
    color_format: gbm::Format,
    add_fb2_modifiers_supported: bool,
) -> Result<HarDirectRenderingBufferSet, HarGlError> {
    let gbm_buffer = create_gbm_buffer(gbm_device, mode, color_format)?;

    let drm_buffer_handle = if add_fb2_modifiers_supported {
        let modifiers = gbm_buffer.modifier();
        let fb_cmd2_flags = match modifiers {
            Ok(_) => FbCmd2Flags::MODIFIERS,
            Err(_) => FbCmd2Flags::empty(),
        };
        gbm_device.add_planar_framebuffer(&gbm_buffer, fb_cmd2_flags)?
    } else {
        gbm_device.add_framebuffer(&gbm_buffer, 32, 32)?
    };
    // SAFETY: The function's contract requires a current context. `bind_egl_image` is called
    // within this `unsafe` block, and its own safety relies on the context being current.
    // This is a valid assumption as per the function's contract.
    let (gl_buffer, egl_image) = unsafe { bind_egl_image(egl_display, &gbm_buffer)? };
    Ok(HarDirectRenderingBufferSet { drm_buffer_handle, gl_buffer, egl_image })
}

/// Creates a GBM BufferObject to serve as a framebuffer for the GBM device.
fn create_gbm_buffer(
    gbm_device: &GbmDevice,
    mode: &DrmMode,
    color_format: gbm::Format,
) -> Result<gbm::BufferObject<()>, HarGlError> {
    let (width, height) = mode.size();
    Ok(gbm_device.create_buffer_object::<()>(
        width.into(),
        height.into(),
        color_format,
        gbm::BufferObjectFlags::SCANOUT | gbm::BufferObjectFlags::RENDERING,
    )?)
}

/// Binds an EGLImage to the provided GBM framebuffer, so that rendering to GL
/// outputs to the framebuffer.
///
/// Returns the OpenGL framebuffer object handle and the EGLImage that are
/// bound to `gbm_buffer`.
///
/// # Safety
///
/// An instance of this context must be valid and current on the calling thread.
unsafe fn bind_egl_image(
    egl_display: &khronos_egl::Display,
    gbm_buffer: &gbm::BufferObject<()>,
) -> Result<(GLuint, khronos_egl::Image), HarGlError> {
    let gbm_buffer_fd = gbm_buffer
        .fd_for_plane(0)
        .map_err(HarGlError::prefixed_with("Failed to create FD for GBM Buffer plane 0"))?;
    #[rustfmt::skip]
    let image_attribs = [
        khronos_egl::WIDTH as Attrib, gbm_buffer.width()? as Attrib,
        khronos_egl::HEIGHT as Attrib, gbm_buffer.height()? as Attrib,
        LINUX_DRM_FOURCC_EXT as Attrib, gbm_buffer.format()? as Attrib,
        EGL_DMA_BUF_PLANE0_FD_EXT as Attrib, gbm_buffer_fd.as_raw_fd() as Attrib,
        EGL_DMA_BUF_PLANE0_OFFSET_EXT as Attrib, gbm_buffer.offset(0)? as Attrib,
        EGL_DMA_BUF_PLANE0_PITCH_EXT as Attrib, gbm_buffer.stride_for_plane(0)? as Attrib,
        khronos_egl::NONE as Attrib,
    ];
    let egl_image = EGL
        .create_image(
            *egl_display,
            // SAFETY: `khronos_egl::NO_CONTEXT` is a well-defined constant representing a null
            // handle, which is a valid value for this EGL function call. It is not an
            // arbitrary pointer.
            unsafe { khronos_egl::Context::from_ptr(khronos_egl::NO_CONTEXT) },
            LINUX_DMA_BUF_EXT,
            // SAFETY: A null pointer is a valid value for a client buffer in EGL when creating
            // an image from a DMA buffer, as the buffer is specified via attributes.
            unsafe { khronos_egl::ClientBuffer::from_ptr(std::ptr::null_mut()) },
            &image_attribs,
        )
        .map_err(HarGlError::prefixed_with(
            "Failed to create EGLImage (try running with EGL_LOG_LEVEL=debug)",
        ))?;
    drop(gbm_buffer_fd); // FD ownership taken over by EGL.

    let mut texture_id: GLuint = 0;
    // SAFETY: The function's contract requires a current context. This block generates a
    // texture, binds it, and then associates it with the EGLImage. `texture_id` is a
    // valid pointer for the output, and `egl_image` is a valid handle.
    unsafe {
        gl::GenTextures(1, &mut texture_id);
        gl::BindTexture(gl::TEXTURE_2D, texture_id);
        GLEXT.egl_image_target_texture_2d_oes(gl::TEXTURE_2D, egl_image);
        gl::BindTexture(gl::TEXTURE_2D, 0);
    }

    let mut gl_fb_id: GLuint = 0;
    // SAFETY: The function's contract requires a current context. This block generates a
    // framebuffer, binds it, and attaches the previously created texture to it.
    // `gl_fb_id` and `texture_id` are valid handles.
    unsafe {
        gl::GenFramebuffers(1, &mut gl_fb_id);
        gl::BindFramebuffer(gl::FRAMEBUFFER, gl_fb_id);
        gl::FramebufferTexture2D(
            gl::FRAMEBUFFER,
            gl::COLOR_ATTACHMENT0,
            gl::TEXTURE_2D,
            texture_id,
            0,
        );
    }

    // SAFETY: The function's contract requires a current context. This call ensures the
    // framebuffer is properly configured before it is used.
    unsafe {
        verify_framebuffer_complete()?;
    }
    Ok((gl_fb_id, egl_image))
}

/// Verifies that the current framebuffer bound to the gl::FRAMEBUFFER target
/// (if any) is complete, or returns an error.
///
/// # Safety
///
/// An instance of this context must be valid and current on the calling thread.
unsafe fn verify_framebuffer_complete() -> Result<(), HarGlError> {
    // SAFETY: The function's contract requires a current context.
    // `gl::CheckFramebufferStatus` is a read-only call that checks the state of the
    // currently bound framebuffer, which is safe.
    let framebuffer_status = unsafe { gl::CheckFramebufferStatus(gl::FRAMEBUFFER) };
    if framebuffer_status != gl::FRAMEBUFFER_COMPLETE {
        return Err(HarGlError::new(
            ErrorKind::Gl,
            format!("Created GL Framebuffer is incomplete, status: {}", framebuffer_status),
        ));
    }
    Ok(())
}

// Loads and binds the OpenGL function pointers required by this context.
fn load_gl_fns() {
    gl::BindFramebuffer::load_with(get_gl_proc_address);
    gl::BindRenderbuffer::load_with(get_gl_proc_address);
    gl::BindTexture::load_with(get_gl_proc_address);
    gl::BlitFramebuffer::load_with(get_gl_proc_address);
    gl::CheckFramebufferStatus::load_with(get_gl_proc_address);
    gl::Flush::load_with(get_gl_proc_address);
    gl::Finish::load_with(get_gl_proc_address);
    gl::FramebufferTexture2D::load_with(get_gl_proc_address);
    gl::FramebufferRenderbuffer::load_with(get_gl_proc_address);
    gl::GenFramebuffers::load_with(get_gl_proc_address);
    gl::GenTextures::load_with(get_gl_proc_address);
    gl::GetError::load_with(get_gl_proc_address);
    gl::GetString::load_with(get_gl_proc_address);
    gl::GenRenderbuffers::load_with(get_gl_proc_address);
    gl::RenderbufferStorage::load_with(get_gl_proc_address);
    gl::RenderbufferStorageMultisample::load_with(get_gl_proc_address);
    gl::Viewport::load_with(get_gl_proc_address);
}

// GL_BGRA8_EXT is the sized internal format from GL_EXT_texture_format_BGRA8888.
// See: https://registry.khronos.org/OpenGL/extensions/EXT/EXT_texture_format_BGRA8888.txt
const GL_BGRA8_EXT: gl::types::GLenum = 0x93A1;

// Converts a GBM format to a GL format enum.
// Note: When using BGRA formats, we assume the required OpenGL extensions
// (e.g., GL_EXT_texture_format_BGRA8888) are available on the target system.
fn gbm_to_gl_color_format(gbm_format: gbm::Format) -> gl::types::GLenum {
    match gbm_format {
        gbm::Format::Xrgb8888 | gbm::Format::Argb8888 => GL_BGRA8_EXT,
        gbm::Format::Abgr8888 | gbm::Format::Xbgr8888 => gl::RGBA8,
        _ => {
            log::warn!(
                "Unsupported GBM format {:?}, defaulting to gl::RGBA8 for offscreen buffer",
                gbm_format
            );
            gl::RGBA8
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_gbm_to_gl_color_format() {
        assert_eq!(gbm_to_gl_color_format(gbm::Format::Xrgb8888), GL_BGRA8_EXT);
        assert_eq!(gbm_to_gl_color_format(gbm::Format::Argb8888), GL_BGRA8_EXT);
        assert_eq!(gbm_to_gl_color_format(gbm::Format::Abgr8888), gl::RGBA8);
        assert_eq!(gbm_to_gl_color_format(gbm::Format::Xbgr8888), gl::RGBA8);
        // Test fallback
        assert_eq!(gbm_to_gl_color_format(gbm::Format::Rgb888), gl::RGBA8);
    }
}
