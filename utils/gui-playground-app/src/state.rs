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

use harry::state::Remember;

#[derive(Default, Debug)]
pub struct State {
    current_scene: Remember<Option<Scene>>,
    gear: Gear,
}

#[derive(Default, Copy, Clone, Debug, Eq, PartialEq)]
pub enum Scene {
    #[default]
    BeforeWelcome,

    Closed,

    Open,

    Focus,
}

#[derive(Default, Copy, Clone, Debug, Eq, PartialEq)]
pub enum Gear {
    #[default]
    P,
    R,
    N,
    D,
}

impl State {
    /// Update the current scene.
    pub fn set_scene(&mut self, scene: Scene) {
        self.current_scene.update(Some(scene));
    }

    pub fn gear(&self) -> Gear {
        self.gear
    }
    pub fn current_scene(&self) -> &Remember<Option<Scene>> {
        &self.current_scene
    }
    pub fn set_gear(&mut self, gear: Gear) {
        self.gear = gear;
    }
}
