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

use crate::transform::AffineTransform;
use crate::{Color, ColorStop};
use dc_bundle::background::background::Background_type;
use dc_bundle::background::background::ScaleMode as DcScaleMode;
use dc_bundle::background::Background as DcBackground;
use protobuf::{EnumOrUnknown, MessageField};

/// How to scale an Image Background to match the available space in the node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum ScaleMode {
    /// Scale mode is not specified.
    #[default]
    Unspecified = 0,
    /// Scale the image to fill the bounds, cropping if necessary to maintain aspect ratio.
    Fill = 1,
    /// Scale the image to fit within the bounds, maintaining aspect ratio (letterboxing may occur).
    Fit = 2,
    /// Tile the image to fill the bounds, without scaling.
    Tile = 3,
    /// Stretch the image to fill the bounds, potentially changing the aspect ratio.
    Stretch = 4,
}

/// Specifies the rendering method, particularly for images.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum RenderMethod {
    /// Default rendering method, typically uses anti-aliasing.
    #[default]
    Default = 0,
    /// Render with pixel-perfect alignment, often disabling anti-aliasing for a crisp look.
    PixelPerfect = 1,
}

/// Background to be drawn behind the node's content.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Background {
    /// No background.
    #[default]
    None,
    /// A solid color background.
    Solid {
        /// The color of the solid background.
        color: Color,
        /// The opacity of the solid background.
        opacity: f32,
    },
    /// A linear gradient background.
    LinearGradient {
        /// The x-coordinate of the gradient's start point.
        start_x: f32,
        /// The y-coordinate of the gradient's start point.
        start_y: f32,
        /// The x-coordinate of the gradient's end point.
        end_x: f32,
        /// The y-coordinate of the gradient's end point.
        end_y: f32,
        /// The color stops defining the gradient.
        color_stops: Vec<ColorStop>,
    },
    /// An angular (conic) gradient background.
    AngularGradient {
        /// The x-coordinate of the gradient's center point.
        center_x: f32,
        /// The y-coordinate of the gradient's center point.
        center_y: f32,
        /// The starting angle of the gradient in degrees.
        angle: f32,
        /// The scale factor of the gradient.
        scale: f32,
        /// The color stops defining the gradient.
        color_stops: Vec<ColorStop>,
    },
    /// A radial gradient background.
    RadialGradient {
        /// The x-coordinate of the gradient's center point.
        center_x: f32,
        /// The y-coordinate of the gradient's center point.
        center_y: f32,
        /// The angle of the gradient in degrees.
        angle: f32,
        /// The radius of the gradient along the x-axis.
        radius_x: f32,
        /// The radius of the gradient along the y-axis.
        radius_y: f32,
        /// The color stops defining the gradient.
        color_stops: Vec<ColorStop>,
    },
    /// An image background.
    Image {
        /// A key identifying the image resource.
        key: String,
        /// An optional affine transformation to apply to the image.
        transform: Option<AffineTransform>,
        /// How the image should be scaled to fit the node.
        scale_mode: ScaleMode,
        /// The opacity of the image.
        opacity: f32,
        /// An optional resource name for the image.
        res_name: Option<String>,
        /// The method used for rendering the image.
        render_method: RenderMethod,
    },
    /// A clear background (fully transparent).
    Clear,
}

impl From<&DcBackground> for Background {
    /// Converts a `dc_bundle::background::Background` into a `Background`.
    fn from(background: &DcBackground) -> Self {
        let Some(background_type) = &background.background_type else {
            panic!("Background entry not found!");
        };
        // TODO(b/521501258): In proto3, missing fields default to 0.0. Since opacity should default to
        // 1.0, we treat 0.0 as 1.0. The DC exporter plugin should set missing opacity to 1.0 explicitly
        // and keep the default as 0.0.
        let background_opacity = if background.opacity == 0.0 { 1.0 } else { background.opacity };

        match background_type {
            Background_type::None(_) => Background::None,
            Background_type::Solid(color) => {
                let color = Color::from(color);
                Background::Solid { color, opacity: background_opacity }
            }
            Background_type::LinearGradient(lg) => Background::LinearGradient {
                start_x: lg.start_x,
                start_y: lg.start_y,
                end_x: lg.end_x,
                end_y: lg.end_y,
                color_stops: lg
                    .color_stops
                    .iter()
                    .map(|cs| {
                        let mut stop: ColorStop = cs.into();
                        stop.opacity = background_opacity;
                        stop
                    })
                    .collect(),
            },
            Background_type::AngularGradient(ag) => Background::AngularGradient {
                center_x: ag.center_x,
                center_y: ag.center_y,
                angle: ag.angle,
                scale: ag.scale,
                color_stops: ag
                    .color_stops
                    .iter()
                    .map(|cs| {
                        let mut stop: ColorStop = cs.into();
                        stop.opacity = background_opacity;
                        stop
                    })
                    .collect(),
            },
            Background_type::RadialGradient(rg) => Background::RadialGradient {
                center_x: rg.center_x,
                center_y: rg.center_y,
                angle: rg.angle,
                radius_x: rg.radius_x,
                radius_y: rg.radius_y,
                color_stops: rg
                    .color_stops
                    .iter()
                    .map(|cs| {
                        let mut stop: ColorStop = cs.into();
                        stop.opacity = background_opacity;
                        stop
                    })
                    .collect(),
            },
            Background_type::Image(img) => Background::Image {
                key: img.key.clone(),
                transform: img.transform.clone().into_option().map(Into::into),
                scale_mode: img.scale_mode.enum_value_or_default().into(),
                opacity: img.opacity,
                res_name: img.res_name.clone(),
                render_method: RenderMethod::Default,
            },
            Background_type::Clear(_) => Background::Clear,
            other => panic!("Unexpected background type: {:?}", other),
        }
    }
}

