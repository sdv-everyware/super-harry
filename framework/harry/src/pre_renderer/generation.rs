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

use crate::pre_renderer::meters::{
    maybe_get_arc_meter, maybe_get_progress_meter, maybe_get_progress_vector,
    maybe_get_rotation_meter,
};
use crate::pre_renderer::PreRenderer;
use customizations::render_customizations::RenderCustomizations;
use customizations::Customized;
use display_list::ClipRegion;
use display_list::DisplayList;
use display_list::DisplayListEntry;
use display_list::{DisplayListAppearance, MaskLayer};
use har_platform_api::error::Error;
use squoosh::drawable::bounds::Rect;
use squoosh::drawable::drawable::Drawable;
use squoosh::drawable::layout::Dimension;
use squoosh::drawable::shape::Shape;
use squoosh::drawable::style::MeterData;
use squoosh::drawable::style::Overflow;
use squoosh::drawable::style::StrokeAlign;
use squoosh::drawable::style::StrokeWeight;
use squoosh::drawable::style::Style;
use squoosh::drawable::transform::Transform;
use squoosh::transform::DecomposedMatrix2D;
use squoosh::view::SquooshView;

/// Helper macro to conditionally include a name in DisplayListEntry.
/// The name is included if `_override` is true, if debug assertions are enabled or
/// if the "force-include-dl-names" feature is enabled.
macro_rules! get_name {
    ($allocator:expr, $name:expr_2021, $override:expr_2021) => {
        if $override || cfg!(debug_assertions) || cfg!(feature = "force-include-dl-names") {
            let name_str = $name;
            let allocated = $allocator.alloc_str(name_str.as_ref()).unwrap_or("");
            Some(std::borrow::Cow::Borrowed(allocated))
        } else {
            None
        }
    };
}

/// Epsilon value for floating point comparisons to account for rounding errors.
const LAYOUT_EPSILON: f32 = 0.001;

