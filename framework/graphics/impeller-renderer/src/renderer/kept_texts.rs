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

use crate::renderer::resources::Resources;
use crate::renderer::text::render_styled_text;
use display_list::StyledTextRunRef;
use impeller::{DisplayList, DisplayListBuilder, ImpellerRect, TypographyContext};
use squoosh::drawable::style::Style;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// For how many frames a text is kept that no frame draws.
const KEPT_FOR_FRAMES: u64 = 300;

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
}

/// The texts the last frames drew.
#[derive(Default)]
pub struct KeptTexts {
    /// By `key`: the texts of the runs and the size of the area.
    texts: HashMap<u64, Vec<KeptText>>,
    frame: u64,
    /// How many texts were laid out, of all frames.
    laid_out: u64,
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

    /// Draws the text `runs` in `style` into the area `rect`, as `render_styled_text` does.
    pub fn draw(
        &mut self,
        dlb: &mut DisplayListBuilder,
        tc: &TypographyContext,
        runs: &[StyledTextRunRef<'_>],
        style: &Arc<Style>,
        resources: &Resources,
        rect: &ImpellerRect,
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
                });
                texts.last_mut().expect("just pushed")
            }
        };
        text.used = frame;
        if !Arc::ptr_eq(&text.seen, style) {
            text.seen = style.clone();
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

    /// Draws `text` in `style` into an area of `size`, as a frame does.
    fn draw(texts: &mut KeptTexts, text: &str, style: Style, size: (f32, f32)) {
        let tc = TypographyContext::new();
        let mut dlb = DisplayListBuilder::new(None);
        let runs = [StyledTextRunRef { text: text.into(), style: style_to_text_style(&style) }];
        let rect = ImpellerRect { x: 10.0, y: 20.0, width: size.0, height: size.1 };
        texts.begin_frame();
        texts.draw(&mut dlb, &tc, &runs, &Arc::new(style), &Resources::new(), &rect);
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
