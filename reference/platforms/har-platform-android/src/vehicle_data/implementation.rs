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

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use har_platform_api::error::Error;
use har_platform_api::vehicle_data::vehicle_data_new;
use har_platform_api::vehicle_data::PlatformVehicleData;
use har_platform_api::vehicle_data::VehicleDataListener;

/// Represents the vehicle data provider.
pub struct VehicleData {
    listener: Option<Arc<Mutex<dyn VehicleDataListener>>>,
}

impl VehicleData {
    /// Creates a new vehicle data provider.
    pub fn new() -> Result<VehicleData, Error> {
        Ok(VehicleData { listener: None })
    }
}

/// Vehicle Data Platform Interface
///
impl PlatformVehicleData for VehicleData {
    /// Provide a listener implementation to the platform which will have its `on_update` method invoked with vehicle bus data as it changes.
    ///
    /// Note: This android implementation currently only emulates an actual CAN bus or other backend..
    ///
    /// Clients must implement their own `VehicleDataListener` implementation. One example implementation is provided in the `harry` framework code.
    ///
    /// # Arguments
    ///
    /// * `data` - An `VehicleDataListener` instance which this platform will take ownership of. Platform code will call the listener's `on_update` method when new vehicle data is available.
    ///
    /// # Returns `Ok(())` on success and a `har_platform_api::error::Error` on Error.
    ///
    fn set_vehicle_data_listener(
        &mut self,
        listener: impl VehicleDataListener + Send + 'static,
    ) -> Result<(), Error> {
        // Just start an emulation feeding updates to the client.
        let listener = Arc::new(Mutex::new(listener));
        self.listener = Some(listener.clone());

        let _vehicle_data_handle = thread::spawn(move || -> Result<(), Error> {
            thread::sleep(Duration::from_secs(1));
            listener.lock().unwrap().on_update(vehicle_data_new("vehicle_speed", 0i32))?;

            // Send data fragment updates
            const PRND: &str = "PRND";
            let mut counter = 0;
            let mut telltales_state = false;
            loop {
                for speed in 20_i32..50 {
                    thread::sleep(Duration::from_secs(1));

                    counter += 1;
                    let prnd_char = PRND.chars().nth(speed as usize % PRND.len()).unwrap();
                    if counter % 4 == 0 {
                        telltales_state = !telltales_state;
                    }

                    // Lock the listener for access only once per loop.
                    let mut listener = listener.lock().unwrap();
                    listener.on_update(vehicle_data_new("vehicle_speed", speed))?;
                    listener.on_update(vehicle_data_new("vehicle_gear", prnd_char.to_string()))?;
                    listener.on_update(vehicle_data_new("seatbelt_driver", telltales_state))?;
                    listener.on_update(vehicle_data_new("seatbelt_passenger", telltales_state))?;
                    listener.on_update(vehicle_data_new("low_tire_pressure", telltales_state))?;
                    listener.on_update(vehicle_data_new("airbag", telltales_state))?;
                    listener.on_update(vehicle_data_new("abs", telltales_state))?;
                    listener.on_update(vehicle_data_new("brake", telltales_state))?;
                    listener.on_update(vehicle_data_new("traction", telltales_state))?;
                    listener.on_update(vehicle_data_new("fog_lights", telltales_state))?;
                    listener.on_update(vehicle_data_new("park_lights", telltales_state))?;
                    listener.on_update(vehicle_data_new("hibeam", telltales_state))?;
                    listener.on_update(vehicle_data_new("lowbeam", telltales_state))?;
                    listener.on_update(vehicle_data_new("turn_signal_left", telltales_state))?;
                    listener.on_update(vehicle_data_new("turn_signal_right", telltales_state))?;
                    listener.on_update(vehicle_data_new("adas", telltales_state))?;
                    listener.on_update(vehicle_data_new("max_speed_displayed", telltales_state))?;
                    listener
                        .on_update(vehicle_data_new("speed_limit_displayed", telltales_state))?;
                }
            }
        });

        Ok(())
    }
}
