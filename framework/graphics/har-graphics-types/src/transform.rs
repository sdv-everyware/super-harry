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

use dc_bundle::matrix_transform::AffineTransform as DcAffineTransform;
use dc_bundle::matrix_transform::LayoutTransform as DcLayoutTransform;

/// A 3D transformation matrix.
#[derive(Debug, Clone, PartialEq)]
pub struct Transform {
    /// Element at row 1, column 1.
    pub m11: f32,
    /// Element at row 1, column 2.
    pub m12: f32,
    /// Element at row 1, column 3.
    pub m13: f32,
    /// Element at row 1, column 4.
    pub m14: f32,
    /// Element at row 2, column 1.
    pub m21: f32,
    /// Element at row 2, column 2.
    pub m22: f32,
    /// Element at row 2, column 3.
    pub m23: f32,
    /// Element at row 2, column 4.
    pub m24: f32,
    /// Element at row 3, column 1.
    pub m31: f32,
    /// Element at row 3, column 2.
    pub m32: f32,
    /// Element at row 3, column 3.
    pub m33: f32,
    /// Element at row 3, column 4.
    pub m34: f32,
    /// Element at row 4, column 1 (translation X).
    pub m41: f32,
    /// Element at row 4, column 2 (translation Y).
    pub m42: f32,
    /// Element at row 4, column 3 (translation Z).
    pub m43: f32,
    /// Element at row 4, column 4.
    pub m44: f32,
}

impl From<&AffineTransform> for Transform {
    /// Converts a 2D `AffineTransform` into a 3D `Transform`.
    /// The Z-axis components are set to identity values.
    fn from(xform: &AffineTransform) -> Self {
        Transform {
            m11: xform.m11,
            m12: xform.m12,
            m13: 0.0,
            m14: 0.0,
            m21: xform.m21,
            m22: xform.m22,
            m23: 0.0,
            m24: 0.0,
            m31: 0.0,
            m32: 0.0,
            m33: 1.0,
            m34: 0.0,
            m41: xform.m31,
            m42: xform.m32,
            m43: 0.0,
            m44: 1.0,
        }
    }
}

impl From<&DcLayoutTransform> for Transform {
    fn from(xform: &DcLayoutTransform) -> Self {
        Transform {
            m11: xform.m11,
            m12: xform.m12,
            m13: xform.m13,
            m14: xform.m14,
            m21: xform.m21,
            m22: xform.m22,
            m23: xform.m23,
            m24: xform.m24,
            m31: xform.m31,
            m32: xform.m32,
            m33: xform.m33,
            m34: xform.m34,
            m41: xform.m41,
            m42: xform.m42,
            m43: xform.m43,
            m44: xform.m44,
        }
    }
}

impl From<&Transform> for DcLayoutTransform {
    fn from(val: &Transform) -> Self {
        DcLayoutTransform {
            m11: val.m11,
            m12: val.m12,
            m13: val.m13,
            m14: val.m14,
            m21: val.m21,
            m22: val.m22,
            m23: val.m23,
            m24: val.m24,
            m31: val.m31,
            m32: val.m32,
            m33: val.m33,
            m34: val.m34,
            m41: val.m41,
            m42: val.m42,
            m43: val.m43,
            m44: val.m44,
            ..Default::default()
        }
    }
}

impl std::ops::Mul<Transform> for Transform {
    type Output = Self;

