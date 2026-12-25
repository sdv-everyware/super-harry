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

//! A command-line utility that allows capturing screenshots by grabbing them directly from DRM
//! framebuffers.
//!
//! This approach is similar to what ffmpeg's "kmsgrab" [1] does, and boils down to:
//!
//! 1. Open a DRM device /dev/dri/card*.
//! 2. Enumerate all DRM planes [2] known to the DRM device. Each connected display will have at
//!    least one plane - the primary one.
//! 3. For each found plane:
//!    3.1. Get its associated DRM framebuffer if one exists; and the framebuffer's current DRM buffer.
//!    3.2. The DRM buffer contains pixel data that we care about. We turn the buffer handle into a
//!    DMA-BUF file descriptor (AKA "PRIME fd").
//!    3.3. Wrap the DMA-BUF fd into a GBM buffer object.
//!    3.4. mmap the GBM buffer object contents into userspace memory.
//!    3.5. Signal to the kernel that we're going to access the DMA-BUF memory by issuing a
//!    DMA_BUF_IOCTL_SYNC [3].
//!    3.6. Read the buffer data from mmap'ed memory.
//!    3.7. Signal to the kernel that we're not going to access the DMA-BUF any more with another
//!    DMA_BUF_IOCTL_SYNC.
//!
//! [1] https://github.com/FFmpeg/FFmpeg/blob/master/libavdevice/kmsgrab.c
//! [2] https://www.kernel.org/doc/html/v4.15/gpu/drm-kms.html
//! [3] https://docs.kernel.org/driver-api/dma-buf.html#cpu-access-to-dma-buffer-objects

use anyhow::{bail, Result};
use std::sync::OnceLock;

#[cfg(target_os = "android")]
use anyhow::Context;

#[cfg(target_os = "android")]
pub use drm::buffer::DrmFourcc;

/// A mock for DrmFourcc for non-Android environments.
#[cfg(not(target_os = "android"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum DrmFourcc {
    /// ARGB 8:8:8:8
    Argb8888,
    /// XRGB 8:8:8:8
    Xrgb8888,
    /// Other format.
    Other(u32),
}

#[cfg(target_os = "android")]
use drm::control::Device as ControlDevice;
#[cfg(target_os = "android")]
use drm::control::{framebuffer, PlaneType};
#[cfg(target_os = "android")]
use drm::Device as DrmDevice;
#[cfg(target_os = "android")]
use std::cell::RefCell;
#[cfg(target_os = "android")]
use std::ffi::c_void;
use std::os::fd::OwnedFd;
#[cfg(target_os = "android")]
use std::os::fd::{AsFd, BorrowedFd};
use std::path::Path;
#[cfg(target_os = "android")]
use std::path::PathBuf;
#[cfg(target_os = "android")]
use std::time::{SystemTime, UNIX_EPOCH};

/// Represents a rectangular region on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Rect {
    /// X coordinate of the top-left corner.
    pub x: u32,
    /// Y coordinate of the top-left corner.
    pub y: u32,
    /// Width of the rectangle.
    pub width: u32,
    /// Height of the rectangle.
    pub height: u32,
}

/// drm::Device implementation required by drm/gbm crates.
#[cfg(target_os = "android")]
#[derive(Debug)]
pub struct Card(std::fs::File);

#[cfg(target_os = "android")]
impl std::os::unix::io::AsFd for Card {
    fn as_fd(&self) -> std::os::unix::io::BorrowedFd<'_> {
        self.0.as_fd()
    }
}

#[cfg(target_os = "android")]
impl Card {
    /// Open a DRM device.
    pub fn open(path: &Path) -> Result<Self> {
        let mut options = std::fs::OpenOptions::new();
        options.read(true);
        options.write(true);
        Ok(Card(options.open(path).with_context(|| format!("failed to open {}", path.display()))?))
    }
}

#[cfg(target_os = "android")]
impl drm::Device for Card {}
#[cfg(target_os = "android")]
impl drm::control::Device for Card {}

/// DRM_IOCTL_SET_MASTER implementation for rustix ioctl.
#[cfg(target_os = "android")]
pub struct IoctlDrmSetMaster;

// SAFETY:
// * DRM_IOCTL_SET_MASTER is defined in linux userapi headers as `_IO('d', 0x1e)`.
// * It does not take any arguments and does not return data.
#[cfg(target_os = "android")]
unsafe impl rustix::ioctl::Ioctl for IoctlDrmSetMaster {
    type Output = ();

    const IS_MUTATING: bool = false;

    fn opcode(&self) -> rustix::ioctl::Opcode {
        rustix::ioctl::opcode::none(b'd', 0x1e)
    }

    fn as_ptr(&mut self) -> *mut c_void {
        std::ptr::null_mut()
    }

    // Not used, this is just to satisfy the trait as the ioctl returns no data.
    unsafe fn output_from_ptr(
        _: i32,
        _: *mut std::ffi::c_void,
    ) -> std::result::Result<<Self as rustix::ioctl::Ioctl>::Output, rustix::io::Errno> {
        Ok(())
    }
}

/// DRM_IOCTL_DROP_MASTER implementation for rustix ioctl.
#[cfg(target_os = "android")]
pub struct IoctlDrmDropMaster;

// SAFETY:
// * DRM_IOCTL_DROP_MASTER is defined in linux userapi headers as `_IO('d', 0x1f)`.
// * It does not take any arguments and does not return data.
#[cfg(target_os = "android")]
unsafe impl rustix::ioctl::Ioctl for IoctlDrmDropMaster {
    type Output = ();

    const IS_MUTATING: bool = false;

    fn opcode(&self) -> rustix::ioctl::Opcode {
        rustix::ioctl::opcode::none(b'd', 0x1f)
    }

    fn as_ptr(&mut self) -> *mut c_void {
        std::ptr::null_mut()
    }

    // Not used, this is just to satisfy the trait as the ioctl returns no data.
    unsafe fn output_from_ptr(
        _: i32,
        _: *mut std::ffi::c_void,
    ) -> std::result::Result<<Self as rustix::ioctl::Ioctl>::Output, rustix::io::Errno> {
        Ok(())
    }
}

/// A scoped guard that ensures DRM master status for a specific duration.
#[cfg(target_os = "android")]
pub struct DrmMasterGuard<'a> {
    fd: BorrowedFd<'a>,
}

#[cfg(target_os = "android")]
impl<'a> DrmMasterGuard<'a> {
    /// Attempt to become DRM master for the given file descriptor.
    pub fn new(fd: BorrowedFd<'a>) -> Self {
        // SAFETY: The ioctl definition is verified.
        // We log a warning if we fail to become master, as we might still
        // be able to proceed if we have CAP_SYS_ADMIN, but it's important to know.
        unsafe {
            if let Err(e) = rustix::ioctl::ioctl(fd, IoctlDrmSetMaster) {
                log::warn!(
                    "Failed to set DRM master: {}. Proceeding anyway (may require CAP_SYS_ADMIN).",
                    e
                );
            }
        }
        Self { fd }
    }
}

