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

use crate::camera::configuration;

use har_platform_api::camera::*;
use har_platform_api::consts::RGBA_BYTES_PER_PIXEL;
use har_platform_api::error::Error;
use har_platform_api::looper::ResourceManagerClient;
use har_platform_api::vehicle_data::VehicleDataType;
use har_types::resources::ResourceToken;

use glob::glob;

use std::collections::{BTreeMap, HashMap, LinkedList};
use std::fs;
use v4l2r::bindings::v4l2_query_ext_ctrl;
use v4l2r::ioctl::*;
use v4l2r::memory::{MemoryType, MmapHandle};
use v4l2r::Format;
use v4l2r::QueueType::*;
use yuv::{YuvRange, YuvStandardMatrix};

use std::os::fd::AsFd;
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::Duration;

use log::{debug, error, info, warn};
use serde_json::Value;

#[cfg(not(target_os = "linux"))]
panic!("This implementation only supports linux.");

static DEVICE_PATH_PREFIX: &str = "/dev/video";

/// Manages Linux V4L2 camera devices.
///
/// This struct is responsible for enumerating available video capture devices, loading their
/// configurations, and managing the lifecycle of active `CameraDevice` instances.
pub struct CameraManager {
    // List of camera device descriptors. CameraManager will share a clone of this list with its clients.
    camera_list: BTreeMap<String, CameraDescriptor>,
    // List of CameraDevice objects that are currently being used.
    active_camera_list: HashMap<String, Arc<Mutex<CameraDevice>>>,
    resource_manager_client: ResourceManagerClient,
}

