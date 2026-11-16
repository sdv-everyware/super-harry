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

use crate::path_measure::PathMeasure;
use customizations::Customized;
use display_list::DisplayListAppearance;
use squoosh::drawable::bounds::Rect;
use squoosh::drawable::shape::PathElement;
use squoosh::drawable::shape::StrokeCap;
use squoosh::drawable::shape::VectorPath;
use squoosh::drawable::style::MeterData;
use squoosh::drawable::style::Style;
use squoosh::drawable::transform::Transform;

/// Calculates the appearance for an arc meter if configured.
///
/// This function checks if the view has configured meter data of type `Arc`.
/// If so, it calculates the sweep angle based on the current meter value from customizations
/// and returns a `DisplayListAppearance` representing the arc.
///
/// # Arguments
///
/// * `style` - The style of the view, containing potential meter configuration.
/// * `view_customization` - The customizations applied to the view, containing the meter value.
/// * `stroke_cap` - The stroke cap style to use for the arc.
/// * `inner_radius` - The inner radius of the arc (for donut shapes).
pub fn maybe_get_arc_meter(
    style: &Style,
    view_customization: Option<&impl Customized>,
    stroke_cap: &StrokeCap,
    inner_radius: f32,
) -> Option<DisplayListAppearance> {
    let Some(meter_data) = &style.meter_data else {
        // No meter data defined for this view. Draw it normally.
        return None;
    };

    let Some(meter_value) = view_customization.get_meter_value() else {
        // No meter value customization applied to this view. Draw it normally.
        return None;
    };

    if let MeterData::Arc {
        is_enabled,
        start_angle,
        end_angle,
        is_discrete,
        discrete_value,
        corner_radius,
    } = meter_data
    {
        if !is_enabled {
            return None;
        }

        // Calculate the desired sweep angle based on the meter value.
        let mut sweep_angle = (end_angle - start_angle) * meter_value / 100.0;

        // If the meter uses discrete values, truncate to the nearest
        // discrete boundary.
        if *is_discrete {
            sweep_angle -= sweep_angle % discrete_value;
        }

        return Some(DisplayListAppearance::Arc {
            path: Vec::new().into(),
            stroke: Vec::new().into(),
            start_angle_degrees: *start_angle,
            sweep_angle_degrees: sweep_angle,
            stroke_cap: *stroke_cap,
            inner_radius,
            corner_radius: *corner_radius,
            style: std::sync::Arc::new(style.clone()),
        });
    } else {
        log::warn!("Got non-Arc meter data for an Arc shape: {:?}", meter_data);
    }

    None
}

/// Calculates the transformation for a rotation meter if configured.
///
/// This function checks if the view has configured meter data of type `Rotation`.
/// If so, it calculates a rotation transform based on the current meter value from customizations.
/// The transform rotates the node around its center.
///
/// # Arguments
///
/// * `style` - The style of the view, containing potential meter configuration.
/// * `view_customization` - The customizations applied to the view, containing the meter value.
pub fn maybe_get_rotation_meter(
    style: &Style,
    view_customization: Option<&impl Customized>,
) -> Option<Transform> {
    let Some(meter_data) = &style.meter_data else {
        // No meter data defined for this view. Draw it normally.
        return None;
    };

    let Some(meter_value) = view_customization.get_meter_value() else {
        // No meter value customization applied to this view. Draw it normally.
        return None;
    };

    if let MeterData::Rotation { is_enabled, start_angle, end_angle, is_discrete, discrete_value } =
        meter_data
    {
        if !*is_enabled {
            return None;
        }

        // Calculate the current rotation angle, based on the meter settings
        // and current meter value in the customization.
        // Note that start_angle and end_angle are reversed from what you might
        // expect. This is because Figma rotates things the wrong way (at least
        // for a left-handed coordinate system).
        let mut theta = (start_angle - end_angle) * meter_value / 100.0;

        // If the meter uses discrete values, truncate to the nearest
        // discrete boundary.
        if *is_discrete {
            theta -= theta % discrete_value;
        }

        // Construct a transform to rotate the node to the desired angle:
        // - Translate the center of the node to the origin of the local coordinate system
        // - Rotate around the center of the node to the desired angle
        // - Translate back to the original position
        let width = style.node_size.width;
        let height = style.node_size.height;
        let pre_translate = Transform::make_translate(-width / 2.0, -height / 2.0, 0.0);
        let rotate = Transform::make_rotate_z(theta.to_radians());
        let post_translate = Transform::make_translate(width / 2.0, height / 2.0, 0.0);
        return Some(pre_translate * rotate * post_translate);
    }

    None
}

