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

use crate::pre_render_cache::{BaselineCache, MeasuredTextCache};
use crate::pre_renderer::BumpExt;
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
    pub(crate) baseline_cache: BaselineCache,
    /// What was measured before. A helper's own until `keep_measured_texts` gives it the one
    /// that lives from frame to frame.
    measured_texts: MeasuredTextCache,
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
        self.subtree_customization = Some(Arc::new(subtree_customization.clone()));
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
        baseline_cache: BaselineCache,
    ) -> Self {
        Self::shared(
            Arc::new(customizations),
            localized_content_provider,
            layout_helper,
            baseline_cache,
        )
    }

    /// Creates a new `TextHelper` that reads base customizations someone else holds too, so
    /// that a pre-renderer and its helper read one table and neither needs a copy of it.
    pub fn shared(
        customizations: Arc<RenderCustomizations>,
        localized_content_provider: Arc<Mutex<dyn LocalizedContentProvider + Send>>,
        layout_helper: Option<Arc<Mutex<dyn LayoutHelper + Send>>>,
        baseline_cache: BaselineCache,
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
            baseline_cache,
            measured_texts: MeasuredTextCache::default(),
        }
    }

    /// The helper keeps what it measures in `measured_texts`, and measures nothing that is
    /// in there (`MeasuredTexts`).
    pub(crate) fn keep_measured_texts(&mut self, measured_texts: MeasuredTextCache) {
        self.measured_texts = measured_texts;
    }

    /// Measures a simple text with the layout helper, or takes what the same content, style
    /// and area measured before.
    fn measure_text(
        &self,
        helper: &Arc<Mutex<dyn LayoutHelper + Send>>,
        appearance: &DisplayListAppearance,
    ) -> Result<Option<har_platform_api::looper::TextMeasurement>, har_platform_api::error::Error>
    {
        let helper = helper.lock().unwrap();
        let DisplayListAppearance::Text { area, text, style } = appearance else {
            return helper.measure_appearance(appearance);
        };
        let generation = helper.loaded_generation();
        if let Ok(mut measured) = self.measured_texts.lock() {
            if let Some(measurement) = measured.get(generation, text, style, area) {
                return Ok(Some(measurement));
            }
        }
        let measurement = helper.measure_appearance(appearance)?;
        if let (Some(measurement), Ok(mut measured)) = (measurement, self.measured_texts.lock()) {
            measured.keep(generation, text, style, area, measurement);
        }
        Ok(measurement)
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
        unique_id: u32,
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
            Drawable::Text { res_name, content } => {
                let text_appearance = self.create_text_appearance(
                    view_name,
                    &Arc::new(style.clone()),
                    &Rect::new(0.0, 0.0, available_width, available_height),
                    res_name,
                    content,
                );
                match self.measure_text(helper, &text_appearance) {
                    Ok(Some(measurement)) => {
                        match self.baseline_cache.lock() {
                            Ok(mut cache) => {
                                cache.insert(unique_id, measurement.baseline);
                            }
                            Err(err) => {
                                log::warn!(
                                    "Failed to lock baseline cache due to poisoned mutex: {:?}",
                                    err
                                );
                            }
                        }
                        Some(DcSize {
                            width: f32::ceil(measurement.size.width),
                            height: f32::ceil(measurement.size.height),
                            ..Default::default()
                        })
                    }
                    Ok(None) => None,
                    Err(err) => {
                        log::error!("{:?}", err);
                        None
                    }
                }
            }
            Drawable::StyledText { res_name, content } => {
                let mut scratch = [core::mem::MaybeUninit::new(0u8); 4096];
                let mut bump = rustutils::bump::Bump::new_slice(&mut scratch);
                let text_appearance = self
                    .create_styled_text_appearance(
                        &Arc::new(style.clone()),
                        &Rect::new(0.0, 0.0, available_width, available_height),
                        res_name,
                        content,
                        &mut bump,
                    )
                    .ok()?;
                match helper.lock().unwrap().measure_appearance(&text_appearance) {
                    Ok(Some(measurement)) => {
                        match self.baseline_cache.lock() {
                            Ok(mut cache) => {
                                cache.insert(unique_id, measurement.baseline);
                            }
                            Err(err) => {
                                log::warn!(
                                    "Failed to lock baseline cache due to poisoned mutex: {:?}",
                                    err
                                );
                            }
                        }
                        Some(DcSize {
                            width: f32::ceil(measurement.size.width),
                            height: f32::ceil(measurement.size.height),
                            ..Default::default()
                        })
                    }
                    Ok(None) => None,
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
    pub fn create_text_appearance<'a>(
        &self,
        node_name: &str,
        style: &Arc<Style>,
        bounds: &Rect,
        resource: &Option<String>,
        default_text: &'a str,
    ) -> DisplayListAppearance<'a> {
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
        DisplayListAppearance::Text { area, text, style: style.clone() }
    }

    fn localize_text<'a>(
        &self,
        node_name: &str,
        resource: &Option<String>,
        default_text: &'a str,
    ) -> std::borrow::Cow<'a, str> {
        let customization = self
            .subtree_customization
            .as_ref()
            .and_then(|cust| cust.get(node_name))
            .or_else(|| self.customizations.get(node_name));
        if let Some(customized_text) = customization.as_ref().and_then(|cus| cus.get_text()) {
            return std::borrow::Cow::Owned(customized_text.clone());
        }
        if let Locale::DesignDefault = self.locale {
            return std::borrow::Cow::Borrowed(default_text);
        }

        let localized_resource = resource.as_ref().and_then(|res| {
            self.localized_content_provider.lock().unwrap().localize(&self.locale, res)
        });
        if let Some(resource) = localized_resource {
            if let LocalizedResource::Text(ref localized_text) = resource {
                return std::borrow::Cow::Owned(localized_text.text.clone());
            } else {
                log::error!("Got non text resource when localizing text");
            }
        }

        std::borrow::Cow::Borrowed(default_text)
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
    pub fn create_styled_text_appearance<'bump>(
        &self,
        style: &Arc<Style>,
        bounds: &Rect,
        resource: &Option<String>,
        default_text: &[StyledTextRun],
        allocator: &mut rustutils::bump::Bump<'bump>,
    ) -> Result<DisplayListAppearance<'bump>, rustutils::bump::AllocError> {
        // Compute the available area for the text.
        let area = match style.layout.size.width {
            Dimension::Auto | Dimension::Undefined => {
                Rect::new(0.0, 0.0, bounds.width, bounds.height)
            }
            _ => Rect::new(0.0, 0.0, style.node_size.width, style.node_size.height),
        };

        // Localize the runs of text directly into the bump arena.
        let text = self.localize_styled_text(resource, default_text, allocator)?;

        Ok(DisplayListAppearance::StyledText { area, text, style: style.clone() })
    }

    /// Localizes styled text runs directly into the bump arena.
    pub(crate) fn localize_styled_text<'bump>(
        &self,
        resource: &Option<String>,
        default_text: &[StyledTextRun],
        allocator: &mut rustutils::bump::Bump<'bump>,
    ) -> Result<
        std::borrow::Cow<'bump, [display_list::StyledTextRunRef<'bump>]>,
        rustutils::bump::AllocError,
    > {
        let len = default_text.len();
        let mem = allocator.alloc_for_array::<display_list::StyledTextRunRef<'bump>>(len)?;

        let use_localized = match self.locale {
            Locale::DesignDefault => None,
            _ => resource.as_ref().and_then(|res| {
                self.localized_content_provider.lock().unwrap().localize(&self.locale, res)
            }),
        };

        let localized_text_list = match use_localized {
            Some(LocalizedResource::TextList(ref list)) if list.texts.len() == len => Some(list),
            Some(_) => {
                log::error!(
                    "Localized content for styled text did not match length of default text or wrong type. \
                    Resource: {:?}, Language: {:?}",
                    resource,
                    self.locale,
                );
                None
            }
            None => None,
        };

        for i in 0..len {
            let run = &default_text[i];
            let text_str = if let Some(list) = localized_text_list {
                list.texts[i].text.as_str()
            } else {
                run.text.as_str()
            };
            let text_allocated = allocator.alloc_str(text_str)?;
            mem[i].write(display_list::StyledTextRunRef {
                text: std::borrow::Cow::Borrowed(text_allocated),
                style: run.style.clone(),
            });
        }

        // SAFETY: All `len` elements in `mem` were initialized above.
        let runs_slice = unsafe {
            core::slice::from_raw_parts(
                mem.as_ptr() as *const display_list::StyledTextRunRef<'bump>,
                len,
            )
        };

        Ok(std::borrow::Cow::Borrowed(runs_slice))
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
        TextHelper::new(
            RenderCustomizations::new(),
            Arc::new(Mutex::new(provider)),
            None,
            Arc::new(Mutex::new(HashMap::new())),
        )
    }

    fn create_test_text_helper_with_customizations(
        provider: MockProvider,
        customizations: RenderCustomizations,
    ) -> TextHelper {
        TextHelper::new(
            customizations,
            Arc::new(Mutex::new(provider)),
            None,
            Arc::new(Mutex::new(HashMap::new())),
        )
    }

    fn assert_runs_eq(runs: &[display_list::StyledTextRunRef<'_>], expected: &[StyledTextRun]) {
        assert_eq!(runs.len(), expected.len());
        for (r, e) in runs.iter().zip(expected.iter()) {
            assert_eq!(r.text, e.text);
            assert_eq!(r.style, e.style);
        }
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
        let mut scratch = [core::mem::MaybeUninit::new(0u8); 4096];
        let mut bump = rustutils::bump::Bump::new_slice(&mut scratch);
        let runs = helper.localize_styled_text(&None, &default_runs, &mut bump).unwrap();
        assert_runs_eq(&runs, &default_runs);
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
        let mut scratch = [core::mem::MaybeUninit::new(0u8); 4096];
        let mut bump = rustutils::bump::Bump::new_slice(&mut scratch);
        let runs = helper
            .localize_styled_text(&Some("styled_key".to_string()), &default_runs, &mut bump)
            .unwrap();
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
        let mut scratch = [core::mem::MaybeUninit::new(0u8); 4096];
        let mut bump = rustutils::bump::Bump::new_slice(&mut scratch);
        let runs = helper
            .localize_styled_text(&Some("styled_key".to_string()), &default_runs, &mut bump)
            .unwrap();
        assert_runs_eq(&runs, &default_runs);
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
        let mut scratch = [core::mem::MaybeUninit::new(0u8); 4096];
        let mut bump = rustutils::bump::Bump::new_slice(&mut scratch);
        let runs = helper
            .localize_styled_text(&Some("styled_key".to_string()), &default_runs, &mut bump)
            .unwrap();
        assert_runs_eq(&runs, &default_runs);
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
        let mut scratch = [core::mem::MaybeUninit::new(0u8); 4096];
        let mut bump = rustutils::bump::Bump::new_slice(&mut scratch);
        let runs = helper
            .localize_styled_text(&Some("styled_key".to_string()), &default_runs, &mut bump)
            .unwrap();
        assert_runs_eq(&runs, &default_runs);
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

    struct MockLayoutHelper {
        measurement: Option<har_platform_api::looper::TextMeasurement>,
    }

    impl LayoutHelper for MockLayoutHelper {
        unsafe fn load_font(
            &mut self,
            _: Vec<har_platform_api::graphics::FontInfo>,
            _: &'static [u8],
        ) -> Result<(), har_platform_api::error::Error> {
            Ok(())
        }

        fn loaded_fonts(
            &self,
        ) -> Result<
            std::collections::HashSet<har_platform_api::graphics::FontInfo>,
            har_platform_api::error::Error,
        > {
            Ok(std::collections::HashSet::new())
        }

        fn measure_appearance(
            &self,
            _appearance: &DisplayListAppearance,
        ) -> Result<Option<har_platform_api::looper::TextMeasurement>, har_platform_api::error::Error>
        {
            Ok(self.measurement)
        }
    }

    #[test]
    fn test_measure_view_size_caches_baseline() {
        use har_platform_api::looper::TextMeasurement;
        use squoosh::drawable::bounds::Size;

        let provider = MockProvider::new(Locale::LocaleString("en-US".to_string()));
        let layout_helper = Arc::new(Mutex::new(MockLayoutHelper {
            measurement: Some(TextMeasurement { size: Size::new(100.0, 50.0), baseline: 30.0 }),
        }));

        let helper = TextHelper::new(
            RenderCustomizations::new(),
            Arc::new(Mutex::new(provider)),
            Some(layout_helper),
            Arc::new(Mutex::new(HashMap::new())),
        );

        let drawable = Drawable::Text { content: "Test".to_string(), res_name: None };
        let style = Style::default();

        let size =
            helper.measure_view_size(42, "test_view", &drawable, &style, 200.0, 200.0).unwrap();

        assert_eq!(size.width, 100.0);
        assert_eq!(size.height, 50.0);

        let cached_baseline = helper.baseline_cache.lock().unwrap().get(&42).copied();
        assert_eq!(cached_baseline, Some(30.0));
    }
}