    fn mul(self, rhs: Transform) -> Self::Output {
        Transform {
            m11: self.m11 * rhs.m11 + self.m12 * rhs.m21 + self.m13 * rhs.m31 + self.m14 * rhs.m41,
            m12: self.m11 * rhs.m12 + self.m12 * rhs.m22 + self.m13 * rhs.m32 + self.m14 * rhs.m42,
            m13: self.m11 * rhs.m13 + self.m12 * rhs.m23 + self.m13 * rhs.m33 + self.m14 * rhs.m43,
            m14: self.m11 * rhs.m14 + self.m12 * rhs.m24 + self.m13 * rhs.m34 + self.m14 * rhs.m44,
            m21: self.m21 * rhs.m11 + self.m22 * rhs.m21 + self.m23 * rhs.m31 + self.m24 * rhs.m41,
            m22: self.m21 * rhs.m12 + self.m22 * rhs.m22 + self.m23 * rhs.m32 + self.m24 * rhs.m42,
            m23: self.m21 * rhs.m13 + self.m22 * rhs.m23 + self.m23 * rhs.m33 + self.m24 * rhs.m43,
            m24: self.m21 * rhs.m14 + self.m22 * rhs.m24 + self.m23 * rhs.m34 + self.m24 * rhs.m44,
            m31: self.m31 * rhs.m11 + self.m32 * rhs.m21 + self.m33 * rhs.m31 + self.m34 * rhs.m41,
            m32: self.m31 * rhs.m12 + self.m32 * rhs.m22 + self.m33 * rhs.m32 + self.m34 * rhs.m42,
            m33: self.m31 * rhs.m13 + self.m32 * rhs.m23 + self.m33 * rhs.m33 + self.m34 * rhs.m43,
            m34: self.m31 * rhs.m14 + self.m32 * rhs.m24 + self.m33 * rhs.m34 + self.m34 * rhs.m44,
            m41: self.m41 * rhs.m11 + self.m42 * rhs.m21 + self.m43 * rhs.m31 + self.m44 * rhs.m41,
            m42: self.m41 * rhs.m12 + self.m42 * rhs.m22 + self.m43 * rhs.m32 + self.m44 * rhs.m42,
            m43: self.m41 * rhs.m13 + self.m42 * rhs.m23 + self.m43 * rhs.m33 + self.m44 * rhs.m43,
            m44: self.m41 * rhs.m14 + self.m42 * rhs.m24 + self.m43 * rhs.m34 + self.m44 * rhs.m44,
        }
    }
}

impl Transform {
    /// Creates a 3D identity matrix.
    pub fn identity() -> Self {
        Self {
            m11: 1.0,
            m12: 0.0,
            m13: 0.0,
            m14: 0.0,
            m21: 0.0,
            m22: 1.0,
            m23: 0.0,
            m24: 0.0,
            m31: 0.0,
            m32: 0.0,
            m33: 1.0,
            m34: 0.0,
            m41: 0.0,
            m42: 0.0,
            m43: 0.0,
            m44: 1.0,
        }
    }

    /// Creates a `Transform` from a 4x4 array of `f32` values in row-major order.
    pub fn from_row_arrays(a: [[f32; 4]; 4]) -> Self {
        Self {
            m11: a[0][0],
            m12: a[0][1],
            m13: a[0][2],
            m14: a[0][3],
            m21: a[1][0],
            m22: a[1][1],
            m23: a[1][2],
            m24: a[1][3],
            m31: a[2][0],
            m32: a[2][1],
            m33: a[2][2],
            m34: a[2][3],
            m41: a[3][0],
            m42: a[3][1],
            m43: a[3][2],
            m44: a[3][3],
        }
    }

    /// Creates a 3D scaling matrix.
    pub fn make_scale(x: f32, y: f32, z: f32) -> Self {
        Self {
            m11: x,
            m12: 0.0,
            m13: 0.0,
            m14: 0.0,
            m21: 0.0,
            m22: y,
            m23: 0.0,
            m24: 0.0,
            m31: 0.0,
            m32: 0.0,
            m33: z,
            m34: 0.0,
            m41: 0.0,
            m42: 0.0,
            m43: 0.0,
            m44: 1.0,
        }
    }

    /// Creates a 3D translation matrix.
    pub fn make_translate(x: f32, y: f32, z: f32) -> Self {
        Self {
            m11: 1.0,
            m12: 0.0,
            m13: 0.0,
            m14: 0.0,
            m21: 0.0,
            m22: 1.0,
            m23: 0.0,
            m24: 0.0,
            m31: 0.0,
            m32: 0.0,
            m33: 1.0,
            m34: 0.0,
            m41: x,
            m42: y,
            m43: z,
            m44: 1.0,
        }
    }

    /// Creates a 3D rotation matrix around the Z-axis.
    pub fn make_rotate_z(theta: f32) -> Self {
        let cos_theta = f32::cos(theta);
        let sin_theta = f32::sin(theta);
        Self {
            m11: cos_theta,
            m12: sin_theta,
            m13: 0.0,
            m14: 0.0,
            m21: -sin_theta,
            m22: cos_theta,
            m23: 0.0,
            m24: 0.0,
            m31: 0.0,
            m32: 0.0,
            m33: 1.0,
            m34: 0.0,
            m41: 0.0,
            m42: 0.0,
            m43: 0.0,
            m44: 1.0,
        }
    }