#[cfg(target_os = "android")]
impl<'a> Drop for DrmMasterGuard<'a> {
    fn drop(&mut self) {
        // SAFETY: The ioctl definition is verified.
        unsafe {
            let _ = rustix::ioctl::ioctl(self.fd, IoctlDrmDropMaster);
        }
    }
}

/// DMA_BUF_IOCTL_SYNC implementation for rustix ioctl.
#[cfg(target_os = "android")]
pub struct IoctlDmaBufSync(dmabuf_bindgen::dma_buf_sync);

bitflags::bitflags! {
    /// Flags for `DMA_BUF_IOCTL_SYNC`.
    pub struct DmaBufSyncFlags: u64 {
        // These are just the flags we use
        /// Start the DMA access.
        #[cfg(target_os = "android")]
        const START = dmabuf_bindgen::DMA_BUF_SYNC_START as u64;
        /// End the DMA access.
        #[cfg(target_os = "android")]
        const END = dmabuf_bindgen::DMA_BUF_SYNC_END as u64;
        /// Read from the DMA buffer.
        #[cfg(target_os = "android")]
        const READ = dmabuf_bindgen::DMA_BUF_SYNC_READ as u64;

        /// Start (Mock)
        #[cfg(not(target_os = "android"))]
        const START = 0x1;
        /// End (Mock)
        #[cfg(not(target_os = "android"))]
        const END = 0x2;
        /// Read (Mock)
        #[cfg(not(target_os = "android"))]
        const READ = 0x4;
    }
}

#[cfg(target_os = "android")]
impl IoctlDmaBufSync {
    /// Create a new `IoctlDmaBufSync` struct.
    pub fn new(flags: DmaBufSyncFlags) -> Self {
        IoctlDmaBufSync(dmabuf_bindgen::dma_buf_sync { flags: flags.bits() })
    }
}

// SAFETY:
// * DMA_BUF_IOCTL_SYNC is defined in linux userapi headers [1] as
//  `_IOW(DMA_BUF_BASE, 0, struct dma_buf_sync)`.
// * DMA_BUF_IOCTL_SYNC takes `struct dma_buf_sync` as an input argument, and does not return data.
// * flags passed through dma_buf_sync struct are verified by DmaBufSyncFlags enum.
// * DMA_BUF_IOCTL_SYNC may mutate mmap'ed data (IS_MUTATING == true)
//
// [1] https://cs.android.com/android/platform/superproject/main/+/main:bionic/libc/kernel/uapi/linux/dma-buf.h;l=29;drc=180edefbd287c39caeb9d48784a9a10ac35f3636
#[cfg(target_os = "android")]
unsafe impl rustix::ioctl::Ioctl for IoctlDmaBufSync {
    type Output = ();

    const IS_MUTATING: bool = true;

    fn opcode(&self) -> rustix::ioctl::Opcode {
        rustix::ioctl::opcode::write::<dmabuf_bindgen::dma_buf_sync>(
            dmabuf_bindgen::DMA_BUF_BASE,
            0,
        )
    }

    fn as_ptr(&mut self) -> *mut c_void {
        &mut self.0 as *mut _ as *mut c_void
    }

    // Not used, this is just to satisfy the trait
    unsafe fn output_from_ptr(
        _: i32,
        _: *mut std::ffi::c_void,
    ) -> std::result::Result<<Self as rustix::ioctl::Ioctl>::Output, rustix::io::Errno> {
        Ok(())
    }
}

/// A scoped guard that ensures mmap'ed DMA-BUF read coherency.
pub struct DmaBufSync {
    /// The file descriptor of the DMA buffer.
    pub fd: OwnedFd,
}

impl DmaBufSync {
    /// Create a new `DmaBufSync` guard.
    pub fn new(dmabuf_fd: OwnedFd) -> Result<Self> {
        // SAFETY:
        // * fd is a valid DRM device file descriptor.
        // * IoctlDmaBufSync definition is verified.
        #[cfg(target_os = "android")]
        unsafe {
            if let Err(e) = rustix::ioctl::ioctl(
                dmabuf_fd.as_fd(),
                IoctlDmaBufSync::new(DmaBufSyncFlags::START | DmaBufSyncFlags::READ),
            ) {
                log::error!("DMA_BUF_IOCTL_SYNC START failed: {}", e);
                return Err(e.into());
            }
        }
        Ok(Self { fd: dmabuf_fd })
    }
}

impl Drop for DmaBufSync {
    fn drop(&mut self) {
        // SAFETY:
        // * fd was verified to be a valid DRM device file descriptor on DmaBufSync construction.
        // * IoctlDmaBufSync definition is verified.
        //
        // Return value intentionally ignored, we can't propagate it from the destructor.
        #[cfg(target_os = "android")]
        let _ = {
            // SAFETY: The ioctl is verified and the FD is valid.
            if let Err(e) = unsafe {
                rustix::ioctl::ioctl(
                    self.fd.as_fd(),
                    IoctlDmaBufSync::new(DmaBufSyncFlags::END | DmaBufSyncFlags::READ),
                )
            } {
                log::error!("DMA_BUF_IOCTL_SYNC END failed: {}", e);
            }
            Ok::<(), anyhow::Error>(())
        };
    }
}

// Switch pixel data from RGBA to BGRA byte order (forced rebuild).
#[allow(dead_code)]
fn bgra_from_rgba(pixels: &[u8]) -> Vec<u8> {
    pixels.chunks(4).flat_map(|pix| [pix[2], pix[1], pix[0], pix[3]]).collect()
}

// Reverse the row order of pixel data.
//
// row_size_bytes is the size, in bytes, of a single row within the pixels buffer.
// The function assumes no padding after each row.
#[allow(dead_code)]
fn topdown_to_bottomup(pixels: &[u8], row_size_bytes: usize) -> Vec<u8> {
    pixels.chunks(row_size_bytes).rev().flatten().copied().collect()
}

// Round `value` up to the next multiple of `multiple_of`.
#[allow(dead_code)]
fn next_multiple_of(value: usize, multiple_of: usize) -> usize {
    value.div_ceil(multiple_of) * multiple_of
}

// Zero-pad every `row_size_bytes`-long chunk of `pixels` to ensure its length is a multiple of
// `multiple_of_bytes`.
#[allow(dead_code)]
fn pad_rows_to_multiple_of(
    pixels: &[u8],
    row_size_bytes: usize,
    multiple_of_bytes: usize,
) -> Vec<u8> {
    let new_row_size = next_multiple_of(row_size_bytes, multiple_of_bytes);

    pixels
        .chunks(row_size_bytes)
        .flat_map(|row| {
            let mut row = Vec::from(row);
            row.resize(new_row_size, 0);
            row
        })
        .collect()
}

