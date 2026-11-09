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

#[cfg(test)]
mod tests {
    use crate::renderer::rect::*;
    use impeller::ImpellerRect;
    use squoosh::drawable::style::{StrokeAlign, StrokeWeight};

    #[test]
    fn test_get_outer_border_uniform_center() {
        let rect = ImpellerRect { x: 10.0, y: 10.0, width: 100.0, height: 100.0 };
        let weight = StrokeWeight::Uniform(10.0);
        let align = StrokeAlign::Center;

        // Center alignment: extends 5.0 (half) outward, 5.0 inward.
        // Outer border should be inflated by 5.0 on all sides.
        let outer = get_outer_border(&rect, &weight, &align);

        assert_eq!(outer.x, 5.0); // 10 - 5
        assert_eq!(outer.y, 5.0); // 10 - 5
        assert_eq!(outer.width, 110.0); // 100 + 5 + 5
        assert_eq!(outer.height, 110.0);
    }

    #[test]
    fn test_get_outer_border_uniform_inside() {
        let rect = ImpellerRect { x: 10.0, y: 10.0, width: 100.0, height: 100.0 };
        let weight = StrokeWeight::Uniform(10.0);
        let align = StrokeAlign::Inside;

        // Inside alignment: outer border IS the rect itself.
        let outer = get_outer_border(&rect, &weight, &align);

        assert_eq!(outer.x, 10.0);
        assert_eq!(outer.y, 10.0);
        assert_eq!(outer.width, 100.0);
        assert_eq!(outer.height, 100.0);
    }

    #[test]
    fn test_get_outer_border_uniform_outside() {
        let rect = ImpellerRect { x: 10.0, y: 10.0, width: 100.0, height: 100.0 };
        let weight = StrokeWeight::Uniform(10.0);
        let align = StrokeAlign::Outside;

        // Outside alignment: extends 10.0 outward.
        let outer = get_outer_border(&rect, &weight, &align);

        assert_eq!(outer.x, 0.0); // 10 - 10
        assert_eq!(outer.y, 0.0);
        assert_eq!(outer.width, 120.0); // 100 + 10 + 10
        assert_eq!(outer.height, 120.0);
    }

    #[test]
    fn test_get_inner_border_uniform_center() {
        let rect = ImpellerRect { x: 10.0, y: 10.0, width: 100.0, height: 100.0 };
        let weight = StrokeWeight::Uniform(10.0);
        let align = StrokeAlign::Center;

        // Center alignment: extends 5.0 inward.
        let inner = get_inner_border(&rect, &weight, &align);

        assert_eq!(inner.x, 15.0); // 10 + 5
        assert_eq!(inner.y, 15.0);
        assert_eq!(inner.width, 90.0); // 100 - 5 - 5
        assert_eq!(inner.height, 90.0);
    }

    #[test]
    fn test_get_outer_border_individual() {
        let rect = ImpellerRect { x: 10.0, y: 10.0, width: 100.0, height: 100.0 };
        let weight = StrokeWeight::Individual { top: 1.0, right: 2.0, bottom: 3.0, left: 4.0 };
        let align = StrokeAlign::Outside;

        let outer = get_outer_border(&rect, &weight, &align);

        assert_eq!(outer.x, 6.0); // 10 - 4 (left)
        assert_eq!(outer.y, 9.0); // 10 - 1 (top)
        assert_eq!(outer.width, 106.0); // 100 + 4 + 2
        assert_eq!(outer.height, 104.0); // 100 + 1 + 3
    }
}
