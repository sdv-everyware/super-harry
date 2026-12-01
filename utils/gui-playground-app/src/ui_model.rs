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
    AnimationOverride, Customizer, CustomizerOutput, DesignDocument, DesignDocumentRoot,
    ImageContentData, UpdatePolicy,
};
use derive_customizations::DesignDocument;
use derive_customizations::IntoVariantCustomizer;
use har_platform_api::looper::DisplayId;
use har_types::resources::ResourceToken;
use har_ui_model_derive::HarUiModel;
use har_ui_model_derive::NoDesignTokensOrVariables;
use harry_animation::animations::Animations;
use harry_animation::api::RepeatType;
use harry_animation::smooth_animation::{
    CustomEasing, CustomEasingFunction, Easing, SmoothAnimation,
};
use log::trace;
use std::collections::HashMap;
use std::time::Duration;

// See the figma doc here:
// https://www.figma.com/design/k0oc8XLa5hGdzPq28rb96k/YelloCarExample?m=auto&node-id=0-1&t=2UaRLFNPP9M7STGF-1

/// Implements the UI Model that represents the figma document customizations.
#[derive(DesignDocument, Debug, HarUiModel, NoDesignTokensOrVariables)]
#[DesignDocument(root)]
pub struct UiModel {
    customizers: UiModelCustomizers,
    display_map: HashMap<DisplayId, String>,
    image_map: HashMap<String, ImageContentData>,

    #[Design(node = "Scene", interactive)]
    current_screen: Screen,
    #[Design(node = "ProgressDisplay", interactive)]
    progress_display: Progress,
    #[Design(node = "PRND", interactive)]
    prnd: GearView,
    #[Design(node = "BackgroundOverlay")]
    background_overlay: Background,
    #[Design(node = "img_frame", interactive)]
    t1_image: ImageContentData,

    #[Design(nested = true)]
    animations: AnimationControl,

    #[Design(node = "MyList")]
    pub my_list: List<ExampleListItem>,
}

/// Defines list item types. See design.
#[derive(Clone, Debug, PartialEq)]
pub enum ListItemType {
    /// The first list item type.
    One,
    /// The second list item type with optional rounded background
    Two { round: bool },
}

#[derive(Clone, Debug, DesignDocument)]
pub struct ExampleListItem {
    customizers: ExampleListItemCustomizers,
    unique_id: String,
    #[Design(node = "#label", interactive)]
    label: String,
    item_type: ListItemType,
}

impl PartialEq for ExampleListItem {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(&self.customizers, &other.customizers)
            && self.unique_id == other.unique_id
            && self.item_type == other.item_type
            && self.label == other.label
    }
}

impl CustomizableListItem for ExampleListItem {
    fn node_selector(&self) -> NodeSelector {
        match &self.item_type {
            ListItemType::One => NodeSelector::Node { node_id: "ListItemOne".to_string() },
            ListItemType::Two { round, .. } => NodeSelector::ComponentWithVariant {
                component_id: "ListItemTwo".to_string(),
                variant_qualifier: match round {
                    true => "item-type=circle".to_string(),
                    false => "item-type=rect".to_string(),
                },
            },
        }
    }

    fn unique_id(&self) -> &String {
        &self.unique_id
    }

    fn describe_content(&self) -> String {
        format!(
            "{} - {}",
            self.label,
            match self.item_type {
                ListItemType::One => "One".to_string(),
                ListItemType::Two { round } => format!("Two - round: {round}"),
            }
        )
    }
}

impl ExampleListItem {
    pub fn new(unique_id: impl ToString, item_type: ListItemType, label: impl ToString) -> Self {
        Self {
            unique_id: unique_id.to_string(),
            item_type,
            label: label.to_string(),
            customizers: Default::default(),
        }
    }
}

#[derive(DesignDocument, Debug)]
pub struct AnimationControl {
    customizers: AnimationControlCustomizers,
    #[Design(node = "Scene", interactive)]
    scene_state_animation_timing: AnimationOverride,
    #[Design(node = "PRNDState", interactive)]
    prnd_state_animation_timing: AnimationOverride,
    #[Design(node = "PRNDFrame", interactive)]
    prnd_frame_animation_timing: AnimationOverride,

