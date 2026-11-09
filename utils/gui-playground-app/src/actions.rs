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

use crate::state::{Gear, Scene, State};
use harry::side_effects::SideEffects;
use harry::state::StateAction;

/// Actions supported by the playground app.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum PlaygroundAction {
    StartScene(Scene),
    SwitchGear(Gear),
}

/// Side-effect events that will go to the side-effect processor.
#[derive(Debug, Clone, Hash, Eq, PartialEq)]
pub enum PlaygroundEvents {
    /// Triggered when the welcome screen started.
    WelcomeSceneStarted,
}

impl StateAction<State, PlaygroundEvents> for PlaygroundAction {
    fn apply(&self, state: &mut State, side_effects: &mut Vec<SideEffects<PlaygroundEvents>>) {
        match &self {
            PlaygroundAction::StartScene(scene) => {
                state.set_scene(*scene);
                if let Scene::Closed = scene {
                    side_effects.push(SideEffects::Custom(PlaygroundEvents::WelcomeSceneStarted));
                }
            }
            PlaygroundAction::SwitchGear(gear) => state.set_gear(*gear),
        }
    }
}
