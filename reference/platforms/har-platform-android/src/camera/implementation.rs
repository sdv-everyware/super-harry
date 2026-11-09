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

use har_platform_api::camera::*;
use har_platform_api::consts::RGBA_BYTES_PER_PIXEL;
use har_platform_api::error::Error;
use har_platform_api::vehicle_data::VehicleDataType;

use glob::glob;

use log::{debug, error, warn};

use rayon::prelude::*;

use v4l2r::ioctl::*;
use v4l2r::memory::{MemoryType, MmapHandle};
use v4l2r::Format;
use v4l2r::QueueType::*;

use har_platform_api::looper::ResourceManagerClient;
use har_types::resources::ResourceToken;
use std::collections::{BTreeMap, HashMap, LinkedList};
use std::os::fd::AsFd;
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::Duration;

static DEVICE_PATH_PREFIX: &str = "/dev/video";

/// Manages camera devices.
pub struct CameraManager {
    // List of camera device descriptors. CameraManager will share a clone of this list with its clients.
    camera_list: BTreeMap<String, CameraDescriptor>,
    // List of CameraDevice objects that are currently being used.
    active_camera_list: HashMap<String, Arc<Mutex<CameraDevice>>>,
    resource_manager_client: ResourceManagerClient,
}

impl CameraManager {
    fn enumerate_cameras() -> BTreeMap<String, CameraDescriptor> {
        let mut cameras = BTreeMap::new();
        let pattern = format!("{}{}", DEVICE_PATH_PREFIX, "*");
        for entry in glob(pattern.as_str()).unwrap() {
            // Open a current device and query its capabilities.
            match entry {
                Ok(path) => {
                    let device_str = path.clone().into_os_string().into_string().unwrap();
                    let device_path = std::path::PathBuf::from(&device_str);
                    match v4l2r::device::Device::open(
                        device_path.as_ref(),
                        v4l2r::device::DeviceConfig::new(),
                    ) {
                        Ok(device) => {
                            let mut caps = device.caps().device_caps();
                            caps.remove(v4l2r::ioctl::Capabilities::DEVICE_CAPS);
                            caps.remove(v4l2r::ioctl::Capabilities::READWRITE);

                            if !caps.contains(v4l2r::ioctl::Capabilities::VIDEO_CAPTURE)
                                || !caps.contains(v4l2r::ioctl::Capabilities::STREAMING)
                            {
                                debug!(
                                    "{} is not a capture device; {}",
                                    device_path.display(),
                                    caps
                                );
                                continue;
                            }

                            cameras.insert(
                                device_str.clone(),
                                CameraDescriptor {
                                    id: device_str,
                                    metadata: Vec::new(),
                                    parameters: HashMap::new(),
                                },
                            );
                        }
                        Err(e) => {
                            error!("Failed to open a device {}, {:?}.", device_path.display(), e)
                        }
                    }
                }

                Err(e) => error!("Failed to open entry, {:?}", e),
            }
        }

        cameras
    }
}

impl ICameraManager for CameraManager {
    // Default constructor. Return a CameraProvider instance or an error.
    fn new(resource_manager_client: ResourceManagerClient) -> Result<Box<Self>, Error> {
        let cameras = CameraManager::enumerate_cameras();
        if cameras.is_empty() {
            warn!("No compatible capture device exists.");
        }

        Ok(Box::new(CameraManager {
            camera_list: cameras,
            active_camera_list: HashMap::new(),
            resource_manager_client,
        }))
    }

    // Get a list of camera identifiers that are in i32 type. This method will return
    // an empty list upon any error.
    fn get_camera_list(&mut self) -> Vec<CameraDescriptor> {
        if self.camera_list.is_empty() {
            let cameras = CameraManager::enumerate_cameras();
            if cameras.is_empty() {
                return Vec::new();
            }

            self.camera_list = cameras;
        }

        self.camera_list.clone().into_values().collect()
    }

