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

// Customizations are applied when the DisplayList is built.

use crate::{
    AnimationOverride, CustomizationProvider, Customized, CustomizerOutput, ExternalImageContent,
    ImageContentData,
};
use har_graphics_types::{f32_eq, normalize_f32, Color};
use std::collections::HashMap;
use std::fmt::{Debug, Formatter};
use std::hash::{Hash, Hasher};

fn opt_float_eq(a: Option<f32>, b: Option<f32>) -> bool {
    match (a, b) {
        (Some(x), Some(y)) => f32_eq(x, y),
        (None, None) => true,
        _ => false,
    }
}

/// Defines the display state of a UI element.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DisplayState {
    /// The element is visible.
    Visible,
    /// The element is invisible but still takes up space in the layout.
    Invisible,
    /// The element is not displayed and takes up no space in the layout.
    Gone,
}

/// The supported customization types.
#[derive(Clone, Debug, PartialEq)]
pub enum RenderCustomization {
    /// A customization which will alter a UI element's display state at runtime.
    Display(DisplayState),
    /// A customization which will alter a UI element's visibility at runtime.
    #[deprecated(note = "Use Display instead")]
    Visibility(bool),
    /// A customization which will alter a UI element's text content at runtime.
    TextContent(String),
    /// A customization which will set a UI between a set of known variants.
    Variant(String),
    /// A customization which carries RGBA8888 Camera/Video data for display.
    /// The target UI element will be rendered with the binary data as an image.
    ImageContent(ImageContentData),
    /// A customization that applies an independently rendered custom image, which
    /// may or may not have arrived at the time when this element is rendered.
    ExternalImage(ExternalImageContent),
    /// Opacity customization.
    Opacity(f32),
    /// Background Clear Customization,
    BackgroundClear(bool),
    /// Overrides an animation.
    AnimationOverride(AnimationOverride),
    /// A customization that sets the current value of a meter (e.g.: a dial,
    /// gauge, progress bar, etc).
    MeterValue(f32),
    /// A customization that resizes a node.
    NodeSizeOverride(NodeSizeOverride),
    /// A customization that makes a node interactive.
    Interactive(bool),
    /// Applies a list of customizations (recursively).
    /// In case of multiple customizations applied from the same variant, the last will take effect.
    Multiple(Vec<RenderCustomization>),
    /// A customizations the moves the position of the node.
    NodePositionOverride(NodePositionOverride),
    /// A customization that sets list items.
    ListCustomization(ListCustomization),
    /// A debug outline with a specific color.
    DebugOutline(Color),
}

/// Internal struct that holds all kind of customizations possible for any node.
#[derive(Clone, Default)]
pub struct RenderCustomizationCollection {
    display: Option<DisplayState>,
    text: Option<String>,
    variant: Option<String>,
    image_content: Option<ImageContentData>,
    external_image_content: Option<ExternalImageContent>,
    opacity: Option<f32>,
    background_clear: Option<bool>,
    animation: Option<AnimationOverride>,
    meter_value: Option<f32>,
    resize_node: Option<NodeSizeOverride>,
    interactive: Option<bool>,
    node_position: Option<NodePositionOverride>,
    list_customization: Option<ListCustomization>,
    debug_outline: Option<Color>,
}

impl PartialEq for RenderCustomizationCollection {
    fn eq(&self, other: &Self) -> bool {
        self.display == other.display
            && self.text == other.text
            && self.variant == other.variant
            && self.image_content == other.image_content
            && self.external_image_content == other.external_image_content
            && opt_float_eq(self.opacity, other.opacity)
            && self.background_clear == other.background_clear
            && self.animation == other.animation
            && opt_float_eq(self.meter_value, other.meter_value)
            && self.resize_node == other.resize_node
            && self.interactive == other.interactive
            && self.node_position == other.node_position
            && self.list_customization == other.list_customization
            && self.debug_outline == other.debug_outline
    }
}

impl Eq for RenderCustomizationCollection {}

impl std::hash::Hash for RenderCustomizationCollection {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.display.hash(state);
        self.text.hash(state);
        self.variant.hash(state);
        self.image_content.hash(state);
        self.external_image_content.hash(state);
        self.opacity.map(normalize_f32).hash(state);
        self.background_clear.hash(state);
        self.animation.hash(state);
        self.meter_value.map(normalize_f32).hash(state);
        self.resize_node.hash(state);
        self.interactive.hash(state);
        self.node_position.hash(state);
        self.list_customization.hash(state);
        self.debug_outline.hash(state);
    }
}

