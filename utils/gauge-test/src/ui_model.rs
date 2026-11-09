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

use customizations::render_customizations::{RenderCustomization, RenderCustomizations};
use customizations::{
    Customizer, CustomizerOutput, DesignDocument, DesignDocumentRoot, UpdatePolicy,
};
use derive_customizations::DesignDocument;
use har_platform_api::looper::DisplayId;
use har_ui_model_derive::HarUiModel;
use har_ui_model_derive::NoDesignTokensOrVariables;
use std::collections::HashMap;

// See the figma doc here:
// https://www.figma.com/design/LLJtuJldSDcOexRyhmXodq

#[derive(Clone, Debug, Default)]
pub struct MeterValue(f32);

/// Implements the UI Model that represents the figma document customizations.
#[derive(DesignDocument, Debug, HarUiModel, NoDesignTokensOrVariables)]
#[DesignDocument(root)]
pub struct UiModel {
    customizers: UiModelCustomizers,
    display_map: HashMap<DisplayId, String>,

    #[Design(node = "#arc-angle")]
    arc_angle: MeterValue,
    #[Design(node = "#needle-rotation")]
    needle_rotation: MeterValue,
    #[Design(node = "#progress-bar")]
    progress_bar: MeterValue,
    #[Design(node = "#progress-indicator")]
    progress_indicator: MeterValue,
}

// Example for new type idiom style conversion
impl From<MeterValue> for CustomizerOutput {
    fn from(value: MeterValue) -> Self {
        CustomizerOutput::new_finished(RenderCustomization::MeterValue(value.0))
    }
}

/// A renderable counter new-type that we can increment.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct Counter(u64);

impl From<Counter> for CustomizerOutput {
    fn from(val: Counter) -> Self {
        CustomizerOutput::new_finished(RenderCustomization::TextContent(
            format!("{}", val.0).to_string(),
        ))
    }
}

impl UiModel {
    /// Creates a new instance.
    /// - `display_map`: The DisplayId - Root node id map.
    pub fn new(display_map: HashMap<DisplayId, String>) -> UiModel {
        UiModel {
            customizers: UiModelCustomizers::default(),
            display_map,
            arc_angle: MeterValue::default(),
            needle_rotation: MeterValue::default(),
            progress_bar: MeterValue::default(),
            progress_indicator: MeterValue::default(),
        }
    }

    pub fn set_meter_value(&mut self, value: f32) {
        self.arc_angle = MeterValue(value);
        self.needle_rotation = MeterValue(value);
        self.progress_bar = MeterValue(value);
        self.progress_indicator = MeterValue(value);
    }
}

impl DesignDocumentRoot for UiModel {
    fn get_root_node(&self, display_id: u32) -> Option<String> {
        self.display_map.get(&DisplayId::new(display_id)).cloned()
    }
}
