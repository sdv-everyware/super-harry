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

use crate::drawable::style::Background;
use crate::interpolator::color::ColorInterpolator;
use crate::interpolator::interpolate_vec;
use har_graphics_types::ColorStop;
use harry_animation::animated_value::NumberInterpolator;
use harry_animation::api::Interpolator;
use log::warn;

/// Interpolates between ColorStops.
#[derive(Clone, Debug, Default)]
pub struct ColorStopsInterpolator {
    f32_interpolator: NumberInterpolator<f32>,
    color_interpolator: ColorInterpolator,
}

impl Interpolator<ColorStop> for ColorStopsInterpolator {
    fn interpolate(&self, from: &ColorStop, to: &ColorStop, progress: f32) -> ColorStop {
        ColorStop {
            position: self.f32_interpolator.interpolate(&from.position, &to.position, progress),
            color: self.color_interpolator.interpolate(&from.color, &to.color, progress),
            opacity: self.f32_interpolator.interpolate(&from.opacity, &to.opacity, progress),
        }
    }
}

/// Interpolates Backgrounds
/// This is a naive implementation that will only work well if it was given the correct end states.
/// It assumes the from/to backgrounds have the same amount of layers with a a matching layer type at each index.
/// Whenever this assumption breaks, it will use the end state as the result of interpolations.
#[derive(Clone, Debug, Default)]
pub struct BackgroundInterpolator {
    f32_interpolator: NumberInterpolator<f32>,
    color_interpolator: ColorInterpolator,
    color_stops_interpolator: ColorStopsInterpolator,
}

impl BackgroundInterpolator {
    /// Interpolate a vec of ColorOrVars.
    fn interpolate_color_stops(
        &self,
        from: &[ColorStop],
        to: &[ColorStop],
        progress: f32,
    ) -> Vec<ColorStop> {
        interpolate_vec(&self.color_stops_interpolator, from, to, progress)
    }
}