impl<'a> PreRenderer<'a> {
    /// Converts a resolved `SquooshView` tree into a linear list of `DisplayListEntry`
    /// instructions.
    ///
    /// This method traverses the view tree and produces the low-level drawing commands
    /// required to render the scene. It handles transformations, clipping, and drawing
    /// of shapes and text.
    ///
    /// # Arguments
    ///
    /// * `dl` - The DisplayList to append DisplayListEntry instructions to.
    /// * `view` - The root of the `SquooshView` tree to generate instructions for.
    /// * `parent_absolute_bounds` - The absolute bounds of the parent node (used for calculating
    ///   absolute positions). None for the root.
    pub fn generate_dl<'bump>(
        &mut self,
        dl: &mut DisplayList<'bump>,
        view: &SquooshView,
        parent_absolute_bounds: Option<Rect>,
        allocator: &mut rustutils::bump::Bump<'bump>,
    ) -> Result<(), rustutils::bump::AllocError> {
        self.generate_dl_recursive(
            dl,
            view,
            None,
            &self.customizations.clone(),
            0,
            parent_absolute_bounds,
            allocator,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn generate_dl_recursive<'bump>(
        &mut self,
        dl: &mut DisplayList<'bump>,
        view: &SquooshView,
        parent: Option<&SquooshView>,
        customizations: &RenderCustomizations,
        level: i32,
        parent_absolute_bounds: Option<Rect>,
        allocator: &mut rustutils::bump::Bump<'bump>,
    ) -> Result<(), rustutils::bump::AllocError> {
        let view_name = view.node_name();
        let Some(bounds) = view.layout_params().bounds().copied() else {
            log::warn!("Node {} has no layout bounds. Skipping render.", view_name);
            return Ok(());
        };

        let view_customization = customizations.get(view_name);
        // When a view is not visible, avoid
        // - calculating anything about the view including bounds, meter, customizations, etc..
        // - drawing it, its masks and children.
        // , but only if the opacity is also zero
        let node_visible = view_customization.get_visibility().unwrap_or(true);
        // the style of this frame: customizations and animation applied
        let style = view.drawn_style();
        let node_opacity = view_customization.get_opacity().unwrap_or(style.opacity);
        let should_render_subtree = node_visible
            && node_opacity > 0.0
            && style.layout.display != squoosh::drawable::layout::Display::None;

        if !should_render_subtree {
            return Ok(());
        }

        // We provide lots of debug information during display list build.
        // To view this information run at log level `trace`.
        log::trace!("generate_dl ---> Node Name: {}", view_name);
        log::trace!("  bounds: {:?}", bounds);

        // Where the node is drawn: its layout position, or a NodePositionOverride in its place.
        let (x, y) = match view_customization.get_node_position_override() {
            Some(position_override) => {
                (position_override.x().unwrap_or(bounds.x), position_override.y().unwrap_or(bounds.y))
            }
            None => (bounds.x, bounds.y),
        };

        // Calculate the absolute bounds of the node, at the position it is drawn at, so a
        // moved node is also hit-tested where it is seen (InteractionHelper uses these).
        let absolute_bounds = {
            let mut bounds = bounds;
            bounds.x = x;
            bounds.y = y;
            if let Some(parent_bounds) = parent_absolute_bounds {
                bounds.x += parent_bounds.x;
                bounds.y += parent_bounds.y;
            }
            bounds
        };

        // Entries to be appended trailing the rest of the current view (added in
        // LIFO order).
        let mut trailing_entries = Vec::new();

        // Start by pushing the a transform for the view, so that it applies to
        // any element and sub-element. This transform is matched by a PopTransform
        // call at the end of the visit-function.
        //
        // The transform consists of the view's style transform (if any) concatenated
        // with the position specified by the dynamic layout.
        // A NodePositionOverride customization replaces the layout position (x, y above).
        let bounds_matrix = Transform::make_translate(x, y, 0.0);
        let matrix = if let Some(transform) = &style.transform {
            log::trace!("  transform: {:?}", DecomposedMatrix2D::from(transform.clone()));
            transform.clone() * bounds_matrix
        } else {
            bounds_matrix
        };

        // We provide lots of debug information during display list build.
        log::trace!("PUSH transform3D: {:?} at level {}.", matrix.clone(), level);
        dl.push(DisplayListEntry {
            bounds,
            absolute_bounds,
            appearance: DisplayListAppearance::PushTransform3D { transform: matrix.clone(), level },
            name: get_name!(allocator, format!("{}_PushTransform", view_name), false),
            interactive: false,
        });
        trailing_entries.push(DisplayListEntry {
            bounds,
            absolute_bounds,
            appearance: DisplayListAppearance::PopTransform3D { level },
            name: get_name!(allocator, format!("{}_PopTransform", view_name), false),
            interactive: false,
        });

        // Check for a rotation-style meter customization here.
        if let Some(xform) = maybe_get_rotation_meter(style, view_customization) {
            dl.push(DisplayListEntry {
                bounds,
                absolute_bounds,
                appearance: DisplayListAppearance::PushTransform3D { transform: xform, level },
                name: get_name!(
                    allocator,
                    format!("{}_RotationMeterPushTransform", view_name),
                    false
                ),
                interactive: false,
            });
            trailing_entries.push(DisplayListEntry {
                bounds,
                absolute_bounds,
                appearance: DisplayListAppearance::PopTransform3D { level },
                name: get_name!(
                    allocator,
                    format!("{}_RotationMeterPopTransform", view_name),
                    false
                ),
                interactive: false,
            });
        }

        // Look for a progress meter or indicator customization.
        let override_rect = if parent.is_some() {
            maybe_get_progress_meter(style, view_customization)
        } else {
            None
        };

        // If a progress meter customization is present, we may need to cancel out
        // the starting y coordinate from the bounds that are set by the default
        // state of the meter (e.g.: if you create a meter and set it to 60% in
        // the plugin, the bounds of the meter will be set according to that value
        // here, and we need to cancel that out, so that the y coordinate of the
        // meter rectangle ends up at the right place).
        let is_vertical_meter = match &style.meter_data {
            Some(MeterData::ProgressBar { is_vertical, .. }) => *is_vertical,
            Some(MeterData::ProgressMarker { is_vertical, .. }) => *is_vertical,
            _ => false,
        };

        if override_rect.is_some() && is_vertical_meter {
            let xform = Transform::make_translate(0.0, -bounds.y, 0.0);
            dl.push(DisplayListEntry {
                bounds,
                absolute_bounds,
                appearance: DisplayListAppearance::PushTransform3D { transform: xform, level },
                name: get_name!(
                    allocator,
                    format!("{}_ProgressMeterPushTransform", view_name),
                    false
                ),
                interactive: false,
            });
            trailing_entries.push(DisplayListEntry {
                bounds,
                absolute_bounds,
                appearance: DisplayListAppearance::PopTransform3D { level },
                name: get_name!(
                    allocator,
                    format!("{}_ProgressMeterPopTransform", view_name),
                    false
                ),
                interactive: false,
            });
        }
        // Only visible items are interactive. When a node becomes invisible, might still animate
        // its opacity towards zero, but it should be already not interactive.
        let interactive = node_visible && view_customization.is_interactive().unwrap_or_default();

        // Try to generate a display list entry for this view's drawable data
        // (if any).
        match view.drawn_drawable() {
            Drawable::Shape { shape } => {
                // Shadow the original shape.
                log::trace!("DL: Shape name \"{}\", shape: {:?}", view_name, &shape);

                match &shape {
                    Shape::Rect { .. } => {
                        log::trace!("DL: Rect name \"{}\"", view_name);
                        let rect = if let Some(progress) = &override_rect {
                            Rect {
                                x: progress.x,
                                y: progress.y,
                                width: progress.width,
                                height: progress.height,
                            }
                        } else {
                            Rect {
                                x: 0.0,
                                y: 0.0,
                                width: bounded_width(style).unwrap_or(bounds.width),
                                height: bounded_height(style).unwrap_or(bounds.height),
                            }
                        };

                        dl.push(DisplayListEntry {
                            bounds,
                            absolute_bounds,
                            appearance: DisplayListAppearance::Rect { style: style.clone(), rect },
                            name: get_name!(allocator, view_name, interactive),
                            interactive,
                        });

                        if matches!(style.overflow, Overflow::Hidden) {
                            dl.push(DisplayListEntry {
                                bounds,
                                absolute_bounds,
                                appearance: DisplayListAppearance::PushClipRegion {
                                    clip_region: rectangular_clip_region(shape, &rect, style)
                                        .unwrap(),
                                    level: 0,
                                },
                                name: get_name!(
                                    allocator,
                                    format!("{}_PushClipRegion", view_name),
                                    false
                                ),
                                interactive: false,
                            });
                            trailing_entries.push(pop_clip_region(view_name, level, allocator));
                        }

                        if let Some(image_desc) = view_customization.get_image_content() {
                            dl.push(DisplayListEntry {
                                bounds,
                                absolute_bounds,
                                appearance: display_list::DisplayListAppearance::Image {
                                    name: image_desc.id,
                                    width: image_desc.width,
                                    height: image_desc.height,
                                    fill: true,
                                    opacity: view
                                        .layout_params()
                                        .opacity()
                                        .cloned()
                                        .unwrap_or(style.opacity),
                                },
                                name: get_name!(allocator, view_name, interactive),
                                interactive,
                            });
                        }

                        if let Some(external_image_content) =
                            view_customization.get_external_image_content()
                        {
                            let tag_allocated =
                                allocator.alloc_str(&external_image_content.tag).unwrap_or("");
                            dl.push(DisplayListEntry {
                                bounds,
                                absolute_bounds,
                                appearance: DisplayListAppearance::ExternalImage {
                                    tag: std::borrow::Cow::Borrowed(tag_allocated),
                                    rect,
                                    opacity: view
                                        .layout_params()
                                        .opacity()
                                        .cloned()
                                        .unwrap_or(style.opacity),
                                },
                                name: get_name!(allocator, view_name, interactive),
                                interactive,
                            });
                        };
                    }
                    Shape::Arc {
                        paths,
                        strokes,
                        stroke_cap,
                        start_degrees,
                        sweep_degrees,
                        inner_radius,
                        corner_radius,
                        ..
                    } => {
                        log::trace!(
                            "DL: Arc \"{}\" start angle: {} sweep_angle: {} \
                            inner_radius: {} corner_radius: {}",
                            &view_name,
                            start_degrees,
                            sweep_degrees,
                            inner_radius,
                            corner_radius
                        );

                        // See if there is a meter customization on this arc.
                        if let Some(arc_meter) = maybe_get_arc_meter(
                            view.drawn_style(),
                            view_customization,
                            stroke_cap,
                            *inner_radius,
                        ) {
                            // Add an entry for the customized arc.
                            dl.push(DisplayListEntry {
                                bounds,
                                absolute_bounds,
                                appearance: arc_meter,
                                name: get_name!(allocator, view_name, interactive),
                                interactive,
                            });
                        } else {
                            // Add an entry for the ordinary arc with the
                            // precomputed stroke and fill paths.
                            dl.push(DisplayListEntry {
                                bounds,
                                absolute_bounds,
                                appearance: DisplayListAppearance::Arc {
                                    path: paths.clone(),
                                    stroke: strokes.clone(),
                                    stroke_cap: *stroke_cap,
                                    start_angle_degrees: *start_degrees,
                                    sweep_angle_degrees: *sweep_degrees,
                                    inner_radius: *inner_radius,
                                    corner_radius: *corner_radius,
                                    style: style.clone(),
                                },
                                name: get_name!(allocator, view_name, interactive),
                                interactive,
                            });
                        }
                    }
                    Shape::Path { paths, strokes, .. } => {
                        log::trace!("DL Path name:\"{}\"", &view_name);

                        let (path, stroke) =
                            maybe_get_progress_vector(style, view_customization, paths, strokes)
                                .unwrap_or((paths.clone(), strokes.clone()));

                        dl.push(DisplayListEntry {
                            bounds,
                            absolute_bounds,
                            appearance: DisplayListAppearance::Path {
                                path,
                                stroke,
                                style: style.clone(),
                            },
                            name: get_name!(allocator, view_name, interactive),
                            interactive,
                        });

                        if matches!(style.overflow, Overflow::Hidden) {
                            dl.push(DisplayListEntry {
                                bounds,
                                absolute_bounds,
                                appearance: DisplayListAppearance::PushClipRegion {
                                    clip_region: ClipRegion::Path {
                                        path: paths.clone(),
                                        stroke: strokes.clone(),
                                        style: style.clone(),
                                    },
                                    level,
                                },
                                name: get_name!(
                                    allocator,
                                    format!("{}_PushClipRegion", view_name),
                                    false
                                ),
                                interactive: false,
                            });
                            trailing_entries.push(pop_clip_region(view_name, level, allocator));
                        }
                    }
                    Shape::RoundRect { corner_radii, corner_smoothing, .. } => {
                        log::trace!(
                            "DL: RoundRect name: \"{}\" corner_radius: {:?} corner_smoothing: {}",
                            &view_name,
                            &corner_radii,
                            corner_smoothing,
                        );

                        let rect = if let Some(progress) = &override_rect {
                            Rect {
                                x: progress.x,
                                y: progress.y,
                                width: progress.width,
                                height: progress.height,
                            }
                        } else {
                            Rect {
                                x: 0.0,
                                y: 0.0,
                                width: bounded_width(style).unwrap_or(bounds.width),
                                height: bounded_height(style).unwrap_or(bounds.height),
                            }
                        };

                        dl.push(DisplayListEntry {
                            bounds,
                            absolute_bounds,
                            appearance: DisplayListAppearance::RoundedRect {
                                corner_radius: *corner_radii,
                                corner_smoothing: *corner_smoothing,
                                style: style.clone(),
                                rect,
                            },
                            name: get_name!(allocator, view_name, interactive),
                            interactive,
                        });

                        if matches!(style.overflow, Overflow::Hidden) {
                            dl.push(DisplayListEntry {
                                bounds,
                                absolute_bounds,
                                appearance: DisplayListAppearance::PushClipRegion {
                                    clip_region: rectangular_clip_region(shape, &rect, style)
                                        .unwrap(),
                                    level,
                                },
                                name: get_name!(
                                    allocator,
                                    format!("{}_PushClipRegion", view_name),
                                    false
                                ),
                                interactive: false,
                            });
                            trailing_entries.push(pop_clip_region(view_name, level, allocator));
                        }
                    }
                    Shape::VectorRect { paths, strokes, corner_radii, .. } => {
                        log::trace!(
                            "DL: VectorRect name: \"{}\" corner_radius: {:?}. Path: {:?}",
                            &view_name,
                            corner_radii,
                            paths,
                        );
                        if let Some(progress) = &override_rect {
                            // Override the VectorRect with the new rectangle.
                            dl.push(DisplayListEntry {
                                bounds,
                                absolute_bounds,
                                appearance: DisplayListAppearance::RoundedRect {
                                    corner_radius: *corner_radii,
                                    corner_smoothing: 0.0,
                                    style: style.clone(),
                                    rect: Rect {
                                        x: progress.x,
                                        y: progress.y,
                                        width: progress.width,
                                        height: progress.height,
                                    },
                                },
                                name: get_name!(allocator, view_name, interactive),
                                interactive,
                            });
                        } else {
                            dl.push(DisplayListEntry {
                                bounds,
                                absolute_bounds,
                                appearance: DisplayListAppearance::VectorRect {
                                    path: paths.clone(),
                                    stroke: strokes.clone(),
                                    corner_radius: *corner_radii,
                                    style: style.clone(),
                                },
                                name: get_name!(allocator, view_name, interactive),
                                interactive,
                            });
                        }
                    }
                }
            }
            Drawable::Text { content, res_name } => {
                log::trace!("DL: Text name \"{}\", content: {:?}", view_name, content);
                let appearance = self
                    .text_helper
                    .create_text_appearance(view_name, style, &bounds, res_name, content);
                let final_appearance = match appearance {
                    DisplayListAppearance::Text { area, text, style } => {
                        let text_allocated = allocator.alloc_str(text.as_ref())?;
                        DisplayListAppearance::Text {
                            area,
                            text: std::borrow::Cow::Borrowed(text_allocated),
                            style,
                        }
                    }
                    _ => unreachable!("create_text_appearance must return Text"),
                };
                dl.push(DisplayListEntry {
                    bounds,
                    absolute_bounds,
                    appearance: final_appearance,
                    name: get_name!(allocator, view_name, interactive),
                    interactive,
                })
            }
            Drawable::StyledText { content, res_name } => {
                log::trace!("DL: StyledText name \"{}\", content: {:?}", view_name, content);
                let final_appearance = self
                    .text_helper
                    .create_styled_text_appearance(style, &bounds, res_name, content, allocator)?;
                dl.push(DisplayListEntry {
                    bounds,
                    absolute_bounds,
                    appearance: final_appearance,
                    name: get_name!(allocator, view_name, interactive),
                    interactive,
                })
            }
            Drawable::Nothing => {}
        }

        let mut current_mask_layer: Option<String> = None;
        let mask_bounds = Rect::new(0.0, 0.0, bounds.width, bounds.height);

        // Check if this container is a horizontal baseline-aligned auto-layout row.
        let is_baseline_row =
            matches!(style.layout.align_items, squoosh::drawable::layout::AlignItems::Baseline);
        fn find_text_node_and_y(
            v: &squoosh::view::SquooshView,
        ) -> Option<(&squoosh::view::SquooshView, f32)> {
            match v.drawable() {
                squoosh::drawable::drawable::Drawable::Text { .. }
                | squoosh::drawable::drawable::Drawable::StyledText { .. } => Some((v, 0.0)),
                _ => v.children().iter().find_map(|child| {
                    if let Some((t, child_y)) = find_text_node_and_y(child) {
                        let y = child.layout_params().bounds().copied().unwrap_or(Rect::zero()).y;
                        Some((t, y + child_y))
                    } else {
                        None
                    }
                }),
            }
        }
        let mut row_group_shift: f32 = 0.0;
        let mut child_shifts = std::collections::HashMap::new();

        if is_baseline_row {
            // Natively, Taffy aligns mixed text bounding boxes level with the icon box
            // bottom edge. However, Taffy vertically centers the icon box cross-axis,
            // introducing a downward cell displacement coordinate offset (cb.y). To
            // cancel out this cross-axis group offset error dynamically and return the
            // icon top back to y=0.0 (matching Figma designed padding), we calculate
            // the negative displacement magnitude of the graphic node sibling element.
            let mut tallest_shape_height = 0.0;
            let mut matching_shape_y = 0.0;
            for (c, _) in get_customized_children(view, view_customization) {
                if find_text_node_and_y(c).is_none() {
                    let cb = c.layout_params().bounds().copied().unwrap_or(Rect::zero());
                    if cb.height > tallest_shape_height {
                        tallest_shape_height = cb.height;
                        matching_shape_y = cb.y;
                    }
                }
            }
            row_group_shift = -matching_shape_y;

            // If no non-text shapes were found, let's do individual text node baseline alignment.
            if tallest_shape_height <= LAYOUT_EPSILON {
                let mut true_baselines = Vec::new();
                let mut rendered_baselines = Vec::new();
                match self.text_helper.baseline_cache.lock() {
                    Ok(cache) => {
                        for (idx, (c, _)) in
                            get_customized_children(view, view_customization).enumerate()
                        {
                            if let Some((t, child_y)) = find_text_node_and_y(c) {
                                let cb_y =
                                    c.layout_params().bounds().copied().unwrap_or(Rect::zero()).y;
                                let uid = t.unique_id();
                                if let Some(&baseline) = cache.get(&uid) {
                                    let true_baseline_depth = cb_y + child_y + baseline;
                                    true_baselines.push(true_baseline_depth);

                                    let t_bounds =
                                        t.layout_params().bounds().copied().unwrap_or(Rect::zero());
                                    let local_rendered_baseline = match t
                                        .style()
                                        .text_align_vertical
                                    {
                                        // Taffy aligns mixed text node bounding boxes level
                                        // with the shape bottoms at bounds.height.
                                        squoosh::drawable::text::TextAlignVertical::Baseline => {
                                            t_bounds.height
                                        }
                                        _ => baseline,
                                    };
                                    let rendered_baseline_depth =
                                        cb_y + child_y + local_rendered_baseline;
                                    rendered_baselines.push((idx, rendered_baseline_depth));
                                }
                            }
                        }
                    }
                    Err(err) => {
                        log::warn!(
                            "Failed to lock baseline cache due to poisoned mutex: {:?}",
                            err
                        );
                    }
                }

                if !true_baselines.is_empty() {
                    let min_true_baseline = true_baselines.iter().copied().fold(f32::MAX, f32::min);
                    for (idx, rendered_baseline_depth) in rendered_baselines {
                        let shift = min_true_baseline - rendered_baseline_depth;
                        if shift.abs() > LAYOUT_EPSILON {
                            child_shifts.insert(idx, shift);
                        }
                    }
                }
            }
        }

        let current_trailing_index = trailing_entries.len();
        if row_group_shift.abs() > LAYOUT_EPSILON {
            let group_xform = Transform::make_translate(0.0, row_group_shift, 0.0);
            dl.push(DisplayListEntry {
                bounds,
                absolute_bounds,
                appearance: DisplayListAppearance::PushTransform3D {
                    transform: group_xform,
                    level,
                },
                name: get_name!(allocator, format!("{}_RowGroupSyncPush", view_name), false),
                interactive: false,
            });
            trailing_entries.insert(
                current_trailing_index,
                DisplayListEntry {
                    bounds,
                    absolute_bounds,
                    appearance: DisplayListAppearance::PopTransform3D { level },
                    name: get_name!(allocator, format!("{}_RowGroupSyncPop", view_name), false),
                    interactive: false,
                },
            );
        }

        // Recursively traverse this view's children (if any).
        for (child_idx, (child, child_customization)) in
            get_customized_children(view, view_customization).enumerate()
        {
            let child_level = level + 1;

            let child_shift = child_shifts.get(&child_idx).copied().unwrap_or(0.0);
            if child_shift.abs() > LAYOUT_EPSILON {
                let xform = Transform::make_translate(0.0, child_shift, 0.0);
                dl.push(DisplayListEntry {
                    bounds,
                    absolute_bounds,
                    appearance: DisplayListAppearance::PushTransform3D {
                        transform: xform,
                        level: child_level,
                    },
                    name: get_name!(
                        allocator,
                        format!("{}_{}_BaselineSyncPush", view_name, child.node_name()),
                        false
                    ),
                    interactive: false,
                });
            }

            // Check to see if this child is a mask layer, and push a mask layer entry to
            // the display list if so.
            if let Some(mask_layer) = maybe_get_mask_layer(child.drawn_drawable(), &mask_bounds, false) {
                // Pop the previous mask layer, if any.
                if let Some(mask_layer_name) = current_mask_layer {
                    pop_mask_layer(dl, view_name, &mask_layer_name, level, allocator);
                }

                // Push the new mask layer.
                current_mask_layer = Some(child.node_name().to_string());
                dl.push(DisplayListEntry {
                    bounds,
                    absolute_bounds,
                    appearance: DisplayListAppearance::PushMaskLayer { mask_layer, level },
                    name: get_name!(
                        allocator,
                        format!("{}_{}_PushMask", view_name, child.node_name()),
                        false
                    ),
                    interactive: false,
                });
            }

            // In case there is a child-specific customization, use that.
            // Also, enter the subtree on the text helper, so it will apply the correct
            // customizations.
            if let Some(child_customizations) = child_customization {
                self.text_helper.enter_customized_subtree(child_customizations);
            }

            let res = self.generate_dl_recursive(
                dl,
                child,
                Some(view),
                child_customization.unwrap_or(customizations),
                child_level,
                Some(absolute_bounds),
                allocator,
            );

            if child_customization.is_some() {
                self.text_helper.exit_customized_subtree();
            }

            res?;

            // If this child was a mask layer, push another mask layer that will allow the
            // subsequent layers under the mask to be blended normally (otherwise, they might
            // override the blending mode that's needed for the alpha mask to work properly).
            if let Some(mask_layer) = maybe_get_mask_layer(child.drawn_drawable(), &mask_bounds, true) {
                // Push layer for the following masked layers.
                dl.push(DisplayListEntry {
                    bounds,
                    absolute_bounds,
                    appearance: DisplayListAppearance::PushMaskLayer { mask_layer, level },
                    name: get_name!(
                        allocator,
                        format!("{}_{}_PushMaskedLayers", view_name, child.node_name()),
                        false
                    ),
                    interactive: false,
                });
            }

            if child_shift.abs() > LAYOUT_EPSILON {
                dl.push(DisplayListEntry {
                    bounds,
                    absolute_bounds,
                    appearance: DisplayListAppearance::PopTransform3D { level: child_level },
                    name: get_name!(
                        allocator,
                        format!("{}_{}_BaselineSyncPop", view_name, child.node_name()),
                        false
                    ),
                    interactive: false,
                });
            }
        }

        // If we found a mask layer while traversing children, pop that layer now.
        if let Some(mask_layer_name) = current_mask_layer {
            pop_mask_layer(dl, view_name, &mask_layer_name, level, allocator);
        }

        // Add debug outline if present.
        // We do this after traversing children to ensure it's drawn on top.
        if let Some(debug_color) = view_customization.get_debug_outline() {
            dl.push(DisplayListEntry {
                bounds,
                absolute_bounds,
                appearance: DisplayListAppearance::DebugOutline {
                    rect: Rect { x: 0.0, y: 0.0, width: bounds.width, height: bounds.height },
                    color: debug_color,
                },
                name: get_name!(allocator, format!("{}_DebugOutline", view_name), false),
                interactive: false,
            });
        }

        while let Some(entry) = trailing_entries.pop() {
            dl.push(entry);
        }

        Ok(())
    }
}

