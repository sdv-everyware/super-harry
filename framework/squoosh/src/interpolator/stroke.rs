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

use crate::drawable::style::Stroke;
use crate::drawable::style::StrokeWeight;
use crate::interpolator::background::BackgroundInterpolator;
use crate::interpolator::extensions::VecInterpolator;
use harry_animation::animated_value::NumberInterpolator;
use harry_animation::api::Interpolator;
use log::warn;

/// A stroke interpolator.
/// Will not animate stroke alignment, will just use the target value.
#[derive(Clone, Debug, Default)]
pub struct StrokeInterpolator {
    number_interpolator: NumberInterpolator<f32>,
    background_interpolator: BackgroundInterpolator,
}

impl Interpolator<Stroke> for StrokeInterpolator {
    fn interpolate(&self, from: &Stroke, to: &Stroke, progress: f32) -> Stroke {
        if from.stroke_align != to.stroke_align {
            warn!(
                "Stroke align mismatch. From: {:?}, to: {:?}",
                from.stroke_align, to.stroke_align
            );
        }

        // find and interpolate matches only.
        let stroke_weight = match &to.stroke_weight {
            StrokeWeight::Uniform(to_uniform) => match &from.stroke_weight {
                StrokeWeight::Uniform(from_uniform) => StrokeWeight::Uniform(
                    self.number_interpolator.interpolate(from_uniform, to_uniform, progress),
                ),
                StrokeWeight::Individual { .. } => to.stroke_weight.clone(),
            },

            StrokeWeight::Individual { top, right, bottom, left } => match &from.stroke_weight {
                StrokeWeight::Uniform(_) => to.stroke_weight.clone(),
                StrokeWeight::Individual {
                    top: from_top,
                    right: from_right,
                    bottom: from_bottom,
                    left: from_left,
                } => StrokeWeight::Individual {
                    top: self.number_interpolator.interpolate(from_top, top, progress),
                    right: self.number_interpolator.interpolate(from_right, right, progress),
                    bottom: self.number_interpolator.interpolate(from_bottom, bottom, progress),
                    left: self.number_interpolator.interpolate(from_left, left, progress),
                },
            },
        };

        let vec_interpolator = VecInterpolator::new(&self.background_interpolator);

        Stroke {
            stroke_align: to.stroke_align,
            stroke_weight,
            strokes: vec_interpolator.interpolate(&from.strokes, &to.strokes, progress),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawable::style::{Background, StrokeAlign};
    use har_graphics_types::Color;

    #[test]
    fn test_stroke_interpolator_uniform() {
        let interpolator = StrokeInterpolator::default();
        let from = Stroke {
            stroke_align: StrokeAlign::Center,
            stroke_weight: StrokeWeight::Uniform(0.0),
            strokes: vec![Background::Solid {
                color: Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 },
                opacity: 0.2,
            }],
        };
        let to = Stroke {
            stroke_align: StrokeAlign::Center,
            stroke_weight: StrokeWeight::Uniform(1.0),
            strokes: vec![Background::Solid {
                color: Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
                opacity: 0.8,
            }],
        };
        let result = interpolator.interpolate(&from, &to, 0.5);
        if let StrokeWeight::Uniform(weight) = result.stroke_weight {
            assert_eq!(weight, 0.5);
        } else {
            panic!("Wrong stroke weight type");
        }
        assert_eq!(result.strokes.len(), 1);
        if let Background::Solid { color, opacity } = &result.strokes[0] {
            assert_eq!(color.r, 0.5);
            assert_eq!(color.g, 0.5);
            assert_eq!(color.b, 0.5);
            assert_eq!(color.a, 0.5);
            assert_eq!(*opacity, 0.5);
        } else {
            panic!("Wrong background type");
        }
    }

    #[test]
    fn test_stroke_interpolator_individual() {
        let interpolator = StrokeInterpolator::default();
        let from = Stroke {
            stroke_align: StrokeAlign::Center,
            stroke_weight: StrokeWeight::Individual {
                top: 0.0,
                right: 0.0,
                bottom: 0.0,
                left: 0.0,
            },
            strokes: vec![Background::Solid {
                color: Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 },
                opacity: 1.0,
            }],
        };
        let to = Stroke {
            stroke_align: StrokeAlign::Center,
            stroke_weight: StrokeWeight::Individual {
                top: 1.0,
                right: 1.0,
                bottom: 1.0,
                left: 1.0,
            },
            strokes: vec![Background::Solid {
                color: Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
                opacity: 1.0,
            }],
        };
        let result = interpolator.interpolate(&from, &to, 0.5);
        if let StrokeWeight::Individual { top, right, bottom, left } = result.stroke_weight {
            assert_eq!(top, 0.5);
            assert_eq!(right, 0.5);
            assert_eq!(bottom, 0.5);
            assert_eq!(left, 0.5);
        } else {
            panic!("Wrong stroke weight type");
        }
    }
}