/// Calculates the bounds for a progress meter (bar or marker) if configured.
///
/// This function checks if the view has configured meter data of type `ProgressBar` or
/// `ProgressMarker`.
/// If so, it calculates a new `Rect` for the node's bounds based on the current meter value.
/// - For `ProgressBar`, the bounds are scaled/masked to represent the progress.
/// - For `ProgressMarker`, the bounds are translated to position the marker along the path.
///
/// # Arguments
///
/// * `style` - The style of the view, containing potential meter configuration.
/// * `view_customization` - The customizations applied to the view, containing the meter value.
pub fn maybe_get_progress_meter(
    style: &Style,
    view_customization: Option<&impl Customized>,
) -> Option<Rect> {
    let Some(meter_data) = &style.meter_data else {
        // No meter data defined for this view. Draw it normally.
        return None;
    };

    let Some(mut meter_value) = view_customization.get_meter_value() else {
        // No meter value customization applied to this view. Draw it normally.
        return None;
    };

    // See if this is a progress bar or progress indicator, and return a new
    // set of bounds that matches the meter value (other meter types are
    // ignored).
    match meter_data {
        MeterData::ProgressBar {
            is_enabled,
            is_discrete,
            discrete_value,
            is_vertical,
            end_point,
        } => {
            if !*is_enabled {
                return None;
            }

            if *is_discrete {
                meter_value = meter_value - (meter_value % *discrete_value);
            }

            let mut rect = Rect::zero();
            if *is_vertical {
                rect.y = (100.0 - meter_value) / 100.0 * end_point.y;
                rect.width = style.node_size.width;
                rect.height = (meter_value / 100.0) * end_point.y;
            } else {
                rect.width = (meter_value / 100.0) * end_point.x;
                rect.height = style.node_size.height;
            }
            Some(rect)
        }
        MeterData::ProgressMarker {
            is_enabled,
            is_discrete,
            discrete_value,
            is_vertical,
            start_point,
            end_point,
        } => {
            if !*is_enabled {
                return None;
            }

            if *is_discrete {
                meter_value = meter_value - (meter_value % *discrete_value);
            }

            let mut rect = Rect {
                x: 0.0,
                y: 0.0,
                width: style.node_size.width,
                height: style.node_size.height,
            };
            if *is_vertical {
                rect.y = start_point.y + (meter_value / 100.0) * (end_point.y - start_point.y);
            } else {
                rect.x = start_point.x + (meter_value / 100.0) * (end_point.x - start_point.x);
            }
            Some(rect)
        }
        _ => None,
    }
}

/// Whether the layout y of a progress meter's node is the start of the meter.
///
/// The Figma plugin moves a vertical bar or marker to the value it shows in the file, so
/// the bounds of its node start where that value is. `maybe_get_progress_meter` measures a
/// vertical meter from the top of its track, so that start has to be taken out of the
/// bounds again. A horizontal bar or marker moves along x only: its y is where the designer
/// put it in its parent, and it stays.
pub fn progress_meter_bounds_hold_start_y(style: &Style) -> bool {
    matches!(
        style.meter_data,
        Some(MeterData::ProgressBar { is_enabled: true, is_vertical: true, .. })
            | Some(MeterData::ProgressMarker { is_enabled: true, is_vertical: true, .. })
    )
}

