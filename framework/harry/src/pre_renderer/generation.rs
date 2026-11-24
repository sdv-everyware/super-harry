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
    maybe_get_rotation_meter, progress_meter_bounds_hold_start_y,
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
use squoosh::drawable::style::Overflow;
use squoosh::drawable::style::StrokeAlign;
use squoosh::drawable::style::StrokeWeight;
use squoosh::drawable::style::Style;
use squoosh::drawable::transform::Transform;
use squoosh::transform::DecomposedMatrix2D;
use squoosh::view::SquooshView;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// Helper macro to conditionally include a name in DisplayListEntry.
/// The name is included if `_override` is true, if debug assertions are enabled or
/// if the "force-include-dl-names" feature is enabled.
macro_rules! get_name {
    ($name:expr, $override:expr) => {
        if $override || cfg!(debug_assertions) || cfg!(feature = "force-include-dl-names") {
            Some($name)
        } else {
            None
        }
    };
}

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
    pub fn generate_dl(
        &mut self,
        dl: &mut DisplayList,
        view: &SquooshView,
        parent_absolute_bounds: Option<Rect>,
    ) {
        let mut pictures = Vec::new();
        // Shared for the walk, not cloned: the walk only reads them.
        let customizations = self.customizations.clone();
        self.generate_dl_recursive(
            dl,
            view,
            None,
            &customizations,
            0,
            parent_absolute_bounds,
            &mut pictures,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn generate_dl_recursive(
        &mut self,
        outer_dl: &mut DisplayList,
        view: &SquooshView,
        parent: Option<&SquooshView>,
        customizations: &RenderCustomizations,
        level: i32,
        parent_absolute_bounds: Option<Rect>,
        pictures: &mut Vec<DefaultHasher>,
    ) {
        // the style of this frame: customizations and animation applied; shared with the
        // entries, which carry it without a copy
        let shared_style = view.drawn_style_shared();
        let style: &Style = &shared_style;
        let view_name = view.node_name();
        let Some(bounds) = view.layout_params().bounds().copied() else {
            log::warn!("Node {} has no layout bounds. Skipping render.", view_name);
            return;
        };

        let view_customization = customizations.get(view_name);
        // When a view is not visible, avoid
        // - calculating anything about the view including bounds, meter, customizations, etc..
        // - drawing it, its masks and children.
        // , but only if the opacity is also zero
        let node_visible = view_customization.get_visibility().unwrap_or(true);
        let node_opacity = view_customization.get_opacity().unwrap_or(1.0);
        let should_render_subtree = node_visible && node_opacity > 0.0;

        if !should_render_subtree {
            return;
        }

        // We provide lots of debug information during display list build.
        // To view this information run at log level `trace`.
        log::trace!("generate_dl ---> Node Name: {}", view_name);
        log::trace!("  bounds: {:?}", bounds);

        // Where the node is drawn: its layout position, or a NodePositionOverride in its place.
        let (x, y) = match view_customization.get_node_position_override() {
            Some(position_override) => (
                position_override.x().unwrap_or(bounds.x),
                position_override.y().unwrap_or(bounds.y),
            ),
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
        outer_dl.push(DisplayListEntry {
            bounds,
            absolute_bounds,
            appearance: DisplayListAppearance::PushTransform3D { transform: matrix.clone(), level },
            name: get_name!(format!("{}_PushTransform", view_name), false),
            interactive: false,
        });
        let pop_transform = DisplayListEntry {
            bounds,
            absolute_bounds,
            appearance: DisplayListAppearance::PopTransform3D { level },
            name: get_name!(format!("{}_PopTransform", view_name), false),
            interactive: false,
        };

        // A picture: the subtree drawn in its own coordinates (the transform above is outside),
        // so the renderer keeps it and draws it from what it kept while its content is the
        // same, wherever it moved to (display_list BeginPicture). Pictures are the widgets
        // (the children of the root), the rows of lists (clones, moved by position
        // overrides when a list scrolls) and every node the app moves by a position override
        // (a sheet's card, a page that slides): what moves as a whole is drawn once and then
        // only placed, as a view with its own render node on Android or a repaint boundary
        // in Flutter. A moving node inside a picture changes only the picture it is in.
        let is_picture = level == 1
            || view_name.contains("@$List-")
            || view_customization.get_node_position_override().is_some();
        // The picture's entries follow in place; its BeginPicture gets the hash of the subtree
        // when the subtree is done (the entries are not buffered: every move of an entry
        // showed in the profile).
        let begin_index = outer_dl.len();
        if is_picture {
            pictures.push(DefaultHasher::new());
            outer_dl.push(DisplayListEntry {
                bounds,
                absolute_bounds,
                appearance: DisplayListAppearance::BeginPicture {
                    id: view.unique_id(),
                    content_hash: 0,
                },
                name: get_name!(format!("{}_BeginPicture", view_name), false),
                interactive: false,
            });
        }
        let dl: &mut DisplayList = outer_dl;
        // What this node draws, into the hash of every picture it is in: the view's drawn
        // version (its drawn style, text and bounds, squoosh) and the customizations the
        // entries below read. Cheaper than hashing the entries, and exact as long as the
        // entries are made from these alone. The position of a picture's own root is in
        // the transform outside it: not in its hash, in the hashes of the pictures around
        // it, where that transform is recorded.
        let node_hash = node_content_hash(view, view_customization, true);
        let own_hash =
            if is_picture { node_content_hash(view, view_customization, false) } else { node_hash };
        let (own, outer) = pictures
            .split_last_mut()
            .map_or((None, &mut [][..]), |(own, outer)| (Some(own), outer));
        for hasher in outer {
            node_hash.hash(hasher);
        }
        if let Some(hasher) = own {
            (if is_picture { own_hash } else { node_hash }).hash(hasher);
        }

        // Check for a rotation-style meter customization here.
        if let Some(xform) = maybe_get_rotation_meter(style, view_customization) {
            dl.push(DisplayListEntry {
                bounds,
                absolute_bounds,
                appearance: DisplayListAppearance::PushTransform3D { transform: xform, level },
                name: get_name!(format!("{}_RotationMeterPushTransform", view_name), false),
                interactive: false,
            });
            trailing_entries.push(DisplayListEntry {
                bounds,
                absolute_bounds,
                appearance: DisplayListAppearance::PopTransform3D { level },
                name: get_name!(format!("{}_RotationMeterPopTransform", view_name), false),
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
        // meter rectangle ends up at the right place). Only a vertical meter has
        // its start in the bounds: a horizontal one keeps its layout y.
        if override_rect.is_some() && progress_meter_bounds_hold_start_y(style) {
            let xform = Transform::make_translate(0.0, -bounds.y, 0.0);
            dl.push(DisplayListEntry {
                bounds,
                absolute_bounds,
                appearance: DisplayListAppearance::PushTransform3D { transform: xform, level },
                name: get_name!(format!("{}_ProgressMeterPushTransform", view_name), false),
                interactive: false,
            });
            trailing_entries.push(DisplayListEntry {
                bounds,
                absolute_bounds,
                appearance: DisplayListAppearance::PopTransform3D { level },
                name: get_name!(format!("{}_ProgressMeterPopTransform", view_name), false),
                interactive: false,
            });
        }
        // Only visible items are interactive. When a node becomes invisible, might still animate
        // its opacity towards zero, but it should be already not interactive.
        let interactive = node_visible && view_customization.is_interactive().unwrap_or_default();
        // Try to generate a display list entry for this view's drawable data
        // (if any).
        match &view.drawable() {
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
                            appearance: DisplayListAppearance::Rect {
                                style: shared_style.clone(),
                                rect,
                            },
                            name: get_name!(view_name.to_string(), interactive),
                            interactive,
                        });

                        if matches!(style.overflow, Overflow::Hidden) {
                            dl.push(DisplayListEntry {
                                bounds,
                                absolute_bounds,
                                appearance: DisplayListAppearance::PushClipRegion {
                                    clip_region: rectangular_clip_region(
                                        shape,
                                        &rect,
                                        &shared_style,
                                    )
                                    .unwrap(),
                                    level: 0,
                                },
                                name: get_name!(format!("{}_PushClipRegion", view_name), false),
                                interactive: false,
                            });
                            trailing_entries.push(pop_clip_region(view_name, level));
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
                                name: get_name!(view_name.to_string(), interactive),
                                interactive,
                            });
                        }

                        if let Some(external_image_content) =
                            view_customization.get_external_image_content()
                        {
                            dl.push(DisplayListEntry {
                                bounds,
                                absolute_bounds,
                                appearance: DisplayListAppearance::ExternalImage {
                                    tag: external_image_content.tag.clone(),
                                    rect,
                                    opacity: view
                                        .layout_params()
                                        .opacity()
                                        .cloned()
                                        .unwrap_or(style.opacity),
                                },
                                name: get_name!(view_name.to_string(), interactive),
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
                                name: get_name!(view_name.to_string(), interactive),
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
                                    style: shared_style.clone(),
                                },
                                name: get_name!(view_name.to_string(), interactive),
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
                                style: shared_style.clone(),
                            },
                            name: get_name!(view_name.to_string(), interactive),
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
                                        style: shared_style.clone(),
                                    },
                                    level,
                                },
                                name: get_name!(format!("{}_PushClipRegion", view_name), false),
                                interactive: false,
                            });
                            trailing_entries.push(pop_clip_region(view_name, level));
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
                                style: shared_style.clone(),
                                rect,
                            },
                            name: get_name!(view_name.to_string(), interactive),
                            interactive,
                        });

                        if matches!(style.overflow, Overflow::Hidden) {
                            dl.push(DisplayListEntry {
                                bounds,
                                absolute_bounds,
                                appearance: DisplayListAppearance::PushClipRegion {
                                    clip_region: rectangular_clip_region(
                                        shape,
                                        &rect,
                                        &shared_style,
                                    )
                                    .unwrap(),
                                    level,
                                },
                                name: get_name!(format!("{}_PushClipRegion", view_name), false),
                                interactive: false,
                            });
                            trailing_entries.push(pop_clip_region(view_name, level));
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
                                    style: shared_style.clone(),
                                    rect: Rect {
                                        x: progress.x,
                                        y: progress.y,
                                        width: progress.width,
                                        height: progress.height,
                                    },
                                },
                                name: get_name!(view_name.to_string(), interactive),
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
                                    style: shared_style.clone(),
                                },
                                name: get_name!(view_name.to_string(), interactive),
                                interactive,
                            });
                        }
                    }
                }
            }
            Drawable::Text { content, res_name } => {
                log::trace!("DL: Text name: {:?}, content: {:?}", view_name, content);
                // TODO: b/338266491 correctly handle blend modes.
                log::trace!("  Drawing text: '{}' with bounds {:?}", content, bounds);

                dl.push(DisplayListEntry {
                    bounds,
                    absolute_bounds,
                    appearance: self
                        .text_helper
                        .create_text_appearance(view_name, style, &bounds, res_name, content),
                    name: get_name!(view_name.to_string(), interactive),
                    interactive,
                })
            }
            Drawable::StyledText { content, res_name } => {
                // TODO: b/338266491 correctly handle blend modes.
                dl.push(DisplayListEntry {
                    bounds,
                    absolute_bounds,
                    appearance: self
                        .text_helper
                        .create_styled_text_appearance(style, &bounds, res_name, content),
                    name: get_name!(view_name.to_string(), interactive),
                    interactive,
                })
            }
            Drawable::Nothing => {}
        }

        let mut current_mask_layer: Option<String> = None;
        let mask_bounds = Rect::new(0.0, 0.0, bounds.width, bounds.height);

        // Recursively traverse this view's children (if any).
        for (child, child_customization) in get_customized_children(view, view_customization) {
            // Check to see if this child is a mask layer, and push a mask layer entry to
            // the display list if so.
            if let Some(mask_layer) = maybe_get_mask_layer(child.drawable(), &mask_bounds, false) {
                // Pop the previous mask layer, if any.
                if let Some(mask_layer_name) = current_mask_layer {
                    pop_mask_layer(dl, view_name, &mask_layer_name, level);
                }

                // Push the new mask layer.
                current_mask_layer = Some(child.node_name().to_string());
                dl.push(DisplayListEntry {
                    bounds,
                    absolute_bounds,
                    appearance: DisplayListAppearance::PushMaskLayer { mask_layer, level },
                    name: get_name!(format!("{}_{}_PushMask", view_name, child.node_name()), false),
                    interactive: false,
                });
            }

            // In case there is a child-specific customization, use that.
            // Also, enter the subtree on the text helper, so it will apply the correct
            // customizations.
            if let Some(child_customizations) = child_customization {
                // The helper shares the item's customizations: no copy per drawn item and
                // frame.
                self.text_helper.enter_shared_customized_subtree(child_customizations.clone());
            }

            self.generate_dl_recursive(
                dl,
                child,
                Some(view),
                child_customization.map_or(customizations, |shared| &**shared),
                level + 1,
                Some(absolute_bounds),
                pictures,
            );

            if child_customization.is_some() {
                self.text_helper.exit_customized_subtree();
            }

            // If this child was a mask layer, push another mask layer that will allow the
            // subsequent layers under the mask to be blended normally (otherwise, they might
            // override the blending mode that's needed for the alpha mask to work properly).
            if let Some(mask_layer) = maybe_get_mask_layer(child.drawable(), &mask_bounds, true) {
                // Push layer for the following masked layers.
                dl.push(DisplayListEntry {
                    bounds,
                    absolute_bounds,
                    appearance: DisplayListAppearance::PushMaskLayer { mask_layer, level },
                    name: get_name!(
                        format!("{}_{}_PushMaskedLayers", view_name, child.node_name()),
                        false
                    ),
                    interactive: false,
                });
            }
        }

        // If we found a mask layer while traversing children, pop that layer now.
        if let Some(mask_layer_name) = current_mask_layer {
            pop_mask_layer(dl, view_name, &mask_layer_name, level);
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
                name: get_name!(format!("{}_DebugOutline", view_name), false),
                interactive: false,
            });
        }

        while let Some(entry) = trailing_entries.pop() {
            dl.push(entry);
        }
        if is_picture {
            let id = view.unique_id();
            let content_hash = pictures.pop().expect("the picture's hasher").finish();
            if let Some(begin) = outer_dl.entry_mut(begin_index) {
                begin.appearance = DisplayListAppearance::BeginPicture { id, content_hash };
            }
            outer_dl.push(DisplayListEntry {
                bounds,
                absolute_bounds,
                appearance: DisplayListAppearance::EndPicture { id },
                name: get_name!(format!("{}_EndPicture", view_name), false),
                interactive: false,
            });
        }
        outer_dl.push(pop_transform);
    }
}

