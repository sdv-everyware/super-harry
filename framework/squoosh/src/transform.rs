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

use crate::drawable::transform::Transform;

/// A scale multiplies the size (bitmaps?), while resize will change bounds and other settings.
/// Defines how a view's dimensions are altered.
#[derive(Debug, Clone)]
pub enum Resize {
    /// No transformation applied.
    ChangeBounds,
    /// Scale transformation applied.
    Scale {
        /// The scale factor along the X-axis.
        scale_x: f32,
        /// The scale factor along the Y-axis.
        scale_y: f32,
    },
}

#[derive(Clone, Debug)]
/// A transformation matrix decomposed into meaningful parameters that we can interpolate safely.
pub struct DecomposedMatrix2D {
    /// Scale factor in the X direction.
    scale_x: f32,

    /// Scale factor in the Y direction.
    scale_y: f32,

    /// Translation in the X direction.
    translate_x: f32,

    /// Translation in the Y direction.
    translate_y: f32,

    /// Rotation around the Z axis, in radians.
    angle: f32,

    /// Shear angle (PI/2 - angle between the X and Y axes).
    shear: f32,
}

impl DecomposedMatrix2D {
    /// Creates an identity transformation (no-transformation matrix).
    pub fn identity() -> Self {
        DecomposedMatrix2D {
            scale_x: 1.0,
            scale_y: 1.0,
            translate_x: 0.0,
            translate_y: 0.0,
            angle: 0.0,
            shear: 0.0,
        }
    }

    /// Create a new decomposed matrix using the raw params.
    pub fn new(
        scale_x: f32,
        scale_y: f32,
        translate_x: f32,
        translate_y: f32,
        angle: f32,
        shear: f32,
    ) -> Self {
        Self { scale_x, scale_y, translate_x, translate_y, angle, shear }
    }

    /// Returns the scale factor along the X-axis.
    pub fn scale_x(&self) -> f32 {
        self.scale_x
    }
    /// Returns the scale factor along the Y-axis.
    pub fn scale_y(&self) -> f32 {
        self.scale_y
    }
    /// Returns the translation along the X-axis.
    pub fn translate_x(&self) -> f32 {
        self.translate_x
    }
    /// Returns the translation along the Y-axis.
    pub fn translate_y(&self) -> f32 {
        self.translate_y
    }
    /// Returns the rotation angle in radians.
    pub fn angle(&self) -> f32 {
        self.angle
    }
    /// Returns the shear factor.
    pub fn shear(&self) -> f32 {
        self.shear
    }
}

// Convenience impl to support both self.into and (&self).into.
impl From<DecomposedMatrix2D> for Transform {
    fn from(val: DecomposedMatrix2D) -> Self {
        (&val).into()
    }
}

impl From<&DecomposedMatrix2D> for Transform {
    fn from(val: &DecomposedMatrix2D) -> Self {
        let cos_theta = f32::cos(val.angle);
        let sin_theta = f32::sin(val.angle);
        Transform {
            m11: val.scale_x * cos_theta,
            m12: val.scale_x * sin_theta,
            m13: 0.0,
            m14: 0.0,
            m21: val.scale_y * val.shear * cos_theta - sin_theta * val.scale_y,
            m22: val.scale_y * val.shear * sin_theta + val.scale_y * cos_theta,
            m23: 0.0,
            m24: 0.0,
            m31: 0.0,
            m32: 0.0,
            m33: 1.0,
            m34: 0.0,
            m41: val.translate_x,
            m42: val.translate_y,
            m43: 0.0,
            m44: 1.0,
        }
    }
}

impl From<Transform> for DecomposedMatrix2D {
    fn from(transform: Transform) -> Self {
        Self::from(&transform)
    }
}

