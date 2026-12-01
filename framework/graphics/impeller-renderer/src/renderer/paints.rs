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

use std::f32::consts::PI;
use std::sync::Arc;

use crate::renderer::image;
use crate::renderer::resources::Resources;
use crate::renderer::shader_meta;
use crate::renderer::utils::squoosh_transform_2_impeller_rowmatrix4;
use har_graphics_types::Color;
use har_graphics_types::ColorStop;
use impeller::ColorSource;
use impeller::ImpellerBlendMode;
use impeller::ImpellerBlurStyle;
use impeller::ImpellerColor;
use impeller::ImpellerMatrix;
use impeller::ImpellerPoint;
use impeller::ImpellerRect;
use impeller::ImpellerTextureSampling;
use impeller::ImpellerTileMode;
use impeller::MaskFilter;
use impeller::Paint;
use impeller::Texture;
use squoosh::drawable::style::Background;
use squoosh::drawable::style::BlendMode;
use squoosh::drawable::style::BoxShadow;
use squoosh::drawable::style::RenderMethod;
use squoosh::drawable::style::ScaleMode;
use squoosh::drawable::style::Shader;
use squoosh::drawable::style::ShaderUniformValue;
use squoosh::drawable::style::Stroke;
use squoosh::drawable::style::StrokeAlign;
use squoosh::drawable::style::StrokeWeight;
use squoosh::drawable::text::TextShadow;
use squoosh::drawable::transform::AffineTransform;
use squoosh::drawable::transform::Transform;

fn prepare_gradient_stops(color_stops: &[ColorStop]) -> (Vec<ImpellerColor>, Vec<f32>) {
    if color_stops.is_empty() {
        return (vec![], vec![]);
    }
    if color_stops.len() == 1 {
        let (r, g, b, a) = color_stops[0].color.as_f32_tuple();
        let final_a = a * color_stops[0].opacity;
        let color: ImpellerColor = (r, g, b, final_a).into();
        return (vec![color, color], vec![0.0, 1.0]);
    }

    let mut out_colors = Vec::new();
    let mut out_stops = Vec::new();

    const STEPS_PER_SEGMENT: usize = 16;

    for i in 0..color_stops.len() - 1 {
        let cs1 = &color_stops[i];
        let cs2 = &color_stops[i + 1];

        let (r1, g1, b1, a1) = cs1.color.as_f32_tuple();
        let final_a1 = a1 * cs1.opacity;

        let (r2, g2, b2, a2) = cs2.color.as_f32_tuple();
        let final_a2 = a2 * cs2.opacity;

        let pos1 = cs1.position;
        let pos2 = cs2.position;

        // If stops are coincident (hard edge) or alpha is constant across the segment,
        // straight-space interpolation is identical to linear GPU interpolation,
        // so skip resampling.
        if (pos2 - pos1).abs() < 1e-6 || (final_a1 - final_a2).abs() < 1e-6 {
            out_colors.push((r1, g1, b1, final_a1).into());
            out_stops.push(pos1);
            if i == color_stops.len() - 2 {
                out_colors.push((r2, g2, b2, final_a2).into());
                out_stops.push(pos2);
            }
            continue;
        }

        let num_steps =
            if i == color_stops.len() - 2 { STEPS_PER_SEGMENT + 1 } else { STEPS_PER_SEGMENT };

        for step in 0..num_steps {
            let t = step as f32 / STEPS_PER_SEGMENT as f32;
            let pos = pos1 + t * (pos2 - pos1);

            let r = r1 + t * (r2 - r1);
            let g = g1 + t * (g2 - g1);
            let b = b1 + t * (b2 - b1);
            let a = final_a1 + t * (final_a2 - final_a1);

            out_colors.push((r, g, b, a).into());
            out_stops.push(pos);
        }
    }

    (out_colors, out_stops)
}

