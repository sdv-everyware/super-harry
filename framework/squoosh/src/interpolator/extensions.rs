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

use crate::interpolator::interpolate_option;
use harry_animation::api::Interpolator;
use std::marker::PhantomData;

/// Interpolates Vec<T>.
/// It borrows the original interpolator for the type and applies it on a vector.
/// This instance follows the lifecycle of the interpolator borrow.
#[derive(Debug, Clone)]
pub struct VecInterpolator<'a, T: Clone, InterpolatorType: Interpolator<T> + Clone> {
    interpolator: &'a InterpolatorType,
    _t: PhantomData<T>,
}

impl<'a, T: Clone, InterpolatorType: Interpolator<T>> VecInterpolator<'a, T, InterpolatorType> {
    /// Interpolates with the given interpolator.
    pub fn new(interpolator: &'a InterpolatorType) -> VecInterpolator<'a, T, InterpolatorType> {
        Self { interpolator, _t: PhantomData }
    }
}

impl<T: Clone, InterpolatorType: Interpolator<T>> Interpolator<Vec<T>>
    for VecInterpolator<'_, T, InterpolatorType>
{
    fn interpolate(&self, from: &Vec<T>, to: &Vec<T>, progress: f32) -> Vec<T> {
        to.iter()
            .enumerate()
            .map(|(index, to)| {
                let from = from.get(index);
                // TODO: Too much clone.
                interpolate_option(self.interpolator, from, Some(to), progress)
                    .unwrap_or_else(|| to.clone())
            })
            .collect()
    }
}

/// Interpolates Option<T>
/// It borrows the original interpolator for the type and applies it on an Option.
/// This instance follows the lifecycle of the interpolator borrow.
#[derive(Clone, Debug)]
pub struct OptionInterpolator<'a, T: Clone, InterpolatorType: Interpolator<T>> {
    interpolator: &'a InterpolatorType,
    _t: PhantomData<T>,
}

impl<'a, T: Clone, InterpolatorType: Interpolator<T>> OptionInterpolator<'a, T, InterpolatorType> {
    /// Interpolates with custom interpolator.
    pub fn new(interpolator: &'a InterpolatorType) -> Self {
        Self { interpolator, _t: PhantomData }
    }
}

impl<T: Clone, InterpolatorType: Clone + Interpolator<T>> Interpolator<Option<T>>
    for OptionInterpolator<'_, T, InterpolatorType>
{
    fn interpolate(&self, from: &Option<T>, to: &Option<T>, progress: f32) -> Option<T> {
        from.as_ref()
            .and_then(|from| {
                to.as_ref()
                    .map(|to| self.interpolator.interpolate(from, to, progress))
                    .or(Some(from.clone()))
            })
            .or(to.clone())
    }
}

/// Interpolates 2 element tuples by interpolating both elements.
/// It borrows the original interpolators for the types and applies it on a 2 element tuple.
/// This instance follows the lifecycle of the interpolator borrow.
#[derive(Clone, Debug)]
pub struct TupleInterpolator<
    'a,
    T0: Clone,
    T1: Clone,
    InterpolatorType0: Interpolator<T0>,
    InterpolatorType1: Interpolator<T1>,
> {
    interpolator0: &'a InterpolatorType0,
    _t0: PhantomData<T0>,
    interpolator1: &'a InterpolatorType1,
    _t1: PhantomData<T1>,
}

impl<
        'a,
        T0: Clone,
        T1: Clone,
        InterpolatorType0: Interpolator<T0>,
        InterpolatorType1: Interpolator<T1>,
    > TupleInterpolator<'a, T0, T1, InterpolatorType0, InterpolatorType1>
{
    /// Creates a new interpolator using the given interpolator for `.0` and `.1`.
    pub fn new(interpolator0: &'a InterpolatorType0, interpolator1: &'a InterpolatorType1) -> Self {
        Self { interpolator0, _t0: PhantomData, interpolator1, _t1: PhantomData }
    }
}

impl<
        T0: Clone,
        T1: Clone,
        InterpolatorType0: Interpolator<T0>,
        InterpolatorType1: Interpolator<T1>,
    > Interpolator<(T0, T1)>
    for TupleInterpolator<'_, T0, T1, InterpolatorType0, InterpolatorType1>
{
    fn interpolate(&self, from: &(T0, T1), to: &(T0, T1), progress: f32) -> (T0, T1) {
        (
            self.interpolator0.interpolate(&from.0, &to.0, progress),
            self.interpolator1.interpolate(&from.1, &to.1, progress),
        )
    }
}

/// Interpolates [T; N].
/// It borrows the original interpolator for the type and applies it on an array.
/// This instance follows the lifecycle of the interpolator borrow.
#[derive(Debug, Clone)]
pub struct ArrayInterpolator<
    'a,
    T: Clone,
    InterpolatorType: Interpolator<T> + Clone,
    const N: usize,
> {
    interpolator: &'a InterpolatorType,
    _t: PhantomData<T>,
}

impl<'a, T: Clone, InterpolatorType: Interpolator<T>, const N: usize>
    ArrayInterpolator<'a, T, InterpolatorType, N>
{
    /// Interpolates with the given interpolator.
    pub fn new(
        interpolator: &'a InterpolatorType,
    ) -> ArrayInterpolator<'a, T, InterpolatorType, N> {
        Self { interpolator, _t: PhantomData }
    }
}

impl<T: Clone, InterpolatorType: Interpolator<T>, const N: usize> Interpolator<[T; N]>
    for ArrayInterpolator<'_, T, InterpolatorType, N>
{
    fn interpolate(&self, from: &[T; N], to: &[T; N], progress: f32) -> [T; N] {
        let mut out = to.clone();
        for (index, value) in to.iter().enumerate() {
            out[index] =
                interpolate_option(self.interpolator, from.get(index), Some(value), progress)
                    .unwrap_or_else(|| value.clone());
        }
        out
    }
}