/// Truncates a vector path to represent a progress meter if configured.
///
/// This function checks if the view has configured meter data of type `ProgressVector`.
/// If so, it truncates the provided fill and stroke paths based on the current meter value,
/// creating a "progress bar" effect along the vector path.
///
/// # Arguments
///
/// * `style` - The style of the view, containing potential meter configuration.
/// * `view_customization` - The customizations applied to the view, containing the meter value.
/// * `path` - The original fill path elements.
/// * `stroke` - The original stroke path elements.
pub fn maybe_get_progress_vector(
    style: &Style,
    view_customization: Option<&impl Customized>,
    path: &[PathElement],
    stroke: &[PathElement],
) -> Option<(VectorPath, VectorPath)> {
    let Some(meter_data) = &style.meter_data else {
        // No meter data defined for this view. Draw it normally.
        return None;
    };

    let Some(mut meter_value) = view_customization.get_meter_value() else {
        // No meter value customization applied to this view. Draw it normally.
        return None;
    };

    if let MeterData::ProgressVector { is_enabled, is_discrete, discrete_value } = meter_data {
        if !*is_enabled {
            return None;
        }

        if *is_discrete {
            meter_value = meter_value - (meter_value % *discrete_value);
        }

        let path_measure = PathMeasure::new(path);
        let total_length = path_measure.get_length();
        let target_length = total_length * (meter_value / 100.0);
        let new_path = path_measure.truncate(target_length);

        let stroke_measure = PathMeasure::new(stroke);
        let stroke_total_length = stroke_measure.get_length();
        let stroke_target_length = stroke_total_length * (meter_value / 100.0);
        let new_stroke = stroke_measure.truncate(stroke_target_length);

        Some((new_path.into(), new_stroke.into()))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pre_renderer::test_utils::tests::MockCustomized;
    use squoosh::drawable::bounds::Size;
    use squoosh::drawable::shape::{PathCommand, WindingRule};
    use squoosh::drawable::style::{MeterData, Style};

    #[test]
    fn test_maybe_get_rotation_meter() {
        let style = Style {
            node_size: Size::new(50.0, 50.0),
            meter_data: Some(MeterData::Rotation {
                is_enabled: true,
                start_angle: 0.0,
                end_angle: 180.0,
                is_discrete: false,
                discrete_value: 0.0,
            }),
            ..Default::default()
        };
        let customization = MockCustomized { meter_value: Some(50.0) };

        let transform = maybe_get_rotation_meter(&style, Some(&customization));
        assert!(transform.is_some());

        // 50% of (0 - 180) = -90 degrees
        let expected_rotation = Transform::make_rotate_z(-90.0f32.to_radians());
        let pre_translate = Transform::make_translate(-25.0, -25.0, 0.0);
        let post_translate = Transform::make_translate(25.0, 25.0, 0.0);
        let expected_transform = pre_translate * expected_rotation * post_translate;

        assert_eq!(transform.unwrap(), expected_transform);
    }

    #[test]
    fn test_maybe_get_arc_meter() {
        let style = Style {
            meter_data: Some(MeterData::Arc {
                is_enabled: true,
                start_angle: 0.0,
                end_angle: 360.0,
                is_discrete: false,
                discrete_value: 0.0,
                corner_radius: 0.0,
            }),
            ..Default::default()
        };
        let customization = MockCustomized { meter_value: Some(25.0) };

        let appearance = maybe_get_arc_meter(&style, Some(&customization), &StrokeCap::None, 10.0);
        assert!(appearance.is_some());

        if let Some(DisplayListAppearance::Arc { sweep_angle_degrees, .. }) = appearance {
            // 25% of 360 = 90
            assert_eq!(sweep_angle_degrees, 90.0);
        } else {
            panic!("Wrong appearance type");
        }
    }

    #[test]
    fn test_maybe_get_progress_meter_bar() {
        let style = Style {
            node_size: Size::new(200.0, 20.0),
            meter_data: Some(MeterData::ProgressBar {
                is_enabled: true,
                is_discrete: false,
                discrete_value: 0.0,
                is_vertical: false,
                end_point: squoosh::drawable::bounds::Point { x: 200.0, y: 20.0 },
            }),
            ..Default::default()
        };
        let customization = MockCustomized { meter_value: Some(75.0) };

        let rect = maybe_get_progress_meter(&style, Some(&customization));
        assert!(rect.is_some());

        let expected_rect = Rect { x: 0.0, y: 0.0, width: 150.0, height: 20.0 }; // 75% of 200 width
        assert_eq!(rect.unwrap(), expected_rect);
    }

    #[test]
    fn test_maybe_get_progress_meter_marker() {
        let style = Style {
            node_size: Size::new(10.0, 10.0),
            meter_data: Some(MeterData::ProgressMarker {
                is_enabled: true,
                is_discrete: false,
                discrete_value: 0.0,
                is_vertical: true,
                start_point: squoosh::drawable::bounds::Point { x: 0.0, y: 10.0 },
                end_point: squoosh::drawable::bounds::Point { x: 0.0, y: 110.0 },
            }),
            ..Default::default()
        };
        let customization = MockCustomized { meter_value: Some(50.0) };

        let rect = maybe_get_progress_meter(&style, Some(&customization));
        assert!(rect.is_some());

        // 50% of the way from 10 to 110 is 60
        let expected_rect = Rect { x: 0.0, y: 60.0, width: 10.0, height: 10.0 };
        assert_eq!(rect.unwrap(), expected_rect);
    }

    #[test]
    fn test_maybe_get_progress_vector() {
        let style = Style {
            meter_data: Some(MeterData::ProgressVector {
                is_enabled: true,
                is_discrete: false,
                discrete_value: 0.0,
            }),
            ..Default::default()
        };
        let customization = MockCustomized { meter_value: Some(50.0) };
        let path = vec![PathElement {
            commands: vec![
                PathCommand::MoveTo { x: 0.0, y: 0.0 },
                PathCommand::LineTo { x: 100.0, y: 0.0 },
            ],
            winding_rule: WindingRule::NonZero,
        }];

        let (new_path, new_stroke) =
            maybe_get_progress_vector(&style, Some(&customization), &path, &Vec::new())
                .expect("No path returned");

        assert_eq!(new_path.len(), 1);
        assert_eq!(new_path[0].commands.len(), 2);
        assert_eq!(new_path[0].commands[1], PathCommand::LineTo { x: 50.0, y: 0.0 });
        assert!(new_stroke.is_empty());
    }
}
