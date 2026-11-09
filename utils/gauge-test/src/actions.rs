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

use crate::state::State;
use harry::side_effects::SideEffects;
use harry::state::StateAction;

/// Actions supported by the playground app.
#[allow(clippy::enum_variant_names)]
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum TestAction {
    SetMeterValue(f32),
    IncreaseMeterValue,
    DecreaseMeterValue,
}

#[derive(Debug, Clone, Hash, Eq, PartialEq)]
pub enum TestEvent {}

impl StateAction<State, TestEvent> for TestAction {
    fn apply(&self, state: &mut State, _side_effects: &mut Vec<SideEffects<TestEvent>>) {
        match &self {
            TestAction::SetMeterValue(value) => {
                state.set_meter_value(*value);
            }
            TestAction::IncreaseMeterValue => {
                state.increase_meter_value();
            }
            TestAction::DecreaseMeterValue => {
                state.decrease_meter_value();
            }
        }
    }
}
