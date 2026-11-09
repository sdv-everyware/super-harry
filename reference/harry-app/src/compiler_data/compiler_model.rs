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

use customizations::render_customizations::RenderCustomizations;
use customizations::UpdatePolicy;
use customizations::{DesignDocument, DesignDocumentRoot};
use har_ui_model_derive::{HarUiModel, NoDesignTokensOrVariables};

#[derive(HarUiModel, NoDesignTokensOrVariables)]
pub struct UiModel {
    pub customizations: RenderCustomizations,
    pub root: String,
}

impl DesignDocument for UiModel {
    fn apply(&mut self, customizations: &mut RenderCustomizations) -> Vec<UpdatePolicy> {
        *customizations = self.customizations.clone();

        // Not asking for any updates
        vec![]
    }
}

impl UiModel {
    pub fn new(root: String) -> Self {
        UiModel { customizations: RenderCustomizations::new(), root }
    }
}

impl DesignDocumentRoot for UiModel {
    fn get_root_node(&self, display_id: u32) -> Option<String> {
        if display_id != 1 {
            todo!("Implement multi-root multi-display support")
        }

        Some(self.root.clone())
    }
}
