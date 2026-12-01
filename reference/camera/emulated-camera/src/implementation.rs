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

use crate::configuration;

use har_platform_api::camera::*;
use har_platform_api::error::Error;
use har_platform_api::vehicle_data::{vehicle_data_new, VehicleDataType};
use yuvutils_rs::rgba_to_yuv_nv12;

use std::collections::{BTreeMap, HashMap, LinkedList};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use std::{fs, thread};

use har_platform_api::looper::ResourceManagerClient;
use har_types::resources::ResourceToken;
use log::{debug, error, info, warn};
use serde_json::Value;

pub struct CameraManager {
    camera_list: BTreeMap<String, CameraDescriptor>,
    active_camera_list: HashMap<String, Arc<Mutex<dyn ICameraDevice + Send>>>,
    configuration_path: Option<String>,
    _resource_manager_client: ResourceManagerClient,
}

struct CameraConfiguration {
    characteristics: Vec<CameraCharacteristics>,
    parameters: HashMap<CameraParameter, CameraParameterDescriptor>,
}

impl CameraManager {
    pub fn from_configuration_file(
        path_to_config: &String,
        resource_manager_client: ResourceManagerClient,
    ) -> Result<Box<Self>, Error> {
        let arg = Some(path_to_config.clone());
        match CameraManager::enumerate_cameras(&arg) {
            Ok(cameras) => {
                if cameras.is_empty() {
                    warn!("No camera device exists.");
                }

                Ok(Box::new(CameraManager {
                    camera_list: cameras,
                    active_camera_list: HashMap::new(),
                    configuration_path: Some(path_to_config.clone()),
                    _resource_manager_client: resource_manager_client,
                }))
            }
            Err(e) => Err(e),
        }
    }

    fn enumerate_cameras(
        path_to_config: &Option<String>,
    ) -> Result<BTreeMap<String, CameraDescriptor>, Error> {
        let configurations = match Self::load_camera_configurations(path_to_config) {
            Ok(v) => v,
            Err(e) => {
                warn!("Failed to read camera configurations (error: {:?}).", e);
                warn!("Using a default configuration instead.");
                Self::load_camera_configurations(&None)?
            }
        };

        let mut cameras = BTreeMap::new();
        for (id, config) in configurations {
            cameras.insert(
                id.clone(),
                CameraDescriptor {
                    id,
                    metadata: config.characteristics,
                    parameters: config.parameters,
                },
            );
        }

        Ok(cameras)
    }

    fn load_camera_configurations(
        path_to_config: &Option<String>,
    ) -> Result<HashMap<String, CameraConfiguration>, Error> {
        let raw_string: String = match path_to_config {
            Some(path) => fs::read_to_string(path)?,
            None => include_str!("../data/camera-config-emulated.json").to_string(),
        };
        let device_info_json: Value = serde_json::from_str(&raw_string.as_str())?;
        let camera_attributes = device_info_json["cameras"].as_array().unwrap();
        let mut configs: HashMap<String, CameraConfiguration> = HashMap::new();
        for (_, entry) in camera_attributes.iter().enumerate() {
            let id = entry.get("id").unwrap().as_str().unwrap();
            let mut attrs = Vec::new();
            match entry.get("metadata") {
                Some(characteristics) => {
                    for (k, v) in characteristics.as_object().unwrap().into_iter() {
                        match configuration::build_camera_characteristics(k, v) {
                            Ok(v) => attrs.push(v),
                            Err(msg) => error!("Failed to convert ({}, {}). Error: {}", k, v, msg),
                        }
                    }
                }
                None => info!("{} does not have any metadata field.", id),
            }

            let mut params = HashMap::new();
            match entry.get("parameters") {
                Some(parameters) => {
                    for (k, v) in parameters.as_object().unwrap().into_iter() {
                        match configuration::build_camera_parameters(k, v) {
                            Ok((key, range, value)) => {
                                params.insert(key, CameraParameterDescriptor { range, value });
                            }
                            Err(msg) => error!("Failed to convert ({}, {}). Error: {}", k, v, msg),
                        }
                    }
                }
                None => info!("{} does not support any parameters/controls.", id),
            }

            configs.insert(
                id.to_string(),
                CameraConfiguration { characteristics: attrs, parameters: params },
            );
        }

        Ok(configs)
    }
}