fn get_customized_children<'a, T: Customized>(
    view: &'a SquooshView,
    view_customization: Option<&'a T>,
) -> impl Iterator<Item = (&'a SquooshView, Option<&'a RenderCustomizations>)> {
    let item_customizations = view_customization
        .and_then(|cust| cust.get_list_customization())
        .map(|list_customization| list_customization.items());

    view.children().iter().enumerate().map(move |(index, child)| {
        let render_customization = item_customizations
            .and_then(|items| items.get(index))
            .map(|list_item: &_| list_item.render_customization());

        (child, render_customization)
    })
}

fn maybe_get_mask_layer(drawable: &Drawable, bounds: &Rect, is_masked: bool) -> Option<MaskLayer> {
    let is_mask = match drawable {
        Drawable::Shape { shape, .. } => match &shape {
            Shape::Rect { is_mask, .. } => *is_mask,
            Shape::RoundRect { is_mask, .. } => *is_mask,
            Shape::Path { is_mask, .. } => *is_mask,
            Shape::Arc { is_mask, .. } => *is_mask,
            Shape::VectorRect { is_mask, .. } => *is_mask,
        },
        _ => false,
    };

    if is_mask {
        Some(MaskLayer { rect: *bounds, is_masked })
    } else {
        None
    }
}