// Only print the values that were set.
// Expected to print `RenderCustomizationCollection { text: "D" }`
impl Debug for RenderCustomizationCollection {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        let mut print = f.debug_struct("RenderCustomizationCollection");
        if let Some(display) = &self.display {
            print.field("display", display);
        }
        if let Some(text) = &self.text {
            print.field("text", text);
        }
        if let Some(variant) = &self.variant {
            print.field("variant", variant);
        }
        if let Some(image_content) = &self.image_content {
            print.field("image_content", image_content);
        }
        if let Some(external_image_content) = &self.external_image_content {
            print.field("external_image_content", external_image_content);
        }
        if let Some(opacity) = &self.opacity {
            print.field("opacity", opacity);
        }
        if let Some(background_clear) = &self.background_clear {
            print.field("background_clear", background_clear);
        }
        if let Some(animation) = &self.animation {
            print.field("animation", animation);
        }
        if let Some(meter_value) = &self.meter_value {
            print.field("meter_value", meter_value);
        }
        if let Some(resize_node) = &self.resize_node {
            print.field("resize_node", resize_node);
        }
        if let Some(interactive) = &self.interactive {
            print.field("interactive", interactive);
        }
        if let Some(node_position) = &self.node_position {
            print.field("node_position", node_position);
        }
        if let Some(list_customization) = &self.list_customization {
            print.field("list_customization", list_customization);
        }
        if let Some(debug_outline) = &self.debug_outline {
            print.field("debug_outline", debug_outline);
        }
        print.finish()
    }
}

/// An override to the node size.
#[derive(Clone, Debug, Default)]
pub struct NodeSizeOverride {
    width: Option<f32>,
    height: Option<f32>,
}

impl PartialEq for NodeSizeOverride {
    fn eq(&self, other: &Self) -> bool {
        opt_float_eq(self.width, other.width) && opt_float_eq(self.height, other.height)
    }
}

impl Eq for NodeSizeOverride {}

impl std::hash::Hash for NodeSizeOverride {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.width.map(normalize_f32).hash(state);
        self.height.map(normalize_f32).hash(state);
    }
}

impl NodeSizeOverride {
    /// Creates a new NodeSizeOverride instance.
    pub fn new(width: Option<f32>, height: Option<f32>) -> Self {
        Self { width, height }
    }

    /// Returns the width of the node size override.
    pub fn width(&self) -> Option<f32> {
        self.width
    }

    /// Returns the height of the node size override.
    pub fn height(&self) -> Option<f32> {
        self.height
    }
}

/// An override to the node position
#[derive(Clone, Debug, Default)]
pub struct NodePositionOverride {
    x: Option<f32>,
    y: Option<f32>,
}

impl PartialEq for NodePositionOverride {
    fn eq(&self, other: &Self) -> bool {
        opt_float_eq(self.x, other.x) && opt_float_eq(self.y, other.y)
    }
}

impl Eq for NodePositionOverride {}

impl std::hash::Hash for NodePositionOverride {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.x.map(normalize_f32).hash(state);
        self.y.map(normalize_f32).hash(state);
    }
}

impl NodePositionOverride {
    /// Creates a new NodePositionOverride instance.
    pub fn new(x: Option<f32>, y: Option<f32>) -> Self {
        Self { x, y }
    }

    /// Returns the x position of the node position override.
    pub fn x(&self) -> Option<f32> {
        self.x
    }

    /// Returns the y position of the node position override.
    pub fn y(&self) -> Option<f32> {
        self.y
    }
}

impl Customized for RenderCustomizationCollection {
    fn get_override(&self) -> Option<String> {
        self.variant.clone()
    }

    fn get_display(&self) -> Option<DisplayState> {
        self.display
    }

    fn get_opacity(&self) -> Option<f32> {
        self.opacity
    }

    fn get_background_clear(&self) -> Option<bool> {
        self.background_clear
    }

    fn get_text(&self) -> Option<&String> {
        self.text.as_ref()
    }

    fn get_image_content(&self) -> Option<&ImageContentData> {
        self.image_content.as_ref()
    }
    fn get_external_image_content(&self) -> Option<&ExternalImageContent> {
        self.external_image_content.as_ref()
    }

