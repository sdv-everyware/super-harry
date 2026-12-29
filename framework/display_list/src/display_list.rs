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

//! Provides display list data structures

use har_graphics_types::Color;
use har_graphics_types::StrokeCap;
use har_types::resources::ResourceToken;
use squoosh::drawable::bounds::Rect;
use squoosh::drawable::shape::VectorPath;
use squoosh::drawable::style::Style;
use squoosh::drawable::transform::Transform;
use std::sync::Arc;

/// Borrowed version of `StyledTextRun` for the display list, avoiding heap allocations.
#[derive(Debug, Clone, PartialEq)]
pub struct StyledTextRunRef<'a> {
    /// The text content of this run.
    pub text: std::borrow::Cow<'a, str>,
    /// The style applied to this run of text.
    pub style: squoosh::drawable::text::TextStyle,
}

/// Clip Regions which can be applied.
/// To apply a clip region, a PushClipRegion is added to the display list, followed by
/// affected elements and finally ended with PopClipRegion. If multiple regions are
/// applied, the clipped area will be the intersection of the regions.
#[derive(Clone, Debug)]
pub enum ClipRegion {
    /// A rectangular clipping region.
    Rect {
        /// The style associated with the clipping rectangle (may not be directly used for clipping but kept for consistency).
        style: Arc<Style>,
        /// The rectangle defining the clipping area.
        rect: Rect,
    },
    /// A rounded rectangular clipping region.
    RoundedRect {
        /// The rectangle defining the base of the rounded clipping area.
        rect: Rect,
        /// The radii for each corner [top-left, top-right, bottom-right, bottom-left].
        corner_radius: [f32; 4],
        /// Smoothing factor for the corners.
        corner_smoothing: f32,
        /// The style associated with the clipping region.
        style: Arc<Style>,
    },
    /// A path-based clipping region.
    Path {
        /// The vector path defining the clipping area.
        path: VectorPath,
        /// An optional stroke path (may not be directly used for clipping).
        stroke: VectorPath,
        /// The style associated with the clipping path.
        style: Arc<Style>,
    },
}

/// Mask layers are similar to clip regions, in that they are used to remove
/// portions of the underlying layers from the final presentation. However,
/// they are different in several ways:
/// - They apply to sibling layers above them (in the Figma layer stack), rather
///   than their children
/// - They can use alpha (opacity) to reveal subsequent layers semi-
///   transparently
/// - A subsequent sibling mask in the layer stack terminates the current mask
///   group (if any), and begins a new mask group
///
/// More information on Figma masks at:
///     https://help.figma.com/hc/en-us/articles/360040450253-Masks
///
/// Note that while Figma has three kinds of mask layers, design compose limits
/// these to alpha masks only (vector and luminance masks are not supported).
///
/// Alpha masking is implemented in Impeller using a double layered approach.
/// First, an offscreen buffer is created to draw the mask layer, then a second
/// offscreen buffer is created to draw the subsequent layers that are to be
/// masked by the mask layer.  When the inner layer is popped, it is blended
/// into the mask layer using the SourceIn blend mode, which will only draw the
/// blended masked layers where the mask has been drawn, respecting the alpha
/// values in the mask's surface.  The mask layer is then popped and rendered
/// onto the main surface normally.
#[derive(Clone, Debug)]
pub struct MaskLayer {
    /// Bounds of the layer (this will be the size of the offscreen surface that
    /// is created).
    pub rect: Rect,

    /// Whether to force SourceIn blend mode when popping this layer. This is
    /// used for layers under the mask so that the alpha blending works properly.
    pub is_masked: bool,
}

/// Standard matrix for all DisplayListEntry transformations.
pub type DisplayListXform = Transform;

