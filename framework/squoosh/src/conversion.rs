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

use crate::drawable::drawable::Drawable;
use crate::drawable::style::{Background, RenderMethod, Style};
use crate::drawable::style_bindings::{BindingTarget, VariableBinding};
use crate::drawable::style_override::StyleOverride;
use crate::overrides::{SquooshComponentInfo, SquooshComponentOverrides};
use crate::view::{get_animation_spec, ListViewData, SquooshView, SquooshViewBuilder};
use crate::view_params::SquooshViewParams;
use customizations::render_customizations::RenderCustomizations;
use customizations::{AnimationMatrix, AnimationSpec, Customized, TransitionSpec};
use dc_bundle::animationspec::animation_override::Animation_override as DcAnimationOverrideType;
use dc_bundle::color::Color as DcColor;
use dc_bundle::variable::color_or_var::ColorOrVarType;
use dc_bundle::variable::num_or_var::NumOrVarType;
use dc_bundle::view::view::RenderMethod as DcRenderMethod;
use dc_bundle::view::view_data::View_data_type;
use dc_bundle::view::{ComponentOverrides, View};
use dc_bundle::view_shape::view_shape::Shape as ViewShapeType;
use har_types::animation::AnimationName;
use std::collections::HashMap;
use std::sync::Arc;

/// Converts a DesignCompose View tree into a SquooshView tree.
///
/// This process includes:
/// 1.  Creating SquooshViews from Views (drawable, style).
/// 2.  Extracting variable bindings ("Hydration") and patching the View to allow safe conversion.
/// 3.  Applying overrides/replacements logic (though replacements map is passed in).
/// 4.  Initializing SquooshViewParams with defaults (layout is applied later).
pub fn to_squoosh_view(
    view: &mut View,
    replacements: &HashMap<u32, String>,
    customizations: &RenderCustomizations,
    default_animation_spec: &Option<AnimationSpec>,
) -> SquooshView {
    squoosh_recursive(view, replacements, customizations, default_animation_spec)
}