    // Open a camera device associated with a given id.
    fn open(
        &mut self,
        id: &CameraId,
        resource_token: ResourceToken,
    ) -> Result<Arc<Mutex<dyn ICameraDevice + Send>>, Error> {
        if !self.camera_list.contains_key(id) {
            return Err(Error::Msg("A target camera does not exist.".to_string()));
        }

        if self.active_camera_list.contains_key(id) {
            // TODO(changyeon): Current camera client should lose a camera device to a new client
            //                  unless the platform supports multi-client.
        }

        let descriptor = self.camera_list.get(id).unwrap();
        match CameraDevice::new(descriptor, resource_token, self.resource_manager_client.clone()) {
            Ok(device) => {
                self.active_camera_list.insert(id.clone(), device.clone());
                Ok(device as Arc<Mutex<dyn ICameraDevice + Send>>)
            }

            Err(e) => Err(Error::Msg(format!("Failed to open a target camera, {:?}.", e))),
        }
    }

    // Close a current camera device.
    fn close(&mut self, id: &CameraId) -> Result<(), Error> {
        let _ = self.active_camera_list.remove(id);
        Ok(())
    }
}

/// Represents a camera device.
#[derive(Clone)]
pub struct CameraDevice {
    // A handle to manage v4l capture device.
    device_handle: Arc<v4l2r::device::Device>,
    // A data structure that describes this camera device.
    descriptor: CameraDescriptor,
    // A callback to receive frame buffers.
    callback: Option<Arc<Mutex<dyn ICameraStreamListener + Send>>>,
    buffers: Arc<Mutex<LinkedList<BufferRecord>>>,
    running_stream: Arc<std::sync::atomic::AtomicBool>,
    resource_manager_client: ResourceManagerClient,
    resource_token: ResourceToken,
}

static MAX_NUM_BUFFERS_IN_FLIGHT: usize = 3;
impl CameraDevice {
    /// Creates a new camera device.
    pub fn new(
        descriptor: &CameraDescriptor,
        resource_token: ResourceToken,
        resource_manager_client: ResourceManagerClient,
    ) -> Result<Arc<Mutex<Self>>, Error> {
        let mut buffers = LinkedList::<BufferRecord>::new();
        for idx in 0..MAX_NUM_BUFFERS_IN_FLIGHT {
            buffers.push_back(BufferRecord {
                id: idx as u32,
                in_use: false,
                buffer: Arc::new(RwLock::new(Vec::new())),
            });
        }

        // Open a given device and initialize a mmap streaming.
        let device_path = std::path::PathBuf::from(&descriptor.id);
        match v4l2r::device::Device::open(device_path.as_ref(), v4l2r::device::DeviceConfig::new())
        {
            Ok(device) => Ok(Arc::new(Mutex::new(CameraDevice {
                device_handle: Arc::new(device),
                descriptor: descriptor.clone(),
                callback: None,
                buffers: Arc::new(Mutex::new(buffers)),
                running_stream: Arc::new(false.into()),
                resource_manager_client,
                resource_token,
            }))),
            Err(e) => Err(Error::Msg(format!("Failed to open a target device, {:?}.", e))),
        }
    }
}

