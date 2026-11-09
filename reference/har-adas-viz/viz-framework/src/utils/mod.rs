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

mod continuous_cubic_bezier;
pub use continuous_cubic_bezier::ContinuousCubicBezierControlPoints;

/// Compare two finite f32 values
/// This is not meant for situations dealing with NAN and INFINITY
#[inline]
pub fn f32_eq(a: &f32, b: &f32) -> bool {
    assert!(a.is_finite());
    assert!(b.is_finite());
    (a - b).abs() < f32::EPSILON
}

/// Compare two arrays of 4 finite f32 values for equality within f32::EPSILON
#[inline]
pub fn f32_v4_eq(a: &[f32; 4], b: &[f32; 4]) -> bool {
    f32_eq(&a[0], &b[0]) && f32_eq(&a[1], &b[1]) && f32_eq(&a[2], &b[2]) && f32_eq(&a[3], &b[3])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_v4(a: f32, b: f32, c: f32, d: f32) -> [f32; 4] {
        [a, b, c, d]
    }

    #[test]
    fn test_f32_eq() {
        assert!(f32_eq(&1.0, &1.0));
        assert!(f32_eq(&-1.0, &-1.0));
        assert!(f32_eq(&0.0, &0.0));
        assert!(!f32_eq(&1.0, &2.0));
        assert!(!f32_eq(&2.0, &1.0));
        assert!(!f32_eq(&1.0, &-1.0));
        assert!(f32_eq(&f32::MIN, &f32::MIN));
        assert!(f32_eq(&f32::MAX, &f32::MAX));
        assert!(!f32_eq(&f32::MAX, &f32::MIN));
        assert!(!f32_eq(&f32::MIN, &f32::MAX));
        assert!(!f32_eq(&0.0, &f32::MIN));
        assert!(!f32_eq(&f32::MIN, &0.0));
        assert!(!f32_eq(&0.0, &f32::MAX));
        assert!(!f32_eq(&f32::MAX, &0.0));
    }

    #[test]
    #[should_panic]
    fn test_f32_nan() {
        f32_eq(&f32::NAN, &f32::NAN);
    }

    #[test]
    #[should_panic]
    fn test_f32_inf() {
        f32_eq(&f32::INFINITY, &0.0);
    }

    #[test]
    #[should_panic]
    fn test_f32_neg_inf() {
        f32_eq(&f32::NEG_INFINITY, &0.0);
    }

    #[test]
    fn test_f32_v4_eq() {
        assert!(f32_v4_eq(&make_v4(0.0, 0.0, 0.0, 0.0), &make_v4(0.0, 0.0, 0.0, 0.0)));
        assert!(f32_v4_eq(&make_v4(1.0, 2.0, 3.0, 4.0), &make_v4(1.0, 2.0, 3.0, 4.0)));
        assert!(f32_v4_eq(&make_v4(-1.0, -2.0, -3.0, -4.0), &make_v4(-1.0, -2.0, -3.0, -4.0)));
        assert!(f32_v4_eq(
            &make_v4(f32::MIN, f32::MIN, f32::MIN, f32::MIN),
            &make_v4(f32::MIN, f32::MIN, f32::MIN, f32::MIN)
        ));
        assert!(f32_v4_eq(
            &make_v4(f32::MAX, f32::MAX, f32::MAX, f32::MAX),
            &make_v4(f32::MAX, f32::MAX, f32::MAX, f32::MAX)
        ));

        assert!(!f32_v4_eq(&make_v4(1.0, 0.0, 0.0, 0.0), &make_v4(0.0, 0.0, 0.0, 0.0)));
        assert!(!f32_v4_eq(&make_v4(1.0, -2.0, 3.0, 4.0), &make_v4(1.0, 2.0, 3.0, 4.0)));
        assert!(!f32_v4_eq(&make_v4(-1.0, -2.0, 3.0, -4.0), &make_v4(-1.0, -2.0, -3.0, -4.0)));
        assert!(!f32_v4_eq(
            &make_v4(f32::MIN, f32::MIN, f32::MIN, 0.0),
            &make_v4(f32::MIN, f32::MIN, f32::MIN, f32::MIN)
        ));
        assert!(!f32_v4_eq(
            &make_v4(f32::MAX, f32::MAX, f32::MAX, -1.0),
            &make_v4(f32::MAX, f32::MAX, f32::MAX, f32::MAX)
        ));
    }

    #[test]
    #[should_panic]
    fn test_f32_v4_nan() {
        f32_v4_eq(&make_v4(f32::NAN, 0.0, 0.0, 0.0), &make_v4(0.0, 0.0, 0.0, 0.0));
    }

    #[test]
    #[should_panic]
    fn test_f32_v4_inf() {
        f32_v4_eq(&make_v4(1.0, f32::INFINITY, 3.0, 4.0), &make_v4(1.0, 2.0, 3.0, 4.0));
    }
    #[test]
    #[should_panic]
    fn test_f32_v4_neg_inf() {
        f32_v4_eq(&make_v4(-1.0, -2.0, f32::NEG_INFINITY, -4.0), &make_v4(-1.0, -2.0, -3.0, -4.0));
    }
}