fn squoosh_recursive(
    view: &mut View,
    replacements: &HashMap<u32, String>,
    customizations: &RenderCustomizations,
    default_animation_spec: &Option<AnimationSpec>,
) -> SquooshView {
    // If this node was replaced by a variant customization, retrieve the original node's name.
    let (view_name, current_variant_name) =
        if let Some(replacement) = replacements.get(&view.unique_id) {
            log::trace!("Override: original: {} -> variant: {}", replacement, view.name);
            (replacement, Some(view.name.clone()))
        } else {
            // If no replacement map is active, try to get the variant name from the component info.
            let variant = view.component_info.as_ref().map(|info| info.name.clone());
            (&view.name, variant)
        };

    // Clone view name to avoid borrow checker issues when calling extract_variable_bindings
    // (which takes &mut view).
    let view_name_clone = view_name.clone();
    let bindings = extract_variable_bindings(view);

    // Extract component info if available
    let component_info = if let Some(info) = view.component_info.as_mut() {
        let mut overrides_table = HashMap::new();
        for (name, override_value) in &mut info.overrides_table {
            overrides_table.insert(name.clone(), convert_component_overrides(override_value));
        }
        Some(SquooshComponentInfo {
            id: info.id.clone(),
            name: info.name.clone(),
            component_set_name: info.component_set_name.clone(),
            overrides_table,
        })
    } else {
        None
    };

    let mut final_info = component_info;

    // Extract any view-level animation_override if we didn't find one in the overrides table.
    // This is necessary because instances inherit the animation_override from their ComponentSet,
    // and it is present natively on their View style rather than strictly in the overrides diff.
    let mut figma_animation_spec = None;
    if let Some(view_style) = view.style.as_ref() {
        if let Some(node_style) = view_style.node_style.as_ref() {
            if let Some(anim_override) = node_style.animation_override.as_ref() {
                if let Some(DcAnimationOverrideType::Custom(spec)) =
                    &anim_override.animation_override
                {
                    figma_animation_spec = convert_animation_spec(spec);
                    let is_empty = spec.custom_keyframe_data.is_empty();

                    let mut info = final_info.unwrap_or_else(|| SquooshComponentInfo {
                        id: view.id.clone(),
                        name: view_name_clone.clone(),
                        component_set_name: String::new(),
                        overrides_table: HashMap::new(),
                    });
                    if !is_empty {
                        let mut new_info = info.clone();
                        let entry_fallback = new_info
                            .overrides_table
                            .entry(info.component_set_name.clone())
                            .or_default();
                        let pl = Arc::new(build_property_lookup(&spec.custom_keyframe_data));
                        entry_fallback.custom_timeline = Some(pl.clone());
                        entry_fallback.animation_override = figma_animation_spec
                            .clone()
                            .map(customizations::AnimationOverride::Custom);

                        let entry = new_info.overrides_table.entry(info.name.clone()).or_default();
                        entry.custom_timeline = Some(pl);
                        entry.animation_override = figma_animation_spec
                            .clone()
                            .map(customizations::AnimationOverride::Custom);
                        info = new_info;
                    }
                    final_info = Some(info);
                }
            }
        }
    }

    let drawable = view.data.as_ref().map(Drawable::from).unwrap_or_else(|| Drawable::Nothing);
    let mut style = view.style.as_ref().map(Style::from).unwrap_or_default();

    let view_customization = customizations.get(&view_name_clone);

    let merged_default_animation_spec =
        figma_animation_spec.clone().or_else(|| default_animation_spec.clone());

    // Convert children before creating this node.
    let mut squoosh_children = Vec::new();
    if let Some(view_data) = view.data.as_mut() {
        if let Some(View_data_type::Container(c)) = &mut view_data.view_data_type {
            for child in &mut c.children {
                // Clear the background for node children if the customization is found.
                if let Some(customization) = view_customization {
                    if let Some(bg_opacity) = customization.get_background_clear() {
                        if bg_opacity {
                            if let Some(child_style) = child.style.as_mut() {
                                if let Some(node_style) = child_style.node_style.as_mut() {
                                    node_style.backgrounds.clear();
                                }
                            }
                        }
                    }
                }

                let squoosh_child = squoosh_recursive(
                    child,
                    replacements,
                    customizations,
                    &get_animation_spec(
                        view_customization.and_then(|c| c.get_animation_customization()),
                        None,
                        &merged_default_animation_spec,
                        &view_name_clone,
                        None,
                        None,
                        None,
                    ),
                );
                squoosh_children.push(squoosh_child);
            }
        }
    }

    // Handle Telltale pixel perfect rendering flag
    for background in &mut style.background {
        if let Background::Image { render_method, opacity, .. } = background {
            if let Ok(method) = view.render_method.enum_value() {
                if method == DcRenderMethod::RENDER_METHOD_PIXEL_PERFECT {
                    if let Some(customizations) = customizations.get(&view_name_clone) {
                        if let Some(visible) = customizations.get_visibility() {
                            if !visible {
                                *opacity = 0f32;
                            }
                        }
                    }
                    *render_method = RenderMethod::PixelPerfect;
                } else {
                    *render_method = RenderMethod::Default;
                }
            }
        }
    }

    // Initialize with empty bounds. Layout will be applied later.
    let params = SquooshViewParams::new(
        None, // Bounds
        Some(style.node_size),
        style.transform.as_ref().map(Into::into),
        Some(0.0), // Initial opacity 0.0 (will be animated/updated)
        Some(style.background.clone()),
        Some(style.stroke.clone()),
        if let Drawable::Shape { shape, .. } = &drawable { Some(shape.clone()) } else { None },
    );

    // Prepare the list metadata (if any).
    let list_data = view_customization
        .get_list_customization()
        .map(|list_customization| {
            let content_hashes: Vec<String> = list_customization
                .items()
                .iter()
                .map(|item| item.content_descriptor().to_string())
                .collect();
            let content_hash = content_hashes.join("⊕⊔");
            ListViewData::ListView { content_hash }
        })
        .unwrap_or(ListViewData::None);

    SquooshViewBuilder::new()
        .node_name(view_name_clone)
        .unique_id(view.unique_id)
        .variant(current_variant_name)
        .drawable(drawable)
        .style(style)
        .children(squoosh_children)
        .default_animation_spec(merged_default_animation_spec)
        .layout_params(params)
        .list_view_data(list_data)
        .variable_bindings(bindings)
        .explicit_variable_modes(view.explicit_variable_modes.clone())
        .component_info(final_info)
        .build()
}

use dc_bundle::background::background::Background_type;

