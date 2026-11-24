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
use customizations::Customized;
use dc_bundle::geometry::Size as DcSize;
use display_list::DisplayListAppearance;
use har_platform_api::i18n::api::LocalizedContentProvider;
use har_platform_api::i18n::locale::Locale;
use har_platform_api::i18n::localized_resource::LocalizedResource;
use har_platform_api::looper::LayoutHelper;
use squoosh::drawable::bounds::Rect;
use squoosh::drawable::drawable::Drawable;
use squoosh::drawable::layout::Dimension;
use squoosh::drawable::style::Style;
use squoosh::drawable::text::StyledTextRun;
use std::sync::Arc;
use std::sync::Mutex;

/// A helper struct for creating text drawables.
///
/// `TextHelper` simplifies the creation of text elements by managing customizations,
/// localization, and layout measurements. It acts as a factory for text-based
/// `DisplayListAppearance` objects.
#[derive(Clone)]
pub struct TextHelper {
    // Shared, not owned: DynamicLayout::compute clones the helper for every child it visits,
    // and a clone of the whole map per node made the layout pass O(nodes x customizations)
    // (b/460154248). Both maps are only read after creation.
    customizations: Arc<RenderCustomizations>,
    subtree_customization: Option<Arc<RenderCustomizations>>,
    localized_content_provider: Arc<Mutex<dyn LocalizedContentProvider + Send>>,
    locale: Locale,
    layout_helper: Option<Arc<Mutex<dyn LayoutHelper + Send>>>,
    /// For tests: how many times this helper copied the customizations of a subtree it
    /// entered (`enter_customized_subtree`).
    #[cfg(test)]
    pub(crate) subtrees_copied: u32,
}

impl TextHelper {
    /// Notifies the helper that it has exited a subtree with its own customizations.
    pub(crate) fn exit_customized_subtree(&mut self) {
        self.subtree_customization = None;
    }
    /// Notifies the helper that it has entered a subtree with its own customizations.
    pub(crate) fn enter_customized_subtree(
        &mut self,
        subtree_customization: &RenderCustomizations,
    ) {
        #[cfg(test)]
        {
            self.subtrees_copied += 1;
        }
        self.subtree_customization = Some(Arc::new(subtree_customization.clone()));
    }
    /// Notifies the helper that it has entered a subtree with its own customizations, which
    /// the caller shares (`ListItem::shared_render_customization`). The helper keeps the
    /// shared customizations and copies nothing.
    pub(crate) fn enter_shared_customized_subtree(
        &mut self,
        subtree_customization: Arc<RenderCustomizations>,
    ) {
        self.subtree_customization = Some(subtree_customization);
    }

    /// Returns the base render customizations.
    pub fn base_customizations(&self) -> &RenderCustomizations {
        &self.customizations
    }

    /// The customizations of the subtree (list item) this helper is in, if any.
    pub(crate) fn subtree_customization(&self) -> Option<Arc<RenderCustomizations>> {
        self.subtree_customization.clone()
    }

    /// A copy of this helper that looks customizations up in `subtree` first, as the helper
    /// that visited the node did (layout measures text later, from a callback).
    pub(crate) fn with_subtree_customization(
        &self,
        subtree: Option<Arc<RenderCustomizations>>,
    ) -> Self {
        let mut helper = self.clone();
        helper.subtree_customization = subtree;
        helper
    }
}

impl TextHelper {
    /// Creates a new `TextHelper`.
    ///
    /// # Arguments
    ///
    /// * `customizations`: The base render customizations.
    /// * `localized_content_provider`: A provider for localized string resources.
    /// * `layout_helper`: An optional helper for measuring text layout.
    pub fn new(
        customizations: RenderCustomizations,
        localized_content_provider: Arc<Mutex<dyn LocalizedContentProvider + Send>>,
        layout_helper: Option<Arc<Mutex<dyn LayoutHelper + Send>>>,
    ) -> Self {
        Self::shared(Arc::new(customizations), localized_content_provider, layout_helper)
    }

