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
use crate::pre_renderer::pass_timing;
use crate::pre_renderer::PreRenderer;
use crate::pre_renderer::StillSubtrees;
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
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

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
        still: &StillSubtrees,
        kept: &mut KeptEntries,
    ) -> Result<(), rustutils::bump::AllocError> {
        // Shared for the walk, not copied: the walk only reads them.
        let customizations = self.customizations.clone();
        let live = kept.begin_frame(view, &customizations);
        let mut walk = Walk { live: &live, still, kept };
        let result = self.generate_dl_recursive(
            dl,
            view,
            None,
            &customizations,
            0,
            parent_absolute_bounds,
            allocator,
            &mut PictureHashes::default(),
            &mut walk,
        );
        kept.end_frame();
        result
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
        pictures: &mut PictureHashes,
        walk: &mut Walk<'_>,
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
        // the style of this frame: customizations and animation applied. Shared: an entry
        // made with `style.clone()` holds the view's style, not a copy of it.
        let shared_style = view.drawn_style_shared();
        let style = &shared_style;
        let node_opacity = view_customization.get_opacity().unwrap_or(style.opacity);
        let should_render_subtree = node_visible
            && node_opacity > 0.0
            && style.layout.display != squoosh::drawable::layout::Display::None;

        if !should_render_subtree {
            return Ok(());
        }

        // Where a position override puts the node is in its transform: it belongs to the
        // pictures around the node, not to its own.
        pictures.add(view_customization.get_node_position_override());

        // A subtree in which nothing changed since a frame made its entries gets those
        // entries again, copied, and is not walked (`KeptEntries`).
        let origin = parent_absolute_bounds.map_or((0.0, 0.0), |parent| (parent.x, parent.y));
        let still_since = walk.kept.still_since(walk.still, view.unique_id());
        if let Some(since) = still_since {
            if let Some(hash) = walk.kept.copy(view.unique_id(), since, origin, dl, allocator)? {
                pictures.add(hash);
                return Ok(());
            }
            // Its entries are kept as a whole, not those of the subtrees in it once more.
            walk.kept.keeping = true;
        }
        pass_timing::node_drawn();
        let first_entry = dl.len();
        // What the subtree draws is hashed by itself and goes into the hash of its parent as
        // one value: the same value whether the subtree is walked or its entries are copied.
        pictures.begin();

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
        let pop_transform = DisplayListEntry {
            bounds,
            absolute_bounds,
            appearance: DisplayListAppearance::PopTransform3D { level },
            name: get_name!(allocator, format!("{}_PopTransform", view_name), false),
            interactive: false,
        };

        // A picture: the subtree in its own coordinates (the transform above stays outside),
        // so a renderer can keep what it drew for it and draw that again while the content is
        // the same, wherever the subtree moved to (display_list BeginPicture). Pictures are
        // the children of the root, the rows of lists, which a scrolling list moves with
        // position overrides, and any other node that a position override moves (a card or a
        // page that slides): what moves as a whole is drawn once and then only placed.
        // A node around live content (`nodes_around_live_content`) is no picture: a renderer
        // that keeps its drawing draws all of it again in every frame, as the live content in
        // it cannot be kept. Its children are pictures of their own instead: the cards of a
        // page that shows a camera are kept, each for itself, and the camera is drawn live.
        // A subtree that the animation pass left out beside something that changed is a
        // picture as well (`still_since`, the subtrees whose entries are kept): while a
        // slider is dragged the cards around it are kept, each for itself, and only what is
        // above the slider is drawn again.
        let is_live = walk.live.contains(&view.unique_id());
        let is_picture = !is_live
            && (level == 1
                || view_name.contains("@$List-")
                || view_customization.get_node_position_override().is_some()
                || parent.is_some_and(|parent| walk.live.contains(&parent.unique_id()))
                || still_since.is_some());
        if is_picture {
            pass_timing::picture_named(view.unique_id(), view_name);
            dl.push(DisplayListEntry {
                bounds,
                absolute_bounds,
                appearance: DisplayListAppearance::BeginPicture { id: view.unique_id() },
                name: get_name!(allocator, format!("{}_BeginPicture", view_name), false),
                interactive: false,
            });
        }
        pictures.add(node_content_hash(view, &bounds, view_customization));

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
                            style,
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
                        // The text as it is drawn: a customization or the locale may have
                        // replaced the view's own.
                        pictures.add(&*text);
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
                if let DisplayListAppearance::StyledText { text, .. } = &final_appearance {
                    for run in text.iter() {
                        pictures.add(&*run.text);
                    }
                }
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
            // The shifts of a baseline row come from measured baselines, not from the views.
            pictures.add(row_group_shift.to_bits());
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
                pictures.add(child_shift.to_bits());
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
                pictures,
                walk,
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
        let subtree_hash = pictures.end();
        pictures.add(subtree_hash);
        if is_picture {
            dl.push(DisplayListEntry {
                bounds,
                absolute_bounds,
                appearance: DisplayListAppearance::EndPicture {
                    id: view.unique_id(),
                    content_hash: subtree_hash,
                },
                name: get_name!(allocator, format!("{}_EndPicture", view_name), false),
                interactive: false,
            });
        }
        dl.push(pop_transform);

        if let Some(since) = still_since {
            walk.kept.keeping = false;
            if !dl.has_oom() {
                walk.kept.keep(view.unique_id(), since, origin, subtree_hash, &dl[first_entry..]);
            }
        }

        Ok(())
    }
}

/// The unique ids of the nodes of `view`'s tree that have live content in their subtree, the
/// node itself included. Live content is drawn from outside the display list and changes
/// without it: an external image (a camera, a video). A renderer cannot keep a drawing of
/// such a node, so the walk makes its children pictures of their own. Empty, and without a
/// walk of the tree, when `names`, the nodes with live content, is empty.
fn nodes_around_live_content(view: &SquooshView, names: &[&str]) -> HashSet<u32> {
    fn visit(view: &SquooshView, names: &HashSet<&str>, live: &mut HashSet<u32>) -> bool {
        let mut is_live = names.contains(view.node_name());
        for child in view.children() {
            is_live |= visit(child, names, live);
        }
        if is_live {
            live.insert(view.unique_id());
        }
        is_live
    }
    let mut live = HashSet::new();
    if !names.is_empty() {
        pass_timing::live_walk();
        visit(view, &names.iter().copied().collect(), &mut live);
    }
    live
}

/// The names of the nodes that a customization gives an external image, sorted. The
/// customizations of list items are not looked at: the rows of a list are pictures already.
fn live_content_names(customizations: &RenderCustomizations) -> Vec<&str> {
    let mut names: Vec<&str> = customizations
        .iter()
        .filter(|(_, customization)| customization.get_external_image_content().is_some())
        .map(|(name, _)| name.as_str())
        .collect();
    names.sort_unstable();
    names
}