/// Represents the appearance of a single item in the display list.
///
/// The display list is created by walking the view tree and creating an entry for each view.
/// This list has no hierarchy, instead using global coordinates and transforms.
#[derive(Clone, Debug)]
pub enum DisplayListAppearance<'a> {
    /// A simple rectangle.
    Rect {
        /// The geometry of the rectangle.
        rect: Rect,
        /// The style to apply to the rectangle.
        style: Arc<Style>,
    },
    /// A rectangle with rounded corners.
    RoundedRect {
        /// The geometry of the rectangle.
        rect: Rect,
        /// Radii for each corner [top-left, top-right, bottom-right, bottom-left].
        corner_radius: [f32; 4],
        /// Smoothing factor for the corners.
        corner_smoothing: f32,
        /// The style to apply to the rounded rectangle.
        style: Arc<Style>,
    },
    /// A block of simple text.
    Text {
        /// The bounding area for the text.
        area: Rect,
        /// The string content of the text.
        text: std::borrow::Cow<'a, str>,
        /// The style to apply to the text.
        style: Arc<Style>,
    },
    /// A block of text with multiple styles.
    StyledText {
        /// The bounding area for the text.
        area: Rect,
        /// A list of text runs, each with its own style.
        text: std::borrow::Cow<'a, [StyledTextRunRef<'a>]>,
        /// The base style to apply to the text block.
        style: Arc<Style>,
    },
    /// A vector path.
    Path {
        /// The elements defining the fill path.
        path: VectorPath,
        /// The elements defining the stroke path.
        stroke: VectorPath,
        /// The style to apply to the path.
        style: Arc<Style>,
    },
    /// A rectangle defined by vector paths (often used for complex borders or fills).
    VectorRect {
        /// The elements defining the fill path of the rectangle.
        path: VectorPath,
        /// The elements defining the stroke path of the rectangle.
        stroke: VectorPath,
        /// Radii for each corner [top-left, top-right, bottom-right, bottom-left].
        corner_radius: [f32; 4],
        /// The style to apply to the vector rectangle.
        style: Arc<Style>,
    },
    /// An arc or a segment of a circle/ellipse.
    Arc {
        /// The elements defining the fill path of the arc.
        path: VectorPath,
        /// The elements defining the stroke path of the arc.
        stroke: VectorPath,
        /// The style of the stroke cap (e.g., Butt, Round, Square).
        stroke_cap: StrokeCap,
        /// The starting angle of the arc in degrees.
        start_angle_degrees: f32,
        /// The sweep angle of the arc in degrees.
        sweep_angle_degrees: f32,
        /// The inner radius, used for creating annular arcs (rings).
        inner_radius: f32,
        /// The radius for rounded corners of the arc.
        corner_radius: f32,
        /// The style to apply to the arc.
        style: Arc<Style>,
    },
    /// Pushes a 3D transformation onto the transform stack.
    PushTransform3D {
        /// The transformation matrix to apply.
        transform: DisplayListXform,
        /// The nesting level of this transformation.
        level: i32,
    },
    /// Pops a 3D transformation from the transform stack.
    PopTransform3D {
        /// The nesting level of the transformation to pop.
        level: i32,
    },
    /// Pushes a clipping region onto the clip stack.
    PushClipRegion {
        /// The clipping region to apply.
        clip_region: ClipRegion,
        /// The nesting level of this clip region.
        level: i32,
    },
    /// Pops a clipping region from the clip stack.
    PopClipRegion {
        /// The nesting level of the clip region to pop.
        level: i32,
    },
    /// The start of a picture: the entries up to the matching `EndPicture` draw one subtree of
    /// the view tree in its own coordinates (its position is in the transform pushed before).
    /// A renderer may keep what it drew for a picture and draw that again in place of the
    /// entries while the `content_hash` of the `EndPicture` is the same. The entries are
    /// complete either way, so hit testing needs no renderer. Pictures nest.
    BeginPicture {
        /// The subtree: the unique id of its root view, stable from frame to frame.
        id: u32,
    },
    /// The end of the picture `id`.
    EndPicture {
        /// The picture that ends.
        id: u32,
        /// A hash of what the entries of the picture draw. It is on the end marker because
        /// the list is written in one walk of the tree: the hash is known when the subtree
        /// is done.
        content_hash: u64,
    },
    /// An embedded image.
    Image {
        /// An identifier for the image.
        name: ResourceToken,
        /// The width of the image in pixels.
        width: u32,
        /// The height of the image in pixels.
        height: u32,
        /// Whether the image should fill its bounds (aspect ratio might be ignored).
        fill: bool,
        /// The opacity of the image (0.0 to 1.0).
        opacity: f32,
    },
    /// Pushes a mask layer onto the mask stack.
    PushMaskLayer {
        /// The mask layer properties.
        mask_layer: MaskLayer,
        /// The nesting level of this mask layer.
        level: i32,
    },
    /// Pops a mask layer from the mask stack.
    PopMaskLayer {
        /// The nesting level of the mask layer to pop.
        level: i32,
    },
    /// Render an external image as a rectangle.
    /// Only the associated string tag of the image is required, as the image
    /// itself is rendered and delivered via application code.
    /// If the image has not yet been provided by application code when this
    /// display list item arrives, it's up to the renderer to decide what to do.
    /// Typically nothing will be drawn and a warning issued.
    ExternalImage {
        /// String tag describing an image.
        tag: std::borrow::Cow<'a, str>,
        /// The rectangle where the external image should be drawn.
        rect: Rect,
        /// The opacity of the external image (0.0 to 1.0).
        opacity: f32,
    },
    /// A 10px debug outline.
    DebugOutline {
        /// The bounding area for the outline.
        rect: Rect,
        /// The color of the outline.
        color: Color,
    },
}

