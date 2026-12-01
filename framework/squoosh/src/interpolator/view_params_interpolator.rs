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

use crate::drawable::style::BackgroundExt;
use crate::interpolator::background::BackgroundInterpolator;
use crate::interpolator::decomposed_matrix::DecomposedMatrix2DInterpolator;
use crate::interpolator::interpolate_option;
use crate::interpolator::rect::RectInterpolator;
use crate::interpolator::shape::ShapeInterpolator;
use crate::interpolator::size::SizeInterpolator;
use crate::interpolator::stroke::StrokeInterpolator;
use crate::view_params::SquooshViewParams;
use dc_squoosh_animation::{AnimatableProperty, KeyframeValue, NodeTimelines, Rgba};
use harry_animation::animated_value::NumberInterpolator;
use harry_animation::api::Interpolator;

/// Interpolates `SquooshViewParams` between two states.
///
/// This struct handles the interpolation of all animatable properties of a view,
/// such as position, size, opacity, background colors, strokes, and corner radii.
/// It uses a combination of standard linear interpolation and node-specific timelines
/// extracted from Figma animations.
///
/// If any of the bounds are set to None, it will use the other layout's bounds.
/// If both bounds are none, it will only interpolate between opacities.
#[derive(Clone, Default)]
pub struct ViewParamsInterpolator {
    number_interpolator: NumberInterpolator<f32>,
    rect_interpolator: RectInterpolator,
    background_interpolator: BackgroundInterpolator,
    stroke_interpolator: StrokeInterpolator,
    shape_interpolator: ShapeInterpolator,
    view_size_interpolator: SizeInterpolator,
    decomposed_matrix_interpolator: DecomposedMatrix2DInterpolator,
    /// Node-specific timelines for property animations, typically resolved from Figma.
    pub node_timelines: Option<std::sync::Arc<NodeTimelines>>,
}

impl std::fmt::Debug for ViewParamsInterpolator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ViewParamsInterpolator")
            .field("node_timelines", &self.node_timelines.is_some())
            .finish()
    }
}

impl ViewParamsInterpolator {
    fn extract_opacity_timeline(
        &self,
        node_timelines: &NodeTimelines,
        from: &SquooshViewParams,
        to: &SquooshViewParams,
        progress: f32,
    ) -> Option<f32> {
        let timeline = node_timelines.get(&AnimatableProperty::Opacity)?;
        let start_val = KeyframeValue::Scalar(*from.opacity().unwrap_or(&1.0));
        let end_val = KeyframeValue::Scalar(*to.opacity().unwrap_or(&1.0));
        let (kf_start, kf_end, t) = timeline.get_keyframe_segment(&start_val, &end_val, progress);
        if let (KeyframeValue::Scalar(v1), KeyframeValue::Scalar(v2)) = (kf_start, kf_end) {
            Some(self.number_interpolator.interpolate(v1, v2, t))
        } else {
            None
        }
    }

    fn extract_bounds_timeline(
        &self,
        node_timelines: &NodeTimelines,
        from: &SquooshViewParams,
        to: &SquooshViewParams,
        progress: f32,
        bounds: &mut Option<crate::drawable::bounds::Rect>,
        view_size: &mut Option<crate::drawable::bounds::Size>,
    ) {
        if let (Some(f_bounds), Some(t_bounds)) = (from.bounds(), to.bounds()) {
            let mut x = bounds.map(|b| b.x);
            let mut y = bounds.map(|b| b.y);
            let mut w = bounds.map(|b| b.width);
            let mut h = bounds.map(|b| b.height);

            if let Some(timeline) = node_timelines.get(&AnimatableProperty::X) {
                if let KeyframeValue::Scalar(v) = timeline.interpolate(
                    &KeyframeValue::Scalar(f_bounds.x),
                    &KeyframeValue::Scalar(t_bounds.x),
                    progress,
                ) {
                    x = Some(v);
                }
            }
            if let Some(timeline) = node_timelines.get(&AnimatableProperty::Y) {
                if let KeyframeValue::Scalar(v) = timeline.interpolate(
                    &KeyframeValue::Scalar(f_bounds.y),
                    &KeyframeValue::Scalar(t_bounds.y),
                    progress,
                ) {
                    y = Some(v);
                }
            }
            if let Some(timeline) = node_timelines.get(&AnimatableProperty::Width) {
                if let KeyframeValue::Scalar(v) = timeline.interpolate(
                    &KeyframeValue::Scalar(f_bounds.width),
                    &KeyframeValue::Scalar(t_bounds.width),
                    progress,
                ) {
                    w = Some(v);
                    let vs = view_size.get_or_insert_with(Default::default);
                    vs.width = v;
                }
            }
            if let Some(timeline) = node_timelines.get(&AnimatableProperty::Height) {
                if let KeyframeValue::Scalar(v) = timeline.interpolate(
                    &KeyframeValue::Scalar(f_bounds.height),
                    &KeyframeValue::Scalar(t_bounds.height),
                    progress,
                ) {
                    h = Some(v);
                    let vs = view_size.get_or_insert_with(Default::default);
                    vs.height = v;
                }
            }

            if let (Some(x), Some(y), Some(w), Some(h)) = (x, y, w, h) {
                *bounds = Some(crate::drawable::bounds::Rect::new(x, y, w, h));
            }
        }
    }

