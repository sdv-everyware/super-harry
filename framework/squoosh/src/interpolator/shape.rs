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

use crate::drawable::shape::Shape;
use harry_animation::animated_value::NumberInterpolator;
use harry_animation::api::Interpolator;
use log::warn;

/// Interpolates between two `Shape` values.
#[derive(Clone, Debug, Default)]
pub struct ShapeInterpolator {
    /// A number interpolator used for interpolating f32 fields within shapes.
    number_interpolator: NumberInterpolator<f32>,
}

impl Interpolator<Shape> for ShapeInterpolator {
    fn interpolate(&self, from: &Shape, to: &Shape, progress: f32) -> Shape {
        match &to {
            Shape::Rect { is_mask } => {
                if let Shape::Rect { is_mask: from_is_mask } = &from {
                    Shape::Rect { is_mask: if progress < 0.5 { *from_is_mask } else { *is_mask } }
                } else if let Shape::RoundRect {
                    corner_radii: from_corner_radii,
                    corner_smoothing: from_corner_smoothing,
                    is_mask: from_is_mask,
                } = &from
                {
                    Shape::RoundRect {
                        corner_radii: [
                            self.number_interpolator.interpolate(
                                &from_corner_radii[0],
                                &0.0,
                                progress,
                            ),
                            self.number_interpolator.interpolate(
                                &from_corner_radii[1],
                                &0.0,
                                progress,
                            ),
                            self.number_interpolator.interpolate(
                                &from_corner_radii[2],
                                &0.0,
                                progress,
                            ),
                            self.number_interpolator.interpolate(
                                &from_corner_radii[3],
                                &0.0,
                                progress,
                            ),
                        ],
                        corner_smoothing: self.number_interpolator.interpolate(
                            from_corner_smoothing,
                            &0.0,
                            progress,
                        ),
                        is_mask: {
                            if from_is_mask != is_mask {
                                warn!(
                                    "Unexpected is_mask value: {:?} -> to: {:?}",
                                    &from_is_mask, &is_mask
                                );
                            }
                            *is_mask
                        },
                    }
                } else {
                    warn!("Unexpected shape type: {:?} -> to: {:?}", &from, &to);
                    to.clone()
                }
            }

            Shape::RoundRect { corner_radii, corner_smoothing, is_mask } => {
                if let Shape::RoundRect {
                    corner_radii: from_corner_radii,
                    corner_smoothing: from_corner_smoothing,
                    is_mask: from_is_mask,
                } = &from
                {
                    Shape::RoundRect {
                        corner_radii: [
                            self.number_interpolator.interpolate(
                                &from_corner_radii[0],
                                &corner_radii[0],
                                progress,
                            ),
                            self.number_interpolator.interpolate(
                                &from_corner_radii[1],
                                &corner_radii[1],
                                progress,
                            ),
                            self.number_interpolator.interpolate(
                                &from_corner_radii[2],
                                &corner_radii[2],
                                progress,
                            ),
                            self.number_interpolator.interpolate(
                                &from_corner_radii[3],
                                &corner_radii[3],
                                progress,
                            ),
                        ],
                        corner_smoothing: self.number_interpolator.interpolate(
                            from_corner_smoothing,
                            corner_smoothing,
                            progress,
                        ),
                        is_mask: if progress < 0.5 { *from_is_mask } else { *is_mask },
                    }
                } else if let Shape::Rect { is_mask: from_is_mask } = &from {
                    Shape::RoundRect {
                        corner_radii: [
                            self.number_interpolator.interpolate(&0.0, &corner_radii[0], progress),
                            self.number_interpolator.interpolate(&0.0, &corner_radii[1], progress),
                            self.number_interpolator.interpolate(&0.0, &corner_radii[2], progress),
                            self.number_interpolator.interpolate(&0.0, &corner_radii[3], progress),
                        ],
                        corner_smoothing: self.number_interpolator.interpolate(
                            &0.0,
                            corner_smoothing,
                            progress,
                        ),
                        is_mask: if progress < 0.5 { *from_is_mask } else { *is_mask },
                    }
                } else {
                    warn!("Unexpected shape type: {:?} -> to: {:?}", &from, &to);
                    to.clone()
                }
            }

            Shape::VectorRect { paths, strokes, corner_radii, is_mask } => {
                if let Shape::VectorRect {
                    paths: from_paths,
                    strokes: from_strokes,
                    corner_radii: from_corner_radii,
                    is_mask: from_is_mask,
                } = &from
                {
                    Shape::VectorRect {
                        // TODO(b/359670347): Interpolate paths.
                        paths: if progress < 0.5 { from_paths.clone() } else { paths.clone() },
                        // TODO(b/359670347): Interpolate paths.
                        strokes: if progress < 0.5 {
                            from_strokes.clone()
                        } else {
                            strokes.clone()
                        },
                        corner_radii: [
                            self.number_interpolator.interpolate(
                                &from_corner_radii[0],
                                &corner_radii[0],
                                progress,
                            ),
                            self.number_interpolator.interpolate(
                                &from_corner_radii[1],
                                &corner_radii[1],
                                progress,
                            ),
                            self.number_interpolator.interpolate(
                                &from_corner_radii[2],
                                &corner_radii[2],
                                progress,
                            ),
                            self.number_interpolator.interpolate(
                                &from_corner_radii[3],
                                &corner_radii[3],
                                progress,
                            ),
                        ],
                        is_mask: if progress < 0.5 { *from_is_mask } else { *is_mask },
                    }
                } else {
                    warn!("Unexpected shape type: {:?} -> to: {:?}", &from, &to);
                    to.clone()
                }
            }

            Shape::Path { .. } => {
                // TODO(b/359670347): Interpolate paths.
                if progress < 0.5 {
                    from.clone()
                } else {
                    to.clone()
                }
            }

            Shape::Arc {
                paths,
                strokes,
                stroke_cap,
                start_degrees,
                sweep_degrees,
                inner_radius,
                corner_radius,
                is_mask,
            } => {
                if let Shape::Arc {
                    paths: from_paths,
                    strokes: from_strokes,
                    stroke_cap: from_stroke_cap,
                    start_degrees: from_start_degrees,
                    sweep_degrees: from_sweep_degrees,
                    inner_radius: from_inner_radius,
                    corner_radius: from_corner_radius,
                    is_mask: from_is_mask,
                } = &from
                {
                    Shape::Arc {
                        paths: if progress < 0.5 { from_paths.clone() } else { paths.clone() },
                        strokes: if progress < 0.5 {
                            from_strokes.clone()
                        } else {
                            strokes.clone()
                        },
                        stroke_cap: if progress < 0.5 { *from_stroke_cap } else { *stroke_cap },
                        start_degrees: self.number_interpolator.interpolate(
                            from_start_degrees,
                            start_degrees,
                            progress,
                        ),
                        sweep_degrees: self.number_interpolator.interpolate(
                            from_sweep_degrees,
                            sweep_degrees,
                            progress,
                        ),
                        inner_radius: self.number_interpolator.interpolate(
                            from_inner_radius,
                            inner_radius,
                            progress,
                        ),
                        corner_radius: self.number_interpolator.interpolate(
                            from_corner_radius,
                            corner_radius,
                            progress,
                        ),
                        is_mask: if progress < 0.5 { *from_is_mask } else { *is_mask },
                    }
                } else {
                    to.clone()
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_shape_interpolator_rect() {
        let interpolator = ShapeInterpolator::default();
        let from = Shape::Rect { is_mask: false };
        let to = Shape::Rect { is_mask: true };
        let result = interpolator.interpolate(&from, &to, 0.5);
        if let Shape::Rect { is_mask } = result {
            assert!(is_mask);
        } else {
            panic!("Wrong shape type");
        }
    }

    #[test]
    fn test_shape_interpolator_vector_rect() {
        let interpolator = ShapeInterpolator::default();
        let from = Shape::VectorRect {
            paths: vec![].into(),
            strokes: vec![].into(),
            corner_radii: [0.0, 0.0, 0.0, 0.0],
            is_mask: false,
        };
        let to = Shape::VectorRect {
            paths: vec![].into(),
            strokes: vec![].into(),
            corner_radii: [1.0, 1.0, 1.0, 1.0],
            is_mask: false,
        };
        let result = interpolator.interpolate(&from, &to, 0.5);
        if let Shape::VectorRect { corner_radii, .. } = result {
            assert_eq!(corner_radii, [0.5, 0.5, 0.5, 0.5]);
        } else {
            panic!("Wrong shape type");
        }
    }

    #[test]
    fn test_shape_interpolator_path() {
        use har_graphics_types::{PathElement, StrokeCap, WindingRule};
        let interpolator = ShapeInterpolator::default();
        let from = Shape::Path {
            paths: vec![].into(),
            strokes: vec![].into(),
            stroke_cap: StrokeCap::None,
            is_mask: false,
        };
        let to = Shape::Path {
            paths: vec![PathElement { commands: vec![], winding_rule: WindingRule::NonZero }]
                .into(),
            strokes: vec![PathElement { commands: vec![], winding_rule: WindingRule::NonZero }]
                .into(),
            stroke_cap: StrokeCap::None,
            is_mask: true,
        };
        let result = interpolator.interpolate(&from, &to, 0.5);
        assert_eq!(result, to);
    }

    #[test]
    fn test_shape_interpolator_arc() {
        use har_graphics_types::StrokeCap;
        let interpolator = ShapeInterpolator::default();
        let from = Shape::Arc {
            paths: vec![].into(),
            strokes: vec![].into(),
            stroke_cap: StrokeCap::None,
            start_degrees: 0.0,
            sweep_degrees: 0.0,
            inner_radius: 0.0,
            corner_radius: 0.0,
            is_mask: false,
        };
        let to = Shape::Arc {
            paths: vec![].into(),
            strokes: vec![].into(),
            stroke_cap: StrokeCap::None,
            start_degrees: 1.0,
            sweep_degrees: 1.0,
            inner_radius: 1.0,
            corner_radius: 1.0,
            is_mask: false,
        };
        let result = interpolator.interpolate(&from, &to, 0.5);
        if let Shape::Arc { start_degrees, sweep_degrees, inner_radius, corner_radius, .. } = result
        {
            assert_eq!(start_degrees, 0.5);
            assert_eq!(sweep_degrees, 0.5);
            assert_eq!(inner_radius, 0.5);
            assert_eq!(corner_radius, 0.5);
        } else {
            panic!("Wrong shape type");
        }
    }

    #[test]
    fn test_shape_interpolator_mismatched_types() {
        let interpolator = ShapeInterpolator::default();
        let from = Shape::Rect { is_mask: false };
        let to = Shape::RoundRect {
            corner_radii: [1.0, 1.0, 1.0, 1.0],
            corner_smoothing: 1.0,
            is_mask: false,
        };
        let result = interpolator.interpolate(&from, &to, 0.5);

        let expected = Shape::RoundRect {
            corner_radii: [0.5, 0.5, 0.5, 0.5],
            corner_smoothing: 0.5,
            is_mask: false,
        };
        assert_eq!(result, expected);
    }

    #[test]
    fn test_shape_interpolator_round_rect() {
        let interpolator = ShapeInterpolator::default();
        let from = Shape::RoundRect {
            corner_radii: [0.0, 0.0, 0.0, 0.0],
            corner_smoothing: 0.0,
            is_mask: false,
        };
        let to = Shape::RoundRect {
            corner_radii: [1.0, 1.0, 1.0, 1.0],
            corner_smoothing: 1.0,
            is_mask: false,
        };
        let result = interpolator.interpolate(&from, &to, 0.5);
        if let Shape::RoundRect { corner_radii, corner_smoothing, .. } = result {
            assert_eq!(corner_radii, [0.5, 0.5, 0.5, 0.5]);
            assert_eq!(corner_smoothing, 0.5);
        } else {
            panic!("Wrong shape type");
        }
    }

    #[test]
    fn test_shape_interpolator_round_rect_mask() {
        let interpolator = ShapeInterpolator::default();
        let from = Shape::RoundRect {
            corner_radii: [0.0, 0.0, 0.0, 0.0],
            corner_smoothing: 0.0,
            is_mask: false,
        };
        let to = Shape::RoundRect {
            corner_radii: [1.0, 1.0, 1.0, 1.0],
            corner_smoothing: 1.0,
            is_mask: true,
        };
        let result = interpolator.interpolate(&from, &to, 0.5);
        if let Shape::RoundRect { is_mask, .. } = result {
            assert!(is_mask); // is_mask should take the value from `to`
        } else {
            panic!("Wrong shape type");
        }
    }

    #[test]
    fn test_shape_interpolator_mismatched_arc() {
        let interpolator = ShapeInterpolator::default();
        let from = Shape::Rect { is_mask: false };
        let to = Shape::Arc {
            paths: vec![].into(),
            strokes: vec![].into(),
            stroke_cap: har_graphics_types::StrokeCap::None,
            start_degrees: 1.0,
            sweep_degrees: 1.0,
            inner_radius: 1.0,
            corner_radius: 1.0,
            is_mask: false,
        };
        let result = interpolator.interpolate(&from, &to, 0.5);
        assert_eq!(result, to);
    }

    #[test]
    fn test_shape_interpolator_mismatched_vector_rect() {
        let interpolator = ShapeInterpolator::default();
        let from = Shape::Rect { is_mask: false };
        let to = Shape::VectorRect {
            paths: vec![].into(),
            strokes: vec![].into(),
            corner_radii: [1.0, 1.0, 1.0, 1.0],
            is_mask: false,
        };
        let result = interpolator.interpolate(&from, &to, 0.5);
        assert_eq!(result, to);
    }

    #[test]
    fn test_shape_interpolator_progress_zero() {
        let interpolator = ShapeInterpolator::default();
        let from = Shape::RoundRect {
            corner_radii: [0.0, 0.0, 0.0, 0.0],
            corner_smoothing: 0.0,
            is_mask: false,
        };
        let to = Shape::RoundRect {
            corner_radii: [1.0, 1.0, 1.0, 1.0],
            corner_smoothing: 1.0,
            is_mask: true,
        };
        let result = interpolator.interpolate(&from, &to, 0.0);
        assert_eq!(result, from);
    }

    #[test]
    fn test_shape_interpolator_progress_one() {
        let interpolator = ShapeInterpolator::default();
        let from = Shape::RoundRect {
            corner_radii: [0.0, 0.0, 0.0, 0.0],
            corner_smoothing: 0.0,
            is_mask: false,
        };
        let to = Shape::RoundRect {
            corner_radii: [1.0, 1.0, 1.0, 1.0],
            corner_smoothing: 1.0,
            is_mask: true,
        };
        let result = interpolator.interpolate(&from, &to, 1.0);
        assert_eq!(result, to);
    }
}
