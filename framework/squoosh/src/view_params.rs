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

use crate::drawable::bounds::Rect;
use crate::drawable::bounds::Size;
use crate::drawable::drawable::Drawable;
use crate::drawable::shape::Shape;
use crate::drawable::style::Background;
use crate::drawable::style::Stroke;
use crate::drawable::style::Style;
use crate::transform::DecomposedMatrix2D;

/// Defines all parameters on a View that can be animated.
/// This is similar to customizations, but contains more parameters than we can customize.
#[derive(Clone, Debug)]
pub struct SquooshViewParams {
    /// The bounding rectangle of the view.
    pub bounds: Option<Rect>,
    /// The size of the view.
    pub view_size: Option<Size>,
    /// The decomposed 2D transformation matrix applied to the view.
    pub transform: Option<DecomposedMatrix2D>,
    /// The opacity of the view, ranging from 0.0 (transparent) to 1.0 (opaque).
    pub opacity: Option<f32>,
    /// A list of background layers for the view.
    pub backgrounds: Option<Vec<Background>>,
    /// The stroke (border) style of the view.
    pub stroke: Option<Stroke>,
    // Only filled for container types. Consider moving this to an enum variant based on the view type.
    /// The shape of the container, if applicable.
    pub container_shape: Option<Shape>,
}

impl SquooshViewParams {
    /// Creates a new SquooshViewParams.
    ///
    /// * `bounds` - The bounds of the view.
    /// * `view_size` - The size of the view.
    /// * `transform` - The view's transform relative to its parent.
    /// * `opacity` - The opacity of the view.
    /// * `backgrounds` - The backgrounds of the view.
    /// * `stroke` - The stroke used to draw the view's foreground.
    /// * `container_shape` - The shape of the view.
    pub fn new(
        bounds: Option<Rect>,
        view_size: Option<Size>,
        transform: Option<DecomposedMatrix2D>,
        opacity: Option<f32>,
        backgrounds: Option<Vec<Background>>,
        stroke: Option<Stroke>,
        container_shape: Option<Shape>,
    ) -> Self {
        Self { bounds, view_size, transform, opacity, backgrounds, stroke, container_shape }
    }

    /// The parameters of a view of a new tree, before the layout and the first animation pass:
    /// no bounds yet (the layout gives them), opacity 0 (the first pass animates or sets it),
    /// the rest from `style` and `drawable`.
    pub fn initial(style: &Style, drawable: &Drawable) -> Self {
        Self::new(
            None,
            Some(style.node_size),
            style.transform.as_ref().map(Into::into),
            Some(0.0),
            Some(style.background.clone()),
            Some(style.stroke.clone()),
            if let Drawable::Shape { shape, .. } = drawable { Some(shape.clone()) } else { None },
        )
    }

    /// Creates a SquooshViewParams with no parameters set.
    pub fn empty() -> Self {
        Self {
            bounds: None,
            view_size: None,
            transform: None,
            opacity: None,
            backgrounds: None,
            stroke: None,
            container_shape: None,
        }
    }

    /// Returns a reference to the bounds of the view, if set.
    pub fn bounds(&self) -> Option<&Rect> {
        self.bounds.as_ref()
    }

    /// Returns a reference to the opacity of the view, if set.
    pub fn opacity(&self) -> Option<&f32> {
        self.opacity.as_ref()
    }

    /// Returns a reference to the backgrounds of the view, if set.
    pub fn backgrounds(&self) -> Option<&Vec<Background>> {
        self.backgrounds.as_ref()
    }

    /// Returns a reference to the stroke of the view, if set.
    pub fn stroke(&self) -> Option<&Stroke> {
        self.stroke.as_ref()
    }

    /// Returns a reference to the container shape of the view, if set.
    pub fn container_shape(&self) -> Option<&Shape> {
        self.container_shape.as_ref()
    }

    /// Returns a reference to the size of the view, if set.
    pub fn view_size(&self) -> Option<&Size> {
        self.view_size.as_ref()
    }

    /// Returns a reference to the transform of the view, if set.
    pub fn transform(&self) -> Option<&DecomposedMatrix2D> {
        self.transform.as_ref()
    }
}