impl CameraManager {
    fn enumerate_cameras() -> BTreeMap<String, CameraDescriptor> {
        let configurations = match Self::load_camera_configurations() {
            Ok(v) => v,
            Err(_) => {
                warn!("Failed to read camera configurations.");
                HashMap::new()
            }
        };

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

                            debug!("{} is valid; {}", device_path.display(), caps);
                            let metadata = match configurations.get(&device_str) {
                                Some(v) => {
                                    debug!("Found metadata for {}.", device_str);
                                    v.clone()
                                }
                                None => {
                                    debug!("Not found metadata for {}.", device_str);
                                    Vec::new()
                                }
                            };

                            cameras.insert(
                                device_str.clone(),
                                CameraDescriptor {
                                    id: device_str,
                                    metadata,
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

    fn load_camera_configurations() -> Result<HashMap<String, Vec<CameraCharacteristics>>, Error> {
        let json_string: String = fs::read_to_string(
            "crates/reference/platforms/har-platform-linux/data/camera-config-linux.json",
        )?;
        let device_info_json: Value = serde_json::from_str(json_string.as_str())?;
        let camera_attributes = device_info_json["cameras"].as_array().unwrap();
        let mut result: HashMap<String, Vec<CameraCharacteristics>> = HashMap::new();
        for entry in camera_attributes.iter() {
            // For each camera entry.
            let id = entry.get("id").unwrap().as_str().unwrap(); // Must exist.
            let mut attrs = Vec::new();
            match entry.get("metadata") {
                Some(raw_characteristics) => {
                    for (k, v) in raw_characteristics.as_object().unwrap().into_iter() {
                        match configuration::build_camera_characteristics(k, v) {
                            Ok(v) => attrs.push(v),
                            Err(msg) => info!("Failed to convert ({}, {}), ignored. {}", k, v, msg),
                        }
                    }
                }
                None => info!("{} does not have any metadata field.", id),
            }

            result.insert(id.to_string(), attrs);
        }

        Ok(result)
    }

    /// Finds a camera device ID matching the specified location.
    pub fn find_camera_by_location(&self, desired: &CameraLocation) -> Option<String> {
        for (id, desc) in self.camera_list.iter() {
            for attr in desc.metadata.iter() {
                if let CameraCharacteristics::Location(ref loc) = attr {
                    if std::mem::discriminant(desired) == std::mem::discriminant(loc) {
                        return Some(id.clone());
                    }
                }
            }
        }

        None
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

#[derive(Clone)]
/// Represents an active V4L2 camera device.
pub struct CameraDevice {
    // A handle to manage v4l capture device.
    device_handle: Arc<v4l2r::device::Device>,
    // A data structure that describes this camera device.
    descriptor: CameraDescriptor,
    // A callback to receive frame buffers.
    callback: Option<Arc<Mutex<dyn ICameraStreamListener + Send>>>,
    buffers: Arc<Mutex<LinkedList<BufferRecord>>>,
    running_stream: Arc<std::sync::atomic::AtomicBool>,
    supported_params: BTreeMap<u32, (CameraParameter, CameraParameterRange)>,
    resource_manager_client: ResourceManagerClient,
    resource_token: ResourceToken,
}

static MAX_NUM_BUFFERS_IN_FLIGHT: usize = 3;

#[derive(Debug)]
struct V4L2QueryExtCtrl {
    id: u32,
    minimum: i64,
    maximum: i64,
    step: u64,
}

impl From<v4l2_query_ext_ctrl> for V4L2QueryExtCtrl {
    fn from(value: v4l2_query_ext_ctrl) -> Self {
        V4L2QueryExtCtrl {
            id: value.id,
            minimum: value.minimum,
            maximum: value.maximum,
            step: value.step,
        }
    }
}

impl CameraDevice {
    /// Creates a new `CameraDevice` from the given descriptor.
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
            Ok(device) => {
                let mut param_list = BTreeMap::new();
                let fd = device.as_fd();
                let mut raw_ctrl_id = 0;
                loop {
                    let ctrl_id = CtrlId::new(raw_ctrl_id).map_err(|e| {
                        Error::Msg(format!("Failed to create the control id: {}", e))
                    })?;
                    match query_ext_ctrl::<V4L2QueryExtCtrl>(
                        &fd,
                        ctrl_id,
                        QueryCtrlFlags::NEXT | QueryCtrlFlags::COMPOUND,
                    ) {
                        Ok(v) => {
                            raw_ctrl_id = v.id;
                            if let Some((id, range)) = Self::convert_from_v4l2_control(&v) {
                                param_list.insert(v.id, (id, range));
                            } else {
                                debug!("Ignore unknown / unsupported control id: 0x{:0x}).", v.id,);
                            }
                        }
                        Err(e) => {
                            let e = std::io::Error::from_raw_os_error(e.into_errno());
                            if e.kind() == std::io::ErrorKind::InvalidInput {
                                break;
                            }
                        }
                    }
                }

                Ok(Arc::new(Mutex::new(CameraDevice {
                    device_handle: Arc::new(device),
                    descriptor: descriptor.clone(),
                    callback: None,
                    buffers: Arc::new(Mutex::new(buffers)),
                    running_stream: Arc::new(false.into()),
                    supported_params: param_list,
                    resource_manager_client,
                    resource_token,
                })))
            }
            Err(e) => Err(Error::Msg(format!("Failed to open a target device, {:?}.", e))),
        }
    }

    fn convert_from_v4l2_control(
        desc: &V4L2QueryExtCtrl,
    ) -> Option<(CameraParameter, CameraParameterRange)> {
        let param_range = CameraParameterRange {
            min: desc.minimum as i32,
            max: desc.maximum as i32,
            step: desc.step as i32,
        };
        match desc.id {
            0x00980900 => Some((CameraParameter::Brightness, param_range)),
            0x00980901 => Some((CameraParameter::Contrast, param_range)),
            0x00980902 => Some((CameraParameter::Saturation, param_range)),
            0x00980903 => Some((CameraParameter::Hue, param_range)),
            0x0098090C => Some((CameraParameter::AutoWhiteBalance, param_range)),
            0x00980910 => Some((CameraParameter::Gamma, param_range)),
            0x00980911 => Some((CameraParameter::Exposure, param_range)),
            0x00980912 => Some((CameraParameter::AutoExposure, param_range)),
            0x00980913 => Some((CameraParameter::Gain, param_range)),
            0x0098091A => Some((CameraParameter::WhiteBalanceTemperature, param_range)),
            0x0098091B => Some((CameraParameter::Sharpness, param_range)),
            _ => None,
        }
    }

    fn convert_to_v4l2_control(desc: &CameraParameter) -> Option<u32> {
        match desc {
            CameraParameter::Brightness => Some(0x00980900),
            CameraParameter::Contrast => Some(0x00980901),
            CameraParameter::Saturation => Some(0x00980902),
            CameraParameter::Hue => Some(0x00980903),
            CameraParameter::AutoWhiteBalance => Some(0x0098090C),
            CameraParameter::Gamma => Some(0x00980910),
            CameraParameter::Exposure => Some(0x00980911),
            CameraParameter::AutoExposure => Some(0x00980912),
            CameraParameter::Gain => Some(0x00980913),
            CameraParameter::WhiteBalanceTemperature => Some(0x0098091A),
            CameraParameter::Sharpness => Some(0x0098091B),
        }
    }
}

impl ICameraDevice for CameraDevice {
    fn start(
        &mut self,
        _configuration: &CameraStreamConfiguration,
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

        let frame_interval = 33; // in milliseconds.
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
                let rgba_img = match rgba_result {
                    Ok(result) => result,
                    Err(err) => {
                        error!("Error processing camera image: {:?}", err);
                        return;
                    }
                };
                match listener.lock() {
                    Ok(mut callback) => {
                        let mut buffer_to_send: Option<BufferRecord> = None;
                        match self_clone.buffers.lock() {
                            Ok(mut buffers) => {
                                let iter = buffers.iter_mut();
                                for rec in iter {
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
                            Err(e) => error!("Failed to lock a buffer record list, {:?}.", e),
                        }

                        let timestamp_in_nsec = cap_dqbuf.timestamp().tv_sec * 1_000_000_000
                            + cap_dqbuf.timestamp().tv_usec * 1_000;
                        if let Some(desc) = buffer_to_send {
                            let raw_image = har_types::resources::RawImageData {
                                data: Arc::new(rgba_img),
                                width: capture_format.width as _,
                                height: capture_format.height as _,
                            };

                            let token = self_clone.resource_token;
                            let camera_fb_result =
                                self_clone.resource_manager_client.update(token, raw_image);
                            match camera_fb_result {
                                Err(err) => {
                                    error!("Failed to send camera image to renderer: {err:?}")
                                }
                                Ok(_) => {
                                    let _ = callback.on_event(CameraStreamEvent::NewFrameBuffer(
                                        FrameBufferEventDesc {
                                            buffer_id: desc.id,
                                            width: capture_format.width as usize,
                                            height: capture_format.height as usize,
                                            stride: capture_format.plane_fmt[0].bytesperline
                                                as usize,
                                            format: CameraColorFormat::RGBA32,
                                            timestamp: FrameBufferTimestamp {
                                                nsec: timestamp_in_nsec as u64,
                                            },
                                            data: FrameBufferShared::new(&desc.buffer),
                                            metadata: None,
                                            resource_token: token,
                                        },
                                    ));
                                }
                            }
                        };
                    }
                    Err(e) => error!(
                        "Skip current frame because we failed to acquire a listener object {:?}.",
                        e
                    ),
                }

                // Return a v4l2 buffer for the next capture. It's safe to return because
                // its contents were copied during a color space conversion.
                let _ = qbuf::<_, ()>(&fd, cap_dqbuf)
                    .map_err(|e| Error::Msg(format!("Failed to queue a buffer: {}", e)));

                counter = counter.wrapping_add(1);

                // By default, we're going to capture a new frame at every 33ms.
                thread::sleep(Duration::from_millis(frame_interval));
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
                let iter = buffers.iter_mut();
                for rec in iter {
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
        Ok(self.descriptor.parameters.keys().cloned().collect())
    }

    fn set_int_parameter(&mut self, id: &CameraParameter, value: i32) -> Result<i32, Error> {
        if let Some(_v4l2_cid) = Self::convert_to_v4l2_control(id) {
            /*
            match self.device_handle.lock() {
                Ok(handle) => {
                    let v4l2_value = v4l::control::Control {
                        id: v4l2_cid,
                        value: v4l::control::Value::Integer(value as i64),
                    };

                    match handle.set_control(v4l2_value) {
                        Ok(_) => Ok(value),
                        Err(e) => Err(e.into()),
                    }
                    Ok(value)
                }
                Err(e) => Err(e.into()),
            }
                */
            Ok(value)
        } else {
            Err(Error::Msg(format!("{:?} is not supported.", id)))
        }
    }

    fn set_custom_parameter(&mut self, _value: VehicleDataType) -> Result<VehicleDataType, Error> {
        todo!("Not implemented yet.")
    }

    fn get_int_parameter(&self, id: &CameraParameter) -> Result<i32, Error> {
        if let Some(_v4l2_cid) = Self::convert_to_v4l2_control(id) {
            /*
            match self.device_handle.lock() {
                Ok(handle) => match handle.control(v4l2_cid) {
                    Ok(v) => match v.value {
                        v4l::control::Value::Integer(val) => Ok(val as i32),
                        _ => Err(Error::Msg(format!("Unsupportef format."))),
                    },
                    Err(e) => Err(e.into()),
                },
                Err(e) => Err(e.into()),
            }
            */
            Ok(0)
        } else {
            Err(Error::Msg(format!("{:?} is not supported.", id)))
        }
    }

    fn get_custom_parameter(&self, _id: &str) -> Result<VehicleDataType, Error> {
        todo!("Not implemented yet.")
    }

    fn get_int_parameter_range(
        &self,
        id: &CameraParameter,
    ) -> Result<&CameraParameterRange, Error> {
        if let Some(ref v4l2_cid) = Self::convert_to_v4l2_control(id) {
            Ok(&self.supported_params.get(v4l2_cid).unwrap().1)
        } else {
            Err(Error::Msg(format!("{:?} is not supported.", id)))
        }
    }

    fn get_characteristics(&self) -> Result<&Vec<CameraCharacteristics>, Error> {
        Ok(&self.descriptor.metadata)
    }

    fn get_resource_token(&self) -> har_types::resources::ResourceToken {
        self.resource_token
    }
}

#[derive(Clone)]
/// Record of a buffer used for camera capture.
pub struct BufferRecord {
    id: u32,
    in_use: bool,
    buffer: Arc<RwLock<Vec<u8>>>,
}

fn to_rgba32(
    source: &[u8],
    width: &u32,
    height: &u32,
    _stride: &u32,
    fourcc: &String,
) -> Result<Vec<u8>, Error> {
    let width = *width as usize;
    let height = *height as usize;
    let dst_size = width * height * RGBA_BYTES_PER_PIXEL as usize;
    let mut dest = vec![0u8; dst_size];

    match fourcc.as_str() {
        "AR24" => {
            // ARGB to RGBA
            for (src_chunk, dst_chunk) in source.chunks_exact(4).zip(dest.chunks_exact_mut(4)) {
                dst_chunk[0] = src_chunk[1]; // R
                dst_chunk[1] = src_chunk[2]; // G
                dst_chunk[2] = src_chunk[3]; // B
                dst_chunk[3] = src_chunk[0]; // A
            }
            Ok(dest)
        }
        "AB24" => {
            // ABGR to RGBA
            for (src_chunk, dst_chunk) in source.chunks_exact(4).zip(dest.chunks_exact_mut(4)) {
                dst_chunk[0] = src_chunk[3]; // R
                dst_chunk[1] = src_chunk[2]; // G
                dst_chunk[2] = src_chunk[1]; // B
                dst_chunk[3] = src_chunk[0]; // A
            }
            Ok(dest)
        }
        "BA24" => {
            // BGRA to RGBA
            for (src_chunk, dst_chunk) in source.chunks_exact(4).zip(dest.chunks_exact_mut(4)) {
                dst_chunk[0] = src_chunk[2]; // R
                dst_chunk[1] = src_chunk[1]; // G
                dst_chunk[2] = src_chunk[0]; // B
                dst_chunk[3] = src_chunk[3]; // A
            }
            Ok(dest)
        }
        "YUYV" | "UYVY" | "NV12" => {
            // YUV to RGBA conversion is a color space conversion, not a simple byte re-ordering.
            let conversion_result = match fourcc.as_str() {
                "YUYV" => {
                    let image = yuv::YuvPackedImage {
                        yuy: source,
                        yuy_stride: (width * 2) as u32,
                        width: width as u32,
                        height: height as u32,
                    };
                    yuv::yuyv422_to_rgba(
                        &image,
                        &mut dest,
                        (width * 4) as u32,
                        YuvRange::Full,
                        YuvStandardMatrix::Bt709,
                    )
                }
                "UYVY" => {
                    let image = yuv::YuvPackedImage {
                        yuy: source,
                        yuy_stride: (width * 2) as u32,
                        width: width as u32,
                        height: height as u32,
                    };
                    yuv::uyvy422_to_rgba(
                        &image,
                        &mut dest,
                        (width * 4) as u32,
                        YuvRange::Full,
                        YuvStandardMatrix::Bt709,
                    )
                }
                "NV12" => {
                    let total_size = width * height;
                    let u_v_start_index = total_size;

                    let y_plane = &source[0..u_v_start_index];
                    let uv_plane = &source[u_v_start_index..];

                    let image = yuv::YuvBiPlanarImage {
                        y_plane,
                        y_stride: width as u32,
                        uv_plane,
                        uv_stride: width as u32,
                        width: width as u32,
                        height: height as u32,
                    };
                    yuv::yuv_nv12_to_rgba(
                        &image,
                        &mut dest,
                        (width * 4) as u32,
                        YuvRange::Full,
                        YuvStandardMatrix::Bt709,
                        yuv::YuvConversionMode::Balanced,
                    )
                }
                _ => unreachable!(),
            };

            conversion_result.map_err(|e| {
                Error::Msg(format!("Failed to convert {} to RGBA: {:?}", fourcc, e))
            })?;
            Ok(dest)
        }
        _ => Err(Error::Msg(format!("{} is not supported.", fourcc))),
    }
}

/// Utility fn to translate a `[u8]` to `[i16]`.
pub fn u8_to_i16_slice(bytes: &[u8]) -> Result<Vec<i16>, &'static str> {
    if !bytes.len().is_multiple_of(2) {
        return Err("Input byte slice length must be even.");
    }

    let mut result = Vec::with_capacity(bytes.len() / 2);
    for chunk in bytes.chunks_exact(2) {
        // `from_ne_bytes` handles native endianness automatically.
        let value = i16::from_ne_bytes([chunk[0], chunk[1]]);
        result.push(value);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::CameraManager;
    use har_platform_api::camera::*;
    use har_platform_api::error::Error;

    use env_logger;
    use har_platform_api::looper::create_resource_manager_client;
    use har_types::resources::ResourceToken;
    use once_cell::sync::Lazy;

    use std::collections::BTreeMap;
    use std::os::unix::io::FromRawFd;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc::channel;
    use std::sync::{Arc, Condvar, Mutex};
    use std::thread;
    use std::time::Duration;

    use v4l2r::memory::{MemoryType, MmapHandle};
    use v4l2r::nix::fcntl::{open, OFlag};
    use v4l2r::nix::sys::stat::Mode;
    use v4l2r::{ioctl::*, Format, QueueType::*};

    pub struct CameraStreamListener {
        pub on_new_frame_arrived:
            Option<Arc<Mutex<dyn FnMut(Vec<u8>, usize, usize, usize) + Send + Sync>>>,
        pub on_new_stream_event: Option<Arc<Mutex<dyn FnMut(CameraStreamEventDesc) + Send + Sync>>>,
        pub device_handle: Arc<Mutex<dyn ICameraDevice + Send>>,
    }

    impl ICameraStreamListener for CameraStreamListener {
        fn on_event(&mut self, event: CameraStreamEvent) -> Result<(), Error> {
            let frame_callback_wrapper = self.on_new_frame_arrived.clone();
            let event_callback_wrapper = self.on_new_stream_event.clone();
            match event {
                CameraStreamEvent::NewFrameBuffer(desc) => match frame_callback_wrapper {
                    Some(cb_handle) => match cb_handle.lock() {
                        Ok(mut callback) => {
                            let data = desc.data.read();
                            callback(data.to_vec(), desc.width, desc.height, desc.stride);

                            match self.device_handle.lock() {
                                Ok(mut handle) => {
                                    handle.done_with_frame(desc.clone());
                                    Ok(())
                                }
                                Err(e) => Err(Error::Msg(format!(
                                    "Failed to lock a device handle, {:?}.",
                                    e
                                ))),
                            }
                        }
                        Err(e) => {
                            Err(Error::Msg(format!("Failed to lock a callback object, {:?}.", e)))
                        }
                    },
                    None => {
                        /* Nothing to do with an empty event. */
                        Ok(())
                    }
                },
                CameraStreamEvent::StreamStarted(_) => Ok(()),
                CameraStreamEvent::StreamStopped(desc) => match event_callback_wrapper {
                    Some(cb_handle) => match cb_handle.lock() {
                        Ok(mut callback) => {
                            callback(desc);
                            Ok(())
                        }
                        Err(e) => Err(Error::Msg(format!(
                            "Failed to obtain an event callback method, {:?}",
                            e
                        ))),
                    },
                    None => Ok(()),
                },
                CameraStreamEvent::StreamHang(_) => Ok(()),
            }
        }
    }

    fn init_logger() {
        let _ = env_logger::builder().is_test(true).try_init();
    }

    #[test]
    fn enumerate_camera_devices() {
        init_logger();

        let cameras = CameraManager::enumerate_cameras();
        log::debug!("Found {} capture devices.", cameras.len());
    }

    #[test]
    fn create_camera_manager() {
        let (tx, _) = channel();
        let client = create_resource_manager_client(tx);
        let _mgr = match CameraManager::new(client) {
            Ok(handle) => handle,
            Err(e) => {
                panic!("Failed to instantiate CameraManager object, {:?}.", e);
            }
        };
    }

    #[test]
    fn create_camera_device() {
        init_logger();

        let (tx, _) = channel();
        let client = create_resource_manager_client(tx);
        let mut mgr = match CameraManager::new(client) {
            Ok(handle) => handle,
            Err(e) => {
                panic!("Failed to instantiate CameraManager object, {:?}.", e);
            }
        };

        let cameras = mgr.get_camera_list();
        if cameras.is_empty() {
            log::debug!("Skip this test because no camera device is available.");
            return;
        }

        for desc in cameras.iter() {
            let dummy_token = ResourceToken::new(0, 0);
            match mgr.open(&desc.id, dummy_token) {
                Ok(_) => log::debug!("A camera {} has been opened successfully.", desc.id),
                Err(e) => panic!("Failed to open a camera {}, {:?}", desc.id, e),
            };
        }
    }

    static FRAME_COUNT: AtomicUsize = AtomicUsize::new(0);
    fn frame_counter_callback(data: Vec<u8>, _width: usize, height: usize, stride: usize) {
        if data.len() != (stride * height) {
            log::warn!(
                "The size of data {} is not matched to the expected value {}.",
                data.len(),
                stride * height
            );
        }

        FRAME_COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }

    static STREAM_STOPPED_COND: Lazy<Arc<(Mutex<bool>, Condvar)>> =
        Lazy::new(|| Arc::new((Mutex::new(false), Condvar::new())));
    fn event_callback(_desc: CameraStreamEventDesc) {
        init_logger();

        log::debug!("Received a notification - stream has been stopped.");
        let (lock, cvar) = &**Lazy::force(&STREAM_STOPPED_COND);
        match lock.lock() {
            Ok(mut stopped) => {
                *stopped = true;
                cvar.notify_all();
            }
            Err(e) => {
                log::error!("Failed to access a boolean flag to manage a video stream, {:?}", e)
            }
        };
    }

    #[test]
    #[ignore]
    fn start_video_stream() {
        init_logger();

        let (tx, _) = channel();
        let client = create_resource_manager_client(tx);
        let mut mgr = match CameraManager::new(client) {
            Ok(handle) => handle,
            Err(e) => {
                panic!("Failed to instantiate CameraManager object, {:?}.", e);
            }
        };

        let cameras = mgr.get_camera_list();
        if cameras.is_empty() {
            log::debug!("Skip this test because no camera device is available.");
            return;
        }

        let config = CameraStreamConfiguration {
            width: 640,
            height: 360,
            frame_rate: FrameRate::new(30, 1),
            format: CameraColorFormat::RGBA32,
        };

        for desc in cameras.iter() {
            let dummy_token = ResourceToken::new(0, 0);
            let device = match mgr.open(&desc.id, dummy_token) {
                Ok(v) => v,
                Err(e) => {
                    panic!("Failed to open a camera {}, {:?}", desc.id, e);
                }
            };

            let listener = Arc::new(Mutex::new(CameraStreamListener {
                on_new_frame_arrived: None,
                on_new_stream_event: Some(Arc::new(Mutex::new(event_callback))),
                device_handle: device.clone(),
            }));

            match device.lock() {
                Ok(mut handle) => {
                    match handle.start(&config, listener) {
                        Ok(_) => log::debug!("Successfully started a video stream."),
                        Err(e) => panic!("Failed to start a video stream, {:?}", e),
                    };

                    // Let a stream be running for a while.
                    thread::sleep(Duration::from_millis(500));

                    // Request stopping a stream.
                    handle.stop();

                    // Wait for a notification.
                    let (lock, cvar) = &**Lazy::force(&STREAM_STOPPED_COND);
                    let mut stopped = lock.lock().unwrap();
                    while !*stopped {
                        stopped = cvar.wait(stopped).unwrap();
                    }

                    log::debug!("Received a notification.");
                }

                Err(e) => panic!("Failed to obtain a device handle, {:?}", e),
            };
        }

        // Reset a condition.
        let (lock, _cvar) = &**Lazy::force(&STREAM_STOPPED_COND);
        match lock.lock() {
            Ok(mut stopped) => {
                *stopped = false;
            }
            Err(e) => panic!("Failed to reset a condition variable, {:?}", e),
        }
    }

    #[test]
    #[ignore]
    fn forward_frame_buffers() {
        init_logger();

        let (tx, _) = channel();
        let client = create_resource_manager_client(tx);
        let mut mgr = match CameraManager::new(client) {
            Ok(handle) => handle,
            Err(e) => {
                panic!("Failed to instantiate CameraManager object, {:?}.", e);
            }
        };

        let cameras = mgr.get_camera_list();
        if cameras.is_empty() {
            log::debug!("Skip this test because no camera device is available.");
            return;
        }

        let config = CameraStreamConfiguration {
            width: 640,
            height: 360,
            frame_rate: FrameRate::new(30, 1),
            format: CameraColorFormat::RGBA32,
        };

        for desc in cameras.iter() {
            let dummy_token = ResourceToken::new(0, 0);
            let device = match mgr.open(&desc.id, dummy_token) {
                Ok(v) => v,
                Err(e) => {
                    panic!("Failed to open a camera {}, {:?}", desc.id, e);
                }
            };

            let listener = Arc::new(Mutex::new(CameraStreamListener {
                on_new_frame_arrived: Some(Arc::new(Mutex::new(frame_counter_callback))),
                on_new_stream_event: Some(Arc::new(Mutex::new(event_callback))),
                device_handle: device.clone(),
            }));

            match device.lock() {
                Ok(mut handle) => {
                    match handle.start(&config, listener) {
                        Ok(_) => log::debug!("Successfully started a video stream."),
                        Err(e) => panic!("Failed to start a video stream, {:?}", e),
                    };
                }

                Err(e) => panic!("Failed to obtain a device handle, {:?}", e),
            };

            // Let a stream be running for a while.
            while FRAME_COUNT.load(Ordering::SeqCst) < 5 {
                thread::sleep(Duration::from_millis(500));
            }

            match device.lock() {
                Ok(mut handle) => {
                    // Request stopping a stream.
                    handle.stop();

                    // Wait for a notification.
                    let (lock, cvar) = &**Lazy::force(&STREAM_STOPPED_COND);
                    let mut stopped = lock.lock().unwrap();
                    while !*stopped {
                        stopped = cvar.wait(stopped).unwrap();
                    }
                }
                Err(e) => {
                    panic!("Failed to obtain a device handle to stop a stream, {:?}", e)
                }
            }

            // Reset a frame counter for another iteration.
            FRAME_COUNT.store(0_usize, Ordering::SeqCst);
            thread::sleep(Duration::from_millis(100));
        }

        // Reset a condition.
        let (lock, _cvar) = &**Lazy::force(&STREAM_STOPPED_COND);
        match lock.lock() {
            Ok(mut stopped) => {
                *stopped = false;
            }
            Err(e) => panic!("Failed to reset a condition variable, {:?}", e),
        }
    }

    #[test]
    #[ignore]
    fn verify_v4l2r_ioctl_api() {
        env_logger::init();

        // Open a target device.
        let device_str = "/dev/video0";
        let device_path = std::path::PathBuf::from(&device_str);
        // SAFETY: The file descriptor is valid as it was just opened successfully.
        let mut fd = unsafe {
            std::fs::File::from_raw_fd(
                open(&device_path, OFlag::O_RDWR | OFlag::O_CLOEXEC, Mode::empty())
                    .unwrap_or_else(|_| panic!("Cannot open {}.", device_path.display())),
            )
        };

        // Qualify a target device.
        let caps: Capability = querycap(&fd).expect("Failed to query the capability.");
        log::info!(
            "Device: {}\n\tDriver: {}\n\tBus: {}\n\tCaps: {}",
            caps.card,
            caps.driver,
            caps.bus_info,
            caps.capabilities
        );

        // Configure the capture format.
        let formats = FormatIterator::new(&fd, VideoCapture)
            .map(|f| (f.pixelformat, f))
            .collect::<BTreeMap<_, _>>();
        log::info!("Capture formats:");
        for (_, fmtdesc) in formats.iter() {
            log::info!("\t{}", fmtdesc);
        }

        let mut capture_format: Format =
            g_fmt(&fd, VideoCapture).expect("Failed to get a current capture format.");
        log::info!("Current format: {:?}", capture_format);
        capture_format.width = 1280;
        capture_format.height = 720;

        let capture_format: Format = s_fmt(&mut fd, (VideoCapture, &capture_format))
            .expect("Failed to adjust a capture format.");
        log::info!("Adjusted format: {:?}", capture_format);

        let num_buffers: usize =
            reqbufs(&fd, VideoCapture, MemoryType::Mmap, 3, MemoryConsistency::empty())
                .expect("Failed to allocate capture buffers");
        log::info!("Allocated capture buffers: {}", num_buffers);

        let mut buffer_mappings = Vec::new();
        for i in 0..num_buffers {
            let query_buf: QueryBuffer =
                querybuf(&fd, VideoCapture, i).expect("Failed to query a buffer.");
            log::info!(
                "Capture buffer {} at offset 0x{:0x}, length 0x{:0x}",
                i,
                query_buf.planes[0].mem_offset,
                query_buf.planes[0].length
            );
            buffer_mappings.push(
                mmap(&fd, query_buf.planes[0].mem_offset, query_buf.planes[0].length)
                    .expect("Failed to map a buffer."),
            );
        }

        // Capture a few frames.
        streamon(&fd, VideoCapture).expect("Failed to start a stream.");

        for i in 0..5 {
            // Try to capture 5 frames.
            let index = i % num_buffers;
            let mut cap_qbuf = QBuffer::<MmapHandle>::new(VideoCapture, index as u32);
            cap_qbuf.planes = vec![QBufPlane::new(0)];
            qbuf::<_, ()>(&fd, cap_qbuf).expect("Failed to queue a buffer.");

            let cap_dqbuf: V4l2Buffer =
                dqbuf(&fd, VideoCapture).expect("Failed to dequeue capture buffer");
            let bytes_used = *cap_dqbuf.get_first_plane().bytesused as usize;
            log::info!(
                "Buffer {:#5}, index: {:#2}, bytes used: {:#6}",
                cap_dqbuf.sequence(),
                cap_dqbuf.index(),
                bytes_used
            );
        }

        // Release the resources.
        streamoff(&fd, VideoCapture).expect("Failed to stop a stream.");
        drop(buffer_mappings);
        reqbufs::<()>(&fd, VideoCapture, MemoryType::Mmap, 0, MemoryConsistency::empty())
            .expect("Failed to releaes capture buffers.");

        // fd will be automatically dropped.
    }
}