    #[Design(node = "T1", interactive)]
    t1_animation_timing: AnimationOverride,
    #[Design(node = "T2", interactive)]
    t2_animation_timing: AnimationOverride,
    #[Design(node = "T3", interactive)]
    t3_animation_timing: AnimationOverride,
    #[Design(node = "T4", interactive)]
    t4_animation_timing: AnimationOverride,
    #[Design(node = "T5", interactive)]
    t5_animation_timing: AnimationOverride,
    #[Design(node = "T6", interactive)]
    t6_animation_timing: AnimationOverride,
    #[Design(node = "T7", interactive)]
    t7_animation_timing: AnimationOverride,
    #[Design(node = "T8", interactive)]
    t8_animation_timing: AnimationOverride,

    // Using the Variant name here, because those were replaced with views that have the wrong name.
    #[Design(node = "Progress")]
    progress_animation_timing: AnimationOverride,
}

/// Defines the current main screen to display.
/// This intended to help adding new screens to the figma doc with ease.
#[derive(Clone, Debug, Default, IntoVariantCustomizer)]
pub enum Screen {
    #[default]
    #[DesignVariant(variant = "SceneState=BeforeWelcome")]
    BeforeWelcome,
    #[DesignVariant(variant = "SceneState=Closed")]
    Closed,
    #[DesignVariant(variant = "SceneState=Open")]
    Open,
    #[DesignVariant(variant = "SceneState=CenterAll")]
    CenterAll,
}

/// Defines the progress state.
// TODO: Remove this when the view's are not replaced in the tree and we know the view's original name.
#[derive(Clone, Debug, Default, IntoVariantCustomizer)]
pub enum Progress {
    #[default]
    #[DesignVariant(variant = "Progress=BeforeWelcome")]
    BeforeWelcome,
    #[DesignVariant(variant = "Progress=Closed")]
    Closed,
    #[DesignVariant(variant = "Progress=Open")]
    Open,
    #[DesignVariant(variant = "Progress=CenterAll")]
    CenterAll,
}

#[derive(Clone, Debug, Default, IntoVariantCustomizer)]
pub enum Background {
    #[DesignVariant(variant = "BackgroundVisible=false")]
    NotVisible,
    #[default]
    #[DesignVariant(variant = "BackgroundVisible=true")]
    Visible,
}

