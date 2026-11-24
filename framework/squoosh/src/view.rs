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

use crate::drawable::bounds::Rect;
use crate::drawable::drawable::Drawable;
use crate::drawable::shape::Shape;
use crate::drawable::style::Style;
use crate::drawable::style_bindings::{BindingTarget, VariableBinding};
use crate::drawable::style_override::StyleOverride;
use crate::drawable::transform::Transform;
use crate::overrides::SquooshComponentInfo;
use crate::transform::DecomposedMatrix2D;
use crate::transitions::{create_transition_animation, FadeInAnimationParams};
use crate::view_params::SquooshViewParams;
use crate::{transitions, SquooshAnimation};
use customizations::{AnimationOverride, AnimationSpec, Customized};
use dc_bundle::variable::variable_value::Value;
use dc_bundle::variable::VariableValue;
use harry_animation::api::{Animator, UpdateRequest};
use std::collections::HashMap;
use std::slice::IterMut;
use std::sync::Arc;
use std::time::Instant;

/// The next drawn version (`SquooshView::drawn_version`): a new tree starts with new numbers
/// too, so a view with the same unique id in a rebuilt tree is never taken for the old one.
fn next_drawn_version() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// Builder pattern implementation for SquooshView.
///
/// Allows explicit construction of SquooshViews without a gigantic new() ctor.
pub struct SquooshViewBuilder {
    /// The name of the node, typically from the design file.
    node_name: String,
    /// A unique identifier for this view instance.
    unique_id: u32,
    /// An optional variant name, used for state-based styling or behavior.
    variant: Option<String>,
    /// The drawable content of this view (e.g., shape, text).
    drawable: Drawable,
    /// The visual style applied to this view.
    style: Style,
    /// Child views nested within this view.
    children: Vec<SquooshView>,
    /// Default animation specifications for transitions.
    default_animation_spec: Option<AnimationSpec>,
    /// Layout parameters defining size, position, and other layout properties.
    layout_params: SquooshViewParams,
    /// Contains list metadata if the current node is a list.
    list_data: ListViewData,
    /// Bindings that link style properties to variables.
    variable_bindings: Vec<VariableBinding>,
    /// Explicit variable modes for this view (CollectionID -> ModeID).
    explicit_variable_modes: HashMap<String, String>,
    /// Component information if this view is a component instance.
    component_info: Option<SquooshComponentInfo>,
}

/// Data related to a list view.
///
/// This enum is used to store data related to a list view. It can be either `None` if the view
/// is not a list view, or `ListView` if it is.
#[derive(Debug, Clone, Eq, PartialEq)]
pub enum ListViewData {
    /// Not a list.
    None,
    /// The node is a list.
    ListView {
        /// A hash of the content of the list.
        content_hash: String,
    },
}

impl Default for SquooshViewBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl SquooshViewBuilder {
    /// Creates a new `SquooshViewBuilder` with default values.
    pub fn new() -> Self {
        SquooshViewBuilder {
            node_name: "".to_string(),
            unique_id: 0,
            variant: None,
            drawable: Drawable::Nothing,
            style: Style::default(),
            children: Vec::with_capacity(0),
            default_animation_spec: None,
            layout_params: SquooshViewParams::empty(),
            list_data: ListViewData::None,
            variable_bindings: Vec::new(),
            explicit_variable_modes: HashMap::new(),
            component_info: None,
        }
    }

    /// Sets the node name for the `SquooshView`.
    pub fn node_name(mut self, name: String) -> Self {
        self.node_name = name;
        self
    }

    /// Sets the unique ID for the `SquooshView`.
    pub fn unique_id(mut self, unique_id: u32) -> Self {
        self.unique_id = unique_id;
        self
    }

    /// Sets the optional variant name for the `SquooshView`.
    pub fn variant(mut self, variant: Option<String>) -> Self {
        self.variant = variant;
        self
    }

    /// Sets the drawable content for the `SquooshView`.
    pub fn drawable(mut self, drawable: Drawable) -> Self {
        self.drawable = drawable;
        self
    }

    /// Sets the style for the `SquooshView`.
    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    /// Sets the children for the `SquooshView`.
    pub fn children(mut self, children: Vec<SquooshView>) -> Self {
        self.children = children;
        self
    }

    /// Sets the default animation specification for the `SquooshView`.
    pub fn default_animation_spec(mut self, spec: Option<AnimationSpec>) -> Self {
        self.default_animation_spec = spec;
        self
    }

    /// Sets the layout parameters for the `SquooshView`.
    pub fn layout_params(mut self, params: SquooshViewParams) -> Self {
        self.layout_params = params;
        self
    }

    /// Sets the list view data for the `SquooshView`.
    pub fn list_view_data(mut self, list_data: ListViewData) -> Self {
        self.list_data = list_data;
        self
    }

    /// Sets the variable bindings for the `SquooshView`.
    pub fn variable_bindings(mut self, bindings: Vec<VariableBinding>) -> Self {
        self.variable_bindings = bindings;
        self
    }

    /// Sets the explicit variable modes for the `SquooshView`.
    pub fn explicit_variable_modes(mut self, modes: HashMap<String, String>) -> Self {
        self.explicit_variable_modes = modes;
        self
    }

    /// Sets the component info for the `SquooshView`.
    pub fn component_info(mut self, component_info: Option<SquooshComponentInfo>) -> Self {
        self.component_info = component_info;
        self
    }

    /// Builds the `SquooshView` with the configured properties.
    pub fn build(self) -> SquooshView {
        SquooshView {
            node_name: self.node_name,
            unique_id: self.unique_id,
            variant: self.variant,
            drawable: self.drawable,
            style: self.style,
            children: self.children,
            default_animation_spec: self.default_animation_spec,
            layout_params: self.layout_params,
            running_animation: None,
            should_animate_children: false,
            drawn_style: None,
            drawn_version: next_drawn_version(),
            applied: None,
            #[cfg(test)]
            applied_in_full: 0,
            update_request: UpdateRequest::None,
            list_data: self.list_data,
            variable_bindings: self.variable_bindings,
            explicit_variable_modes: self.explicit_variable_modes,
            component_info: self.component_info,
        }
    }
}

/// What `SquooshView::apply_customization` makes a view's drawn state from, besides the view's
/// resolved style, the shape of its drawable and a running animation: the opacity its
/// customization gives it, its parent's opacity and its layout bounds. Held bit by bit: 0.0
/// and -0.0 are two values here, as they are in the drawn state that is made from them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AppliedInputs {
    customized_opacity: Option<u32>,
    parent_opacity: u32,
    layout_bounds: [u32; 4],
}

impl AppliedInputs {
    fn new(customized_opacity: Option<f32>, parent_opacity: f32, layout_bounds: &Rect) -> Self {
        Self {
            customized_opacity: customized_opacity.map(f32::to_bits),
            parent_opacity: parent_opacity.to_bits(),
            layout_bounds: [
                layout_bounds.x.to_bits(),
                layout_bounds.y.to_bits(),
                layout_bounds.width.to_bits(),
                layout_bounds.height.to_bits(),
            ],
        }
    }
}

/// Node in a tree that represents the design that is being rendered.
///
/// Contains visual elements (Drawable and Style) that can be rendered, as well
/// as parameters that control what can be animated and how they are animated.
#[derive(Debug, Clone)]
pub struct SquooshView {
    /// The name of the node, typically from the design file.
    node_name: String,
    /// A unique identifier for this view instance.
    unique_id: u32,
    /// An optional variant name, used for state-based styling or behavior.
    variant: Option<String>,
    /// The drawable content of this view (e.g., shape, text).
    drawable: Drawable,
    /// The visual style applied to this view.
    style: Style,
    /// Child views nested within this view.
    children: Vec<SquooshView>,
    /// Default animation specifications for transitions.
    default_animation_spec: Option<AnimationSpec>,
    /// Layout parameters defining size, position, and other layout properties.
    layout_params: SquooshViewParams,
    /// Currently running animation for this view, if any.
    running_animation: Option<SquooshAnimation>,
    /// Flag indicating whether children of this view should also be animated.
    should_animate_children: bool,
    /// The next update request time for animations in this view or its children.
    update_request: UpdateRequest,
    /// The style the view is drawn with this frame: `style` (the resolved design) with the
    /// customizations and the running animation applied (`apply_customization`). `style`
    /// itself is never written by a frame, so the same tree serves frame after frame.
    drawn_style: Option<Arc<Style>>,
    /// A number that changes whenever what the view draws changes: its drawn style, its
    /// text or its layout bounds. Unique across every view and tree (a global counter), so a
    /// picture hashed from (unique id, drawn version) of its views names one drawing exactly.
    drawn_version: u64,
    /// The inputs the drawn state was last made from (`apply_customization`), when making it
    /// again from the same inputs would change nothing. None when an animation was part of
    /// it, when it holds a NaN, and after anything else wrote the style, the shape of the
    /// drawable or the drawn state: every method that writes one of them clears it. A new
    /// text (`set_text`) leaves it, the drawn state does not depend on the text.
    applied: Option<AppliedInputs>,
    /// For tests: how many times `apply_customization` made the drawn state of this view. A
    /// call that returns because the inputs are those of the last call does not count.
    #[cfg(test)]
    applied_in_full: u32,
    list_data: ListViewData,
    /// Bindings that link style properties to variables.
    variable_bindings: Vec<VariableBinding>,
    /// Explicit variable modes for this view (CollectionID -> ModeID).
    explicit_variable_modes: HashMap<String, String>,
    /// Component information if this view is a component instance.
    component_info: Option<SquooshComponentInfo>,
}