/// What the walk of a frame reads and keeps beside the tree.
struct Walk<'w> {
    /// The nodes around live content, see `nodes_around_live_content`.
    live: &'w HashSet<u32>,
    /// The subtrees in which nothing changed, as the animation pass of the frame left them.
    still: &'w StillSubtrees,
    /// The entries of those subtrees.
    kept: &'w mut KeptEntries,
}

/// The entries of the subtrees in which nothing changes, kept from frame to frame in the
/// `PreRenderCache`.
///
/// A frame that moves a page changes the entries of the page's node and of the nodes above
/// it. Everything else is drawn as in the frame before, and walking it to make the same
/// entries again is most of the work of such a frame. The walk keeps the entries of a
/// subtree that the animation pass found still (`StillSubtrees`), and while the subtree is
/// still since the same frame it copies them into the next frames instead of walking it.
/// The copy has the absolute bounds of where the subtree is now.
///
/// Entries are kept for the topmost subtrees that the animation pass left out, as a whole.
/// What is not copied in a frame is given up with it.
#[derive(Clone, Default)]
pub struct KeptEntries {
    /// The kept subtrees by the unique id of their root.
    subtrees: HashMap<u32, KeptSubtree>,
    /// The nodes around live content of the frame before: they decide which nodes are
    /// pictures, so entries made with other ones are not kept.
    live: Arc<HashSet<u32>>,
    /// The names of the nodes with live content that `live` was found for, in the tree of
    /// the frame before. None: the tree is another one. While both are the same, `live` is
    /// too: finding it is a walk of the whole tree, also of what is not drawn, and a frame
    /// of an animation has no time for it.
    live_names: Option<Vec<String>>,
    /// The walk is inside a subtree whose entries it keeps as a whole.
    keeping: bool,
    /// The number of the frame being walked.
    frame: u64,
}

/// The entries of one still subtree.
#[derive(Clone)]
struct KeptSubtree {
    /// From the transform of the subtree's root to its end, with texts of their own.
    entries: Vec<DisplayListEntry<'static>>,
    /// The hash of what the subtree draws, for the pictures around it.
    hash: u64,
    /// The frame since which the subtree was still when the entries were made.
    since: u64,
    /// The absolute position of the root's parent the entries were made at.
    origin: (f32, f32),
    /// The last frame that made or copied the entries.
    used: u64,
}

/// HAR_KEPT_ENTRIES=0 walks every subtree in every frame, to compare with.
fn kept_entries_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("HAR_KEPT_ENTRIES").map_or(true, |value| value != "0"))
}

impl KeptEntries {
    /// Starts the walk of a frame whose nodes around live content are `live`.
    /// Returns the nodes around live content in `view`'s tree (`nodes_around_live_content`).
    fn begin_frame(
        &mut self,
        view: &SquooshView,
        customizations: &RenderCustomizations,
    ) -> Arc<HashSet<u32>> {
        self.frame += 1;
        self.keeping = false;
        let names = live_content_names(customizations);
        let same = self.live_names.as_ref().is_some_and(|known| {
            known.len() == names.len() && known.iter().zip(&names).all(|(known, name)| known == name)
        });
        if !same {
            let live = nodes_around_live_content(view, &names);
            if *self.live != live {
                self.subtrees.clear();
                self.live = Arc::new(live);
            }
            self.live_names = Some(names.into_iter().map(str::to_string).collect());
        }
        self.live.clone()
    }

    /// The tree of the next frame is a new one: its nodes around live content are found
    /// again.
    pub(crate) fn tree_rebuilt(&mut self) {
        self.live_names = None;
    }

    /// Ends the walk of a frame: what it neither made nor copied is given up.
    fn end_frame(&mut self) {
        let frame = self.frame;
        self.subtrees.retain(|_, subtree| subtree.used == frame);
    }

    /// The frame since which the subtree of the node `id` is still, when its entries can be
    /// kept or copied: not inside a subtree that is kept as a whole.
    fn still_since(&self, still: &StillSubtrees, id: u32) -> Option<u64> {
        if self.keeping || !kept_entries_enabled() {
            return None;
        }
        still.still_since(id)
    }

    /// Copies the kept entries of the subtree of the node `id` to the end of `dl`, when they
    /// were made while the subtree was still since the frame `since`, as it is now. `origin`
    /// is the absolute position of the node's parent. Returns the hash of what the subtree
    /// draws, or None when the walk has to make the entries.
    fn copy<'bump>(
        &mut self,
        id: u32,
        since: u64,
        origin: (f32, f32),
        dl: &mut DisplayList<'bump>,
        allocator: &mut rustutils::bump::Bump<'bump>,
    ) -> Result<Option<u64>, rustutils::bump::AllocError> {
        let Some(subtree) = self.subtrees.get_mut(&id).filter(|subtree| subtree.since == since)
        else {
            return Ok(None);
        };
        subtree.used = self.frame;
        let shift = (origin.0 - subtree.origin.0, origin.1 - subtree.origin.1);
        let mut texts = ArenaTexts(allocator);
        let copy_start = pass_timing::copy_starts();
        for entry in &subtree.entries {
            dl.push(entry.copy_into(&mut texts, shift)?);
        }
        pass_timing::copy_done(copy_start);
        pass_timing::entries_copied(subtree.entries.len());
        Ok(Some(subtree.hash))
    }

    /// Keeps `entries`, which the walk made for the subtree of the node `id` at `origin`
    /// while it was still since the frame `since`, and `hash` of what they draw.
    fn keep(
        &mut self,
        id: u32,
        since: u64,
        origin: (f32, f32),
        hash: u64,
        entries: &[DisplayListEntry<'_>],
    ) {
        let entries = entries
            .iter()
            .map(|entry| match entry.copy_into(&mut display_list::OwnedTexts, (0.0, 0.0)) {
                Ok(entry) => entry,
                Err(never) => match never {},
            })
            .collect();
        self.subtrees.insert(id, KeptSubtree { entries, hash, since, origin, used: self.frame });
    }
}

/// The texts of copied entries in the arena of a frame.
struct ArenaTexts<'a, 'bump>(&'a mut rustutils::bump::Bump<'bump>);

impl<'bump> display_list::TextStore<'bump> for ArenaTexts<'_, 'bump> {
    type Error = rustutils::bump::AllocError;