#[cfg(target_os = "android")]
const BITMAP_FILE_HEADER_SIZE: usize = 14;
#[cfg(target_os = "android")]
const BITMAP_INFO_HEADER_SIZE: usize = 40;
#[cfg(target_os = "android")]
const TOTAL_BITMAP_HEADER_SIZE: usize = BITMAP_FILE_HEADER_SIZE + BITMAP_INFO_HEADER_SIZE;

#[allow(dead_code)]
fn transpose_slice<T, E, const N: usize>(slice: [Result<T, E>; N]) -> Result<[T; N], E> {
    let mut result: [Option<T>; N] = std::array::from_fn(|_| None);
    for (idx, elem) in slice.into_iter().enumerate() {
        result[idx] = Some(elem?);
    }
    Ok(result.map(|e| e.unwrap()))
}

/// Checks whether any ROI intersects the framebuffer dimensions (or if rois is empty).
pub fn rois_intersect_framebuffer(rois: &[Rect], width: u32, height: u32) -> bool {
    rois.is_empty() || rois.iter().any(|roi| roi.x < width && roi.y < height)
}

/// Clamps ROI dimensions to framebuffer bounds. Returns None if the ROI is completely
/// out of bounds or if either clamped dimension is zero.
pub fn clamp_roi_dimensions(roi: &Rect, width: u32, height: u32) -> Option<(u32, u32)> {
    if roi.x >= width || roi.y >= height {
        return None;
    }
    let clamped_w = roi.width.min(width.saturating_sub(roi.x));
    let clamped_h = roi.height.min(height.saturating_sub(roi.y));
    if clamped_w == 0 || clamped_h == 0 {
        None
    } else {
        Some((clamped_w, clamped_h))
    }
}

#[allow(dead_code)]
fn check_rois_fit(width: u32, height: u32, rois: &[Rect]) -> bool {
    for roi in rois {
        let max_x = match roi.x.checked_add(roi.width) {
            Some(x) => x,
            None => return false,
        };
        let max_y = match roi.y.checked_add(roi.height) {
            Some(y) => y,
            None => return false,
        };
        if max_x > width || max_y > height {
            return false;
        }
    }
    true
}

/// Represents a captured display buffer with its metadata.
#[derive(Debug, Clone)]
pub struct DisplayBuffer {
    /// The raw pixel data of the buffer.
    data: Vec<u8>,
    /// The width of the buffer in pixels.
    width: usize,
    /// The height of the buffer in pixels.
    height: usize,
    /// The pixel format of the buffer.
    pixel_format: DrmFourcc,
    /// The ROI this buffer represents, if any.
    roi: Option<Rect>,
    /// The ID of the DRM plane this buffer came from.
    plane_id: u32,
    /// `channel_sums()`, once it was asked for. The pixels do not change after the capture.
    channel_sums: OnceLock<[Vec<u64>; 4]>,
}

impl DisplayBuffer {
    /// Create a new DisplayBuffer manually (for testing or simulation).
    pub fn new(
        data: Vec<u8>,
        width: usize,
        height: usize,
        pixel_format: DrmFourcc,
        roi: Option<Rect>,
        plane_id: u32,
    ) -> Self {
        Self { data, width, height, pixel_format, roi, plane_id, channel_sums: OnceLock::new() }
    }

    /// For red, green, blue and alpha the sums over the rectangles from the top left corner (an
    /// integral image): the entry `y * (width + 1) + x` has the sum over the `y` rows above and
    /// the `x` columns to the left.
    ///
    /// They are computed once for a buffer, whichever of the telltales' searches asks first.
    pub fn channel_sums(&self) -> &[Vec<u64>; 4] {
        self.channel_sums.get_or_init(|| {
            let bytes = match self.pixel_format {
                DrmFourcc::Argb8888 | DrmFourcc::Xrgb8888 => [2, 1, 0, 3],
                _ => [0, 1, 2, 3],
            };
            bytes.map(|byte| self.sums_of(byte))
        })
    }

    /// The sums of one byte of each pixel.
    fn sums_of(&self, byte: usize) -> Vec<u64> {
        let stride = self.width + 1;
        let mut sums = vec![0; stride * (self.height + 1)];
        for y in 0..self.height {
            let (above, row) = sums.split_at_mut((y + 1) * stride);
            let above = &above[y * stride + 1..];
            let pixels = &self.data[y * self.width * 4..(y + 1) * self.width * 4];
            let mut in_row = 0;
            for ((sum, above), pixel) in
                row[1..stride].iter_mut().zip(above).zip(pixels.chunks_exact(4))
            {
                in_row += u64::from(pixel[byte]);
                *sum = above + in_row;
            }
        }
        sums
    }

    /// Returns the raw pixel data of the buffer.
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// Returns the ROI this buffer represents, if any.
    pub fn roi(&self) -> Option<Rect> {
        self.roi
    }

    /// Returns the ID of the DRM plane this buffer came from.
    pub fn plane_id(&self) -> u32 {
        self.plane_id
    }

    /// Returns the width of the buffer in pixels.
    pub fn width(&self) -> usize {
        self.width
    }

    /// Returns the height of the buffer in pixels.
    pub fn height(&self) -> usize {
        self.height
    }

    /// Returns the pixel format of the buffer.
    pub fn pixel_format(&self) -> DrmFourcc {
        self.pixel_format
    }
}

/// A persistent session for capturing screen buffers.
pub struct Screencapper {
    #[cfg(target_os = "android")]
    device: gbm::Device<Card>,
    #[cfg(target_os = "android")]
    type_prop: Option<drm::control::property::Handle>,
    #[cfg(target_os = "android")]
    #[allow(dead_code)]
    logged_out_of_bounds_planes: RefCell<std::collections::HashSet<u32>>,
}

impl Screencapper {
    /// Create a new `Screencapper` session for the given DRM device path.
    pub fn new(device_path: &Path) -> Result<Self> {
        #[cfg(target_os = "android")]
        {
            let card = Card::open(device_path)
                .with_context(|| format!("failed to open drm device {}", device_path.display()))?;

            let device = gbm::Device::new(card).with_context(|| {
                format!("failed to create gbm device for {}", device_path.display())
            })?;
            device
                .set_client_capability(drm::ClientCapability::UniversalPlanes, true)
                .with_context(|| {
                    format!(
                        "failed to enable universal planes capability on {}",
                        device_path.display()
                    )
                })?;

            let type_prop = {
                let planes = device.plane_handles().context("failed to get planes")?;
                let mut found_prop = None;
                if let Some(&plane_handle) = planes.first() {
                    let props =
                        device.get_properties(plane_handle).context("failed to get properties")?;
                    let (handles, _values) = props.as_props_and_values();
                    for &h in handles {
                        if let Ok(info) = device.get_property(h) {
                            if info.name().to_str().unwrap_or("") == "type" {
                                found_prop = Some(h);
                                break;
                            }
                        }
                    }
                }
                found_prop
            };

            Ok(Self {
                device,
                type_prop,
                logged_out_of_bounds_planes: RefCell::new(std::collections::HashSet::new()),
            })
        }

        #[cfg(not(target_os = "android"))]
        {
            let _ = device_path;
            bail!("Screencapper is only supported on Android with DRM/GBM")
        }
    }

