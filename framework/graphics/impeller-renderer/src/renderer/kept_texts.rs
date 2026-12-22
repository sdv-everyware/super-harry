/*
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

//! Texts as an earlier frame laid them out.
//!
//! A text entry is the most expensive entry of a display list: its paragraph is built from
//! the fonts, shaped and broken into lines. A picture that changes is drawn entry by entry
//! in every frame of the change, and its texts with it, although most of them are the same
//! text in the same style: a label that fades has another opacity in every frame and nothing
//! else.
//!
//! So a text is laid out once, at full opacity and at the origin, into a display list of its
//! own, and drawn from that list where the entry is and with the opacity the entry has. It
//! is laid out again when its runs, its style apart from the opacity, or the size of its area
//! change. A text that no frame has drawn for `KEPT_FOR_FRAMES` frames is given up.
//!
//! A text with a shadow or a stroke is several paragraphs one over the other. An opacity for
//! the list as a whole would blend them as one layer, where the entry asks for each of them
//! to have it. Such a text is drawn as before, and not kept.
//!
//! Impeller draws a list of text with an opacity through a layer: a render pass of its own
//! for each text, in each frame. A text whose opacity is changing is therefore drawn from a
//! raster, a texture made from its list once, which takes one textured rect. Only while it
//! changes: a raster has the pixels of one place on the screen, and what stays is drawn
//! from the glyphs. So a picture with such a raster in it is not to be kept
//! (`rasters_drawn`).

use crate::renderer::resources::Resources;
use crate::renderer::text::render_styled_text;
use display_list::StyledTextRunRef;
use impeller::{
    DisplayList, DisplayListBuilder, ImpellerColor, ImpellerRect, ImpellerTextureSampling, Paint,
    Texture, TypographyContext,
};
use squoosh::drawable::style::Style;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// For how many frames a text is kept that no frame draws.
const KEPT_FOR_FRAMES: u64 = 300;

/// A text drawn into a texture, at full opacity.
pub struct TextRaster {
    pub texture: Texture,
    /// The size of the texture in pixels.
    pub size: (u32, u32),
    /// The scale from the text's coordinates to the screen's it was made for.
    pub scale: (f32, f32),
}

/// What makes and places the rasters of texts: the renderer, which has the GL context.
pub trait TextRasters {
    /// The scale that a text of the entry being drawn has on the screen. None when no raster
    /// can stand for it there (it is rotated, or rasters are off).
    fn scale(&self) -> Option<(f32, f32)>;
    /// A raster of `list`, a text at the origin in an area of `size`. None when it gets none.
    fn make(&self, list: &DisplayList, size: (f32, f32)) -> Option<TextRaster>;
    /// Where `raster` is drawn for the text in the area `rect`, in the entry's coordinates.
    fn place(&self, raster: &TextRaster, rect: &ImpellerRect) -> ImpellerRect;
}

/// The opacities a text was drawn with in a frame and in the one before. One text may be
/// drawn several times in a frame: two labels that say the same, each with its own opacity.
#[derive(Default)]
struct Opacities {
    frame: u64,
    now: Vec<f32>,
    before: Vec<f32>,
}

impl Opacities {
    /// Notes that `frame` draws the text with `opacity`. Whether that opacity is changing:
    /// the frame before drew the text too, but never with this one.
    fn changing(&mut self, frame: u64, opacity: f32) -> bool {
        if self.frame != frame {
            self.before = std::mem::take(&mut self.now);
            if self.frame + 1 != frame {
                self.before.clear();
            }
            self.frame = frame;
        }
        self.now.push(opacity);
        !self.before.is_empty() && !self.before.contains(&opacity)
    }
}

/// One text as it was laid out.
struct KeptText {
    runs: Vec<StyledTextRunRef<'static>>,
    /// The style the text was laid out with: the entry's, at full opacity.
    style: Style,
    /// The style of the entry that drew the text last. An entry that comes with the same one
    /// again needs no comparison of two styles.
    seen: Arc<Style>,
    /// The size of the entry's area.
    size: (f32, f32),
    /// The text at the origin, at full opacity.
    list: DisplayList,
    /// The frame that drew the text last.
    used: u64,
    opacities: Opacities,
    /// The text as a texture, once its opacity changed.
    raster: Option<TextRaster>,
    /// The frame that drew the raster last.
    raster_used: u64,
}

/// The texts the last frames drew.
#[derive(Default)]
pub struct KeptTexts {
    /// By `key`: the texts of the runs and the size of the area.
    texts: HashMap<u64, Vec<KeptText>>,
    frame: u64,
    /// How many texts were laid out, of all frames.
    laid_out: u64,
    /// How often a raster was drawn in place of a text, of all frames.
    rasters_drawn: u64,
    /// The frame that asked for a raster last. One a frame: a dozen labels that begin to fade
    /// together would cost a frame of their own.
    raster_asked: u64,
}

/// Whether a text in `style` can be drawn from a kept list with an opacity, see the module.
fn can_be_kept(style: &Style) -> bool {
    style.text_shadow.is_none() && style.stroke.strokes.is_empty()
}

fn key(runs: &[StyledTextRunRef<'_>], size: (f32, f32)) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for run in runs {
        run.text.hash(&mut hasher);
    }
    (size.0.to_bits(), size.1.to_bits()).hash(&mut hasher);
    hasher.finish()
}

/// `style` at full opacity.
fn opaque(style: &Style) -> Style {
    Style { opacity: 1.0, ..style.clone() }
}

impl KeptTexts {
    /// Starts a frame: what no frame drew for long is given up.
    pub fn begin_frame(&mut self) {
        self.frame += 1;
        let frame = self.frame;
        self.texts.retain(|_, texts| {
            texts.retain(|text| text.used + KEPT_FOR_FRAMES >= frame);
            for text in texts.iter_mut() {
                if text.raster_used + KEPT_FOR_FRAMES < frame {
                    text.raster = None;
                }
            }
            !texts.is_empty()
        });
    }

    /// Gives up every text: the fonts or the resources they were laid out with are others.
    pub fn clear(&mut self) {
        self.texts.clear();
    }

    /// How many texts were laid out so far.
    pub fn laid_out(&self) -> u64 {
        self.laid_out
    }

    /// How often a text was drawn from its raster so far. What was recorded while this grew
    /// has the pixels of one place in it.
    pub fn rasters_drawn(&self) -> u64 {
        self.rasters_drawn
    }

    /// Draws the text `runs` in `style` into the area `rect`, as `render_styled_text` does.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        dlb: &mut DisplayListBuilder,
        tc: &TypographyContext,
        runs: &[StyledTextRunRef<'_>],
        style: &Arc<Style>,
        resources: &Resources,
        rect: &ImpellerRect,
        rasters: &dyn TextRasters,
    ) {
        if style.opacity <= 0.0 {
            return;
        }
        if !can_be_kept(style) {
            self.laid_out += 1;
            render_styled_text(dlb, tc, runs, style, resources, rect);
            return;
        }
        let size = (rect.width, rect.height);
        let frame = self.frame;
        let texts = self.texts.entry(key(runs, size)).or_default();
        let mut at_full_opacity = None;
        let known = texts.iter().position(|text| {
            text.size == size
                && text.runs.len() == runs.len()
                && text.runs.iter().zip(runs).all(|(kept, run)| kept == run)
                && (Arc::ptr_eq(&text.seen, style)
                    || text.style == *at_full_opacity.get_or_insert_with(|| opaque(style)))
        });
        let text = match known {
            Some(index) => &mut texts[index],
            None => {
                let style_laid_out = at_full_opacity.unwrap_or_else(|| opaque(style));
                let mut builder = DisplayListBuilder::new(None);
                let at_origin = ImpellerRect { x: 0.0, y: 0.0, width: size.0, height: size.1 };
                render_styled_text(&mut builder, tc, runs, &style_laid_out, resources, &at_origin);
                self.laid_out += 1;
                texts.push(KeptText {
                    runs: runs
                        .iter()
                        .map(|run| StyledTextRunRef {
                            text: std::borrow::Cow::Owned(run.text.to_string()),
                            style: run.style.clone(),
                        })
                        .collect(),
                    style: style_laid_out,
                    seen: style.clone(),
                    size,
                    list: builder.create_display_list(),
                    used: frame,
                    opacities: Opacities::default(),
                    raster: None,
                    raster_used: 0,
                });
                texts.last_mut().expect("just pushed")
            }
        };
        text.used = frame;
        if !Arc::ptr_eq(&text.seen, style) {
            text.seen = style.clone();
        }
        if text.opacities.changing(frame, style.opacity) && style.opacity < 1.0 {
            if let Some(scale) = rasters.scale() {
                let fits = text.raster.as_ref().is_some_and(|raster| raster.scale == scale);
                if !fits && self.raster_asked != frame {
                    self.raster_asked = frame;
                    text.raster = rasters.make(&text.list, size);
                }
                if let Some(raster) = text.raster.as_ref().filter(|raster| raster.scale == scale) {
                    let (width, height) = (raster.size.0 as f32, raster.size.1 as f32);
                    let mut paint = Paint::new();
                    paint.set_color(&ImpellerColor::from_rgba(1.0, 1.0, 1.0, style.opacity));
                    dlb.draw_texture_rect(
                        &raster.texture,
                        &ImpellerRect { x: 0.0, y: 0.0, width, height },
                        &rasters.place(raster, rect),
                        ImpellerTextureSampling::kImpellerTextureSamplingLinear,
                        Some(&paint),
                    );
                    text.raster_used = frame;
                    self.rasters_drawn += 1;
                    return;
                }
            }
        }
        dlb.save();
        dlb.translate(rect.x, rect.y);
        dlb.draw_display_list(&text.list, style.opacity);
        dlb.restore();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::text::style_to_text_style;
    use har_graphics_types::Color;
    use squoosh::drawable::style::Background;
    use squoosh::drawable::text::TextShadow;

    fn style(opacity: f32) -> Style {
        Style {
            opacity,
            text_color: Background::Solid { color: Color::BLACK, opacity: 1.0 },
            ..Default::default()
        }
    }

    /// Counts how often a raster is asked for. There is no GL context to make one with, so
    /// every text is drawn from its list.
    #[derive(Default)]
    struct Asked {
        rotated: bool,
        times: std::cell::Cell<u32>,
    }

    impl TextRasters for Asked {
        fn scale(&self) -> Option<(f32, f32)> {
            (!self.rotated).then_some((1.0, 1.0))
        }
        fn make(&self, _: &DisplayList, _: (f32, f32)) -> Option<TextRaster> {
            self.times.set(self.times.get() + 1);
            None
        }
        fn place(&self, _: &TextRaster, rect: &ImpellerRect) -> ImpellerRect {
            ImpellerRect { x: rect.x, y: rect.y, width: rect.width, height: rect.height }
        }
    }

    /// Draws `text` in `style` into an area of `size`, as a frame does.
    fn draw(texts: &mut KeptTexts, text: &str, style: Style, size: (f32, f32)) {
        texts.begin_frame();
        draw_in_frame(texts, text, style, size, &Asked::default());
    }

    /// Draws one text of a frame that has begun.
    fn draw_in_frame(
        texts: &mut KeptTexts,
        text: &str,
        style: Style,
        size: (f32, f32),
        asked: &Asked,
    ) {
        let tc = TypographyContext::new();
        let mut dlb = DisplayListBuilder::new(None);
        let runs = [StyledTextRunRef { text: text.into(), style: style_to_text_style(&style) }];
        let rect = ImpellerRect { x: 10.0, y: 20.0, width: size.0, height: size.1 };
        texts.draw(&mut dlb, &tc, &runs, &Arc::new(style), &Resources::new(), &rect, asked);
    }

    #[test]
    fn a_raster_is_asked_for_only_while_the_opacity_changes() {
        let asked = Asked::default();
        let mut texts = KeptTexts::default();
        let mut frame = |opacity: f32| {
            let before = asked.times.get();
            texts.begin_frame();
            draw_in_frame(&mut texts, "Rooms", style(opacity), (100.0, 40.0), &asked);
            asked.times.get() - before
        };
        assert_eq!(frame(0.4), 0, "the first frame with the text");
        assert_eq!(frame(0.4), 0, "a text that is always a little transparent");
        assert_eq!(frame(0.6), 1, "it changes");
        assert_eq!(frame(0.8), 1);
        assert_eq!(frame(0.8), 0, "it stays");
        assert_eq!(frame(1.0), 0, "at full opacity there is no layer to spare");
        texts.begin_frame();
        texts.begin_frame();
        let before = asked.times.get();
        draw_in_frame(&mut texts, "Rooms", style(0.5), (100.0, 40.0), &asked);
        assert_eq!(asked.times.get(), before, "it was away: nothing it changed from");
    }

    #[test]
    fn two_labels_that_say_the_same_do_not_make_each_other_change() {
        let asked = Asked::default();
        let mut texts = KeptTexts::default();
        for _ in 0..4 {
            texts.begin_frame();
            for opacity in [0.5, 0.7] {
                draw_in_frame(&mut texts, "On", style(opacity), (100.0, 40.0), &asked);
            }
        }
        assert_eq!(asked.times.get(), 0);
    }

    #[test]
    fn a_frame_asks_for_one_raster_and_a_rotated_text_for_none() {
        let asked = Asked::default();
        let rotated = Asked { rotated: true, ..Default::default() };
        let mut texts = KeptTexts::default();
        for opacity in [0.2, 0.4] {
            texts.begin_frame();
            draw_in_frame(&mut texts, "Home", style(opacity), (100.0, 40.0), &rotated);
            draw_in_frame(&mut texts, "Overview", style(opacity), (100.0, 40.0), &asked);
            draw_in_frame(&mut texts, "Rooms", style(opacity), (100.0, 40.0), &asked);
        }
        assert_eq!(asked.times.get(), 1);
        assert_eq!(rotated.times.get(), 0);
    }

    #[test]
    fn a_text_that_fades_is_laid_out_once() {
        let mut texts = KeptTexts::default();
        for opacity in [1.0, 0.75, 0.5, 0.25] {
            draw(&mut texts, "Rooms", style(opacity), (100.0, 40.0));
        }
        assert_eq!(texts.laid_out(), 1);
        // not drawn at all, and nothing is laid out for it
        draw(&mut texts, "Rooms", style(0.0), (100.0, 40.0));
        assert_eq!(texts.laid_out(), 1);
    }

    #[test]
    fn another_text_style_or_size_is_laid_out() {
        let mut texts = KeptTexts::default();
        draw(&mut texts, "Rooms", style(1.0), (100.0, 40.0));
        draw(&mut texts, "Overview", style(1.0), (100.0, 40.0));
        assert_eq!(texts.laid_out(), 2, "another text");
        draw(&mut texts, "Rooms", Style { font_size: 30.0, ..style(1.0) }, (100.0, 40.0));
        assert_eq!(texts.laid_out(), 3, "another style");
        draw(&mut texts, "Rooms", style(1.0), (60.0, 40.0));
        assert_eq!(texts.laid_out(), 4, "another width: the lines may break elsewhere");
        // each of them is kept
        draw(&mut texts, "Rooms", style(0.5), (100.0, 40.0));
        draw(&mut texts, "Overview", style(0.5), (100.0, 40.0));
        draw(&mut texts, "Rooms", Style { font_size: 30.0, ..style(0.5) }, (100.0, 40.0));
        draw(&mut texts, "Rooms", style(0.5), (60.0, 40.0));
        assert_eq!(texts.laid_out(), 4);
    }

    #[test]
    fn a_text_with_a_shadow_is_laid_out_in_every_frame() {
        let shadow =
            TextShadow { blur_radius: 2.0, color: Color::BLACK, offset_x: 1.0, offset_y: 1.0 };
        let mut texts = KeptTexts::default();
        for opacity in [1.0, 0.5] {
            let style = Style { text_shadow: Some(shadow.clone()), ..style(opacity) };
            draw(&mut texts, "Rooms", style, (100.0, 40.0));
        }
        assert_eq!(texts.laid_out(), 2);
    }

    #[test]
    fn a_text_no_frame_draws_is_given_up() {
        let mut texts = KeptTexts::default();
        draw(&mut texts, "Rooms", style(1.0), (100.0, 40.0));
        for _ in 0..KEPT_FOR_FRAMES {
            texts.begin_frame();
        }
        draw(&mut texts, "Rooms", style(1.0), (100.0, 40.0));
        assert_eq!(texts.laid_out(), 2);
        // and after a change of the fonts
        texts.clear();
        draw(&mut texts, "Rooms", style(1.0), (100.0, 40.0));
        assert_eq!(texts.laid_out(), 3);
    }
}