fn convert_animation_spec(
    proto: &dc_bundle::animationspec::AnimationSpec,
) -> Option<customizations::AnimationSpec> {
    use dc_bundle::animationspec::animations::Type as DcAnimationType;
    use dc_bundle::animationspec::easing::Type as DcEasingType;
    use dc_bundle::animationspec::repeat_type::Type as DcRepeatTypeInner;
    use harry_animation::animations::Animations as HarryAnimations;
    use harry_animation::api::RepeatType as HarryRepeatType;
    use harry_animation::smooth_animation::{
        Easing as HarryEasing, SmoothAnimation as HarrySmoothAnimation,
    };
    use std::time::Duration;

    let initial_delay =
        proto.initial_delay.as_ref().map(|d| Duration::new(d.seconds as u64, d.nanos as u32));

    let convert_repeat = |rt: &dc_bundle::animationspec::RepeatType| -> HarryRepeatType {
        match &rt.type_ {
            Some(DcRepeatTypeInner::NoRepeat(_)) => HarryRepeatType::NoRepeat,
            Some(DcRepeatTypeInner::Repeat(r)) => HarryRepeatType::Repeat(*r),
            Some(DcRepeatTypeInner::LoopForever(_)) => HarryRepeatType::LoopForever,
            _ => HarryRepeatType::NoRepeat,
        }
    };

    let convert_easing = |e: &dc_bundle::animationspec::Easing| -> HarryEasing {
        match &e.type_ {
            Some(DcEasingType::Linear(_)) => HarryEasing::linear(),
            Some(DcEasingType::Bezier(cb)) => {
                use harry_animation::smooth_animation::BezierCurve;
                HarryEasing::Bezier(BezierCurve::new(cb.p0, cb.p1, cb.p2, cb.p3))
            }
            _ => HarryEasing::linear(),
        }
    };

    let animation = if let Some(anim_type) = proto.animation.as_ref().and_then(|a| a.type_.as_ref())
    {
        match anim_type {
            DcAnimationType::Smooth(s) => {
                let duration = s
                    .duration
                    .as_ref()
                    .map(|d| Duration::new(d.seconds as u64, d.nanos as u32))
                    .unwrap_or_else(|| Duration::from_millis(300));
                let repeat_type =
                    s.repeat_type.as_ref().map(convert_repeat).unwrap_or(HarryRepeatType::NoRepeat);
                let easing =
                    s.easing.as_ref().map(convert_easing).unwrap_or_else(HarryEasing::linear);
                HarryAnimations::Smooth(HarrySmoothAnimation::new(duration, repeat_type, easing))
            }
            DcAnimationType::KeyFrame(kf) => {
                let total_duration_nanos: u64 = kf
                    .steps
                    .iter()
                    .filter_map(|step| step.duration.as_ref())
                    .map(|d| (d.seconds as u64) * 1_000_000_000 + (d.nanos as u64))
                    .sum();
                let duration = if total_duration_nanos > 0 {
                    Duration::from_nanos(total_duration_nanos)
                } else {
                    Duration::from_millis(500)
                };
                let repeat_type = kf
                    .repeat_type
                    .as_ref()
                    .map(convert_repeat)
                    .unwrap_or(HarryRepeatType::NoRepeat);
                HarryAnimations::Smooth(HarrySmoothAnimation::new(
                    duration,
                    repeat_type,
                    HarryEasing::linear(),
                ))
            }
            _ => HarryAnimations::Smooth(HarrySmoothAnimation::new(
                Duration::from_millis(300),
                HarryRepeatType::NoRepeat,
                HarryEasing::linear(),
            )),
        }
    } else {
        HarryAnimations::Smooth(HarrySmoothAnimation::new(
            Duration::from_millis(300),
            HarryRepeatType::NoRepeat,
            HarryEasing::linear(),
        ))
    };

    Some(customizations::AnimationSpec {
        initial_delay,
        animation,
        interrupt_type: None, // Simplified for now since protobuf mapped StopType might diverge
        custom_timeline: if proto.custom_keyframe_data.is_empty() {
            None
        } else {
            Some(Arc::new(build_property_lookup(&proto.custom_keyframe_data)))
        },
    })
}

fn convert_animation_matrix(
    proto: &dc_bundle::animationspec::AnimationMatrix,
) -> Option<AnimationMatrix> {
    let mut transitions = Vec::with_capacity(proto.transitions.len());
    for t in &proto.transitions {
        let mut spec = if let Some(spec_proto) = t.spec.as_ref() {
            convert_animation_spec(spec_proto)?
        } else {
            convert_animation_spec(&dc_bundle::animationspec::AnimationSpec::default())?
        };
        if !t.timelines.is_empty() && spec.custom_timeline.is_none() {
            spec.custom_timeline = Some(Arc::new(build_property_lookup(&t.timelines)));
        }
        transitions.push(TransitionSpec {
            source_variant: t.source_variant.clone(),
            target_variant: t.target_variant.clone(),
            animation_name: AnimationName::from(t.animation_name.as_str()),
            animation_spec: spec,
        });
    }
    Some(AnimationMatrix::new(transitions))
}