/// Represents a single item in the display list.
#[derive(Debug, Clone)]
pub struct DisplayListEntry<'a> {
    /// Bounds for the entry as calculated by the layout engine (e.g., Design Compose).
    /// This field is primarily for informational or debugging purposes and might not be directly
    /// used for rendering by all backends.
    pub bounds: Rect,
    /// Contains the node's actual position on the display.
    pub absolute_bounds: Rect,
    /// Properties to render the entry.
    pub appearance: DisplayListAppearance<'a>,
    /// Display name of the entry, mainly used for debugging.
    pub name: Option<std::borrow::Cow<'a, str>>,
    /// If the node is expected to receive user inputs (mainly touches and clicks).
    pub interactive: bool,
}

/// Where the texts of a copied entry go, see `DisplayListEntry::copy_into`: the arena of
/// another frame, or memory of their own.
pub trait TextStore<'b> {
    /// What storing a text can fail with.
    type Error;
    /// Stores `text`.
    fn text(&mut self, text: &str) -> Result<std::borrow::Cow<'b, str>, Self::Error>;
    /// Stores the runs of a styled text.
    fn runs(
        &mut self,
        runs: &[StyledTextRunRef<'_>],
    ) -> Result<std::borrow::Cow<'b, [StyledTextRunRef<'b>]>, Self::Error>;
}

/// A `TextStore` whose texts own their memory: the copy outlives the arena of its frame.
pub struct OwnedTexts;

impl TextStore<'static> for OwnedTexts {
    type Error = std::convert::Infallible;

    fn text(&mut self, text: &str) -> Result<std::borrow::Cow<'static, str>, Self::Error> {
        Ok(std::borrow::Cow::Owned(text.to_string()))
    }

    fn runs(
        &mut self,
        runs: &[StyledTextRunRef<'_>],
    ) -> Result<std::borrow::Cow<'static, [StyledTextRunRef<'static>]>, Self::Error> {
        Ok(std::borrow::Cow::Owned(
            runs.iter()
                .map(|run| StyledTextRunRef {
                    text: std::borrow::Cow::Owned(run.text.to_string()),
                    style: run.style.clone(),
                })
                .collect(),
        ))
    }
}