    fn get_animation_customization(&self) -> Option<&AnimationOverride> {
        self.animation.as_ref()
    }

    fn get_meter_value(&self) -> Option<f32> {
        self.meter_value
    }

    fn get_node_size_override(&self) -> Option<&NodeSizeOverride> {
        self.resize_node.as_ref()
    }

    fn is_interactive(&self) -> Option<bool> {
        self.interactive
    }

    fn get_node_position_override(&self) -> Option<&NodePositionOverride> {
        self.node_position.as_ref()
    }

    fn get_list_customization(&self) -> Option<&ListCustomization> {
        self.list_customization.as_ref()
    }

    fn get_debug_outline(&self) -> Option<Color> {
        self.debug_outline
    }
}

/// Struct that holds all customization data for a single frame.
///
/// Maps the keyword of a node to its customizations.
#[derive(Clone, Debug)]
pub struct RenderCustomizations(HashMap<String, RenderCustomizationCollection>);

impl PartialEq for RenderCustomizations {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl Eq for RenderCustomizations {}

impl std::hash::Hash for RenderCustomizations {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        let mut hash_sum: u64 = 0;
        for (key, val) in &self.0 {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            key.hash(&mut h);
            val.hash(&mut h);
            hash_sum = hash_sum.wrapping_add(h.finish());
        }
        hash_sum.hash(state);
    }
}
impl Default for RenderCustomizations {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderCustomizations {
    /// Creates a new RenderCustomizations object
    pub fn new() -> RenderCustomizations {
        RenderCustomizations(HashMap::new())
    }

    /// Updates the display state for the given node.
    pub fn set_display(&mut self, keyword: impl Into<String>, display: DisplayState) {
        self.update_customization(keyword, |customizations| customizations.display = Some(display));
    }

    /// Updates the visibility for the given node.
    pub fn set_visibility(&mut self, keyword: impl Into<String>, visible: bool) {
        let display = if visible { DisplayState::Visible } else { DisplayState::Invisible };
        self.set_display(keyword, display);
    }

    /// Updates the text content for the given node.
    pub fn set_text_content(&mut self, keyword: impl Into<String>, content: impl Into<String>) {
        self.update_customization(keyword, |customizations| {
            customizations.text = Some(content.into())
        });
    }

    /// Updates the variant override for the given node.
    pub fn set_override(&mut self, keyword: impl Into<String>, variant: impl Into<String>) {
        self.update_customization(keyword, |customizations| {
            customizations.variant = Some(variant.into())
        });
    }

    /// Sets an image to the given node.
    pub fn set_image(&mut self, keyword: impl Into<String>, image: ImageContentData) {
        self.update_customization(keyword, |customizations| {
            customizations.image_content = Some(image)
        });
    }

    /// Sets an externally rendered image to the given node.
    pub fn set_external_image(
        &mut self,
        keyword: impl Into<String>,
        external_image: ExternalImageContent,
    ) {
        self.update_customization(keyword, |customizations| {
            customizations.external_image_content = Some(external_image)
        });
    }

    /// Updates the opacity on the given node.
    pub fn set_opacity(&mut self, keyword: impl Into<String>, opacity: f32) {
        self.update_customization(keyword, |customizations| customizations.opacity = Some(opacity));
    }

    /// Clears the background on the given node.
    pub fn set_background_clear(&mut self, keyword: impl Into<String>, clear: bool) {
        self.update_customization(keyword, |customizations| {
            customizations.background_clear = Some(clear);
        });
    }

    /// Updates the node size override on the given node.
    pub fn set_node_size_override(
        &mut self,
        keyword: impl Into<String>,
        size_override: NodeSizeOverride,
    ) {
        self.update_customization(keyword, |customizations| {
            customizations.resize_node = Some(size_override)
        });
    }

    /// Applies an animation spec to the given node.
    pub fn set_animation_override(
        &mut self,
        keyword: impl Into<String>,
        animation_override: AnimationOverride,
    ) {
        self.update_customization(keyword, |customizations| {
            customizations.animation = Some(animation_override)
        });
    }

    /// Sets the current value of a meter (e.g.: a dial, gauge, progress bar, etc).
    pub fn set_meter_value(&mut self, keyword: impl Into<String>, value: f32) {
        self.update_customization(keyword, |customizations| {
            customizations.meter_value = Some(value)
        });
    }