/// Create a paint that will be used to paint (typically fill) a background.
/// The paints returned by this method are also sometimes used to fill
/// "stroke" like fill areas.
/// This is one of the more complex and bug-prone areas of the impeller binding,
/// so please vet changes through testing.
pub fn to_bg_paint(
    bg: &Background,
    rect: &ImpellerRect,
    resources: &Resources,
    blend_mode: &BlendMode,
    opacity: f32,
) -> Option<Paint> {
    let mut paint = Paint::new();
    paint.set_draw_style(impeller::ImpellerDrawStyle::kImpellerDrawStyleFill);

    if let Some(blend_mode) = get_impeller_blend_mode(blend_mode) {
        paint.set_blend_mode(blend_mode);
    }

    match bg {
        Background::Solid { color, opacity: solid_opacity } => Some({
            // Color shouldn't be missing. Resolve to hot pink if it is.
            let mut color: ImpellerColor = color.as_f32_tuple().into();
            color.alpha *= opacity * solid_opacity;
            log::trace!(
                "Solid paint color r:{} g:{} b:{} a:{} (node opacity: {})",
                color.red,
                color.green,
                color.blue,
                color.alpha,
                opacity
            );
            paint.set_color(&color);
            paint
        }),
        Background::LinearGradient { start_x, start_y, end_x, end_y, color_stops } => {
            if color_stops.is_empty() {
                log::warn!(
                    "Linear gradient lacks color stop information. Is this due to an upstream \
                     file issue?"
                );
                // Provide no paint. Nothing should be rendered.
                None
            } else {
                Some({
                    let start_point = ImpellerPoint {
                        x: rect.x + rect.width * start_x,
                        y: rect.y + rect.height * start_y,
                    };
                    let end_point = ImpellerPoint {
                        x: rect.x + rect.width * end_x,
                        y: rect.y + rect.height * end_y,
                    };

                    let (colors, stops) = prepare_gradient_stops(color_stops);
                    let stop_count = colors.len() as u32;

                    let color_source = ColorSource::create_linear_gradient(
                        &start_point,
                        &end_point,
                        stop_count,
                        &colors,
                        &stops,
                        ImpellerTileMode::kImpellerTileModeClamp,
                        None,
                    );
                    paint.set_color_source(&color_source);
                    let alpha = ImpellerColor::from_rgba(1.0, 1.0, 1.0, opacity);
                    paint.set_color(&alpha);
                    paint
                })
            }
        }
        // angle is angle clockwise in radians from straight up.
        // Center_x, Center_y are [0, 1.0] coordinates within bounding rect
        // Radius (x, y) are [0, 1.0] portions of width, height, respectively.
        Background::RadialGradient {
            center_x,
            center_y,
            angle,
            radius_x,
            radius_y,
            color_stops,
        } => {
            if color_stops.is_empty() {
                log::warn!(
                    "Radial gradient lacks color stop information. Is this due to an upstream \
                     file issue?"
                );
                // Provide no paint. Nothing should be rendered.
                None
            } else {
                log::trace!(
                    "Radial gradient center_x: {} center_y: {} radius_x: {:?} radius_y: {:?} \
                     number steps: {}",
                    center_x,
                    center_y,
                    radius_x,
                    radius_y,
                    color_stops.len()
                );
                Some({
                    let (colors, stops) = prepare_gradient_stops(color_stops);
                    let stop_count = colors.len() as u32;

                    // NOTE: the radius of the radial gradient is calculated as if it's a point
                    // along an ellipse.
                    // The FRAC_1_SQRT_2 factors are due to taking the point at 45 degrees
                    // (cos(45) and sin(45) = sqrt(2)/2))
                    let point_along_ellipse_x = rect.width * std::f32::consts::FRAC_1_SQRT_2;
                    let point_along_ellipse_y = rect.height * std::f32::consts::FRAC_1_SQRT_2;

                    let scalar_radius = (point_along_ellipse_x * point_along_ellipse_x
                        + point_along_ellipse_y * point_along_ellipse_y)
                        .sqrt();

                    let center = ImpellerPoint { x: 0.0, y: 0.0 };
                    let scale = Transform::make_scale(*radius_x, *radius_y, 1.0);
                    let rotate = Transform::make_rotate_z(*angle);
                    let translate = Transform::make_translate(
                        rect.x + center_x * rect.width,
                        rect.y + center_y * rect.height,
                        0.0,
                    );
                    let transform = scale * rotate * translate;
                    let transform =
                        ImpellerMatrix::from_row_major_array(&transform.to_row_major_array());

                    let color_source = ColorSource::create_radial_gradient(
                        &center,
                        scalar_radius,
                        stop_count,
                        &colors,
                        &stops,
                        ImpellerTileMode::kImpellerTileModeClamp,
                        Some(&transform),
                    );
                    paint.set_color(&ImpellerColor::from_rgba(1.0, 1.0, 1.0, opacity));
                    paint.set_color_source(&color_source);
                    paint
                })
            }
        }
        Background::Image {
            key,
            transform,
            scale_mode,
            opacity: img_opacity,
            render_method,
            ..
        } => {
            let Some(image) = resources.get_image(key) else {
                log::error!("Failed to find texture with associated key '{}'.", key);
                // Use Hot pink as placeholder for missing texture to make sure it is visible.
                paint.set_color(&Color::HOT_PINK.as_f32_tuple().into());
                return Some(paint);
            };
            let opacity = opacity * img_opacity;
            Some({
                let texture = image.texture;
                let w = image.width as f32;
                let h = image.height as f32;

                let image_aspect = w / h;
                let rect_aspect = rect.width / rect.height;

                // Fetch the specified 2D image transform (if any) and take it into
                // account as we calculate the overall transform for stretching, filling, etc.
                // For some reason, we need to transpose the 2D rotation component (e.g.:
                // rotate the "other way") to get things to look right :-/
                let mut img_transform = match &transform {
                    Some(transform) => Transform::from_row_arrays([
                        [transform.m11, transform.m21, 0.0, 0.0],
                        [transform.m12, transform.m22, 0.0, 0.0],
                        [0.0, 0.0, 1.0, 0.0],
                        [transform.m31, transform.m32, 0.0, 1.0],
                    ]),
                    None => Transform::identity(),
                };

                // Calculate the transform needed to properly fit the image in the rect
                // according to scale mode.
                let (scale_transform, x_tile_mode, y_tile_mode) = match scale_mode {
                    // Fill: Image covers the entire rect. This means that parts of the image
                    // may not be shown if the image and rect aspect don't match.
                    ScaleMode::Fill => {
                        let (scale, offset_x, offset_y) = if image_aspect > rect_aspect {
                            // The image has a "wider" aspect than the target rect. As we want
                            // to cover the rect entirely ("fill") we scale the image height
                            // to match the target rect height.
                            let scale = rect.height / h;
                            let x_offset = (w * scale - rect.width) / -2.0;
                            let y_offset = 0.0;
                            (scale, x_offset, y_offset)
                        } else {
                            let scale = rect.width / w;
                            let y_offset = (h * scale - rect.height) / -2.0;
                            let x_offset = 0.0;
                            (scale, x_offset, y_offset)
                        };
                        if let Some(transform) = &transform {
                            log::trace!("Fill provided transform: {:?}", transform);
                        } else {
                            log::trace!("Fill: no provided transform.");
                        };
                        let x_tile_mode = ImpellerTileMode::kImpellerTileModeClamp;
                        let y_tile_mode = ImpellerTileMode::kImpellerTileModeClamp;
                        let transform = Transform::from_row_arrays([
                            [scale, 0.0, 0.0, 0.0],
                            [0.0, scale, 0.0, 0.0],
                            [0.0, 0.0, 1.0, 0.0],
                            [offset_x, offset_y, 0.0, 1.0],
                        ]);
                        log::trace!("Fill calculated transform: {:?}", transform);
                        (transform, x_tile_mode, y_tile_mode)
                    }
                    // Fit: make sure the entire image is visible within the target shape, even
                    // if this leaves some parts of the shape uncovered.
                    ScaleMode::Fit => {
                        let (scale, offset_x, offset_y) = if image_aspect > rect_aspect {
                            // The image has a "wider" aspect than the target rect.
                            // As we want to see ALL of the image ("fit") we will scale the
                            // image width to fit match the target rect width.
                            let scale = rect.width / w;
                            let y_offset = (h * scale - rect.height) / -2.0;
                            (scale, 0.0, y_offset)
                        } else {
                            let scale = rect.height / h;
                            let x_offset = (w * scale - rect.width) / -2.0;
                            (scale, x_offset, 0.0)
                        };

                        let x_tile_mode = ImpellerTileMode::kImpellerTileModeClamp;
                        let y_tile_mode = ImpellerTileMode::kImpellerTileModeClamp;
                        let transform = Transform::from_row_arrays([
                            [scale, 0.0, 0.0, 0.0],
                            [0.0, scale, 0.0, 0.0],
                            [0.0, 0.0, 1.0, 0.0],
                            [offset_x, offset_y, 0.0, 1.0],
                        ]);
                        (transform, x_tile_mode, y_tile_mode)
                    }
                    // Stretch: Distort the image to fit the target
                    // rect if necessary.
                    ScaleMode::Stretch => {
                        // Stretch mode may use the specified affine transform (3x2 2D
                        // transform matrix) to carry image cropping information.
                        let transform = if let Some(transform) = &transform {
                            transform.clone()
                        } else {
                            AffineTransform::identity()
                        };

                        // Decompose the upper 2x2 part of the image transform into scale and
                        // rotation.
                        let sx = f32::hypot(transform.m11, transform.m21);
                        let sy = f32::hypot(transform.m12, transform.m22);
                        let theta = f32::atan2(transform.m21, transform.m11);

                        // Adjust the image size by the scale factors.
                        let w = w / sx;
                        let h = h / sy;

                        // Recalculate the transform, taking the scaled image size and
                        // boundaries into account.
                        let scale_x = rect.width / w;
                        let offset_x = transform.m31 * rect.width;
                        let scale_y = rect.height / h;
                        let offset_y = transform.m32 * rect.height;
                        let sin_theta = f32::sin(theta);
                        let cos_theta = f32::cos(theta);
                        let transform = Transform::from_row_arrays([
                            [scale_x * cos_theta, scale_x * -sin_theta, 0.0, 0.0],
                            [scale_y * sin_theta, scale_y * cos_theta, 0.0, 0.0],
                            [0.0, 0.0, 1.0, 0.0],
                            [offset_x, offset_y, 0.0, 1.0],
                        ]);

                        let x_tile_mode = ImpellerTileMode::kImpellerTileModeClamp;
                        let y_tile_mode = ImpellerTileMode::kImpellerTileModeClamp;

                        // Since we're already taking the original image transform into effect,
                        // we need to reset it to identity, so we don't end up applying it
                        // twice below.
                        img_transform = Transform::identity();
                        (transform, x_tile_mode, y_tile_mode)
                    }
                    // Tile: Present the image at its original scale,
                    // but allow tiling if it's smaller than the target rect.
                    ScaleMode::Tile => {
                        let x_tile_mode = ImpellerTileMode::kImpellerTileModeRepeat;
                        let y_tile_mode = ImpellerTileMode::kImpellerTileModeRepeat;

                        // No additional scale transform needed for tiling.
                        (Transform::identity(), x_tile_mode, y_tile_mode)
                    }
                    ScaleMode::Unspecified => (
                        Transform::identity(),
                        ImpellerTileMode::kImpellerTileModeClamp,
                        ImpellerTileMode::kImpellerTileModeClamp,
                    ),
                };

                // Combine the fitting transform with the 2D image transform and convert to
                // an ImpellerMatrix.
                let transform =
                    squoosh_transform_2_impeller_rowmatrix4(&(scale_transform * img_transform));

                let sampling = match render_method {
                    RenderMethod::PixelPerfect => {
                        ImpellerTextureSampling::kImpellerTextureSamplingNearestNeighbor
                    }
                    _ => ImpellerTextureSampling::kImpellerTextureSamplingLinear,
                };

                paint.set_color_source(&impeller::ColorSource::create_image(
                    &texture,
                    x_tile_mode,
                    y_tile_mode,
                    sampling,
                    Some(&transform),
                ));

                paint.set_color(&ImpellerColor::from_rgba(1.0, 1.0, 1.0, opacity));

                paint
            })
        }
        Background::AngularGradient { center_x, center_y, angle, scale, color_stops } => {
            // Impeller implements what Figma calls an "angular" gradient as a "sweep" gradient).
            if color_stops.is_empty() {
                log::warn!(
                    "Angular gradient lacks color stop information. Is this due to an upstream \
                     file issue?"
                );
                // Provide no paint. Nothing should be rendered.
                None
            } else {
                Some({
                    let (colors, stops) = prepare_gradient_stops(color_stops);
                    let stop_count = colors.len() as u32;

                    let center = impeller::ImpellerPoint { x: 0.0, y: 0.0 };

                    // Scale is specified as an x/y aspect ratio.
                    let scale = Transform::make_scale(*scale, 1.0, 1.0);

                    // Need to adjust the angle by 90 degrees to match Figma.
                    let rotate = Transform::make_rotate_z(angle - PI / 2.0);

                    // Need to apply the center here after the rest of the transform, otherwise
                    // the center itself gets translated.
                    let translate = Transform::make_translate(
                        center_x * rect.width,
                        center_y * rect.height,
                        0.0,
                    );
                    let transform = scale * rotate * translate;
                    let transform =
                        ImpellerMatrix::from_row_major_array(&transform.to_row_major_array());

                    let color_source = ColorSource::create_sweep_gradient(
                        &center, // The center is part of the transform.
                        0.0,
                        360.0,
                        stop_count,
                        &colors,
                        &stops,
                        impeller::ImpellerTileMode::kImpellerTileModeClamp,
                        Some(&transform),
                    );
                    paint.set_color_source(&color_source);
                    let color = impeller::ImpellerColor::from_rgba(1.0, 1.0, 1.0, opacity);
                    paint.set_color(&color);
                    paint
                })
            }
        }
        Background::Clear => None,
        Background::None => None,
    }
}