impl From<&Transform> for DecomposedMatrix2D {
    fn from(transform: &Transform) -> Self {
        // In an affine matrix the upper-left 2x2 is equivalent to:
        //   scale_x * cos_theta
        let m11 = transform.m11;
        //   scale_x * sin_theta
        let m12 = transform.m12;
        //   scale_y * shear * cos_theta - scale_y * sin_theta
        let m21 = transform.m21;
        //   scale_y * shear * sin_theta + scale_y * cos_theta
        let m22 = transform.m22;

        // Extract the translation components.
        let translate_x = transform.m41;
        let translate_y = transform.m42;

        // Since sin_theta^2 + cos_theta^2 = 1, we can use a simple distance
        // formula to get the X scale factor.
        let scale_x = f32::hypot(m11, m12);

        // Calculate the angle of rotation by taking arctan of (m12 / m11) (the scale factor
        // cancels out), then compute the sin and cos values of the angle, as we'll need them
        // for the next steps.
        let angle = f32::atan2(m12, m11);
        let sin_theta = f32::sin(angle);
        let cos_theta = f32::cos(angle);

        // Extract the product of the scale factor along the Y axis and the shear value
        // (making further use of trig identities here).
        let shear_scale_y = m21 * cos_theta + m22 * sin_theta;

        // Compute the scale factor by itself, taking care of the special case where
        // sin_theta is 0.
        let scale_y = if f32::abs(sin_theta) < f32::EPSILON {
            // If sin_theta is 0, m22 is just scale_y * cos_theta.
            m22 / cos_theta
        } else {
            // Otherwise, subtract out the known terms from m21 and divide by
            // sin_theta to get scale_y.
            (shear_scale_y * cos_theta - m21) / sin_theta
        };

        // Finally, divide by scale_y to isolate shear.
        let shear = shear_scale_y / scale_y;

        DecomposedMatrix2D { scale_x, scale_y, translate_x, translate_y, angle, shear }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_from_decomposed_matrix_to_transform() {
        let decomposed = DecomposedMatrix2D::new(2.0, 3.0, 4.0, 5.0, 0.5, 0.1);
        let transform: Transform = decomposed.into();

        let cos_theta = 0.5f32.cos();
        let sin_theta = 0.5f32.sin();

        assert_eq!(transform.m11, 2.0 * cos_theta);
        assert_eq!(transform.m12, 2.0 * sin_theta);
        assert_eq!(transform.m21, 3.0 * 0.1 * cos_theta - sin_theta * 3.0);
        assert_eq!(transform.m22, 3.0 * 0.1 * sin_theta + 3.0 * cos_theta);
        assert_eq!(transform.m41, 4.0);
        assert_eq!(transform.m42, 5.0);
    }

    #[test]
    fn test_from_transform_to_decomposed_matrix() {
        let transform = Transform {
            m11: 1.0,
            m12: 2.0,
            m21: 3.0,
            m22: 4.0,
            m41: 5.0,
            m42: 6.0,
            ..Transform::identity()
        };
        let decomposed: DecomposedMatrix2D = transform.into();

        // These are not trivial to calculate by hand, so we'll just check that they are not NaN
        assert!(!decomposed.scale_x().is_nan());
        assert!(!decomposed.scale_y().is_nan());
        assert!(!decomposed.angle().is_nan());
        assert!(!decomposed.shear().is_nan());
        assert_eq!(decomposed.translate_x(), 5.0);
        assert_eq!(decomposed.translate_y(), 6.0);
    }

    #[test]
    fn test_decomposed_matrix_identity_and_new() {
        let identity = DecomposedMatrix2D::identity();
        assert_eq!(identity.scale_x(), 1.0);
        assert_eq!(identity.scale_y(), 1.0);
        assert_eq!(identity.translate_x(), 0.0);
        assert_eq!(identity.translate_y(), 0.0);
        assert_eq!(identity.angle(), 0.0);
        assert_eq!(identity.shear(), 0.0);

        let new = DecomposedMatrix2D::new(2.0, 3.0, 4.0, 5.0, 6.0, 7.0);
        assert_eq!(new.scale_x(), 2.0);
        assert_eq!(new.scale_y(), 3.0);
        assert_eq!(new.translate_x(), 4.0);
        assert_eq!(new.translate_y(), 5.0);
        assert_eq!(new.angle(), 6.0);
        assert_eq!(new.shear(), 7.0);
    }
}
