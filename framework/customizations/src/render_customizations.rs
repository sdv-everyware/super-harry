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
    AnimationOverride, Customized, CustomizerOutput, ExternalImageContent, ImageContentData,
};
use har_types::Color;
use std::collections::HashMap;
use std::fmt::{Debug, Formatter};
use std::sync::Arc;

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
    /// A customization which caries RGBA8888 Camera/Video data for display.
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
#[derive(Clone, Default, PartialEq)]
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

impl RenderCustomizationCollection {
    /// Returns true if `self` and `other` hold the same customizations. As `==`, except that
    /// two list customizations that share their items are the same without their items being
    /// compared.
    fn same_as(&self, other: &Self) -> bool {
        // All fields are named: a field that is added does not compile until it is compared
        // here.
        let Self {
            display,
            text,
            variant,
            image_content,
            external_image_content,
            opacity,
            background_clear,
            animation,
            meter_value,
            resize_node,
            interactive,
            node_position,
            list_customization,
            debug_outline,
        } = self;
        let same_list = match (list_customization, &other.list_customization) {
            (Some(list), Some(other_list)) => {
                Arc::ptr_eq(&list.items, &other_list.items) || list == other_list
            }
            (None, None) => true,
            _ => false,
        };
        same_list
            && *display == other.display
            && *text == other.text
            && *variant == other.variant
            && *image_content == other.image_content
            && *external_image_content == other.external_image_content
            && *opacity == other.opacity
            && *background_clear == other.background_clear
            && *animation == other.animation
            && *meter_value == other.meter_value
            && *resize_node == other.resize_node
            && *interactive == other.interactive
            && *node_position == other.node_position
            && *debug_outline == other.debug_outline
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
#[derive(Clone, Debug, PartialEq, Default)]
pub struct NodeSizeOverride {
    width: Option<f32>,
    height: Option<f32>,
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
#[derive(Clone, Debug, PartialEq, Default)]
pub struct NodePositionOverride {
    x: Option<f32>,
    y: Option<f32>,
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
#[derive(Clone, PartialEq, Debug)]
pub struct RenderCustomizations(HashMap<String, RenderCustomizationCollection>);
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

    /// Returns the names of the nodes that `self` and `before` customize differently, in no
    /// particular order: a node that only one of the two customizes, and a node whose
    /// customizations differ in any way (for a list, in its items or in any customization
    /// inside an item). A node that is not returned has the same customizations in both.
    ///
    /// Customizations are compared with `==`: 0.0 and -0.0 are the same, and a NaN differs
    /// from every value, itself included. Two list customizations that share their items, as
    /// a clone does with its original, are the same without their items being compared.
    pub fn changed_since<'a>(&'a self, before: &'a RenderCustomizations) -> Vec<&'a str> {
        let mut changed: Vec<&str> = self
            .0
            .iter()
            .filter(|(keyword, now)| !before.0.get(*keyword).is_some_and(|was| was.same_as(now)))
            .map(|(keyword, _)| keyword.as_str())
            .collect();
        changed.extend(
            before.0.keys().filter(|keyword| !self.0.contains_key(*keyword)).map(String::as_str),
        );
        changed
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
#[derive(Debug, Clone, PartialEq, Default)]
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
/// Cloning a list customization shares its items instead of copying them: a customizer can
/// keep the list it made and return a clone of it for every frame, at no cost per item. The
/// items are freed with the last clone. They cannot be changed after the list customization
/// is created.
#[derive(Clone, PartialEq, Debug)]
pub struct ListCustomization {
    items: Arc<Vec<ListItem>>,
}

impl ListCustomization {
    /// Returns a reference to the items in the list customization.
    pub fn items(&self) -> &Vec<ListItem> {
        &self.items
    }

    /// Creates a new list customization with the given items.
    pub fn new(items: Vec<ListItem>) -> Self {
        Self { items: Arc::new(items) }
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
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ListItem {
    /// The stable and unique identifier for this list item.
    unique_id: String,
    /// A string that is unique to the content of this node.
    content_descriptor: String,
    /// Defines the node to clone into this list item.
    node_selector: NodeSelector,
    /// The customizations to apply to the list item. Shared with the clones of the item and
    /// with the callers of `shared_render_customization`.
    render_customization: Arc<RenderCustomizations>,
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
        Self {
            unique_id,
            content_descriptor,
            node_selector,
            render_customization: Arc::new(render_customization),
        }
    }

    /// Returns the node selector of the list item.
    pub fn node_selector(&self) -> &NodeSelector {
        &self.node_selector
    }

    /// Returns the render customization of the list item.
    pub fn render_customization(&self) -> &RenderCustomizations {
        &self.render_customization
    }

    /// Returns the render customization of the list item as it is shared: a caller that
    /// keeps it for longer than it borrows the item clones the `Arc`, not the customizations.
    pub fn shared_render_customization(&self) -> &Arc<RenderCustomizations> {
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

    /// A list item with one customization: the opacity of its dot.
    fn row(opacity: f32) -> ListItem {
        let mut item = RenderCustomizations::new();
        item.set_opacity("dot", opacity);
        ListItem::new("a".into(), "a".into(), NodeSelector::simple_node("row"), item)
    }

    #[test]
    fn list_customization_clone_shares_items() {
        let list = ListCustomization::new(vec![row(1.0), row(0.5)]);
        let clone = list.clone();
        assert!(std::ptr::eq(clone.items(), list.items()), "no item was copied");
        assert_eq!(clone, list);

        // a list created apart from equal items is equal and shares nothing
        let equal = ListCustomization::new(vec![row(1.0), row(0.5)]);
        assert_eq!(equal, list);
        assert!(!std::ptr::eq(equal.items(), list.items()));
        assert_ne!(ListCustomization::new(vec![row(1.0), row(0.4)]), list);

        // the customizations of a frame take a clone and hand out the shared items
        let mut customizations = RenderCustomizations::new();
        customizations.set_list_override(KEY, list.clone());
        let in_frame = customizations.0.get(KEY).and_then(|c| c.list_customization.as_ref());
        assert!(in_frame.is_some_and(|in_frame| std::ptr::eq(in_frame.items(), list.items())));

        // a clone of an item shares the item's customizations
        let first = &list.items()[0];
        let first_clone = first.clone();
        assert!(Arc::ptr_eq(
            first.shared_render_customization(),
            first_clone.shared_render_customization()
        ));
        assert_eq!(first_clone.render_customization().get("dot").get_opacity(), Some(1.0));
    }

    #[test]
    fn changed_since_names_changed_nodes() {
        fn changed<'a>(
            now: &'a RenderCustomizations,
            before: &'a RenderCustomizations,
        ) -> Vec<&'a str> {
            let mut changed = now.changed_since(before);
            changed.sort_unstable();
            changed
        }
        let frame = |opacity: f32, meter: f32, row_opacity: f32| {
            let mut customizations = RenderCustomizations::new();
            customizations.set_text_content("title", "the same");
            customizations.set_opacity("bar", opacity);
            customizations.set_override("bar", "state=on");
            customizations.set_meter_value("needle", meter);
            customizations
                .set_list_override("list", ListCustomization::new(vec![row(row_opacity)]));
            customizations
        };
        let before = frame(1.0, 10.0, 1.0);

        assert!(changed(&frame(1.0, 10.0, 1.0), &before).is_empty(), "the same customizations");
        // one customization of a node that has two
        assert_eq!(changed(&frame(0.5, 10.0, 1.0), &before), ["bar"]);
        assert_eq!(changed(&frame(0.5, 20.0, 1.0), &before), ["bar", "needle"]);
        // a customization inside a list item changes the list's node, not a node of its own
        assert_eq!(changed(&frame(1.0, 10.0, 0.5), &before), ["list"]);

        // a node that only one of the two customizes, either way
        let mut more = frame(1.0, 10.0, 1.0);
        more.set_visibility("badge", false);
        assert_eq!(changed(&more, &before), ["badge"]);
        assert_eq!(changed(&before, &more), ["badge"]);
        // another kind of customization on a node that had one
        let mut interactive = frame(1.0, 10.0, 1.0);
        interactive.set_interactive("needle", true);
        assert_eq!(changed(&interactive, &before), ["needle"]);

        // every kind of customization is seen, one at a time
        let single = |set: &dyn Fn(&mut RenderCustomizations)| {
            let mut customizations = RenderCustomizations::new();
            set(&mut customizations);
            customizations
        };
        let image =
            |width: u32| ImageContentData { width, height: 10, id: ResourceToken::new(1, 2) };
        let animated = |ms: u64| {
            AnimationOverride::Custom(AnimationSpec::new(
                None,
                Animations::Smooth(SmoothAnimation::new(
                    Duration::from_millis(ms),
                    RepeatType::NoRepeat,
                    Easing::Linear,
                )),
            ))
        };
        let position = |x: f32| NodePositionOverride::new(Some(x), None);
        let size = |width: f32| NodeSizeOverride::new(Some(width), None);
        let colour = |r: f32| Color { r, g: 0.0, b: 0.0, a: 1.0 };
        let kinds: Vec<(RenderCustomizations, RenderCustomizations)> = vec![
            (
                single(&|c| c.set_display(KEY, DisplayState::Visible)),
                single(&|c| c.set_display(KEY, DisplayState::Gone)),
            ),
            (single(&|c| c.set_text_content(KEY, "a")), single(&|c| c.set_text_content(KEY, "b"))),
            (single(&|c| c.set_override(KEY, "a")), single(&|c| c.set_override(KEY, "b"))),
            (single(&|c| c.set_image(KEY, image(1))), single(&|c| c.set_image(KEY, image(2)))),
            (
                single(&|c| c.set_external_image(KEY, ExternalImageContent::new("a"))),
                single(&|c| c.set_external_image(KEY, ExternalImageContent::new("b"))),
            ),
            (single(&|c| c.set_opacity(KEY, 0.1)), single(&|c| c.set_opacity(KEY, 0.2))),
            (
                single(&|c| c.set_background_clear(KEY, true)),
                single(&|c| c.set_background_clear(KEY, false)),
            ),
            (
                single(&|c| c.set_animation_override(KEY, animated(100))),
                single(&|c| c.set_animation_override(KEY, animated(200))),
            ),
            (single(&|c| c.set_meter_value(KEY, 1.0)), single(&|c| c.set_meter_value(KEY, 2.0))),
            (
                single(&|c| c.set_node_size_override(KEY, size(1.0))),
                single(&|c| c.set_node_size_override(KEY, size(2.0))),
            ),
            (single(&|c| c.set_interactive(KEY, true)), single(&|c| c.set_interactive(KEY, false))),
            (
                single(&|c| c.set_node_position_override(KEY, position(1.0))),
                single(&|c| c.set_node_position_override(KEY, position(2.0))),
            ),
            (
                single(&|c| c.set_list_override(KEY, ListCustomization::new(vec![row(1.0)]))),
                single(&|c| c.set_list_override(KEY, ListCustomization::new(vec![]))),
            ),
            (
                single(&|c| c.set_debug_outline(KEY, colour(0.0))),
                single(&|c| c.set_debug_outline(KEY, colour(1.0))),
            ),
        ];
        for (one, other) in &kinds {
            assert_eq!(changed(one, other), [KEY], "{one:?} against {other:?}");
            assert!(changed(one, one).is_empty(), "{one:?} against itself");
        }

        // a list that shares its items with the one before is the same, also when an item
        // holds a NaN, which no comparison of the items finds equal to itself
        let odd = ListCustomization::new(vec![row(f32::NAN)]);
        let shared = single(&|c| c.set_list_override(KEY, odd.clone()));
        assert!(changed(&shared, &single(&|c| c.set_list_override(KEY, odd.clone()))).is_empty());
        let created_apart =
            single(&|c| c.set_list_override(KEY, ListCustomization::new(vec![row(f32::NAN)])));
        assert_eq!(changed(&created_apart, &shared), [KEY]);
    }
}
