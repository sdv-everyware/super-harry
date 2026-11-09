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
use customizations::DesignDocument;
use customizations::DesignDocumentRoot;
use customizations::UpdatePolicy;
use har_platform_api::i18n::api::LocalizedContentProvider;
use har_platform_api::i18n::locale::Locale;
use har_platform_api::i18n::localized_resource::LocalizedResource;
use har_ui_model_derive::HarUiModel;
use har_ui_model_derive::NoDesignTokensOrVariables;
use harry::design_tokens_and_variables::DesignTokensAndVariables;
use harry::design_tokens_and_variables::DesignTokensAndVariablesProvider;

#[test]
fn derived_ui_model_with_manual_trait_impls_compiles() {
    #[derive(HarUiModel)]
    struct TestUiModel {}

    impl DesignDocument for TestUiModel {
        fn apply(&mut self, _customizations: &mut RenderCustomizations) -> Vec<UpdatePolicy> {
            Vec::new()
        }
    }

    impl DesignDocumentRoot for TestUiModel {
        fn get_root_node(&self, _display_id: u32) -> Option<String> {
            None
        }
    }

    impl DesignTokensAndVariablesProvider for TestUiModel {
        fn get_design_tokens_and_variables(&self) -> Option<&DesignTokensAndVariables> {
            None
        }
    }

    impl LocalizedContentProvider for TestUiModel {
        fn set_locale(&mut self, _locale: &Locale) {}
        fn current_locale(&self) -> &'static Locale {
            &Locale::DesignDefault
        }
        fn localize(&self, _locale: &Locale, _resource_name: &String) -> Option<LocalizedResource> {
            None
        }
    }

    let ui_model: &dyn harry::ui_model::HarUiModel = &TestUiModel {};

    // Just calling a "randomly selected (https://xkcd.com/221/)" function to not have unused object.
    assert_eq!(ui_model.get_design_tokens_and_variables(), None);
}

#[test]
fn design_tokens_derive_returns_no_tokens() {
    #[derive(HarUiModel, NoDesignTokensOrVariables)]
    struct TestUiModel {}

    impl DesignDocument for TestUiModel {
        fn apply(&mut self, _customizations: &mut RenderCustomizations) -> Vec<UpdatePolicy> {
            Vec::new()
        }
    }

    impl DesignDocumentRoot for TestUiModel {
        fn get_root_node(&self, _display_id: u32) -> Option<String> {
            None
        }
    }

    let ui_model: &dyn harry::ui_model::HarUiModel = &TestUiModel {};

    assert_eq!(ui_model.get_design_tokens_and_variables(), None);
}