impl From<&Background> for DcBackground {
    /// Converts a `Background` back into a `dc_bundle::background::Background`.
    fn from(val: &Background) -> Self {
        let opacity = match val {
            Background::Solid { opacity, .. } => *opacity,
            Background::Image { opacity, .. } => *opacity,
            _ => 1.0,
        };
        DcBackground {
            opacity,
            background_type: Some(match val {
                Background::None => Background_type::None(Default::default()),
                Background::Solid { color, opacity: _ } => Background_type::Solid(color.into()),
                Background::LinearGradient { start_x, start_y, end_x, end_y, color_stops } => {
                    Background_type::LinearGradient(
                        dc_bundle::background::background::LinearGradient {
                            start_x: *start_x,
                            end_x: *end_x,
                            start_y: *start_y,
                            end_y: *end_y,
                            color_stops: color_stops.iter().map(Into::into).collect(),
                            ..Default::default()
                        },
                    )
                }
                Background::AngularGradient { center_x, center_y, angle, scale, color_stops } => {
                    Background_type::AngularGradient(
                        dc_bundle::background::background::AngularGradient {
                            center_x: *center_x,
                            center_y: *center_y,
                            angle: *angle,
                            scale: *scale,
                            color_stops: color_stops.iter().map(Into::into).collect(),
                            ..Default::default()
                        },
                    )
                }
                Background::RadialGradient {
                    center_x,
                    center_y,
                    angle,
                    radius_x,
                    radius_y,
                    color_stops,
                } => Background_type::RadialGradient(
                    dc_bundle::background::background::RadialGradient {
                        center_x: *center_x,
                        center_y: *center_y,
                        angle: *angle,
                        radius_x: *radius_x,
                        radius_y: *radius_y,
                        color_stops: color_stops.iter().map(Into::into).collect(),
                        ..Default::default()
                    },
                ),
                Background::Image { key, transform, scale_mode, opacity, res_name, .. } => {
                    Background_type::Image(dc_bundle::background::background::Image {
                        key: key.clone(),
                        filters: Vec::new(),
                        transform: MessageField::from(
                            transform.as_ref().map(|t: &AffineTransform| t.into()),
                        ),
                        scale_mode: EnumOrUnknown::new((*scale_mode).into()),
                        opacity: *opacity,
                        res_name: res_name.clone(),
                        ..Default::default()
                    })
                }
                Background::Clear => Background_type::Clear(Default::default()),
            }),
            ..Default::default()
        }
    }
}

impl From<DcScaleMode> for ScaleMode {
    /// Converts a `dc_bundle::background::background::ScaleMode` into a `ScaleMode`.
    fn from(value: DcScaleMode) -> Self {
        match value {
            DcScaleMode::SCALE_MODE_UNSPECIFIED => ScaleMode::Unspecified,
            DcScaleMode::SCALE_MODE_FILL => ScaleMode::Fill,
            DcScaleMode::SCALE_MODE_FIT => ScaleMode::Fit,
            DcScaleMode::SCALE_MODE_TILE => ScaleMode::Tile,
            DcScaleMode::SCALE_MODE_STRETCH => ScaleMode::Stretch,
        }
    }
}

impl From<ScaleMode> for DcScaleMode {
    /// Converts a `ScaleMode` back into a `dc_bundle::background::background::ScaleMode`.
    fn from(val: ScaleMode) -> Self {
        match val {
            ScaleMode::Unspecified => DcScaleMode::SCALE_MODE_UNSPECIFIED,
            ScaleMode::Fill => DcScaleMode::SCALE_MODE_FILL,
            ScaleMode::Fit => DcScaleMode::SCALE_MODE_FIT,
            ScaleMode::Tile => DcScaleMode::SCALE_MODE_TILE,
            ScaleMode::Stretch => DcScaleMode::SCALE_MODE_STRETCH,
        }
    }
}