/// Create a paint that will be used to draw a stroke (as opposed to a fill).
pub fn to_stroke_paint(
    stroke: &Stroke,
    bg: &Background,
    rect: &impeller::ImpellerRect,
    resources: &Resources,
    blend_mode: &BlendMode,
    opacity: f32,
) -> Option<Paint> {
    let mut paint = to_bg_paint(bg, rect, resources, blend_mode, opacity);

    // For stroke inside and outside, do a double thickness stroke,
    // and clip out the remainder when drawing.
    let stroke_scale = stroke_scale_from_align(stroke.stroke_align);
    if let Some(paint) = &mut paint {
        let stroke_width = match &stroke.stroke_weight {
            StrokeWeight::Uniform(w) => w * stroke_scale,

            // Individual stroke widths cannot be drawn by Impeller. These
            // must be drawn as fills by the calling code.
            StrokeWeight::Individual { .. } => 0.0,
        };
        paint.set_stroke_width(stroke_width);

        log::trace!("stroke width: {}", stroke_width);

        // This is a stroke, so the style should be stroke.
        // NOTE: Due some idiosyncrasies of figma paths, client code
        // elsewhere may alter this to a Fill.
        paint.set_draw_style(impeller::ImpellerDrawStyle::kImpellerDrawStyleStroke);
    }

    paint
}

