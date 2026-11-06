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

use har_types::resources::ResourceToken;
use har_types::Color;
use squoosh::drawable::bounds::Rect;
use squoosh::drawable::shape::StrokeCap;
use squoosh::drawable::shape::VectorPath;
use squoosh::drawable::style::Style;
use squoosh::drawable::text::StyledTextRun;
use squoosh::drawable::transform::Transform;
use std::sync::{Arc, Mutex};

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
pub enum DisplayListAppearance {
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
        text: String,
        /// The style to apply to the text.
        style: Arc<Style>,
    },
    /// A block of text with multiple styles.
    StyledText {
        /// The bounding area for the text.
        area: Rect,
        /// A list of text runs, each with its own style.
        text: Vec<StyledTextRun>,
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
    /// `content_hash` covers those entries, so a renderer that drew the same picture before
    /// draws it again from what it kept and skips the entries (`content_hash()`). Pictures
    /// nest. This is the layer tree of Flutter in a flat list: a picture layer per subtree,
    /// re-recorded only when its content changed (inspired by Flutter's layer tree and raster
    /// cache; the entries are still complete, so hit-testing needs no renderer).
    BeginPicture {
        /// The subtree: the unique id of its root view, stable from frame to frame.
        id: u32,
        /// `content_hash()` of the entries inside.
        content_hash: u64,
    },
    /// The end of the picture `id`.
    EndPicture {
        /// The picture that ends.
        id: u32,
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
        tag: String,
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
pub struct DisplayListEntry {
    /// Bounds for the entry as calculated by the layout engine (e.g., Design Compose).
    /// This field is primarily for informational or debugging purposes and might not be directly
    /// used for rendering by all backends.
    pub bounds: Rect,
    /// Contains the node's actual position on the display.
    pub absolute_bounds: Rect,
    /// Properties to render the entry.
    pub appearance: DisplayListAppearance,
    /// Display name of the entry, mainly used for debugging.
    pub name: Option<String>,
    /// If the node is expected to receive user inputs (mainly touches and clicks).
    pub interactive: bool,
}

/// A collection of `DisplayListEntry` items representing the visual structure of a view.
///
/// `DisplayList` serves as a container for drawing commands and visual elements that
/// make up the rendered output. It provides methods to construct and iterate over
/// these elements.
#[derive(Debug, Clone, Default)]
pub struct DisplayList {
    entries: Vec<DisplayListEntry>,
}

/// A hash of what `entries` draw: their appearance and layout bounds, not their names or
/// absolute positions, so a subtree that moved as a whole keeps its hash. Streams the Debug
/// form into the hasher, no allocation, but slow (tens of microseconds an entry): for tests
/// and checks, not for a frame (harry hashes the views a picture is made from).
pub fn content_hash(entries: &[DisplayListEntry]) -> u64 {
    use std::fmt::Write;
    use std::hash::Hasher;
    struct HashWriter(std::collections::hash_map::DefaultHasher);
    impl Write for HashWriter {
        fn write_str(&mut self, s: &str) -> std::fmt::Result {
            self.0.write(s.as_bytes());
            Ok(())
        }
    }
    let mut writer = HashWriter(std::collections::hash_map::DefaultHasher::new());
    for entry in entries {
        // the bounds are relative to the parent (the layout), the appearance holds the rest
        let _ = write!(writer, "{:?}{:?}", entry.bounds, entry.appearance);
    }
    writer.0.finish()
}

/// Buffers of dropped display lists, for the next ones: a frame's list is a few hundred
/// entries, big enough for the allocator to map and unmap it every frame otherwise (seen in
/// profiles as madvise and page zeroing on both the frame and the render thread).
static POOL: Mutex<Vec<Vec<DisplayListEntry>>> = Mutex::new(Vec::new());
const POOLED: usize = 8;

impl Drop for DisplayList {
    fn drop(&mut self) {
        let mut entries = std::mem::take(&mut self.entries);
        if entries.capacity() == 0 {
            return;
        }
        entries.clear();
        if let Ok(mut pool) = POOL.lock() {
            if pool.len() < POOLED {
                pool.push(entries);
            }
        }
    }
}

impl DisplayList {
    /// Creates a new, empty `DisplayList`, with the buffer of a dropped one when there is any.
    pub fn new() -> Self {
        let entries = POOL.lock().ok().and_then(|mut pool| pool.pop()).unwrap_or_default();
        Self { entries }
    }

    /// The entries as a slice.
    pub fn entries(&self) -> &[DisplayListEntry] {
        &self.entries
    }

    /// Moves the entries of `other` to the end of this list.
    pub fn append(&mut self, other: &mut DisplayList) {
        self.entries.append(&mut other.entries);
    }

    /// The entry at `index`, to change (a BeginPicture gets its hash when its subtree is done).
    pub fn entry_mut(&mut self, index: usize) -> Option<&mut DisplayListEntry> {
        self.entries.get_mut(index)
    }

    /// Adds a new entry to the end of the display list.
    pub fn push(&mut self, entry: DisplayListEntry) {
        self.entries.push(entry);
    }

    /// Returns an iterator over the entries in the display list.
    pub fn iter(&self) -> std::slice::Iter<'_, DisplayListEntry> {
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

impl From<Vec<DisplayListEntry>> for DisplayList {
    fn from(entries: Vec<DisplayListEntry>) -> Self {
        Self { entries }
    }
}

impl IntoIterator for DisplayList {
    type Item = DisplayListEntry;
    type IntoIter = std::vec::IntoIter<Self::Item>;

    fn into_iter(mut self) -> Self::IntoIter {
        // taken, not moved: the list has a Drop (its buffer goes back to the pool)
        std::mem::take(&mut self.entries).into_iter()
    }
}

impl<'a> IntoIterator for &'a DisplayList {
    type Item = &'a DisplayListEntry;
    type IntoIter = std::slice::Iter<'a, DisplayListEntry>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl std::ops::Deref for DisplayList {
    type Target = [DisplayListEntry];

    fn deref(&self) -> &Self::Target {
        &self.entries
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_hash_ignores_names_and_absolute_position() {
        let entry = |x: f32, name: &str, w: f32| DisplayListEntry {
            bounds: Rect { x: 0.0, y: 0.0, width: w, height: 10.0 },
            absolute_bounds: Rect { x, y: 0.0, width: w, height: 10.0 },
            appearance: DisplayListAppearance::Rect {
                rect: Rect { x: 0.0, y: 0.0, width: w, height: 10.0 },
                style: Arc::new(Style::default()),
            },
            name: Some(name.to_string()),
            interactive: false,
        };
        let a = content_hash(&[entry(0.0, "a", 10.0)]);
        assert_eq!(a, content_hash(&[entry(500.0, "b", 10.0)]), "moved and renamed: the same");
        assert_ne!(a, content_hash(&[entry(0.0, "a", 11.0)]), "another size: different");
        assert_ne!(a, content_hash(&[entry(0.0, "a", 10.0), entry(0.0, "a", 10.0)]), "two entries");
    }
}