    fn text(&mut self, text: &str) -> Result<std::borrow::Cow<'bump, str>, Self::Error> {
        Ok(std::borrow::Cow::Borrowed(self.0.alloc_str(text)?))
    }

    fn runs(
        &mut self,
        runs: &[display_list::StyledTextRunRef<'_>],
    ) -> Result<std::borrow::Cow<'bump, [display_list::StyledTextRunRef<'bump>]>, Self::Error> {
        let mem = self.0.alloc_for_array::<display_list::StyledTextRunRef<'bump>>(runs.len())?;
        for (slot, run) in mem.iter_mut().zip(runs) {
            slot.write(display_list::StyledTextRunRef {
                text: std::borrow::Cow::Borrowed(self.0.alloc_str(&run.text)?),
                style: run.style.clone(),
            });
        }
        // SAFETY: every element of `mem` was written above, one for each run.
        let runs = unsafe {
            core::slice::from_raw_parts(
                mem.as_ptr() as *const display_list::StyledTextRunRef<'bump>,
                runs.len(),
            )
        };
        Ok(std::borrow::Cow::Borrowed(runs))
    }
}

/// The hashes of what the nodes draw that the walk is inside of, the innermost last. A node
/// hashes what it draws itself and the hashes of its children. The hash of a picture is
/// that of its node, so it changes with anything drawn in it, and a subtree whose entries
/// are copied gives its parent the hash it had when they were made.
#[derive(Default)]
struct PictureHashes(Vec<DefaultHasher>);

impl PictureHashes {
    /// Starts the hash of a node inside the open ones.
    fn begin(&mut self) {
        self.0.push(DefaultHasher::new());
    }

    /// Ends the innermost node and returns its hash.
    fn end(&mut self) -> u64 {
        self.0.pop().map_or(0, |hasher| hasher.finish())
    }

    /// Adds `value` to the hash of the innermost node.
    fn add(&mut self, value: impl Hash) {
        if let Some(hasher) = self.0.last_mut() {
            value.hash(hasher);
        }
    }
}

