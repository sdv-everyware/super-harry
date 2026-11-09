// Copyright (C) 2024 The Android Open Source Project
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//      http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use glam::Vec2;

/// A unified 2D primitive that can be stroked or filled.
///
/// `Path2D` stores a list of 2D vertices and a flag indicating whether the path
/// is closed (a polygon) or open (a polyline).
///
/// ## Examples
/// ```rust
/// use viz_framework::Path2D;
///
/// let points = vec![(0.0, 0.0), (1.0, 1.0), (2.0, 0.0)];
/// let open_path = Path2D::from(points);
/// assert!(!open_path.closed);
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct Path2D {
    /// The sequence of vertices defining the path's geometry.
    pub points: smallvec::SmallVec<[Vec2; 64]>,
    /// Indicates whether the path forms a closed polygon loop (true) or open polyline (false).
    pub closed: bool,
}

impl Path2D {
    /// Creates a new `Path2D` from a vector of `Vector2` points.
    pub fn new(points: impl IntoIterator<Item = Vec2>, closed: bool) -> Self {
        Self { points: points.into_iter().collect(), closed }
    }

    /// Returns `true` if the path contains no points.
    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    /// Constructs a closed `Path2D` polygon from a left and right lane spline.
    /// The right spline is automatically reversed to form a proper continuous polygon.
    ///
    /// This is highly useful for creating filled lane highlighting areas in ADAS displays.
    ///
    /// ```rust
    /// use viz_framework::Path2D;
    /// let left = vec![(0.0, 0.0), (0.0, 10.0)];
    /// let right = vec![(3.0, 0.0), (3.0, 10.0)];
    /// let lane_polygon = Path2D::from_lane_splines(&left, &right);
    /// assert!(lane_polygon.closed);
    /// assert_eq!(lane_polygon.points.len(), 4);
    /// ```
    pub fn from_lane_splines(left_spline: &[(f32, f32)], right_spline: &[(f32, f32)]) -> Self {
        if left_spline.is_empty() || right_spline.is_empty() {
            return Self::new(std::iter::empty(), true);
        }

        let mut points: smallvec::SmallVec<[Vec2; 64]> = smallvec::SmallVec::new();

        for p in left_spline {
            points.push(Vec2::new(p.0, p.1));
        }

        for p in right_spline.iter().rev() {
            points.push(Vec2::new(p.0, p.1));
        }

        Self::new(points, true)
    }

    /// Constructs a `Path2D` from a spline, translating all points by a given offset.
    pub fn from_spline_with_offset(spline: &[(f32, f32)], offset_x: f32, offset_y: f32) -> Self {
        let points: smallvec::SmallVec<[Vec2; 64]> =
            spline.iter().map(|&(x, y)| Vec2::new(x + offset_x, y + offset_y)).collect();

        Self::new(points, false)
    }
}

// Ergonomic Trait implementations for easy path creation

impl From<&[Vec2]> for Path2D {
    fn from(points: &[Vec2]) -> Self {
        Path2D { points: points.iter().cloned().collect(), closed: false }
    }
}

impl From<Vec<Vec2>> for Path2D {
    fn from(points: Vec<Vec2>) -> Self {
        Path2D { points: points.into_iter().collect(), closed: false }
    }
}

impl From<&[(f32, f32)]> for Path2D {
    fn from(points: &[(f32, f32)]) -> Self {
        Path2D { points: points.iter().map(|(x, y)| Vec2::new(*x, *y)).collect(), closed: false }
    }
}

impl From<Vec<(f32, f32)>> for Path2D {
    fn from(points: Vec<(f32, f32)>) -> Self {
        Path2D { points: points.into_iter().map(|(x, y)| Vec2::new(x, y)).collect(), closed: false }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_path2d_from_slice_of_vector2() {
        let points = vec![Vec2::new(0.0, 0.0), Vec2::new(1.0, 1.0)];
        let path: Path2D = points.as_slice().into();
        assert_eq!(path.points.len(), 2);
        assert!(!path.closed);
    }

    #[test]
    fn test_path2d_from_vec_of_vector2() {
        let points = vec![Vec2::new(0.0, 0.0), Vec2::new(1.0, 1.0)];
        let path: Path2D = points.into();
        assert_eq!(path.points.len(), 2);
        assert!(!path.closed);
    }

    #[test]
    fn test_path2d_from_slice_of_tuples() {
        let points = [(0.0, 0.0), (1.0, 1.0)];
        let path: Path2D = points.as_slice().into();
        assert_eq!(path.points.len(), 2);
        assert_eq!(path.points[1].x, 1.0);
    }

    #[test]
    fn test_path2d_from_vec_of_tuples() {
        let points = vec![(0.0, 0.0), (1.0, 1.0)];
        let path: Path2D = points.into();
        assert_eq!(path.points.len(), 2);
        assert_eq!(path.points[1].x, 1.0);
    }

    #[test]
    fn test_path2d_new_and_is_empty() {
        let p1 = Path2D::new(vec![], false);
        assert!(p1.is_empty());
        assert!(!p1.closed);

        let p2 = Path2D::new(vec![Vec2::new(0.0, 0.0)], true);
        assert!(!p2.is_empty());
        assert!(p2.closed);
    }

    #[test]
    fn test_path2d_from_lane_splines() {
        let left = vec![(0.0, 0.0), (0.0, 1.0)];
        let right = vec![(1.0, 0.0), (1.0, 1.0)];

        let path = Path2D::from_lane_splines(&left, &right);
        assert_eq!(path.points.len(), 4);
        assert!(path.closed);
        assert_eq!(path.points[0], Vec2::new(0.0, 0.0));
        assert_eq!(path.points[1], Vec2::new(0.0, 1.0));
        assert_eq!(path.points[2], Vec2::new(1.0, 1.0)); // reversed right
        assert_eq!(path.points[3], Vec2::new(1.0, 0.0)); // reversed right

        let empty_path = Path2D::from_lane_splines(&[], &right);
        assert!(empty_path.is_empty());
    }

    #[test]
    fn test_path2d_from_spline_with_offset() {
        let spline = vec![(0.0, 0.0), (1.0, 1.0)];
        let path = Path2D::from_spline_with_offset(&spline, 1.0, -1.0);

        assert_eq!(path.points.len(), 2);
        assert!(!path.closed);
        assert_eq!(path.points[0], Vec2::new(1.0, -1.0));
        assert_eq!(path.points[1], Vec2::new(2.0, 0.0));
    }
}