    /// Sets the current node interactive.
    pub fn set_interactive(&mut self, keyword: impl Into<String>, interactive: bool) {
        self.update_customization(keyword, |customizations| {
            customizations.interactive = Some(interactive)
        });
    }

    /// Updates the node position override on the given node.
    pub fn set_node_position_override(
        &mut self,
        keyword: impl Into<String>,
        position_override: NodePositionOverride,
    ) {
        self.update_customization(keyword, |customizations| {
            customizations.node_position = Some(position_override)
        });
    }

    /// Sets a list customization on the given node.
    pub fn set_list_override(
        &mut self,
        keyword: impl Into<String>,
        list_customization: ListCustomization,
    ) {
        self.update_customization(keyword, |customizations| {
            customizations.list_customization = Some(list_customization)
        });
    }

    /// Sets a debug outline on the given node.
    pub fn set_debug_outline(&mut self, keyword: impl Into<String>, color: Color) {
        self.update_customization(keyword, |customizations| {
            customizations.debug_outline = Some(color)
        });
    }

    /// Updates customizations on the given node.
    pub fn set(&mut self, keyword: impl Into<String> + Clone, customization: RenderCustomization) {
        match customization {
            RenderCustomization::Display(display) => self.set_display(keyword, display),
            #[allow(deprecated)]
            RenderCustomization::Visibility(visible) => self.set_visibility(keyword, visible),
            RenderCustomization::TextContent(text) => self.set_text_content(keyword, text),
            RenderCustomization::Variant(variant) => self.set_override(keyword, variant),
            RenderCustomization::ImageContent(image) => self.set_image(keyword, image),
            RenderCustomization::ExternalImage(external_image) => {
                self.set_external_image(keyword, external_image)
            }
            RenderCustomization::Opacity(opacity) => self.set_opacity(keyword, opacity),
            RenderCustomization::BackgroundClear(clear) => {
                self.set_background_clear(keyword, clear)
            }
            RenderCustomization::Multiple(customizations) => {
                for customization in customizations {
                    self.set(keyword.clone(), customization);
                }
            }
            // RenderCustomization::Bounds(bounds) => self.set_bounds(keyword.into(), bounds),
            RenderCustomization::AnimationOverride(animation_override) => {
                self.set_animation_override(keyword, animation_override)
            }
            RenderCustomization::MeterValue(meter_value) => {
                self.set_meter_value(keyword, meter_value)
            }
            RenderCustomization::NodeSizeOverride(size_override) => {
                self.set_node_size_override(keyword, size_override);
            }
            RenderCustomization::Interactive(interactive) => {
                self.set_interactive(keyword, interactive)
            }
            RenderCustomization::NodePositionOverride(position_override) => {
                self.set_node_position_override(keyword, position_override)
            }
            RenderCustomization::ListCustomization(list) => self.set_list_override(keyword, list),
            RenderCustomization::DebugOutline(color) => self.set_debug_outline(keyword, color),
        }
    }

    /// Returns an iterator over the customizations.
    pub fn iter(&self) -> impl Iterator<Item = (&String, &RenderCustomizationCollection)> {
        self.0.iter()
    }

    /// Returns the size of the customization map. (the number of nodes customized)
    pub fn get_size(&self) -> usize {
        self.0.keys().len()
    }

    /// Returns the customization for the given node.
    pub fn get(&self, keyword: &str) -> Option<&impl Customized> {
        self.0.get(keyword)
    }

    fn update_customization(
        &mut self,
        keyword: impl Into<String>,
        update_fn: impl FnOnce(&mut RenderCustomizationCollection),
    ) {
        // If the key already exists, update it. Otherwise, insert a new default collection.
        let customization = self.0.entry(keyword.into()).or_default();
        update_fn(customization);
    }
}

impl CustomizationProvider for RenderCustomizations {
    fn get(&self, keyword: &str) -> Option<&dyn Customized> {
        self.0.get(keyword).map(|c| c as &dyn Customized)
    }
}

impl From<ImageContentData> for CustomizerOutput {
    fn from(value: ImageContentData) -> Self {
        CustomizerOutput::new_finished(RenderCustomization::ImageContent(value))
    }
}

/// A list of items that can be customized.
///
/// This struct is used by the `DefaultListCustomizer` to generate a `ListCustomization`.
/// It holds a vector of items that implement the `CustomizableListItem` trait.
#[derive(Clone, Debug, Default)]
pub struct List<T: Clone + Debug + CustomizableListItem> {
    items: Vec<T>,
}

/// A trait that must be implemented by items that can be part of a customizable list.
pub trait CustomizableListItem {
    /// Returns the node selector of the item.
    ///
    /// This is used to identify the node in the design document that should be used as a template
    /// for this item. The renderer will clone the node with this id and apply the customizations
    /// for this item to it.
    fn node_selector(&self) -> NodeSelector;

