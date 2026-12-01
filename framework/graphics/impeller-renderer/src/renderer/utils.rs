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

use squoosh::drawable::bounds::Rect;
use squoosh::drawable::transform::Transform;

use har_graphics_types::AffineTransform;

/// Convert a Squoosh Rect into an ImpellerRect.
pub fn squoosh_rect_2_impeller(rect: &Rect) -> impeller::ImpellerRect {
    impeller::ImpellerRect { x: rect.x, y: rect.y, width: rect.width, height: rect.height }
}

/// Convert an AffineTransform matrix into an ImpellerMatrix.
pub fn transform_2d_to_impeller(transform: &AffineTransform) -> impeller::ImpellerMatrix {
    impeller::ImpellerMatrix {
        m: [
            transform.m11, // a (m11)
            transform.m12, // b (m12)
            0.0,
            0.0,
            transform.m21, // c (m21)
            transform.m22, // d (m22)
            0.0,
            0.0,
            0.0,
            0.0,
            1.0,
            0.0,
            transform.m31, // e (dx)
            transform.m32, // f (dy)
            0.0,
            1.0,
        ],
    }
}

/// Convert a Squoosh 4x4 matrix into an ImpellerMatrix.
pub fn squoosh_transform_2_impeller_rowmatrix4(transform: &Transform) -> impeller::ImpellerMatrix {
    impeller::ImpellerMatrix {
        m: [
            transform.m11,
            transform.m12,
            transform.m13,
            transform.m14,
            transform.m21,
            transform.m22,
            transform.m23,
            transform.m24,
            transform.m31,
            transform.m32,
            transform.m33,
            transform.m34,
            transform.m41,
            transform.m42,
            transform.m43,
            transform.m44,
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rects() {
        let rect = squoosh_rect_2_impeller(&Rect::zero());
        assert!(rect.x == 0.0 && rect.y == 0.0 && rect.width == 0.0 && rect.height == 0.0);

        let rect = squoosh_rect_2_impeller(&Rect::new(100.0, 200.0, 300.0, 400.0));
        assert!(rect.x == 100.0 && rect.y == 200.0 && rect.width == 300.0 && rect.height == 400.0);
    }

    #[test]
    fn test_matricies() {
        let squoosh_mat = Transform::identity();
        let mat = squoosh_transform_2_impeller_rowmatrix4(&squoosh_mat);
        assert!(mat.m[0] == 1.0);
        assert!(mat.m[1] == 0.0);
        assert!(mat.m[2] == 0.0);
        assert!(mat.m[3] == 0.0);

        assert!(mat.m[4] == 0.0);
        assert!(mat.m[5] == 1.0);
        assert!(mat.m[6] == 0.0);
        assert!(mat.m[7] == 0.0);

        assert!(mat.m[8] == 0.0);
        assert!(mat.m[9] == 0.0);
        assert!(mat.m[10] == 1.0);
        assert!(mat.m[11] == 0.0);

        assert!(mat.m[12] == 0.0);
        assert!(mat.m[13] == 0.0);
        assert!(mat.m[14] == 0.0);
        assert!(mat.m[15] == 1.0);

        let xform = Transform {
            m11: 11.0,
            m12: 12.0,
            m13: 13.0,
            m14: 14.0,
            m21: 21.0,
            m22: 22.0,
            m23: 23.0,
            m24: 24.0,
            m31: 31.0,
            m32: 32.0,
            m33: 33.0,
            m34: 34.0,
            m41: 41.0,
            m42: 42.0,
            m43: 43.0,
            m44: 44.0,
        };
        let mat = squoosh_transform_2_impeller_rowmatrix4(&xform);
        assert!(mat.m[0] == 11.0);
        assert!(mat.m[1] == 12.0);
        assert!(mat.m[2] == 13.0);
        assert!(mat.m[3] == 14.0);

        assert!(mat.m[4] == 21.0);
        assert!(mat.m[5] == 22.0);
        assert!(mat.m[6] == 23.0);
        assert!(mat.m[7] == 24.0);

        assert!(mat.m[8] == 31.0);
        assert!(mat.m[9] == 32.0);
        assert!(mat.m[10] == 33.0);
        assert!(mat.m[11] == 34.0);

        assert!(mat.m[12] == 41.0);
        assert!(mat.m[13] == 42.0);
        assert!(mat.m[14] == 43.0);
        assert!(mat.m[15] == 44.0);
    }
}
