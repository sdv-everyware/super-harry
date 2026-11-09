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

use crate::drawable::bounds::Rect;
use harry_animation::api::Interpolator;

/// Interpolates impeller_renderer Rect (bounds).
#[derive(Clone, Debug, Default)]
pub struct RectInterpolator;

impl Interpolator<Rect> for RectInterpolator {
    fn interpolate(&self, from: &Rect, to: &Rect, progress: f32) -> Rect {
        from.lerp(to, progress)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rect_interpolator() {
        let interpolator = RectInterpolator;
        let from = Rect::new(0.0, 0.0, 0.0, 0.0);
        let to = Rect::new(0.0, 0.0, 1.0, 1.0);
        let result = interpolator.interpolate(&from, &to, 0.5);
        assert_eq!(result.width, 0.5);
        assert_eq!(result.height, 0.5);
    }
}
