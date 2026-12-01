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

use crate::bounds::Rect;
use crate::path::PathElement;
use crate::style::Background;
use crate::transform::AffineTransform;

/// A single drawable path element in a vector graphic.
#[derive(Debug, Clone, PartialEq)]
pub struct VectorPathElement {
    /// Geometry path representing the filled region.
    pub path: Vec<PathElement>,
    /// Geometry path representing the stroked contour.
    pub stroke: Vec<PathElement>,
    /// Color or gradient used to fill the path.
    pub fill: Option<Background>,
    /// Color or gradient used to stroke the path.
    pub stroke_brush: Option<Background>,
    /// Width of the stroke in pixels.
    pub stroke_width: f32,
    /// 2D transform matrix.
    pub transform: AffineTransform,
    /// Opacity factor to apply when rendering this element.
    pub opacity: f32,
}

/// An entry in a vector graphic command stream.
#[derive(Debug, Clone, PartialEq)]
pub enum VectorElement {
    /// Draw a stroked and/or filled path geometry.
    Path(Box<VectorPathElement>),
    /// Begin an isolated rendering group layer with the given opacity and optional pre-computed bounds.
    PushGroup {
        /// Opacity to apply to the composited group layer.
        opacity: f32,
        /// Pre-computed tight bounding box for the group elements, if available.
        bounds: Option<Rect>,
    },
    /// End the current rendering group layer and composite it back onto the parent canvas.
    PopGroup,
}

/// A parsed vector graphic containing layout dimensions and drawable elements.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct VectorImage {
    /// Width of the SVG canvas/viewBox.
    pub width: f32,
    /// Height of the SVG canvas/viewBox.
    pub height: f32,
    /// List of vector elements to draw in order.
    pub elements: Vec<VectorElement>,
}