impl ICameraDevice for CameraDevice {
    fn start(
        &mut self,
        configuration: &CameraStreamConfiguration,
        listener: Arc<Mutex<dyn ICameraStreamListener + Send>>,
    ) -> Result<CameraStreamConfiguration, Error> {
        // TODO: Consider using v4l2r::device API instead of using its ioctl API directly.
        let mut fd = self.device_handle.as_fd();
        let caps: Capability = querycap(&fd)
            .map_err(|e| Error::Msg(format!("Failed to query the capability: {}", e)))?;
        debug!(
            "Device: {}\n\tDriver: {}\n\tBus: {}\n\tCaps: {}",
            caps.card, caps.driver, caps.bus_info, caps.capabilities
        );

        let mut capture_format: Format = g_fmt(&fd, VideoCapture)
            .map_err(|e| Error::Msg(format!("Failed to get a current capture format: {}", e)))?;
        debug!("Current format: {:?}", capture_format);
        capture_format.width = 640;
        capture_format.height = 360;

        let capture_format: Format = s_fmt(&mut fd, (VideoCapture, &capture_format))
            .map_err(|e| Error::Msg(format!("Failed to adjust a capture format: {}", e)))?;
        debug!("Adjusted format: {:?}", capture_format);

        let num_buffers: usize =
            reqbufs(&fd, VideoCapture, MemoryType::Mmap, 3, MemoryConsistency::empty())
                .map_err(|e| Error::Msg(format!("Failed to allocate capture buffers: {}", e)))?;
        debug!("Allocated capture buffers: {}", num_buffers);

        let mut buffer_mappings = Vec::new();
        for i in 0..num_buffers {
            let query_buf: QueryBuffer = querybuf(&fd, VideoCapture, i)
                .map_err(|e| Error::Msg(format!("Failed to query a buffer: {}", e)))?;
            debug!(
                "Capture buffer {} at offset 0x{:0x}, length 0x{:0x}",
                i, query_buf.planes[0].mem_offset, query_buf.planes[0].length
            );
            buffer_mappings.push(
                mmap(&fd, query_buf.planes[0].mem_offset, query_buf.planes[0].length)
                    .map_err(|e| Error::Msg(format!("Failed to map a buffer: {}", e)))?,
            );

            let mut cap_qbuf = QBuffer::<MmapHandle>::new(VideoCapture, i as u32);
            cap_qbuf.planes = vec![QBufPlane::new(0)];
            let _ = qbuf::<_, ()>(&fd, cap_qbuf)
                .map_err(|e| Error::Msg(format!("Failed to queue a buffer: {}", e)));
        }

        streamon(&fd, VideoCapture)
            .map_err(|e| Error::Msg(format!("Failed to start a stream: {}", e)))?;

        // Register a client object.
        self.callback = Some(listener.clone());

        let interval_in_ms =
            Duration::from_micros((configuration.frame_rate.get_interval() * 1e+6) as u64);
        let resource_token = self.resource_token;
        let self_clone = self.clone();
        thread::spawn(move || {
            let mut counter = 0usize;
            self_clone.running_stream.store(true, std::sync::atomic::Ordering::SeqCst);
            let fd = self_clone.device_handle.as_fd();
            while self_clone.running_stream.load(std::sync::atomic::Ordering::SeqCst) {
                let cap_dqbuf: V4l2Buffer =
                    dqbuf(&fd, VideoCapture).expect("Failed to dequeue a buffer");
                let rgba_result = to_rgba32(
                    &buffer_mappings[cap_dqbuf.index() as usize],
                    &capture_format.width,
                    &capture_format.height,
                    &capture_format.plane_fmt[0].bytesperline,
                    &std::str::from_utf8(&capture_format.pixelformat.to_fourcc())
                        .unwrap()
                        .to_string(),
                );
                match rgba_result {
                    Ok(rgba_img) => {
                        match listener.lock() {
                            Ok(mut callback) => {
                                let mut buffer_to_send: Option<BufferRecord> = None;
                                match self_clone.buffers.lock() {
                                    Ok(mut buffers) => {
                                        for rec in buffers.iter_mut() {
                                            if rec.in_use {
                                                continue;
                                            }

                                            match rec.buffer.write() {
                                                Ok(mut v) => {
                                                    // Move a RGBA image to this buffer record.
                                                    *v = rgba_img.clone();
                                                    rec.in_use = true;
                                                }
                                                Err(e) => {
                                                    error!(
                                                "Failed to lock a target buffer record, {:?}.",
                                                e
                                            );
                                                    continue;
                                                }
                                            }

                                            buffer_to_send = Some(rec.clone());
                                            break;
                                        }
                                    }
                                    Err(e) => {
                                        error!("Failed to lock a buffer record list, {:?}.", e)
                                    }
                                }

                                let timestamp_in_nsec = cap_dqbuf.timestamp().tv_sec
                                    * 1_000_000_000
                                    + cap_dqbuf.timestamp().tv_usec * 1_000;
                                let _ = match buffer_to_send {
                                    Some(desc) => {
                                        let raw_image = har_types::resources::RawImageData {
                                            data: Arc::new(rgba_img),
                                            width: capture_format.width as _,
                                            height: capture_format.height as _,
                                        };
                                        let camera_fb_result = self_clone
                                            .resource_manager_client
                                            .update(resource_token, raw_image);
                                        match camera_fb_result {
                                            Err(err) => {
                                                error!("Failed to send camera image to renderer: {err:?}");
                                                Err(Error::Msg(format!("Failed to send camera image to renderer: {err:?}")))
                                            }
                                            Ok(_) => {
                                                let _ = callback.on_event(
                                                    CameraStreamEvent::NewFrameBuffer(
                                                        FrameBufferEventDesc {
                                                            buffer_id: desc.id,
                                                            width: capture_format.width as usize,
                                                            height: capture_format.height as usize,
                                                            stride: capture_format.plane_fmt[0]
                                                                .bytesperline
                                                                as usize,
                                                            format: CameraColorFormat::RGBA32,
                                                            timestamp: FrameBufferTimestamp {
                                                                nsec: timestamp_in_nsec as u64,
                                                            },
                                                            data: FrameBufferShared::new(
                                                                &desc.buffer,
                                                            ),
                                                            metadata: None,
                                                            resource_token,
                                                        },
                                                    ),
                                                );
                                                Ok(())
                                            }
                                        }
                                    }
                                    None => Ok(()),
                                };
                            }
                            Err(e) => error!(
                        "Skip current frame because we failed to acquire a listener object, {:?}.",
                        e
                    ),
                        }
                    }
                    Err(err) => {
                        error!("Error processing camera image: {err:?}");
                    }
                }

                // Return a v4l2 buffer for the next capture. It's safe to return because
                // its contents were copied during a color space conversion.
                let _ = qbuf::<_, ()>(&fd, cap_dqbuf)
                    .map_err(|e| Error::Msg(format!("Failed to queue a buffer: {}", e)));

                counter = counter.wrapping_add(1);

                // By default, we're going to capture a new frame at every 33ms.
                thread::sleep(interval_in_ms);
            }

            if let Err(e) = streamoff(&fd, VideoCapture) {
                error!("Failed to stop a stream: {}", e);
            }
            match listener.lock() {
                Ok(mut callback) => {
                    let _ = callback.on_event(CameraStreamEvent::StreamStopped(
                        CameraStreamEventDesc { data: None },
                    ));
                }
                Err(e) => error!("Failed to forward an event, {:?}.", e),
            }

            debug!("Frame capture thread is stopped.");
        });

        // TODO(changyeon): Temporarily, we're resizing captured frames into a pre-defined size.
        Ok(CameraStreamConfiguration {
            width: 640,
            height: 360,
            frame_rate: FrameRate::new(30, 1),
            format: CameraColorFormat::RGBA32,
        })
    }

