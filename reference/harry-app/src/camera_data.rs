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

#[cfg(feature = "use-emulated-camera")]
use emulated_camera::CameraManager;

#[cfg(feature = "use-emulated-camera")]
use har_platform_api::vehicle_data::vehicle_data_new;

#[cfg(not(feature = "use-emulated-camera"))]
use harry_app_platform_specific::har_platform::camera::CameraManager;

use har_platform_api::camera::CameraColorFormat;
#[cfg(all(target_os = "linux", not(feature = "use-emulated-camera")))]
use har_platform_api::camera::CameraLocation;
use har_platform_api::camera::CameraStreamConfiguration;
use har_platform_api::camera::CameraStreamEvent;
use har_platform_api::camera::FrameBufferEventDesc;
use har_platform_api::camera::FrameRate;
use har_platform_api::camera::ICameraDevice;
use har_platform_api::camera::ICameraManager;
use har_platform_api::camera::ICameraStreamListener;
use har_platform_api::error::Error;

// Bring in a basic framework Camera Data Listener implementation.
// Applications can define their own if they like.
use harry::camera_data::CameraStreamListenerImpl;

#[cfg(all(feature = "use-emulated-camera", target_os = "android"))]
use crate::config_defaults::RESOURCE_PATH;
use har_platform_api::looper::ResourceManagerClient;
use har_types::resources::ResourceToken;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

/// Provide asynchronous vehicle data updates to clients via a channel.
/// The platform implementation lifetime currently tracks with the lifetime
/// of this struct.
///
pub struct CameraDataSource {
    _manager: Box<CameraManager>,
    device: Option<Arc<Mutex<dyn ICameraDevice + Send>>>,
    platform_camera_data: Option<Arc<Mutex<dyn ICameraStreamListener>>>,
}

// 1) Define a structure that implements ICameraStreamListener trait.
// 2) Request starting a video stream with a defined listener object.
// 3) Upon new frame's arrival, write data to the mpsc channel.

/// Provides a stream of vehicle data updates from the specified Sender.
/// * `tx`: receives vehicle data updates.
/// * `data_to_action_fn`: Converts data points into actions.
impl CameraDataSource {
    #[cfg(any(not(target_os = "linux"), feature = "use-emulated-camera"))]
    pub fn new(
        camera_id: &String,
        resource_manager_client: ResourceManagerClient,
        resource_token: ResourceToken,
    ) -> Result<CameraDataSource, Error> {
        #[cfg(not(feature = "use-emulated-camera"))]
        let mut manager = CameraManager::new(resource_manager_client.clone())?;

        #[cfg(all(feature = "use-emulated-camera", not(target_os = "android")))]
        // Below is effectively same with CameraManager::new() because it passes a path to
        // the default configuration of the emulated-camera crate for demonstration purposes.
        let mut manager = CameraManager::from_configuration_file(
            &"crates/reference/camera/emulated-camera/data/camera-config-emulated.json".to_string(),
            resource_manager_client,
        )?;

        #[cfg(all(feature = "use-emulated-camera", target_os = "android"))]
        // We're going to read a configuration from a different location on android devices.
        // If this path is invalid, the default configuration will become effective.
        let mut manager = CameraManager::from_configuration_file(
            &(RESOURCE_PATH.to_string() + "/common/config/harry-camera-config-emulated.json"),
            resource_manager_client,
        )?;

        let available_cameras = manager.get_camera_list();
        if available_cameras.is_empty() {
            log::warn!("No camera is available.");
            return Ok(CameraDataSource {
                _manager: manager,
                device: None,
                platform_camera_data: None,
            });
        }

        let pos = available_cameras.iter().position(|entry| entry.id == *camera_id);
        if pos.is_none() {
            log::error!("{} does not exist.", camera_id);
            return Err(Error::Msg(format!("A requested device {} does not exist.", camera_id)));
        }

        let camera_to_use = &available_cameras[pos.unwrap()];

        log::debug!("Use a camera {}", &camera_to_use.id);
        let device = manager.open(&camera_to_use.id, resource_token)?;

        #[cfg(feature = "use-emulated-camera")]
        match device.lock() {
            Ok(mut handle) => {
                // Set a pattern to flow 5 pixels per frame, from right to left.
                let _ = handle.set_custom_parameter(vehicle_data_new("flow", 5 as i32));
            }
            Err(e) => log::warn!("Failed to adjust a speed, {:?}.", e),
        };
        Ok(CameraDataSource { _manager: manager, device: Some(device), platform_camera_data: None })
    }

    #[cfg(all(target_os = "linux", not(feature = "use-emulated-camera")))]
    pub fn new_by_location(
        loc: CameraLocation,
        resource_manager_client: ResourceManagerClient,
        resource_token: ResourceToken,
    ) -> Result<CameraDataSource, Error> {
        let mut manager = CameraManager::new(resource_manager_client)?;
        if let Some(id) = manager.find_camera_by_location(&loc) {
            let device = manager.open(&id, resource_token)?;
            log::debug!("Successfully open a camera {}.", id);
            Ok(CameraDataSource {
                _manager: manager,
                device: Some(device),
                platform_camera_data: None,
            })
        } else {
            Err(Error::Msg("No camera is found at the requested location.".to_string()))
        }
    }

    pub fn start<
        ActionsType: 'static + Send,
        IntoActionsType: 'static + Into<ActionsType>,
        DataToActionFn: 'static + Send + Fn(FrameBufferEventDesc) -> IntoActionsType,
    >(
        &mut self,
        tx: Sender<ActionsType>,
        data_to_action_fn: DataToActionFn,
        resource_manager_client: ResourceManagerClient,
    ) -> Result<(), Error> {
        match self.device {
            Some(ref device) => {
                let config = CameraStreamConfiguration {
                    width: 640,
                    height: 360,
                    frame_rate: FrameRate::new(30, 1),
                    format: CameraColorFormat::RGBA32,
                };

                let listener = Arc::new(Mutex::new(CameraStreamListenerImpl::new(
                    device.clone(),
                    tx,
                    data_to_action_fn,
                    resource_manager_client,
                )?));

                match device.lock() {
                    Ok(mut d) => {
                        d.start(&config, listener.clone())?;
                        self.platform_camera_data = Some(listener);
                        Ok(())
                    }
                    Err(e) => Err(Error::Msg(format!("Failed to start a video stream, {:?}", e))),
                }
            }
            None => Err(Error::Msg("No device is available.".to_string())),
        }
    }

    // A simple way to introduce emulated or client generated vehicle-data updates.
    #[allow(dead_code)]
    pub fn write(&mut self, _data: CameraStreamEvent) -> Result<(), Error> {
        //self.platform_camera_data.write(data)
        Err(Error::Msg("Not implemented yet.".to_string()))
    }
}