impl SquooshView {
    /// Creates an empty SquooshView, with its opacity set to fully opaque.
    ///
    /// This is often used as a "default" basis for animation and rendering.
    pub fn empty_opaque(node_name: String, unique_id: u32, variant: Option<String>) -> Self {
        Self {
            node_name,
            unique_id,
            variant,
            drawable: Drawable::Nothing,
            style: Style::default(),
            children: Vec::with_capacity(0),
            default_animation_spec: None,
            layout_params: SquooshViewParams {
                bounds: None,
                view_size: None,
                transform: None,
                opacity: Some(1.0),
                backgrounds: None,
                stroke: None,
                container_shape: None,
            },
            running_animation: None,
            should_animate_children: false,
            drawn_style: None,
            drawn_version: next_drawn_version(),
            applied: None,
            #[cfg(test)]
            applied_in_full: 0,
            update_request: UpdateRequest::None,
            list_data: ListViewData::None,
            variable_bindings: Vec::new(),
            explicit_variable_modes: HashMap::new(),
            component_info: None,
        }
    }

    /// Creates an empty SquooshView, with its opacity set to fully transparent.
    pub fn empty_invisible(node_name: String, unique_id: u32, variant: Option<String>) -> Self {
        Self {
            node_name,
            unique_id,
            variant,
            drawable: Drawable::Nothing,
            style: Style::default(),
            children: Vec::with_capacity(0),
            default_animation_spec: None,
            layout_params: SquooshViewParams {
                bounds: None,
                view_size: None,
                transform: None,
                opacity: Some(0.0),
                backgrounds: None,
                stroke: None,
                container_shape: None,
            },
            running_animation: None,
            should_animate_children: false,
            drawn_style: None,
            drawn_version: next_drawn_version(),
            applied: None,
            #[cfg(test)]
            applied_in_full: 0,
            update_request: UpdateRequest::None,
            list_data: ListViewData::None,
            variable_bindings: Vec::new(),
            explicit_variable_modes: HashMap::new(),
            component_info: None,
        }
    }

    /// Selects and return the child sub-tree by node name.
    pub fn enter_child(&mut self, child_node_name: &String) -> Option<&mut SquooshView> {
        self.children_mut().find(|item| &item.node_name == child_node_name)
    }