    /// A `TextHelper` that reads the customizations someone else holds too (the
    /// pre-renderer): the frame's table is built once and copied by nobody.
    pub fn shared(
        customizations: Arc<RenderCustomizations>,
        localized_content_provider: Arc<Mutex<dyn LocalizedContentProvider + Send>>,
        layout_helper: Option<Arc<Mutex<dyn LayoutHelper + Send>>>,
    ) -> Self {
        let locale = localized_content_provider
            .lock()
            .map(|p| p.current_locale().clone())
            .unwrap_or(Locale::Default);
        Self {
            customizations,
            localized_content_provider,
            locale,
            layout_helper,
            subtree_customization: None,
            #[cfg(test)]
            subtrees_copied: 0,
        }
    }

    /// Returns the current locale used for localization.
    pub fn locale(&self) -> &Locale {
        &self.locale
    }

    /// Returns the localized content provider.
    pub fn localized_content_provider(&self) -> Arc<Mutex<dyn LocalizedContentProvider>> {
        self.localized_content_provider.clone()
    }

    /// Measures the size of a view based on the provided drawable and style.
    ///
    /// This method uses the `LayoutHelper` to calculate the dimensions required
    /// to render the given `Drawable`. It only supports `Drawable::Text` and
    /// `Drawable::StyledText`.
    ///
    /// # Arguments
    ///
    /// * `view_name`: The name of the view being measured.
    /// * `drawable`: The drawable content to measure.
    /// * `style`: The style applied to the drawable.
    /// * `available_width`: The width available for layout.
    /// * `available_height`: The height available for layout.
    ///
    /// # Returns
    ///
    /// An `Option<DcSize>` containing the calculated size, or `None` if measurement
    /// is not possible (e.g., no `LayoutHelper` or unsupported `Drawable` type).
    pub fn measure_view_size(
        &self,
        view_name: &str,
        drawable: &Drawable,
        style: &Style,
        available_width: f32,
        available_height: f32,
    ) -> Option<DcSize> {
        let Some(helper) = self.layout_helper.as_ref() else {
            log::warn!("LayoutHelper is not available, unable to measure view");
            return None;
        };
        match drawable {
            Drawable::Text { ref res_name, ref content } => {
                let text_appearance = self.create_text_appearance(
                    view_name,
                    style,
                    &Rect::new(0.0, 0.0, available_width, available_height),
                    res_name,
                    content,
                );
                match helper.lock().unwrap().measure_appearance(&text_appearance) {
                    Ok(size) => size.map(|size| DcSize {
                        width: f32::ceil(size.width),
                        height: f32::ceil(size.height),
                        ..Default::default()
                    }),
                    Err(err) => {
                        log::error!("{:?}", err);
                        None
                    }
                }
            }
            Drawable::StyledText { ref res_name, content } => {
                let text_appearance = self.create_styled_text_appearance(
                    style,
                    &Rect::new(0.0, 0.0, available_width, available_height),
                    res_name,
                    content,
                );
                match helper.lock().unwrap().measure_appearance(&text_appearance) {
                    Ok(size) => size.map(|size| DcSize {
                        width: f32::ceil(size.width),
                        height: f32::ceil(size.height),
                        ..Default::default()
                    }),
                    Err(err) => {
                        log::error!("{:?}", err);
                        None
                    }
                }
            }
            _ => None,
        }
    }

    /// Creates a `DisplayListAppearance` for simple text.
    ///
    /// This method handles text localization and customization based on the current
    /// state of the `TextHelper`.
    ///
    /// # Arguments
    ///
    /// * `node_name`: The name of the node, used for applying customizations.
    /// * `style`: The style for the text.
    /// * `bounds`: The layout bounds for the text.
    /// * `resource`: An optional resource key for localization.
    /// * `default_text`: The default text to use if no resource or customization is found.
    pub fn create_text_appearance(
        &self,
        node_name: &str,
        style: &Style,
        bounds: &Rect,
        resource: &Option<String>,
        default_text: &str,
    ) -> DisplayListAppearance {
        // Compute the area available for displaying text.
        let area = match style.layout.size.width {
            Dimension::Auto | Dimension::Undefined => {
                Rect::new(0.0, 0.0, bounds.width, bounds.height)
            }
            _ => Rect::new(0.0, 0.0, style.node_size.width, style.node_size.height),
        };

        // Localize the text resource (or fall back to the default text if necessary).
        let text = self.localize_text(node_name, resource, default_text);

        // Return the DisplayListAppearance for the text.
        DisplayListAppearance::Text { area, text, style: std::sync::Arc::new(style.clone()) }
    }

