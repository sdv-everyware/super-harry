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

use harry_animation::animated_value::NumberInterpolator;
use harry_animation::api::Interpolator;

use crate::drawable::bounds::Size;

/// View Size interpolator
#[derive(Clone, Debug, Default)]
pub struct SizeInterpolator {
    number_interpolator: NumberInterpolator<f32>,
}

impl Interpolator<Size> for SizeInterpolator {
    fn interpolate(&self, from: &Size, to: &Size, progress: f32) -> Size {
        Size {
            width: self.number_interpolator.interpolate(&from.width, &to.width, progress),
            height: self.number_interpolator.interpolate(&from.height, &to.height, progress),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_size_interpolator() {
        let interpolator = SizeInterpolator::default();
        let from = Size::new(0.0, 0.0);
        let to = Size::new(1.0, 1.0);
        let result = interpolator.interpolate(&from, &to, 0.5);
        assert_eq!(result.width, 0.5);
        assert_eq!(result.height, 0.5);
    }
}