fn pop_mask_layer<'bump>(
    dl: &mut DisplayList<'bump>,
    view_name: &str,
    mask_layer_name: &str,
    level: i32,
    allocator: &mut rustutils::bump::Bump<'bump>,
) {
    dl.push(DisplayListEntry {
        bounds: Rect::zero(),
        absolute_bounds: Rect::zero(),
        appearance: DisplayListAppearance::PopMaskLayer { level },
        name: get_name!(
            allocator,
            format!("{}_{}_PopMaskedLayers", view_name, mask_layer_name),
            false
        ),
        interactive: false,
    });

    dl.push(DisplayListEntry {
        bounds: Rect::zero(),
        absolute_bounds: Rect::zero(),
        appearance: DisplayListAppearance::PopMaskLayer { level },
        name: get_name!(allocator, format!("{}_{}_PopMask", view_name, mask_layer_name), false),
        interactive: false,
    });
}

fn rectangular_clip_region(shape: &Shape, rect: &Rect, style: &Style) -> Result<ClipRegion, Error> {
    let stroke_weight = if style.stroke.strokes.is_empty() {
        &StrokeWeight::Uniform(0.0)
    } else {
        &style.stroke.stroke_weight
    };

    let StrokeWeight::Individual { top, right, bottom, left } = (match &style.stroke.stroke_align {
        StrokeAlign::Unspecified => scale_to_individual(stroke_weight, 0.5),
        StrokeAlign::Inside => scale_to_individual(stroke_weight, 1.0),
        StrokeAlign::Center => scale_to_individual(stroke_weight, 0.5),
        StrokeAlign::Outside => scale_to_individual(&StrokeWeight::Uniform(0.0), 0.0),
    }) else {
        return Err(Error::from("Error adjusting clip regions for stroke weight"));
    };

    let clip_rect = Rect::new(
        rect.x + left,
        rect.y + top,
        rect.width - (left + right),
        rect.height - (top + bottom),
    );

    match &shape {
        Shape::Rect { .. } => Ok(ClipRegion::Rect { style: style.clone(), rect: clip_rect }),
        Shape::RoundRect { corner_radii, corner_smoothing, .. } => Ok(ClipRegion::RoundedRect {
            corner_radius: *corner_radii,
            corner_smoothing: *corner_smoothing,
            style: style.clone(),
            rect: clip_rect,
        }),
        _ => Err(Error::from("Error, tried to create sha")),
    }
}

