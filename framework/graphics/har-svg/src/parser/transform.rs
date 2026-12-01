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

use super::SvgError;

pub(crate) fn parse_kurbo_transform(transform_str: &str) -> Result<kurbo::Affine, SvgError> {
    let mut final_affine = kurbo::Affine::IDENTITY;
    for token in svgtypes::TransformListParser::from(transform_str) {
        let token = token.map_err(|e| SvgError::InvalidTransform(e.to_string()))?;
        let affine = match token {
            svgtypes::TransformListToken::Matrix { a, b, c, d, e, f } => {
                if ![a, b, c, d, e, f].iter().all(|&val| val.is_finite()) {
                    return Err(SvgError::InvalidTransform(
                        "Matrix coefficients must be finite".to_string(),
                    ));
                }
                kurbo::Affine::new([a, b, c, d, e, f])
            }
            svgtypes::TransformListToken::Translate { tx, ty } => {
                if !tx.is_finite() || !ty.is_finite() {
                    return Err(SvgError::InvalidTransform(
                        "Translate parameters must be finite".to_string(),
                    ));
                }
                kurbo::Affine::translate((tx, ty))
            }
            svgtypes::TransformListToken::Scale { sx, sy } => {
                if !sx.is_finite() || !sy.is_finite() {
                    return Err(SvgError::InvalidTransform(
                        "Scale parameters must be finite".to_string(),
                    ));
                }
                kurbo::Affine::scale_non_uniform(sx, sy)
            }
            svgtypes::TransformListToken::Rotate { angle } => {
                if !angle.is_finite() {
                    return Err(SvgError::InvalidTransform(
                        "Rotate angle must be finite".to_string(),
                    ));
                }
                let rad = angle.to_radians();
                kurbo::Affine::rotate(rad)
            }
            svgtypes::TransformListToken::SkewX { angle } => {
                if !angle.is_finite() {
                    return Err(SvgError::InvalidTransform(
                        "SkewX angle must be finite".to_string(),
                    ));
                }
                let norm_angle = angle.abs() % 360.0;
                if (norm_angle - 90.0).abs() < 1e-5 || (norm_angle - 270.0).abs() < 1e-5 {
                    return Err(SvgError::InvalidTransform(
                        "SkewX angle causes infinite tangent".to_string(),
                    ));
                }
                let tan = angle.to_radians().tan();
                if !tan.is_finite() {
                    return Err(SvgError::InvalidTransform(
                        "SkewX tangent is not finite".to_string(),
                    ));
                }
                kurbo::Affine::new([1.0, 0.0, tan, 1.0, 0.0, 0.0])
            }
            svgtypes::TransformListToken::SkewY { angle } => {
                if !angle.is_finite() {
                    return Err(SvgError::InvalidTransform(
                        "SkewY angle must be finite".to_string(),
                    ));
                }
                let norm_angle = angle.abs() % 360.0;
                if (norm_angle - 90.0).abs() < 1e-5 || (norm_angle - 270.0).abs() < 1e-5 {
                    return Err(SvgError::InvalidTransform(
                        "SkewY angle causes infinite tangent".to_string(),
                    ));
                }
                let tan = angle.to_radians().tan();
                if !tan.is_finite() {
                    return Err(SvgError::InvalidTransform(
                        "SkewY tangent is not finite".to_string(),
                    ));
                }
                kurbo::Affine::new([1.0, tan, 0.0, 1.0, 0.0, 0.0])
            }
        };
        final_affine *= affine;
    }
    for &c in &final_affine.as_coeffs() {
        if !c.is_finite() {
            return Err(SvgError::InvalidTransform(
                "Accumulated transform matrix is not finite".to_string(),
            ));
        }
    }
    Ok(final_affine)
}
