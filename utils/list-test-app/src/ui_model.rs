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

use crate::state::Telltale;
use customizations::render_customizations::{DisplayState, RenderCustomizations};
use customizations::{Customizer, DesignDocument, UpdatePolicy};
use derive_customizations::DesignDocument;
use har_platform_api::looper::DisplayId;
use har_ui_model_derive::HarUiModel;
use har_ui_model_derive::NoDesignTokensOrVariables;
use std::collections::HashMap;
// See the figma doc here:
// crates/utils/list-test-app/data/ListTestUI.fig

/// Implements the UI Model that represents the figma document customizations.
#[allow(dead_code)]
#[derive(DesignDocument, Debug, HarUiModel, NoDesignTokensOrVariables)]
#[DesignDocument(root)]
pub struct UiModel {
    customizers: UiModelCustomizers,
    display_map: HashMap<DisplayId, String>,

    #[Design(node = "reset_button", interactive)]
    pub reset_button: (),

    #[Design(node = "GoneRect")]
    pub gone_view_showed: DisplayState,

    #[Design(node = "available_list")]
    pub available_list: List<TelltaleListItem>,

    #[Design(node = "list1")]
    pub list1: List<TelltaleListItem>,
    #[Design(node = "add1", interactive)]
    pub add_button1_visible: bool,

    #[Design(node = "list2")]
    pub list2: List<TelltaleListItem>,
    #[Design(node = "add2", interactive)]
    pub add_button2_visible: bool,

    #[Design(node = "list3")]
    pub list3: List<TelltaleListItem>,
    #[Design(node = "add3", interactive)]
    pub add_button3_visible: bool,

    #[Design(node = "list4")]
    pub list4: List<TelltaleListItem>,
    #[Design(node = "add4", interactive)]
    pub add_button4_visible: bool,

    #[Design(node = "list5")]
    pub list5: List<TelltaleListItem>,
    #[Design(node = "add5", interactive)]
    pub add_button5_visible: bool,

    #[Design(node = "list6")]
    pub list6: List<TelltaleListItem>,
    #[Design(node = "add6", interactive)]
    pub add_button6_visible: bool,
}

impl UiModel {
    pub(crate) fn new(display_map: HashMap<DisplayId, String>) -> Self {
        UiModel {
            customizers: Default::default(),
            display_map,
            list1: List::new(vec![]),
            add_button1_visible: Default::default(),
            list2: List::new(vec![]),
            add_button2_visible: Default::default(),
            list3: List::new(vec![]),
            add_button3_visible: Default::default(),
            list4: List::new(vec![]),
            add_button4_visible: Default::default(),
            list5: List::new(vec![]),
            add_button5_visible: Default::default(),
            list6: List::new(vec![]),
            add_button6_visible: Default::default(),
            reset_button: (),
            gone_view_showed: DisplayState::Gone,
            available_list: List::new(vec![]),
        }
    }
}

#[derive(Clone, Debug, DesignDocument)]
pub struct TelltaleListItem {
    customizers: TelltaleListItemCustomizers,
    unique_id: String,
    #[Design(node = "Label")]
    label: String,
    telltale: Telltale,
}

impl PartialEq for TelltaleListItem {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(&self.customizers, &other.customizers)
            && self.telltale == other.telltale
            && self.label == other.label
    }
}

impl CustomizableListItem for TelltaleListItem {
    fn node_selector(&self) -> NodeSelector {
        match &self.telltale {
            Telltale::Warning { .. } => NodeSelector::ComponentWithVariant {
                component_id: "Telltale".to_string(),
                variant_qualifier: "type=warn".to_string(),
            },
            Telltale::Alert { .. } => NodeSelector::ComponentWithVariant {
                component_id: "Telltale".to_string(),
                variant_qualifier: "type=alert".to_string(),
            },
        }
    }

    fn unique_id(&self) -> &String {
        &self.unique_id
    }

    fn describe_content(&self) -> String {
        // We can do this since both id and content descriptor are unique.
        self.unique_id().clone()
    }
}

impl TelltaleListItem {
    pub fn new(telltale: Telltale) -> Self {
        let unique_id = match telltale {
            Telltale::Warning { num, .. } => format!("Warn={num}"),
            Telltale::Alert { num, .. } => format!("Alert={num}"),
        };
        let label = match telltale {
            Telltale::Warning { num, .. } => num,
            Telltale::Alert { num, .. } => num,
        }
        .to_string();
        Self { unique_id, telltale, label, customizers: Default::default() }
    }
}

impl DesignDocumentRoot for UiModel {
    #[tracing::instrument(skip_all)]
    fn get_root_node(&self, display_id: u32) -> Option<String> {
        self.display_map.get(&DisplayId::new(display_id)).cloned()
    }
}