    /// Apply bindings for this view only (non-recursive).
    ///
    /// The `resolver` closure is responsible for looking up the `VariableValue`
    /// given a variable ID.
    pub fn apply_variable_bindings<F>(&mut self, resolver: &F)
    where
        F: Fn(&str) -> Option<VariableValue>,
    {
        // The bindings write the style and the shape that the drawn state is made from.
        self.applied = None;
        for binding in &self.variable_bindings {
            if let Some(value) = resolver(&binding.var_id) {
                match binding.target_field {
                    BindingTarget::CornerRadius(index) => {
                        if let Drawable::Shape { shape } = &mut self.drawable {
                            match shape {
                                Shape::RoundRect { corner_radii, .. } => {
                                    if let Some(Value::Number(n)) = &value.Value {
                                        if index < 4 {
                                            corner_radii[index] = *n;
                                        }
                                    }
                                }
                                Shape::VectorRect { corner_radii, .. } => {
                                    if let Some(Value::Number(n)) = &value.Value {
                                        if index < 4 {
                                            corner_radii[index] = *n;
                                        }
                                    }
                                }
                                Shape::Arc { corner_radius, .. } => {
                                    if index == 0 {
                                        if let Some(Value::Number(n)) = &value.Value {
                                            *corner_radius = *n;
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    _ => self.style.apply_binding(binding.target_field, &value),
                }
            }
        }
    }

    /// Returns the explicit variable modes for this view.
    pub fn explicit_variable_modes(&self) -> &HashMap<String, String> {
        &self.explicit_variable_modes
    }

    /// Returns the component information for this view, if available.
    pub fn component_info(&self) -> Option<&SquooshComponentInfo> {
        self.component_info.as_ref()
    }

    /// Detects changes in the view structure, starts animations to render detected changes, and
    /// updates ongoing animations.
    ///
    /// Animations are started when a named node switches from one variant to another.  The node's
    /// immediate children are also animated in this case.
    ///
    /// Parameters
    /// - `previous_view`: The Squoosh View tree from the previous frame. This tree is expected to
    ///   contain information about the earlier state of this same view. Views are matched by
    ///   name.
    /// - `animate_all_changes`: Set to true to animate all changes regardless if there was a
    ///   variant change. This is used to animate immediate children of a node with a variant
    ///   change.
    /// - `view_customization`: The requested view customizations to consider when applying
    ///   animations.
    /// - `layout_bounds`: Boundaries for this view calculated by the layout pass.
    /// - `effective_override`: Resolves the combined animation override parameters (e.g. initial
    ///   delay) by traversing up the view hierarchy.
    pub fn animate_changes(
        &mut self,
        now: Instant,
        previous_view: &mut Option<&mut SquooshView>,
        animate_all_changes: bool,
        view_customization: Option<&impl Customized>,
        layout_bounds: &Rect,
        effective_override: &Option<AnimationOverride>,
    ) {
        // The tree is reused from frame to frame: what the last frame decided for the children
        // does not carry over.
        self.should_animate_children = false;
        // An animation that ended is not taken into this frame: a view kept from the last
        // frame drops its own, as an ended one is not moved from a previous view below. Kept,
        // its last value would stand in for the layout and the customizations of every later
        // frame. It is brought to `now` first: while its view was not drawn (a hidden subtree
        // is not animated) it kept the time of its last update, and one that ended meanwhile
        // would count as running and end in this frame with the target it had when it started.
        if let Some(animation) = self.running_animation.as_mut() {
            animation.update(now);
        }
        if self.running_animation.as_ref().is_some_and(|animation| !animation.is_animating()) {
            log::trace!("Dropping the ended animation of {}.", &self.node_name);
            self.running_animation = None;
        }
        if let Some(ref mut previous_view) = previous_view {
            // This node has animations running already (a tree built this frame: the
            // animations live in the previous frame's tree).
            // Move the animations from the last frame to the current animations map, so they will
            // be updated. These animations might be overwritten by newer ones.
            if let Some(mut animation) = previous_view.take_running_animation() {
                animation.update(now);
                if animation.is_animating() {
                    log::trace!("Copied over animation for {} to the next frame.", &self.node_name);
                    self.running_animation.replace(animation);
                } else {
                    log::trace!("Not moving ended animation to the next frame: {:?}", animation);
                }
            };

            let is_variant_change = previous_view
                .variant()
                .as_ref()
                .and_then(|previous_variant| {
                    self.variant.as_ref().map(|current| current != previous_variant)
                })
                .unwrap_or(false);

            // Check if the list size or content changed since the last frame.
            let list_changed = previous_view.children.len() != self.children.len()
                || previous_view.list_data != self.list_data;

            if is_variant_change || animate_all_changes || list_changed {
                // Parent opacity will be applied separately (see apply_customizations()), so
                // don't apply it here.
                let target_opacity = view_customization.get_opacity().unwrap_or(self.style.opacity);

                let animation_to_start = self.change_animation(view_customization);

                if let Some(animation_to_start) = animation_to_start {
                    let target_backgrounds = self.style.background.clone();
                    let target_stroke = self.style.stroke.clone();
                    let target_shape = if let Drawable::Shape { shape } = &self.drawable {
                        Some(shape.clone())
                    } else {
                        None
                    };
                    let target_xform: Option<DecomposedMatrix2D> =
                        self.style.transform.as_ref().map(Into::into);
                    let to_layout_params = SquooshViewParams::new(
                        Some(*layout_bounds),
                        // TODO: Use get_view_size and get_view_transform?
                        Some(self.style.node_size),
                        target_xform,
                        Some(target_opacity),
                        Some(target_backgrounds),
                        Some(target_stroke),
                        target_shape,
                    );

                    let from_layout_params =
                        if let Some(interrupt_type) = animation_to_start.interrupt_type.as_ref() {
                            if let Some(animation) = self.running_animation.as_mut() {
                                animation.stop_animation(interrupt_type.clone());
                                animation.get_value()
                            } else {
                                previous_view.layout_params().clone()
                            }
                        } else {
                            previous_view.layout_params().clone()
                        };
                    log::trace!(
                        "Interpolate {:?}@({:?}, {:?}) to {:?}, {:?}. Animation: {:?}",
                        &self.node_name,
                        from_layout_params.bounds(),
                        from_layout_params.view_size(),
                        to_layout_params.bounds(),
                        to_layout_params.view_size(),
                        animation_to_start
                    );

                    let animation = create_transition_animation(
                        now,
                        from_layout_params,
                        to_layout_params,
                        animation_to_start.clone(),
                    );
                    self.running_animation.replace(animation);

                    // If the variant or list data changed, we need to animate children.
                    self.should_animate_children |= is_variant_change | list_changed;
                }
            }
        } else if animate_all_changes {
            // Here a view just appeared since the previous frame. If animations were requested,
            // create a fade in animation.
            log::debug!("Fade-in {:?}@({:?})", &self.node_name, layout_bounds.clone());

            // Figure out what is the target value for the opacity and start the animation.
            let target_opacity = view_customization.get_opacity().unwrap_or(self.style.opacity);

            // No view customization for stroke. We only consider the view's style from figma.
            let target_stroke = &self.style.stroke;
            let target_shape =
                if let Drawable::Shape { shape } = &self.drawable { Some(shape) } else { None };
            let custom_animation = view_customization.get_animation_customization().cloned();
            let target_size = &self.style.node_size;
            let target_transform = self.style.transform.as_ref().map(Into::into);

            let animation_to_start = get_animation_spec(
                effective_override.clone().or_else(|| custom_animation.clone()),
                &self.default_animation_spec,
            );

            if let Some(animation_spec) = animation_to_start {
                // Create the fade-in animation.
                let backgrounds = &self.style.background;
                let animation = transitions::create_fade_in_animation(FadeInAnimationParams {
                    now,
                    animation_spec,
                    target_opacity,
                    target_background: Some(backgrounds),
                    target_stroke: Some(target_stroke),
                    target_shape,
                    target_size: Some(target_size),
                    target_transform: target_transform.as_ref(),
                });
                self.running_animation.replace(animation);
            }
        }

        self.update_animations(now);
    }

    /// Adjusts animated parameters according to ongoing animations and any assigned
    /// customizations and applies them to the view's style.
    ///
    /// Parameters
    /// - `view_customization`: The customization object that belongs to the current view. Variant
    ///   replacements are already applied (view param), but other customizations can be applied
    ///   here.
    /// - `parent_opacity`: The opacity of the container.
    /// - `original_view_transform`: The transformation object of the view of the node in the
    ///   design that was replaced. None if it wasn't replaced and in that case, the view's
    ///   parameters to be used.
    ///
    /// A call with the opacities and the bounds of the last call does nothing when no
    /// animation runs and nothing wrote the view since: the drawn state is the one it has.
    pub fn apply_customization(
        &mut self,
        view_customization: Option<&impl Customized>,
        parent_opacity: f32,
        layout_bounds: &Rect,
    ) {
        // Without an animation the drawn state follows from the resolved style, the shape of
        // the drawable and the three inputs below. With the inputs of the last call and
        // nothing written to the view since, the rest of this function would compute the
        // state the view already has: return before the style is copied.
        let inputs =
            AppliedInputs::new(view_customization.get_opacity(), parent_opacity, layout_bounds);
        if self.running_animation.is_none() && self.applied == Some(inputs) {
            return;
        }
        #[cfg(test)]
        {
            self.applied_in_full += 1;
        }

        // Fetch the current animated parameters.
        let output_layout_params = self.animation_layout_params();

        // Create a new Style object to store the results of animation and
        // customization.
        let mut customized_style = self.style.clone();

        // TODO(b/418246702): layout_bounds may contain the results of a resize of this node or
        // a parent container. view_customization can tell if the current node was resized.
        // At that point, the existing layout_params.bounds() is obsolete and we need to use the new bounds.

        // Update the node's bounds to include the animated value or default
        // to the provided bounds if none.
        let bounds_override = output_layout_params
            .as_ref()
            .and_then(|it| it.bounds().cloned())
            .unwrap_or(*layout_bounds);

        // Apply customized opacity or animated opacity settings, taking the
        // parent node's opacity into account.
        let override_opacity = output_layout_params
            .as_ref()
            .and_then(|p| p.opacity().cloned())
            .or_else(|| view_customization.get_opacity());
        let final_opacity = override_opacity.unwrap_or(customized_style.opacity) * parent_opacity;
        customized_style.opacity = final_opacity;

        // Apply animated background settings.
        let out_background = output_layout_params
            .as_ref()
            .and_then(|p| p.backgrounds().cloned())
            .unwrap_or(customized_style.background.clone());
        customized_style.background = out_background.clone();

        // Apply animated stroke settings.
        let out_stroke = output_layout_params
            .as_ref()
            .and_then(|p| p.stroke().cloned())
            .unwrap_or(customized_style.stroke.clone());
        customized_style.stroke = out_stroke.clone();

        // Apply animated node size.
        let out_size = output_layout_params
            .as_ref()
            .and_then(|p| p.view_size().cloned())
            .unwrap_or(customized_style.node_size);
        customized_style.node_size = out_size;

        let transform_without_scale: Transform = output_layout_params
            .as_ref()
            .and_then(|p| p.transform())
            .unwrap_or(&DecomposedMatrix2D::from(
                customized_style.transform.unwrap_or(Transform::identity()),
            ))
            .into();

        // Node transform has scaling applied for nodes wherever possible.
        // These nodes cannot change bounds. The result is saved on the "output style", which
        // should be used for rendering the node.
        let node_transform = {
            // All nodes might move, but some node types/shapes scale differently from others.
            // `TransformationType::ChangeBounds` is the preferred transformation type whenever it
            // is possible. In cases where changing bounds will not resize the view (e.g. bitmap,
            // complex vectors), we fall back to scaling.
            let resize = match &self.drawable {
                Drawable::Shape { shape, .. } => match &shape {
                    // Only Rect and RoundedRect can be a container background. Vector paths are
                    // just shapes without children.
                    Shape::Rect { .. } | Shape::RoundRect { .. } => {
                        crate::transform::Resize::ChangeBounds
                    }
                    _ => {
                        // Division by zero produces NaN, breaking calculations later.
                        let scale_x = if self.style.node_size.width == 0f32 {
                            // lines or items with zero width cannot be scaled meaningfully.
                            1.0
                        } else {
                            out_size.width / self.style.node_size.width
                        };
                        let scale_y = if self.style.node_size.height == 0f32 {
                            // lines or items with zero height cannot be scaled meaningfully.
                            1.0
                        } else {
                            out_size.height / self.style.node_size.height
                        };
                        crate::transform::Resize::Scale { scale_x, scale_y }
                    }
                },
                // Not scaling text because it looks bad. Change bounds instead
                // and layout text again when needed.
                Drawable::Text { .. } | Drawable::StyledText { .. } | Drawable::Nothing => {
                    crate::transform::Resize::ChangeBounds
                }
            };

            // Return a transformation.
            match resize {
                crate::transform::Resize::ChangeBounds => transform_without_scale.clone(),
                crate::transform::Resize::Scale { scale_x, scale_y } => {
                    // pre-scale the transformation to make it match in size.
                    Transform::make_scale(scale_x, scale_y, 1.0) * transform_without_scale.clone()
                }
            }
        };
        customized_style.transform = Some(node_transform.clone());

        // Apply animated shape parameters.
        let out_shape = output_layout_params
            .as_ref()
            .and_then(|p| p.container_shape().cloned())
            .or_else(|| {
                if let Drawable::Shape { shape } = &self.drawable {
                    Some(shape.clone())
                } else {
                    None
                }
            });

        // Constructing the output view params.
        let view_params = SquooshViewParams::new(
            Some(bounds_override),
            Some(out_size),
            Some(transform_without_scale.into()),
            Some(final_opacity),
            Some(out_background),
            Some(out_stroke),
            out_shape,
        );

        // Update the view's animated parameters. Bounds that moved (an animation, a new
        // layout) change what the view draws, also when its style stays the same.
        let moved = self.layout_params.bounds() != view_params.bounds();
        self.layout_params = view_params;
        if moved {
            self.bump_drawn_version();
        }

        // Bounds or a style with a NaN in them are equal to nothing, themselves included:
        // made again from the same, they count as changed again.
        let equal_to_itself =
            is_equal_to_itself(&bounds_override) && is_equal_to_itself(&customized_style);

        // The style to draw this frame; the resolved `style` stays as it is. Shared: the
        // display list entries of the view carry it without a copy.
        if self.drawn_style.as_deref() != Some(&customized_style) {
            self.drawn_style = Some(Arc::new(customized_style));
            self.bump_drawn_version();
        }

        // The same three again give this state again, and the view keeps it, unless an
        // animation is part of it (its value changes from frame to frame) or the state is
        // not equal to itself (it then gets a new drawn version every time it is made).
        self.applied = (self.running_animation.is_none() && equal_to_itself).then_some(inputs);
    }

    /// The drawn style to share (`drawn_style()`), a copy of the resolved style before any frame.
    pub fn drawn_style_shared(&self) -> Arc<Style> {
        self.drawn_style.clone().unwrap_or_else(|| Arc::new(self.style.clone()))
    }

    /// See `drawn_version`.
    pub fn drawn_version(&self) -> u64 {
        self.drawn_version
    }

    fn bump_drawn_version(&mut self) {
        self.drawn_version = next_drawn_version();
    }

    /// Gives the view the drawn state of a view of a new tree: the initial parameters
    /// (`SquooshViewParams::initial`), no animation, no drawn style, a new drawn version. A tree
    /// updated in place gives it to the views a tree built again would build anew; the layout's
    /// bounds follow (as on a new tree), the resolved style and the children stay.
    pub fn reset_drawn_state(&mut self) {
        self.layout_params = SquooshViewParams::initial(&self.style, &self.drawable);
        self.running_animation = None;
        self.should_animate_children = false;
        self.update_request = UpdateRequest::None;
        self.drawn_style = None;
        self.applied = None;
        self.bump_drawn_version();
    }

    /// `reset_drawn_state` for the view and every view of its subtree.
    pub fn reset_drawn_state_recursive(&mut self) {
        self.reset_drawn_state();
        for child in self.children.iter_mut() {
            child.reset_drawn_state_recursive();
        }
    }

    /// The style the view is drawn with: the resolved style with the customizations and the
    /// animation of the last `apply_customization`, the resolved style before any.
    pub fn drawn_style(&self) -> &Style {
        self.drawn_style.as_deref().unwrap_or(&self.style)
    }

    /// Takes `descendants`, the earliest update request below this view, into this view's own
    /// (its animation's) when it is earlier, and returns the earliest of the subtree. The
    /// animation pass calls it on its way up, so no separate walk collects the requests.
    pub fn merge_update_request(&mut self, descendants: UpdateRequest) -> UpdateRequest {
        if descendants < self.update_request {
            self.update_request = descendants;
        }
        self.update_request
    }

    /// Recursively updates this view's animation update request from its children.
    ///
    /// The earliest update request in the tree will bubble up to this node.
    pub fn refresh_update_request(&mut self) -> UpdateRequest {
        let mut request = UpdateRequest::None;

        // Check each child's subtree to see if there's an earlier update scheduled.
        for child in self.children.iter_mut() {
            let child_request = child.refresh_update_request();

            if child_request < request {
                request = child_request;
            }
        }

        // Store the earlier of this node's update request and the earliest we found
        // among our descendants.
        if request < self.update_request {
            self.update_request = request;
        }

        self.update_request
    }

    fn update_animations(&mut self, now: Instant) {
        let mut next_animation_update = UpdateRequest::None;
        // Check if we have animations running and update them. Keep track of the update request.
        if let Some(animation) = self.running_animation.as_mut() {
            animation.update(now).on_complete(|| {
                log::trace!(
                    "Animation for {} completed. Data: {:?}",
                    &self.node_name,
                    animation.get_value()
                );
            });
            let update_request = animation.get_update_request();
            // Keep track of the soonest update request from all views.
            if update_request < next_animation_update {
                next_animation_update = update_request;
            }
        }
        self.update_request = next_animation_update;
    }

    /// Returns the node id (name) of the current view.
    pub fn node_name(&self) -> &str {
        &self.node_name
    }

    /// Returns the unique id (name) for the current view.
    pub fn unique_id(&self) -> u32 {
        self.unique_id
    }

    /// Returns the children of this view, if any.
    pub fn children(&self) -> &Vec<SquooshView> {
        &self.children
    }

    /// Returns the children of this view, if any.
    pub fn children_mut(&mut self) -> IterMut<'_, SquooshView> {
        self.children.iter_mut()
    }

    /// Returns the known layout params that are managed by Squoosh.
    pub fn layout_params(&self) -> &SquooshViewParams {
        &self.layout_params
    }

    /// Sets the layout bounds for this view.
    pub fn set_layout_bounds(&mut self, bounds: Rect) {
        if self.layout_params.bounds != Some(bounds) {
            self.layout_params.bounds = Some(bounds);
            self.applied = None;
            self.bump_drawn_version();
        }
    }

    /// Removes the currently running animation from this view (if any).
    ///
    /// Used in the process of updating the animation on a new view state.
    fn take_running_animation(&mut self) -> Option<SquooshAnimation> {
        self.running_animation.take()
    }

    /// Returns the soonest animation update request that was registered so far.
    pub fn update_request(&self) -> &UpdateRequest {
        &self.update_request
    }

    /// Returns the current variant for this view, if any.
    pub fn variant(&self) -> &Option<String> {
        &self.variant
    }

    /// Returns the current Style for this view.
    pub fn style(&self) -> &Style {
        &self.style
    }

    /// Returns a mutable reference to the view's [Style].
    ///
    /// This is intended for use by the rendering engine to apply low-level
    /// overrides. Modifying style directly can have unintended side effects
    /// on layout and rendering behavior.
    pub fn style_mut(&mut self) -> &mut Style {
        // Whatever the caller writes, the drawn state is made from it again.
        self.applied = None;
        &mut self.style
    }

    /// Returns the current drawable for this view.
    pub fn drawable(&self) -> &Drawable {
        &self.drawable
    }

    fn animation_layout_params(&self) -> Option<SquooshViewParams> {
        self.running_animation.as_ref().map(|animation| animation.get_value())
    }

    /// Tells if the current view should animate its children.
    /// This is used to animate children of a node that just had a variant change.
    pub fn should_animate_children(&self) -> bool {
        self.should_animate_children
    }

    /// Whether a change of this view's variant or of its list items starts an animation of
    /// the view and of its children in `animate_changes`: the view has an animation spec,
    /// from its customization or by default.
    pub fn animates_changes(&self, view_customization: Option<&impl Customized>) -> bool {
        self.change_animation(view_customization).is_some()
    }

    /// The animation `animate_changes` starts when this view's variant or list items change.
    fn change_animation(
        &self,
        view_customization: Option<&impl Customized>,
    ) -> Option<AnimationSpec> {
        get_animation_spec(
            view_customization.get_animation_customization().cloned(),
            &self.default_animation_spec,
        )
    }

    /// Sets the text content of the view if it is a text drawable.
    pub fn set_text(&mut self, text: String) {
        if let Drawable::Text { content, .. } = &mut self.drawable {
            if *content != text {
                // The drawn state is not made from the text: what the view was applied with
                // stays.
                *content = text;
                self.bump_drawn_version();
            }
        }
    }

    /// Returns the text content of the view if it is a text drawable.
    pub fn text(&self) -> Option<&String> {
        if let Drawable::Text { content, .. } = &self.drawable {
            Some(content)
        } else {
            None
        }
    }

    /// Takes ownership of the children vector, replacing it with an empty one.
    pub fn take_children(&mut self) -> Vec<SquooshView> {
        std::mem::take(&mut self.children)
    }

    /// Replaces the current children vector with the provided one.
    pub fn set_children(&mut self, children: Vec<SquooshView>) {
        self.children = children;
    }

    /// Applies a style override to the view's current style.

    pub fn apply_style_override(&mut self, style_override: StyleOverride) {
        self.applied = None;
        if let Some(layout_override) = style_override.layout {
            if let Some(display) = layout_override.display {
                self.style.layout.display = display;
            }
            if let Some(position_type) = layout_override.position_type {
                self.style.layout.position_type = position_type;
            }
            if let Some(direction) = layout_override.direction {
                self.style.layout.direction = direction;
            }
            if let Some(flex_direction) = layout_override.flex_direction {
                self.style.layout.flex_direction = flex_direction;
            }
            if let Some(flex_wrap) = layout_override.flex_wrap {
                self.style.layout.flex_wrap = flex_wrap;
            }
            if let Some(align_items) = layout_override.align_items {
                self.style.layout.align_items = align_items;
            }
            if let Some(align_self) = layout_override.align_self {
                self.style.layout.align_self = align_self;
            }
            if let Some(align_content) = layout_override.align_content {
                self.style.layout.align_content = align_content;
            }
            if let Some(justify_content) = layout_override.justify_content {
                self.style.layout.justify_content = justify_content;
            }
            if let Some(left) = layout_override.position_left {
                self.style.layout.position.left = left;
            }
            if let Some(right) = layout_override.position_right {
                self.style.layout.position.right = right;
            }
            if let Some(top) = layout_override.position_top {
                self.style.layout.position.top = top;
            }
            if let Some(bottom) = layout_override.position_bottom {
                self.style.layout.position.bottom = bottom;
            }
            if let Some(left) = layout_override.margin_left {
                self.style.layout.margin.left = left;
            }
            if let Some(right) = layout_override.margin_right {
                self.style.layout.margin.right = right;
            }
            if let Some(top) = layout_override.margin_top {
                self.style.layout.margin.top = top;
            }
            if let Some(bottom) = layout_override.margin_bottom {
                self.style.layout.margin.bottom = bottom;
            }
            if let Some(left) = layout_override.padding_left {
                self.style.layout.padding.left = left;
            }
            if let Some(right) = layout_override.padding_right {
                self.style.layout.padding.right = right;
            }
            if let Some(top) = layout_override.padding_top {
                self.style.layout.padding.top = top;
            }
            if let Some(bottom) = layout_override.padding_bottom {
                self.style.layout.padding.bottom = bottom;
            }
            if let Some(left) = layout_override.border_left {
                self.style.layout.border.left = left;
            }
            if let Some(right) = layout_override.border_right {
                self.style.layout.border.right = right;
            }
            if let Some(top) = layout_override.border_top {
                self.style.layout.border.top = top;
            }
            if let Some(bottom) = layout_override.border_bottom {
                self.style.layout.border.bottom = bottom;
            }
            if let Some(flex_grow) = layout_override.flex_grow {
                self.style.layout.flex_grow = flex_grow;
            }
            if let Some(flex_shrink) = layout_override.flex_shrink {
                self.style.layout.flex_shrink = flex_shrink;
            }
            if let Some(flex_basis) = layout_override.flex_basis {
                self.style.layout.flex_basis = flex_basis;
            }
            if let Some(width) = layout_override.width {
                self.style.layout.size.width = width;
            }
            if let Some(height) = layout_override.height {
                self.style.layout.size.height = height;
            }
            if let Some(width) = layout_override.min_width {
                self.style.layout.min_size.width = width;
            }
            if let Some(height) = layout_override.min_height {
                self.style.layout.min_size.height = height;
            }
            if let Some(width) = layout_override.max_width {
                self.style.layout.max_size.width = width;
            }
            if let Some(height) = layout_override.max_height {
                self.style.layout.max_size.height = height;
            }
            if let Some(aspect_ratio) = layout_override.aspect_ratio {
                self.style.layout.aspect_ratio = Some(aspect_ratio);
            }
            if let Some(width) = layout_override.gap_width {
                self.style.layout.gap.width = width;
            }
            if let Some(height) = layout_override.gap_height {
                self.style.layout.gap.height = height;
            }
        }

        if let Some(text_color) = style_override.text_color {
            self.style.text_color = text_color;
        }
        if let Some(font_size) = style_override.font_size {
            self.style.font_size = font_size;
        }
        if let Some(font_family) = style_override.font_family {
            self.style.font_family = Some(font_family);
        }
        if let Some(font_weight) = style_override.font_weight {
            self.style.font_weight = font_weight;
        }
        if let Some(font_style) = style_override.font_style {
            self.style.font_style = font_style;
        }
        if let Some(letter_spacing) = style_override.letter_spacing {
            self.style.letter_spacing = Some(letter_spacing);
        }
        if let Some(background) = style_override.background {
            self.style.background = background;
        }
        if let Some(box_shadow) = style_override.box_shadow {
            self.style.box_shadow = box_shadow;
        }
        if let Some(stroke) = style_override.stroke {
            self.style.stroke = stroke;
        }
        if let Some(opacity) = style_override.opacity {
            self.style.opacity = opacity;
        }
        if let Some(transform) = style_override.transform {
            self.style.transform = Some(transform);
        }
        if let Some(relative_transform) = style_override.relative_transform {
            self.style.relative_transform = Some(relative_transform);
        }
        if let Some(text_align) = style_override.text_align {
            self.style.text_align = text_align;
        }
        if let Some(text_align_vertical) = style_override.text_align_vertical {
            self.style.text_align_vertical = text_align_vertical;
        }
        if let Some(text_decoration) = style_override.text_decoration {
            self.style.text_decoration = text_decoration;
        }
        if let Some(text_overflow) = style_override.text_overflow {
            self.style.text_overflow = text_overflow;
        }
        if let Some(text_shadow) = style_override.text_shadow {
            self.style.text_shadow = Some(text_shadow);
        }
        if let Some(node_size) = style_override.node_size {
            self.style.node_size = node_size;
        }
        if let Some(line_height) = style_override.line_height {
            self.style.line_height = line_height;
        }
        if let Some(line_count) = style_override.line_count {
            self.style.line_count = Some(line_count);
        }
        if let Some(blend_mode) = style_override.blend_mode {
            self.style.blend_mode = blend_mode;
        }
        if let Some(overflow) = style_override.overflow {
            self.style.overflow = overflow;
        }
        if let Some(meter_data) = style_override.meter_data {
            self.style.meter_data = Some(meter_data);
        }
        if let Some(shader) = style_override.shader {
            self.style.shader = Some(shader);
        }
    }

    /// Replaces the content of this view with a clone of the provided variant,
    /// while preserving layout-critical properties (transform, layout style, node size)
    /// and identity (unique_id, node_name) of the original view.
    pub fn swap_with_variant(&mut self, variant: &SquooshView) {
        // 1. Capture properties from self (the "old" view) that must be preserved.
        // We need to preserve the transform because it's relative to the parent,
        // and the variant definition doesn't know about the instance's position.
        let original_transform = self.layout_params.transform.clone();

        // Capture EXTRINSIC layout properties (how the view sits in its parent/container).
        // These are properties that an instance typically overrides or that define its placement.
        //
        // NOTE: We treat SIZE (width/height) as INTRINSIC (Variant-driven).
        // While Figma allows instance overrides for size, we cannot distinguish a manual override
        // from a default value here. To ensure the new variant renders correctly (e.g. adhering to
        // a Fixed size required by the design), we must adopt the variant's size definition.
        let original_layout = &self.style.layout;
        let original_display = original_layout.display;
        let original_position_type = original_layout.position_type;
        let original_position = original_layout.position.clone();
        let original_margin = original_layout.margin.clone();
        let original_flex_grow = original_layout.flex_grow;
        let original_flex_shrink = original_layout.flex_shrink;
        let original_flex_basis = original_layout.flex_basis;
        let original_align_self = original_layout.align_self;

        // We MUST preserve the unique_id and node_name to maintain identity for animations and state.
        let original_id = self.unique_id;
        let original_name = self.node_name.clone();
        let original_component_info = self.component_info.clone();

        // 2. Overwrite *self with the variant.
        // This brings in the variant's intrinsic layout (Padding, AlignItems, Size, etc.)
        *self = variant.clone();

        // 3. Restore the preserved extrinsic properties onto the new variant instance.
        self.layout_params.transform = original_transform;

        // Restore extrinsic layout fields from the original instance.
        self.style.layout.display = original_display;
        self.style.layout.position_type = original_position_type;
        self.style.layout.position = original_position;
        self.style.layout.margin = original_margin;
        self.style.layout.flex_grow = original_flex_grow;
        self.style.layout.flex_shrink = original_flex_shrink;
        self.style.layout.flex_basis = original_flex_basis;
        self.style.layout.align_self = original_align_self;

        // Ensure the struct field reflects the ID and name.
        self.unique_id = original_id;
        self.node_name = original_name;
        self.component_info = original_component_info;
        // Another style, another drawable and other drawn parameters: the drawn state is
        // made again.
        self.applied = None;
    }

    /// Sets the unique ID for this view.
    pub fn set_unique_id(&mut self, id: u32) {
        self.unique_id = id;
    }

    /// Sets the node name for this view.
    pub fn set_node_name(&mut self, name: String) {
        self.node_name = name;
    }
}

/// Whether `value` is equal to itself: false for a value with a NaN in it.
#[allow(clippy::eq_op)]
fn is_equal_to_itself<T: PartialEq>(value: &T) -> bool {
    value == value
}

/// Resolves which `AnimationSpec` to apply by checking for an override before using a default.
///
/// This function establishes a precedence for animation behavior. It first checks the
/// `animation_override`. If present, it will either apply a custom animation or disable it
/// entirely. If no override exists, it falls back to the `default_animation`.
///
/// # Arguments
///
/// * `animation_override`: An optional value to either force a specific animation (`Custom`)
///   or explicitly disable it (`DisableAnimation`).
/// * `default_animation`: The animation to apply if no override is provided.
///
/// # Returns
///
/// An `Option<AnimationSpec>` containing the animation to use. A `None` value signifies
/// that no animation should occur, either because it was disabled or no default was available.
pub fn get_animation_spec(
    animation_override: Option<AnimationOverride>,
    default_animation: &Option<AnimationSpec>,
) -> Option<AnimationSpec> {
    match animation_override {
        Some(AnimationOverride::Custom(spec)) => Some(spec),
        Some(AnimationOverride::DisableAnimation) => None,
        None => {
            // TODO(b/431281126): return a spec from the figma squoosh plugin
            // No animation was specified for this node. Try using the given default.
            default_animation.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawable::shape::Shape;
    use crate::drawable::style_bindings::BindingTarget;
    use customizations::{AnimationOverride, AnimationSpec};
    use dc_bundle::variable::variable_value::Value;
    use dc_bundle::variable::VariableValue;
    use harry_animation::animations::Animations;
    use harry_animation::api::RepeatType;
    use harry_animation::smooth_animation::{Easing, SmoothAnimation};
    use std::time::Duration;

    // Helper to create a dummy AnimationSpec for testing.
    // We assume AnimationSpec has a public field `duration_ms` to make specs unique.
    fn create_custom_spec(duration: u32) -> AnimationSpec {
        AnimationSpec::new(
            None,
            Animations::Smooth(SmoothAnimation::new(
                Duration::from_millis(duration as _),
                RepeatType::NoRepeat,
                Easing::Linear,
            )),
        )
    }

    #[test]
    fn test_apply_variable_bindings_corner_radius() {
        let mut view = SquooshViewBuilder::new()
            .drawable(Drawable::Shape {
                shape: Shape::RoundRect {
                    corner_radii: [0.0, 0.0, 0.0, 0.0],
                    corner_smoothing: 0.0,
                    is_mask: false,
                },
            })
            .variable_bindings(vec![
                VariableBinding {
                    var_id: "radius_top_left".to_string(),
                    target_field: BindingTarget::CornerRadius(0),
                },
                VariableBinding {
                    var_id: "radius_bottom_right".to_string(),
                    target_field: BindingTarget::CornerRadius(2),
                },
            ])
            .build();

        let resolver = |id: &str| -> Option<VariableValue> {
            match id {
                "radius_top_left" => {
                    Some(VariableValue { Value: Some(Value::Number(10.0)), ..Default::default() })
                }
                "radius_bottom_right" => {
                    Some(VariableValue { Value: Some(Value::Number(20.0)), ..Default::default() })
                }
                _ => None,
            }
        };

        view.apply_variable_bindings(&resolver);

        if let Drawable::Shape { shape: Shape::RoundRect { corner_radii, .. } } = view.drawable {
            assert_eq!(corner_radii[0], 10.0); // Top Left
            assert_eq!(corner_radii[1], 0.0); // Top Right (unchanged)
            assert_eq!(corner_radii[2], 20.0); // Bottom Right
            assert_eq!(corner_radii[3], 0.0); // Bottom Left (unchanged)
        } else {
            panic!("Expected RoundRect shape");
        }
    }

    #[test]
    fn test_get_animation_spec_custom_takes_precedence() {
        let custom_spec = create_custom_spec(100);
        let default_spec = create_custom_spec(200);
        let custom_animation = Some(AnimationOverride::Custom(custom_spec.clone()));

        assert_eq!(
            get_animation_spec(custom_animation.clone(), &Some(default_spec.clone())),
            Some(custom_spec.clone()),
            "Custom spec should be used over default spec"
        );
        assert_eq!(
            get_animation_spec(custom_animation, &None),
            Some(custom_spec),
            "Custom spec should be used when no default"
        );
    }

    #[test]
    fn test_get_animation_spec_disabled_takes_precedence() {
        let custom_disabled = Some(AnimationOverride::DisableAnimation);
        let default_spec = create_custom_spec(200);

        assert_eq!(
            get_animation_spec(custom_disabled.clone(), &Some(default_spec)),
            None,
            "A disable animation request should take precedence"
        );
    }

    #[test]
    fn test_get_animation_spec_returns_none() {
        let custom_disabled = Some(AnimationOverride::DisableAnimation);

        assert_eq!(
            get_animation_spec(custom_disabled.clone(), &None),
            None,
            "Should be None when custom and default are disabled"
        );
        assert_eq!(
            get_animation_spec(None, &None),
            None,
            "Should be None when no custom and default is disabled"
        );
    }

    #[test]
    fn test_swap_preserves_variant_intrinsic_layout() {
        use crate::drawable::layout::{AlignItems, Dimension, Layout, LayoutSize, PositionType};

        // Original Instance: Has default layout (AlignItems::FlexStart is default)
        // But crucially, extrinsic props are set:
        let instance_layout = Layout {
            align_items: AlignItems::FlexStart,
            position_type: PositionType::Absolute,
            size: LayoutSize { width: Dimension::Auto, height: Dimension::Auto },
            ..Default::default()
        };

        let mut instance = SquooshViewBuilder::new()
            .node_name("Instance".to_string())
            .style(Style { layout: instance_layout, ..Default::default() })
            .build();

        // Variant: Has specific intrinsic layout (AlignItems::Center)
        // And specific size
        let variant_layout = Layout {
            align_items: AlignItems::Center,
            size: LayoutSize { width: Dimension::Points(100.0), height: Dimension::Points(100.0) },
            position_type: PositionType::Relative,
            ..Default::default()
        };

        let variant = SquooshViewBuilder::new()
            .node_name("Variant".to_string())
            .style(Style { layout: variant_layout, ..Default::default() })
            .build();

        // Swap
        instance.swap_with_variant(&variant);

        // Assertions:
        // 1. Extrinsic should be preserved from Instance
        assert_eq!(
            instance.style.layout.position_type,
            PositionType::Absolute,
            "Should preserve instance position type"
        );

        // 2. Intrinsic should be adopted from Variant
        assert_eq!(
            instance.style.layout.align_items,
            AlignItems::Center,
            "Should adopt variant's align_items"
        );
        assert_eq!(
            instance.style.layout.size.width,
            Dimension::Points(100.0),
            "Should adopt variant's width"
        );
    }

    #[test]
    fn test_swap_with_variant_overflow() {
        use crate::drawable::style::Overflow as StyleOverflow;
        use crate::drawable::style_override::StyleOverride;

        let mut instance = SquooshViewBuilder::new().node_name("Instance".to_string()).build();
        instance.style.overflow = StyleOverflow::Visible;

        let mut variant = SquooshViewBuilder::new().node_name("Variant".to_string()).build();
        variant.style.overflow = StyleOverflow::Hidden;

        // Before swap
        assert_eq!(instance.style.overflow, StyleOverflow::Visible);

        // Perform swap
        instance.swap_with_variant(&variant);

        // After swap, overflow should be Hidden (from variant)
        assert_eq!(instance.style.overflow, StyleOverflow::Hidden);

        // Apply a sparse override (e.g., opacity)
        let style_override = StyleOverride { opacity: Some(0.5), ..Default::default() };
        instance.apply_style_override(style_override);

        // Overflow should STILL be Hidden
        assert_eq!(
            instance.style.overflow,
            StyleOverflow::Hidden,
            "Overflow should be preserved after sparse override"
        );
        assert_eq!(instance.style.opacity, 0.5);
    }

    #[test]
    fn test_reproduce_clipping_bug() {
        use crate::drawable::style::Overflow as StyleOverflow;
        use crate::drawable::style_override::StyleOverride;
        use dc_bundle::node_style::NodeStyle;
        use protobuf::EnumOrUnknown;

        // 1. Create a variant that has clipping enabled (Hidden).
        let mut variant = SquooshViewBuilder::new().build();
        variant.style.overflow = StyleOverflow::Hidden;

        // 2. Create an instance and swap it with the variant.
        let mut instance = SquooshViewBuilder::new().build();
        instance.swap_with_variant(&variant);
        assert_eq!(instance.style.overflow, StyleOverflow::Hidden);

        // 3. Simulate an instance override where overflow is VISIBLE (the Figma default).
        let mut proto = NodeStyle::new();
        proto.overflow = EnumOrUnknown::from_i32(1); // OVERFLOW_VISIBLE

        // 4. Generate the override and apply it.
        // BEFORE FIX: StyleOverride::from would return Some(Visible), overwriting the variant.
        // AFTER FIX: StyleOverride::from returns None, preserving the variant's Hidden setting.
        let ov = StyleOverride::from(&proto);
        instance.apply_style_override(ov);

        assert_eq!(
            instance.style.overflow,
            StyleOverflow::Hidden,
            "Variant's Hidden overflow should not be overwritten by instance's default Visible \
                     override"
        );
    }

    #[test]
    fn test_animates_changes_with_a_spec_only() {
        use customizations::render_customizations::RenderCustomizations;
        let name = "view";
        let plain = SquooshViewBuilder::new().node_name(name.into()).build();
        let with_default = SquooshViewBuilder::new()
            .node_name(name.into())
            .default_animation_spec(Some(create_custom_spec(100)))
            .build();

        let none = RenderCustomizations::new();
        assert!(!plain.animates_changes(none.get(name)), "no spec at all");
        assert!(with_default.animates_changes(none.get(name)), "the default spec");

        let mut custom = RenderCustomizations::new();
        custom.set_animation_override(name, AnimationOverride::Custom(create_custom_spec(50)));
        assert!(plain.animates_changes(custom.get(name)), "the spec of the customization");

        let mut disabled = RenderCustomizations::new();
        disabled.set_animation_override(name, AnimationOverride::DisableAnimation);
        assert!(!with_default.animates_changes(disabled.get(name)), "disabled by customization");
    }

    /// What `apply_customization` leaves of a view for the next frame and the display list.
    fn drawn_state(view: &SquooshView) -> (String, String) {
        (format!("{:?}", view.layout_params()), format!("{:?}", view.drawn_style()))
    }

    /// A frame on a view kept from the last frame, with the opacity `customized` from its
    /// customization. Returns how many times it made the view's drawn state: 1, or 0 when the
    /// view kept the one it had.
    fn frame(
        view: &mut SquooshView,
        now: Instant,
        customized: Option<f32>,
        parent_opacity: f32,
        layout_bounds: &Rect,
    ) -> u32 {
        use customizations::render_customizations::RenderCustomizations;
        let mut customizations = RenderCustomizations::new();
        if let Some(opacity) = customized {
            customizations.set_opacity("view", opacity);
        }
        let customization = customizations.get("view");
        view.animate_changes(now, &mut None, false, customization, layout_bounds, &None);
        let before = view.applied_in_full;
        view.apply_customization(customization, parent_opacity, layout_bounds);
        view.applied_in_full - before
    }

    #[test]
    fn test_a_view_applied_with_the_same_again_keeps_its_drawn_state() {
        let now = Instant::now();
        let at = Rect::new(10.0, 20.0, 100.0, 50.0);
        let mut view = SquooshViewBuilder::new().node_name("view".into()).build();
        assert_eq!(frame(&mut view, now, None, 1.0, &at), 1, "the first frame makes it");
        let (state, version) = (drawn_state(&view), view.drawn_version());
        assert_eq!(frame(&mut view, now, None, 1.0, &at), 0, "the same again: it is kept");
        assert_eq!((drawn_state(&view), view.drawn_version()), (state, version));

        // each of the three it is made from, changed alone
        assert_eq!(frame(&mut view, now, Some(0.5), 1.0, &at), 1, "another opacity of its own");
        assert_eq!(frame(&mut view, now, Some(0.5), 0.5, &at), 1, "another one of its parent");
        let moved = Rect::new(30.0, 20.0, 100.0, 50.0);
        assert_eq!(frame(&mut view, now, Some(0.5), 0.5, &moved), 1, "other layout bounds");
        assert_eq!(frame(&mut view, now, Some(0.5), 0.5, &moved), 0);
        assert_eq!(view.drawn_style().opacity, 0.25);
        assert_eq!(view.layout_params().bounds(), Some(&moved));

        // a drawn state with a NaN in it is equal to nothing: such a view is made again
        // every time and gets a new drawn version every time, as it did before
        assert_eq!(frame(&mut view, now, Some(f32::NAN), 0.5, &moved), 1);
        let version = view.drawn_version();
        assert_eq!(frame(&mut view, now, Some(f32::NAN), 0.5, &moved), 1);
        assert_ne!(view.drawn_version(), version);
        // also when the NaN comes from the style and not from the three
        assert_eq!(frame(&mut view, now, None, 0.5, &moved), 1);
        view.style_mut().opacity = f32::NAN;
        assert_eq!(frame(&mut view, now, None, 0.5, &moved), 1);
        assert_eq!(frame(&mut view, now, None, 0.5, &moved), 1);

        // 0.0 and -0.0 are two values: the view gets the zero of the frame
        let mut view = SquooshViewBuilder::new().node_name("view".into()).build();
        let (plus, minus) = (Rect::new(0.0, 0.0, 10.0, 10.0), Rect::new(-0.0, 0.0, 10.0, 10.0));
        assert_eq!(frame(&mut view, now, None, 1.0, &plus), 1);
        assert_eq!(frame(&mut view, now, None, 1.0, &minus), 1);
        assert!(view.layout_params().bounds().is_some_and(|bounds| bounds.x.is_sign_negative()));

        // the text of a text view is no part of its drawn state
        let mut text = SquooshViewBuilder::new()
            .node_name("view".into())
            .drawable(Drawable::Text { content: "one".to_string(), res_name: None })
            .build();
        assert_eq!(frame(&mut text, now, None, 1.0, &at), 1);
        let state = drawn_state(&text);
        text.set_text("two".to_string());
        assert_eq!(frame(&mut text, now, None, 1.0, &at), 0, "a new text: the state is kept");
        assert_eq!(drawn_state(&text), state);
    }

    #[test]
    fn test_a_view_that_keeps_its_drawn_state_is_drawn_as_one_made_again_every_time() {
        // Two views take the same steps. One forgets before every frame what it was applied
        // with, so its drawn state is made again every time. After every step the other one
        // has the same drawn state, and a new drawn version in the same steps.
        let subject = || {
            SquooshViewBuilder::new()
                .node_name("view".into())
                .drawable(Drawable::Shape { shape: Shape::Rect { is_mask: false } })
                .style(Style { opacity: 1.0, ..Style::default() })
                .variable_bindings(vec![VariableBinding {
                    var_id: "alpha".to_string(),
                    target_field: BindingTarget::Opacity,
                }])
                .build()
        };
        let mut variant = SquooshViewBuilder::new()
            .node_name("variant".into())
            .style(Style { opacity: 0.6, ..Style::default() })
            .build();
        let start = Instant::now();
        let (a, b) = (Rect::new(0.0, 0.0, 10.0, 10.0), Rect::new(5.0, 0.0, 10.0, 10.0));
        // The variant was applied with what the view is applied with after the swap: the view
        // that takes its place must not take what it was applied with.
        assert_eq!(frame(&mut variant, start, None, 0.5, &b), 1);
        let moving = move |view: &mut SquooshView| {
            let params = |x: f32| {
                SquooshViewParams::new(
                    Some(Rect::new(x, 0.0, 10.0, 10.0)),
                    None,
                    None,
                    Some(1.0),
                    None,
                    None,
                    None,
                )
            };
            view.running_animation = Some(create_transition_animation(
                start + Duration::from_millis(300),
                params(0.0),
                params(100.0),
                create_custom_spec(100),
            ));
        };
        type Change = Box<dyn Fn(&mut SquooshView)>;
        /// A step of the table: something is done to the view, then a frame follows.
        struct Step {
            what: &'static str,
            change: Change,
            /// The time of the frame, in ms after the start.
            at_ms: u64,
            /// The opacity of the customization, the parent's opacity and the layout bounds
            /// that the frame applies.
            customized: Option<f32>,
            parent_opacity: f32,
            bounds: Rect,
            /// How many times the frame makes the drawn state of the view that keeps it.
            made: u32,
        }
        fn step(
            what: &'static str,
            change: Change,
            at_ms: u64,
            customized: Option<f32>,
            parent_opacity: f32,
            bounds: Rect,
            made: u32,
        ) -> Step {
            Step { what, change, at_ms, customized, parent_opacity, bounds, made }
        }
        let nothing = || -> Change { Box::new(|_: &mut SquooshView| {}) };
        let steps = vec![
            step("the first frame", nothing(), 0, None, 1.0, a, 1),
            step("the same", nothing(), 16, None, 1.0, a, 0),
            step("an opacity of its own", nothing(), 32, Some(0.5), 1.0, a, 1),
            step("its parent's opacity", nothing(), 48, Some(0.5), 0.5, a, 1),
            step("other bounds", nothing(), 64, Some(0.5), 0.5, b, 1),
            step("the same", nothing(), 80, Some(0.5), 0.5, b, 0),
            step("no opacity of its own", nothing(), 96, None, 0.5, b, 1),
            step(
                "its style written",
                Box::new(|view: &mut SquooshView| view.style_mut().opacity = 0.3),
                112,
                None,
                0.5,
                b,
                1,
            ),
            step("the same", nothing(), 128, None, 0.5, b, 0),
            step(
                "a style override",
                Box::new(|view: &mut SquooshView| {
                    view.apply_style_override(StyleOverride {
                        opacity: Some(0.7),
                        ..Default::default()
                    })
                }),
                144,
                None,
                0.5,
                b,
                1,
            ),
            step("the same", nothing(), 160, None, 0.5, b, 0),
            step(
                "a variable",
                Box::new(|view: &mut SquooshView| {
                    view.apply_variable_bindings(&|_: &str| {
                        Some(VariableValue {
                            Value: Some(Value::Number(0.25)),
                            ..Default::default()
                        })
                    })
                }),
                176,
                None,
                0.5,
                b,
                1,
            ),
            step("the same", nothing(), 192, None, 0.5, b, 0),
            // the layout puts the view elsewhere, and the frame applies the bounds it had
            step(
                "bounds set by a layout",
                Box::new(move |view: &mut SquooshView| view.set_layout_bounds(a)),
                208,
                None,
                0.5,
                b,
                1,
            ),
            step(
                "bounds set to what they are",
                Box::new(move |view: &mut SquooshView| view.set_layout_bounds(b)),
                224,
                None,
                0.5,
                b,
                0,
            ),
            step(
                "its drawn state reset",
                Box::new(|view: &mut SquooshView| view.reset_drawn_state()),
                240,
                None,
                0.5,
                b,
                1,
            ),
            step("the same", nothing(), 256, None, 0.5, b, 0),
            step(
                "another variant",
                Box::new(move |view: &mut SquooshView| view.swap_with_variant(&variant)),
                272,
                None,
                0.5,
                b,
                1,
            ),
            step("the same", nothing(), 288, None, 0.5, b, 0),
            step("an animation starts", Box::new(moving), 300, None, 0.5, b, 1),
            step("half way", nothing(), 350, None, 0.5, b, 1),
            step("after its end: it is dropped", nothing(), 420, None, 0.5, b, 1),
            step("the frame after", nothing(), 436, None, 0.5, b, 0),
            step("the same", nothing(), 452, None, 0.5, b, 0),
        ];

        let (mut kept, mut made_again) = (subject(), subject());
        for Step { what, change, at_ms, customized, parent_opacity, bounds, made } in &steps {
            let now = start + Duration::from_millis(*at_ms);
            let versions = (kept.drawn_version(), made_again.drawn_version());
            change(&mut kept);
            change(&mut made_again);
            made_again.applied = None;
            assert_eq!(
                frame(&mut kept, now, *customized, *parent_opacity, bounds),
                *made,
                "{what} at {at_ms} ms: the drawn state made"
            );
            assert_eq!(frame(&mut made_again, now, *customized, *parent_opacity, bounds), 1);
            assert_eq!(drawn_state(&kept), drawn_state(&made_again), "{what} at {at_ms} ms");
            assert_eq!(
                kept.drawn_version() != versions.0,
                made_again.drawn_version() != versions.1,
                "{what} at {at_ms} ms: a new drawn version"
            );
            assert_eq!(kept.update_request(), made_again.update_request(), "{what} at {at_ms} ms");
        }
    }

    /// A view with a transition of 100 ms that moves it from x = 0 to x = 100.
    fn moving_view(start: Instant) -> SquooshView {
        moving_view_with(start, create_custom_spec(100))
    }

    /// A view that `spec` moves from x = 0 to x = 100.
    fn moving_view_with(start: Instant, spec: AnimationSpec) -> SquooshView {
        let params = |x: f32| {
            SquooshViewParams::new(
                Some(Rect::new(x, 0.0, 10.0, 10.0)),
                None,
                None,
                Some(1.0),
                None,
                None,
                None,
            )
        };
        let mut view = SquooshViewBuilder::new().node_name("moving".into()).build();
        view.running_animation =
            Some(create_transition_animation(start, params(0.0), params(100.0), spec));
        view
    }

    /// A frame on a view kept from the last frame; returns the x it is drawn at.
    fn animate_kept(view: &mut SquooshView, now: Instant, layout_bounds: &Rect) -> f32 {
        use customizations::render_customizations::RenderCustomizationCollection;
        let customization: Option<&RenderCustomizationCollection> = None;
        view.animate_changes(now, &mut None, false, customization, layout_bounds, &None);
        view.apply_customization(customization, 1.0, layout_bounds);
        view.layout_params().bounds().expect("drawn bounds").x
    }

    #[test]
    fn test_kept_view_drops_its_ended_animation() {
        let start = Instant::now();
        let mut view = moving_view(start);
        // the layout puts the view somewhere else than the animation ends
        let layout_bounds = Rect::new(300.0, 0.0, 10.0, 10.0);

        let x = animate_kept(&mut view, start + Duration::from_millis(50), &layout_bounds);
        assert_eq!(x, 50.0, "half way");

        // The animation ended between two frames: its end value would stand in for what
        // changed since it started (here the layout), and no later frame would correct it.
        let x = animate_kept(&mut view, start + Duration::from_millis(200), &layout_bounds);
        assert!(view.running_animation.is_none(), "the ended animation is gone");
        assert_eq!(x, 300.0, "drawn where the layout puts the view");

        let x = animate_kept(&mut view, start + Duration::from_millis(300), &layout_bounds);
        assert_eq!(x, 300.0, "and so is the next frame");
    }

    #[test]
    fn test_an_animation_not_updated_for_a_while_is_judged_at_the_frame_s_time() {
        // A view that was not drawn (a hidden subtree is not animated) kept the time of its
        // animation's last update.
        let start = Instant::now();
        let mut view = moving_view(start);
        let layout_bounds = Rect::new(300.0, 0.0, 10.0, 10.0);
        animate_kept(&mut view, start + Duration::from_millis(10), &layout_bounds);
        let x = animate_kept(&mut view, start + Duration::from_millis(5000), &layout_bounds);
        assert!(view.running_animation.is_none());
        assert_eq!(x, 300.0);
        assert!(matches!(view.update_request(), UpdateRequest::None), "no frame asked for");
    }

    #[test]
    fn test_a_reset_view_has_the_drawn_state_of_a_view_of_a_new_tree() {
        let start = Instant::now();
        let mut view = moving_view(start);
        let layout_bounds = Rect::new(300.0, 0.0, 10.0, 10.0);
        animate_kept(&mut view, start + Duration::from_millis(50), &layout_bounds);
        let drawn = view.drawn_version();

        view.reset_drawn_state_recursive();
        let new = SquooshViewParams::initial(view.style(), view.drawable());
        assert!(view.running_animation.is_none(), "what ran in it is gone");
        assert_eq!(view.layout_params().bounds(), None, "the layout gives the bounds again");
        assert_eq!(view.layout_params().opacity, new.opacity, "opacity 0, as a new view");
        assert_eq!(new.opacity, Some(0.0));
        assert_ne!(view.drawn_version(), drawn, "a picture that holds it is recorded again");
        assert_eq!(*view.update_request(), UpdateRequest::None);
    }

    #[test]
    fn test_kept_view_keeps_an_endless_animation() {
        let start = Instant::now();
        let endless = AnimationSpec::new(
            None,
            Animations::Smooth(SmoothAnimation::new(
                Duration::from_millis(100),
                RepeatType::LoopForever,
                Easing::Linear,
            )),
        );
        let mut view = moving_view_with(start, endless);
        let layout_bounds = Rect::new(300.0, 0.0, 10.0, 10.0);
        for ms in [50, 250, 1050] {
            let x = animate_kept(&mut view, start + Duration::from_millis(ms), &layout_bounds);
            assert!(view.running_animation.is_some(), "{ms} ms: the loop goes on");
            assert!(x <= 100.0, "{ms} ms: drawn by the loop, not at the layout's 300");
        }
    }

    #[test]
    fn test_kept_view_keeps_an_animation_that_did_not_start_yet() {
        let start = Instant::now();
        let delayed = AnimationSpec::new(
            Some(Duration::from_millis(500)),
            Animations::Smooth(SmoothAnimation::new(
                Duration::from_millis(100),
                RepeatType::NoRepeat,
                Easing::Linear,
            )),
        );
        let mut view = moving_view_with(start, delayed);
        let layout_bounds = Rect::new(300.0, 0.0, 10.0, 10.0);

        let x = animate_kept(&mut view, start + Duration::from_millis(200), &layout_bounds);
        assert!(view.running_animation.is_some(), "waiting for its start");
        assert_eq!(x, 0.0, "at its start value");

        let x = animate_kept(&mut view, start + Duration::from_millis(550), &layout_bounds);
        assert_eq!(x, 50.0, "half way, 50 ms after its start");
    }

    #[test]
    fn test_view_of_a_new_tree_does_not_take_an_ended_animation() {
        use customizations::render_customizations::RenderCustomizationCollection;
        let start = Instant::now();
        let mut previous = moving_view(start);
        let layout_bounds = Rect::new(300.0, 0.0, 10.0, 10.0);
        animate_kept(&mut previous, start + Duration::from_millis(200), &layout_bounds);

        // the same frame as the third one above, on a tree built again
        let mut view = SquooshViewBuilder::new().node_name("moving".into()).build();
        let customization: Option<&RenderCustomizationCollection> = None;
        view.animate_changes(
            start + Duration::from_millis(300),
            &mut Some(&mut previous),
            false,
            customization,
            &layout_bounds,
            &None,
        );
        view.apply_customization(customization, 1.0, &layout_bounds);
        assert!(view.running_animation.is_none());
        assert_eq!(view.layout_params().bounds().unwrap().x, 300.0, "as the kept view");
    }
}