    /// Gets the stable and unique identifier for this list item.
    ///
    /// This ID is used by the rendering engine to differentiate between list items,
    /// enabling correct animations and efficient updates. The ID for a given item
    /// must not change, even if its data or position in the list does.
    ///
    /// For example, using a database primary key is a good source for a unique ID,
    /// whereas using the item's index in the list is not, as it is not stable.
    fn unique_id(&self) -> &String;

    /// Produces a string that is unique to the content of this node.
    ///
    /// This is used by the rendering engine to detect if the content of a list item
    /// has changed. If the content has changed, the renderer will re-render the item.
    /// The descriptor should be unique for each content change. For example, a checksum of
    /// the content, or a version number.
    fn describe_content(&self) -> String;
}

/// Defines how to select a node to be used as a template for a list item.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub enum NodeSelector {
    /// No node is selected. This will result in an no list item added.
    #[default]
    None,
    /// Selects a node by its id.
    Node {
        /// The id of the node to select.
        node_id: String,
    },
    /// Selects a component by its id and a variant qualifier.
    ComponentWithVariant {
        /// The id of the component to select.
        component_id: String,
        /// The variant qualifier of the component to select.
        variant_qualifier: String,
    },
}

impl NodeSelector {
    /// Creates a new node selector that selects a node by its id.
    pub fn simple_node(node_id: impl ToString) -> Self {
        Self::Node { node_id: node_id.to_string() }
    }

    /// Creates a new node selector that selects a component by its id and a variant qualifier.
    pub fn component_variant(
        component_id: impl ToString,
        variant_qualifier: impl ToString,
    ) -> Self {
        Self::ComponentWithVariant {
            component_id: component_id.to_string(),
            variant_qualifier: variant_qualifier.to_string(),
        }
    }
}

impl<T: Clone + Debug + CustomizableListItem> List<T> {
    /// Creates a new list with the given items.
    pub fn new(items: Vec<T>) -> Self {
        Self { items }
    }
}

impl<T: Clone + Debug + CustomizableListItem> From<Vec<T>> for List<T> {
    fn from(value: Vec<T>) -> Self {
        List::new(value)
    }
}

impl<T: Clone + Debug + CustomizableListItem> List<T> {
    /// Returns a reference to the items in the list.
    pub fn items(&self) -> &Vec<T> {
        &self.items
    }

    /// Returns a mutable reference to the items in the list.
    pub fn items_mut(&mut self) -> &mut Vec<T> {
        &mut self.items
    }
}

/// A customization that defines a list of items to be rendered.
///
/// This customization is generated by the `DefaultListCustomizer` and consumed by the renderer.
/// It contains a list of `ListItem`s that define the nodes to be rendered in the list.
///
/// The items are shared: a customizer that keeps its result for a value that did not change
/// hands the same items out on every frame, and a copy of the customization is a copy of the
/// pointer, however many items and tables there are.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ListCustomization {
    items: std::sync::Arc<Vec<ListItem>>,
}

impl ListCustomization {
    /// Returns a reference to the items in the list customization.
    pub fn items(&self) -> &Vec<ListItem> {
        &self.items
    }

    /// Creates a new list customization with the given items.
    pub fn new(items: Vec<ListItem>) -> Self {
        Self { items: std::sync::Arc::new(items) }
    }

    /// Returns true if `other` shares this customization's items: one is a copy of the other.
    pub fn shares_items_with(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.items, &other.items)
    }

    /// Returns the number of items in the list.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Returns true if the list is empty.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

/// An item in a `ListCustomization`.
///
/// This struct defines a single item in a list. It contains the `node_selector` of the node to be
/// cloned and rendered for this item.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct ListItem {
    /// The stable and unique identifier for this list item.
    unique_id: String,
    /// A string that is unique to the content of this node.
    content_descriptor: String,
    /// Defines the node to clone into this list item.
    node_selector: NodeSelector,
    render_customization: RenderCustomizations,
}

