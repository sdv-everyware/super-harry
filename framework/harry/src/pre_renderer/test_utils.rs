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

#[cfg(test)]
pub mod tests {
    use crate::pre_renderer::PreRenderer;
    use customizations::render_customizations::{
        DisplayState, ListCustomization, NodePositionOverride, NodeSizeOverride,
        RenderCustomizations,
    };
    use customizations::{AnimationOverride, Customized, ExternalImageContent, ImageContentData};
    use dc_bundle::design_compose_definition::DesignComposeDefinition;
    use har_platform_api::i18n::api::LocalizedContentProvider;
    use har_platform_api::i18n::locale::Locale;
    use har_platform_api::i18n::localized_resource::LocalizedResource;
    use squoosh::overrides::{SquooshComponentInfo, SquooshComponentOverrides};
    use squoosh::repository::SquooshVariantRepository;
    use squoosh::view::{SquooshView, SquooshViewBuilder};
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    // Mock Customized for testing meter functions
    pub struct MockCustomized {
        pub meter_value: Option<f32>,
    }

    impl Customized for MockCustomized {
        fn get_override(&self) -> Option<String> {
            None
        }
        fn get_display(&self) -> Option<DisplayState> {
            None
        }
        fn get_visibility(&self) -> Option<bool> {
            None
        }
        fn get_opacity(&self) -> Option<f32> {
            None
        }
        fn get_background_clear(&self) -> Option<bool> {
            None
        }
        fn get_text(&self) -> Option<&String> {
            None
        }
        fn get_image_content(&self) -> Option<&ImageContentData> {
            None
        }
        fn get_external_image_content(&self) -> Option<&ExternalImageContent> {
            None
        }
        fn get_animation_customization(&self) -> Option<&AnimationOverride> {
            None
        }
        fn get_meter_value(&self) -> Option<f32> {
            self.meter_value
        }
        fn get_node_size_override(&self) -> Option<&NodeSizeOverride> {
            None
        }
        fn is_interactive(&self) -> Option<bool> {
            None
        }
        fn get_node_position_override(&self) -> Option<&NodePositionOverride> {
            None
        }

        fn get_list_customization(&self) -> Option<&ListCustomization> {
            None
        }

        fn get_debug_outline(&self) -> Option<har_graphics_types::Color> {
            None
        }
    }

    pub struct MockLocalizedContentProvider;
    impl LocalizedContentProvider for MockLocalizedContentProvider {
        fn set_locale(&mut self, _locale: &Locale) {}
        fn current_locale(&self) -> &Locale {
            &Locale::Default
        }
        fn localize(&self, _locale: &Locale, _resource_name: &String) -> Option<LocalizedResource> {
            None
        }
    }

    // Helper for creating a simple SquooshView for tests
    pub fn new_squoosh_rect_view(
        name: &str,
        id: u32,
        component_info: Option<SquooshComponentInfo>,
    ) -> SquooshView {
        SquooshViewBuilder::new()
            .node_name(name.to_string())
            .unique_id(id)
            .component_info(component_info)
            .build()
    }

    // Helper for creating a SquooshComponentInfo with optional overrides_table
    pub fn new_component_info(
        id: &str,
        name: &str,
        component_set_name: &str,
        overrides_table: Option<HashMap<String, SquooshComponentOverrides>>,
    ) -> SquooshComponentInfo {
        SquooshComponentInfo {
            id: id.to_string(),
            name: name.to_string(),
            component_set_name: component_set_name.to_string(),
            overrides_table: overrides_table.unwrap_or_default(),
        }
    }

    // Helper trait to add test-only methods to SquooshVariantRepository
    pub trait TestRepositoryHelper {
        fn add_variant(&mut self, component_set: &str, variant_name: &str, view: SquooshView);
    }

    impl TestRepositoryHelper for SquooshVariantRepository {
        fn add_variant(&mut self, component_set: &str, variant_name: &str, view: SquooshView) {
            let key =
                self.make_variant_query_string(variant_name.to_string(), component_set.to_string());
            self.insert(key, view);
        }
    }

    /// Creates a PreRenderer with mock dependencies for testing.
    pub fn create_test_prerenderer<'a>(
        doc: &'a DesignComposeDefinition,
        customizations: RenderCustomizations,
        squoosh_repository: &'a mut SquooshVariantRepository,
    ) -> PreRenderer<'a> {
        PreRenderer::new(
            Instant::now(),
            doc,
            &None,
            None,
            customizations,
            None,
            Arc::new(Mutex::new(MockLocalizedContentProvider)),
            None,
            squoosh_repository,
            Arc::new(Mutex::new(HashMap::new())),
        )
    }
}
