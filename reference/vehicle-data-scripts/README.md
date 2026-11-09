# Vehicle Data Scripts

This crate defines structures and logic for creating and managing scripted
sequences of vehicle data. It's primarily used for testing, demonstration, and
development purposes to simulate dynamic vehicle behavior when a live vehicle
data bus is not available or when specific scenarios need to be reproduced
reliably.

## Overview

`vehicle-data-scripts` allows developers to define a timeline of vehicle state
changes. For example, a script could simulate a car accelerating, turning on its
signals, changing gears, and then braking. This is invaluable for testing how a
High Availability Renderer (HAR) application (like `harry-app`) reacts to
various vehicle conditions.

## Key Components

- **`script` Module (`script::VehicleDataScript`, `script::ScriptFrame`)**: This
  is the core of the crate.

  - `VehicleDataScript`: Represents an entire scenario, likely containing a
    sequence of `ScriptFrame`s.
  - `ScriptFrame`: Represents a snapshot of vehicle data at a specific point in
    time or for a certain duration within the script. It would hold values for
    various vehicle properties (speed, gear, turn signals, etc.).
  - Logic for playing back the script, i.e., iterating through frames and
    providing the corresponding vehicle data at the correct time.

- **`models` Module**: Defines the Rust structs that represent the vehicle
  state. This might include a comprehensive struct like `VehicleState`
  (mirroring `har-platform-api::vehicle_data::VehicleState`) or more granular
  structs for different aspects of the vehicle.

- **`adas_models` Module**: Contains structs specifically for ADAS (Advanced
  Driver-Assistance Systems) related data that might be part of a scripted
  scenario (e.g., detected objects, lane information).

- **`carviz_objects` Module**: Defines structures related to car visualization
  objects, for companion tools that visualize the scripted vehicle behavior
  alongside the HAR display.

- **`vs_demo` Module**: Contains predefined demo scripts or example script data
  (VS stands for Vehicle Simulation or Vehicle Scenario).

## How it Works

1. **Script Definition**: A vehicle data script is defined, often as a sequence
   of frames where each frame specifies the state of various vehicle properties
   and the time it should be active.

   - This definition can be done programmatically in Rust or loaded from an
     external file format (e.g., JSON, CSV) if parsing logic is included.

1. **Script Playback**: An entity (e.g., an emulated `VehicleDataHal`
   implementation in `har-platform-linux` or a test harness) uses a
   `VehicleDataScript` instance.

   - It starts the script playback.
   - As time progresses, the script player provides the `VehicleState`
     corresponding to the current frame in the script.
   - This enables the HAR application to receive a dynamic stream of vehicle
     data as if it were coming from a real vehicle.

## Usage

- **Testing**: To test how the UI responds to specific vehicle events (e.g.,
  does the turn signal indicator in the cluster UI activate when the script
  indicates a left turn?).
- **Development**: To develop UI features that depend on vehicle data without
  requiring access to a physical vehicle or a full HIL (Hardware-in-the-Loop)
  setup.
- **Demonstrations**: To showcase HAR application features by running through
  predefined scenarios.
- **Emulated HALs**: An emulated `VehicleDataHal` (like the one in
  `har-platform-linux`) can use this crate to provide realistic, time-varying
  vehicle data to `harry-app` when running on a development machine.

**Conceptual Example:**

```rust
// Assume VehicleDataScript and ScriptFrame are defined
// use vehicle_data_scripts::script::{VehicleDataScript, ScriptFrame};
// use har_platform_api::vehicle_data::VehicleState; // Or a similar struct from models module

// let script = VehicleDataScript::new(vec![
//     ScriptFrame {
//         duration_ms: 1000,
//         state: VehicleState { speed_mps: 0.0, current_gear: Gear::Park, ..Default::default() },
//     },
//     ScriptFrame {
//         duration_ms: 2000,
//         state: VehicleState { speed_mps: 5.0, current_gear: Gear::Drive, turn_signal: TurnSignal::Left, ..Default::default() },
//     },
//     // ... more frames
// ]);

// In an emulated VehicleDataHal:
// fn get_vehicle_state(&mut self) -> VehicleState {
//     self.script_player.current_frame().state.clone()
// }
```

This crate is a valuable tool for creating reproducible and dynamic vehicle data
simulations, enabling robust development and testing of automotive HMI software.

License
-------

Copyright 2025 The Android Open Source Project

Licensed under the Apache License, Version 2.0 (the "License");
you may not use this file except in compliance with the License.
You may obtain a copy of the License at

     http://www.apache.org/licenses/LICENSE-2.0

Unless required by applicable law or agreed to in writing, software
distributed under the License is distributed on an "AS IS" BASIS,
WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
See the License for the specific language governing permissions and
limitations under the License.
