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
use crate::repository::SquooshVariantRepository;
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

/// The next drawn version (`SquooshView::drawn_version`). All views take their numbers from
/// this one counter, so a number names one drawing of one view, also across trees.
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
        let style = Style { opacity: 1.0, ..Style::default() };
        SquooshViewBuilder {
            node_name: "".to_string(),
            unique_id: 0,
            variant: None,
            drawable: Drawable::Nothing,
            style,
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
            drawn_drawable: None,
            drawn_version: next_drawn_version(),
            update_request: UpdateRequest::None,
            list_data: self.list_data,
            variable_bindings: self.variable_bindings,
            explicit_variable_modes: self.explicit_variable_modes,
            component_info: self.component_info,
            display_when_shown: None,
            swapped_from: None,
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
    /// Shared: whoever draws the view takes the style without a copy (`drawn_style_shared`).
    drawn_style: Option<Arc<Style>>,
    /// The drawable the view is drawn with this frame when an animation changes its shape
    /// (`apply_customization`); `drawable` itself is never written by a frame either.
    drawn_drawable: Option<Drawable>,
    /// A number that changes whenever the view may draw something else: when the style or
    /// the drawable it is drawn with changes (`drawn_style`, `drawn_drawable`), and when its
    /// text does. Whoever keeps what it drew for the view can tell by this number alone that
    /// the drawing is still good. The numbers of a tree built again are new, so it never
    /// passes for the tree before it; a copy keeps the number until one of the two changes.
    /// The layout bounds are not covered: layout and animation both write them in a frame.
    drawn_version: u64,
    list_data: ListViewData,
    /// Bindings that link style properties to variables.
    variable_bindings: Vec<VariableBinding>,
    /// Explicit variable modes for this view (CollectionID -> ModeID).
    explicit_variable_modes: HashMap<String, String>,
    /// Component information if this view is a component instance.
    component_info: Option<SquooshComponentInfo>,
    /// The layout display of the design, while a customization has the view gone (`set_gone`).
    display_when_shown: Option<crate::drawable::layout::Display>,
    /// The view of the design that a variant took the place of (`swap_with_variant`), without
    /// its children: what another variant starts from.
    swapped_from: Option<Box<SquooshView>>,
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
            drawn_drawable: None,
            drawn_version: next_drawn_version(),
            display_when_shown: None,
            swapped_from: None,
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
            drawn_drawable: None,
            drawn_version: next_drawn_version(),
            display_when_shown: None,
            swapped_from: None,
            update_request: UpdateRequest::None,
            list_data: ListViewData::None,
            variable_bindings: Vec::new(),
            explicit_variable_modes: HashMap::new(),
            component_info: None,
        }
    }

    /// Returns a mutable reference to a child node by its name, if it exists.
    pub fn enter_child(&mut self, child_node_name: &str) -> Option<&mut SquooshView> {
        if let Some(pos) = self.children_mut().position(|item| item.node_name == child_node_name) {
            return self.children_mut().nth(pos);
        }
        if child_node_name.contains('=') {
            let target_prefix = child_node_name.split('=').next()?;
            if let Some(pos) = self.children_mut().position(|item| {
                item.node_name.contains('=')
                    && item.node_name.split('=').next() == Some(target_prefix)
            }) {
                return self.children_mut().nth(pos);
            }
        }
        None
    }

    /// Apply bindings for this view only (non-recursive).
    ///
    /// The `resolver` closure is responsible for looking up the `VariableValue`
    /// given a variable ID.
    pub fn apply_variable_bindings<F>(&mut self, resolver: &F)
    where
        F: Fn(&str) -> Option<VariableValue>,
    {
        self.resolved_design_written();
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
                                Shape::Arc { corner_radius, .. } if index == 0 => {
                                    if let Some(Value::Number(n)) = &value.Value {
                                        *corner_radius = *n;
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
    /// - `inherited_spec`: The base animation specification inherited from parent views or
    ///   component sets.
    ///
    /// Returns a tuple containing `(Option<AnimationOverride>, Option<AnimationSpec>)`:
    /// - The resolved effective animation override to pass down to child views.
    /// - The resolved base animation specification to pass down to child views.
    #[allow(clippy::too_many_arguments)]
    pub fn animate_changes(
        &mut self,
        now: Instant,
        previous_view: &mut Option<&mut SquooshView>,
        animate_all_changes: bool,
        view_customization: Option<&impl Customized>,
        layout_bounds: &Rect,
        effective_override: &Option<AnimationOverride>,
        inherited_spec: &Option<AnimationSpec>,
    ) -> (Option<AnimationOverride>, Option<AnimationSpec>) {
        let (custom_timeline, figma_spec) =
            extract_animation_data(self.component_info(), inherited_spec, &self.variant);

        let from_variant = previous_view.as_ref().and_then(|v| v.variant().as_ref());
        let to_variant = self.variant.as_ref();

        let final_override = get_animation_spec(
            effective_override.as_ref(),
            figma_spec.as_ref(),
            &self.default_animation_spec,
            &self.node_name,
            custom_timeline.clone(),
            from_variant,
            to_variant,
        );

        // The tree is reused from frame to frame: what the last frame decided for the children
        // does not carry over.
        self.should_animate_children = false;
        // Nor does an animation that has ended: a view kept from the last frame drops its own,
        // as an ended one is not moved from a previous view below. Kept, its last value would
        // stand in for the layout and the customizations of every later frame. It is brought
        // to `now` first: one that ended since its last update would count as running and be
        // drawn once more with the target it had when it started.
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
                // Judged at this frame's time, as the view's own above: in a subtree that
                // was not drawn it was not updated.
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

            let list_changed = previous_view.children.len() != self.children.len()
                || previous_view.list_data != self.list_data;

            if is_variant_change || animate_all_changes || list_changed {
                // Parent opacity will be applied separately (see apply_customizations()), so
                // don't apply it here.
                let target_opacity = view_customization.get_opacity().unwrap_or(self.style.opacity);

                let animation_to_start = final_override.clone();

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

                    let animation = create_transition_animation(
                        now,
                        from_layout_params,
                        to_layout_params,
                        animation_to_start.clone(),
                        self.node_name.clone(),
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
            let target_size = &self.style.node_size;
            let target_transform = self.style.transform.as_ref().map(Into::into);

            let animation_to_start = final_override.clone();

            if let Some(animation_spec) = animation_to_start {
                // Create the fade-in animation.
                let backgrounds = &self.style.background;
                let animation = transitions::create_fade_in_animation(FadeInAnimationParams {
                    now,
                    animation_spec,
                    target_opacity,
                    target_bounds: Some(*layout_bounds),
                    target_background: Some(backgrounds),
                    target_stroke: Some(target_stroke),
                    target_shape,
                    target_size: Some(target_size),
                    target_transform: target_transform.as_ref(),
                    node_name: self.node_name.clone(),
                });
                self.running_animation = Some(animation);

                self.should_animate_children = true;
            }
        }

        self.update_animations(now);

        (effective_override.clone(), final_override)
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
    pub fn apply_customization(
        &mut self,
        view_customization: Option<&impl Customized>,
        parent_opacity: f32,
        layout_bounds: &Rect,
    ) {
        // Fetch the current animated parameters.
        let output_layout_params = self.animation_layout_params();

        // Create a new Style object to store the results of animation and
        // customization.
        let mut customized_style = self.style.clone();

        // TODO(b/418246702): layout_bounds may contain the results of a resize of this node or
        // a parent container. view_customization can tell if the current node was resized.
        // At that point, the existing layout_params.bounds() is obsolete and we need to use
        // the new bounds.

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
            out_shape.clone(),
        );

        // Update the view's animated parameters.
        self.layout_params = view_params;

        // The shape to draw this frame (an animation may change it); the resolved `drawable`
        // stays as it is, like the style.
        let drawn_drawable = match (out_shape, &self.drawable) {
            (Some(shape), Drawable::Shape { .. }) => Some(Drawable::Shape { shape }),
            _ => None,
        };

        // A frame that draws the view as the last one did keeps the drawn version: compared
        // here, where the customizations and the animation have become one style and shape.
        let style_changed = self.drawn_style.as_deref() != Some(&customized_style);
        if style_changed || self.drawn_drawable != drawn_drawable {
            self.drawn_version = next_drawn_version();
        }

        // The style to draw this frame; the resolved `style` stays as it is. A frame that
        // draws the same style keeps the one that is there, and whoever shares it.
        if style_changed {
            self.drawn_style = Some(Arc::new(customized_style));
        }
        self.drawn_drawable = drawn_drawable;
    }

    /// The drawn style to share (`drawn_style`): a display list entry holds it without a
    /// copy. Before any `apply_customization` it is a copy of the resolved style.
    pub fn drawn_style_shared(&self) -> Arc<Style> {
        self.drawn_style.clone().unwrap_or_else(|| Arc::new(self.style.clone()))
    }

    /// See the `drawn_version` field.
    pub fn drawn_version(&self) -> u64 {
        self.drawn_version
    }

    /// The resolved style or drawable is about to be written. Before the first
    /// `apply_customization` they are what is drawn, so the drawn version changes. After it
    /// they are drawn only through the next `apply_customization`, which compares.
    fn resolved_design_written(&mut self) {
        if self.drawn_style.is_none() {
            self.drawn_version = next_drawn_version();
        }
    }

    /// The style the view is drawn with: the resolved style with the customizations and the
    /// animation of the last `apply_customization`, the resolved style before any.
    pub fn drawn_style(&self) -> &Style {
        self.drawn_style.as_deref().unwrap_or(&self.style)
    }

    /// The drawable the view is drawn with: the resolved drawable, or the shape of the last
    /// `apply_customization` when an animation changes it.
    pub fn drawn_drawable(&self) -> &Drawable {
        self.drawn_drawable.as_ref().unwrap_or(&self.drawable)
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
        self.layout_params.bounds = Some(bounds);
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
        self.resolved_design_written();
        &mut self.style
    }

    /// Takes the view out of the layout, or gives it back the display its design has. The same
    /// again changes nothing.
    pub fn set_gone(&mut self, gone: bool) {
        if gone && self.display_when_shown.is_none() {
            let gone = crate::drawable::layout::Display::None;
            let display = std::mem::replace(&mut self.style_mut().layout.display, gone);
            self.display_when_shown = Some(display);
        } else if !gone {
            if let Some(display) = self.display_when_shown.take() {
                self.style_mut().layout.display = display;
            }
        }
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

    /// Sets the text content of the view if it is a text drawable.
    pub fn set_text(&mut self, text: String) {
        if let Drawable::Text { content, .. } = &mut self.drawable {
            // The text is drawn as it is here, no frame resolves it first.
            if *content != text {
                *content = text;
                self.drawn_version = next_drawn_version();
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
        self.resolved_design_written();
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
    pub fn swap_with_variant(&mut self, variant: &SquooshView, has_parent_component: bool) {
        let children = std::mem::take(&mut self.children);
        let swapped_from = Box::new(self.clone());
        drop(children);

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
        let original_layout = self.style.layout.clone();
        let original_opacity = self.style.opacity;

        // We MUST preserve unique_id and node_name to maintain identity for animations and state.
        let original_id = self.unique_id;
        let original_name = self.node_name.clone();
        let original_component_info = self.component_info.clone();

        // 2. Overwrite *self with the variant.
        // This brings in the variant's intrinsic layout (Padding, AlignItems, Size, etc.)
        *self = variant.clone();
        self.swapped_from = Some(swapped_from);

        // 3. Restore the preserved extrinsic properties onto the new variant instance.
        self.layout_params.transform = original_transform;
        self.restore_extrinsic_layout(&original_layout);
        // Preserve the parent variant's style opacity override if this view is nested
        // within a parent component instance. In Figma/Squoosh, opacity is the primary
        // non-layout style attribute used by parent variants to control nested visibility.
        if has_parent_component {
            self.style.opacity = original_opacity;
        }

        // Ensure the struct field reflects the ID and name.
        self.unique_id = original_id;
        self.node_name = original_name;

        // Merge the component_info overrides
        // The original instance contains instance overrides that must be preserved.
        // The variant contains variant-specific interaction timelines (e.g. its
        // own name) that must also be preserved.
        let mut merged_component_info = original_component_info.clone();
        if let Some(ref mut orig_info) = merged_component_info {
            if let Some(ref variant_info) = self.component_info {
                for (key, override_val) in &variant_info.overrides_table {
                    // Variant's timeline takes precedence!
                    orig_info.overrides_table.insert(key.clone(), override_val.clone());
                }
            }
        } else {
            merged_component_info = self.component_info.clone();
        }
        self.component_info = merged_component_info;
    }

    /// The view of the design that a variant took the place of, without its children. Swapped
    /// with another variant, it is what a tree built with that variant has here. None when no
    /// variant was swapped in.
    pub fn swapped_from(&self) -> Option<&SquooshView> {
        self.swapped_from.as_deref()
    }

    /// Restores extrinsic layout fields from the original instance.
    fn restore_extrinsic_layout(&mut self, original_layout: &crate::drawable::layout::Layout) {
        self.style.layout.display = original_layout.display;
        self.style.layout.position_type = original_layout.position_type;
        self.style.layout.position = original_layout.position.clone();
        self.style.layout.margin = original_layout.margin.clone();
        self.style.layout.flex_grow = original_layout.flex_grow;
        self.style.layout.flex_shrink = original_layout.flex_shrink;
        self.style.layout.flex_basis = original_layout.flex_basis;
        self.style.layout.align_self = original_layout.align_self;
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

/// Extracts the `custom_timeline` and an optional Figma-defined `AnimationSpec` for a view.
/// This checks in the following fallback order:
/// 1. The local `AnimationOverride` (`result_override`).
/// 2. The local `default_animation_spec` parameter (from `SquooshView`).
/// 3. The `SquooshComponentInfo` associated with the current variant name.
fn extract_animation_data(
    component_info: Option<&crate::overrides::SquooshComponentInfo>,
    inherited_spec: &Option<AnimationSpec>,
    target_variant: &Option<String>,
) -> (Option<std::sync::Arc<dc_squoosh_animation::PropertyLookup>>, Option<AnimationOverride>) {
    let mut custom_timeline = None;
    let mut figma_spec = None;

    if let Some(info) = component_info {
        let target_name = target_variant.as_ref().unwrap_or(&info.name);
        let norm_target_name = target_name.rsplit('=').next().unwrap_or(target_name);
        let overrides_opt = info
            .overrides_table
            .get(target_name)
            .or_else(|| info.overrides_table.get(norm_target_name));
        if let Some(overrides) = overrides_opt {
            if let Some(tl) = &overrides.custom_timeline {
                custom_timeline = Some(tl.clone());
            }
            if let Some(spec) = &overrides.animation_override {
                figma_spec = Some(spec.clone());
            }
        } else {
            for overrides in info.overrides_table.values() {
                if custom_timeline.is_none() {
                    if let Some(tl) = &overrides.custom_timeline {
                        custom_timeline = Some(tl.clone());
                    }
                }
                if figma_spec.is_none() {
                    if let Some(spec) = &overrides.animation_override {
                        figma_spec = Some(spec.clone());
                    }
                }
            }
        }
    }

    if figma_spec.is_none() {
        if let Some(spec) = inherited_spec {
            figma_spec = Some(AnimationOverride::Custom(spec.clone()));
        }
    }

    if custom_timeline.is_none() {
        if let Some(spec) = inherited_spec {
            if let Some(tl) = &spec.custom_timeline {
                custom_timeline = Some(tl.clone());
            }
        }
    }

    (custom_timeline, figma_spec)
}

/// Resolves which `AnimationSpec` to apply by checking for overrides and Figma configurations.
///
/// This function establishes a precedence for animation behavior:
/// 1. Custom code-level overrides (`animation_override`).
/// 2. Figma-defined specifications (`figma_spec`).
/// 3. Standard default animations (`default_animation`).
///
/// # Arguments
///
/// * `animation_override`: An optional value to either force a specific animation (`Custom`)
///   or explicitly disable it (`DisableAnimation`). Takes precedence over all others.
/// * `default_animation`: The standard animation to apply if no other specifications are provided.
/// * `figma_spec`: An optional animation specification extracted from Figma component data.
///   Takes precedence over the `default_animation`.
///
/// # Returns
///
/// An `Option<AnimationSpec>` containing the animation to use. A `None` value signifies
/// that no animation should occur, either because it was disabled or no default was available.
#[allow(clippy::too_many_arguments)]
pub fn get_animation_spec(
    animation_override: Option<&AnimationOverride>,
    figma_spec: Option<&AnimationOverride>,
    default_animation: &Option<AnimationSpec>,
    _node_name: &str,
    custom_timeline: Option<std::sync::Arc<dc_squoosh_animation::PropertyLookup>>,
    from_variant: Option<&String>,
    to_variant: Option<&String>,
) -> Option<AnimationSpec> {
    let mut explicit_name = None;
    let mut direct_spec = None;

    if let Some(over) = animation_override {
        match over {
            AnimationOverride::DisableAnimation => return None,
            AnimationOverride::Custom(spec) => direct_spec = Some(Some(spec.clone())),
            AnimationOverride::Matrix(matrix) => {
                direct_spec = Some(SquooshVariantRepository::resolve_transition_spec(
                    matrix,
                    from_variant.map(|s| s.as_str()),
                    to_variant.map(|s| s.as_str()),
                    None,
                ));
            }
            AnimationOverride::PlayNamed(name) => explicit_name = Some(name.as_ref()),
        }
    }

    let mut final_spec = if let Some(spec) = direct_spec {
        spec
    } else {
        match figma_spec {
            Some(AnimationOverride::Matrix(matrix)) => {
                SquooshVariantRepository::resolve_transition_spec(
                    matrix,
                    from_variant.map(|s| s.as_str()),
                    to_variant.map(|s| s.as_str()),
                    explicit_name,
                )
            }
            Some(AnimationOverride::Custom(spec)) => Some(spec.clone()),
            Some(AnimationOverride::DisableAnimation) => None,
            _ => default_animation.clone(),
        }
    };

    if let Some(spec) = &mut final_spec {
        if spec.custom_timeline.is_none() {
            spec.custom_timeline = custom_timeline;
        }
    }

    final_spec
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
            get_animation_spec(
                custom_animation.as_ref(),
                None,
                &Some(default_spec.clone()),
                "test",
                None,
                None,
                None
            ),
            Some(custom_spec.clone()),
            "Custom spec should be used over default spec"
        );
        assert_eq!(
            get_animation_spec(custom_animation.as_ref(), None, &None, "test", None, None, None),
            Some(custom_spec),
            "Custom spec should be used when no default"
        );
    }

    #[test]
    fn test_get_animation_spec_disabled_takes_precedence() {
        let custom_disabled = Some(AnimationOverride::DisableAnimation);
        let default_spec = create_custom_spec(200);

        assert_eq!(
            get_animation_spec(
                custom_disabled.as_ref(),
                None,
                &Some(default_spec),
                "test",
                None,
                None,
                None
            ),
            None,
            "A disable animation request should take precedence"
        );
    }

    #[test]
    fn test_get_animation_spec_returns_none() {
        let custom_disabled = Some(AnimationOverride::DisableAnimation);

        assert_eq!(
            get_animation_spec(custom_disabled.as_ref(), None, &None, "test", None, None, None),
            None,
            "Should be None when custom and default are disabled"
        );
        assert_eq!(
            get_animation_spec(None, None, &None, "test", None, None, None),
            None,
            "Should be None when no custom and default is disabled"
        );
    }

    #[test]
    fn test_get_animation_spec_figma_spec_takes_precedence_over_default() {
        let default_spec = create_custom_spec(200);
        let figma_spec = create_custom_spec(500);
        let figma_override = AnimationOverride::Custom(figma_spec.clone());

        assert_eq!(
            get_animation_spec(
                None,
                Some(&figma_override),
                &Some(default_spec.clone()),
                "test",
                None,
                None,
                None
            ),
            Some(figma_spec.clone()),
            "Figma spec should override the system-wide default spec when no custom override is present"
        );
    }

    #[test]
    fn test_get_animation_spec_custom_takes_precedence_over_figma() {
        let custom_spec = create_custom_spec(100);
        let default_spec = create_custom_spec(200);
        let figma_spec = create_custom_spec(500);
        let custom_override = AnimationOverride::Custom(custom_spec.clone());
        let figma_override = AnimationOverride::Custom(figma_spec.clone());

        assert_eq!(
            get_animation_spec(
                Some(&custom_override),
                Some(&figma_override),
                &Some(default_spec),
                "test",
                None,
                None,
                None
            ),
            Some(custom_spec),
            "Developer custom spec should override Figma spec"
        );
    }

    #[test]
    fn test_get_animation_spec_fallback_cascade_instant_swap() {
        use customizations::AnimationMatrix;

        let matrix = AnimationMatrix::new(vec![]);
        let from_variant = "FromState".to_string();
        let to_variant = "ToState".to_string();

        let matrix_override = AnimationOverride::Matrix(matrix);

        let resolved = get_animation_spec(
            Some(&matrix_override),
            None,
            &None,
            "test_node",
            None,
            Some(&from_variant),
            Some(&to_variant),
        );

        assert_eq!(
            resolved, None,
            "When no animation key exists in matrix, get_animation_spec must safely return None (triggering instant swap) without panicking"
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
        instance.swap_with_variant(&variant, false);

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
        instance.swap_with_variant(&variant, false);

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
        instance.swap_with_variant(&variant, false);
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
    fn test_animate_changes_extracts_custom_timeline_from_component_info() {
        use crate::drawable::bounds::Rect;
        use crate::overrides::{SquooshComponentInfo, SquooshComponentOverrides};
        use std::collections::HashMap;

        // Create a custom timeline for opacity: 0.0 -> 0.2, 1.0 -> 0.8
        let mut custom_keyframe_data = HashMap::new();
        let json_payload = r#"{"targetEasing":"Linear","keyframes":[{"fraction":0.0,"value":0.2,"easing":"Linear"},{"fraction":1.0,"value":0.8,"easing":"Linear"}]}"#;
        custom_keyframe_data.insert("Scene-opacity".to_string(), json_payload.to_string());

        let parsed_timeline = std::sync::Arc::new(
            dc_squoosh_parser::PropertyLookup::from_map(&custom_keyframe_data).into_inner(),
        );

        let mut overrides_table = HashMap::new();
        let overrides = SquooshComponentOverrides {
            custom_timeline: Some(parsed_timeline),
            ..Default::default()
        };
        overrides_table.insert("closed".to_string(), overrides);

        let component_info = SquooshComponentInfo {
            id: "1:1".to_string(),
            name: "closed".to_string(),
            component_set_name: "SceneGroup".to_string(),
            overrides_table,
        };

        let anim_spec = customizations::AnimationSpec {
            initial_delay: None,
            animation: harry_animation::animations::Animations::Smooth(SmoothAnimation::new(
                std::time::Duration::from_millis(100),
                harry_animation::api::RepeatType::NoRepeat,
                harry_animation::smooth_animation::Easing::linear(),
            )),
            interrupt_type: None,
            custom_timeline: None,
        };

        // Create the current view with the new variant
        let mut current_view = SquooshViewBuilder::new()
            .node_name("Scene".to_string())
            .variant(Some("closed".to_string()))
            .component_info(Some(component_info))
            .default_animation_spec(Some(anim_spec))
            .build();
        current_view.style.opacity = 1.0;

        // Create the previous view with a different variant
        let mut prev_view = SquooshViewBuilder::new()
            .node_name("Scene".to_string())
            .variant(Some("open".to_string()))
            .build();
        prev_view.style.opacity = 0.0;
        prev_view.layout_params.opacity = Some(0.0);

        let now = Instant::now();
        let layout_bounds = Rect::new(0.0, 0.0, 100.0, 100.0);

        // Animate changes (this should extract the custom timeline and create an animation)
        let mut prev_opt = Some(&mut prev_view);
        current_view.animate_changes(
            now,
            &mut prev_opt,
            false,
            None::<&customizations::render_customizations::RenderCustomizationCollection>,
            &layout_bounds,
            &None,
            &None,
        );

        // Since the timeline says at 0.0 the opacity is 0.2, evaluate it at `now + 1ms`
        current_view.update_animations(now + std::time::Duration::from_millis(1));
        current_view.apply_customization(
            None::<&customizations::render_customizations::RenderCustomizationCollection>,
            1.0,
            &layout_bounds,
        );

        // At t > 0, opacity should be near 0.2 as per the custom timeline.
        assert!(
            current_view.drawn_style().opacity > 0.19 && current_view.drawn_style().opacity < 0.21,
            "Opacity should match custom timeline at t>0, but got: {}",
            current_view.drawn_style().opacity
        );
    }
    #[test]
    fn test_animate_changes_new_view_uses_inherited_spec_to_create_fade_in() {
        let now = Instant::now();
        let layout_bounds = Rect::new(0.0, 0.0, 100.0, 100.0);

        let inherited_spec = create_custom_spec(500); // 500ms duration

        let mut current_view = SquooshViewBuilder::new().node_name("TestNode".to_string()).build();
        current_view.style.opacity = 1.0;

        let mut prev_opt = None;
        current_view.animate_changes(
            now,
            &mut prev_opt,
            true, // animate_all_changes
            None::<&customizations::render_customizations::RenderCustomizationCollection>,
            &layout_bounds,
            &None,
            &Some(inherited_spec),
        );

        assert!(
            current_view.running_animation.is_some(),
            "Animation should have been created using inherited_spec"
        );

        current_view.update_animations(now + std::time::Duration::from_millis(250));
        current_view.apply_customization(
            None::<&customizations::render_customizations::RenderCustomizationCollection>,
            1.0,
            &layout_bounds,
        );

        let opacity = current_view.drawn_style().opacity;
        assert!(
            opacity > 0.49 && opacity < 0.51,
            "Opacity should be 0.5 at halfway point, but got: {}",
            opacity
        );
    }

    #[test]
    fn test_animate_changes_fade_in_dynamically_tracks_layout_bounds() {
        let now = Instant::now();
        let initial_bounds = Rect::new(0.0, 0.0, 100.0, 100.0);
        let resized_bounds = Rect::new(0.0, 0.0, 250.0, 250.0);

        let inherited_spec = create_custom_spec(500);

        let mut current_view = SquooshViewBuilder::new().node_name("TestNode".to_string()).build();
        current_view.style.opacity = 1.0;

        let mut prev_opt = None;
        current_view.animate_changes(
            now,
            &mut prev_opt,
            true,
            None::<&customizations::render_customizations::RenderCustomizationCollection>,
            &initial_bounds,
            &None,
            &Some(inherited_spec),
        );

        assert!(current_view.running_animation.is_some());

        current_view.update_animations(now + Duration::from_millis(250));
        current_view.apply_customization(
            None::<&customizations::render_customizations::RenderCustomizationCollection>,
            1.0,
            &resized_bounds,
        );

        assert_eq!(
            current_view.layout_params.bounds(),
            Some(&resized_bounds),
            "Fade-in animation without custom bounds timeline should dynamically track resized container bounds (TODO(b/418246702))"
        );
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
        view.running_animation = Some(create_transition_animation(
            start,
            params(0.0),
            params(100.0),
            spec,
            "moving".into(),
        ));
        view
    }

    /// A frame at `now` on `view`: kept from the last frame when `previous` is None, of a
    /// tree built again after `previous` otherwise. Returns the x the view is drawn at.
    fn animate_at(
        view: &mut SquooshView,
        mut previous: Option<&mut SquooshView>,
        now: Instant,
        layout_bounds: &Rect,
    ) -> f32 {
        use customizations::render_customizations::RenderCustomizationCollection;
        let customization: Option<&RenderCustomizationCollection> = None;
        view.animate_changes(now, &mut previous, false, customization, layout_bounds, &None, &None);
        view.apply_customization(customization, 1.0, layout_bounds);
        view.layout_params().bounds().expect("drawn bounds").x
    }

    #[test]
    fn test_kept_view_drops_its_ended_animation() {
        let start = Instant::now();
        let mut view = moving_view(start);
        // The layout puts the view somewhere else than the animation ends.
        let layout_bounds = Rect::new(300.0, 0.0, 10.0, 10.0);

        let x = animate_at(&mut view, None, start + Duration::from_millis(50), &layout_bounds);
        assert_eq!(x, 50.0, "half way");

        // The animation ended between two frames: its end value would stand in for what
        // changed since it started (here the layout), and no later frame would correct it.
        let x = animate_at(&mut view, None, start + Duration::from_millis(200), &layout_bounds);
        assert!(view.running_animation.is_none(), "the ended animation is gone");
        assert_eq!(x, 300.0, "drawn where the layout puts the view");
        assert_eq!(*view.update_request(), UpdateRequest::None, "no frame asked for");

        let x = animate_at(&mut view, None, start + Duration::from_millis(300), &layout_bounds);
        assert_eq!(x, 300.0, "and so is the next frame");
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
            let x = animate_at(&mut view, None, start + Duration::from_millis(ms), &layout_bounds);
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

        let x = animate_at(&mut view, None, start + Duration::from_millis(200), &layout_bounds);
        assert!(view.running_animation.is_some(), "waiting for its start");
        assert_eq!(x, 0.0, "at its start value");

        let x = animate_at(&mut view, None, start + Duration::from_millis(550), &layout_bounds);
        assert_eq!(x, 50.0, "half way, 50 ms after its start");
    }

    #[test]
    fn test_view_of_a_tree_built_again_takes_an_animation_that_runs() {
        let start = Instant::now();
        let layout_bounds = Rect::new(300.0, 0.0, 10.0, 10.0);
        let built_again = || SquooshViewBuilder::new().node_name("moving".into()).build();

        // A running animation moves to the new view and goes on there.
        let mut previous = moving_view(start);
        animate_at(&mut previous, None, start + Duration::from_millis(50), &layout_bounds);
        let mut view = built_again();
        let at = start + Duration::from_millis(75);
        let x = animate_at(&mut view, Some(&mut previous), at, &layout_bounds);
        assert!(view.running_animation.is_some(), "the animation moved to the new view");
        assert!(previous.running_animation.is_none());
        assert_eq!(x, 75.0, "and goes on");

        // One that ended since its last update is not moved: its end value would be drawn
        // over what changed while it was not updated.
        let mut previous = moving_view(start);
        animate_at(&mut previous, None, start + Duration::from_millis(50), &layout_bounds);
        let mut view = built_again();
        let at = start + Duration::from_millis(200);
        let x = animate_at(&mut view, Some(&mut previous), at, &layout_bounds);
        assert!(view.running_animation.is_none());
        assert_eq!(x, 300.0, "where the layout puts the view, not the end of the animation");

        // One that had ended in the frame before is not moved.
        let mut previous = moving_view(start);
        previous.update_animations(start + Duration::from_millis(200));
        let mut view = built_again();
        let at = start + Duration::from_millis(300);
        let x = animate_at(&mut view, Some(&mut previous), at, &layout_bounds);
        assert!(view.running_animation.is_none());
        assert_eq!(x, 300.0, "where the layout puts the view");
    }

    #[test]
    fn test_drawn_version_follows_the_style_a_frame_draws() {
        use customizations::render_customizations::{
            RenderCustomizationCollection, RenderCustomizations,
        };
        let bounds = Rect::new(0.0, 0.0, 100.0, 100.0);
        let mut view = SquooshViewBuilder::new()
            .node_name("Node".to_string())
            .drawable(Drawable::Shape { shape: Shape::Rect { is_mask: false } })
            .build();
        let built = view.drawn_version();

        view.apply_customization(None::<&RenderCustomizationCollection>, 1.0, &bounds);
        let drawn = view.drawn_version();
        assert_ne!(drawn, built, "the first frame makes the drawn style");
        view.apply_customization(None::<&RenderCustomizationCollection>, 1.0, &bounds);
        assert_eq!(view.drawn_version(), drawn, "the same frame again");

        // A customization that changes the drawn style.
        let mut customizations = RenderCustomizations::new();
        customizations.set_opacity("Node", 0.5);
        view.apply_customization(customizations.get("Node"), 1.0, &bounds);
        let dimmed = view.drawn_version();
        assert_ne!(dimmed, drawn);
        view.apply_customization(customizations.get("Node"), 1.0, &bounds);
        assert_eq!(view.drawn_version(), dimmed);

        // The opacity of the parent is in the drawn style too, and in no customization of
        // this view.
        view.apply_customization(customizations.get("Node"), 0.5, &bounds);
        assert_ne!(view.drawn_version(), dimmed);
    }

    #[test]
    fn test_drawn_style_is_shared_and_kept_while_it_is_the_same() {
        use customizations::render_customizations::{
            RenderCustomizationCollection, RenderCustomizations,
        };
        let bounds = Rect::new(0.0, 0.0, 100.0, 100.0);
        let mut view = SquooshViewBuilder::new().node_name("Node".to_string()).build();

        view.apply_customization(None::<&RenderCustomizationCollection>, 1.0, &bounds);
        let drawn = view.drawn_style_shared();
        assert!(std::ptr::eq(&*drawn, view.drawn_style()), "the style itself, not a copy");
        assert!(Arc::ptr_eq(&drawn, &view.drawn_style_shared()), "every taker gets the same");

        // A frame that draws the same makes no new style.
        view.apply_customization(None::<&RenderCustomizationCollection>, 1.0, &bounds);
        assert!(Arc::ptr_eq(&drawn, &view.drawn_style_shared()));

        // Another style is a new one. Who holds the old one keeps it as it was.
        let mut customizations = RenderCustomizations::new();
        customizations.set_opacity("Node", 0.5);
        view.apply_customization(customizations.get("Node"), 1.0, &bounds);
        assert!(!Arc::ptr_eq(&drawn, &view.drawn_style_shared()));
        assert_eq!(view.drawn_style_shared().opacity, 0.5);
        assert_eq!(drawn.opacity, 1.0);
    }

    #[test]
    fn test_drawn_version_changes_with_every_frame_of_an_animation() {
        use customizations::render_customizations::RenderCustomizationCollection;
        let now = Instant::now();
        let bounds = Rect::new(0.0, 0.0, 100.0, 100.0);
        let mut view = SquooshViewBuilder::new().node_name("TestNode".to_string()).build();
        view.style.opacity = 1.0;

        // A fade-in of 500 ms.
        view.animate_changes(
            now,
            &mut None,
            true,
            None::<&RenderCustomizationCollection>,
            &bounds,
            &None,
            &Some(create_custom_spec(500)),
        );
        let mut frame = |millis: u64| {
            view.update_animations(now + Duration::from_millis(millis));
            view.apply_customization(None::<&RenderCustomizationCollection>, 1.0, &bounds);
            view.drawn_version()
        };

        let early = frame(100);
        let later = frame(250);
        assert_ne!(early, later, "the animation moved on: another drawing");
        // The animation is over: the frames draw the same.
        let done = frame(600);
        assert_ne!(later, done);
        assert_eq!(frame(700), done);
    }

    #[test]
    fn test_drawn_version_follows_the_text_and_the_resolved_style() {
        use customizations::render_customizations::RenderCustomizationCollection;
        let bounds = Rect::new(0.0, 0.0, 100.0, 100.0);
        let mut view = SquooshViewBuilder::new()
            .node_name("Clock".to_string())
            .drawable(Drawable::Text { content: "07:30".to_string(), res_name: None })
            .build();

        let built = view.drawn_version();
        view.set_text("07:30".to_string());
        assert_eq!(view.drawn_version(), built, "the same text");
        view.set_text("07:31".to_string());
        let minute_later = view.drawn_version();
        assert_ne!(minute_later, built);

        // Before the first frame the resolved style is what is drawn: whatever writes it
        // changes the drawing.
        view.style_mut().opacity = 0.5;
        let restyled = view.drawn_version();
        assert_ne!(restyled, minute_later);
        view.apply_style_override(StyleOverride { opacity: Some(0.75), ..Default::default() });
        let overridden = view.drawn_version();
        assert_ne!(overridden, restyled);
        view.apply_variable_bindings(&|_: &str| None);
        assert_ne!(view.drawn_version(), overridden);

        // After it the resolved style is drawn through the next frame only.
        view.apply_customization(None::<&RenderCustomizationCollection>, 1.0, &bounds);
        let drawn = view.drawn_version();
        view.style_mut().opacity = 0.25;
        assert_eq!(view.drawn_version(), drawn, "not drawn yet");
        view.apply_customization(None::<&RenderCustomizationCollection>, 1.0, &bounds);
        let redrawn = view.drawn_version();
        assert_ne!(redrawn, drawn);
        // A write that changes nothing, as the layout pass does every frame.
        view.style_mut().opacity = 0.25;
        view.apply_customization(None::<&RenderCustomizationCollection>, 1.0, &bounds);
        assert_eq!(view.drawn_version(), redrawn);
    }

    #[test]
    fn test_drawn_version_follows_the_shape_a_frame_draws() {
        use customizations::render_customizations::RenderCustomizationCollection;
        let bounds = Rect::new(0.0, 0.0, 100.0, 100.0);
        let mut view = SquooshViewBuilder::new()
            .drawable(Drawable::Shape {
                shape: Shape::RoundRect {
                    corner_radii: [0.0, 0.0, 0.0, 0.0],
                    corner_smoothing: 0.0,
                    is_mask: false,
                },
            })
            .variable_bindings(vec![VariableBinding {
                var_id: "radius".to_string(),
                target_field: BindingTarget::CornerRadius(0),
            }])
            .build();

        view.apply_customization(None::<&RenderCustomizationCollection>, 1.0, &bounds);
        let drawn = view.drawn_version();

        // A variable rounds a corner of the resolved shape. The style stays as it is.
        view.apply_variable_bindings(&|_: &str| {
            Some(VariableValue { Value: Some(Value::Number(10.0)), ..Default::default() })
        });
        assert_eq!(view.drawn_version(), drawn, "not drawn yet");
        view.apply_customization(None::<&RenderCustomizationCollection>, 1.0, &bounds);
        let rounded = view.drawn_version();
        assert_ne!(rounded, drawn);
        view.apply_customization(None::<&RenderCustomizationCollection>, 1.0, &bounds);
        assert_eq!(view.drawn_version(), rounded);
    }

    #[test]
    fn test_drawn_version_is_new_for_a_built_view_and_kept_by_a_copy() {
        let text = || {
            SquooshViewBuilder::new()
                .drawable(Drawable::Text { content: "07:30".to_string(), res_name: None })
                .build()
        };
        let view = text();
        assert_ne!(view.drawn_version(), text().drawn_version(), "built again: new numbers");

        let mut copy = view.clone();
        assert_eq!(copy.drawn_version(), view.drawn_version(), "a copy draws the same");
        copy.set_text("07:31".to_string());
        assert_ne!(copy.drawn_version(), view.drawn_version());
    }
}