impl ListItem {
    /// Creates a new list item.
    ///
    /// # Arguments
    ///
    /// * `unique_id`: The stable and unique identifier for this list item.
    /// * `content_descriptor`: A string that is unique to the content of this node.
    /// * `node_selector`: The node selector to load into this list item.
    /// * `render_customization`: The customizations to apply to the list item.
    pub fn new(
        unique_id: String,
        content_descriptor: String,
        node_selector: NodeSelector,
        render_customization: RenderCustomizations,
    ) -> Self {
        Self { unique_id, content_descriptor, node_selector, render_customization }
    }

    /// Returns the node selector of the list item.
    pub fn node_selector(&self) -> &NodeSelector {
        &self.node_selector
    }

    /// Returns the render customization of the list item.
    pub fn render_customization(&self) -> &RenderCustomizations {
        &self.render_customization
    }

    /// Returns the unique id of the list item.
    pub fn unique_id(&self) -> &str {
        &self.unique_id
    }

    /// Returns the content descriptor of the list item.
    pub fn content_descriptor(&self) -> &str {
        &self.content_descriptor
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AnimationOverride, AnimationSpec};
    use har_types::resources::ResourceToken;
    use harry_animation::animations::Animations;
    use harry_animation::api::RepeatType;
    use harry_animation::smooth_animation::{Easing, SmoothAnimation};
    use std::time::Duration;

    const KEY: &str = "foo";

    #[test]
    fn no_customizations() {
        let customizations = RenderCustomizations::new();
        let cust = customizations.0.get(KEY);
        assert!(cust.is_none());
    }

    #[test]
    fn display_customization() {
        let mut customizations = RenderCustomizations::new();
        customizations.set_display(KEY, DisplayState::Visible);
        let cust = customizations.0.get(KEY);
        assert_eq!(
            cust.expect("Customization must exist").display.expect("Customization is not set"),
            DisplayState::Visible
        );

        customizations.set_display(KEY, DisplayState::Gone);
        let cust = customizations.0.get(KEY);
        assert_eq!(
            cust.expect("Customization must exist").display.expect("Customization is not set"),
            DisplayState::Gone
        );
    }

    #[test]
    fn visibility_mapping_customization() {
        let mut customizations = RenderCustomizations::new();
        customizations.set_visibility(KEY, true);
        let cust = customizations.0.get(KEY);
        assert_eq!(
            cust.expect("Customization must exist").display.expect("Customization is not set"),
            DisplayState::Visible
        );

        customizations.set_visibility(KEY, false);
        let cust = customizations.0.get(KEY);
        assert_eq!(
            cust.expect("Customization must exist").display.expect("Customization is not set"),
            DisplayState::Invisible
        );
    }

    #[test]
    fn text_customization() {
        let mut customizations = RenderCustomizations::new();
        let text = "text".to_string();
        customizations.set_text_content(KEY, text.clone());
        let cust = customizations.0.get(KEY).cloned();
        assert_eq!(
            cust.expect("Customization must exist").text.expect("Customization is not set"),
            text
        );
    }

    #[test]
    fn variant_customization() {
        let mut customizations = RenderCustomizations::new();
        let variant_name = "variant_override".to_string();
        customizations.set_override(KEY, variant_name.clone());
        let cust = customizations.0.get(KEY).cloned();
        assert_eq!(
            cust.expect("Customization must exist").variant.expect("Customization is not set"),
            variant_name
        );
    }

    #[test]
    fn image_content_customization() {
        let mut customizations = RenderCustomizations::new();
        let image_content =
            ImageContentData { width: 1234, height: 321, id: ResourceToken::new(123, 321) };
        customizations.set_image(KEY, image_content.clone());
        let cust = customizations.0.get(KEY).cloned();
        assert_eq!(
            cust.expect("Customization must exist")
                .image_content
                .expect("Customization is not set"),
            image_content
        );
    }

    #[test]
    fn external_image_customization() {
        let mut customizations = RenderCustomizations::new();
        let tag = "image_tag";
        let image_content = ExternalImageContent::new(tag);
        customizations.set_external_image(KEY, image_content.clone());
        let cust = customizations.0.get(KEY).cloned();
        assert_eq!(
            cust.expect("Customization must exist")
                .external_image_content
                .expect("Customization is not set"),
            image_content
        );
    }