impl ICameraManager for CameraManager {
    fn new(resource_manager_client: ResourceManagerClient) -> Result<Box<Self>, Error> {
        match CameraManager::enumerate_cameras(&None) {
            Ok(cameras) => {
                if cameras.is_empty() {
                    warn!("No camera device exists.");
                }

                Ok(Box::new(CameraManager {
                    camera_list: cameras,
                    active_camera_list: HashMap::new(),
                    configuration_path: None,
                    _resource_manager_client: resource_manager_client,
                }))
            }
            Err(e) => Err(e),
        }
    }

    fn open(
        &mut self,
        id: &String,
        resource_token: ResourceToken,
    ) -> Result<Arc<Mutex<dyn ICameraDevice + Send>>, Error> {
        if !self.camera_list.contains_key(id) {
            return Err(Error::Msg(format!("A target camera {} does not exist.", id)));
        }

        if self.active_camera_list.contains_key(id) {
            warn!("Camera {id} is already in use.");
        }

        let descriptor = self.camera_list.get(id).unwrap();

        match CameraDevice::new(descriptor, resource_token) {
            Ok(device) => {
                self.active_camera_list.insert(id.clone(), device.clone());
                Ok(device as Arc<Mutex<dyn ICameraDevice + Send>>)
            }
            Err(e) => {
                return Err(Error::Msg(format!(
                    "Failed to open a target camera {}, error: {:?}.",
                    id, e
                )));
            }
        }
    }

    fn close(&mut self, id: &String) -> Result<(), Error> {
        if !self.camera_list.contains_key(id) {
            return Err(Error::Msg(format!("A target camera {id} does not exist.")));
        }

        // Remove a camera associated with a given id from the active camera list and then stop
        // forwarding frames from it.
        match self.active_camera_list.remove(id) {
            Some(camera_device) => match camera_device.lock() {
                Ok(ref mut handle) => handle.stop(),
                Err(_) => {
                    return Err(Error::Msg(format!("Failed to acquire a target camera {id}.")))
                }
            },
            None => debug!("A request to close an inactive camera {id} is safely ignored."),
        }

        Ok(())
    }

    fn get_camera_list(&mut self) -> Vec<CameraDescriptor> {
        if self.camera_list.is_empty() {
            match CameraManager::enumerate_cameras(&self.configuration_path) {
                Ok(cameras) => {
                    self.camera_list = cameras;
                }
                Err(e) => error!("Failed to enumerate camera devices, {:?}.", e),
            }
        }

        self.camera_list.clone().into_values().collect()
    }
}

#[derive(Clone)]
pub struct CameraDevice {
    buffers: Arc<Mutex<LinkedList<BufferRecord>>>,
    callback: Option<Arc<Mutex<dyn ICameraStreamListener + Send>>>,
    descriptor: CameraDescriptor,
    running_thread: Arc<AtomicBool>,
    speed: Arc<AtomicUsize>,
    resource_token: ResourceToken,
}

static MAX_NUM_BUFFERS_IN_FLIGHT: usize = 10;
// White, Yellow, Cyan, Green, Pink, Red, and Blue
static COLORS: &'static [u32] =
    &[0xFFFFFFFF, 0xFF00FFFF, 0xFFFFFF00, 0xFF00FF00, 0xFFFF00FF, 0xFF0000FF, 0xFFFF0000];