/// Translate BlendMode from DC to Impeller.
fn get_impeller_blend_mode(mode: &BlendMode) -> Option<ImpellerBlendMode> {
    match mode {
        BlendMode::PassThrough | BlendMode::Unspecified => None,
        BlendMode::Normal => Some(ImpellerBlendMode::kImpellerBlendModeSourceOver),
        BlendMode::Darken => Some(ImpellerBlendMode::kImpellerBlendModeDarken),
        BlendMode::Multiply => Some(ImpellerBlendMode::kImpellerBlendModeMultiply),
        BlendMode::ColorBurn => Some(ImpellerBlendMode::kImpellerBlendModeColorBurn),
        BlendMode::Lighten => Some(ImpellerBlendMode::kImpellerBlendModeLighten),
        BlendMode::Screen => Some(ImpellerBlendMode::kImpellerBlendModeScreen),
        BlendMode::LinearDodge => Some(ImpellerBlendMode::kImpellerBlendModePlus),
        BlendMode::ColorDodge => Some(ImpellerBlendMode::kImpellerBlendModeColorDodge),
        BlendMode::Overlay => Some(ImpellerBlendMode::kImpellerBlendModeOverlay),
        BlendMode::SoftLight => Some(ImpellerBlendMode::kImpellerBlendModeSoftLight),
        BlendMode::HardLight => Some(ImpellerBlendMode::kImpellerBlendModeHardLight),
        BlendMode::Difference => Some(ImpellerBlendMode::kImpellerBlendModeDifference),
        BlendMode::Exclusion => Some(ImpellerBlendMode::kImpellerBlendModeExclusion),
        BlendMode::Hue => Some(ImpellerBlendMode::kImpellerBlendModeHue),
        BlendMode::Saturation => Some(ImpellerBlendMode::kImpellerBlendModeSaturation),
        BlendMode::Color => Some(ImpellerBlendMode::kImpellerBlendModeColor),
        BlendMode::Luminosity => Some(ImpellerBlendMode::kImpellerBlendModeLuminosity),

        // LinearBurn is not supported by Impeller, so we use ColorBurn to approximate.
        BlendMode::LinearBurn => Some(ImpellerBlendMode::kImpellerBlendModeColorBurn),
    }
}