    fn resolve_backgrounds(
        &self,
        node_timelines: Option<&NodeTimelines>,
        from: &SquooshViewParams,
        to: &SquooshViewParams,
        progress: f32,
        eased_progress: f32,
    ) -> Option<Vec<crate::drawable::style::Background>> {
        let f_bgs_opt = from.backgrounds();
        let t_bgs_opt = to.backgrounds();

        let (f_bgs, t_bgs) = match (f_bgs_opt, t_bgs_opt) {
            (Some(f), Some(t)) => (f, t),
            (Some(f), None) => return Some(f.clone()),
            (None, Some(t)) => return Some(t.clone()),
            (None, None) => return None,
        };

        let mut out = Vec::with_capacity(t_bgs.len());
        for (i, t_bg) in t_bgs.iter().enumerate() {
            let mut bg = None;

            if let Some(timeline) =
                node_timelines.and_then(|nt| nt.get(&AnimatableProperty::FillSolid(i)))
            {
                let f_color = f_bgs
                    .get(i)
                    .and_then(|bg| bg.to_keyframe_color())
                    .unwrap_or(KeyframeValue::Color(Rgba { r: 0, g: 0, b: 0, a: 0 }));
                let t_color = t_bg.to_keyframe_color().unwrap_or(KeyframeValue::Color(Rgba {
                    r: 255,
                    g: 255,
                    b: 255,
                    a: 255,
                }));

                let (kf_start, kf_end, t) =
                    timeline.get_keyframe_segment(&f_color, &t_color, progress);
                if let (Ok(bg1), Ok(bg2)) = (
                    crate::drawable::style::Background::try_from_keyframe(kf_start),
                    crate::drawable::style::Background::try_from_keyframe(kf_end),
                ) {
                    bg = Some(self.background_interpolator.interpolate(&bg1, &bg2, t));
                }
            }

            if bg.is_none() {
                bg = interpolate_option(
                    &self.background_interpolator,
                    f_bgs.get(i),
                    Some(t_bg),
                    eased_progress,
                );
            }

            out.push(bg.unwrap_or_else(|| t_bg.clone()));
        }

        Some(out)
    }

    fn extract_corner_radii_timeline(
        &self,
        node_timelines: &NodeTimelines,
        from: &SquooshViewParams,
        to: &SquooshViewParams,
        progress: f32,
        corner_radii: &mut [f32; 4],
    ) {
        let radii_keys = [
            AnimatableProperty::TopLeftRadius,
            AnimatableProperty::TopRightRadius,
            AnimatableProperty::BottomRightRadius,
            AnimatableProperty::BottomLeftRadius,
        ];
        let uniform_timeline = node_timelines.get(&AnimatableProperty::CornerRadius);

        for (i, key) in radii_keys.into_iter().enumerate() {
            let timeline = node_timelines.get(&key).or(uniform_timeline);
            if let Some(timeline) = timeline {
                let f_val = KeyframeValue::Scalar(
                    if let Some(crate::drawable::shape::Shape::RoundRect {
                        corner_radii: f_cr,
                        ..
                    }) = from.container_shape()
                    {
                        f_cr[i]
                    } else {
                        corner_radii[i]
                    },
                );
                let t_val = KeyframeValue::Scalar(
                    if let Some(crate::drawable::shape::Shape::RoundRect {
                        corner_radii: t_cr,
                        ..
                    }) = to.container_shape()
                    {
                        t_cr[i]
                    } else {
                        corner_radii[i]
                    },
                );

                let (kf_start, kf_end, t) = timeline.get_keyframe_segment(&f_val, &t_val, progress);
                if let (KeyframeValue::Scalar(v1), KeyframeValue::Scalar(v2)) = (kf_start, kf_end) {
                    corner_radii[i] = self.number_interpolator.interpolate(v1, v2, t);
                }
            }
        }
    }