#[derive(Clone, Debug, Default, IntoVariantCustomizer)]
pub enum GearView {
    #[default]
    #[DesignVariant(variant = "PRNDState=Closed")]
    Closed,
    #[DesignVariant(variant = "PRNDState=Park")]
    P,
    #[DesignVariant(variant = "PRNDState=Reverse")]
    R,
    #[DesignVariant(variant = "PRNDState=Neutral")]
    N,
    #[DesignVariant(variant = "PRNDState=Drive")]
    D,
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
    pub fn new(
        display_map: HashMap<DisplayId, String>,
        image_map: HashMap<String, ImageContentData>,
    ) -> UiModel {
        // Setting up main animation customizations here.
        fn some_delay_millis(millis: u64) -> Option<Duration> {
            Some(Duration::from_millis(millis))
        }
        // little helpers for creating animation objects.
        fn smooth_animation(duration: Duration, easing: Easing) -> Animations {
            Animations::Smooth(SmoothAnimation::new(duration, RepeatType::NoRepeat, easing))
        }

        // Configures the animation scene state changes.
        let animation_scene_state = smooth_animation(Duration::from_millis(700), Easing::ease_in());
        // Configures the animation for telltale updates.
        let telltale_animation =
            smooth_animation(Duration::from_millis(1200), Easing::ease_in_out());
        // Configures the animation for the PRND state change event.
        let animation_prnd_state = smooth_animation(Duration::from_millis(400), Easing::ease_out());
        // Configures the animation for the PRND frame fade in/out event.
        let animation_prnd_frame = smooth_animation(Duration::from_millis(500), Easing::ease_in());

        struct MyEasing;
        impl CustomEasingFunction for MyEasing {
            fn calculate(&self, current_value: f32) -> f32 {
                (current_value * 10f32).round() / 10f32
            }
        }

        let t1_easing =
            Easing::Custom(CustomEasing::new("my_unique_easing".to_string(), MyEasing {}));
        let t1_animation = smooth_animation(Duration::from_millis(1200), t1_easing);
        // To show the progress animation, including any initial delays
        let longest_duration = Duration::from_millis(2000);

        UiModel {
            customizers: UiModelCustomizers::default(),
            display_map,
            current_screen: Screen::BeforeWelcome,
            progress_display: Progress::BeforeWelcome,
            prnd: GearView::Closed,
            background_overlay: Background::Visible,
            t1_image: image_map
                .get("map.svg")
                .or_else(|| image_map.get("map.png"))
                .cloned()
                .unwrap_or_else(|| {
                    log::warn!(
                        "Neither 'map.svg' nor 'map.png' found in data path, using placeholder"
                    );
                    ImageContentData::new_placeholder(ResourceToken::new(0, 0))
                }),
            image_map,
            animations: AnimationControl {
                customizers: AnimationControlCustomizers::default(),
                scene_state_animation_timing: AnimationOverride::new_custom(
                    None,
                    animation_scene_state,
                ),
                prnd_state_animation_timing: AnimationOverride::new_custom(
                    None,
                    animation_prnd_state,
                ),
                prnd_frame_animation_timing: AnimationOverride::new_custom(
                    some_delay_millis(400),
                    animation_prnd_frame,
                ),
                progress_animation_timing: AnimationOverride::new_custom(
                    None,
                    smooth_animation(longest_duration, Easing::linear()),
                ),
                t1_animation_timing: AnimationOverride::new_custom(
                    some_delay_millis(100),
                    t1_animation.clone(),
                ),
                t2_animation_timing: AnimationOverride::new_custom(
                    some_delay_millis(200),
                    telltale_animation.clone(),
                ),
                t3_animation_timing: AnimationOverride::new_custom(
                    some_delay_millis(300),
                    telltale_animation.clone(),
                ),
                t4_animation_timing: AnimationOverride::new_custom(
                    some_delay_millis(400),
                    telltale_animation.clone(),
                ),
                t5_animation_timing: AnimationOverride::new_custom(
                    some_delay_millis(500),
                    telltale_animation.clone(),
                ),
                t6_animation_timing: AnimationOverride::new_custom(
                    some_delay_millis(600),
                    telltale_animation.clone(),
                ),
                t7_animation_timing: AnimationOverride::new_custom(
                    some_delay_millis(700),
                    telltale_animation.clone(),
                ),
                t8_animation_timing: AnimationOverride::new_custom(
                    some_delay_millis(800),
                    telltale_animation.clone(),
                ),
            },
            my_list: vec![].into(),
        }
    }

    /// Updates the current screen to the given screen.
    #[tracing::instrument(skip_all)]
    pub fn set_current_screen(&mut self, current_screen: Screen) {
        trace!("Current screen: {:?}", current_screen);
        self.progress_display = match &current_screen {
            Screen::BeforeWelcome => Progress::BeforeWelcome,
            Screen::Closed => Progress::Closed,
            Screen::Open => Progress::Open,
            Screen::CenterAll => Progress::CenterAll,
        };
        self.current_screen = current_screen;
    }

    #[tracing::instrument(skip_all)]
    pub fn set_background_overlay(&mut self, background_overlay: Background) {
        trace!("set_background_overlay: {:?}", background_overlay);
        self.background_overlay = background_overlay;
    }
    #[tracing::instrument(skip_all)]
    pub fn set_prnd(&mut self, prnd: GearView) {
        trace!("set_prnd: {:?}", prnd);
        self.prnd = prnd;
    }
    #[tracing::instrument(skip_all)]
    pub fn set_custom_image(&mut self, image: ImageContentData) {
        self.t1_image = image;
    }
    #[tracing::instrument(skip_all)]
    pub fn get_image(&self, name: &str) -> ImageContentData {
        self.image_map.get(name).cloned().unwrap_or_else(|| {
            log::warn!("Image '{}' not found in data path, using placeholder", name);
            ImageContentData::new_placeholder(ResourceToken::new(0, 0))
        })
    }
}

impl DesignDocumentRoot for UiModel {
    #[tracing::instrument(skip_all)]
    fn get_root_node(&self, display_id: u32) -> Option<String> {
        self.display_map.get(&DisplayId::new(display_id)).cloned()
    }
}