impl Interpolator<Background> for BackgroundInterpolator {
    fn interpolate(&self, from: &Background, to: &Background, progress: f32) -> Background {
        match &to {
            Background::None => Background::None,

            Background::Solid { color, opacity: to_opacity } => {
                if let Background::Solid { color: from_color, opacity: from_opacity } = &from {
                    Background::Solid {
                        color: self.color_interpolator.interpolate(
                            &from_color.clone(),
                            &color.clone(),
                            progress,
                        ),
                        opacity: self.f32_interpolator.interpolate(
                            from_opacity,
                            to_opacity,
                            progress,
                        ),
                    }
                } else {
                    warn!("Unexpected background: {:?} -> to: {:?}", &from, &to);
                    to.clone()
                }
            }

            Background::LinearGradient { start_x, start_y, end_x, end_y, color_stops } => {
                // Interpolate from another gradient or return the target color immediately.
                if let Background::LinearGradient {
                    start_x: from_start_x,
                    start_y: from_start_y,
                    end_x: from_end_x,
                    end_y: from_end_y,
                    color_stops: from_color_stops,
                } = &from
                {
                    Background::LinearGradient {
                        start_x: self.f32_interpolator.interpolate(from_start_x, start_x, progress),
                        start_y: self.f32_interpolator.interpolate(from_start_y, start_y, progress),
                        end_x: self.f32_interpolator.interpolate(from_end_x, end_x, progress),
                        end_y: self.f32_interpolator.interpolate(from_end_y, end_y, progress),
                        color_stops: self.interpolate_color_stops(
                            from_color_stops,
                            color_stops,
                            progress,
                        ),
                    }
                } else {
                    warn!("Unexpected background: {:?} -> to: {:?}", &from, &to);
                    to.clone()
                }
            }

            Background::AngularGradient { center_x, center_y, angle, scale, color_stops } => {
                if let Background::AngularGradient {
                    center_x: from_center_x,
                    center_y: from_center_y,
                    angle: from_angle,
                    scale: from_scale,
                    color_stops: from_color_stops,
                } = &from
                {
                    Background::AngularGradient {
                        center_x: self.f32_interpolator.interpolate(
                            from_center_x,
                            center_x,
                            progress,
                        ),
                        center_y: self.f32_interpolator.interpolate(
                            from_center_y,
                            center_y,
                            progress,
                        ),
                        angle: self.f32_interpolator.interpolate(from_angle, angle, progress),
                        scale: self.f32_interpolator.interpolate(from_scale, scale, progress),
                        color_stops: self.interpolate_color_stops(
                            from_color_stops,
                            color_stops,
                            progress,
                        ),
                    }
                } else {
                    warn!("Unexpected background: {:?} -> to: {:?}", &from, &to);
                    to.clone()
                }
            }

            Background::RadialGradient {
                center_x,
                center_y,
                angle,
                radius_x,
                radius_y,
                color_stops,
            } => {
                if let Background::RadialGradient {
                    center_x: from_center_x,
                    center_y: from_center_y,
                    angle: from_angle,
                    radius_x: from_radius_x,
                    radius_y: from_radius_y,
                    color_stops: from_color_stops,
                } = &from
                {
                    Background::RadialGradient {
                        center_x: self.f32_interpolator.interpolate(
                            from_center_x,
                            center_x,
                            progress,
                        ),
                        center_y: self.f32_interpolator.interpolate(
                            from_center_y,
                            center_y,
                            progress,
                        ),
                        angle: self.f32_interpolator.interpolate(from_angle, angle, progress),
                        radius_x: self.f32_interpolator.interpolate(
                            from_radius_x,
                            radius_x,
                            progress,
                        ),
                        radius_y: self.f32_interpolator.interpolate(
                            from_radius_y,
                            radius_y,
                            progress,
                        ),
                        color_stops: self.interpolate_color_stops(
                            from_color_stops,
                            color_stops,
                            progress,
                        ),
                    }
                } else {
                    warn!("Unexpected background: {:?} -> to: {:?}", &from, &to);
                    to.clone()
                }
            }
            // TODO: It appears we don't support background layer transparency for images.
            Background::Image { key, transform, scale_mode, opacity, res_name, render_method } => {
                if let Background::Image { key: from_key, opacity: from_opacity, .. } = &from {
                    // We only allow interpolation between images with the same key.
                    // Only interpolating the opacity for now and using the target params for the rest.
                    if key == from_key {
                        Background::Image {
                            key: key.clone(),
                            transform: transform.clone(),
                            scale_mode: *scale_mode,
                            opacity: self.f32_interpolator.interpolate(
                                from_opacity,
                                opacity,
                                progress,
                            ),
                            res_name: res_name.clone(),
                            render_method: *render_method,
                        }
                    } else {
                        warn!("Image key mismatch: from:{:?}, to:{:?}", &from, &key);
                        to.clone()
                    }
                } else {
                    warn!("Unexpected background: {:?} -> to: {:?}", &from, &to);
                    to.clone()
                }
            }

            Background::Clear => {
                if *from == Background::Clear {
                    Background::Clear
                } else {
                    warn!("Unexpected background: {:?} -> to: {:?}", &from, &to);
                    to.clone()
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use har_graphics_types::Color;

    #[test]
    fn test_color_stops_interpolator() {
        let interpolator = ColorStopsInterpolator::default();
        let from = ColorStop {
            position: 0.0,
            color: Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 },
            opacity: 1.0,
        };
        let to = ColorStop {
            position: 1.0,
            color: Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
            opacity: 1.0,
        };
        let result = interpolator.interpolate(&from, &to, 0.5);
        assert_eq!(result.position, 0.5);
        assert_eq!(result.color.r, 0.5);
        assert_eq!(result.color.g, 0.5);
        assert_eq!(result.color.b, 0.5);
        assert_eq!(result.color.a, 0.5);
    }

    #[test]
    fn test_background_interpolator_linear_gradient() {
        let interpolator = BackgroundInterpolator::default();
        let from = Background::LinearGradient {
            start_x: 0.0,
            start_y: 0.0,
            end_x: 0.0,
            end_y: 0.0,
            color_stops: vec![ColorStop {
                position: 0.0,
                color: Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 },
                opacity: 1.0,
            }],
        };
        let to = Background::LinearGradient {
            start_x: 1.0,
            start_y: 1.0,
            end_x: 1.0,
            end_y: 1.0,
            color_stops: vec![ColorStop {
                position: 1.0,
                color: Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
                opacity: 1.0,
            }],
        };
        let result = interpolator.interpolate(&from, &to, 0.5);
        if let Background::LinearGradient { start_x, start_y, end_x, end_y, color_stops } = result {
            assert_eq!(start_x, 0.5);
            assert_eq!(start_y, 0.5);
            assert_eq!(end_x, 0.5);
            assert_eq!(end_y, 0.5);
            assert_eq!(color_stops[0].position, 0.5);
            assert_eq!(color_stops[0].color.r, 0.5);
        } else {
            panic!("Wrong background type");
        }
    }

    #[test]
    fn test_background_interpolator_radial_gradient() {
        let interpolator = BackgroundInterpolator::default();
        let from = Background::RadialGradient {
            center_x: 0.0,
            center_y: 0.0,
            angle: 0.0,
            radius_x: 0.0,
            radius_y: 0.0,
            color_stops: vec![ColorStop {
                position: 0.0,
                color: Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 },
                opacity: 1.0,
            }],
        };
        let to = Background::RadialGradient {
            center_x: 1.0,
            center_y: 1.0,
            angle: 1.0,
            radius_x: 1.0,
            radius_y: 1.0,
            color_stops: vec![ColorStop {
                position: 1.0,
                color: Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
                opacity: 1.0,
            }],
        };
        let result = interpolator.interpolate(&from, &to, 0.5);
        if let Background::RadialGradient {
            center_x,
            center_y,
            angle,
            radius_x,
            radius_y,
            color_stops,
        } = result
        {
            assert_eq!(center_x, 0.5);
            assert_eq!(center_y, 0.5);
            assert_eq!(angle, 0.5);
            assert_eq!(radius_x, 0.5);
            assert_eq!(radius_y, 0.5);
            assert_eq!(color_stops[0].position, 0.5);
            assert_eq!(color_stops[0].color.r, 0.5);
        } else {
            panic!("Wrong background type");
        }
    }

    #[test]
    fn test_background_interpolator_angular_gradient() {
        let interpolator = BackgroundInterpolator::default();
        let from = Background::AngularGradient {
            center_x: 0.0,
            center_y: 0.0,
            angle: 0.0,
            scale: 0.0,
            color_stops: vec![ColorStop {
                position: 0.0,
                color: Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 },
                opacity: 1.0,
            }],
        };
        let to = Background::AngularGradient {
            center_x: 1.0,
            center_y: 1.0,
            angle: 1.0,
            scale: 1.0,
            color_stops: vec![ColorStop {
                position: 1.0,
                color: Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
                opacity: 1.0,
            }],
        };
        let result = interpolator.interpolate(&from, &to, 0.5);
        if let Background::AngularGradient { center_x, center_y, angle, scale, color_stops } =
            result
        {
            assert_eq!(center_x, 0.5);
            assert_eq!(center_y, 0.5);
            assert_eq!(angle, 0.5);
            assert_eq!(scale, 0.5);
            assert_eq!(color_stops[0].position, 0.5);
            assert_eq!(color_stops[0].color.r, 0.5);
        } else {
            panic!("Wrong background type");
        }
    }