    fn extract_transform_timeline(
        &self,
        node_timelines: Option<&NodeTimelines>,
        from: &SquooshViewParams,
        to: &SquooshViewParams,
        progress: f32,
        eased_progress: f32,
    ) -> Option<crate::transform::DecomposedMatrix2D> {
        let mut transform = interpolate_option(
            &self.decomposed_matrix_interpolator,
            from.transform(),
            to.transform(),
            eased_progress,
        );

        if let Some(node_timelines) = node_timelines {
            if let Some(timeline) = node_timelines.get(&AnimatableProperty::Rotation) {
                let mut tr = transform.unwrap_or_else(|| {
                    crate::transform::DecomposedMatrix2D::new(1.0, 1.0, 0.0, 0.0, 0.0, 0.0)
                });
                let f_val = KeyframeValue::Scalar(from.transform().map_or(0.0, |t| t.angle()));
                let t_val = KeyframeValue::Scalar(to.transform().map_or(0.0, |t| t.angle()));
                let (kf_start, kf_end, t) = timeline.get_keyframe_segment(&f_val, &t_val, progress);
                if let (KeyframeValue::Scalar(v1), KeyframeValue::Scalar(v2)) = (kf_start, kf_end) {
                    tr = crate::transform::DecomposedMatrix2D::new(
                        tr.scale_x(),
                        tr.scale_y(),
                        tr.translate_x(),
                        tr.translate_y(),
                        self.number_interpolator.interpolate(v1, v2, t),
                        tr.shear(),
                    );
                }
                transform = Some(tr);
            }
        }

        transform
    }

    fn extract_stroke_timeline(
        &self,
        node_timelines: Option<&NodeTimelines>,
        from: &SquooshViewParams,
        to: &SquooshViewParams,
        progress: f32,
        eased_progress: f32,
    ) -> Option<crate::drawable::style::Stroke> {
        let mut stroke = interpolate_option(
            &self.stroke_interpolator,
            from.stroke(),
            to.stroke(),
            eased_progress,
        );

        if let Some(node_timelines) = node_timelines {
            if node_timelines.get(&AnimatableProperty::StrokeWeight).is_some() {
                let mut st = stroke.unwrap_or_default();
                let f_val = KeyframeValue::Scalar(match from.stroke().map(|s| &s.stroke_weight) {
                    Some(crate::drawable::style::StrokeWeight::Uniform(v)) => *v,
                    _ => 0.0,
                });
                let t_val = KeyframeValue::Scalar(match to.stroke().map(|s| &s.stroke_weight) {
                    Some(crate::drawable::style::StrokeWeight::Uniform(v)) => *v,
                    _ => 0.0,
                });
                if let Some(timeline) = node_timelines.get(&AnimatableProperty::StrokeWeight) {
                    let (kf_start, kf_end, t) =
                        timeline.get_keyframe_segment(&f_val, &t_val, progress);
                    if let (KeyframeValue::Scalar(v1), KeyframeValue::Scalar(v2)) =
                        (kf_start, kf_end)
                    {
                        let w = self.number_interpolator.interpolate(v1, v2, t);
                        st.stroke_weight = crate::drawable::style::StrokeWeight::Uniform(w);
                    }
                }
                stroke = Some(st);
            }

            if let Some(ref mut st) = stroke {
                for (i, stroke_bg) in st.strokes.iter_mut().enumerate() {
                    if let Some(timeline) = node_timelines.get(&AnimatableProperty::StrokeSolid(i))
                    {
                        let f_color = from
                            .stroke()
                            .and_then(|s| s.strokes.get(i))
                            .and_then(|bg| bg.to_keyframe_color())
                            .unwrap_or(KeyframeValue::Color(Rgba { r: 0, g: 0, b: 0, a: 0 }));
                        let t_color = to
                            .stroke()
                            .and_then(|s| s.strokes.get(i))
                            .and_then(|bg| bg.to_keyframe_color())
                            .unwrap_or(KeyframeValue::Color(Rgba {
                                r: 255,
                                g: 255,
                                b: 255,
                                a: 255,
                            }));

                        let (kf_start, kf_end, t) =
                            timeline.get_keyframe_segment(&f_color, &t_color, progress);
                        if let (Ok(bg1), Ok(bg2)) = (
                            crate::drawable::style::Background::try_from_keyframe(kf_start),
                            crate::drawable::style::Background::try_from_keyframe(kf_end),
                        ) {
                            *stroke_bg = self.background_interpolator.interpolate(&bg1, &bg2, t);
                        }
                    }
                }
            }
        }

        stroke
    }
}

