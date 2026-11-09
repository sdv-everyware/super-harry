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

// Allow unused imports for non-headless linux builds.
// This is in lieu of adding a `cfg` tag in front of EVERY line.
#![cfg_attr(all(target_os = "linux", not(feature = "headless")), allow(unused_imports))]

use std::sync::{Arc, Mutex};

use har_platform_api::test_support::PlatformTestSupport;
use har_platform_api::vehicle_data::PlatformVehicleData;
use har_platform_api::vehicle_data::VehicleDataListener;
use har_platform_api::vehicle_data::VehicleDataType;

use har_platform_tests::har_platform_impl::test_support::TestSupport;
use har_platform_tests::har_platform_impl::vehicle_data::VehicleData;

/// # Test: vehicle_data listener_on_update
///
/// # Desc: Platform vehicle data implementations should update listeners when relevant vehicle data changes.
/// This test instantiates the vehicle_data subsystem and assigns a listener.
/// It then waits a known period and requires at least 1 vehicle_data update to have arrived.
/// This test is highly dependent on platform implementation and may fail on systems which do not
/// supply some kind of intermittent vehicle_data by default.
///
/// NOTE: This test is separated into its own test module because of problems with multiple test runs
/// using the PIPS system from the same process.
///
#[cfg(any(not(target_os = "linux"), feature = "headless"))]
#[test]
fn vehicle_data_listener_on_update() {
    // Client code provides their own listener implementation.
    let counter = Arc::new(Mutex::new(0i32));
    struct ListenerImpl {
        counter: Arc<Mutex<i32>>,
    }
    impl VehicleDataListener for ListenerImpl {
        fn on_update(
            &mut self,
            data: VehicleDataType,
        ) -> Result<(), har_platform_api::error::Error> {
            // This is spammy so maybe we disable it.
            println!("RX'd vehicle data: {:?}", data);

            // Increment a simple counter on vehicle bus update
            (*self.counter.lock().unwrap()) += 1;
            Ok(())
        }
    }

    let mut vehicle_data =
        VehicleData::new().expect("Failed to instantiate vehicle-data subsystem.");
    assert!(vehicle_data
        .set_vehicle_data_listener(ListenerImpl { counter: counter.clone() })
        .is_ok());

    // This will block as the vehicle data script plays.

    println!("playing vehicle data script. This should block for some seconds.");

    assert!(TestSupport::play_vehicle_data_script("test_support_vehicle_data_test").is_ok());

    println!("vehicle data script complete.");

    // We should have registered at least one vehicle data event.
    assert!((*counter.lock().unwrap()) != 0)
}