    fn stop(&mut self) {
        self.running_stream.store(false, std::sync::atomic::Ordering::SeqCst);
    }

    // Get a description of this camera device.
    fn get_descriptor(&mut self) -> Result<CameraDescriptor, Error> {
        Ok(self.descriptor.clone())
    }

    // Return a consumed buffer to the camera device.
    fn done_with_frame(&mut self, desc: FrameBufferEventDesc) {
        match self.buffers.lock() {
            Ok(mut buffers) => {
                for rec in buffers.iter_mut() {
                    if rec.id != desc.buffer_id {
                        continue;
                    }

                    rec.in_use = false;
                    return;
                }
            }
            Err(e) => error!("Failed to lock a buffer list, {:?}.", e),
        };

        error!("Failed to return a buffer {}.", &desc.buffer_id);
    }

    fn get_parameter_list(&self) -> Result<Vec<CameraParameter>, Error> {
        todo!("Not implemented yet.")
    }

    fn set_int_parameter(&mut self, _id: &CameraParameter, _value: i32) -> Result<i32, Error> {
        todo!("Not implemented yet.")
    }

    fn set_custom_parameter(&mut self, _value: VehicleDataType) -> Result<VehicleDataType, Error> {
        todo!("Not implemented yet.")
    }

    fn get_int_parameter(&self, _id: &CameraParameter) -> Result<i32, Error> {
        todo!("Not implemented yet.")
    }

    fn get_custom_parameter(&self, _id: &str) -> Result<VehicleDataType, Error> {
        todo!("Not implemented yet.")
    }

    fn get_int_parameter_range(
        &self,
        _id: &CameraParameter,
    ) -> Result<&CameraParameterRange, Error> {
        todo!("Not implemented yet.")
    }

    fn get_characteristics(&self) -> Result<&Vec<CameraCharacteristics>, Error> {
        Ok(&self.descriptor.metadata)
    }

    fn get_resource_token(&self) -> har_types::resources::ResourceToken {
        self.resource_token
    }
}

