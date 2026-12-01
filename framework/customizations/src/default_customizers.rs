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

use crate::customizations::RenderCustomizations;
use crate::render_customizations::{
    CustomizableListItem, DisplayState, List, ListCustomization, ListItem, NodePositionOverride,
    NodeSizeOverride, RenderCustomization,
};
use crate::{AnimationOverride, Customizer, CustomizerOutput, DesignDocument};
use har_types::animation::AnimationName;
use std::fmt::Debug;
use std::marker::PhantomData;

/// Allows using Into<CustomizerOutput> or impl From<T> for CustomizerOutput
#[derive(Clone, Debug, Default)]
pub struct DefaultIntoCustomizer;

impl<T: Into<CustomizerOutput>> Customizer<T> for DefaultIntoCustomizer {
    fn format(&mut self, value: T) -> CustomizerOutput {
        value.into()
    }
}

/// Turns a boolean into visibility customization.
#[derive(Clone, Debug, Default)]
pub struct DefaultVisibilityCustomizer;

impl Customizer<bool> for DefaultVisibilityCustomizer {
    fn format(&mut self, value: bool) -> CustomizerOutput {
        let display = if value { DisplayState::Visible } else { DisplayState::Invisible };
        CustomizerOutput::new_finished(RenderCustomization::Display(display))
    }
}

/// Turns a DisplayState into a display customization.
#[derive(Clone, Debug, Default)]
pub struct DefaultDisplayCustomizer;

impl Customizer<DisplayState> for DefaultDisplayCustomizer {
    fn format(&mut self, value: DisplayState) -> CustomizerOutput {
        CustomizerOutput::new_finished(RenderCustomization::Display(value))
    }
}

/// Turns a string into text content customization.
#[derive(Clone, Debug, Default)]
pub struct DefaultTextCustomizer;

impl Customizer<String> for DefaultTextCustomizer {
    fn format(&mut self, value: String) -> CustomizerOutput {
        CustomizerOutput::new_finished(RenderCustomization::TextContent(value))
    }
}

/// Turns a string into a variant name
#[derive(Clone, Debug, Default)]
pub struct DefaultVariantCustomizer;

impl Customizer<String> for DefaultVariantCustomizer {
    fn format(&mut self, value: String) -> CustomizerOutput {
        CustomizerOutput::new_finished(RenderCustomization::Variant(value))
    }
}

impl From<AnimationOverride> for CustomizerOutput {
    fn from(val: AnimationOverride) -> Self {
        CustomizerOutput::new_finished(RenderCustomization::AnimationOverride(val))
    }
}

/// Allows overriding the size of a node.
#[derive(Clone, Debug, Default)]
pub struct DefaultSizeOverrideCustomizer;

impl Customizer<Option<NodeSizeOverride>> for DefaultSizeOverrideCustomizer {
    fn format(&mut self, value: Option<NodeSizeOverride>) -> CustomizerOutput {
        CustomizerOutput::new_finished(RenderCustomization::NodeSizeOverride(
            value.unwrap_or_default(),
        ))
    }
}

/// Allows overriding the position of a node.
#[derive(Clone, Debug, Default)]
pub struct DefaultPositionOverrideCustomizer;

impl Customizer<Option<NodePositionOverride>> for DefaultPositionOverrideCustomizer {
    fn format(&mut self, value: Option<NodePositionOverride>) -> CustomizerOutput {
        CustomizerOutput::new_finished(RenderCustomization::NodePositionOverride(
            value.unwrap_or_default(),
        ))
    }
}

/// A default customizer for lists.
/// It iterates through the items in the list and creates a `ListCustomization`
/// that contains a `ListItem` for each item in the list.
#[derive(Clone, Debug)]
pub struct DefaultListCustomizer<T> {
    _list_type: PhantomData<T>,
}

impl<T: Clone + PartialEq + Debug + CustomizableListItem> Default for DefaultListCustomizer<T> {
    fn default() -> Self {
        Self { _list_type: Default::default() }
    }
}

impl<T: Clone + PartialEq + Debug + CustomizableListItem + DesignDocument> Customizer<List<T>>
    for DefaultListCustomizer<T>
{
    fn format(&mut self, mut list: List<T>) -> CustomizerOutput {
        let customization_list = list
            .items_mut()
            .iter_mut()
            .map(|item| {
                let mut customizations = RenderCustomizations::new();

                item.apply(&mut customizations);
                ListItem::new(
                    item.unique_id().clone(),
                    item.describe_content(),
                    item.node_selector().clone(),
                    customizations,
                )
            })
            .collect();

        let list_customization = ListCustomization::new(customization_list);
        CustomizerOutput::new_finished(RenderCustomization::ListCustomization(list_customization))
    }
}

/// A wrapper for controlling a UI component variant and its animation override.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AnimationControl<T> {
    /// The ui variant.
    pub variant: T,
    /// The animation override.
    pub animation_name: Option<AnimationName>,
}

/// A customizer that returns both the variant customization and an animation override.
#[derive(Debug, Default, Copy, Clone)]
pub struct AnimationControlCustomizer;

impl<T: Into<CustomizerOutput>> Customizer<AnimationControl<T>> for AnimationControlCustomizer {
    fn format(&mut self, value: AnimationControl<T>) -> CustomizerOutput {
        let variant_output: CustomizerOutput = value.variant.into();
        let variant_customization = variant_output.result;

        if let Some(animation_name) = value.animation_name {
            CustomizerOutput::new_finished(RenderCustomization::Multiple(vec![
                variant_customization,
                RenderCustomization::AnimationOverride(AnimationOverride::PlayNamed(
                    animation_name,
                )),
            ]))
        } else {
            CustomizerOutput::new_finished(variant_customization)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render_customizations::{
        CustomizableListItem, List, ListCustomization, ListItem, NodeSelector,
    };
    use crate::DesignDocument;

    #[derive(Clone, Debug, PartialEq)]
    struct TestListItem {
        id: String,
    }

    impl DesignDocument for TestListItem {
        fn apply(
            &mut self,
            _customizations: &mut RenderCustomizations,
        ) -> Vec<crate::UpdatePolicy> {
            vec![]
        }
    }

    impl CustomizableListItem for TestListItem {
        fn node_selector(&self) -> NodeSelector {
            NodeSelector::Node { node_id: self.id.clone() }
        }
        fn unique_id(&self) -> &String {
            &self.id
        }
        fn describe_content(&self) -> String {
            self.id.clone()
        }
    }

    #[test]
    fn test_default_list_customizer() {
        let mut customizer = DefaultListCustomizer::<TestListItem>::default();
        let items = vec![
            TestListItem { id: "item1".to_string() },
            TestListItem { id: "item2".to_string() },
        ];
        let list = List::new(items);

        let output = customizer.format(list);

        let expected_list_items = vec![
            ListItem::new(
                "item1".to_string(),
                "item1".to_string(),
                NodeSelector::simple_node("item1"),
                RenderCustomizations::new(),
            ),
            ListItem::new(
                "item2".to_string(),
                "item2".to_string(),
                NodeSelector::simple_node("item2"),
                RenderCustomizations::new(),
            ),
        ];
        let expected_customization =
            RenderCustomization::ListCustomization(ListCustomization::new(expected_list_items));

        assert_eq!(output.result, expected_customization);
        assert_eq!(output.update_policy, crate::UpdatePolicy::Finished);
    }
}
