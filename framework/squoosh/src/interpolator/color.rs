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

use har_graphics_types::Color;
use harry_animation::animated_value::NumberInterpolator;
use harry_animation::api::Interpolator;

/// Interpolates colors.
#[derive(Clone, Debug, Default)]
pub struct ColorInterpolator {
    number_interpolator: NumberInterpolator<f32>,
}

impl Interpolator<Color> for ColorInterpolator {
    fn interpolate(&self, from: &Color, to: &Color, progress: f32) -> Color {
        Color {
            r: self.number_interpolator.interpolate(&from.r, &to.r, progress),
            g: self.number_interpolator.interpolate(&from.g, &to.g, progress),
            b: self.number_interpolator.interpolate(&from.b, &to.b, progress),
            a: self.number_interpolator.interpolate(&from.a, &to.a, progress),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_color_interpolator() {
        let interpolator = ColorInterpolator::default();
        let from = Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };
        let to = Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
        let result = interpolator.interpolate(&from, &to, 0.5);
        assert_eq!(result.r, 0.5);
        assert_eq!(result.g, 0.5);
        assert_eq!(result.b, 0.5);
        assert_eq!(result.a, 0.5);
    }

    #[test]
    fn test_color_interpolator_bounds() {
        let interpolator = ColorInterpolator::default();
        let from = Color { r: 0.1, g: 0.2, b: 0.3, a: 0.4 };
        let to = Color { r: 0.9, g: 0.8, b: 0.7, a: 0.6 };

        let result_start = interpolator.interpolate(&from, &to, 0.0);
        assert_eq!(result_start.r, 0.1);
        assert_eq!(result_start.g, 0.2);
        assert_eq!(result_start.b, 0.3);
        assert_eq!(result_start.a, 0.4);

        let result_end = interpolator.interpolate(&from, &to, 1.0);
        assert_eq!(result_end.r, 0.9);
        assert_eq!(result_end.g, 0.8);
        assert_eq!(result_end.b, 0.7);
        assert_eq!(result_end.a, 0.6);
    }
}