fn to_rgba32(
    source: &[u8],
    width: &u32,
    height: &u32,
    _stride: &u32,
    fourcc: &String,
) -> Result<Vec<u8>, Error> {
    match fourcc.as_str() {
        "AB24" => {
            // (byte0)               (byte3)
            // +------+------+------+------+
            // | R    | G    | B    | A    |
            // +------+------+------+------+
            Ok(source.to_vec())
        }
        "AR24" => Ok(bgra32_to_rgba(width, height, source)),
        "BA24" => Ok(argb32_to_rgba(width, height, source)),
        "RX24" => Ok(bgrx32_to_rgba(width, height, source)),
        "XR24" => Ok(xbgr32_to_rgba(width, height, source)),
        "NV12" => Ok(nv12_to_rgba(width, height, source)),
        "RGB3" => Ok(rgb3_to_rgba(width, height, source)),
        "YUYV" => Ok(yuyv_to_rgba(width, height, source)),
        _ => Err(Error::Msg(format!("{} is not supported.", fourcc))),
    }
}

fn nv12_to_rgba(width: &u32, height: &u32, source: &[u8]) -> Vec<u8> {
    let dst_size = width * height * RGBA_BYTES_PER_PIXEL;
    let mut rgba_data = vec![0u8; dst_size.try_into().unwrap()];

    let y_size = (width * height) as usize;
    let _uv_size = (width * height / 2) as usize;
    let y_plane = &source[..y_size];
    let uv_plane = &source[y_size..];

    // NV12 to RGB conversion coefficients.
    let c1 = 1.164;
    let c2 = 2.018;
    let c3 = 0.813;
    let c4 = 0.391;
    let c5 = 1.596;
    rgba_data.par_chunks_mut(4).enumerate().for_each(|(i, rgba)| {
        let y_index = i;
        let y = y_plane[y_index] as f32;

        // Calculate the corresponding UV index.
        // For every 2x2 block of Y, there's one UV pair.
        let row = i as u32 / width;
        let col = i as u32 % width;
        let uv_row = row / 2;
        let uv_col = col / 2;
        let uv_index = (uv_row * (width / 2) + uv_col) as usize * 2;

        // Get U and V values.
        let u = uv_plane.get(uv_index).map(|&val| val as f32).unwrap_or(128.0);
        let v = uv_plane.get(uv_index + 1).map(|&val| val as f32).unwrap_or(128.0);

        let y_16 = y - 16.0;
        let u_128 = u - 128.0;
        let v_128 = v - 128.0;

        let r = (c1 * y_16 + c5 * v_128).clamp(0.0, 255.0) as u8;
        let g = (c1 * y_16 - c3 * v_128 - c4 * u_128).clamp(0.0, 255.0) as u8;
        let b = (c1 * y_16 + c2 * u_128).clamp(0.0, 255.0) as u8;

        rgba[0] = r;
        rgba[1] = g;
        rgba[2] = b;
        rgba[3] = 0xFF; // Alpha
    });

    rgba_data
}

fn yuyv_to_rgba(width: &u32, height: &u32, source: &[u8]) -> Vec<u8> {
    let dst_size = width * height * RGBA_BYTES_PER_PIXEL;
    let mut rgba_data = vec![0u8; dst_size.try_into().unwrap()];

    let c1 = 1.164;
    let c2 = 2.018;
    let c3 = 0.813;
    let c4 = 0.391;
    let c5 = 1.596;
    rgba_data
        .par_chunks_mut(8) // Each iteration produces 2 RGBA pixels (8 bytes).
        .enumerate()
        .for_each(|(i, rgba_pair)| {
            let yuyv_index = i * 4;
            if yuyv_index + 3 < source.len() {
                let y0 = source[yuyv_index] as f32;
                let u = source[yuyv_index + 1] as f32;
                let y1 = source[yuyv_index + 2] as f32;
                let v = source[yuyv_index + 3] as f32;

                let u_128 = u - 128.0;
                let v_128 = v - 128.0;

                // Pixel 1 (using Y0, U, V)
                let y0_16 = y0 - 16.0;
                let r0 = (c1 * y0_16 + c5 * v_128).clamp(0.0, 255.0) as u8;
                let g0 = (c1 * y0_16 - c3 * v_128 - c4 * u_128).clamp(0.0, 255.0) as u8;
                let b0 = (c1 * y0_16 + c2 * u_128).clamp(0.0, 255.0) as u8;

                rgba_pair[0] = r0;
                rgba_pair[1] = g0;
                rgba_pair[2] = b0;
                rgba_pair[3] = 0xFF; // Alpha

                // Pixel 2 (using Y1, U, V)
                let y1_16 = y1 - 16.0;
                let r1 = (c1 * y1_16 + c5 * v_128).clamp(0.0, 255.0) as u8;
                let g1 = (c1 * y1_16 - c3 * v_128 - c4 * u_128).clamp(0.0, 255.0) as u8;
                let b1 = (c1 * y1_16 + c2 * u_128).clamp(0.0, 255.0) as u8;

                rgba_pair[4] = r1;
                rgba_pair[5] = g1;
                rgba_pair[6] = b1;
                rgba_pair[7] = 0xFF; // Alpha
            }
        });

    rgba_data
}