    /// Capture the contents of the DRM framebuffer `fb_handle`,
    /// optionally within specific Regions of Interest (ROIs).
    ///
    /// This method is now internal as it requires pre-exported DMA-BUF FDs.
    #[cfg(target_os = "android")]
    #[allow(clippy::too_many_arguments)]
    fn capture_framebuffer_internal(
        &self,
        plane_id: u32,
        fb_format: DrmFourcc,
        width: u32,
        height: u32,
        pitches: [i32; 4],
        modifier: gbm::Modifier,
        dmabuf_fds: [Option<OwnedFd>; 4],
        bytes_per_pixel: usize,
        rois: &[Rect],
        _is_primary: bool,
    ) -> Result<Vec<DisplayBuffer>> {
        if !rois_intersect_framebuffer(rois, width, height) {
            return Ok(Vec::new());
        }

        let mut results = Vec::new();

        let num_planes: u32 = dmabuf_fds.iter().filter(|opt| opt.is_some()).count().try_into()?;
        let borrowed_dmabuf_fds = [
            dmabuf_fds[0].as_ref().map(|fd| fd.as_fd()),
            dmabuf_fds[1].as_ref().map(|fd| fd.as_fd()),
            dmabuf_fds[2].as_ref().map(|fd| fd.as_fd()),
            dmabuf_fds[3].as_ref().map(|fd| fd.as_fd()),
        ];
        let offsets = [0i32; 4];

        // Import the buffer object from DMA-BUFs (does not require Master)
        let gbm_bo = self
            .device
            .import_buffer_object_from_dma_buf_with_modifiers::<()>(
                num_planes,
                borrowed_dmabuf_fds,
                width,
                height,
                fb_format,
                gbm::BufferObjectFlags::RENDERING,
                pitches,
                offsets,
                modifier,
            )
            .with_context(|| format!("failed to import BO for plane {}", plane_id))?;

        let stride = gbm_bo.stride().context("failed to get BO stride")? as usize;
        let dmabuf_fd = gbm_bo.fd().context("failed to get dmabuf fd from BO for sync")?;

        let sync_fd = dmabuf_fd.try_clone().context("failed to clone dmabuf fd")?;
        let _sync = DmaBufSync::new(sync_fd).context("DMA_BUF_IOCTL_SYNC failed")?;

        self.map_and_extract_rois(
            &gbm_bo,
            plane_id,
            fb_format,
            width,
            height,
            stride,
            bytes_per_pixel,
            rois,
            &mut results,
        )?;

        Ok(results)
    }

    /// Capture the contents of the DRM framebuffer `fb_handle`,
    /// optionally within specific Regions of Interest (ROIs).
    #[cfg(target_os = "android")]
    pub fn capture_framebuffer_roi(
        &self,
        plane_id: u32,
        fb_handle: framebuffer::Handle,
        rois: &[Rect],
        is_primary: bool,
    ) -> Result<Vec<DisplayBuffer>> {
        // Reuse capture_buffers_roi logic but for a single framebuffer
        let fb_info = self.device.get_planar_framebuffer(fb_handle)?;
        let fb_bpp = self.device.get_framebuffer(fb_handle)?.bpp();
        let bytes_per_pixel = usize::try_from(fb_bpp / 8)?;
        let (width, height) = fb_info.size();
        let fb_format = fb_info.pixel_format();

        let dmabuf_fds = {
            let dmabuf_fds = fb_info.buffers().map(|handle_opt| {
                handle_opt
                    .map(|handle| {
                        self.device
                            .buffer_to_prime_fd(handle, 0)
                            .with_context(|| format!("failed to get prime fd for {handle:?}"))
                    })
                    .transpose()
            });
            transpose_slice(dmabuf_fds)?
        };

        let pitches = fb_info.pitches().map(i32::try_from);
        let pitches: [i32; 4] = transpose_slice(pitches)?;

        self.capture_framebuffer_internal(
            plane_id,
            fb_format,
            width,
            height,
            pitches,
            fb_info.modifier().unwrap_or(gbm::Modifier::Linear),
            dmabuf_fds,
            bytes_per_pixel,
            rois,
            is_primary,
        )
    }

    /// Capture the current contents of all DRM displays associated with this session.
    pub fn capture_buffers(&self) -> Result<Vec<DisplayBuffer>> {
        self.capture_buffers_roi(&[])
    }

    #[cfg(target_os = "android")]
    fn get_plane_type(&self, handle: drm::control::plane::Handle) -> Result<u64> {
        if let Some(type_prop_handle) = self.type_prop {
            let props = self.device.get_properties(handle)?;
            let (handles, values) = props.as_props_and_values();
            for (i, &prop_handle) in handles.iter().enumerate() {
                if prop_handle == type_prop_handle {
                    return Ok(values[i]);
                }
            }
        }
        bail!("Failed to find 'type' property for plane {:?}", handle);
    }

    /// Capture the current contents of all DRM displays associated with this session,
    /// optionally within specific Regions of Interest (ROIs).
    pub fn capture_buffers_roi(&self, rois: &[Rect]) -> Result<Vec<DisplayBuffer>> {
        #[cfg(target_os = "android")]
        {
            let mut buffers = Vec::new();

            // 1. Collect required KMS state and export DMA-BUFs (does not require Master in modern kernels)
            let plane_capture_data = {
                let plane_handles = self.device.plane_handles().context("failed to list planes")?;
                let mut data = Vec::with_capacity(plane_handles.len());

                for handle in plane_handles {
                    let plane = match self.device.get_plane(handle) {
                        Ok(p) => p,
                        Err(_) => continue,
                    };

                    // Only capture from Primary planes to avoid redundant captures and DRM contention.
                    // Most telltales are in the main UI plane.
                    let is_primary = matches!(self.get_plane_type(handle), Ok(val) if val == PlaneType::Primary as u64);
                    if !is_primary {
                        continue;
                    }

                    if let Some(fb_handle) = plane.framebuffer() {
                        log::info!("Plane {:?}: fb_handle={:?}", handle, fb_handle);
                        let fb_info = match self.device.get_planar_framebuffer(fb_handle) {
                            Ok(info) => info,
                            Err(_) => continue,
                        };

                        let fb_bpp = match self.device.get_framebuffer(fb_handle) {
                            Ok(fb) => fb.bpp(),
                            Err(_) => 32, // Default to 32
                        };
                        let bytes_per_pixel = usize::try_from(fb_bpp / 8).unwrap_or(4);
                        let (width, height) = fb_info.size();
                        let fb_format = fb_info.pixel_format();

                        let dmabuf_fds = {
                            let dmabuf_fds = fb_info.buffers().map(|handle_opt| {
                                handle_opt
                                    .map(|handle| {
                                        self.device.buffer_to_prime_fd(handle, 0).with_context(
                                            || format!("failed to get prime fd for {handle:?}"),
                                        )
                                    })
                                    .transpose()
                            });

                            match transpose_slice(dmabuf_fds) {
                                Ok(fds) => fds,
                                Err(e) => {
                                    log::warn!(
                                        "Failed to export DMA-BUFs for plane {:?}: {}",
                                        handle,
                                        e
                                    );
                                    continue;
                                }
                            }
                        };

                        let pitches = fb_info.pitches().map(i32::try_from);
                        let pitches: [i32; 4] = transpose_slice(pitches).unwrap_or([0i32; 4]);

                        data.push((
                            u32::from(handle),
                            fb_format,
                            width,
                            height,
                            pitches,
                            fb_info.modifier().unwrap_or(gbm::Modifier::Linear),
                            dmabuf_fds,
                            bytes_per_pixel,
                            is_primary,
                        ));
                    }
                }
                log::info!("Screencap: Found {} planes with framebuffers", data.len());
                data
            };

            // 2. Perform actual pixel capture and imports
            for (id, format, w, h, p, m, fds, bpp, is_primary) in plane_capture_data {
                match self.capture_framebuffer_internal(
                    id, format, w, h, p, m, fds, bpp, rois, is_primary,
                ) {
                    Ok(b) => buffers.extend(b),
                    Err(e) => log::error!("Capture failed for plane {}: {}", id, e),
                }
            }

            Ok(buffers)
        }
        #[cfg(not(target_os = "android"))]
        {
            let _ = rois;
            bail!("Capture is only supported on Android")
        }
    }