impl CameraDevice {
    fn new(
        descriptor: &CameraDescriptor,
        resource_token: ResourceToken,
    ) -> Result<Arc<Mutex<Self>>, Error> {
        let mut buffers = LinkedList::<BufferRecord>::new();
        for idx in 0..MAX_NUM_BUFFERS_IN_FLIGHT {
            buffers.push_back(BufferRecord {
                id: idx as u32,
                in_use: false,
                buffer: Arc::new(RwLock::new(Vec::new())),
            })
        }

        Ok(Arc::new(Mutex::new(CameraDevice {
            buffers: Arc::new(Mutex::new(buffers)),
            callback: None,
            descriptor: descriptor.clone(),
            running_thread: Arc::new(AtomicBool::new(false)),
            speed: Arc::new(AtomicUsize::new(1)),
            resource_token,
        })))
    }

    fn fill_buffer(
        buffer: &mut Vec<u8>,
        width: usize,
        height: usize,
        bpp: usize,
        offset: usize,
        brightness: u32,
        gamma: u32,
        output: &mut Vec<u8>,
        format: CameraColorFormat,
    ) -> Result<(), Error> {
        let mut line = vec![0u32; width];

        // Fill a single line in RGBA32 format.
        let denom = (width / COLORS.len()) + 1;
        let pixel = (brightness as f32).powf(gamma as f32 / 100.0).round() as u32;
        let mask = (0xFF) << 24 | pixel << 16 | pixel << 8 | pixel;
        for i in 0..width {
            let color_index = ((i + offset) % width) / denom;
            let color_value = COLORS[color_index] & mask;
            line[i] = color_value;
        }

        let stride = line.len();
        unsafe {
            let mut dst_ptr = buffer.as_mut_ptr() as *mut u32;

            for _i in 0..height {
                std::ptr::copy(line.as_ptr(), dst_ptr, stride);
                dst_ptr = dst_ptr.wrapping_add(stride);
            }
        }
        match format {
            CameraColorFormat::RGBA32 => {
                let length = width * height * bpp;
                if output.len() < length {
                    output.clear();
                    output.resize(length, 0);
                }
                output.copy_from_slice(buffer);
            }
            CameraColorFormat::NV12 => {
                let sz = width * height;
                let uv_stride: u32 = (width / 2).try_into()?;
                let rgba_stride: u32 = (width * bpp).try_into()?;

                // A few unsafe operations are done here, to manually calculate pointers
                // to where U/V interleaved plane to be stored.
                let y = output.as_mut_ptr();
                let uv = unsafe { y.byte_offset((width * height).try_into()?) };

                let y_plane = unsafe { std::slice::from_raw_parts_mut(y, sz) };
                let uv_plane = unsafe { std::slice::from_raw_parts_mut(uv, sz / 2) };

                rgba_to_yuv_nv12(
                    y_plane,
                    width.try_into()?,
                    uv_plane,
                    uv_stride,
                    buffer,
                    rgba_stride,
                    width.try_into()?,
                    height.try_into()?,
                    yuvutils_rs::YuvRange::Full,
                    yuvutils_rs::YuvStandardMatrix::Bt709,
                );
            }
            _ => unimplemented!("A given color format {:?} is not supported yet.", format),
        }

        Ok(())
    }
}