fn bgra32_to_rgba(_width: &u32, _height: &u32, source: &[u8]) -> Vec<u8> {
    // (byte0)               (byte3)
    // +------+------+------+------+
    // | B    | G    | R    | A    |
    // +------+------+------+------+
    let mut rgba_data = source.to_vec();
    rgba_data.par_chunks_mut(4).enumerate().for_each(|(_i, rgba)| {
        let b = rgba[0];
        let r = rgba[2];

        rgba[0] = r;
        rgba[2] = b;
    });

    rgba_data
}

fn argb32_to_rgba(_width: &u32, _height: &u32, source: &[u8]) -> Vec<u8> {
    // (byte0)               (byte3)
    // +------+------+------+------+
    // | A    | R    | G    | B    |
    // +------+------+------+------+
    let mut rgba_data = source.to_vec();
    rgba_data.par_chunks_mut(4).enumerate().for_each(|(_i, rgba)| {
        let a = rgba[0];
        let r = rgba[1];
        let g = rgba[2];
        let b = rgba[3];

        rgba[0] = r;
        rgba[1] = g;
        rgba[2] = b;
        rgba[3] = a;
    });

    rgba_data
}

fn bgrx32_to_rgba(_width: &u32, _height: &u32, source: &[u8]) -> Vec<u8> {
    // (byte0)               (byte3)
    // +------+------+------+------+
    // | X    | B    | G    | R    |
    // +------+------+------+------+
    let mut rgba_data = source.to_vec();
    rgba_data.par_chunks_mut(4).enumerate().for_each(|(_i, rgba)| {
        let b = rgba[1];
        let g = rgba[2];
        let r = rgba[3];

        rgba[0] = r;
        rgba[1] = g;
        rgba[2] = b;
        rgba[3] = 0xFF;
    });

    rgba_data
}

fn xbgr32_to_rgba(_width: &u32, _height: &u32, source: &[u8]) -> Vec<u8> {
    // (byte0)               (byte3)
    // +------+------+------+------+
    // | B    | G    | R    | X    |
    // +------+------+------+------+
    let mut rgba_data = source.to_vec();
    rgba_data.par_chunks_mut(4).enumerate().for_each(|(_i, rgba)| {
        let b = rgba[0];
        let g = rgba[1];
        let r = rgba[2];

        rgba[0] = r;
        rgba[1] = g;
        rgba[2] = b;
        rgba[3] = 0xFF;
    });

    rgba_data
}

fn rgb3_to_rgba(width: &u32, height: &u32, source: &[u8]) -> Vec<u8> {
    let dst_size = width * height * RGBA_BYTES_PER_PIXEL;
    let mut rgba_data = vec![0u8; dst_size.try_into().unwrap()];

    rgba_data.par_chunks_mut(4).enumerate().for_each(|(pixel_index, rgba)| {
        let source_index = pixel_index * 3;
        if source_index + 2 < source.len() {
            rgba[0] = source[source_index]; // R
            rgba[1] = source[source_index + 1]; // G
            rgba[2] = source[source_index + 2]; // B
            rgba[3] = 0xFF; // A
        } else {
            // Handle the case where there aren't enough source bytes for a full pixel.
            rgba[0] = 0;
            rgba[1] = 0;
            rgba[2] = 0;
            rgba[3] = 0xFF;
        }
    });

    rgba_data
}

/// A record of a buffer.
#[derive(Clone)]
pub struct BufferRecord {
    id: u32,
    in_use: bool,
    buffer: Arc<RwLock<Vec<u8>>>,
}