    #[cfg(target_os = "android")]
    #[allow(clippy::too_many_arguments)]
    fn map_and_extract_rois(
        &self,
        bo: &gbm::BufferObject<()>,
        plane_id: u32,
        fb_format: DrmFourcc,
        width: u32,
        height: u32,
        _stride: usize,
        bytes_per_pixel: usize,
        rois: &[Rect],
        results: &mut Vec<DisplayBuffer>,
    ) -> Result<()> {
        if rois.is_empty() {
            let _ = bo.map(&self.device, 0, 0, width, height, |mapped_bo| {
                self.extract_rois_from_mapped(
                    mapped_bo,
                    width,
                    height,
                    bytes_per_pixel,
                    fb_format,
                    plane_id,
                    results,
                );
                Ok::<(), anyhow::Error>(())
            })??;
        } else {
            for roi in rois {
                let Some((clamped_w, clamped_h)) = clamp_roi_dimensions(roi, width, height) else {
                    log::warn!(
                        "ROI {:?} completely out of bounds for {}x{} framebuffer; skipping map",
                        roi,
                        width,
                        height
                    );
                    continue;
                };
                let mapped_y = roi.y;

                let _ =
                    bo.map(&self.device, roi.x, mapped_y, clamped_w, clamped_h, |mapped_bo| {
                        let data = self.read_rect_from_mapped(
                            mapped_bo,
                            0,
                            0,
                            clamped_w as usize,
                            clamped_h as usize,
                            bytes_per_pixel,
                            fb_format,
                            clamped_h as usize,
                            roi.x as usize,
                            roi.y as usize,
                        );
                        results.push(DisplayBuffer::new(
                            data,
                            clamped_w as usize,
                            clamped_h as usize,
                            fb_format,
                            Some(*roi),
                            plane_id,
                        ));
                        Ok::<(), anyhow::Error>(())
                    })??;
            }
        }
        Ok(())
    }

    #[cfg(target_os = "android")]
    #[allow(clippy::too_many_arguments)]
    fn read_rect_from_mapped(
        &self,
        mapped_bo: &gbm::MappedBufferObject<'_, ()>,
        x: usize,
        y: usize,
        width: usize,
        height: usize,
        bytes_per_pixel: usize,
        format: DrmFourcc,
        fb_height: usize,
        log_x: usize,
        log_y: usize,
    ) -> Vec<u8> {
        let buffer = mapped_bo.buffer();
        let stride = mapped_bo.stride() as usize;
        let mapped_y = y;
        if mapped_y.checked_add(height).is_none_or(|end| end > fb_height) {
            log::error!("Invalid y coordinate {} for fb_height {}", y, fb_height);
            return Vec::new();
        }
        log::info!("READ_RECT: x={}, y={}, w={}, h={}, stride={}, bpp={}, format={:?}, fb_height={}, mapped_y={}", x, y, width, height, stride, bytes_per_pixel, format, fb_height, mapped_y);
        let (data, sum) =
            read_rect_from_buffer(buffer, x, mapped_y, width, height, stride, bytes_per_pixel);
        log::info!("READ_RECT RESULT: sum={}, data_len={}", sum, data.len());

        if !data.is_empty() {
            let mean = sum / data.len() as u64;
            log::trace!(
                "Captured {:?} ROI {}x{} at {},{}: mean pixel value {}, buffer size {}",
                format,
                width,
                height,
                log_x,
                log_y,
                mean,
                data.len()
            );
            if mean > 0 {
                // Log first non-zero pixel for debugging
                for i in 0..(data.len() / 4) {
                    let r = data[i * 4];
                    let g = data[i * 4 + 1];
                    let b = data[i * 4 + 2];
                    if r > 0 || g > 0 || b > 0 {
                        log::trace!(
                            "First non-zero pixel in ROI at index {}: [{}, {}, {}, {}]",
                            i,
                            r,
                            g,
                            b,
                            data[i * 4 + 3]
                        );
                        break;
                    }
                }
            }
        }
        data
    }

    #[cfg(target_os = "android")]
    #[allow(clippy::too_many_arguments)]
    fn extract_rois_from_mapped(
        &self,
        mapped_bo: &gbm::MappedBufferObject<'_, ()>,
        width: u32,
        height: u32,
        bytes_per_pixel: usize,
        fb_format: DrmFourcc,
        plane_id: u32,
        results: &mut Vec<DisplayBuffer>,
    ) {
        let data = self.read_rect_from_mapped(
            mapped_bo,
            0,
            0,
            width as usize,
            height as usize,
            bytes_per_pixel,
            fb_format,
            height as usize,
            0,
            0,
        );
        results.push(DisplayBuffer::new(
            data,
            width as usize,
            height as usize,
            fb_format,
            None,
            plane_id,
        ));
    }
}