    fn localize_text(
        &self,
        node_name: &str,
        resource: &Option<String>,
        default_text: &str,
    ) -> String {
        let customization = self
            .subtree_customization
            .as_ref()
            .and_then(|cust| cust.get(node_name))
            .or_else(|| self.customizations.get(node_name));
        if let Some(customized_text) = customization.as_ref().and_then(|cus| cus.get_text()) {
            return customized_text.clone();
        }
        if let Locale::DesignDefault = self.locale {
            return default_text.to_owned();
        }

        let localized_resource = resource.as_ref().and_then(|res| {
            self.localized_content_provider.lock().unwrap().localize(&self.locale, res)
        });
        if let Some(resource) = localized_resource {
            if let LocalizedResource::Text(ref localized_text) = resource {
                return localized_text.text.clone();
            } else {
                log::error!("Got non text resource when localizing text");
            }
        }

        default_text.to_owned()
    }

    /// Creates a `DisplayListAppearance` for styled text.
    ///
    /// This method handles localization for a list of `StyledTextRun`s.
    ///
    /// # Arguments
    ///
    /// * `style`: The style for the text.
    /// * `bounds`: The layout bounds for the text.
    /// * `resource`: An optional resource key for localization. The resource should
    ///   be a `LocalizedResource::TextList`.
    /// * `default_text`: The default styled text runs to use if no resource is found
    ///   or if the resource is invalid.
    pub fn create_styled_text_appearance(
        &self,
        style: &Style,
        bounds: &Rect,
        resource: &Option<String>,
        default_text: &[StyledTextRun],
    ) -> DisplayListAppearance {
        // Compute the available area for the text.
        let area = match style.layout.size.width {
            Dimension::Auto | Dimension::Undefined => {
                Rect::new(0.0, 0.0, bounds.width, bounds.height)
            }
            _ => Rect::new(0.0, 0.0, style.node_size.width, style.node_size.height),
        };

        // Localize the runs of text, falling back to the default content of each run when necessary.
        let text = self.localize_styled_text(resource, default_text);

        DisplayListAppearance::StyledText { area, text, style: std::sync::Arc::new(style.clone()) }
    }