impl ICameraDevice for CameraDevice {
    fn start(
        &mut self,
        configuration: &CameraStreamConfiguration,
        listener: Arc<Mutex<dyn ICameraStreamListener + Send>>,
    ) -> Result<CameraStreamConfiguration, Error> {
        // Store a client object.
        self.callback = Some(listener.clone());

        let clone = self.clone();
        let width = configuration.width;
        let height = configuration.height;
        let bpp = std::mem::size_of::<u32>() / std::mem::size_of::<u8>();
        let format = configuration.format.clone();
        let interval_in_ms =
            Duration::from_micros((configuration.frame_rate.get_interval() * 1e+6) as u64);
        let resource_token = self.resource_token.clone();
        thread::spawn(move || {
            clone.running_thread.swap(true, Ordering::SeqCst);
            let mut offset = 0;
            let mut buffer = vec![0u8; width * height * bpp]; // buffer for color space conversion.
            loop {
                if !clone.running_thread.load(Ordering::SeqCst) {
                    break;
                }

                let brightness = match clone.descriptor.parameters.get(&CameraParameter::Brightness)
                {
                    Some(desc) => desc.value as u32,
                    None => 255,
                };
                let gamma = match clone.descriptor.parameters.get(&CameraParameter::Gamma) {
                    Some(desc) => desc.value as u32,
                    None => 100,
                };
                match listener.try_lock() {
                    Ok(mut callback) => {
                        let mut buffer_to_send: Option<BufferRecord> = None;
                        match clone.buffers.lock() {
                            Ok(mut buffers) => {
                                let mut iter = buffers.iter_mut();
                                while let Some(rec) = iter.next() {
                                    // TODO: Handle the case no buffer is available.
                                    if rec.in_use {
                                        continue;
                                    }

                                    match rec.buffer.write() {
                                        Ok(mut mem) => {
                                            // fill the current buffer.
                                            let _ = Self::fill_buffer(
                                                &mut buffer,
                                                width,
                                                height,
                                                bpp,
                                                offset,
                                                brightness,
                                                gamma,
                                                &mut *mem,
                                                format.clone(),
                                            );
                                            rec.in_use = true;
                                        }
                                        Err(e) => {
                                            error!("Failed to acquire a memory to write a test pattern, {:?}.", e);
                                            continue;
                                        }
                                    }

                                    buffer_to_send = Some(rec.clone());
                                    offset = (offset + clone.speed.load(Ordering::SeqCst)) % width;
                                    break;
                                }
                            }
                            Err(e) => error!("Failed to lock a buffer record list, {:?}.", e),
                        }

                        let since_the_epoch = SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .expect("Time went backwards");
                        let timestamp_in_nsec = since_the_epoch.as_secs() * 1_000_000_000
                            + since_the_epoch.subsec_micros() as u64 * 1_000;
                        match buffer_to_send {
                            Some(desc) => {
                                let _ = callback.on_event(CameraStreamEvent::NewFrameBuffer(
                                    FrameBufferEventDesc {
                                        buffer_id: desc.id,
                                        width,
                                        height,
                                        stride: width * bpp,
                                        format: CameraColorFormat::RGBA32,
                                        timestamp: timestamp_in_nsec.into(),
                                        data: FrameBufferShared::new(&desc.buffer),
                                        resource_token,
                                        metadata: None,
                                    },
                                ));
                            }
                            None => warn!("No buffer is available."),
                        }
                    }
                    Err(e) => {
                        debug!("Skip current frame because we failed to acquire a listener object, {:?}.", e)
                    }
                }

                thread::sleep(interval_in_ms);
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

        Ok(configuration.clone())
    }

    fn stop(&mut self) {
        self.running_thread.swap(false, Ordering::SeqCst);
    }

    fn get_descriptor(&mut self) -> Result<CameraDescriptor, Error> {
        Ok(self.descriptor.clone())
    }

    fn done_with_frame(&mut self, desc: FrameBufferEventDesc) {
        match self.buffers.lock() {
            Ok(mut buffers) => {
                let mut iter = buffers.iter_mut();
                while let Some(rec) = iter.next() {
                    if rec.id != desc.buffer_id {
                        continue;
                    }

                    rec.in_use = false;
                    return;
                }
            }
            Err(e) => error!("Failed to lock a buffer list, {:?}.", e),
        };
    }

    fn get_parameter_list(&self) -> Result<Vec<CameraParameter>, Error> {
        Ok(self.descriptor.parameters.keys().cloned().collect())
    }

    fn set_int_parameter(&mut self, id: &CameraParameter, value: i32) -> Result<i32, Error> {
        for param in &mut self.descriptor.parameters {
            if *param.0 != *id {
                continue;
            }

            param.1.value = value;
            return Ok(param.1.value);
        }

        Err(Error::Msg(format!("Unsupported id: {:?}.", id)))
    }

    fn set_custom_parameter(&mut self, value: VehicleDataType) -> Result<VehicleDataType, Error> {
        match value {
            VehicleDataType::I32(ref v) => {
                if v.name == "flow" {
                    self.speed.swap(v.data as usize, Ordering::SeqCst);
                } else {
                    warn!("Not supported, {}.", v.name);
                }
            }
            _ => warn!("Not supported, {:?}.", value),
        };

        Ok(value)
    }

    fn get_int_parameter(&self, id: &CameraParameter) -> Result<i32, Error> {
        for param in &self.descriptor.parameters {
            if *param.0 == *id {
                return Ok(param.1.value);
            }
        }

        Err(Error::Msg(format!("Unsupported id: {:?}.", id)))
    }

    fn get_custom_parameter(&self, id: &str) -> Result<VehicleDataType, Error> {
        if id != "flow" {
            Err(Error::Msg(format!("Unsupported id: {}.", id)))
        } else {
            Ok(vehicle_data_new(id, self.speed.load(Ordering::Relaxed) as u32))
        }
    }

    fn get_int_parameter_range(
        &self,
        _id: &CameraParameter,
    ) -> Result<&CameraParameterRange, Error> {
        unimplemented!();
    }

    fn get_characteristics(&self) -> Result<&Vec<CameraCharacteristics>, Error> {
        Ok(&self.descriptor.metadata)
    }

    fn get_resource_token(&self) -> har_types::resources::ResourceToken {
        self.resource_token
    }
}

#[derive(Clone)]
pub struct BufferRecord {
    id: u32,
    in_use: bool,
    buffer: Arc<RwLock<Vec<u8>>>,
}

#[cfg(test)]
mod tests {
    use crate::{implementation::COLORS, CameraDevice};

    use super::CameraManager;
    use har_platform_api::camera::*;
    use har_platform_api::error::Error;

    use har_platform_api::looper::create_resource_manager_client;
    use har_platform_api::vehicle_data::vehicle_data_new;
    use har_types::resources::ResourceToken;
    use rand::prelude::*;

    use log::{debug, error};
    use std::collections::VecDeque;
    use std::sync::mpsc::channel;
    use std::{
        collections::HashMap,
        sync::{Arc, Condvar, Mutex},
        thread,
        time::Duration,
    };

    pub struct CameraStreamListener {
        pub on_new_frame_arrived:
            Option<Arc<Mutex<dyn FnMut(Vec<u8>, usize, usize, usize) + Send + Sync>>>,
        pub on_new_stream_event: Option<Arc<Mutex<dyn FnMut(CameraStreamEventDesc) + Send + Sync>>>,
        pub buffer: Arc<Mutex<Vec<u8>>>,
        pub handle: Arc<Mutex<dyn ICameraDevice + Send>>,

        pub frame_count: usize,
        pub buffer_queue: VecDeque<Vec<u8>>,
        pub stopped_cond: Arc<(Mutex<bool>, Condvar)>,
    }

    impl ICameraStreamListener for CameraStreamListener {
        fn on_event(&mut self, event: CameraStreamEvent) -> Result<(), Error> {
            match event {
                CameraStreamEvent::NewFrameBuffer(desc) => {
                    let data = desc.data.read();

                    self.buffer_queue.push_back(data.to_vec());
                    self.frame_count += 1;

                    match self.handle.lock() {
                        Ok(mut handle) => {
                            handle.done_with_frame(desc.clone());
                            Ok(())
                        }
                        Err(e) => {
                            return Err(Error::Msg(format!(
                                "Failed to lock a device handle, {:?}.",
                                e
                            )));
                        }
                    }
                }
                CameraStreamEvent::StreamStarted(_) => Ok(()),
                CameraStreamEvent::StreamStopped(_desc) => {
                    match self.stopped_cond.0.lock() {
                        Ok(mut v) => {
                            *v = true;
                            self.stopped_cond.1.notify_all();
                        }
                        Err(e) => assert!(
                            false,
                            "Failed to access a boolean flag to manage a video stream, {:?}.",
                            e
                        ),
                    };
                    Ok(())
                }
                CameraStreamEvent::StreamHang(_) => Ok(()),
            }
        }
    }

    fn verify_color_bar_pattern(
        data: &Vec<u8>,
        width: usize,
        height: usize,
        offset: usize,
        brightness: u32,
        gamma: u32,
    ) {
        let num_colors = COLORS.len();
        let denom = (width / num_colors) + 1;
        let length = width * height;
        let pixel = (brightness as f32).powf(gamma as f32 / 100.0).round() as u32;
        let mask = (0xFF) << 24 | pixel << 16 | pixel << 8 | pixel;

        unsafe {
            let mut ptr = data.as_ptr() as *const u32;

            for i in 0..length {
                let color_idx = ((i + offset) % width) / denom;
                let expected = COLORS[color_idx] & mask;
                let read = *ptr;
                assert!(
                    expected == read,
                    "Unexpected value is detected at {}: expected={:#02x}, found={:#02x}, offset={}, brightness={}, gamma={}",
                    i,
                    expected,
                    read, offset, brightness, gamma
                );

                // Move to the next pixel.
                ptr = ptr.wrapping_add(1);
            }
        }
    }

    #[test]
    fn load_configurations() {
        match CameraManager::load_camera_configurations(&None) {
            Ok(configs) => {
                debug!("Successfully load configurations for {} cameras.", configs.len());
                configs
            }
            Err(e) => {
                assert!(false, "Failed to load and parse a configuration, err = {:?}", e);
                HashMap::new()
            }
        };

        let valid_path = "data/camera-config-emulated.json".to_string();
        match CameraManager::load_camera_configurations(&Some(valid_path)) {
            Ok(configs) => {
                debug!("Successfully load configurations for {} cameras.", configs.len());
                configs
            }
            Err(e) => {
                assert!(false, "Failed to load and parse a configuration, err = {:?}", e);
                HashMap::new()
            }
        };

        let path_not_exist = "file/not/exist.json".to_string();
        match CameraManager::load_camera_configurations(&Some(path_not_exist)) {
            Ok(_) => assert!(false, "Unexpectedly successful in loading camera configurations."),
            Err(_) => { /* No action needed for this expected behavior. */ }
        }
    }

    #[test]
    fn enumerate_camera_devices() {
        if let Ok(cameras) = CameraManager::enumerate_cameras(&None) {
            debug!("Found {} capture devices.", cameras.len());
        } else {
            assert!(false, "Failed to enumerate cameras.");
        }
    }

    #[test]
    fn create_camera_manager() {
        let (tx, _) = channel();
        let client = create_resource_manager_client(tx);
        let _mgr = match CameraManager::new(client) {
            Ok(handle) => handle,
            Err(e) => {
                assert!(false, "Failed to create ICameraManager object, {:?}", e);
                return;
            }
        };
    }

    #[test]
    fn create_camera_device() {
        let (tx, _) = channel();
        let client = create_resource_manager_client(tx);
        let mut mgr = match CameraManager::new(client) {
            Ok(handle) => handle,
            Err(e) => {
                assert!(false, "Failed to create ICameraManager object, {:?}", e);
                return;
            }
        };

        let cameras = mgr.get_camera_list();
        assert!(!cameras.is_empty(), "No camera device is available.");

        for desc in cameras.iter() {
            let dummy_token = ResourceToken::new(0, 0);
            assert!(
                mgr.open(&desc.id, dummy_token).is_ok(),
                "Failed to open a camera {}.",
                desc.id
            );
            debug!("A camera {} has been opened successfully.", desc.id);
            assert!(mgr.close(&desc.id).is_ok(), "Failed to close a camera {}", desc.id);
        }
    }

    #[test]
    fn generate_32x16_test_pattern() {
        let width = 32 as usize;
        let height = 16 as usize;
        let length = width * height;
        let bpp = std::mem::size_of::<u32>() / std::mem::size_of::<u8>();
        let format = CameraColorFormat::RGBA32;
        let offset = 0;

        // Prepare u8 buffer for a test.
        let mut buffer = vec![0u8; length * bpp];
        let mut output = vec![0u8; length * bpp];

        // Fill a buffer with a test pattern.u
        let mut rng = rand::rng();
        let brightness = rng.random_range(std::u8::MIN..std::u8::MAX) as u32;
        let gamma = rng.random_range(1..500) as u32;
        assert!(
            CameraDevice::fill_buffer(
                &mut buffer,
                width,
                height,
                bpp,
                offset,
                brightness,
                gamma,
                &mut output,
                format,
            )
            .is_ok(),
            "Failed to fill the buffer."
        );

        // Verify a generated pattern.
        verify_color_bar_pattern(&output, width, height, offset, brightness, gamma);
    }

    static NUM_FRAMES_TO_WAIT: usize = 5;
    static POLLING_INTERVAL_IN_MILLIS: Duration = Duration::from_millis(500);

    #[test]
    fn start_and_stop_data_stream() {
        let config = CameraStreamConfiguration {
            width: 24,
            height: 16,
            frame_rate: FrameRate::new(5, 1),
            format: CameraColorFormat::RGBA32,
        };

        let descriptor = CameraDescriptor {
            id: "emul".to_owned(),
            metadata: Vec::new(),       // empty characteristics.
            parameters: HashMap::new(), // empty parameters.
        };

        let dummy_token = ResourceToken::new(0, 0);

        let device = match CameraDevice::new(&descriptor, dummy_token) {
            Ok(handle) => handle,
            Err(e) => {
                assert!(false, "Failed to initialize a device, {:?}.", e);
                return;
            }
        };

        let listener = Arc::new(Mutex::new(CameraStreamListener {
            on_new_frame_arrived: None,
            on_new_stream_event: None,
            buffer: Arc::new(Mutex::new(Vec::new())),
            handle: device.clone(),
            frame_count: 0,
            buffer_queue: VecDeque::new(),
            stopped_cond: Arc::new((Mutex::new(false), Condvar::new())),
        }));

        match device.lock() {
            Ok(mut handle) => match handle.start(&config, listener.clone()) {
                Ok(_) => debug!("Successfully started a data stream."),
                Err(e) => assert!(false, "Failed to start a data stream, {:?}.", e),
            },
            Err(e) => assert!(false, "Failed to obtain a device handle, {:?}.", e),
        };

        // Let a stream be running a bit a while.
        let mut frame_count = 0;
        while frame_count < NUM_FRAMES_TO_WAIT {
            if let Ok(l) = listener.try_lock() {
                frame_count = l.frame_count;
            }
            thread::sleep(POLLING_INTERVAL_IN_MILLIS);
        }

        let cond = match device.lock() {
            Ok(mut handle) => {
                // Request stopping a data stream.
                handle.stop();

                // Wait for a stream stopped event.
                match listener.lock() {
                    Ok(listener) => Some(listener.stopped_cond.clone()),
                    Err(e) => {
                        error!("Failed to access a condition variable, {:?}.", e);
                        None
                    }
                }
            }
            Err(e) => {
                error!("Failed to obtain a device handle, {:?}.", e);
                None
            }
        };

        assert!(cond.is_some(), "Failed to access a condition variable.");
        let &(ref lock, ref cvar) = &*(cond.unwrap());
        let mut stopped = lock.lock().unwrap();
        while !*stopped {
            let result = cvar.wait_timeout(stopped, Duration::from_secs(1)).unwrap();
            assert!(!result.1.timed_out(), "Timer expired!");

            stopped = result.0;
        }
    }

    #[test]
    fn verify_data_stream_use_case() {
        let (tx, _) = channel();
        let client = create_resource_manager_client(tx);
        let mut mgr = match CameraManager::new(client) {
            Ok(handle) => handle,
            Err(e) => {
                assert!(false, "Failed to create ICameraManager object, {:?}", e);
                return;
            }
        };

        let cameras = mgr.get_camera_list();
        assert!(!cameras.is_empty(), "No camera device is available.");

        let config = CameraStreamConfiguration {
            width: 32,
            height: 16,
            frame_rate: FrameRate::new(10, 1),
            format: CameraColorFormat::RGBA32,
        };

        for _ in 0..3 {
            // Randomly pick parameters for this iteration.
            let mut rng = rand::rng();
            let brightness = rng.random_range(std::u8::MIN..std::u8::MAX) as u32;
            let gamma = rng.random_range(1..500) as u32;
            let speed = rng.random_range(1..10) as u32;

            for desc in cameras.iter() {
                let dummy_token = ResourceToken::new(0, 0);
                let device = match mgr.open(&desc.id, dummy_token) {
                    Ok(v) => v,
                    Err(_) => {
                        assert!(false, "Failed to open a camera {}.", desc.id);
                        continue;
                    }
                };

                let listener = Arc::new(Mutex::new(CameraStreamListener {
                    on_new_frame_arrived: None,
                    on_new_stream_event: None,
                    buffer: Arc::new(Mutex::new(Vec::new())),
                    handle: device.clone(),
                    frame_count: 0,
                    buffer_queue: VecDeque::new(),
                    stopped_cond: Arc::new((Mutex::new(false), Condvar::new())),
                }));

                match device.lock() {
                    Ok(mut handle) => {
                        assert!(
                            handle
                                .set_int_parameter(&CameraParameter::Brightness, brightness as i32)
                                .is_ok(),
                            "Failed to set a brightness."
                        );
                        assert!(
                            handle.set_int_parameter(&CameraParameter::Gamma, gamma as i32).is_ok(),
                            "Failed to set a gamma."
                        );
                        assert!(
                            handle
                                .set_custom_parameter(vehicle_data_new("flow", speed as i32))
                                .is_ok(),
                            "Failed to set a speed."
                        );
                        match handle.start(&config, listener.clone()) {
                            Ok(_) => debug!("Successfully started a data stream."),
                            Err(e) => assert!(false, "Failed to start a data stream, {:?}.", e),
                        }
                    }
                    Err(e) => assert!(false, "Failed to obtain a device handle, {:?}.", e),
                };

                // Let a stream be running a bit a while.
                let mut frame_count = 0;
                while frame_count < NUM_FRAMES_TO_WAIT {
                    if let Ok(l) = listener.try_lock() {
                        frame_count = l.frame_count;
                    }
                    thread::sleep(POLLING_INTERVAL_IN_MILLIS);
                }

                let cond = match device.lock() {
                    Ok(mut handle) => {
                        // Request stopping a data stream.
                        handle.stop();

                        // Wait for a stream stopped event.
                        match listener.lock() {
                            Ok(listener) => Some(listener.stopped_cond.clone()),
                            Err(e) => {
                                error!("Failed to access a condition variable, {:?}.", e);
                                None
                            }
                        }
                    }
                    Err(e) => {
                        error!("Failed to obtain a device handle, {:?}.", e);
                        None
                    }
                };

                assert!(cond.is_some(), "Failed to access a condition variable.");
                let &(ref lock, ref cvar) = &*(cond.unwrap());
                let mut stopped = lock.lock().unwrap();
                while !*stopped {
                    let result = cvar.wait_timeout(stopped, Duration::from_secs(1)).unwrap();
                    assert!(!result.1.timed_out(), "Timer expired!");

                    stopped = result.0;
                }

                let (latest_frame, buffer_len) = match listener.lock() {
                    Ok(mut listener) => {
                        (listener.buffer_queue.pop_back(), listener.buffer_queue.len())
                    }
                    Err(_) => (None, 0),
                };
                let offset = buffer_len * speed as usize % config.width;
                assert!(latest_frame.is_some(), "No frame buffer has arrived.");
                verify_color_bar_pattern(
                    &latest_frame.unwrap(),
                    config.width,
                    config.height,
                    offset,
                    brightness,
                    gamma,
                );

                assert!(mgr.close(&desc.id).is_ok(), "Failed to close a camera {}.", desc.id);
            }
        }
    }
}
