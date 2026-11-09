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

use crate::interpolator::extensions::{OptionInterpolator, VecInterpolator};
use harry_animation::api::Interpolator;

/// Interpolates `Background` values.
pub mod background;
/// Interpolates `Color` values.
pub mod color;
/// Interpolates `DecomposedMatrix2D` values.
pub mod decomposed_matrix;
/// Provides extension traits for interpolation, such as `OptionInterpolator` and `VecInterpolator`.
pub mod extensions;
/// Interpolates `Rect` values.
pub mod rect;
/// Interpolates `Shape` values.
pub mod shape;
/// Interpolates `Size` values.
mod size;
/// Interpolates `Stroke` values.
pub mod stroke;
/// Interpolates `SquooshViewParams`.
pub mod view_params_interpolator;

/// Interpolates between 2 options. If any of the option is None, the other option will be returned.
pub fn interpolate_option<T: Clone>(
    interpolator: &impl Interpolator<T>,
    from: Option<&T>,
    to: Option<&T>,
    progress: f32,
) -> Option<T> {
    let ext = OptionInterpolator::new(interpolator);
    let from = from.cloned();
    let to = to.cloned();
    ext.interpolate(&from, &to, progress)
}

/// Interpolates between optional vectors.
/// This will iterate through the `to` parameter and try to get the same item from the `from`
/// parameter. If there is no match in the `from` array, the `to` value will be used.
pub fn interpolate_option_vec<T: Clone>(
    interpolator: &impl Interpolator<T>,
    from: Option<&Vec<T>>,
    to: Option<&Vec<T>>,
    progress: f32,
) -> Option<Vec<T>> {
    let vec_extension = VecInterpolator::new(interpolator);
    interpolate_option(&vec_extension, from, to, progress)
}

/// Interpolates between 2 options. If any of the option is None, the other option will be returned.
pub fn interpolate_vec<T: Clone>(
    interpolator: &impl Interpolator<T>,
    from: &[T],
    to: &[T],
    progress: f32,
) -> Vec<T> {
    to.iter()
        .enumerate()
        .map(|(index, to)| {
            let from = from.get(index);
            interpolate_option(interpolator, from, Some(to), progress).unwrap_or_else(|| to.clone())
        })
        .collect()
}