fn convert_component_overrides(
    override_value: &mut ComponentOverrides,
) -> SquooshComponentOverrides {
    let mut bindings = Vec::new();
    let mut custom_timeline = None;
    let mut animation_override = None;

    // Extract variable bindings from the override style
    if let Some(style) = override_value.style.as_mut() {
        if let Some(node_style) = style.node_style.as_mut() {
            // Check animation override for custom keyframe data and base animation spec
            if let Some(anim_override) = node_style.animation_override.as_mut() {
                if let Some(override_type) = &mut anim_override.animation_override {
                    match override_type {
                        DcAnimationOverrideType::Custom(ref mut spec) => {
                            animation_override = convert_animation_spec(spec)
                                .map(customizations::AnimationOverride::Custom);
                            if !spec.custom_keyframe_data.is_empty() {
                                custom_timeline = Some(std::sync::Arc::new(build_property_lookup(
                                    &spec.custom_keyframe_data,
                                )));
                                spec.custom_keyframe_data.clear();
                            }
                        }
                        DcAnimationOverrideType::Matrix(ref mut matrix) => {
                            animation_override = convert_animation_matrix(matrix)
                                .map(customizations::AnimationOverride::Matrix);
                        }
                        _ => {}
                    }
                }
            }

            // Text Color
            if let Some(font_color) = node_style.font_color.as_mut() {
                if let Some(Background_type::Solid(ref mut color_or_var)) =
                    font_color.background_type
                {
                    if let Some(ColorOrVarType::Var(v)) = &color_or_var.ColorOrVarType {
                        bindings.push(VariableBinding {
                            var_id: v.id.clone(),
                            target_field: BindingTarget::TextColor,
                        });
                        color_or_var.ColorOrVarType =
                            Some(ColorOrVarType::Color(DcColor::default()));
                    }
                }
            }

            // Font Size
            if let Some(font_size) = node_style.font_size.as_mut() {
                if let Some(NumOrVarType::Var(v)) = &font_size.NumOrVarType {
                    bindings.push(VariableBinding {
                        var_id: v.id.clone(),
                        target_field: BindingTarget::FontSize,
                    });
                    font_size.NumOrVarType = Some(NumOrVarType::Num(0.0));
                }
            }

            // Font Weight
            if let Some(font_weight) = node_style.font_weight.as_mut() {
                if let Some(weight) = font_weight.weight.as_mut() {
                    if let Some(NumOrVarType::Var(v)) = &weight.NumOrVarType {
                        bindings.push(VariableBinding {
                            var_id: v.id.clone(),
                            target_field: BindingTarget::FontWeight,
                        });
                        weight.NumOrVarType = Some(NumOrVarType::Num(400.0));
                    }
                }
            }

            // Backgrounds
            for (bg_index, background) in node_style.backgrounds.iter_mut().enumerate() {
                match background.background_type.as_mut() {
                    Some(Background_type::Solid(color_or_var)) => {
                        if let Some(ColorOrVarType::Var(v)) = &color_or_var.ColorOrVarType {
                            bindings.push(VariableBinding {
                                var_id: v.id.clone(),
                                target_field: BindingTarget::BackgroundColor { index: bg_index },
                            });
                            color_or_var.ColorOrVarType =
                                Some(ColorOrVarType::Color(DcColor::default()));
                        }
                    }
                    Some(Background_type::LinearGradient(g)) => {
                        extract_gradient_bindings(&mut g.color_stops, bg_index, &mut bindings);
                    }
                    Some(Background_type::RadialGradient(g)) => {
                        extract_gradient_bindings(&mut g.color_stops, bg_index, &mut bindings);
                    }
                    Some(Background_type::AngularGradient(g)) => {
                        extract_gradient_bindings(&mut g.color_stops, bg_index, &mut bindings);
                    }
                    _ => {}
                }
            }

            // Stroke Colors (iterating all strokes)
            if let Some(stroke) = node_style.stroke.as_mut() {
                for (stroke_index, stroke_bg) in stroke.strokes.iter_mut().enumerate() {
                    if let Some(Background_type::Solid(ref mut color_or_var)) =
                        stroke_bg.background_type
                    {
                        if let Some(ColorOrVarType::Var(v)) = &color_or_var.ColorOrVarType {
                            bindings.push(VariableBinding {
                                var_id: v.id.clone(),
                                target_field: BindingTarget::StrokeColor(stroke_index),
                            });
                            color_or_var.ColorOrVarType =
                                Some(ColorOrVarType::Color(DcColor::default()));
                        }
                    }
                }
            }
        }
    }
    SquooshComponentOverrides {
        style: override_value.style.as_ref().map(StyleOverride::from),
        drawable: override_value.view_data.as_ref().map(Drawable::from),
        variable_bindings: bindings,
        custom_timeline,
        animation_override,
    }
}