/// Determines whether to scale the stroke weight based on the stroke alignment.
///
/// For stroke inside and outside, we do a double thickness stroke, and clip out the remainder when
/// drawing.
fn stroke_scale_from_align(align: StrokeAlign) -> f32 {
    match align {
        StrokeAlign::Inside | StrokeAlign::Outside => 2.0,
        StrokeAlign::Center | StrokeAlign::Unspecified => 1.0,
    }
}

/// Creates a Paint for the given BoxShadow.
pub fn to_box_shadow_paint(shadow: &BoxShadow, opacity: f32) -> Option<Paint> {
    // Make sure there's a shadow present.
    match shadow {
        BoxShadow::Outset(shadow) | BoxShadow::Inset(shadow) => {
            // Make sure the shadow has a valid color.
            let mut paint = Paint::new();
            if shadow.blur_radius > 0.0 {
                let blur = MaskFilter::create_blur(
                    ImpellerBlurStyle::kImpellerBlurStyleNormal,
                    shadow.blur_radius / 3.0,
                );
                paint.set_mask_filter(&blur);
            }
            let mut color: ImpellerColor = shadow.color.as_f32_tuple().into();
            color.alpha *= opacity;
            paint.set_color(&color);
            Some(paint)
        }
    }
}

/// Creates a Paint for the given TextShadow.
pub fn to_text_shadow_paint(shadow: &TextShadow, opacity: f32) -> Option<Paint> {
    // Make sure the shadow has a valid color.
    let mut paint = Paint::new();
    if shadow.blur_radius > 0.0 {
        let blur = MaskFilter::create_blur(
            ImpellerBlurStyle::kImpellerBlurStyleNormal,
            shadow.blur_radius / 2.0,
        );
        paint.set_mask_filter(&blur);
    }
    let mut color: ImpellerColor = shadow.color.as_f32_tuple().into();
    color.alpha *= opacity;
    paint.set_color(&color);
    Some(paint)
}