fn scale_to_individual(weight: &StrokeWeight, scale: f32) -> StrokeWeight {
    match weight {
        StrokeWeight::Uniform(w) => StrokeWeight::Individual {
            top: w * scale,
            right: w * scale,
            bottom: w * scale,
            left: w * scale,
        },
        StrokeWeight::Individual { top, right, bottom, left } => StrokeWeight::Individual {
            top: top * scale,
            right: right * scale,
            bottom: bottom * scale,
            left: left * scale,
        },
    }
}

pub(crate) trait BumpExt<'bump> {
    fn alloc_str(&mut self, s: &str) -> Result<&'bump str, rustutils::bump::AllocError>;
}

impl<'bump> BumpExt<'bump> for rustutils::bump::Bump<'bump> {
    fn alloc_str(&mut self, s: &str) -> Result<&'bump str, rustutils::bump::AllocError> {
        let mem = self.alloc_for_array::<u8>(s.len())?;
        // SAFETY: `s.as_ptr()` points to `s.len()` valid bytes. `mem` points to `s.len()` bytes of uninitialized memory.
        // Regions are disjoint so copy_nonoverlapping is safe.
        unsafe {
            core::ptr::copy_nonoverlapping(s.as_ptr(), mem.as_mut_ptr() as *mut u8, s.len());
        }
        // SAFETY: The allocated memory is fully initialized with valid UTF-8 bytes from the input string slice.
        Ok(unsafe {
            let bytes = core::slice::from_raw_parts(mem.as_ptr() as *const u8, s.len());
            core::str::from_utf8_unchecked(bytes)
        })
    }
}