    /// Converts the transform matrix to a row-major array of 16 `f32` values.
    pub fn to_row_major_array(&self) -> [f32; 16] {
        [
            self.m11, self.m12, self.m13, self.m14, self.m21, self.m22, self.m23, self.m24,
            self.m31, self.m32, self.m33, self.m34, self.m41, self.m42, self.m43, self.m44,
        ]
    }
}

/// A 2D Affine transformation matrix.  This is intended only for scale,
/// rotation, translation, and shear operations in 2D.
#[derive(Debug, Clone, PartialEq)]
pub struct AffineTransform {
    /// Element at row 1, column 1 (scales X, affects X-shear).
    pub m11: f32,
    /// Element at row 1, column 2 (rotates/shears Y into X).
    pub m12: f32,
    /// Element at row 2, column 1 (rotates/shears X into Y).
    pub m21: f32,
    /// Element at row 2, column 2 (scales Y, affects Y-shear).
    pub m22: f32,
    /// Element at row 3, column 1 (translation X).
    pub m31: f32,
    /// Element at row 3, column 2 (translation Y).
    pub m32: f32,
}

impl From<&AffineTransform> for DcAffineTransform {
    fn from(val: &AffineTransform) -> Self {
        DcAffineTransform {
            m11: val.m11,
            m12: val.m12,
            m21: val.m21,
            m22: val.m22,
            m31: val.m31,
            m32: val.m32,
            ..Default::default()
        }
    }
}

impl From<DcAffineTransform> for AffineTransform {
    fn from(value: DcAffineTransform) -> Self {
        AffineTransform {
            m11: value.m11,
            m12: value.m12,
            m21: value.m21,
            m22: value.m22,
            m31: value.m31,
            m32: value.m32,
        }
    }
}

impl AffineTransform {
    /// The 2D identity transform.
    pub const IDENTITY: AffineTransform =
        AffineTransform { m11: 1.0, m12: 0.0, m21: 0.0, m22: 1.0, m31: 0.0, m32: 0.0 };

    /// Creates a 2D (2x3) identity matrix.
    pub fn identity() -> Self {
        Self::IDENTITY
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Helper to compare two f32 values.
    fn fp_equal(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn test_transform_from_affine() {
        let affine = AffineTransform { m11: 1.0, m12: 2.0, m21: 3.0, m22: 4.0, m31: 5.0, m32: 6.0 };
        let transform = Transform::from(&affine);
        assert_eq!(transform.m11, 1.0);
        assert_eq!(transform.m12, 2.0);
        assert_eq!(transform.m21, 3.0);
        assert_eq!(transform.m22, 4.0);
        assert_eq!(transform.m41, 5.0);
        assert_eq!(transform.m42, 6.0);
        assert_eq!(transform.m33, 1.0);
        assert_eq!(transform.m44, 1.0);
    }

    #[test]
    fn test_transform_identity() {
        let transform = Transform::identity();
        assert_eq!(transform.m11, 1.0);
        assert_eq!(transform.m22, 1.0);
        assert_eq!(transform.m33, 1.0);
        assert_eq!(transform.m44, 1.0);
        assert_eq!(transform.m12, 0.0);
    }

    #[test]
    fn test_transform_multiplication() {
        let t1 = Transform::make_translate(10.0, 0.0, 0.0);
        let t2 = Transform::make_scale(2.0, 1.0, 1.0);
        let t3 = t1 * t2;
        assert_eq!(t3.m11, 2.0);
        assert_eq!(t3.m41, 20.0);
    }

    #[test]
    fn test_transform_make_rotate_z() {
        let angle = std::f32::consts::PI / 2.0; // 90 degrees
        let transform = Transform::make_rotate_z(angle);
        assert!(fp_equal(transform.m11, 0.0));
        assert!(fp_equal(transform.m12, 1.0));
        assert!(fp_equal(transform.m21, -1.0));
        assert!(fp_equal(transform.m22, 0.0));
    }

    #[test]
    fn test_affine_transform_round_trip() {
        let original_affine =
            AffineTransform { m11: 1.0, m12: 2.0, m21: 3.0, m22: 4.0, m31: 5.0, m32: 6.0 };
        let dc_affine: DcAffineTransform = (&original_affine).into();
        let new_affine = AffineTransform::from(dc_affine);
        assert_eq!(original_affine, new_affine);
    }
}
