/*
 * Copyright (C) 2026 The Android Open Source Project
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

use dc_bundle::geometry as DcGeometry;
use std::ops::Sub;

/// X and Y coordinates of a 2D point.
#[derive(Debug, Clone, Copy, PartialOrd, PartialEq, Default)]
pub struct Point {
    /// The x-coordinate of the point.
    pub x: f32,
    /// The y-coordinate of the point.
    pub y: f32,
}

impl Point {
    /// Constructs a Point with all zero values.
    pub fn zero() -> Self {
        Self { x: 0.0, y: 0.0 }
    }

    /// Returns the length of the vector from the origin to this point.
    pub fn length(&self) -> f32 {
        (self.x * self.x + self.y * self.y).sqrt()
    }

    /// Performs linear interpolation between this point and a target point.
    /// - `other`: the target point
    /// - `t`: the interpolation parameter, varies between 0.0 and 1.0
    pub fn lerp(&self, other: Self, t: f32) -> Self {
        Point { x: self.x + (other.x - self.x) * t, y: self.y + (other.y - self.y) * t }
    }
}

impl Sub for Point {
    type Output = Self;

    fn sub(self, other: Self) -> Self::Output {
        Point { x: self.x - other.x, y: self.y - other.y }
    }
}

/// Width and height metrics of a node or other element.
#[derive(Debug, Clone, Copy, PartialOrd, PartialEq, Default)]
pub struct Size {
    /// The width value.
    pub width: f32,
    /// The height value.
    pub height: f32,
}

impl Size {
    /// Constructs a Size from the given width and height values.
    pub fn new(width: f32, height: f32) -> Self {
        Size { width, height }
    }
}

impl From<DcGeometry::Size> for Size {
    fn from(size: DcGeometry::Size) -> Self {
        Self::from(&size)
    }
}

impl From<&DcGeometry::Size> for Size {
    fn from(size: &DcGeometry::Size) -> Self {
        Size { width: size.width, height: size.height }
    }
}

impl From<Size> for DcGeometry::Size {
    fn from(val: Size) -> Self {
        (&val).into()
    }
}

impl From<&Size> for DcGeometry::Size {
    fn from(val: &Size) -> Self {
        DcGeometry::Size { width: val.width, height: val.height, ..Default::default() }
    }
}

/// A Rectangle, used for many things, but most often for representing the
/// bounds of a visual element.
#[derive(Debug, Clone, Copy, PartialOrd, PartialEq, Default)]
pub struct Rect {
    /// The x-coordinate of the top-left corner of the rectangle.
    pub x: f32,
    /// The y-coordinate of the top-left corner of the rectangle.
    pub y: f32,
    /// The width of the rectangle.
    pub width: f32,
    /// The height of the rectangle.
    pub height: f32,
}

impl Rect {
    /// Constructs a Rect from the given upper-left x and y coordinates
    /// and the width and height values.
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self { x, y, width, height }
    }

    /// Constructs a (degenerate) Rect will all zero values.
    pub fn zero() -> Self {
        Self { x: 0.0, y: 0.0, width: 0.0, height: 0.0 }
    }

    /// Returns the dimensions of this Rect as a Size.
    pub fn size(&self) -> Size {
        Size { width: self.width, height: self.height }
    }

    /// Performs linear interpolation between this rectangle and a target
    /// rectangle.
    /// - `other`: the target rectangle
    /// - `t`: the interpolation parameter, varies between 0.0 and 1.0
    pub fn lerp(&self, other: &Rect, t: f32) -> Self {
        let s = 1.0 - t;
        Self {
            x: self.x * s + other.x * t,
            y: self.y * s + other.y * t,
            width: self.width * s + other.width * t,
            height: self.height * s + other.height * t,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_point_zero() {
        let p = Point::zero();
        assert_eq!(p.x, 0.0);
        assert_eq!(p.y, 0.0);
    }

    #[test]
    fn test_point_length() {
        let p = Point { x: 3.0, y: 4.0 };
        assert_eq!(p.length(), 5.0);
    }

    #[test]
    fn test_point_lerp() {
        let p1 = Point { x: 0.0, y: 0.0 };
        let p2 = Point { x: 10.0, y: 20.0 };
        let mid = p1.lerp(p2, 0.5);
        assert_eq!(mid.x, 5.0);
        assert_eq!(mid.y, 10.0);
    }

    #[test]
    fn test_point_sub() {
        let p1 = Point { x: 10.0, y: 20.0 };
        let p2 = Point { x: 3.0, y: 5.0 };
        let diff = p1 - p2;
        assert_eq!(diff.x, 7.0);
        assert_eq!(diff.y, 15.0);
    }

    #[test]
    fn test_size_new() {
        let size = Size::new(10.0, 20.0);
        assert_eq!(size.width, 10.0);
        assert_eq!(size.height, 20.0);
    }

    #[test]
    fn test_size_from_dc_size() {
        let dc_size = DcGeometry::Size { width: 10.0, height: 20.0, ..Default::default() };
        let size = Size::from(dc_size);
        assert_eq!(size.width, 10.0);
        assert_eq!(size.height, 20.0);
    }

    #[test]
    fn test_size_to_dc_size() {
        let size = Size::new(10.0, 20.0);
        let dc_size: DcGeometry::Size = size.into();
        assert_eq!(dc_size.width, 10.0);
        assert_eq!(dc_size.height, 20.0);
    }

    #[test]
    fn test_size_round_trip() {
        let original_size = Size::new(15.0, 25.0);
        let dc_size: DcGeometry::Size = original_size.into();
        let new_size = Size::from(dc_size);
        assert_eq!(original_size, new_size);
    }

    #[test]
    fn test_rect_new() {
        let rect = Rect::new(1.0, 2.0, 10.0, 20.0);
        assert_eq!(rect.x, 1.0);
        assert_eq!(rect.y, 2.0);
        assert_eq!(rect.width, 10.0);
        assert_eq!(rect.height, 20.0);
    }

    #[test]
    fn test_rect_zero() {
        let rect = Rect::zero();
        assert_eq!(rect.x, 0.0);
        assert_eq!(rect.y, 0.0);
        assert_eq!(rect.width, 0.0);
        assert_eq!(rect.height, 0.0);
    }

    #[test]
    fn test_rect_size() {
        let rect = Rect::new(1.0, 2.0, 10.0, 20.0);
        let size = rect.size();
        assert_eq!(size.width, 10.0);
        assert_eq!(size.height, 20.0);
    }

    #[test]
    fn test_rect_lerp() {
        let rect1 = Rect::new(0.0, 0.0, 10.0, 20.0);
        let rect2 = Rect::new(10.0, 20.0, 30.0, 40.0);

        let mid_rect = rect1.lerp(&rect2, 0.5);
        assert_eq!(mid_rect.x, 5.0);
        assert_eq!(mid_rect.y, 10.0);
        assert_eq!(mid_rect.width, 20.0);
        assert_eq!(mid_rect.height, 30.0);

        let start_rect = rect1.lerp(&rect2, 0.0);
        assert_eq!(start_rect, rect1);

        let end_rect = rect1.lerp(&rect2, 1.0);
        assert_eq!(end_rect, rect2);
    }
}