fn pop_clip_region<'bump>(
    view_name: &str,
    level: i32,
    allocator: &mut rustutils::bump::Bump<'bump>,
) -> DisplayListEntry<'bump> {
    DisplayListEntry {
        bounds: Rect::zero(),
        absolute_bounds: Rect::zero(),
        appearance: DisplayListAppearance::PopClipRegion { level },
        name: get_name!(allocator, format!("{}_PopClipRegion", view_name), false),
        interactive: false,
    }
}

fn bounded_width(style: &Style) -> Option<f32> {
    if style.layout.size.width == Dimension::Auto || style.layout.size.width == Dimension::Undefined
    {
        return None;
    }
    Some(style.node_size.width)
}

fn bounded_height(style: &Style) -> Option<f32> {
    if style.layout.size.height == Dimension::Auto
        || style.layout.size.height == Dimension::Undefined
    {
        return None;
    }
    Some(style.node_size.height)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pre_renderer::test_utils::tests::create_test_prerenderer;
    use customizations::render_customizations::{ListCustomization, RenderCustomizationCollection};
    use customizations::render_customizations::{NodeSelector, RenderCustomizations};
    use dc_bundle::design_compose_definition::DesignComposeDefinition;
    use har_graphics_types::Color;
    use squoosh::drawable::bounds::Size;
    use squoosh::drawable::layout::{AlignItems, Dimension};
    use squoosh::drawable::style::{Background, StrokeWeight, Style};
    use squoosh::drawable::text::TextAlignVertical;
    use squoosh::repository::SquooshVariantRepository;
    use squoosh::view::SquooshViewBuilder;
    use squoosh::view_params::SquooshViewParams;

    #[test]
    fn test_get_customized_children() {
        let child1 = SquooshViewBuilder::new().node_name("child1".to_string()).unique_id(1).build();
        let child2 = SquooshViewBuilder::new().node_name("child2".to_string()).unique_id(2).build();
        let view = SquooshViewBuilder::new()
            .node_name("parent".to_string())
            .unique_id(0)
            .children(vec![child1, child2])
            .build();

        // No customization
        let mut iter = get_customized_children::<RenderCustomizationCollection>(&view, None);
        let (c1, cust1) = iter.next().unwrap();
        assert_eq!(c1.node_name(), "child1");
        assert!(cust1.is_none());
        let (c2, cust2) = iter.next().unwrap();
        assert_eq!(c2.node_name(), "child2");
        assert!(cust2.is_none());
        assert!(iter.next().is_none());

        // List customization
        let mut customizations = RenderCustomizations::new();
        let mut cust1 = RenderCustomizations::new();
        cust1.set_opacity("child1", 0.5);
        let mut cust2 = RenderCustomizations::new();
        cust2.set_opacity("child2", 0.8);
        let list_items = vec![
            customizations::render_customizations::ListItem::new(
                "child1".to_string(),
                "child1".to_string(),
                NodeSelector::simple_node("child1"),
                cust1.clone(),
            ),
            customizations::render_customizations::ListItem::new(
                "child2".to_string(),
                "child2".to_string(),
                NodeSelector::simple_node("child2"),
                cust2.clone(),
            ),
        ];
        let list_customization = ListCustomization::new(list_items);
        customizations.set_list_override("parent", list_customization);

        // Iterate (children, children's effective customization).
        let child_customization = customizations.get(view.node_name());
        let mut iter = get_customized_children(&view, child_customization);
        let (c1, cust1) = iter.next().unwrap();
        // Confirm the children are customized with the list item customization we passed.
        assert_eq!(c1.node_name(), "child1");
        assert_eq!(cust1.unwrap().get("child1").get_opacity(), Some(0.5));
        let (c2, cust2) = iter.next().unwrap();
        assert_eq!(c2.node_name(), "child2");
        assert_eq!(cust2.unwrap().get("child2").get_opacity(), Some(0.8));
        assert!(iter.next().is_none());
    }

    #[test]
    fn test_maybe_get_mask_layer() {
        let rect = Rect::new(0.0, 0.0, 10.0, 10.0);
        let shape_mask = Drawable::Shape { shape: Shape::Rect { is_mask: true } };
        let shape_no_mask = Drawable::Shape { shape: Shape::Rect { is_mask: false } };
        let text_drawable = Drawable::Text { content: "hello".to_string(), res_name: None };

        assert!(maybe_get_mask_layer(&shape_mask, &rect, false).is_some());
        assert!(maybe_get_mask_layer(&shape_no_mask, &rect, false).is_none());
        assert!(maybe_get_mask_layer(&text_drawable, &rect, false).is_none());
    }

    #[test]
    fn test_scale_to_individual() {
        let uniform = StrokeWeight::Uniform(10.0);
        let individual = StrokeWeight::Individual { top: 1.0, right: 2.0, bottom: 3.0, left: 4.0 };

        let scaled_uniform = scale_to_individual(&uniform, 0.5);
        assert_eq!(
            scaled_uniform,
            StrokeWeight::Individual { top: 5.0, right: 5.0, bottom: 5.0, left: 5.0 }
        );

        let scaled_individual = scale_to_individual(&individual, 2.0);
        assert_eq!(
            scaled_individual,
            StrokeWeight::Individual { top: 2.0, right: 4.0, bottom: 6.0, left: 8.0 }
        );
    }

    #[test]
    fn test_bounded_width_height() {
        let mut style = Style { node_size: Size::new(100.0, 200.0), ..Default::default() };

        style.layout.size.width = Dimension::Points(100.0);
        assert_eq!(bounded_width(&style), Some(100.0));

        style.layout.size.width = Dimension::Auto;
        assert_eq!(bounded_width(&style), None);

        style.layout.size.height = Dimension::Points(200.0);
        assert_eq!(bounded_height(&style), Some(200.0));

        style.layout.size.height = Dimension::Undefined;
        assert_eq!(bounded_height(&style), None);
    }

    #[test]
    fn test_rectangular_clip_region() {
        let shape = Shape::Rect { is_mask: false };
        let rect = Rect::new(0.0, 0.0, 100.0, 100.0);
        let mut style = Style::default();
        style.stroke.stroke_weight = StrokeWeight::Uniform(10.0);
        style.stroke.strokes = vec![Background::Solid { color: Color::BLACK, opacity: 1.0 }];

        // Inside
        style.stroke.stroke_align = StrokeAlign::Inside;
        let clip_region = rectangular_clip_region(&shape, &rect, &style).unwrap();
        if let ClipRegion::Rect { rect: clip_rect, .. } = clip_region {
            assert_eq!(clip_rect, Rect::new(10.0, 10.0, 80.0, 80.0));
        } else {
            panic!("Expected Rect clip region");
        }

        // Center
        style.stroke.stroke_align = StrokeAlign::Center;
        let clip_region = rectangular_clip_region(&shape, &rect, &style).unwrap();
        if let ClipRegion::Rect { rect: clip_rect, .. } = clip_region {
            assert_eq!(clip_rect, Rect::new(5.0, 5.0, 90.0, 90.0));
        } else {
            panic!("Expected Rect clip region");
        }

        // Outside
        style.stroke.stroke_align = StrokeAlign::Outside;
        let clip_region = rectangular_clip_region(&shape, &rect, &style).unwrap();
        if let ClipRegion::Rect { rect: clip_rect, .. } = clip_region {
            assert_eq!(clip_rect, Rect::new(0.0, 0.0, 100.0, 100.0));
        } else {
            panic!("Expected Rect clip region");
        }
    }

    #[test]
    fn test_generate_dl_skip_invisible_node() {
        let mut backing = vec![core::mem::MaybeUninit::new(0u8); 16 * 1024 * 1024];
        let mut bump = rustutils::bump::Bump::new_slice(&mut backing);
        let entries = bump.alloc_vec(2048).unwrap();
        let mut dl = DisplayList::new(entries);
        let child_bounds = Rect::new(10.0, 10.0, 100.0, 100.0);
        let child_params = SquooshViewParams {
            bounds: Some(child_bounds),
            view_size: Some(child_bounds.size()),
            transform: None,
            opacity: Some(1.0),
            backgrounds: Some(vec![]),
            stroke: Some(Default::default()),
            container_shape: None,
        };
        let child = SquooshViewBuilder::new()
            .node_name("child".to_string())
            .unique_id(1)
            .layout_params(child_params)
            .build();

        let parent_bounds = Rect::new(0.0, 0.0, 200.0, 200.0);
        let parent_params = SquooshViewParams {
            bounds: Some(parent_bounds),
            view_size: Some(parent_bounds.size()),
            transform: None,
            opacity: Some(1.0),
            backgrounds: Some(vec![]),
            stroke: Some(Default::default()),
            container_shape: None,
        };
        let parent = SquooshViewBuilder::new()
            .node_name("parent".to_string())
            .unique_id(0)
            .children(vec![child])
            .layout_params(parent_params)
            .build();

        let mut customizations = RenderCustomizations::new();
        customizations.set_visibility("child", false);
        // In release builds, node names are only available for interactive nodes.
        // Setting the node interactive enforces we can find it by name in the
        // Vec<DisplayListEntry> list that is produced for rendering.
        // But this child should not show up anyways, just making sure it would when
        // the implementation breaks.
        customizations.set_interactive("child", true);

        let doc = DesignComposeDefinition::default();
        let mut repository = SquooshVariantRepository::new(None);
        let mut prerenderer = create_test_prerenderer(&doc, customizations, &mut repository);

        prerenderer
            .generate_dl(&mut dl, &parent, parent.layout_params().bounds().cloned(), &mut bump)
            .unwrap();

        // The display list should contain entries for the parent, but not the child.
        // The exact number of entries for the parent is 2 (PushTransform3D and PopTransform3D)
        assert_eq!(dl.len(), 2);
        // We can only identify nodes by name in debug builds.
        #[cfg(debug_assertions)]
        assert!(dl.iter().all(|entry| {
            entry.name.as_ref().is_some_and(|name_str| name_str.starts_with("parent"))
        }));
        // Try to identify the nodes by their appearance.
        assert!(
            dl.iter().any(|entry| {
                matches!(entry.appearance, DisplayListAppearance::PushTransform3D{
                transform: _, level: lvl
            } if lvl == 0)
            }),
            "DL: {:?}",
            dl
        );
        assert!(
            dl.iter().any(|entry| {
                matches!(entry.appearance, DisplayListAppearance::PopTransform3D{
                level: lvl } if lvl == 0)
            }),
            "DL: {:?}",
            dl
        );
    }

    #[test]
    fn test_generate_dl_baseline_text_only() {
        let mut backing = vec![core::mem::MaybeUninit::new(0u8); 16 * 1024 * 1024];
        let mut bump = rustutils::bump::Bump::new_slice(&mut backing);
        let entries = bump.alloc_vec(2048).unwrap();
        let mut dl = DisplayList::new(entries);
        let child1_bounds = Rect::new(0.0, 1.0, 43.0, 32.0);
        let child1_params = SquooshViewParams {
            bounds: Some(child1_bounds),
            view_size: Some(child1_bounds.size()),
            transform: None,
            opacity: Some(1.0),
            backgrounds: Some(vec![]),
            stroke: Some(Default::default()),
            container_shape: None,
        };
        let child1_style = Style {
            text_align_vertical: TextAlignVertical::Baseline,
            opacity: 1.0,
            ..Default::default()
        };

        let child1 = SquooshViewBuilder::new()
            .node_name("child1".to_string())
            .unique_id(1)
            .style(child1_style)
            .drawable(Drawable::Text { content: "120".to_string(), res_name: None })
            .layout_params(child1_params)
            .build();

        let child2_bounds = Rect::new(50.0, 14.0, 44.0, 20.0);
        let child2_params = SquooshViewParams {
            bounds: Some(child2_bounds),
            view_size: Some(child2_bounds.size()),
            transform: None,
            opacity: Some(1.0),
            backgrounds: Some(vec![]),
            stroke: Some(Default::default()),
            container_shape: None,
        };

        let child2_style = Style {
            text_align_vertical: TextAlignVertical::Baseline,
            opacity: 1.0,
            ..Default::default()
        };

        let child2 = SquooshViewBuilder::new()
            .node_name("child2".to_string())
            .unique_id(2)
            .style(child2_style)
            .drawable(Drawable::Text { content: "mph".to_string(), res_name: None })
            .layout_params(child2_params)
            .build();

        let mut parent_style = Style::default();
        parent_style.layout.align_items = AlignItems::Baseline;
        parent_style.opacity = 1.0;

        let parent_bounds = Rect::new(0.0, 0.0, 100.0, 36.0);
        let parent_params = SquooshViewParams {
            bounds: Some(parent_bounds),
            view_size: Some(parent_bounds.size()),
            transform: None,
            opacity: Some(1.0),
            backgrounds: Some(vec![]),
            stroke: Some(Default::default()),
            container_shape: None,
        };
        let parent = SquooshViewBuilder::new()
            .node_name("parent".to_string())
            .unique_id(0)
            .style(parent_style)
            .children(vec![child1, child2])
            .layout_params(parent_params)
            .build();

        let customizations = RenderCustomizations::new();
        let doc = DesignComposeDefinition::default();
        let mut repository = SquooshVariantRepository::new(None);
        let mut prerenderer = create_test_prerenderer(&doc, customizations, &mut repository);

        // Populate the baseline cache
        prerenderer.text_helper.baseline_cache.lock().unwrap().insert(1, 27.44);
        prerenderer.text_helper.baseline_cache.lock().unwrap().insert(2, 16.66);

        prerenderer
            .generate_dl(&mut dl, &parent, parent.layout_params().bounds().cloned(), &mut bump)
            .unwrap();

        // Verify the exact injected PushTransform3D translation matrices for baseline sync
        let mut shifts = Vec::new();
        for entry in dl.iter() {
            if let DisplayListAppearance::PushTransform3D { transform, .. } = &entry.appearance {
                if transform.m42 < -1.0 {
                    shifts.push(transform.m42);
                }
            }
        }

        assert_eq!(
            shifts.len(),
            2,
            "Expected exactly two child baseline shifts, found: {:?}",
            shifts
        );
        assert!((shifts[0] - (-4.56)).abs() < 0.01, "Unexpected shift for child1: {}", shifts[0]);
        assert!((shifts[1] - (-5.56)).abs() < 0.01, "Unexpected shift for child2: {}", shifts[1]);
    }
}