/// The hash of what `view` draws: its drawn version (squoosh: drawn style, text, layout
/// bounds; a new number on every change) and the customizations the display list reads for
/// it (visibility, opacity, meter value, external image, position, debug outline; a position
/// override of a picture's own root is outside its picture, so it is not here).
fn node_content_hash(
    view: &SquooshView,
    customization: Option<&impl Customized>,
    with_position: bool,
) -> u64 {
    let mut hasher = DefaultHasher::new();
    view.unique_id().hash(&mut hasher);
    view.drawn_version().hash(&mut hasher);
    customization.get_visibility().hash(&mut hasher);
    customization.get_opacity().map(f32::to_bits).hash(&mut hasher);
    customization.get_meter_value().map(f32::to_bits).hash(&mut hasher);
    customization.get_background_clear().hash(&mut hasher);
    customization.get_external_image_content().map(|image| &image.tag).hash(&mut hasher);
    if with_position {
        if let Some(position) = customization.get_node_position_override() {
            position.x().map(f32::to_bits).hash(&mut hasher);
            position.y().map(f32::to_bits).hash(&mut hasher);
        }
    }
    customization.get_debug_outline().is_some().hash(&mut hasher);
    hasher.finish()
}

/// Returns the children of `view`, each with the customizations of its list item when `view`
/// is a list: the customizations as the item shares them, for the text helper to keep.
fn get_customized_children<'a, T: Customized>(
    view: &'a SquooshView,
    view_customization: Option<&'a T>,
) -> impl Iterator<Item = (&'a SquooshView, Option<&'a Arc<RenderCustomizations>>)> {
    let item_customizations = view_customization
        .and_then(|cust| cust.get_list_customization())
        .map(|list_customization| list_customization.items());

    view.children().iter().enumerate().map(move |(index, child)| {
        let render_customization = item_customizations
            .and_then(|items| items.get(index))
            .map(|list_item: &_| list_item.shared_render_customization());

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

fn pop_mask_layer(dl: &mut DisplayList, view_name: &str, mask_layer_name: &str, level: i32) {
    dl.push(DisplayListEntry {
        bounds: Rect::zero(),
        absolute_bounds: Rect::zero(),
        appearance: DisplayListAppearance::PopMaskLayer { level },
        name: get_name!(format!("{}_{}_PopMaskedLayers", view_name, mask_layer_name), false),
        interactive: false,
    });

    dl.push(DisplayListEntry {
        bounds: Rect::zero(),
        absolute_bounds: Rect::zero(),
        appearance: DisplayListAppearance::PopMaskLayer { level },
        name: get_name!(format!("{}_{}_PopMask", view_name, mask_layer_name), false),
        interactive: false,
    });
}

fn rectangular_clip_region(
    shape: &Shape,
    rect: &Rect,
    style: &Arc<Style>,
) -> Result<ClipRegion, Error> {
    let StrokeWeight::Individual { top, right, bottom, left } = (match &style.stroke.stroke_align {
        StrokeAlign::Unspecified => scale_to_individual(&style.stroke.stroke_weight, 0.5),
        StrokeAlign::Inside => scale_to_individual(&style.stroke.stroke_weight, 1.0),
        StrokeAlign::Center => scale_to_individual(&style.stroke.stroke_weight, 0.5),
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

fn pop_clip_region(view_name: &str, level: i32) -> DisplayListEntry {
    DisplayListEntry {
        bounds: Rect::zero(),
        absolute_bounds: Rect::zero(),
        appearance: DisplayListAppearance::PopClipRegion { level },
        name: get_name!(format!("{}_PopClipRegion", view_name), false),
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
    use customizations::render_customizations::{
        NodePositionOverride, NodeSelector, RenderCustomizations,
    };
    use dc_bundle::design_compose_definition::DesignComposeDefinition;
    use squoosh::drawable::bounds::Size;
    use squoosh::drawable::layout::Dimension;
    use squoosh::drawable::style::{MeterData, StrokeWeight, Style};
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
        customizations.set_list_override("parent", list_customization.clone());

        // Iterate (children, children's effective customization).
        let child_customization = customizations.get(view.node_name());
        let mut iter = get_customized_children(&view, child_customization);
        let (c1, cust1) = iter.next().unwrap();
        // Confirm the children are customized with the list item customization we passed.
        assert_eq!(c1.node_name(), "child1");
        assert_eq!(cust1.unwrap().get("child1").get_opacity(), Some(0.5));
        // The item's own customizations, shared, not a copy of them.
        assert!(Arc::ptr_eq(
            cust1.unwrap(),
            list_customization.items()[0].shared_render_customization()
        ));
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

        // Inside
        style.stroke.stroke_align = StrokeAlign::Inside;
        let clip_region = rectangular_clip_region(&shape, &rect, &Arc::new(style.clone())).unwrap();
        if let ClipRegion::Rect { rect: clip_rect, .. } = clip_region {
            assert_eq!(clip_rect, Rect::new(10.0, 10.0, 80.0, 80.0));
        } else {
            panic!("Expected Rect clip region");
        }

        // Center
        style.stroke.stroke_align = StrokeAlign::Center;
        let clip_region = rectangular_clip_region(&shape, &rect, &Arc::new(style.clone())).unwrap();
        if let ClipRegion::Rect { rect: clip_rect, .. } = clip_region {
            assert_eq!(clip_rect, Rect::new(5.0, 5.0, 90.0, 90.0));
        } else {
            panic!("Expected Rect clip region");
        }

        // Outside
        style.stroke.stroke_align = StrokeAlign::Outside;
        let clip_region = rectangular_clip_region(&shape, &rect, &Arc::new(style.clone())).unwrap();
        if let ClipRegion::Rect { rect: clip_rect, .. } = clip_region {
            assert_eq!(clip_rect, Rect::new(0.0, 0.0, 100.0, 100.0));
        } else {
            panic!("Expected Rect clip region");
        }
    }

    #[test]
    fn test_generate_dl_skip_invisible_node() {
        let mut dl = DisplayList::new();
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

        prerenderer.generate_dl(&mut dl, &parent, parent.layout_params().bounds().cloned());

        // The display list should contain entries for the parent, but not the child.
        // The exact number of entries for the parent is 2 (PushTransform3D and PopTransform3D)
        assert_eq!(dl.len(), 2);
        // We can only identify nodes by name in debug builds.
        #[cfg(debug_assertions)]
        assert!(dl.iter().all(|entry| entry
            .name
            .as_ref()
            .is_some_and(|name_str| name_str.starts_with("parent"))));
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

    /// A root with two widgets, each with a text label.
    fn two_widgets() -> SquooshView {
        use squoosh::drawable::drawable::Drawable;
        let params = |r: Rect| SquooshViewParams {
            bounds: Some(r),
            view_size: Some(r.size()),
            transform: None,
            opacity: Some(1.0),
            backgrounds: Some(vec![]),
            stroke: Some(Default::default()),
            container_shape: None,
        };
        let widget = |name: &str, id: u32, x: f32, text: &str| {
            let label = SquooshViewBuilder::new()
                .node_name(format!("{name}/label"))
                .unique_id(id + 1)
                .drawable(Drawable::Text { content: text.to_string(), res_name: None })
                .layout_params(params(Rect::new(0.0, 0.0, 80.0, 20.0)))
                .build();
            SquooshViewBuilder::new()
                .node_name(name.to_string())
                .unique_id(id)
                .children(vec![label])
                .layout_params(params(Rect::new(x, 0.0, 100.0, 50.0)))
                .build()
        };
        SquooshViewBuilder::new()
            .node_name("root".to_string())
            .unique_id(1)
            .children(vec![widget("clock", 10, 0.0, "07:30"), widget("weather", 20, 100.0, "5 °C")])
            .layout_params(params(Rect::new(0.0, 0.0, 200.0, 50.0)))
            .build()
    }

    fn render(root: &SquooshView, customizations: RenderCustomizations) -> DisplayList {
        let doc = DesignComposeDefinition::default();
        let mut repository = SquooshVariantRepository::new(None);
        let mut prerenderer = create_test_prerenderer(&doc, customizations, &mut repository);
        let mut dl = DisplayList::new();
        prerenderer.generate_dl(&mut dl, root, root.layout_params().bounds().cloned());
        dl
    }

    /// (id, content_hash) of every picture in the list, in order.
    fn pictures(dl: &DisplayList) -> Vec<(u32, u64)> {
        dl.iter()
            .filter_map(|e| match e.appearance {
                DisplayListAppearance::BeginPicture { id, content_hash } => {
                    Some((id, content_hash))
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn test_widgets_are_pictures_with_the_transform_outside() {
        let dl = render(&two_widgets(), RenderCustomizations::new());
        assert_eq!(
            pictures(&dl).iter().map(|(id, _)| *id).collect::<Vec<_>>(),
            vec![10, 20],
            "the children of the root"
        );
        let kinds: Vec<&str> = dl
            .iter()
            .map(|e| match e.appearance {
                DisplayListAppearance::PushTransform3D { level: 1, .. } => "push",
                DisplayListAppearance::PopTransform3D { level: 1 } => "pop",
                DisplayListAppearance::BeginPicture { .. } => "begin",
                DisplayListAppearance::EndPicture { .. } => "end",
                _ => "",
            })
            .filter(|k| !k.is_empty())
            .collect();
        assert_eq!(kinds, vec!["push", "begin", "end", "pop", "push", "begin", "end", "pop"]);
    }

    /// The picture ids and hashes of `two_widgets` with the clock's label moved to `x` by a
    /// position override, as the app moves a sheet's card.
    fn label_moved_to(root: &SquooshView, x: f32) -> Vec<(u32, u64)> {
        let mut customizations = RenderCustomizations::new();
        customizations
            .set_node_position_override("clock/label", NodePositionOverride::new(Some(x), None));
        pictures(&render(root, customizations))
    }

    #[test]
    fn test_a_node_the_app_moves_is_a_picture_of_its_own() {
        let mut root = two_widgets();
        assert_eq!(
            pictures(&render(&root, RenderCustomizations::new()))
                .iter()
                .map(|(id, _)| *id)
                .collect::<Vec<_>>(),
            vec![10, 20],
            "nothing moved: the widgets only"
        );
        let at_10 = label_moved_to(&root, 10.0);
        assert_eq!(
            at_10.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
            vec![10, 11, 20],
            "the moved label is a picture inside the clock's"
        );
        let at_20 = label_moved_to(&root, 20.0);
        assert_eq!(at_20[1].1, at_10[1].1, "the label's picture does not hold where it is");
        assert_ne!(at_20[0].1, at_10[0].1, "the clock's picture records the label's place");
        assert_eq!(at_20[2], at_10[2], "the weather's picture is as before");

        // the label's content changed: a new picture
        root.children_mut()
            .next()
            .unwrap()
            .children_mut()
            .next()
            .unwrap()
            .set_text("07:31".to_string());
        assert_ne!(
            label_moved_to(&root, 20.0)[1].1,
            at_20[1].1,
            "the label's text is in its picture"
        );
    }

    #[test]
    fn test_a_picture_hash_follows_its_inputs() {
        let mut root = two_widgets();
        let first = pictures(&render(&root, RenderCustomizations::new()));
        assert_eq!(
            first,
            pictures(&render(&root, RenderCustomizations::new())),
            "nothing changed: the same hashes"
        );

        // the clock's text: set in place, as a frame does (squoosh bumps the drawn version)
        root.children_mut()
            .next()
            .unwrap()
            .children_mut()
            .next()
            .unwrap()
            .set_text("07:31".to_string());
        let clock_changed = pictures(&render(&root, RenderCustomizations::new()));
        assert_ne!(clock_changed[0].1, first[0].1, "the clock's picture changed");
        assert_eq!(clock_changed[1].1, first[1].1, "the weather's did not");

        // a customization the entries read: the weather label's opacity
        let mut customizations = RenderCustomizations::new();
        customizations.set_opacity("weather/label", 0.5);
        let dimmed = pictures(&render(&root, customizations));
        assert_eq!(dimmed[0].1, clock_changed[0].1, "the clock's picture is as before");
        assert_ne!(dimmed[1].1, clock_changed[1].1, "the weather's picture changed");

        // a moved widget keeps its picture: its position is outside
        let mut customizations = RenderCustomizations::new();
        customizations
            .set_node_position_override("weather", NodePositionOverride::new(Some(120.0), None));
        let moved = pictures(&render(&root, customizations));
        assert_eq!(moved, clock_changed, "moved as a whole: the same hashes");

        // a new tree with the same content: new drawn versions, so no old picture is taken for it
        assert_ne!(pictures(&render(&two_widgets(), RenderCustomizations::new())), first);
    }

    /// A track at the origin with one meter rect in it, named "meter", at `bounds`.
    fn track_with_meter(meter_data: MeterData, bounds: Rect) -> SquooshView {
        let params = |r: Rect| SquooshViewParams {
            bounds: Some(r),
            view_size: Some(r.size()),
            transform: None,
            opacity: Some(1.0),
            backgrounds: Some(vec![]),
            stroke: Some(Default::default()),
            container_shape: None,
        };
        let style = Style {
            node_size: Size::new(bounds.width, bounds.height),
            meter_data: Some(meter_data),
            ..Default::default()
        };
        let meter = SquooshViewBuilder::new()
            .node_name("meter".to_string())
            .unique_id(2)
            .drawable(Drawable::Shape { shape: Shape::Rect { is_mask: false } })
            .style(style)
            .layout_params(params(bounds))
            .build();
        SquooshViewBuilder::new()
            .node_name("track".to_string())
            .unique_id(1)
            .children(vec![meter])
            .layout_params(params(Rect::new(0.0, 0.0, 200.0, 100.0)))
            .build()
    }

    /// Where the rect named `name` lands in the track: its rect moved by the translations
    /// of the transforms pushed around it.
    fn drawn_rect(dl: &DisplayList, name: &str) -> Rect {
        let mut open: Vec<(f32, f32)> = Vec::new();
        for entry in dl.iter() {
            match &entry.appearance {
                DisplayListAppearance::PushTransform3D { transform, .. } => {
                    open.push((transform.m41, transform.m42))
                }
                DisplayListAppearance::PopTransform3D { .. } => {
                    open.pop();
                }
                DisplayListAppearance::Rect { rect, .. } if entry.name.as_deref() == Some(name) => {
                    let (x, y) = open.iter().fold((0.0, 0.0), |(x, y), (dx, dy)| (x + dx, y + dy));
                    return Rect::new(x + rect.x, y + rect.y, rect.width, rect.height);
                }
                _ => {}
            }
        }
        panic!("no rect named {name} in {dl:?}");
    }

    fn render_meter(meter_data: MeterData, bounds: Rect, value: f32) -> Rect {
        let mut customizations = RenderCustomizations::new();
        customizations.set_meter_value("meter", value);
        // Named entries only for interactive nodes in release builds.
        customizations.set_interactive("meter", true);
        drawn_rect(&render(&track_with_meter(meter_data, bounds), customizations), "meter")
    }

    #[test]
    fn test_a_horizontal_progress_bar_keeps_its_layout_y() {
        let bar = MeterData::ProgressBar {
            is_enabled: true,
            is_discrete: false,
            discrete_value: 0.0,
            is_vertical: false,
            end_point: squoosh::drawable::bounds::Point { x: 160.0, y: 6.0 },
        };
        let drawn = render_meter(bar, Rect::new(20.0, 23.0, 160.0, 6.0), 50.0);
        assert_eq!(drawn, Rect::new(20.0, 23.0, 80.0, 6.0));
    }

    #[test]
    fn test_a_horizontal_progress_marker_keeps_its_layout_y() {
        let marker = MeterData::ProgressMarker {
            is_enabled: true,
            is_discrete: false,
            discrete_value: 0.0,
            is_vertical: false,
            start_point: squoosh::drawable::bounds::Point { x: 0.0, y: 13.0 },
            end_point: squoosh::drawable::bounds::Point { x: 160.0, y: 13.0 },
        };
        let drawn = render_meter(marker, Rect::new(20.0, 13.0, 30.0, 30.0), 25.0);
        assert_eq!(drawn.y, 13.0);
    }

    #[test]
    fn test_a_vertical_progress_bar_is_measured_from_the_top_of_its_track() {
        // Set to 60% in the plugin: the node starts 40 px down a 100 px track.
        let bar = MeterData::ProgressBar {
            is_enabled: true,
            is_discrete: false,
            discrete_value: 0.0,
            is_vertical: true,
            end_point: squoosh::drawable::bounds::Point { x: 6.0, y: 100.0 },
        };
        let drawn = render_meter(bar, Rect::new(10.0, 40.0, 6.0, 60.0), 25.0);
        assert_eq!(drawn, Rect::new(10.0, 75.0, 6.0, 25.0));
    }
}
