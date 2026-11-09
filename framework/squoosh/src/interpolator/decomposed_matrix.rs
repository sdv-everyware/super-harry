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

use crate::transform::DecomposedMatrix2D;
use harry_animation::api::Interpolator;

/// Interpolator for `DecomposedMatrix2D`.
#[derive(Clone, Default, Debug)]
pub struct DecomposedMatrix2DInterpolator;

impl Interpolator<DecomposedMatrix2D> for DecomposedMatrix2DInterpolator {
    fn interpolate(
        &self,
        from: &DecomposedMatrix2D,
        to: &DecomposedMatrix2D,
        progress: f32,
    ) -> DecomposedMatrix2D {
        let iv = 1f32 - progress;

        let result_translate_x = to.translate_x() * progress + from.translate_x() * iv;
        let result_translate_y = to.translate_y() * progress + from.translate_y() * iv;
        let result_angle = to.angle() * progress + from.angle() * iv;
        let result_scale_x = to.scale_x() * progress + from.scale_x() * iv;
        let result_scale_y = to.scale_y() * progress + from.scale_y() * iv;
        let result_shear = to.shear() * progress + from.shear() * iv;

        DecomposedMatrix2D::new(
            result_scale_x,
            result_scale_y,
            result_translate_x,
            result_translate_y,
            result_angle,
            result_shear,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_decomposed_matrix_interpolator() {
        let interpolator = DecomposedMatrix2DInterpolator;
        let from = DecomposedMatrix2D::new(0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        let to = DecomposedMatrix2D::new(1.0, 1.0, 1.0, 1.0, 1.0, 1.0);
        let result = interpolator.interpolate(&from, &to, 0.5);
        assert_eq!(result.scale_x(), 0.5);
        assert_eq!(result.scale_y(), 0.5);
        assert_eq!(result.translate_x(), 0.5);
        assert_eq!(result.translate_y(), 0.5);
        assert_eq!(result.angle(), 0.5);
        assert_eq!(result.shear(), 0.5);
    }
}