    fn localize_styled_text(
        &self,
        resource: &Option<String>,
        default_text: &[StyledTextRun],
    ) -> Vec<StyledTextRun> {
        // Return the default text if the locale is set to do so.
        if let Locale::DesignDefault = self.locale {
            return default_text.to_owned();
        }

        // Look up the specified resource.
        let localized_resource = resource.as_ref().and_then(|res| {
            self.localized_content_provider.lock().unwrap().localize(&self.locale, res)
        });

        // Return the default text if the resource lookup failed.
        let Some(resource) = localized_resource else {
            return default_text.to_owned();
        };

        // Return the default text if the resource isn't a TextList.
        let LocalizedResource::TextList(ref localized_text_list) = resource else {
            return default_text.to_owned();
        };

        // Ensure that the TextList resource has the same number of text runs as
        // the default styled text.
        if localized_text_list.texts.len() != default_text.len() {
            log::error!(
                "Localized content for styled text did not match length of default text. \
                Resource: {:?}, Language: {:?}",
                resource,
                self.locale,
            );
            return default_text.to_owned();
        }

        // Replace the text in each styled text run with the text from the localized
        // resource.
        let mut content = default_text.to_owned();
        for (i, styled_text) in content.iter_mut().enumerate() {
            styled_text.text = localized_text_list.texts[i].text.clone();
        }

        content
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use har_platform_api::i18n::{
        api::LocalizedContentProvider,
        localized_resource::{LocalizedText, LocalizedTextList},
    };
    use squoosh::drawable::style::Background;
    use squoosh::drawable::text::{FontStyle, LineHeight, TextDecoration, TextStyle};
    use std::collections::HashMap;

    // Manual clone implementation for LocalizedResource as it doesn't derive Clone.
    fn clone_loc_res(res: &LocalizedResource) -> LocalizedResource {
        match res {
            LocalizedResource::Text(t) => {
                LocalizedResource::Text(LocalizedText { text: t.text.clone() })
            }
            LocalizedResource::TextList(tl) => {
                let texts =
                    tl.texts.iter().map(|t| LocalizedText { text: t.text.clone() }).collect();
                LocalizedResource::TextList(LocalizedTextList { texts })
            }
        }
    }

    struct MockProvider {
        locale: Locale,
        resources: HashMap<String, LocalizedResource>,
    }

    impl MockProvider {
        fn new(locale: Locale) -> Self {
            Self { locale, resources: HashMap::new() }
        }

        fn add_resource(&mut self, name: &str, resource: LocalizedResource) {
            self.resources.insert(name.to_string(), resource);
        }
    }

    impl LocalizedContentProvider for MockProvider {
        fn set_locale(&mut self, locale: &Locale) {
            self.locale = locale.clone();
        }

        fn current_locale(&self) -> &Locale {
            &self.locale
        }

        fn localize(&self, _locale: &Locale, resource_name: &String) -> Option<LocalizedResource> {
            self.resources.get(resource_name).map(clone_loc_res)
        }
    }

    fn create_test_text_helper(provider: MockProvider) -> TextHelper {
        TextHelper::new(RenderCustomizations::new(), Arc::new(Mutex::new(provider)), None)
    }

    fn create_test_text_helper_with_customizations(
        provider: MockProvider,
        customizations: RenderCustomizations,
    ) -> TextHelper {
        TextHelper::new(customizations, Arc::new(Mutex::new(provider)), None)
    }

    #[test]
    fn test_localize_text_no_resource_no_customization() {
        let provider = MockProvider::new(Locale::LocaleString("en-US".to_string()));
        let helper = create_test_text_helper(provider);
        let text = helper.localize_text("test_node", &None, "Default");
        assert_eq!(text, "Default");
    }

    #[test]
    fn test_localize_text_with_resource_found() {
        let mut provider = MockProvider::new(Locale::LocaleString("en-US".to_string()));
        provider.add_resource(
            "hello_key",
            LocalizedResource::Text(LocalizedText { text: "Hello".to_string() }),
        );
        let helper = create_test_text_helper(provider);
        let text = helper.localize_text("test_node", &Some("hello_key".to_string()), "Default");
        assert_eq!(text, "Hello");
    }

    #[test]
    fn test_localize_text_with_resource_not_found() {
        let provider = MockProvider::new(Locale::LocaleString("en-US".to_string()));
        let helper = create_test_text_helper(provider);
        let text =
            helper.localize_text("test_node", &Some("non_existent_key".to_string()), "Default");
        assert_eq!(text, "Default");
    }

    #[test]
    fn test_localize_text_with_customization() {
        let provider = MockProvider::new(Locale::LocaleString("en-US".to_string()));
        let mut customizations = RenderCustomizations::new();
        customizations.set_text_content("test_node", "Custom Text");
        let helper = create_test_text_helper_with_customizations(provider, customizations);
        let text = helper.localize_text("test_node", &Some("hello_key".to_string()), "Default");
        assert_eq!(text, "Custom Text");
    }

    #[test]
    fn test_localize_text_with_design_default_locale() {
        let mut provider = MockProvider::new(Locale::DesignDefault);
        provider.add_resource(
            "hello_key",
            LocalizedResource::Text(LocalizedText { text: "Hello".to_string() }),
        );
        let mut customizations = RenderCustomizations::new();
        customizations.set_text_content("test_node", "Custom Text");
        let helper = create_test_text_helper_with_customizations(provider, customizations);
        let text = helper.localize_text("test_node", &Some("hello_key".to_string()), "Default");
        assert_eq!(text, "Custom Text");
    }

    #[test]
    fn test_a_shared_subtree_customization_is_held_without_a_copy() {
        let provider = MockProvider::new(Locale::LocaleString("en-US".to_string()));
        let mut helper =
            create_test_text_helper_with_customizations(provider, RenderCustomizations::new());
        let mut item = RenderCustomizations::new();
        item.set_text_content("test_node", "Item Text");
        let item = Arc::new(item);

        helper.enter_shared_customized_subtree(item.clone());
        assert_eq!(Arc::strong_count(&item), 2, "the helper holds the item's own customizations");
        let text = helper.localize_text("test_node", &Some("hello_key".to_string()), "Default");
        assert_eq!(text, "Item Text");

        helper.exit_customized_subtree();
        assert_eq!(Arc::strong_count(&item), 1);
    }

    #[test]
    fn test_localize_text_with_subtree_customization() {
        let provider = MockProvider::new(Locale::LocaleString("en-US".to_string()));
        let mut customizations = RenderCustomizations::new();
        customizations.set_text_content("test_node", "Custom Text");
        let subtree_customizations = RenderCustomizations::new();
        customizations.set_text_content("test_node", "Subtree Custom Text");

        let mut helper = create_test_text_helper_with_customizations(provider, customizations);
        helper.enter_customized_subtree(&subtree_customizations);

        let text = helper.localize_text("test_node", &Some("hello_key".to_string()), "Default");
        assert_eq!(text, "Subtree Custom Text");

        helper.exit_customized_subtree();
        let text = helper.localize_text("test_node", &Some("hello_key".to_string()), "Default");
        assert_eq!(text, "Subtree Custom Text");
    }

    #[test]
    fn test_localize_styled_text_no_resource() {
        let provider = MockProvider::new(Locale::LocaleString("en-US".to_string()));
        let helper = create_test_text_helper(provider);
        let default_runs =
            vec![StyledTextRun { text: "Default".to_string(), style: create_text_style() }];
        let runs = helper.localize_styled_text(&None, &default_runs);
        assert_eq!(runs, default_runs);
    }

    #[test]
    fn test_localize_styled_text_with_resource_found() {
        let mut provider = MockProvider::new(Locale::LocaleString("en-US".to_string()));
        provider.add_resource(
            "styled_key",
            LocalizedResource::TextList(LocalizedTextList {
                texts: vec![
                    LocalizedText { text: "Hello".to_string() },
                    LocalizedText { text: "World".to_string() },
                ],
            }),
        );
        let helper = create_test_text_helper(provider);
        let default_runs = vec![
            StyledTextRun { text: "Default1".to_string(), style: create_text_style() },
            StyledTextRun { text: "Default2".to_string(), style: create_text_style() },
        ];
        let runs = helper.localize_styled_text(&Some("styled_key".to_string()), &default_runs);
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0].text, "Hello");
        assert_eq!(runs[1].text, "World");
    }

    #[test]
    fn test_localize_styled_text_with_resource_mismatch_len() {
        let mut provider = MockProvider::new(Locale::LocaleString("en-US".to_string()));
        provider.add_resource(
            "styled_key",
            LocalizedResource::TextList(LocalizedTextList {
                texts: vec![LocalizedText { text: "Hello".to_string() }],
            }),
        );
        let helper = create_test_text_helper(provider);
        let default_runs = vec![
            StyledTextRun { text: "Default1".to_string(), style: create_text_style() },
            StyledTextRun { text: "Default2".to_string(), style: create_text_style() },
        ];
        let runs = helper.localize_styled_text(&Some("styled_key".to_string()), &default_runs);
        assert_eq!(runs, default_runs);
    }

    #[test]
    fn test_localize_styled_text_with_design_default_locale() {
        let mut provider = MockProvider::new(Locale::DesignDefault);
        provider.add_resource(
            "styled_key",
            LocalizedResource::TextList(LocalizedTextList {
                texts: vec![LocalizedText { text: "Hello".to_string() }],
            }),
        );
        let helper = create_test_text_helper(provider);
        let default_runs =
            vec![StyledTextRun { text: "Default".to_string(), style: create_text_style() }];
        let runs = helper.localize_styled_text(&Some("styled_key".to_string()), &default_runs);
        assert_eq!(runs, default_runs);
    }

    #[test]
    fn test_localize_styled_text_with_wrong_resource_type() {
        let mut provider = MockProvider::new(Locale::LocaleString("en-US".to_string()));
        provider.add_resource(
            "styled_key",
            LocalizedResource::Text(LocalizedText { text: "I am not a list".to_string() }),
        );
        let helper = create_test_text_helper(provider);
        let default_runs =
            vec![StyledTextRun { text: "Default".to_string(), style: create_text_style() }];
        let runs = helper.localize_styled_text(&Some("styled_key".to_string()), &default_runs);
        assert_eq!(runs, default_runs);
    }

    fn create_text_style() -> TextStyle {
        TextStyle {
            text_color: Background::Clear,
            font_size: 12.0,
            font_family: None,
            font_weight: 300.0,
            font_style: FontStyle::Normal,
            letter_spacing: 10.0,
            line_height: LineHeight::Pixels(20.0),
            text_decoration: TextDecoration::None,
        }
    }
}
