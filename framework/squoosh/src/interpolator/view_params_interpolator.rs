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

use crate::interpolator::background::BackgroundInterpolator;
use crate::interpolator::decomposed_matrix::DecomposedMatrix2DInterpolator;
use crate::interpolator::rect::RectInterpolator;
use crate::interpolator::shape::ShapeInterpolator;
use crate::interpolator::size::SizeInterpolator;
use crate::interpolator::stroke::StrokeInterpolator;
use crate::interpolator::{interpolate_option, interpolate_option_vec};
use crate::view_params::SquooshViewParams;
use harry_animation::animated_value::NumberInterpolator;
use harry_animation::api::Interpolator;

/// Interpolates ViewParams.
#[derive(Clone, Debug, Default)]
pub struct ViewParamsInterpolator {
    number_interpolator: NumberInterpolator<f32>,
    rect_interpolator: RectInterpolator,
    background_interpolator: BackgroundInterpolator,
    stroke_interpolator: StrokeInterpolator,
    shape_interpolator: ShapeInterpolator,
    view_size_interpolator: SizeInterpolator,
    decomposed_matrix_interpolator: DecomposedMatrix2DInterpolator,
}

/// Interpolates between 2 view states.
/// If any of the bounds are set to None, will use the other layout's bounds.
/// If both bounds are none, will only interpolate between opacities.
impl Interpolator<SquooshViewParams> for ViewParamsInterpolator {
    fn interpolate(
        &self,
        from: &SquooshViewParams,
        to: &SquooshViewParams,
        progress: f32,
    ) -> SquooshViewParams {
        SquooshViewParams::new(
            interpolate_option(&self.rect_interpolator, from.bounds(), to.bounds(), progress),
            interpolate_option(
                &self.view_size_interpolator,
                from.view_size(),
                to.view_size(),
                progress,
            ),
            interpolate_option(
                &self.decomposed_matrix_interpolator,
                from.transform(),
                to.transform(),
                progress,
            ),
            interpolate_option(&self.number_interpolator, from.opacity(), to.opacity(), progress),
            interpolate_option_vec(
                &self.background_interpolator,
                from.backgrounds(),
                to.backgrounds(),
                progress,
            ),
            interpolate_option(&self.stroke_interpolator, from.stroke(), to.stroke(), progress),
            interpolate_option(
                &self.shape_interpolator,
                from.container_shape(),
                to.container_shape(),
                progress,
            ),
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
}