    #[test]
    fn test_background_interpolator_image() {
        use crate::drawable::style::{RenderMethod, ScaleMode};
        use crate::drawable::transform::AffineTransform;
        let interpolator = BackgroundInterpolator::default();
        let from = Background::Image {
            key: "image_key".to_string(),
            transform: Some(AffineTransform::identity()),
            scale_mode: ScaleMode::Fill,
            opacity: 0.0,
            res_name: None,
            render_method: RenderMethod::Default,
        };
        let to = Background::Image {
            key: "image_key".to_string(),
            transform: Some(AffineTransform::identity()),
            scale_mode: ScaleMode::Fill,
            opacity: 1.0,
            res_name: None,
            render_method: RenderMethod::Default,
        };
        let result = interpolator.interpolate(&from, &to, 0.5);
        if let Background::Image { opacity, .. } = result {
            assert_eq!(opacity, 0.5);
        } else {
            panic!("Wrong background type");
        }
    }

    #[test]
    fn test_background_interpolator_none() {
        let interpolator = BackgroundInterpolator::default();
        let from = Background::None;
        let to = Background::None;
        let result = interpolator.interpolate(&from, &to, 0.5);
        assert_eq!(result, Background::None);
    }

    #[test]
    fn test_background_interpolator_clear() {
        let interpolator = BackgroundInterpolator::default();
        let from = Background::Clear;
        let to = Background::Clear;
        let result = interpolator.interpolate(&from, &to, 0.5);
        assert_eq!(result, Background::Clear);
    }

    #[test]
    fn test_background_interpolator_mismatched_types() {
        let interpolator = BackgroundInterpolator::default();
        let from =
            Background::Solid { color: Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }, opacity: 1.0 };
        let to = Background::LinearGradient {
            start_x: 1.0,
            start_y: 1.0,
            end_x: 1.0,
            end_y: 1.0,
            color_stops: vec![],
        };
        let result = interpolator.interpolate(&from, &to, 0.5);
        assert_eq!(result, to);
    }

    #[test]
    fn test_background_interpolator_solid() {
        let interpolator = BackgroundInterpolator::default();
        let from =
            Background::Solid { color: Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }, opacity: 0.2 };
        let to =
            Background::Solid { color: Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, opacity: 0.8 };
        let result = interpolator.interpolate(&from, &to, 0.5);
        if let Background::Solid { color, opacity } = result {
            assert_eq!(color.r, 0.5);
            assert_eq!(color.g, 0.5);
            assert_eq!(color.b, 0.5);
            assert_eq!(color.a, 0.5);
            assert_eq!(opacity, 0.5);
        } else {
            panic!("Wrong background type");
        }
    }
}
