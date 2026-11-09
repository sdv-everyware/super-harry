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

#[derive(Default, Debug)]
pub struct State {
    /// Current meter value, in percent.
    meter_value: f32,
}

impl State {
    /// Sets the meter value to the specified value.
    pub fn set_meter_value(&mut self, value: f32) {
        self.meter_value = value;
    }

    /// Increases the meter value by an absolute 10%, up to the maximum of 100%.
    pub fn increase_meter_value(&mut self) {
        self.meter_value = f32::min(self.meter_value + 10.0, 100.0);
    }

    /// Decreases the meter value by an absolute 10%, to the minimum of 0%.
    pub fn decrease_meter_value(&mut self) {
        self.meter_value = f32::max(self.meter_value - 10.0, 0.0);
    }

    /// Returns the current meter value.
    pub fn meter_value(&self) -> f32 {
        self.meter_value
    }
}