#[allow(dead_code)]
fn read_rect_from_buffer(
    buffer: &[u8],
    x: usize,
    y: usize,
    width: usize,
    height: usize,
    stride: usize,
    bytes_per_pixel: usize,
) -> (Vec<u8>, u64) {
    let width_bytes = match width.checked_mul(bytes_per_pixel) {
        Some(wb) => wb,
        None => {
            log::error!("Requested ROI width overflows usize");
            return (Vec::new(), 0);
        }
    };
    let capacity = height.checked_mul(width_bytes);

    let mut data = match capacity {
        Some(cap) => Vec::with_capacity(cap),
        None => {
            log::error!("Requested ROI size overflows usize");
            return (Vec::new(), 0);
        }
    };
    let mut sum: u64 = 0;

    for row in 0..height {
        let offset = (|| {
            let y_row = y.checked_add(row)?;
            let y_row_stride = y_row.checked_mul(stride)?;
            let x_bpp = x.checked_mul(bytes_per_pixel)?;
            y_row_stride.checked_add(x_bpp)
        })();

        let end = offset.and_then(|off| off.checked_add(width_bytes));

        match (offset, end) {
            (Some(off), Some(e)) if e <= buffer.len() => {
                let row_data = &buffer[off..e];
                data.extend_from_slice(row_data);
                for &b in row_data {
                    sum += b as u64;
                }
            }
            (Some(_), Some(e)) => {
                log::error!("Row {} out of bounds: {} > {}", row, e, buffer.len());
                data.resize(data.len() + width_bytes, 0);
            }
            _ => {
                log::error!("Integer overflow calculating offset for row {}", row);
                data.resize(data.len() + width_bytes, 0);
            }
        }
    }
    (data, sum)
}

/// Capture the current contents of all DRM displays associated with a DRM device `device_path`,
/// optionally within specific Regions of Interest (ROIs).
pub fn screencap_device_to_buffers(
    device_path: &Path,
    rois: &[Rect],
) -> Result<Vec<DisplayBuffer>> {
    let screencapper = Screencapper::new(device_path)?;
    screencapper.capture_buffers_roi(rois)
}

// Serialize pixel data as a BMP file.
//
/// Serializes raw pixel data into BMP format.
// The pixel data has to be a multiple of [width] pixels long.
#[cfg(target_os = "android")]
pub fn make_bmp(pixels: &[u8], width: usize, pixel_format: DrmFourcc) -> Result<Vec<u8>> {
    log::debug!("pixel format: {pixel_format:?}");
    // BMP reverses rows, uses (A)BGR (big-endian, AKA RGB(A) little-endian), and assumes rows are
    // padded to multiple of 4B
    let (pixels, bytes_per_pixel) = match pixel_format {
        // Note: orderings in names are little-endian
        DrmFourcc::Argb8888 | DrmFourcc::Xrgb8888 => (bgra_from_rgba(pixels), 4),
        _ => bail!(
            "pixel format {:?} not supported by the tool. Please file a go/sdv-media-bug",
            pixel_format
        ),
    };
    let width_bytes = width * bytes_per_pixel;
    let height = if width_bytes > 0 { pixels.len() / width_bytes } else { 0 };
    let pixels = topdown_to_bottomup(&pixels, width_bytes);
    let pixels = pad_rows_to_multiple_of(&pixels, width_bytes, 4);

    let file_size = TOTAL_BITMAP_HEADER_SIZE + pixels.len();
    let mut file_content = Vec::new();

    // bitmap file header
    file_content.extend(b"BM");
    file_content.extend(u32::try_from(file_size)?.to_le_bytes());
    file_content.extend([0, 0, 0, 0]); // reserved bytes
                                       // pixel data offset from start of file
    file_content.extend(u32::try_from(TOTAL_BITMAP_HEADER_SIZE)?.to_le_bytes());

    // bitmap info header
    // pixel data offset from start of this header
    file_content.extend(u32::try_from(BITMAP_INFO_HEADER_SIZE)?.to_le_bytes());
    file_content.extend(u32::try_from(width)?.to_le_bytes());
    file_content.extend(u32::try_from(height)?.to_le_bytes());
    file_content.extend(1u16.to_le_bytes()); // 1 plane
    file_content.extend(u16::try_from(bytes_per_pixel * 8)?.to_le_bytes()); // bit depth
    file_content.resize(TOTAL_BITMAP_HEADER_SIZE, 0); // pad rest of the header with zeros

    // pixel data
    file_content.extend(pixels);

    Ok(file_content)
}