/// A hash of what `view` draws in its own coordinates: its drawn version (squoosh: the style
/// and the drawable it is drawn with), its layout bounds and the customizations that the
/// display list reads for it. A few words per node instead of a hash of its entries, and as
/// good as long as the entries are made from these alone; what else they are made from is
/// added where it is read.
fn node_content_hash(
    view: &SquooshView,
    bounds: &Rect,
    customization: Option<&impl Customized>,
) -> u64 {
    let mut hasher = DefaultHasher::new();
    view.unique_id().hash(&mut hasher);
    view.drawn_version().hash(&mut hasher);
    [bounds.x, bounds.y, bounds.width, bounds.height].map(f32::to_bits).hash(&mut hasher);
    customization.get_meter_value().map(f32::to_bits).hash(&mut hasher);
    customization.get_image_content().hash(&mut hasher);
    customization.get_external_image_content().hash(&mut hasher);
    customization.get_debug_outline().hash(&mut hasher);
    hasher.finish()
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

fn rectangular_clip_region(
    shape: &Shape,
    rect: &Rect,
    style: &Arc<Style>,
) -> Result<ClipRegion, Error> {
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
    use customizations::render_customizations::NodePositionOverride;
    use customizations::render_customizations::{ListCustomization, RenderCustomizationCollection};
    use customizations::render_customizations::{NodeSelector, RenderCustomizations};
    use customizations::{ExternalImageContent, ImageContentData};
    use dc_bundle::design_compose_definition::DesignComposeDefinition;
    use har_graphics_types::Color;
    use har_types::resources::ResourceToken;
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
        let clip_region = rectangular_clip_region(&shape, &rect, &style.clone().into()).unwrap();
        if let ClipRegion::Rect { rect: clip_rect, .. } = clip_region {
            assert_eq!(clip_rect, Rect::new(10.0, 10.0, 80.0, 80.0));
        } else {
            panic!("Expected Rect clip region");
        }

        // Center
        style.stroke.stroke_align = StrokeAlign::Center;
        let clip_region = rectangular_clip_region(&shape, &rect, &style.clone().into()).unwrap();
        if let ClipRegion::Rect { rect: clip_rect, .. } = clip_region {
            assert_eq!(clip_rect, Rect::new(5.0, 5.0, 90.0, 90.0));
        } else {
            panic!("Expected Rect clip region");
        }

        // Outside
        style.stroke.stroke_align = StrokeAlign::Outside;
        let clip_region = rectangular_clip_region(&shape, &rect, &style.clone().into()).unwrap();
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
            .generate_dl(&mut dl, &parent, parent.layout_params().bounds().cloned(), &mut bump, &StillSubtrees::default(), &mut KeptEntries::default())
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
            .generate_dl(&mut dl, &parent, parent.layout_params().bounds().cloned(), &mut bump, &StillSubtrees::default(), &mut KeptEntries::default())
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

    /// A view with layout bounds: a text when `text` is given, a rectangle otherwise.
    fn picture_test_view(
        name: &str,
        id: u32,
        bounds: Rect,
        text: Option<&str>,
        children: Vec<SquooshView>,
    ) -> SquooshView {
        let drawable = match text {
            Some(text) => Drawable::Text { content: text.to_string(), res_name: None },
            None => Drawable::Shape { shape: Shape::Rect { is_mask: false } },
        };
        picture_test_builder(name, id, bounds).drawable(drawable).children(children).build()
    }

    fn picture_test_builder(name: &str, id: u32, bounds: Rect) -> SquooshViewBuilder {
        SquooshViewBuilder::new().node_name(name.to_string()).unique_id(id).layout_params(
            SquooshViewParams {
                bounds: Some(bounds),
                view_size: Some(bounds.size()),
                transform: None,
                opacity: Some(1.0),
                backgrounds: Some(vec![]),
                stroke: Some(Default::default()),
                container_shape: None,
            },
        )
    }

    /// A root with two widgets, each with a text label.
    fn two_widgets() -> SquooshView {
        let widget = |name: &str, id: u32, x: f32, text: &str| {
            let label = picture_test_view(
                &format!("{name}/label"),
                id + 1,
                Rect::new(0.0, 0.0, 80.0, 20.0),
                Some(text),
                vec![],
            );
            picture_test_view(name, id, Rect::new(x, 0.0, 100.0, 50.0), None, vec![label])
        };
        picture_test_view(
            "root",
            1,
            Rect::new(0.0, 0.0, 200.0, 50.0),
            None,
            vec![widget("clock", 10, 0.0, "07:30"), widget("weather", 20, 100.0, "5 C")],
        )
    }

    /// The label of the widget `index` of `two_widgets`.
    fn label_mut(root: &mut SquooshView, index: usize) -> &mut SquooshView {
        root.children_mut().nth(index).unwrap().children_mut().next().unwrap()
    }

    /// Generates the display list of `root` and returns what `read` makes of it.
    fn generate<T>(
        root: &SquooshView,
        customizations: RenderCustomizations,
        read: impl FnOnce(&DisplayList) -> T,
    ) -> T {
        let doc = DesignComposeDefinition::default();
        let mut repository = SquooshVariantRepository::new(None);
        let mut prerenderer = create_test_prerenderer(&doc, customizations, &mut repository);
        generate_with(&mut prerenderer, root, read)
    }

    fn generate_with<T>(
        prerenderer: &mut PreRenderer,
        root: &SquooshView,
        read: impl FnOnce(&DisplayList) -> T,
    ) -> T {
        let mut backing = vec![core::mem::MaybeUninit::new(0u8); 16 * 1024 * 1024];
        let mut bump = rustutils::bump::Bump::new_slice(&mut backing);
        let entries = bump.alloc_vec(2048).unwrap();
        let mut dl = DisplayList::new(entries);
        prerenderer
            .generate_dl(&mut dl, root, root.layout_params().bounds().cloned(), &mut bump, &StillSubtrees::default(), &mut KeptEntries::default())
            .unwrap();
        read(&dl)
    }

    /// The id and the hash of every picture, from the end markers in their order.
    fn picture_hashes(dl: &DisplayList) -> Vec<(u32, u64)> {
        dl.iter()
            .filter_map(|entry| match entry.appearance {
                DisplayListAppearance::EndPicture { id, content_hash } => Some((id, content_hash)),
                _ => None,
            })
            .collect()
    }

    /// The picture markers, the texts and the transforms of the nodes of `levels`, in the
    /// order of the list.
    fn picture_markers(dl: &DisplayList, levels: std::ops::RangeInclusive<i32>) -> String {
        dl.iter()
            .filter_map(|entry| match &entry.appearance {
                DisplayListAppearance::PushTransform3D { level, .. } if levels.contains(level) => {
                    Some("push".to_string())
                }
                DisplayListAppearance::PopTransform3D { level } if levels.contains(level) => {
                    Some("pop".to_string())
                }
                DisplayListAppearance::BeginPicture { id } => Some(format!("begin {id}")),
                DisplayListAppearance::EndPicture { id, .. } => Some(format!("end {id}")),
                DisplayListAppearance::Text { text, .. } => Some(format!("text {text}")),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    #[test]
    fn test_widgets_are_pictures_with_the_transform_outside() {
        let markers =
            generate(&two_widgets(), RenderCustomizations::new(), |dl| picture_markers(dl, 1..=1));
        // The children of the root, each inside its own transform, with its entries complete.
        assert_eq!(
            markers,
            "push, begin 10, text 07:30, end 10, pop, \
             push, begin 20, text 5 C, end 20, pop"
        );
    }

    #[test]
    fn test_a_picture_hash_follows_what_the_picture_draws() {
        let hashes =
            |root: &SquooshView, customizations| generate(root, customizations, picture_hashes);
        let mut root = two_widgets();
        let first = hashes(&root, RenderCustomizations::new());
        assert_eq!(first.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [10, 20]);
        assert_eq!(hashes(&root, RenderCustomizations::new()), first, "nothing changed");

        // The clock's text, set in place as a frame sets it.
        label_mut(&mut root, 0).set_text("07:31".to_string());
        let minute_later = hashes(&root, RenderCustomizations::new());
        assert_ne!(minute_later[0], first[0], "the clock's picture changed");
        assert_eq!(minute_later[1], first[1], "the weather's did not");

        // A text that only the text helper knows: the view still says 07:31.
        let mut customizations = RenderCustomizations::new();
        customizations.set_text_content("clock/label", "07:32");
        let customized = hashes(&root, customizations);
        assert_ne!(customized[0], minute_later[0]);
        assert_eq!(customized[1], minute_later[1]);

        // A moved widget keeps its picture: its position is in the transform outside.
        let mut customizations = RenderCustomizations::new();
        customizations
            .set_node_position_override("weather", NodePositionOverride::new(Some(120.0), None));
        assert_eq!(hashes(&root, customizations), minute_later, "moved as a whole");

        // A node moved inside a picture changes the picture. The weather's picture ends
        // last, also when the frame has a picture inside it.
        let mut customizations = RenderCustomizations::new();
        customizations.set_node_position_override(
            "weather/label",
            NodePositionOverride::new(None, Some(8.0)),
        );
        let label_moved = hashes(&root, customizations);
        assert_eq!(label_moved[0], minute_later[0]);
        assert_ne!(label_moved.last(), minute_later.last());

        // What a customization makes the display list draw for a node.
        let customize: [fn(&mut RenderCustomizations); 4] = [
            |c| c.set_debug_outline("weather/label", Color::BLACK),
            |c| c.set_meter_value("weather/label", 0.5),
            |c| c.set_external_image("weather", ExternalImageContent::new("camera")),
            |c| c.set_image("weather", ImageContentData::new(ResourceToken::new(1, 2), 8, 8)),
        ];
        for customize in customize {
            let mut customizations = RenderCustomizations::new();
            customize(&mut customizations);
            let customized = hashes(&root, customizations);
            assert_eq!(customized[0], minute_later[0]);
            assert_ne!(customized[1], minute_later[1]);
        }

        // A tree built again draws the same, but no picture of the old one is taken for it.
        let mut rebuilt = two_widgets();
        label_mut(&mut rebuilt, 0).set_text("07:31".to_string());
        let rebuilt = hashes(&rebuilt, RenderCustomizations::new());
        assert_ne!(rebuilt[0], minute_later[0]);
        assert_ne!(rebuilt[1], minute_later[1]);

        // The layout bounds of a node: the layout writes them every frame, so they are not
        // in the view's drawn version.
        label_mut(&mut root, 1).set_layout_bounds(Rect::new(0.0, 0.0, 90.0, 20.0));
        let laid_out = hashes(&root, RenderCustomizations::new());
        assert_eq!(laid_out[0], minute_later[0]);
        assert_ne!(laid_out[1], minute_later[1]);
    }

    #[test]
    fn test_a_picture_hash_follows_the_language_of_its_texts() {
        use har_platform_api::i18n::api::LocalizedContentProvider;
        use har_platform_api::i18n::locale::Locale;
        use har_platform_api::i18n::localized_resource::{
            LocalizedResource, LocalizedText, LocalizedTextList,
        };
        use squoosh::drawable::text::TextStyle;
        use squoosh::drawable::text::{FontStyle, LineHeight, StyledTextRun, TextDecoration};
        use std::sync::{Arc, Mutex};

        /// Has every text in every language: the text says which one.
        struct AllLanguages(Locale);
        impl LocalizedContentProvider for AllLanguages {
            fn set_locale(&mut self, locale: &Locale) {
                self.0 = locale.clone();
            }
            fn current_locale(&self) -> &Locale {
                &self.0
            }
            fn localize(&self, locale: &Locale, name: &String) -> Option<LocalizedResource> {
                let text = LocalizedText::new(format!("{name} in {locale:?}"));
                match name.as_str() {
                    "plain" => Some(LocalizedResource::Text(text)),
                    "styled" => {
                        Some(LocalizedResource::TextList(LocalizedTextList { texts: vec![text] }))
                    }
                    _ => None,
                }
            }
        }

        // Three widgets: a text and a styled text with a resource, and a text without one.
        let bounds = Rect::new(0.0, 0.0, 80.0, 20.0);
        let run = StyledTextRun {
            text: "styled".to_string(),
            style: TextStyle {
                text_color: Background::Clear,
                font_size: 12.0,
                font_family: None,
                font_weight: 400.0,
                font_style: FontStyle::Normal,
                letter_spacing: 0.0,
                line_height: LineHeight::Pixels(20.0),
                text_decoration: TextDecoration::None,
            },
        };
        let plain = Drawable::Text { content: "plain".into(), res_name: Some("plain".into()) };
        let styled = Drawable::StyledText { content: vec![run], res_name: Some("styled".into()) };
        let children = vec![
            picture_test_builder("plain", 10, bounds).drawable(plain).build(),
            picture_test_builder("styled", 20, bounds).drawable(styled).build(),
            picture_test_view("fixed", 30, bounds, Some("fixed"), vec![]),
        ];
        let root = picture_test_view("root", 1, bounds, None, children);

        let hashes = |language: &str| {
            let doc = DesignComposeDefinition::default();
            let mut repository = SquooshVariantRepository::new(None);
            let mut prerenderer = PreRenderer::new(
                std::time::Instant::now(),
                &doc,
                &None,
                None,
                RenderCustomizations::new(),
                None,
                Arc::new(Mutex::new(AllLanguages(Locale::LocaleString(language.to_string())))),
                None,
                &mut repository,
                Arc::new(Mutex::new(std::collections::HashMap::new())),
            );
            generate_with(&mut prerenderer, &root, picture_hashes)
        };

        let english = hashes("en");
        assert_eq!(hashes("en"), english);
        // The views are the same, the texts that are drawn for them are not.
        let german = hashes("de");
        assert_ne!(german[0], english[0], "the text");
        assert_ne!(german[1], english[1], "the styled text");
        assert_eq!(german[2], english[2], "the text without a resource");
    }

    #[test]
    fn test_a_picture_hash_follows_the_baseline_shifts_of_a_row() {
        // A baseline row of two texts, the only widget of the root.
        let text = |name: &str, id: u32, bounds: Rect| {
            picture_test_builder(name, id, bounds)
                .style(Style {
                    text_align_vertical: TextAlignVertical::Baseline,
                    opacity: 1.0,
                    ..Default::default()
                })
                .drawable(Drawable::Text { content: name.to_string(), res_name: None })
                .build()
        };
        let mut row_style = Style { opacity: 1.0, ..Default::default() };
        row_style.layout.align_items = AlignItems::Baseline;
        let row = picture_test_builder("row", 10, Rect::new(0.0, 0.0, 100.0, 36.0))
            .style(row_style)
            .children(vec![
                text("speed", 11, Rect::new(0.0, 1.0, 43.0, 32.0)),
                text("unit", 12, Rect::new(50.0, 14.0, 44.0, 20.0)),
            ])
            .build();
        let root = picture_test_view("root", 1, Rect::new(0.0, 0.0, 100.0, 36.0), None, vec![row]);

        // The shifts come from the baselines that the layout measured, here as in
        // test_generate_dl_baseline_text_only.
        let hashes = |unit_baseline: f32| {
            let doc = DesignComposeDefinition::default();
            let mut repository = SquooshVariantRepository::new(None);
            let mut prerenderer =
                create_test_prerenderer(&doc, RenderCustomizations::new(), &mut repository);
            prerenderer.text_helper.baseline_cache.lock().unwrap().insert(11, 27.44);
            prerenderer.text_helper.baseline_cache.lock().unwrap().insert(12, unit_baseline);
            generate_with(&mut prerenderer, &root, picture_hashes)
        };

        let first = hashes(16.66);
        assert_eq!(first.len(), 1);
        assert_eq!(hashes(16.66), first);
        // Another font was loaded and measured: no view changed, the row is drawn shifted.
        assert_ne!(hashes(12.0), first);
    }

    #[test]
    fn test_a_picture_hash_follows_the_style_a_frame_draws() {
        let hashes =
            |root: &SquooshView| generate(root, RenderCustomizations::new(), picture_hashes);
        let frame = |root: &mut SquooshView, parent_opacity: f32| {
            let label = label_mut(root, 1);
            let bounds = *label.layout_params().bounds().unwrap();
            label.apply_customization(
                None::<&RenderCustomizationCollection>,
                parent_opacity,
                &bounds,
            );
        };
        let mut root = two_widgets();

        // A frame makes the drawn style of the weather label, as the animation pass does.
        frame(&mut root, 1.0);
        let drawn = hashes(&root);
        frame(&mut root, 1.0);
        assert_eq!(hashes(&root), drawn, "the same frame again: the pictures are kept");

        // The next frame draws the label fainter: an animation, or the opacity of a node
        // above it. No customization of the label and nothing in its resolved style says so.
        frame(&mut root, 0.5);
        let faded = hashes(&root);
        assert_eq!(faded[0], drawn[0], "the clock is drawn as before");
        assert_ne!(faded[1], drawn[1], "the weather is not");
    }

    #[test]
    fn test_a_list_row_is_a_picture_inside_its_widget() {
        // The rows have the names that the overrides pass gives the clones of a list item;
        // what is inside a clone keeps its name.
        let row = |name: &str, id: u32, y: f32, text: &str| {
            let label_bounds = Rect::new(0.0, 0.0, 80.0, 20.0);
            let label = picture_test_view("label", id + 1, label_bounds, Some(text), vec![]);
            picture_test_view(name, id, Rect::new(0.0, y, 100.0, 20.0), None, vec![label])
        };
        let list = picture_test_view(
            "list",
            20,
            Rect::new(0.0, 0.0, 100.0, 50.0),
            None,
            vec![row("list@$List-a", 30, 0.0, "a"), row("list@$List-b", 40, 20.0, "b")],
        );
        let mut root =
            picture_test_view("root", 1, Rect::new(0.0, 0.0, 100.0, 50.0), None, vec![list]);

        let markers = generate(&root, RenderCustomizations::new(), |dl| picture_markers(dl, 1..=2));
        assert_eq!(
            markers,
            "push, begin 20, \
             push, begin 30, text a, end 30, pop, \
             push, begin 40, text b, end 40, pop, \
             end 20, pop"
        );

        let hashes =
            |root: &SquooshView, customizations| generate(root, customizations, picture_hashes);
        let first = hashes(&root, RenderCustomizations::new());
        assert_eq!(first.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [30, 40, 20]);

        // A scrolling list moves its rows: the rows are drawn as before, the list is not.
        let mut customizations = RenderCustomizations::new();
        customizations.set_node_position_override(
            "list@$List-b",
            NodePositionOverride::new(None, Some(12.0)),
        );
        let scrolled = hashes(&root, customizations);
        assert_eq!(scrolled[0], first[0], "row a");
        assert_eq!(scrolled[1], first[1], "row b moved as a whole");
        assert_ne!(scrolled[2], first[2], "the list draws row b somewhere else");

        // What a row draws is drawn by the list too.
        let row_b = root.children_mut().next().unwrap().children_mut().nth(1).unwrap();
        row_b.children_mut().next().unwrap().set_text("B".to_string());
        let changed = hashes(&root, RenderCustomizations::new());
        assert_eq!(changed[0], first[0], "row a");
        assert_ne!(changed[1], first[1], "row b");
        assert_ne!(changed[2], first[2], "the list");
    }

    #[test]
    fn test_a_node_moved_by_a_position_override_is_a_picture_of_its_own() {
        // The clock's label at `x`, as an app slides a card or a page.
        let label_at = |x: f32| {
            let mut customizations = RenderCustomizations::new();
            customizations.set_node_position_override(
                "clock/label",
                NodePositionOverride::new(Some(x), None),
            );
            customizations
        };
        let mut root = two_widgets();

        // The label's transform, which holds where the override puts it, stays outside the
        // label's picture. The weather's label is not moved: it is drawn with its widget.
        let markers = generate(&root, label_at(10.0), |dl| picture_markers(dl, 1..=2));
        assert_eq!(
            markers,
            "push, begin 10, push, begin 11, text 07:30, end 11, pop, end 10, pop, \
             push, begin 20, push, text 5 C, pop, end 20, pop"
        );

        let hashes = |root: &SquooshView, x: f32| generate(root, label_at(x), picture_hashes);
        let at_10 = hashes(&root, 10.0);
        assert_eq!(at_10.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [11, 10, 20]);
        assert_eq!(hashes(&root, 10.0), at_10, "nothing changed");

        // A frame of the move: the label is placed, not drawn again.
        let at_20 = hashes(&root, 20.0);
        assert_eq!(at_20[0], at_10[0], "the label moved as a whole");
        assert_ne!(at_20[1], at_10[1], "the clock draws the label somewhere else");
        assert_eq!(at_20[2], at_10[2], "the weather");

        // What the moved label draws is in its picture and in the clock's.
        label_mut(&mut root, 0).set_text("07:31".to_string());
        let minute_later = hashes(&root, 20.0);
        assert_ne!(minute_later[0], at_20[0], "the label");
        assert_ne!(minute_later[1], at_20[1], "the clock");
        assert_eq!(minute_later[2], at_20[2], "the weather");
    }

    /// A page with two cards: "a" with a label, "b" with a "b/camera" node.
    fn page_with_two_cards(label: &str) -> SquooshView {
        let card = |name: &str, id: u32, x: f32, child: SquooshView| {
            picture_test_view(name, id, Rect::new(x, 0.0, 100.0, 50.0), None, vec![child])
        };
        let label =
            picture_test_view("a/label", 12, Rect::new(0.0, 0.0, 80.0, 20.0), Some(label), vec![]);
        let camera = picture_test_view("b/camera", 14, Rect::new(0.0, 0.0, 80.0, 40.0), None, vec![]);
        let page = picture_test_view(
            "page",
            10,
            Rect::new(0.0, 0.0, 200.0, 50.0),
            None,
            vec![card("a", 11, 0.0, label), card("b", 13, 100.0, camera)],
        );
        picture_test_view("root", 1, Rect::new(0.0, 0.0, 200.0, 50.0), None, vec![page])
    }

    #[test]
    fn test_the_nodes_beside_live_content_are_pictures_of_their_own() {
        let with_camera = || {
            let mut customizations = RenderCustomizations::new();
            customizations.set_external_image("b/camera", ExternalImageContent::new("camera"));
            customizations
        };
        let markers = |customizations| {
            generate(&page_with_two_cards("07:30"), customizations, |dl| picture_markers(dl, 9..=9))
        };

        // Without live content the page is one picture.
        assert_eq!(markers(RenderCustomizations::new()), "begin 10, text 07:30, end 10");
        // The camera is drawn live: the page, the camera's card and the camera are no
        // pictures. The card beside the camera is a picture of its own.
        assert_eq!(markers(with_camera()), "begin 11, text 07:30, end 11");

        // A change in the card beside the camera changes that card's picture.
        let mut root = page_with_two_cards("07:30");
        let hashes = |root: &SquooshView| {
            generate(root, with_camera(), picture_hashes)
                .into_iter()
                .collect::<std::collections::HashMap<u32, u64>>()
        };
        let before = hashes(&root);
        let page = root.children_mut().next().unwrap();
        let label = page.children_mut().next().unwrap().children_mut().next().unwrap();
        label.set_text("07:31".to_string());
        let after = hashes(&root);
        assert_ne!(after[&11], before[&11], "the card with the label");
        assert_eq!(after.len(), 1, "the card with the label is the only picture");
    }

    #[test]
    fn test_a_kept_tree_is_walked_once_for_its_live_nodes() {
        use crate::pre_render_cache::PreRenderCache;
        use dc_bundle::definition::NodeQuery;
        use dc_bundle::variable::VariableMap;

        let doc = DesignComposeDefinition {
            variable_map: protobuf::MessageField::some(VariableMap::default()),
            ..Default::default()
        };
        let mut repository = SquooshVariantRepository::new(None);
        repository.insert(NodeQuery::name("root").encode(), two_widgets());
        // A frame through the whole pipeline, on the tree that `cache` keeps: the ids of its
        // pictures.
        let mut frame = |cache: &mut PreRenderCache, customizations: RenderCustomizations| {
            let mut backing = vec![core::mem::MaybeUninit::new(0u8); 16 * 1024 * 1024];
            let capacity = backing.len();
            let mut bump = rustutils::bump::Bump::new_slice(&mut backing);
            let mut prerenderer = create_test_prerenderer(&doc, customizations, &mut repository);
            let (dl, _) = prerenderer.render("root", cache, vec![], &mut bump, capacity).unwrap();
            picture_hashes(&dl).into_iter().map(|(id, _)| id).collect::<Vec<_>>()
        };
        // The weather shows a camera. The clock fades, which keeps the tree.
        let with_camera = |clock_opacity: f32| {
            let mut customizations = RenderCustomizations::new();
            customizations.set_external_image("weather/label", ExternalImageContent::new("camera"));
            customizations.set_opacity("clock/label", clock_opacity);
            customizations
        };
        let walks = pass_timing::live_walks();

        let mut cache = PreRenderCache::default();
        assert_eq!(frame(&mut cache, with_camera(1.0)), [10], "the clock, beside the camera");
        assert_eq!(pass_timing::live_walks() - walks, 1);
        assert_eq!(frame(&mut cache, with_camera(0.5)), [10]);
        assert_eq!(frame(&mut cache, with_camera(0.2)), [10]);
        assert_eq!(pass_timing::live_walks() - walks, 1, "the kept tree is not walked again");

        // A text where the design has another one: a new tree, with new nodes to find.
        let mut renamed = with_camera(0.2);
        renamed.set_text_content("clock/label", "07:31");
        assert_eq!(frame(&mut cache, renamed.clone()), [10]);
        assert_eq!(pass_timing::live_walks() - walks, 2, "a new tree is walked");
        assert_eq!(frame(&mut cache, renamed), [10]);
        assert_eq!(pass_timing::live_walks() - walks, 2);

        // The camera goes, and no node is live. It comes back: the nodes are found again.
        let mut without = RenderCustomizations::new();
        without.set_text_content("clock/label", "07:31");
        assert!(frame(&mut cache, without).contains(&20), "the weather is a picture again");
        let mut back = with_camera(1.0);
        back.set_text_content("clock/label", "07:31");
        assert_eq!(frame(&mut cache, back), [10]);
        assert_eq!(pass_timing::live_walks() - walks, 3);
    }

    #[test]
    fn test_the_frames_of_a_kept_tree_keep_their_picture_hashes() {
        use crate::pre_render_cache::PreRenderCache;
        use dc_bundle::definition::NodeQuery;
        use dc_bundle::variable::VariableMap;

        let doc = DesignComposeDefinition {
            variable_map: protobuf::MessageField::some(VariableMap::default()),
            ..Default::default()
        };
        let mut repository = SquooshVariantRepository::new(None);
        repository.insert(NodeQuery::name("root").encode(), two_widgets());
        // A frame through the whole pipeline, on the tree that `cache` keeps.
        let mut frame = |cache: &mut PreRenderCache, customizations: RenderCustomizations| {
            let mut backing = vec![core::mem::MaybeUninit::new(0u8); 16 * 1024 * 1024];
            let capacity = backing.len();
            let mut bump = rustutils::bump::Bump::new_slice(&mut backing);
            let mut prerenderer = create_test_prerenderer(&doc, customizations, &mut repository);
            let (dl, _) = prerenderer.render("root", cache, vec![], &mut bump, capacity).unwrap();
            // The two widgets. The root is a picture too while nothing in the tree changes.
            let mut hashes = picture_hashes(&dl);
            hashes.retain(|(id, _)| [10, 20].contains(id));
            hashes
        };

        let mut cache = PreRenderCache::default();
        let first = frame(&mut cache, RenderCustomizations::new());
        assert_eq!(first.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [10, 20]);
        // The same tree is laid out, animated and drawn again: nothing a frame writes into
        // it may look like a change.
        assert_eq!(frame(&mut cache, RenderCustomizations::new()), first);
        assert_eq!(frame(&mut cache, RenderCustomizations::new()), first);

        // A customization that reaches the display list through the drawn style only.
        let mut customizations = RenderCustomizations::new();
        customizations.set_opacity("weather/label", 0.5);
        let dimmed = frame(&mut cache, customizations.clone());
        assert_eq!(dimmed[0], first[0], "the clock is drawn as before");
        assert_ne!(dimmed[1], first[1], "the weather is not");
        assert_eq!(frame(&mut cache, customizations), dimmed);

        // Another tree of the same design: its pictures are not the first tree's.
        let other = frame(&mut PreRenderCache::default(), RenderCustomizations::new());
        assert_ne!(other[0], first[0]);
        assert_ne!(other[1], first[1]);
    }

    /// The animation pass of a frame on a tree built by hand: every view gets its drawn style.
    fn draw_styles(view: &mut SquooshView) {
        let bounds = *view.layout_params().bounds().unwrap();
        view.apply_customization(None::<&RenderCustomizationCollection>, 1.0, &bounds);
        for child in view.children_mut() {
            draw_styles(child);
        }
    }

    /// A style that owns heap memory: a copy of it allocates.
    fn style_with_heap_memory() -> Style {
        let solid = Background::Solid { color: Color::BLACK, opacity: 1.0 };
        let mut style = Style {
            opacity: 1.0,
            font_family: Some("Inter".to_string()),
            background: vec![solid.clone(), solid.clone()],
            ..Default::default()
        };
        style.stroke.strokes = vec![solid];
        style
    }

    /// The address of the style that an entry holds, with the kind of the entry.
    fn entry_styles(dl: &DisplayList) -> Vec<(&'static str, *const Style)> {
        dl.iter()
            .filter_map(|entry| match &entry.appearance {
                DisplayListAppearance::Rect { style, .. } => Some(("rect", Arc::as_ptr(style))),
                DisplayListAppearance::Text { style, .. } => Some(("text", Arc::as_ptr(style))),
                DisplayListAppearance::PushClipRegion {
                    clip_region: ClipRegion::Rect { style, .. },
                    ..
                } => Some(("clip", Arc::as_ptr(style))),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn test_the_entries_of_a_view_hold_its_drawn_style() {
        // A widget that clips its label: a rectangle and a clip region from the widget, a text
        // from the label.
        let bounds = Rect::new(0.0, 0.0, 100.0, 50.0);
        let label = picture_test_builder("label", 11, bounds)
            .style(style_with_heap_memory())
            .drawable(Drawable::Text { content: "07:30".to_string(), res_name: None })
            .build();
        let widget = picture_test_builder("widget", 10, bounds)
            .style(Style { overflow: Overflow::Hidden, ..style_with_heap_memory() })
            .drawable(Drawable::Shape { shape: Shape::Rect { is_mask: false } })
            .children(vec![label])
            .build();
        let mut root = picture_test_builder("root", 1, bounds).children(vec![widget]).build();
        draw_styles(&mut root);

        let styles = generate(&root, RenderCustomizations::new(), entry_styles);
        let widget = &root.children()[0];
        let widget_style: *const Style = widget.drawn_style();
        let label_style: *const Style = widget.children()[0].drawn_style();
        // Not copies: the style of the view itself, in every entry made from the view.
        assert_eq!(styles, [("rect", widget_style), ("clip", widget_style), ("text", label_style)]);
    }

    /// The blocks that generating the display list of `root` allocates.
    fn generation_allocations(root: &SquooshView, customizations: RenderCustomizations) -> usize {
        use crate::pre_renderer::alloc_count::count_allocations;
        let doc = DesignComposeDefinition::default();
        let mut repository = SquooshVariantRepository::new(None);
        let mut prerenderer = create_test_prerenderer(&doc, customizations, &mut repository);
        let mut backing = vec![core::mem::MaybeUninit::new(0u8); 16 * 1024 * 1024];
        let mut bump = rustutils::bump::Bump::new_slice(&mut backing);
        let mut dl = DisplayList::new(bump.alloc_vec(2048).unwrap());
        let bounds = root.layout_params().bounds().cloned();
        let (result, allocations) =
            count_allocations(|| prerenderer.generate_dl(&mut dl, root, bounds, &mut bump, &StillSubtrees::default(), &mut KeptEntries::default()));
        result.unwrap();
        allocations
    }

    /// `two_widgets` with `style` on every view, after a frame's animation pass.
    fn two_widgets_styled(style: &Style) -> SquooshView {
        let text = |name: &str, id: u32, text: &str| {
            picture_test_builder(name, id, Rect::new(0.0, 0.0, 80.0, 20.0))
                .style(style.clone())
                .drawable(Drawable::Text { content: text.to_string(), res_name: None })
                .build()
        };
        let rect = |name: &str, id: u32, children: Vec<SquooshView>| {
            picture_test_builder(name, id, Rect::new(0.0, 0.0, 100.0, 50.0))
                .style(style.clone())
                .drawable(Drawable::Shape { shape: Shape::Rect { is_mask: false } })
                .children(children)
                .build()
        };
        let clock = rect("clock", 10, vec![text("clock/label", 11, "07:30")]);
        let weather = rect("weather", 20, vec![text("weather/label", 21, "5 C")]);
        let mut root = rect("root", 1, vec![clock, weather]);
        draw_styles(&mut root);
        root
    }

    #[test]
    fn test_generation_allocates_nothing_for_the_styles() {
        let plain = Style { opacity: 1.0, ..Default::default() };
        let plain =
            generation_allocations(&two_widgets_styled(&plain), RenderCustomizations::new());
        let heavy = generation_allocations(
            &two_widgets_styled(&style_with_heap_memory()),
            RenderCustomizations::new(),
        );
        // A copy of a style with backgrounds, strokes and a font family is three blocks. The
        // same tree with such styles allocates as much as with plain ones: no entry copies.
        assert_eq!(heavy, plain);
    }

    #[test]
    fn test_generation_allocates_nothing_for_the_customizations() {
        let style = Style { opacity: 1.0, ..Default::default() };
        let none = generation_allocations(&two_widgets_styled(&style), RenderCustomizations::new());
        // Customizations of nodes that this tree does not have: the walk never reads them.
        let mut many = RenderCustomizations::new();
        for node in 0..50 {
            many.set_opacity(format!("elsewhere {node}"), 0.5);
        }
        assert_eq!(generation_allocations(&two_widgets_styled(&style), many), none);
    }

    #[test]
    fn test_generation_leaves_the_customizations_where_they_were() {
        let mut customizations = RenderCustomizations::new();
        customizations.set_opacity("weather/label", 0.5);
        let doc = DesignComposeDefinition::default();
        let mut repository = SquooshVariantRepository::new(None);
        let mut prerenderer =
            create_test_prerenderer(&doc, customizations.clone(), &mut repository);

        let mut root = two_widgets();
        generate_with(&mut prerenderer, &root, |_| ());
        assert_eq!(*prerenderer.customizations, customizations);

        // Also after a walk that gave up: here the arena has room for the entries and for
        // little else, so a long text does not fit.
        label_mut(&mut root, 0).set_text("-".repeat(1000));
        let size = 64 * std::mem::size_of::<DisplayListEntry>() + 64;
        let mut backing = vec![core::mem::MaybeUninit::new(0u8); size];
        let mut bump = rustutils::bump::Bump::new_slice(&mut backing);
        let mut dl = DisplayList::new(bump.alloc_vec(64).unwrap());
        let bounds = root.layout_params().bounds().cloned();
        assert!(prerenderer.generate_dl(&mut dl, &root, bounds, &mut bump, &StillSubtrees::default(), &mut KeptEntries::default()).is_err());
        assert_eq!(*prerenderer.customizations, customizations);
    }

    #[test]
    fn test_the_frames_of_a_kept_tree_share_their_styles() {
        use crate::pre_render_cache::PreRenderCache;
        use dc_bundle::definition::NodeQuery;
        use dc_bundle::variable::VariableMap;

        let doc = DesignComposeDefinition {
            variable_map: protobuf::MessageField::some(VariableMap::default()),
            ..Default::default()
        };
        let mut repository = SquooshVariantRepository::new(None);
        repository.insert(NodeQuery::name("root").encode(), two_widgets());
        let mut cache = PreRenderCache::default();
        // A frame through the whole pipeline: the addresses of the styles of its two texts.
        let mut frame = |customizations: RenderCustomizations| {
            let mut backing = vec![core::mem::MaybeUninit::new(0u8); 16 * 1024 * 1024];
            let capacity = backing.len();
            let mut bump = rustutils::bump::Bump::new_slice(&mut backing);
            let mut prerenderer = create_test_prerenderer(&doc, customizations, &mut repository);
            let (dl, _) =
                prerenderer.render("root", &mut cache, vec![], &mut bump, capacity).unwrap();
            let texts: Vec<_> =
                entry_styles(&dl).into_iter().filter(|(kind, _)| *kind == "text").collect();
            (texts[0].1, texts[1].1)
        };

        let first = frame(RenderCustomizations::new());
        // The tree is kept, and so are its styles: a frame that changes nothing makes none.
        assert_eq!(frame(RenderCustomizations::new()), first);

        // The weather label is drawn with another style, the clock's stays the one it was.
        let mut customizations = RenderCustomizations::new();
        customizations.set_opacity("weather/label", 0.5);
        let dimmed = frame(customizations.clone());
        assert_eq!(dimmed.0, first.0);
        assert_ne!(dimmed.1, first.1);
        assert_eq!(frame(customizations), dimmed);
    }
}