    #[test]
    fn opacity_customization() {
        let mut customizations = RenderCustomizations::new();
        let opacity = 0.67f32;
        customizations.set_opacity(KEY, opacity);
        let cust = customizations.0.get(KEY);
        assert_eq!(
            cust.expect("Customization must exist").opacity.expect("Customization is not set"),
            opacity
        );
    }

    #[test]
    fn meter_value_customization() {
        let mut customizations = RenderCustomizations::new();
        let value = 65.0;
        customizations.set_meter_value(KEY, value);
        let cust = customizations.0.get(KEY);
        assert_eq!(
            cust.expect("Customization must exist").meter_value.expect("Customization is not set"),
            value
        );
    }

    #[test]
    fn node_position_override_customization() {
        let mut customizations = RenderCustomizations::new();
        let position_override = NodePositionOverride::new(Some(10.0), Some(20.0));
        customizations.set_node_position_override(KEY, position_override.clone());
        let cust = customizations.0.get(KEY).cloned();
        assert_eq!(
            cust.expect("Customization must exist")
                .node_position
                .expect("Customization is not set"),
            position_override
        );
    }

    #[test]
    fn multiple_customization() {
        let mut customizations = RenderCustomizations::new();
        // This is a recursive list with some values that expect to override the one already set.
        let multiple = RenderCustomization::Multiple(vec![
            RenderCustomization::Display(DisplayState::Visible),
            RenderCustomization::Opacity(0f32),
            RenderCustomization::Opacity(1f32),
            RenderCustomization::Multiple(vec![RenderCustomization::Display(
                DisplayState::Invisible,
            )]),
        ]);
        customizations.set(KEY, multiple.clone());
        let cust = customizations.0.get(KEY).expect("Customization must exist");
        // last display customization set Invisible
        assert_eq!(cust.display.expect("Customization is not set"), DisplayState::Invisible);
        // last opacity customization set 1f32
        assert_eq!(cust.opacity.expect("Customization is not set"), 1f32);
        // but no text was set
        assert!(cust.text.is_none());
    }

    #[test]
    fn animation_override_customization() {
        let mut customizations = RenderCustomizations::new();
        let animation_override = AnimationOverride::DisableAnimation;
        customizations.set_animation_override(KEY, animation_override.clone());
        let cust = customizations.0.get(KEY).cloned();
        assert_eq!(
            cust.expect("Customization must exist").animation.expect("Customization is not set"),
            animation_override
        );

        let custom_spec = AnimationSpec::new(
            None,
            Animations::Smooth(SmoothAnimation::new(
                Duration::from_millis(500),
                RepeatType::NoRepeat,
                Easing::Linear,
            )),
        );
        let animation_override_custom = AnimationOverride::Custom(custom_spec);
        customizations.set_animation_override(KEY, animation_override_custom.clone());
        let cust2 = customizations.0.get(KEY).cloned();
        assert_eq!(
            cust2.expect("Customization must exist").animation.expect("Customization is not set"),
            animation_override_custom
        );
    }
    #[test]
    fn list_customization() {
        let mut customizations = RenderCustomizations::new();
        let list_items = vec![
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
        let list_customization = ListCustomization::new(list_items);
        customizations.set_list_override(KEY, list_customization.clone());
        let cust = customizations.0.get(KEY).cloned();
        assert_eq!(
            cust.expect("Customization must exist")
                .list_customization
                .expect("Customization is not set"),
            list_customization
        );
    }

    #[test]
    fn a_list_customization_kept_for_the_next_frame_shares_its_items() {
        let kept = ListCustomization::new(vec![ListItem::new(
            "item1".to_string(),
            "item1".to_string(),
            NodeSelector::simple_node("item1"),
            RenderCustomizations::new(),
        )]);
        // What a customizer does that keeps its result: a copy into the frame's table.
        let mut frame = RenderCustomizations::new();
        frame.set(KEY, RenderCustomization::ListCustomization(kept.clone()));
        let in_frame = frame.0.get(KEY).and_then(|c| c.list_customization.as_ref()).unwrap();
        assert!(in_frame.shares_items_with(&kept), "the items are not copied into the frame");
        assert_eq!(in_frame, &kept);
        // The same content made again is equal, and is not the same items.
        let made_again = ListCustomization::new(kept.items().clone());
        assert_eq!(made_again, kept);
        assert!(!made_again.shares_items_with(&kept));
    }
}