/// Capture the current contents of all DRM displays associated with a DRM device `device_path`, and
/// save each to a separate file inside `output_directory`.
pub fn screencap_device(device_path: &Path, output_directory: &Path) -> Result<()> {
    #[allow(unused_variables)]
    let sc = Screencapper::new(device_path)?;
    #[cfg(target_os = "android")]
    {
        let plane_handles = sc
            .device
            .plane_handles()
            .with_context(|| format!("failed to list planes for {}", device_path.display()))?;
        for (idx, handle) in plane_handles.into_iter().enumerate() {
            let plane = sc.device.get_plane(handle).with_context(|| {
                format!("failed to get plane {:?} for {}", handle, device_path.display())
            })?;
            if let Some(fb_handle) = plane.framebuffer() {
                let path = PathBuf::from(format!(
                    "{}/screenshot_{}_{}_{}.bmp",
                    output_directory.display(),
                    device_path.file_name().unwrap().to_string_lossy(),
                    idx,
                    SystemTime::now().duration_since(UNIX_EPOCH)?.as_micros(),
                ));

                let is_primary = matches!(sc.get_plane_type(handle), Ok(val) if val == PlaneType::Primary as u64);

                match sc.capture_framebuffer_roi(idx as u32, fb_handle, &[], is_primary) {
                    Ok(buffers) => {
                        for buffer in buffers {
                            let bmp = make_bmp(&buffer.data, buffer.width, buffer.pixel_format)
                                .context("failed to serialize BMP")?;
                            if let Err(e) = std::fs::write(&path, bmp)
                                .with_context(|| format!("failed to write to {}", path.display()))
                            {
                                log::error!("failed to save {}: {}", path.display(), e);
                            } else {
                                log::info!("{}", path.display());
                            }
                        }
                    }
                    Err(e) => log::error!("failed to capture {}: {}", path.display(), e),
                }
            }
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = output_directory;
        bail!("Screencap is only supported on Android")
    }

    #[cfg(target_os = "android")]
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A format whose bytes are red, green, blue and alpha.
    #[cfg(target_os = "android")]
    const RGBA: DrmFourcc = DrmFourcc::Abgr8888;
    #[cfg(not(target_os = "android"))]
    const RGBA: DrmFourcc = DrmFourcc::Other(0);

    fn picture(pixel_format: DrmFourcc) -> DisplayBuffer {
        // 3 x 2 pixels
        let data = (1..=24).collect();
        DisplayBuffer::new(data, 3, 2, pixel_format, None, 1)
    }

    #[test]
    fn channel_sums_are_the_sums_from_the_top_left_corner() {
        let rgba = picture(RGBA);
        let [red, green, blue, alpha] = rgba.channel_sums();
        // The red bytes are 1, 5, 9 and 13, 17, 21.
        assert_eq!(red[..], [0, 0, 0, 0, 0, 1, 6, 15, 0, 14, 36, 66]);
        assert_eq!((green[11], blue[11], alpha[11]), (72, 78, 84));

        let bgra = picture(DrmFourcc::Argb8888);
        let [b_red, b_green, b_blue, b_alpha] = bgra.channel_sums();
        assert_eq!((b_red, b_green, b_blue, b_alpha), (blue, green, red, alpha));
    }

    #[test]
    fn test_bgra_from_rgba() {
        let input = [1, 2, 3, 4, 5, 6, 7, 8];
        // RGBA -> BGRA: R=1, G=2, B=3, A=4 -> B=3, G=2, R=1, A=4
        let expected = [3, 2, 1, 4, 7, 6, 5, 8];
        assert_eq!(bgra_from_rgba(&input), expected);
    }

    #[test]
    fn test_topdown_to_bottomup() {
        let input = [1, 2, 3, 4, 5, 6, 7, 8];
        // 2 rows of 4 bytes
        let row_size = 4;
        let expected = [5, 6, 7, 8, 1, 2, 3, 4];
        assert_eq!(topdown_to_bottomup(&input, row_size), expected);
    }

    #[test]
    fn test_next_multiple_of() {
        assert_eq!(next_multiple_of(10, 4), 12);
        assert_eq!(next_multiple_of(12, 4), 12);
        assert_eq!(next_multiple_of(0, 4), 0);
        assert_eq!(next_multiple_of(13, 4), 16);
    }

    #[test]
    fn test_pad_rows_to_multiple_of() {
        let input = [1, 2, 3, 4, 5, 6]; // 2 rows of 3 bytes
        let row_size = 3;
        let multiple_of = 4;
        // next multiple of 3 relative to 4 is 4. So 1 byte padding.
        // Row 1: 1, 2, 3 -> 1, 2, 3, 0
        // Row 2: 4, 5, 6 -> 4, 5, 6, 0
        let expected = [1, 2, 3, 0, 4, 5, 6, 0];
        assert_eq!(pad_rows_to_multiple_of(&input, row_size, multiple_of), expected);
    }

    #[test]
    fn test_transpose_slice() {
        let input: [Result<i32, &str>; 3] = [Ok(1), Ok(2), Ok(3)];
        let expected: [i32; 3] = [1, 2, 3];
        assert_eq!(transpose_slice(input), Ok(expected));

        let input_err: [Result<i32, &str>; 3] = [Ok(1), Err("error"), Ok(3)];
        assert_eq!(transpose_slice(input_err), Err("error"));
    }

    #[test]
    fn test_transpose_slice_drops_on_error() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;

        struct DropCounter(Arc<AtomicUsize>);
        impl Drop for DropCounter {
            fn drop(&mut self) {
                self.0.fetch_add(1, Ordering::SeqCst);
            }
        }

        let counter = Arc::new(AtomicUsize::new(0));

        let input: [Result<DropCounter, &str>; 3] =
            [Ok(DropCounter(counter.clone())), Err("error"), Ok(DropCounter(counter.clone()))];

        let res = transpose_slice(input);
        assert!(res.is_err());
        // The first element was Ok(DropCounter) and must be dropped.
        // The third element (Ok) is also consumed/dropped since input is passed by value.
        // So both DropCounters should be dropped.
        assert_eq!(counter.load(Ordering::SeqCst), 2);
    }

    #[test]
    #[cfg(target_os = "android")]
    fn test_make_bmp() {
        // 2x2 image, ARGB8888
        // Row 0: Red, Green
        // Row 1: Blue, White
        //
        // Pixels (RGBA):
        // [255, 0, 0, 255], [0, 255, 0, 255]
        // [0, 0, 255, 255], [255, 255, 255, 255]
        let width = 2;
        let pixels: Vec<u8> =
            vec![255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255];

        let bmp_result = make_bmp(&pixels, width, DrmFourcc::Argb8888);
        assert!(bmp_result.is_ok());
        let bmp = bmp_result.unwrap();

        // Verify header starts with 'BM'
        assert_eq!(&bmp[0..2], b"BM");

        // Verify total size
        // Header: 14 + 40 = 54 bytes
        // Data: 2x2 pixels. Each pixel 4 bytes.
        // Row size: 2 * 4 = 8 bytes.
        // 8 is multiple of 4, so no padding.
        // Total data: 2 * 8 = 16 bytes.
        // Total file size: 54 + 16 = 70 bytes.
        assert_eq!(bmp.len(), 70);

        // Verify pixel data starts at offset 54
        let pixel_start = 54;

        // Expected data in BMP (stored bottom-up, BGRA)
        // Row 1 (Blue, White) -> BGRA
        // Blue: [255, 0, 0, 255]
        // White: [255, 255, 255, 255]
        // Row 0 (Red, Green) -> BGRA
        // Red: [0, 0, 255, 255]
        // Green: [0, 255, 0, 255]

        let expected_data = [
            255, 0, 0, 255, 255, 255, 255, 255, // Top row (Row 0)
            0, 0, 255, 255, 0, 255, 0, 255,
        ];

        assert_eq!(&bmp[pixel_start..], &expected_data[..]);
    }

    #[test]
    fn test_read_rect_from_buffer() {
        // Create a mock 4x4 image, 4 bytes per pixel (e.g. ARGB8888)
        // Stride is 4 * 4 = 16 bytes.
        // Populate each pixel with its coordinate (row * 10 + col) in all 4 channels.
        let mut buffer = vec![0u8; 4 * 4 * 4];
        for row in 0..4 {
            for col in 0..4 {
                let val = (row * 10 + col) as u8;
                let offset = row * 16 + col * 4;
                buffer[offset] = val;
                buffer[offset + 1] = val;
                buffer[offset + 2] = val;
                buffer[offset + 3] = val;
            }
        }

        // Extract a 2x2 ROI from (x=1, y=1)
        // Expected pixels:
        // (1,1): 11, (1,2): 12
        // (2,1): 21, (2,2): 22
        let (data, sum) = read_rect_from_buffer(
            &buffer, 1,  // x
            1,  // y
            2,  // width
            2,  // height
            16, // stride
            4,  // bytes_per_pixel
        );

        assert_eq!(data.len(), 2 * 2 * 4);
        let expected_data = vec![
            11, 11, 11, 11, 12, 12, 12, 12, // row y=1
            21, 21, 21, 21, 22, 22, 22, 22, // row y=2
        ];
        assert_eq!(data, expected_data);
        assert_eq!(sum, expected_data.iter().map(|&x| x as u64).sum());
    }

    #[test]
    fn test_read_rect_from_buffer_out_of_bounds() {
        let buffer = vec![1u8; 16]; // 4x4 image, 1 byte per pixel, stride 4
                                    // Extract 2x2 ROI at (3,3) which is out of bounds
        let (data, sum) = read_rect_from_buffer(
            &buffer, 3, // x
            3, // y
            2, // width
            2, // height
            4, // stride
            1, // bytes_per_pixel
        );
        // Rows exceeding buffer.len() should be zero-padded.
        assert_eq!(data, vec![0, 0, 0, 0]);
        assert_eq!(sum, 0);
    }

    #[test]
    fn test_read_rect_from_buffer_with_padding() {
        // 4x4 image, 1 byte per pixel, but stride is 8 (4 bytes of padding at the end of each row)
        let mut buffer = vec![0u8; 32];
        for row in 0..4 {
            for col in 0..4 {
                buffer[row * 8 + col] = (row * 10 + col) as u8;
            }
        }
        let (data, sum) = read_rect_from_buffer(
            &buffer, 1, // x
            1, // y
            2, // width
            2, // height
            8, // stride
            1, // bytes_per_pixel
        );
        assert_eq!(data, vec![11, 12, 21, 22]);
        assert_eq!(sum, 11 + 12 + 21 + 22);
    }

    #[test]
    fn test_read_rect_from_buffer_overflow() {
        let buffer = vec![1u8; 16];
        let (data, sum) = read_rect_from_buffer(
            &buffer,
            usize::MAX, // x
            0,          // y
            2,          // width
            2,          // height
            8,          // stride
            4,          // bytes_per_pixel
        );
        assert_eq!(data.len(), 2 * 2 * 4);
        assert_eq!(data, vec![0u8; 16]); // Should be zero-padded on overflow
        assert_eq!(sum, 0);
    }

    #[test]
    fn test_check_rois_fit() {
        let rois = vec![
            Rect { x: 0, y: 0, width: 10, height: 10 },
            Rect { x: 5, y: 5, width: 5, height: 5 },
        ];
        // Fits perfectly
        assert!(check_rois_fit(10, 10, &rois));
        assert!(check_rois_fit(20, 20, &rois));

        // Bounding box exceeds width
        assert!(!check_rois_fit(9, 10, &rois));

        // Bounding box exceeds height
        assert!(!check_rois_fit(10, 9, &rois));

        // Empty ROIs always fit
        assert!(check_rois_fit(0, 0, &[]));
        assert!(check_rois_fit(100, 100, &[]));

        // Overflow checks
        let overflow_rois = vec![Rect { x: u32::MAX, y: 0, width: 10, height: 10 }];
        assert!(!check_rois_fit(100, 100, &overflow_rois));
    }

    #[test]
    fn test_rois_intersect_framebuffer() {
        let width = 100;
        let height = 100;

        // Empty ROIs list -> always intersects (full capture)
        assert!(rois_intersect_framebuffer(&[], width, height));

        // Single ROI fully inside
        assert!(rois_intersect_framebuffer(
            &[Rect { x: 10, y: 10, width: 20, height: 20 }],
            width,
            height
        ));

        // Single ROI at top-left edge
        assert!(rois_intersect_framebuffer(
            &[Rect { x: 0, y: 0, width: 10, height: 10 }],
            width,
            height
        ));

        // Single ROI partially outside (origin inside)
        assert!(rois_intersect_framebuffer(
            &[Rect { x: 90, y: 90, width: 50, height: 50 }],
            width,
            height
        ));

        // Single ROI with x == width (completely outside)
        assert!(!rois_intersect_framebuffer(
            &[Rect { x: 100, y: 10, width: 10, height: 10 }],
            width,
            height
        ));

        // Single ROI with y == height (completely outside)
        assert!(!rois_intersect_framebuffer(
            &[Rect { x: 10, y: 100, width: 10, height: 10 }],
            width,
            height
        ));

        // Single ROI with x > width
        assert!(!rois_intersect_framebuffer(
            &[Rect { x: 200, y: 10, width: 10, height: 10 }],
            width,
            height
        ));

        // Single ROI with y > height
        assert!(!rois_intersect_framebuffer(
            &[Rect { x: 10, y: 200, width: 10, height: 10 }],
            width,
            height
        ));

        // Multiple ROIs: at least one valid
        let mixed_rois = [
            Rect { x: 200, y: 200, width: 10, height: 10 },
            Rect { x: 50, y: 50, width: 10, height: 10 },
        ];
        assert!(rois_intersect_framebuffer(&mixed_rois, width, height));

        // Multiple ROIs: none valid
        let all_invalid = [
            Rect { x: 200, y: 200, width: 10, height: 10 },
            Rect { x: 100, y: 50, width: 10, height: 10 },
            Rect { x: 50, y: 100, width: 10, height: 10 },
        ];
        assert!(!rois_intersect_framebuffer(&all_invalid, width, height));

        // Extreme u32::MAX coordinate
        assert!(!rois_intersect_framebuffer(
            &[Rect { x: u32::MAX, y: u32::MAX, width: 10, height: 10 }],
            width,
            height
        ));
    }

    #[test]
    fn test_clamp_roi_dimensions() {
        let width = 100;
        let height = 100;

        // Fully contained ROI
        assert_eq!(
            clamp_roi_dimensions(&Rect { x: 10, y: 10, width: 20, height: 30 }, width, height),
            Some((20, 30))
        );

        // Clamped at right edge
        assert_eq!(
            clamp_roi_dimensions(&Rect { x: 80, y: 10, width: 50, height: 30 }, width, height),
            Some((20, 30))
        );

        // Clamped at bottom edge
        assert_eq!(
            clamp_roi_dimensions(&Rect { x: 10, y: 80, width: 20, height: 50 }, width, height),
            Some((20, 20))
        );

        // Clamped at bottom-right corner
        assert_eq!(
            clamp_roi_dimensions(&Rect { x: 90, y: 95, width: 30, height: 20 }, width, height),
            Some((10, 5))
        );

        // Exact match
        assert_eq!(
            clamp_roi_dimensions(&Rect { x: 0, y: 0, width: 100, height: 100 }, width, height),
            Some((100, 100))
        );

        // Completely out of bounds (x >= width)
        assert_eq!(
            clamp_roi_dimensions(&Rect { x: 100, y: 10, width: 20, height: 20 }, width, height),
            None
        );

        // Completely out of bounds (y >= height)
        assert_eq!(
            clamp_roi_dimensions(&Rect { x: 10, y: 100, width: 20, height: 20 }, width, height),
            None
        );

        // Zero width
        assert_eq!(
            clamp_roi_dimensions(&Rect { x: 10, y: 10, width: 0, height: 20 }, width, height),
            None
        );

        // Zero height
        assert_eq!(
            clamp_roi_dimensions(&Rect { x: 10, y: 10, width: 20, height: 0 }, width, height),
            None
        );

        // Zero width and height
        assert_eq!(
            clamp_roi_dimensions(&Rect { x: 10, y: 10, width: 0, height: 0 }, width, height),
            None
        );

        // Large overflow coordinates
        assert_eq!(
            clamp_roi_dimensions(&Rect { x: u32::MAX, y: 0, width: 10, height: 10 }, width, height),
            None
        );
        assert_eq!(
            clamp_roi_dimensions(&Rect { x: 0, y: u32::MAX, width: 10, height: 10 }, width, height),
            None
        );
    }
}
