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

/// Actions supported by the app.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum TelltaleAction {
    AddTelltale { list_num: u8 },
    ResetTelltales,
}

type SideEffectType = ();

impl StateAction<State, ()> for TelltaleAction {
    fn apply(&self, state: &mut State, _side_effects: &mut Vec<SideEffects<SideEffectType>>) {
        match &self {
            TelltaleAction::AddTelltale { list_num } => {
                if let Some(telltale) = state.take_next_available() {
                    if let Err(err) = state.add_to_list(*list_num, telltale) {
                        log::warn!("cannot add item to list {list_num}: {err:?}");
                    }
                }
            }
            TelltaleAction::ResetTelltales => {
                state.reset_telltales();
            }
        }
    }
}