impl DisplayListEntry<'_> {
    /// A copy of the entry whose texts are in `store`, with its absolute bounds moved by
    /// `shift`. A frame that draws a subtree as the frame before did copies the entries of
    /// that frame into its own arena this way, instead of making them again.
    pub fn copy_into<'b, S: TextStore<'b>>(
        &self,
        store: &mut S,
        shift: (f32, f32),
    ) -> Result<DisplayListEntry<'b>, S::Error> {
        use DisplayListAppearance as A;
        let appearance = match &self.appearance {
            A::Rect { rect, style } => A::Rect { rect: *rect, style: style.clone() },
            A::RoundedRect { rect, corner_radius, corner_smoothing, style } => A::RoundedRect {
                rect: *rect,
                corner_radius: *corner_radius,
                corner_smoothing: *corner_smoothing,
                style: style.clone(),
            },
            A::Text { area, text, style } => {
                A::Text { area: *area, text: store.text(text)?, style: style.clone() }
            }
            A::StyledText { area, text, style } => {
                A::StyledText { area: *area, text: store.runs(text)?, style: style.clone() }
            }
            A::Path { path, stroke, style } => {
                A::Path { path: path.clone(), stroke: stroke.clone(), style: style.clone() }
            }
            A::VectorRect { path, stroke, corner_radius, style } => A::VectorRect {
                path: path.clone(),
                stroke: stroke.clone(),
                corner_radius: *corner_radius,
                style: style.clone(),
            },
            A::Arc {
                path,
                stroke,
                stroke_cap,
                start_angle_degrees,
                sweep_angle_degrees,
                inner_radius,
                corner_radius,
                style,
            } => A::Arc {
                path: path.clone(),
                stroke: stroke.clone(),
                stroke_cap: *stroke_cap,
                start_angle_degrees: *start_angle_degrees,
                sweep_angle_degrees: *sweep_angle_degrees,
                inner_radius: *inner_radius,
                corner_radius: *corner_radius,
                style: style.clone(),
            },
            A::PushTransform3D { transform, level } => {
                A::PushTransform3D { transform: transform.clone(), level: *level }
            }
            A::PopTransform3D { level } => A::PopTransform3D { level: *level },
            A::PushClipRegion { clip_region, level } => {
                A::PushClipRegion { clip_region: clip_region.clone(), level: *level }
            }
            A::PopClipRegion { level } => A::PopClipRegion { level: *level },
            A::BeginPicture { id } => A::BeginPicture { id: *id },
            A::EndPicture { id, content_hash } => {
                A::EndPicture { id: *id, content_hash: *content_hash }
            }
            A::Image { name, width, height, fill, opacity } => A::Image {
                name: *name,
                width: *width,
                height: *height,
                fill: *fill,
                opacity: *opacity,
            },
            A::PushMaskLayer { mask_layer, level } => {
                A::PushMaskLayer { mask_layer: mask_layer.clone(), level: *level }
            }
            A::PopMaskLayer { level } => A::PopMaskLayer { level: *level },
            A::ExternalImage { tag, rect, opacity } => {
                A::ExternalImage { tag: store.text(tag)?, rect: *rect, opacity: *opacity }
            }
            A::DebugOutline { rect, color } => A::DebugOutline { rect: *rect, color: *color },
        };
        let mut absolute_bounds = self.absolute_bounds;
        absolute_bounds.x += shift.0;
        absolute_bounds.y += shift.1;
        Ok(DisplayListEntry {
            bounds: self.bounds,
            absolute_bounds,
            appearance,
            name: match &self.name {
                Some(name) => Some(store.text(name)?),
                None => None,
            },
            interactive: self.interactive,
        })
    }
}

/// A collection of `DisplayListEntry` items representing the visual structure of a view.
///
/// `DisplayList` serves as a container for drawing commands and visual elements that
/// make up the rendered output. It provides methods to construct and iterate over
/// these elements.
///
/// The entries are stored in a `rustutils::bump::VecRef` which is allocated in a
/// `Bump` arena. If the memory capacity is exceeded, an OOM flag is set.
#[derive(Debug)]
pub struct DisplayList<'bump> {
    entries: rustutils::bump::VecRef<'bump, DisplayListEntry<'bump>>,
    oom: bool,
}

impl<'bump> DisplayList<'bump> {
    /// Creates a new `DisplayList` with the given pre-allocated vector ref.
    pub fn new(entries: rustutils::bump::VecRef<'bump, DisplayListEntry<'bump>>) -> Self {
        Self { entries, oom: false }
    }

    /// Adds a new entry to the end of the display list.
    pub fn push(&mut self, entry: DisplayListEntry<'bump>) {
        if self.oom {
            return;
        }
        if self.entries.push(entry).is_err() {
            log::error!(
                "DisplayList exceeded bump allocator memory capacity ({})",
                self.entries.len()
            );
            self.oom = true;
        }
    }

    /// Returns `true` if the display list exceeded its capacity.
    pub fn has_oom(&self) -> bool {
        self.oom
    }

    /// Returns an iterator over the entries in the display list.
    pub fn iter(&self) -> std::slice::Iter<'_, DisplayListEntry<'bump>> {
        self.entries.iter()
    }

    /// Returns the number of entries in the display list.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if the display list contains no entries.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

impl<'a, 'bump> IntoIterator for &'a DisplayList<'bump> {
    type Item = &'a DisplayListEntry<'bump>;
    type IntoIter = std::slice::Iter<'a, DisplayListEntry<'bump>>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<'bump> std::ops::Deref for DisplayList<'bump> {
    type Target = [DisplayListEntry<'bump>];

    fn deref(&self) -> &Self::Target {
        &self.entries
    }
}