/// Creates a `Paint` object configured to render with a custom shader.
///
/// This function sets up a `Paint` with a fragment program loaded from the `Resources`
/// manager. It packs uniform data provided in the `Shader` struct into a byte buffer
/// and sets up texture samplers for the shader to use.
///
/// # Arguments
///
/// * `shader`: The `Shader` struct containing the key of the shader to use, fallback color,
///   and a list of uniforms.
/// * `context`: The Impeller `Context` used for creating GPU resources.
/// * `resources`: The `Resources` manager instance where shaders and images are stored.
///
/// # Returns
///
/// Returns a `Paint` object configured for the specified shader. If the shader is not
/// found, it returns a paint with the fallback color.
#[allow(dead_code)]
pub fn to_shader_paint(
    shader: &Shader,
    context: &impeller::Context,
    resources: &Resources,
) -> Paint {
    let mut paint = Paint::new();
    if let Some(shader_asset) = resources.get_shader(&shader.key) {
        let mut uniform_data = shader_meta::UniformData::new(shader_asset.metadata.clone());
        let mut samplers: Vec<Arc<impeller::Texture>> = Vec::new();
        for uniform in &shader.uniforms {
            let value = match &uniform.value {
                ShaderUniformValue::Float(v) => shader_meta::UniformValue::Float(*v),
                ShaderUniformValue::FloatVec(v) => {
                    // This is a bit of a hack, we should probably support vectors of arbitrary size
                    match v.len() {
                        2 => shader_meta::UniformValue::Vec2([v[0], v[1]]),
                        3 => shader_meta::UniformValue::Vec3([v[0], v[1], v[2]]),
                        4 => shader_meta::UniformValue::Vec4([v[0], v[1], v[2], v[3]]),
                        _ => {
                            log::warn!("Unsupported uniform vector size: {}", v.len());
                            continue;
                        }
                    }
                }
                ShaderUniformValue::FloatColor(c) => {
                    shader_meta::UniformValue::Vec4([c.r, c.g, c.b, c.a])
                }
                ShaderUniformValue::Image(image_data) => {
                    let texture = match image_data {
                        squoosh::drawable::style::ShaderUniformImage::Ref { key } => {
                            if let Some(image) = resources.get_image(key) {
                                Some(image.texture.clone())
                            } else {
                                log::warn!("Failed to find image with key: {}", key);
                                None
                            }
                        }
                        squoosh::drawable::style::ShaderUniformImage::Bytes(bytes) => {
                            match image::load_image(bytes) {
                                Ok(image) => {
                                    let (width, height) = image.dimensions();
                                    image::create_texture(context, width, height, &image.into_raw())
                                        .map(Arc::new)
                                }
                                Err(e) => {
                                    log::warn!("Failed to load image from bytes: {:?}", e);
                                    None
                                }
                            }
                        }
                        squoosh::drawable::style::ShaderUniformImage::Resource(id) => {
                            log::warn!("Resource ID based images are not yet supported: {}", id);
                            None
                        }
                    };
                    if let Some(texture) = texture {
                        samplers.push(texture.clone());
                        shader_meta::UniformValue::Sampler(texture)
                    } else {
                        continue;
                    }
                }
            };
            uniform_data.set(&uniform.name, value);
        }
        let packed_data = uniform_data.pack();
        let textures: Vec<Texture> = samplers.iter().map(|t| t.as_ref().to_owned()).collect();
        // SAFETY: The `create_fragment_program` function is unsafe because it requires valid
        // shader, texture, and uniform data. We ensure this by using a loaded `shader_asset`,
        // textures from the `Resources` manager, and `packed_data` that is generated based
        // on the shader's metadata.
        let color_source = unsafe {
            impeller::ColorSource::create_fragment_program(
                context,
                &shader_asset.program,
                &textures,
                &packed_data,
            )
        };
        paint.set_color_source(&color_source);
    } else {
        log::warn!("Failed to find shader with key: {}", shader.key);
        let color = shader.fallback.as_f32_tuple().into();
        paint.set_color(&color);
    }

    paint
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::resources::Resources;
    use har_graphics_types::Color;
    use impeller::{ImpellerBlendMode, ImpellerRect};
    use squoosh::drawable::style::{Background, BlendMode, BoxShadow, ShadowStyle, StrokeAlign};

    #[test]
    fn test_stroke_scale_from_align() {
        assert_eq!(stroke_scale_from_align(StrokeAlign::Inside), 2.0);
        assert_eq!(stroke_scale_from_align(StrokeAlign::Outside), 2.0);
        assert_eq!(stroke_scale_from_align(StrokeAlign::Center), 1.0);
        assert_eq!(stroke_scale_from_align(StrokeAlign::Unspecified), 1.0);
    }

    #[test]
    fn test_get_impeller_blend_mode_exhaustive() {
        let cases = vec![
            (BlendMode::PassThrough, None),
            (BlendMode::Normal, Some(ImpellerBlendMode::kImpellerBlendModeSourceOver)),
            (BlendMode::Darken, Some(ImpellerBlendMode::kImpellerBlendModeDarken)),
            (BlendMode::Multiply, Some(ImpellerBlendMode::kImpellerBlendModeMultiply)),
            (BlendMode::ColorBurn, Some(ImpellerBlendMode::kImpellerBlendModeColorBurn)),
            (BlendMode::Lighten, Some(ImpellerBlendMode::kImpellerBlendModeLighten)),
            (BlendMode::Screen, Some(ImpellerBlendMode::kImpellerBlendModeScreen)),
            (BlendMode::LinearDodge, Some(ImpellerBlendMode::kImpellerBlendModePlus)),
            (BlendMode::ColorDodge, Some(ImpellerBlendMode::kImpellerBlendModeColorDodge)),
            (BlendMode::Overlay, Some(ImpellerBlendMode::kImpellerBlendModeOverlay)),
            (BlendMode::SoftLight, Some(ImpellerBlendMode::kImpellerBlendModeSoftLight)),
            (BlendMode::HardLight, Some(ImpellerBlendMode::kImpellerBlendModeHardLight)),
            (BlendMode::Difference, Some(ImpellerBlendMode::kImpellerBlendModeDifference)),
            (BlendMode::Exclusion, Some(ImpellerBlendMode::kImpellerBlendModeExclusion)),
            (BlendMode::Hue, Some(ImpellerBlendMode::kImpellerBlendModeHue)),
            (BlendMode::Saturation, Some(ImpellerBlendMode::kImpellerBlendModeSaturation)),
            (BlendMode::Color, Some(ImpellerBlendMode::kImpellerBlendModeColor)),
            (BlendMode::Luminosity, Some(ImpellerBlendMode::kImpellerBlendModeLuminosity)),
            (BlendMode::LinearBurn, Some(ImpellerBlendMode::kImpellerBlendModeColorBurn)),
            (BlendMode::Unspecified, None),
        ];

        for (mode, expected) in cases {
            assert_eq!(get_impeller_blend_mode(&mode), expected, "Failed on {:?}", mode);
        }
    }

    #[test]
    fn test_to_box_shadow_paint() {
        let shadow_outset = BoxShadow::Outset(ShadowStyle {
            color: Color { r: 1.0, g: 0.0, b: 0.0, a: 0.5 },
            offset_x: 5.0,
            offset_y: 5.0,
            blur_radius: 3.0,
            spread_radius: 0.0,
        });
        assert!(to_box_shadow_paint(&shadow_outset, 1.0).is_some());

        let shadow_inset = BoxShadow::Inset(ShadowStyle {
            color: Color { r: 0.0, g: 0.0, b: 1.0, a: 1.0 },
            offset_x: 0.0,
            offset_y: 0.0,
            blur_radius: 0.0,
            spread_radius: 0.0,
        });
        assert!(to_box_shadow_paint(&shadow_inset, 0.5).is_some());
    }

    #[test]
    fn test_to_text_shadow_paint() {
        use squoosh::drawable::text::TextShadow;
        let shadow = TextShadow {
            color: Color { r: 1.0, g: 1.0, b: 0.0, a: 1.0 },
            offset_x: 2.0,
            offset_y: 2.0,
            blur_radius: 4.0,
        };
        assert!(to_text_shadow_paint(&shadow, 1.0).is_some());
    }

    #[test]
    fn test_to_bg_paint_solid() {
        let bg =
            Background::Solid { color: Color { r: 0.0, g: 1.0, b: 0.0, a: 1.0 }, opacity: 1.0 };
        let rect = ImpellerRect { x: 0.0, y: 0.0, width: 100.0, height: 100.0 };
        let resources = Resources::new();
        let blend_mode = BlendMode::Normal;

        let paint = to_bg_paint(&bg, &rect, &resources, &blend_mode, 1.0);
        assert!(paint.is_some());
    }

    #[test]
    fn test_to_bg_paint_clear() {
        let bg = Background::Clear;
        let rect = ImpellerRect { x: 0.0, y: 0.0, width: 100.0, height: 100.0 };
        let resources = Resources::new();
        let blend_mode = BlendMode::Normal;

        let paint = to_bg_paint(&bg, &rect, &resources, &blend_mode, 1.0);
        assert!(paint.is_none());
    }

    #[test]
    fn test_to_bg_paint_none() {
        let bg = Background::None;
        let rect = ImpellerRect { x: 0.0, y: 0.0, width: 100.0, height: 100.0 };
        let resources = Resources::new();
        let blend_mode = BlendMode::Normal;

        let paint = to_bg_paint(&bg, &rect, &resources, &blend_mode, 1.0);
        assert!(paint.is_none());
    }

    #[test]
    fn test_to_bg_paint_radial_gradient_circular() {
        let bg = Background::RadialGradient {
            center_x: 0.5,
            center_y: 0.5,
            angle: 0.0,
            radius_x: 0.5,
            radius_y: 0.5,
            color_stops: vec![
                ColorStop {
                    position: 0.0,
                    color: Color { r: 1.0, g: 0.0, b: 0.0, a: 1.0 },
                    opacity: 1.0,
                },
                ColorStop {
                    position: 1.0,
                    color: Color { r: 0.0, g: 1.0, b: 0.0, a: 1.0 },
                    opacity: 1.0,
                },
            ],
        };
        let rect = ImpellerRect { x: 0.0, y: 0.0, width: 100.0, height: 100.0 };
        let resources = Resources::new();
        let blend_mode = BlendMode::Normal;

        let paint = to_bg_paint(&bg, &rect, &resources, &blend_mode, 1.0);
        assert!(paint.is_some());
    }

    #[test]
    fn test_to_bg_paint_radial_gradient_elliptical_radii() {
        let bg = Background::RadialGradient {
            center_x: 0.5,
            center_y: 0.5,
            angle: 0.0,
            radius_x: 0.5,
            radius_y: 0.25,
            color_stops: vec![
                ColorStop {
                    position: 0.0,
                    color: Color { r: 1.0, g: 0.0, b: 0.0, a: 1.0 },
                    opacity: 1.0,
                },
                ColorStop {
                    position: 1.0,
                    color: Color { r: 0.0, g: 0.0, b: 1.0, a: 1.0 },
                    opacity: 1.0,
                },
            ],
        };
        let rect = ImpellerRect { x: 0.0, y: 0.0, width: 100.0, height: 100.0 };
        let resources = Resources::new();
        let blend_mode = BlendMode::Normal;

        let paint = to_bg_paint(&bg, &rect, &resources, &blend_mode, 1.0);
        assert!(paint.is_some());
    }

    #[test]
    fn test_to_bg_paint_radial_gradient_elliptical_non_square() {
        let bg = Background::RadialGradient {
            center_x: 0.5,
            center_y: 0.5,
            angle: 0.0,
            radius_x: 0.5,
            radius_y: 0.5,
            color_stops: vec![
                ColorStop {
                    position: 0.0,
                    color: Color { r: 1.0, g: 0.0, b: 0.0, a: 1.0 },
                    opacity: 1.0,
                },
                ColorStop {
                    position: 1.0,
                    color: Color { r: 0.0, g: 0.0, b: 1.0, a: 1.0 },
                    opacity: 1.0,
                },
            ],
        };
        // Non-square rect (200x100) causes rx_pixels (100) != ry_pixels (50),
        // triggering elliptical transform
        let rect = ImpellerRect { x: 0.0, y: 0.0, width: 200.0, height: 100.0 };
        let resources = Resources::new();
        let blend_mode = BlendMode::Normal;

        let paint = to_bg_paint(&bg, &rect, &resources, &blend_mode, 1.0);
        assert!(paint.is_some());
    }

    #[test]
    fn test_to_bg_paint_radial_gradient_rotated() {
        let bg = Background::RadialGradient {
            center_x: 0.5,
            center_y: 0.5,
            angle: std::f32::consts::FRAC_PI_4,
            radius_x: 0.5,
            radius_y: 0.25,
            color_stops: vec![
                ColorStop {
                    position: 0.0,
                    color: Color { r: 1.0, g: 0.0, b: 0.0, a: 1.0 },
                    opacity: 1.0,
                },
                ColorStop {
                    position: 1.0,
                    color: Color { r: 0.0, g: 0.0, b: 1.0, a: 1.0 },
                    opacity: 1.0,
                },
            ],
        };
        let rect = ImpellerRect { x: 0.0, y: 0.0, width: 100.0, height: 100.0 };
        let resources = Resources::new();
        let blend_mode = BlendMode::Normal;

        let paint = to_bg_paint(&bg, &rect, &resources, &blend_mode, 1.0);
        assert!(paint.is_some());
    }
}