/// Extracts variable bindings from the View and patches variable references with defaults.
fn extract_variable_bindings(view: &mut View) -> Vec<VariableBinding> {
    let mut bindings = Vec::new();

    if let Some(style) = view.style.as_mut() {
        if let Some(node_style) = style.node_style.as_mut() {
            // Text Color
            if let Some(font_color) = node_style.font_color.as_mut() {
                if let Some(Background_type::Solid(ref mut color_or_var)) =
                    font_color.background_type
                {
                    if let Some(ColorOrVarType::Var(v)) = &color_or_var.ColorOrVarType {
                        bindings.push(VariableBinding {
                            var_id: v.id.clone(),
                            target_field: BindingTarget::TextColor,
                        });
                        // Patch with transparent
                        color_or_var.ColorOrVarType =
                            Some(ColorOrVarType::Color(DcColor::default()));
                    }
                }
            }

            // Font Size
            if let Some(font_size) = node_style.font_size.as_mut() {
                if let Some(NumOrVarType::Var(v)) = &font_size.NumOrVarType {
                    bindings.push(VariableBinding {
                        var_id: v.id.clone(),
                        target_field: BindingTarget::FontSize,
                    });
                    // Patch with 0.0
                    font_size.NumOrVarType = Some(NumOrVarType::Num(0.0));
                }
            }

            // Font Weight
            if let Some(font_weight) = node_style.font_weight.as_mut() {
                if let Some(weight) = font_weight.weight.as_mut() {
                    if let Some(NumOrVarType::Var(v)) = &weight.NumOrVarType {
                        bindings.push(VariableBinding {
                            var_id: v.id.clone(),
                            target_field: BindingTarget::FontWeight,
                        });
                        // Patch with 400.0 (Normal)
                        weight.NumOrVarType = Some(NumOrVarType::Num(400.0));
                    }
                }
            }

            // Backgrounds
            for (bg_index, background) in node_style.backgrounds.iter_mut().enumerate() {
                match background.background_type.as_mut() {
                    Some(Background_type::Solid(color_or_var)) => {
                        if let Some(ColorOrVarType::Var(v)) = &color_or_var.ColorOrVarType {
                            bindings.push(VariableBinding {
                                var_id: v.id.clone(),
                                target_field: BindingTarget::BackgroundColor { index: bg_index },
                            });
                            // Patch with fallback if available
                            let fallback = v.fallback.clone().into_option().unwrap_or_default();
                            color_or_var.ColorOrVarType = Some(ColorOrVarType::Color(fallback));
                        }
                    }
                    Some(Background_type::LinearGradient(g)) => {
                        extract_gradient_bindings(&mut g.color_stops, bg_index, &mut bindings);
                    }
                    Some(Background_type::RadialGradient(g)) => {
                        extract_gradient_bindings(&mut g.color_stops, bg_index, &mut bindings);
                    }
                    Some(Background_type::AngularGradient(g)) => {
                        extract_gradient_bindings(&mut g.color_stops, bg_index, &mut bindings);
                    }
                    _ => {}
                }
            }

            // Stroke Colors (iterating all strokes)
            if let Some(stroke) = node_style.stroke.as_mut() {
                for (stroke_index, stroke_bg) in stroke.strokes.iter_mut().enumerate() {
                    if let Some(Background_type::Solid(ref mut color_or_var)) =
                        stroke_bg.background_type
                    {
                        if let Some(ColorOrVarType::Var(v)) = &color_or_var.ColorOrVarType {
                            bindings.push(VariableBinding {
                                var_id: v.id.clone(),
                                target_field: BindingTarget::StrokeColor(stroke_index),
                            });
                            color_or_var.ColorOrVarType =
                                Some(ColorOrVarType::Color(DcColor::default()));
                        }
                    }
                }
            }
        }
    }

    // Corner Radii
    if let Some(view_data) = view.data.as_mut() {
        if let Some(View_data_type::Container(c)) = &mut view_data.view_data_type {
            if let Some(shape_wrapper) = c.shape.as_mut() {
                if let Some(shape) = shape_wrapper.shape.as_mut() {
                    match shape {
                        ViewShapeType::RoundRect(rr) => {
                            for (index, radius) in rr.corner_radii.iter_mut().enumerate() {
                                if let Some(NumOrVarType::Var(v)) = &radius.NumOrVarType {
                                    bindings.push(VariableBinding {
                                        var_id: v.id.clone(),
                                        target_field: BindingTarget::CornerRadius(index),
                                    });
                                    radius.NumOrVarType = Some(NumOrVarType::Num(v.fallback));
                                }
                            }
                        }
                        ViewShapeType::VectorRect(vr) => {
                            for (index, radius) in vr.corner_radii.iter_mut().enumerate() {
                                if let Some(NumOrVarType::Var(v)) = &radius.NumOrVarType {
                                    bindings.push(VariableBinding {
                                        var_id: v.id.clone(),
                                        target_field: BindingTarget::CornerRadius(index),
                                    });
                                    radius.NumOrVarType = Some(NumOrVarType::Num(v.fallback));
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    bindings
}

fn extract_gradient_bindings(
    stops: &mut [dc_bundle::background::background::ColorStop],
    bg_index: usize,

    bindings: &mut Vec<VariableBinding>,
) {
    for (stop_index, stop) in stops.iter_mut().enumerate() {
        if let Some(ref mut color_or_var) = stop.color.as_mut() {
            if let Some(ColorOrVarType::Var(v)) = &color_or_var.ColorOrVarType {
                bindings.push(VariableBinding {
                    var_id: v.id.clone(),
                    target_field: BindingTarget::GradientStopColor {
                        background_index: bg_index,
                        stop_index,
                    },
                });
                let fallback = v.fallback.clone().into_option().unwrap_or_default();
                color_or_var.ColorOrVarType = Some(ColorOrVarType::Color(fallback));
            }
        }
    }
}

/// Resolves and pairs each child of a SquooshView with its effective render customization.
pub fn get_customized_children<'a, T: Customized>(
    view: &'a SquooshView,
    view_customization: Option<&'a T>,
) -> impl Iterator<Item = (&'a SquooshView, Option<&'a RenderCustomizations>)> {
    let item_customizations = view_customization
        .and_then(|cust| cust.get_list_customization())
        .map(|list_customization| list_customization.items());

    view.children().iter().enumerate().map(move |(index, child)| {
        let render_customization = item_customizations
            .and_then(|items| items.get(index))
            .map(|list_item| list_item.render_customization());

        (child, render_customization)
    })
}

fn build_property_lookup(
    map: &std::collections::HashMap<String, dc_bundle::animationspec::CustomTimeline>,
) -> dc_squoosh_animation::PropertyLookup {
    let mut temp_timelines: std::collections::HashMap<String, dc_squoosh_animation::NodeTimelines> =
        std::collections::HashMap::new();

    for (key, timeline) in map {
        // Clean custom keys identically to PropertyLookup::from_map
        let mut clean_key = key.as_str();
        if let Some(custom_idx) = clean_key.find("-custom-") {
            clean_key = &clean_key[0..custom_idx];
        }

        if let Some((node, prop)) = clean_key.rsplit_once('-') {
            let property = prop.parse::<dc_squoosh_animation::AnimatableProperty>().unwrap();
            let parsed_timeline = dc_squoosh_animation::ParsedTimelineData::from(timeline.clone());
            temp_timelines.entry(node.to_string()).or_default().insert(property, parsed_timeline);
        }
    }

    let mut timelines = std::collections::HashMap::new();
    for (k, v) in temp_timelines {
        timelines.insert(k, std::sync::Arc::new(v));
    }

    dc_squoosh_animation::PropertyLookup { timelines }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawable::style_bindings::BindingTarget;
    use crate::testing::create_test_view;
    use customizations::render_customizations::{
        DisplayState, RenderCustomization, RenderCustomizations,
    };
    use dc_bundle::background::background::Background_type;
    use dc_bundle::background::Background;
    use dc_bundle::node_style::NodeStyle;
    use dc_bundle::path::Stroke;
    use dc_bundle::variable::color_or_var::{ColorOrVarType, ColorVar};
    use dc_bundle::variable::num_or_var::{NumOrVarType, NumVar};
    use dc_bundle::variable::{ColorOrVar, NumOrVar};
    use dc_bundle::view::view::RenderMethod;
    use dc_bundle::view::view_data::Container;
    use dc_bundle::view::view_data::View_data_type;
    use dc_bundle::view::{ComponentInfo, ComponentOverrides};
    use dc_bundle::view_shape::view_shape::{RoundRect, Shape as ViewShapeType};
    use dc_bundle::view_shape::ViewShape;
    use protobuf::MessageField;
    use std::collections::HashMap;

    #[test]
    fn test_basic_view_conversion() {
        let view = create_test_view("TestView", 123);
        let replacements = HashMap::new();
        let customizations = RenderCustomizations::default();
        let squoosh_view =
            to_squoosh_view(&mut view.clone(), &replacements, &customizations, &None);

        assert_eq!(squoosh_view.node_name(), "TestView");
        assert_eq!(squoosh_view.unique_id(), 123);
        assert!(squoosh_view.variant().is_none());
    }

    #[test]
    fn test_override_replacements() {
        let view = create_test_view("VariantView", 456);
        let mut replacements = HashMap::new();
        replacements.insert(456, "OriginalView".to_string());
        let customizations = RenderCustomizations::default();

        let squoosh_view =
            to_squoosh_view(&mut view.clone(), &replacements, &customizations, &None);

        assert_eq!(squoosh_view.node_name(), "OriginalView");
        assert_eq!(squoosh_view.variant(), &Some("VariantView".to_string()));
    }

    #[test]
    fn test_component_info_extraction() {
        let mut view = create_test_view("ComponentInstance", 789);
        let mut info = ComponentInfo {
            id: "comp-id".to_string(),
            name: "CompName".to_string(),
            component_set_name: "CompSet".to_string(),
            ..Default::default()
        };

        let mut override_val = ComponentOverrides::default();
        // Add a fully populated style to the override to verify deep conversion
        // We can reuse the valid style from the view for simplicity
        let override_style = view.style.as_ref().unwrap().clone();
        override_val.style = MessageField::some(override_style);

        info.overrides_table.insert("ChildNode".to_string(), override_val);
        view.component_info = MessageField::some(info);

        let replacements = HashMap::new();
        let customizations = RenderCustomizations::default();

        let squoosh_view =
            to_squoosh_view(&mut view.clone(), &replacements, &customizations, &None);

        let extracted_info = squoosh_view.component_info().expect("Component info missing");
        assert_eq!(extracted_info.id, "comp-id");
        assert_eq!(extracted_info.name, "CompName");
        assert_eq!(extracted_info.component_set_name, "CompSet");
        assert!(extracted_info.overrides_table.contains_key("ChildNode"));
    }

    #[test]
    fn test_variable_bindings_text_style() {
        let mut view = create_test_view("TextView", 1);
        let node_style = NodeStyle {
            // Text Color
            font_color: MessageField::some(dc_bundle::background::Background {
                background_type: Some(Background_type::Solid(ColorOrVar {
                    ColorOrVarType: Some(ColorOrVarType::Var(ColorVar {
                        id: "text_color_var".to_string(),
                        ..Default::default()
                    })),
                    ..Default::default()
                })),
                ..Default::default()
            }),

            // Font Size
            font_size: MessageField::some(NumOrVar {
                NumOrVarType: Some(NumOrVarType::Var(NumVar {
                    id: "font_size_var".to_string(),
                    ..Default::default()
                })),
                ..Default::default()
            }),
            ..Default::default()
        };

        view.style.as_mut().unwrap().node_style = MessageField::some(node_style);

        let bindings = extract_variable_bindings(&mut view);

        assert!(bindings
            .iter()
            .any(|b| b.var_id == "text_color_var" && b.target_field == BindingTarget::TextColor));
        assert!(bindings
            .iter()
            .any(|b| b.var_id == "font_size_var" && b.target_field == BindingTarget::FontSize));
    }

    #[test]
    fn test_variable_bindings_backgrounds() {
        let mut view = create_test_view("BgView", 2);
        let node_style = NodeStyle {
            // Solid Background at index 0
            backgrounds: vec![dc_bundle::background::Background {
                background_type: Some(Background_type::Solid(ColorOrVar {
                    ColorOrVarType: Some(ColorOrVarType::Var(ColorVar {
                        id: "bg_color_var".to_string(),
                        ..Default::default()
                    })),
                    ..Default::default()
                })),
                ..Default::default()
            }],
            ..Default::default()
        };

        view.style.as_mut().unwrap().node_style = MessageField::some(node_style);
        let bindings = extract_variable_bindings(&mut view);

        assert!(bindings.iter().any(|b| b.var_id == "bg_color_var"
            && b.target_field == BindingTarget::BackgroundColor { index: 0 }));
    }

    #[test]
    fn test_variable_bindings_corner_radius() {
        let mut view = create_test_view("RoundView", 3);
        let mut container_data = Container::default();
        let mut shape = ViewShape::default();
        let mut round_rect = RoundRect::default();

        // Top-Left radius (index 0)
        round_rect.corner_radii.push(NumOrVar {
            NumOrVarType: Some(NumOrVarType::Var(NumVar {
                id: "radius_tl_var".to_string(),
                ..Default::default()
            })),
            ..Default::default()
        });
        // Others default
        round_rect.corner_radii.push(NumOrVar::default());
        round_rect.corner_radii.push(NumOrVar::default());
        round_rect.corner_radii.push(NumOrVar::default());

        shape.shape = Some(ViewShapeType::RoundRect(round_rect));
        container_data.shape = MessageField::some(shape);

        view.data = MessageField::some(dc_bundle::view::ViewData {
            view_data_type: Some(View_data_type::Container(container_data)),
            ..Default::default()
        });

        let bindings = extract_variable_bindings(&mut view);

        assert!(bindings.iter().any(
            |b| b.var_id == "radius_tl_var" && b.target_field == BindingTarget::CornerRadius(0)
        ));
    }

    #[test]
    fn test_extract_variable_bindings_multiple_strokes() {
        // Create a View with two strokes, both with variable bindings
        let mut view = create_test_view("StrokeView", 4);
        let mut node_style = NodeStyle::default();

        // Stroke 1: Red variable
        let stroke1 = Background {
            background_type: Some(Background_type::Solid(ColorOrVar {
                ColorOrVarType: Some(ColorOrVarType::Var(ColorVar {
                    id: "stroke_color_1".to_string(),
                    ..Default::default()
                })),
                ..Default::default()
            })),
            ..Default::default()
        };

        // Stroke 2: Blue variable
        let stroke2 = Background {
            background_type: Some(Background_type::Solid(ColorOrVar {
                ColorOrVarType: Some(ColorOrVarType::Var(ColorVar {
                    id: "stroke_color_2".to_string(),
                    ..Default::default()
                })),
                ..Default::default()
            })),
            ..Default::default()
        };

        let mut stroke = Stroke::default();
        stroke.strokes.push(stroke1);
        stroke.strokes.push(stroke2);

        node_style.stroke = MessageField::some(stroke);
        view.style.as_mut().unwrap().node_style = MessageField::some(node_style);

        // Run extraction
        let bindings = extract_variable_bindings(&mut view);

        // Verify bindings
        assert_eq!(bindings.len(), 2);
        let binding1 = bindings.iter().find(|b| b.var_id == "stroke_color_1").unwrap();
        assert_eq!(binding1.target_field, BindingTarget::StrokeColor(0));
        let binding2 = bindings.iter().find(|b| b.var_id == "stroke_color_2").unwrap();
        assert_eq!(binding2.target_field, BindingTarget::StrokeColor(1));
    }

    #[test]
    fn test_pixel_perfect_rendering() {
        let mut view = create_test_view("PixelView", 5);
        view.render_method = RenderMethod::RENDER_METHOD_PIXEL_PERFECT.into();

        // Modify the existing valid node style
        let node_style = view.style.as_mut().unwrap().node_style.as_mut().unwrap();

        // Add an image background
        let bg = Background {
            background_type: Some(Background_type::Image(
                dc_bundle::background::background::Image::default(),
            )),
            ..Default::default()
        };
        node_style.backgrounds.push(bg);

        // Customizations: Visible = false (should set opacity to 0)
        let mut customizations = RenderCustomizations::default();
        let custom = RenderCustomization::Display(DisplayState::Invisible);
        customizations.set("PixelView".to_string(), custom);

        let squoosh_view = to_squoosh_view(&mut view, &HashMap::new(), &customizations, &None);

        let style = squoosh_view.style();
        // The image background should be the last one added
        if let crate::drawable::style::Background::Image { render_method, opacity, .. } =
            style.background.last().unwrap()
        {
            assert_eq!(*render_method, crate::drawable::style::RenderMethod::PixelPerfect);
            assert_eq!(*opacity, 0.0);
        } else {
            panic!("Expected Image background");
        }
    }

    #[test]
    fn test_variant_animation_spec_synthetic_overrides() {
        use crate::testing::create_test_view;
        use customizations::render_customizations::RenderCustomizations;
        use dc_bundle::animationspec::animation_override::Animation_override as DcAnimationOverrideType;
        use dc_bundle::animationspec::animations::Type as DcAnimationType;
        use dc_bundle::animationspec::{
            AnimationOverride, AnimationSpec as DcAnimationSpec, SmoothAnimation,
        };
        use harry_animation::animations::Animations as HarryAnimations;
        use protobuf::MessageField;
        use std::collections::HashMap;

        let mut view = create_test_view("VariantView", 10);

        // Set up component info
        let component_info = dc_bundle::view::ComponentInfo {
            id: "comp_id".to_string(),
            name: "Property 1=Variant2".to_string(),
            component_set_name: "ComponentOne".to_string(),
            ..Default::default()
        };
        view.component_info = MessageField::some(component_info);

        // Set up animation override in style
        let mut anim_override = AnimationOverride::default();
        let mut spec = DcAnimationSpec::default();

        // Add a smooth animation with non-default duration
        let mut smooth = SmoothAnimation::default();
        let duration =
            protobuf::well_known_types::duration::Duration { seconds: 2, ..Default::default() };
        smooth.duration = MessageField::some(duration);

        let animation = dc_bundle::animationspec::Animations {
            type_: Some(DcAnimationType::Smooth(smooth)),
            ..Default::default()
        };
        spec.animation = MessageField::some(animation);

        // Add dummy custom keyframe data to trigger synthesis
        let custom_timeline = dc_bundle::animationspec::CustomTimeline::default();
        spec.custom_keyframe_data.insert("Rectangle 1-X".to_string(), custom_timeline);

        anim_override.animation_override = Some(DcAnimationOverrideType::Custom(spec));
        view.style.as_mut().unwrap().node_style.as_mut().unwrap().animation_override =
            MessageField::some(anim_override);

        // Run conversion
        let squoosh_view =
            to_squoosh_view(&mut view, &HashMap::new(), &RenderCustomizations::default(), &None);

        // Verify that the synthesized override has the animation spec!
        let binding = squoosh_view.component_info();
        let info = binding.as_ref().expect("Expected component info");
        let overrides = info
            .overrides_table
            .get("Property 1=Variant2")
            .expect("Expected overrides for variant");

        let anim_override = overrides
            .animation_override
            .as_ref()
            .expect("Expected animation override in overrides");
        if let customizations::AnimationOverride::Custom(anim_spec) = anim_override {
            if let HarryAnimations::Smooth(s) = &anim_spec.animation {
                let expected_smooth = harry_animation::smooth_animation::SmoothAnimation::new(
                    std::time::Duration::from_secs(2),
                    harry_animation::api::RepeatType::NoRepeat,
                    harry_animation::smooth_animation::Easing::linear(),
                );
                assert_eq!(s, &expected_smooth);
            } else {
                panic!("Expected smooth animation");
            }
        }
    }

    #[test]
    fn test_convert_animation_matrix_override() {
        use crate::testing::create_test_view;
        use dc_bundle::animationspec::animation_override::Animation_override as DcAnimationOverrideType;
        use dc_bundle::animationspec::AnimationOverride as DcAnimationOverride;
        use protobuf::MessageField;

        let mut view = create_test_view("ComponentOne", 100);

        let transition = dc_bundle::animationspec::TransitionSpec {
            source_variant: "state=P".to_string(),
            target_variant: "state=D".to_string(),
            animation_name: "FastSwitch".to_string(),
            ..Default::default()
        };
        let matrix = dc_bundle::animationspec::AnimationMatrix {
            transitions: vec![transition],
            ..Default::default()
        };
        let anim_override = DcAnimationOverride {
            animation_override: Some(DcAnimationOverrideType::Matrix(matrix)),
            ..Default::default()
        };
        view.style.as_mut().unwrap().node_style.as_mut().unwrap().animation_override =
            MessageField::some(anim_override);

        let mut override_val =
            ComponentOverrides { style: view.style.clone(), ..Default::default() };

        let converted = convert_component_overrides(&mut override_val);
        assert!(converted.animation_override.is_some());
        if let Some(customizations::AnimationOverride::Matrix(m)) = converted.animation_override {
            assert_eq!(m.transitions.len(), 1);
            assert_eq!(m.transitions[0].source_variant, "state=P");
            assert_eq!(m.transitions[0].target_variant, "state=D");
            assert_eq!(m.transitions[0].animation_name.as_ref(), "FastSwitch");
        } else {
            panic!("Expected Matrix animation override");
        }
    }
}