impl Interpolator<SquooshViewParams> for ViewParamsInterpolator {
    fn interpolate(
        &self,
        from: &SquooshViewParams,
        to: &SquooshViewParams,
        progress: f32,
    ) -> SquooshViewParams {
        let eased_progress = progress;

        let node_timelines = self.node_timelines.as_ref();
        let mut opacity = None;
        let mut bounds = None;
        let mut view_size = None;
        let mut need_std_opacity = true;
        let mut need_std_bounds = true;

        if let Some(node_timelines) = node_timelines {
            if node_timelines.get(&AnimatableProperty::Opacity).is_some() {
                if let Some(ov) = self.extract_opacity_timeline(node_timelines, from, to, progress)
                {
                    opacity = Some(ov);
                    need_std_opacity = false;
                }
            }

            let both_bounds_present = from.bounds().is_some() && to.bounds().is_some();

            if both_bounds_present {
                bounds = interpolate_option(
                    &self.rect_interpolator,
                    from.bounds(),
                    to.bounds(),
                    eased_progress,
                );
                view_size = interpolate_option(
                    &self.view_size_interpolator,
                    from.view_size(),
                    to.view_size(),
                    eased_progress,
                );
                self.extract_bounds_timeline(
                    node_timelines,
                    from,
                    to,
                    progress,
                    &mut bounds,
                    &mut view_size,
                );
                need_std_bounds = false;
            }
        }

        if need_std_opacity {
            opacity = interpolate_option(
                &self.number_interpolator,
                from.opacity(),
                to.opacity(),
                eased_progress,
            );
        }

        if need_std_bounds {
            bounds = interpolate_option(
                &self.rect_interpolator,
                from.bounds(),
                to.bounds(),
                eased_progress,
            );
            view_size = interpolate_option(
                &self.view_size_interpolator,
                from.view_size(),
                to.view_size(),
                eased_progress,
            );

            if let Some(node_timelines) = node_timelines {
                self.extract_bounds_timeline(
                    node_timelines,
                    from,
                    to,
                    progress,
                    &mut bounds,
                    &mut view_size,
                );
            }
        }

        let backgrounds_opt = self.resolve_backgrounds(
            node_timelines.map(|v| &**v),
            from,
            to,
            progress,
            eased_progress,
        );

        let mut shape = interpolate_option(
            &self.shape_interpolator,
            from.container_shape(),
            to.container_shape(),
            eased_progress,
        );

        if let Some(node_timelines) = node_timelines {
            if let Some(crate::drawable::shape::Shape::RoundRect { corner_radii, .. }) = &mut shape
            {
                self.extract_corner_radii_timeline(
                    node_timelines,
                    from,
                    to,
                    progress,
                    corner_radii,
                );
            }
        }

        SquooshViewParams::new(
            bounds,
            view_size,
            self.extract_transform_timeline(
                node_timelines.map(|v| &**v),
                from,
                to,
                progress,
                eased_progress,
            ),
            opacity,
            backgrounds_opt,
            self.extract_stroke_timeline(
                node_timelines.map(|v| &**v),
                from,
                to,
                progress,
                eased_progress,
            ),
            shape,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawable::bounds::{Rect, Size};
    use crate::transform::DecomposedMatrix2D;

    #[test]
    fn test_view_params_interpolator() {
        let interpolator = ViewParamsInterpolator::default();
        let from = SquooshViewParams::new(
            Some(Rect::new(0f32, 0f32, 0.0, 0.0)),
            Some(Size::new(0.0, 0.0)),
            Some(DecomposedMatrix2D::new(0.0, 0.0, 0.0, 0.0, 0.0, 0.0)),
            Some(0.0),
            None,
            None,
            None,
        );
        let to = SquooshViewParams::new(
            Some(Rect::new(0f32, 0f32, 1.0, 1.0)),
            Some(Size::new(1.0, 1.0)),
            Some(DecomposedMatrix2D::new(1.0, 1.0, 1.0, 1.0, 1.0, 1.0)),
            Some(1.0),
            None,
            None,
            None,
        );
        let result = interpolator.interpolate(&from, &to, 0.5);
        assert_eq!(result.bounds().unwrap().size().width, 0.5);
        assert_eq!(result.bounds().unwrap().size().height, 0.5);
        assert_eq!(result.view_size().unwrap().width, 0.5);
        assert_eq!(result.view_size().unwrap().height, 0.5);
        assert_eq!(result.transform().unwrap().scale_x(), 0.5);
        assert_eq!(result.opacity(), Some(&0.5));
    }

    #[test]
    fn test_custom_timeline_overrides_linear_interpolation() {
        use dc_squoosh_animation::{
            Easing, KeyframeValue, NodeTimelines, ParsedKeyframe, ParsedTimelineData,
        };
        use std::sync::Arc;

        let mut node_timelines = NodeTimelines::default();
        node_timelines.properties.insert(
            AnimatableProperty::Opacity,
            ParsedTimelineData {
                target_easing: Easing::Linear,
                keyframes: vec![
                    ParsedKeyframe {
                        fraction: 0.0,
                        value: KeyframeValue::Scalar(0.2),
                        easing: Easing::Linear,
                    },
                    ParsedKeyframe {
                        fraction: 1.0,
                        value: KeyframeValue::Scalar(0.8),
                        easing: Easing::Linear,
                    },
                ],
            },
        );

        let interpolator = ViewParamsInterpolator {
            node_timelines: Some(Arc::new(node_timelines)),
            ..Default::default()
        };

        let from = SquooshViewParams::new(
            Some(Rect::new(0f32, 0f32, 0.0, 0.0)),
            None,
            None,
            Some(0.0), // Opacities that normally would interpolate to 0.5
            None,
            None,
            None,
        );
        let to = SquooshViewParams::new(
            Some(Rect::new(1.0, 1.0, 1.0, 1.0)),
            None,
            None,
            Some(1.0),
            None,
            None,
            None,
        );
        let result = interpolator.interpolate(&from, &to, 0.5);

        // Since custom timeline prescribes 0.2 to 0.8 linearly, at progress 0.5 we expect
        // 0.5 opacity. Let's test checking that bounds also didn't get overridden by
        // timeline (stays normal 0.5).
        assert_eq!(result.bounds().unwrap().x, 0.5);

        // Now let's try reading 0.2 progress, where linear from 0 to 1 gives 0.2,
        // but custom timeline from 0.2 to 0.8 gives 0.32
        let result_2 = interpolator.interpolate(&from, &to, 0.2);
        let expected_opacity = 0.2 + (0.8 - 0.2) * 0.2; // 0.32

        let actual_opacity = *result_2.opacity().unwrap();
        assert!(
            (actual_opacity - expected_opacity).abs() < 0.01,
            "Expected {}, got {}",
            expected_opacity,
            actual_opacity
        );
    }

    #[test]
    fn test_custom_timeline_extract_bounds() {
        use dc_squoosh_animation::{
            Easing, KeyframeValue, NodeTimelines, ParsedKeyframe, ParsedTimelineData,
        };
        use std::sync::Arc;

        let mut node_timelines = NodeTimelines::default();
        node_timelines.properties.insert(
            AnimatableProperty::X,
            ParsedTimelineData {
                target_easing: Easing::Linear,
                keyframes: vec![
                    ParsedKeyframe {
                        fraction: 0.0,
                        value: KeyframeValue::Scalar(10.0),
                        easing: Easing::Linear,
                    },
                    ParsedKeyframe {
                        fraction: 1.0,
                        value: KeyframeValue::Scalar(50.0),
                        easing: Easing::Linear,
                    },
                ],
            },
        );

        let interpolator = ViewParamsInterpolator {
            node_timelines: Some(Arc::new(node_timelines)),
            ..Default::default()
        };

        let from = SquooshViewParams::new(
            Some(Rect::new(0.0, 0.0, 100.0, 100.0)),
            None,
            None,
            None,
            None,
            None,
            None,
        );
        let to = SquooshViewParams::new(
            Some(Rect::new(100.0, 100.0, 100.0, 100.0)),
            None,
            None,
            None,
            None,
            None,
            None,
        );

        // At progress 0.5, x should be 30.0 (from custom timeline)
        // y should be 50.0 (from normal interpolation of 0.0 to 100.0)
        let result = interpolator.interpolate(&from, &to, 0.5);
        let bounds = result.bounds().unwrap();

        assert_eq!(bounds.x, 30.0);
        assert_eq!(bounds.y, 50.0);
    }

    #[test]
    fn test_custom_timeline_extract_corner_radii() {
        use dc_squoosh_animation::{
            Easing, KeyframeValue, NodeTimelines, ParsedKeyframe, ParsedTimelineData,
        };
        use std::sync::Arc;

        let mut node_timelines = NodeTimelines::default();
        node_timelines.properties.insert(
            AnimatableProperty::TopLeftRadius,
            ParsedTimelineData {
                target_easing: Easing::Linear,
                keyframes: vec![
                    ParsedKeyframe {
                        fraction: 0.0,
                        value: KeyframeValue::Scalar(0.0),
                        easing: Easing::Linear,
                    },
                    ParsedKeyframe {
                        fraction: 1.0,
                        value: KeyframeValue::Scalar(20.0),
                        easing: Easing::Linear,
                    },
                ],
            },
        );

        let interpolator = ViewParamsInterpolator {
            node_timelines: Some(Arc::new(node_timelines)),
            ..Default::default()
        };

        let from_shape = crate::drawable::shape::Shape::RoundRect {
            corner_radii: [0.0, 0.0, 0.0, 0.0],
            corner_smoothing: 0.0,
            is_mask: false,
        };
        let to_shape = crate::drawable::shape::Shape::RoundRect {
            corner_radii: [100.0, 100.0, 100.0, 100.0],
            corner_smoothing: 0.0,
            is_mask: false,
        };

        let from = SquooshViewParams::new(None, None, None, None, None, None, Some(from_shape));
        let to = SquooshViewParams::new(None, None, None, None, None, None, Some(to_shape));

        // At progress 0.5, TopLeft should be 10.0 (custom timeline), others should be 50.0 (normal)
        let result = interpolator.interpolate(&from, &to, 0.5);
        if let Some(crate::drawable::shape::Shape::RoundRect { corner_radii, .. }) =
            result.container_shape()
        {
            assert_eq!(corner_radii[0], 10.0);
            assert_eq!(corner_radii[1], 50.0);
            assert_eq!(corner_radii[2], 50.0);
            assert_eq!(corner_radii[3], 50.0);
        } else {
            panic!("Expected RoundRect");
        }
    }

    #[test]
    fn test_view_params_interpolator_single_bounds_property() {
        use std::sync::Arc;
        let mut node_timelines = NodeTimelines::default();
        node_timelines.insert(
            AnimatableProperty::X,
            dc_squoosh_animation::ParsedTimelineData {
                target_easing: dc_squoosh_animation::Easing::Linear,
                keyframes: vec![
                    dc_squoosh_animation::ParsedKeyframe {
                        fraction: 0.0,
                        value: KeyframeValue::Scalar(0.0),
                        easing: dc_squoosh_animation::Easing::Linear,
                    },
                    dc_squoosh_animation::ParsedKeyframe {
                        fraction: 1.0,
                        value: KeyframeValue::Scalar(200.0),
                        easing: dc_squoosh_animation::Easing::Linear,
                    },
                ],
            },
        );
        let interpolator = ViewParamsInterpolator {
            node_timelines: Some(Arc::new(node_timelines)),
            ..Default::default()
        };

        let from = SquooshViewParams::new(
            Some(Rect::new(0.0, 10.0, 100.0, 100.0)),
            Some(Size::new(100.0, 100.0)),
            None,
            None,
            None,
            None,
            None,
        );
        let to = SquooshViewParams::new(
            Some(Rect::new(100.0, 30.0, 300.0, 300.0)),
            Some(Size::new(300.0, 300.0)),
            None,
            None,
            None,
            None,
            None,
        );

        let res = interpolator.interpolate(&from, &to, 0.5);
        let b = res.bounds().expect("Bounds expected");
        assert_eq!(b.x, 100.0, "X should be interpolated from custom timeline (0 to 200 at 0.5)");
        assert_eq!(b.y, 20.0, "Y should be standard linear interpolated (10 to 30 at 0.5)");
        assert_eq!(b.width, 200.0, "Width should be standard linear interpolated");
    }

    #[test]
    fn test_view_params_interpolator_rotation_and_stroke_weight() {
        use std::sync::Arc;
        let mut node_timelines = NodeTimelines::default();
        node_timelines.insert(
            AnimatableProperty::Rotation,
            dc_squoosh_animation::ParsedTimelineData {
                target_easing: dc_squoosh_animation::Easing::Linear,
                keyframes: vec![
                    dc_squoosh_animation::ParsedKeyframe {
                        fraction: 0.0,
                        value: KeyframeValue::Scalar(0.0),
                        easing: dc_squoosh_animation::Easing::Linear,
                    },
                    dc_squoosh_animation::ParsedKeyframe {
                        fraction: 1.0,
                        value: KeyframeValue::Scalar(180.0),
                        easing: dc_squoosh_animation::Easing::Linear,
                    },
                ],
            },
        );
        node_timelines.insert(
            AnimatableProperty::StrokeWeight,
            dc_squoosh_animation::ParsedTimelineData {
                target_easing: dc_squoosh_animation::Easing::Linear,
                keyframes: vec![
                    dc_squoosh_animation::ParsedKeyframe {
                        fraction: 0.0,
                        value: KeyframeValue::Scalar(2.0),
                        easing: dc_squoosh_animation::Easing::Linear,
                    },
                    dc_squoosh_animation::ParsedKeyframe {
                        fraction: 1.0,
                        value: KeyframeValue::Scalar(10.0),
                        easing: dc_squoosh_animation::Easing::Linear,
                    },
                ],
            },
        );

        let interpolator = ViewParamsInterpolator {
            node_timelines: Some(Arc::new(node_timelines)),
            ..Default::default()
        };

        let from_stroke = crate::drawable::style::Stroke {
            stroke_align: crate::drawable::style::StrokeAlign::Center,
            stroke_weight: crate::drawable::style::StrokeWeight::Uniform(2.0),
            strokes: vec![],
        };
        let to_stroke = crate::drawable::style::Stroke {
            stroke_align: crate::drawable::style::StrokeAlign::Center,
            stroke_weight: crate::drawable::style::StrokeWeight::Uniform(10.0),
            strokes: vec![],
        };

        let from = SquooshViewParams::new(
            None,
            None,
            Some(DecomposedMatrix2D::identity()),
            None,
            None,
            Some(from_stroke),
            None,
        );
        let to = SquooshViewParams::new(
            None,
            None,
            Some(DecomposedMatrix2D::identity()),
            None,
            None,
            Some(to_stroke),
            None,
        );

        let res = interpolator.interpolate(&from, &to, 0.5);
        let tr = res.transform().expect("Transform expected");
        assert_eq!(tr.angle(), 90.0, "Rotation angle should be interpolated (0 to 180 at 0.5)");
        let st = res.stroke().expect("Stroke expected");
        assert_eq!(st.stroke_weight, crate::drawable::style::StrokeWeight::Uniform(6.0));
    }
}
