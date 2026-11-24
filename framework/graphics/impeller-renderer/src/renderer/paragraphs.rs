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

//! The paragraphs built while a picture is recorded, kept for the next time it is recorded.
//!
//! Building a paragraph shapes its text and breaks it into lines: the most expensive step
//! of drawing a text. A picture is recorded again when one of its entries changed, and most
//! of its text entries are then the ones it drew before. Their paragraphs are reused from
//! the last recording instead of being built again.
//!
//! A paragraph is reused only for the same text, the same style and the same area. A hash
//! of the characters only finds the candidates; the three are then compared in full, so a
//! paragraph that is reused is the one that would have been built from them. What else a
//! paragraph is built from is not compared, and the caller sees to it: it drops every
//! paragraph when a font is registered (`clear`), and it does not keep the paragraphs of a
//! text with an image fill or stroke (`build_once`).
//!
//! The idea is Flutter's: a `TextPainter` keeps its laid-out paragraph and paints it again
//! until its text, its style or its constraints change.

use squoosh::drawable::style::Style;
use squoosh::drawable::text::StyledTextRun;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// The text of a display list entry: one string, or runs with a style each.
#[derive(Clone, Copy, Debug)]
pub enum EntryText<'a> {
    /// A string drawn in the style of its node.
    Plain(&'a str),
    /// Runs of text, each with its own style.
    Styled(&'a [StyledTextRun]),
}

impl EntryText<'_> {
    /// Returns a hash of the characters of the text. It only finds the kept paragraphs to
    /// compare with: `Entry::is_for` decides.
    fn hash_of_characters(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        match self {
            EntryText::Plain(text) => text.hash(&mut hasher),
            EntryText::Styled(runs) => runs.iter().for_each(|run| run.text.hash(&mut hasher)),
        }
        hasher.finish()
    }

    /// Returns true if `kept` is this text: the same kind, characters and run styles.
    fn matches(&self, kept: &KeptText) -> bool {
        match (self, kept) {
            (EntryText::Plain(text), KeptText::Plain(kept_text)) => text == kept_text,
            (EntryText::Styled(runs), KeptText::Styled(kept_runs)) => *runs == kept_runs.as_slice(),
            _ => false,
        }
    }

    /// Returns the text as a value that owns it.
    fn to_kept(self) -> KeptText {
        match self {
            EntryText::Plain(text) => KeptText::Plain(text.to_string()),
            EntryText::Styled(runs) => KeptText::Styled(runs.to_vec()),
        }
    }
}

/// An `EntryText` that owns its text.
enum KeptText {
    Plain(String),
    Styled(Vec<StyledTextRun>),
}

/// The paragraphs built for one text, with the text, the style and the area they were built
/// from.
struct Entry<P> {
    text: KeptText,
    style: Arc<Style>,
    area: [f32; 4],
    paragraphs: P,
}

impl<P> Entry<P> {
    /// Returns true if these paragraphs were built from `text`, `style` and `area`. The
    /// style is the same when it is the same `Arc` or an equal one.
    fn is_for(&self, text: EntryText, style: &Arc<Style>, area: &[f32; 4]) -> bool {
        self.area == *area
            && text.matches(&self.text)
            && (Arc::ptr_eq(&self.style, style) || *self.style == **style)
    }
}

/// The paragraphs of one recording (a picture, or the entries of a frame outside any
/// picture), kept for the next recording; `P` is what is built for one text.
pub struct ParagraphCache<P> {
    /// What the recording being made built or reused, by the hash of the characters.
    current: HashMap<u64, Vec<Entry<P>>>,
    /// What the last recording built or reused, and the current one has not asked for.
    last: HashMap<u64, Vec<Entry<P>>>,
    /// The recording being made: paragraphs reused, paragraphs built.
    reused: u32,
    built: u32,
}

/// What a recording did for its texts (`ParagraphCache::finish_recording`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RecordingStats {
    /// Texts drawn with paragraphs that were kept.
    pub reused: u32,
    /// Texts whose paragraphs were built.
    pub built: u32,
}

impl std::ops::AddAssign for RecordingStats {
    fn add_assign(&mut self, other: Self) {
        self.reused += other.reused;
        self.built += other.built;
    }
}

impl<P> Default for ParagraphCache<P> {
    fn default() -> Self {
        Self { current: HashMap::new(), last: HashMap::new(), reused: 0, built: 0 }
    }
}

impl<P> ParagraphCache<P> {
    /// Returns the paragraphs for `text` drawn in `style` within `area`: the ones kept for
    /// the same three, or else what `build` returns, which is then kept. Returns None, and
    /// keeps nothing, when `build` returns None.
    pub fn get_or_build(
        &mut self,
        text: EntryText,
        style: &Arc<Style>,
        area: [f32; 4],
        build: impl FnOnce() -> Option<P>,
    ) -> Option<&P> {
        let hash = text.hash_of_characters();
        let is_for = |entry: &Entry<P>| entry.is_for(text, style, &area);

        // Drawn before in this recording: one paragraph serves every drawing of the text.
        let drawn = self.current.get(&hash).and_then(|entries| entries.iter().position(is_for));
        if let Some(drawn) = drawn {
            self.reused += 1;
            return self.current.get(&hash).map(|entries| &entries[drawn].paragraphs);
        }

        let from_last = self.last.get_mut(&hash).and_then(|entries| {
            let at = entries.iter().position(is_for)?;
            Some(entries.swap_remove(at))
        });
        let entry = match from_last {
            Some(entry) => {
                self.reused += 1;
                entry
            }
            None => {
                let paragraphs = build()?;
                self.built += 1;
                Entry { text: text.to_kept(), style: style.clone(), area, paragraphs }
            }
        };
        let entries = self.current.entry(hash).or_default();
        entries.push(entry);
        entries.last().map(|entry| &entry.paragraphs)
    }

    /// Returns what `build` returns without keeping it: for a text whose paragraphs must
    /// not be reused. Counted as built.
    pub fn build_once(&mut self, build: impl FnOnce() -> Option<P>) -> Option<P> {
        let paragraphs = build()?;
        self.built += 1;
        Some(paragraphs)
    }

    /// Ends a recording: what it built or reused is kept for the next recording, and what
    /// the recording before it kept and this one did not draw is dropped. Returns what the
    /// recording did.
    pub fn finish_recording(&mut self) -> RecordingStats {
        self.last = std::mem::take(&mut self.current);
        let stats = RecordingStats { reused: self.reused, built: self.built };
        self.reused = 0;
        self.built = 0;
        stats
    }

    /// Drops every paragraph: a text built now can come out different (a font was
    /// registered).
    pub fn clear(&mut self) {
        self.current.clear();
        self.last.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use har_types::Color;
    use squoosh::drawable::style::Background;
    use squoosh::drawable::text::{FontStyle, LineHeight, TextDecoration, TextStyle};

    const AREA: [f32; 4] = [10.0, 20.0, 300.0, 40.0];

    fn style(opacity: f32) -> Arc<Style> {
        Arc::new(Style { opacity, ..Style::default() })
    }

    fn run(text: &str, red: f32) -> StyledTextRun {
        StyledTextRun {
            text: text.to_string(),
            style: TextStyle {
                text_color: Background::Solid(Color { r: red, g: 0.0, b: 0.0, a: 1.0 }),
                font_size: 16.0,
                font_family: None,
                font_weight: 400.0,
                font_style: FontStyle::Normal,
                letter_spacing: 0.0,
                line_height: LineHeight::Percent(1.0),
                text_decoration: TextDecoration::None,
            },
        }
    }

    /// A text to draw: its text, its style and its area.
    type Drawn<'a> = (EntryText<'a>, &'a Arc<Style>, [f32; 4]);

    /// One recording that draws `texts`; what was built is numbered from `next`. Returns the
    /// number each text was drawn with and what the recording did.
    fn record(
        paragraphs: &mut ParagraphCache<u32>,
        next: &mut u32,
        texts: &[Drawn],
    ) -> (Vec<u32>, RecordingStats) {
        let drawn = texts
            .iter()
            .map(|(text, style, area)| {
                let build = || {
                    *next += 1;
                    Some(*next)
                };
                *paragraphs.get_or_build(*text, style, *area, build).expect("built")
            })
            .collect();
        (drawn, paragraphs.finish_recording())
    }

    #[test]
    fn a_paragraph_is_reused_for_the_same_text_style_and_area() {
        let mut paragraphs = ParagraphCache::default();
        let mut next = 0;
        let shared = style(1.0);
        let runs = [run("12", 0.0), run(" km", 1.0)];
        let texts =
            [(EntryText::Plain("speed"), &shared, AREA), (EntryText::Styled(&runs), &shared, AREA)];

        let (first, stats) = record(&mut paragraphs, &mut next, &texts);
        assert_eq!(first, [1, 2]);
        assert_eq!(stats, RecordingStats { reused: 0, built: 2 });

        // the same entries again: nothing is built
        let (again, stats) = record(&mut paragraphs, &mut next, &texts);
        assert_eq!(again, first);
        assert_eq!(stats, RecordingStats { reused: 2, built: 0 });

        // an equal style and equal runs in other allocations, as the next frame brings them
        let equal_style = style(1.0);
        let equal_runs = [run("12", 0.0), run(" km", 1.0)];
        let equal = [
            (EntryText::Plain("speed"), &equal_style, AREA),
            (EntryText::Styled(&equal_runs), &equal_style, AREA),
        ];
        let (of_equal, stats) = record(&mut paragraphs, &mut next, &equal);
        assert_eq!(of_equal, first);
        assert_eq!(stats, RecordingStats { reused: 2, built: 0 });
    }

    #[test]
    fn a_paragraph_is_built_for_another_text_style_or_area() {
        let base_style = style(1.0);
        let base_runs = [run("12", 0.0), run(" km", 1.0)];
        let other_style = style(0.5);
        let other_characters = [run("13", 0.0), run(" km", 1.0)];
        let other_run_style = [run("12", 0.0), run(" km", 0.5)];
        let other_split = [run("1", 0.0), run("2 km", 1.0)];
        let one_run = [run("speed", 0.0)];
        let moved = |at: usize| {
            let mut area = AREA;
            area[at] += 1.0;
            area
        };
        let others: Vec<(&str, Drawn)> = vec![
            ("other characters", (EntryText::Plain("speeds"), &base_style, AREA)),
            ("another style", (EntryText::Plain("speed"), &other_style, AREA)),
            ("another x", (EntryText::Plain("speed"), &base_style, moved(0))),
            ("another y", (EntryText::Plain("speed"), &base_style, moved(1))),
            ("another width", (EntryText::Plain("speed"), &base_style, moved(2))),
            ("another height", (EntryText::Plain("speed"), &base_style, moved(3))),
            (
                "a run with the string's characters",
                (EntryText::Styled(&one_run), &base_style, AREA),
            ),
            (
                "other characters in a run",
                (EntryText::Styled(&other_characters), &base_style, AREA),
            ),
            ("another style of a run", (EntryText::Styled(&other_run_style), &base_style, AREA)),
            ("the characters in other runs", (EntryText::Styled(&other_split), &base_style, AREA)),
            ("a string with the runs' characters", (EntryText::Plain("12 km"), &base_style, AREA)),
        ];
        for (what, other) in others {
            let mut paragraphs = ParagraphCache::default();
            let mut next = 0;
            let base = [
                (EntryText::Plain("speed"), &base_style, AREA),
                (EntryText::Styled(&base_runs), &base_style, AREA),
            ];
            record(&mut paragraphs, &mut next, &base);

            let (drawn, stats) = record(&mut paragraphs, &mut next, &[other]);
            assert_eq!(drawn, [3], "{what}");
            assert_eq!(stats, RecordingStats { reused: 0, built: 1 }, "{what}");
        }
    }

    #[test]
    fn texts_with_the_same_characters_are_told_apart() {
        // `get_or_build` asks `is_for` only among the kept texts whose characters have the
        // same hash. Asked here directly, as for two texts whose hashes are the same: the
        // characters decide, not their hash.
        let style = style(1.0);
        let kept = |text: EntryText| Entry {
            text: text.to_kept(),
            style: style.clone(),
            area: AREA,
            paragraphs: (),
        };
        let runs = [run("12", 0.0), run(" km", 1.0)];
        let other_characters = [run("13", 0.0), run(" km", 1.0)];
        let other_split = [run("1", 0.0), run("2 km", 1.0)];
        let fewer = [run("12", 0.0)];

        let speed = kept(EntryText::Plain("speed"));
        assert!(speed.is_for(EntryText::Plain("speed"), &style, &AREA));
        assert!(!speed.is_for(EntryText::Plain("speeds"), &style, &AREA));
        assert!(!speed.is_for(EntryText::Plain(""), &style, &AREA));

        let twelve_km = kept(EntryText::Styled(&runs));
        assert!(twelve_km.is_for(EntryText::Styled(&runs), &style, &AREA));
        assert!(!twelve_km.is_for(EntryText::Styled(&other_characters), &style, &AREA));
        assert!(!twelve_km.is_for(EntryText::Styled(&other_split), &style, &AREA));
        assert!(!twelve_km.is_for(EntryText::Styled(&fewer), &style, &AREA));
        assert!(!twelve_km.is_for(EntryText::Plain("12 km"), &style, &AREA));
    }

    #[test]
    fn texts_with_the_same_characters_are_given_a_paragraph_each() {
        let mut paragraphs = ParagraphCache::default();
        let mut next = 0;
        let bright = style(1.0);
        let dimmed = style(0.5);
        let wider = [AREA[0], AREA[1], AREA[2] + 100.0, AREA[3]];
        let on = (EntryText::Plain("On"), &bright, AREA);
        let on_dimmed = (EntryText::Plain("On"), &dimmed, AREA);
        let on_wider = (EntryText::Plain("On"), &bright, wider);

        let (drawn, stats) = record(&mut paragraphs, &mut next, &[on, on_dimmed, on_wider]);
        assert_eq!(drawn, [1, 2, 3]);
        assert_eq!(stats, RecordingStats { reused: 0, built: 3 });
        // each is reused for its own style and area, in whatever order they are drawn
        let (drawn, stats) = record(&mut paragraphs, &mut next, &[on_wider, on, on_dimmed, on]);
        assert_eq!(drawn, [3, 1, 2, 1]);
        assert_eq!(stats, RecordingStats { reused: 4, built: 0 });
    }

    #[test]
    fn what_a_recording_did_not_draw_is_dropped_when_it_ends() {
        use std::rc::Rc;
        let mut paragraphs = ParagraphCache::default();
        let style = style(1.0);
        let built = Rc::new(());
        let draw = |paragraphs: &mut ParagraphCache<Rc<()>>, text: &str| {
            paragraphs.get_or_build(EntryText::Plain(text), &style, AREA, || Some(built.clone()));
            paragraphs.finish_recording();
        };

        draw(&mut paragraphs, "a");
        assert_eq!(Rc::strong_count(&built), 2, "kept for the next recording");
        draw(&mut paragraphs, "a");
        assert_eq!(Rc::strong_count(&built), 2, "reused, nothing built");
        // a recording that draws another text holds that one only
        draw(&mut paragraphs, "b");
        assert_eq!(Rc::strong_count(&built), 2, "the one of a is dropped, the one of b kept");
        paragraphs.finish_recording();
        assert_eq!(Rc::strong_count(&built), 1, "a recording that draws nothing keeps nothing");
    }

    #[test]
    fn a_text_built_once_is_counted_and_not_kept() {
        let mut paragraphs = ParagraphCache::<u32>::default();
        let style = style(1.0);
        for _ in 0..2 {
            assert_eq!(paragraphs.build_once(|| Some(7)), Some(7));
            assert_eq!(paragraphs.build_once(|| None), None);
            let stats = paragraphs.finish_recording();
            assert_eq!(stats, RecordingStats { reused: 0, built: 1 });
        }
        // nothing of it can be reused
        let built = paragraphs.get_or_build(EntryText::Plain("a"), &style, AREA, || Some(8));
        assert_eq!(built, Some(&8));
        assert_eq!(paragraphs.finish_recording(), RecordingStats { reused: 0, built: 1 });
    }

    #[test]
    fn what_recordings_did_adds_up() {
        let mut sum = RecordingStats { reused: 1, built: 2 };
        sum += RecordingStats { reused: 10, built: 20 };
        assert_eq!(sum, RecordingStats { reused: 11, built: 22 });
    }

    #[test]
    fn what_a_recording_did_not_draw_is_dropped() {
        let mut paragraphs = ParagraphCache::default();
        let mut next = 0;
        let style = style(1.0);
        let a = (EntryText::Plain("a"), &style, AREA);
        let b = (EntryText::Plain("b"), &style, AREA);

        assert_eq!(record(&mut paragraphs, &mut next, &[a, b]).0, [1, 2]);
        assert_eq!(record(&mut paragraphs, &mut next, &[b]).0, [2]);
        // `a` was not drawn by the last recording
        let (drawn, stats) = record(&mut paragraphs, &mut next, &[a, b]);
        assert_eq!(drawn, [3, 2]);
        assert_eq!(stats, RecordingStats { reused: 1, built: 1 });

        paragraphs.clear();
        assert_eq!(record(&mut paragraphs, &mut next, &[a, b]).0, [4, 5]);
    }

    #[test]
    fn a_text_drawn_twice_in_a_recording_is_built_once() {
        let mut paragraphs = ParagraphCache::default();
        let mut next = 0;
        let style = style(1.0);
        let on = (EntryText::Plain("On"), &style, AREA);
        let off = (EntryText::Plain("Off"), &style, AREA);

        let (drawn, stats) = record(&mut paragraphs, &mut next, &[on, off, on]);
        assert_eq!(drawn, [1, 2, 1]);
        assert_eq!(stats, RecordingStats { reused: 1, built: 2 });
        let (drawn, stats) = record(&mut paragraphs, &mut next, &[on, on, off]);
        assert_eq!(drawn, [1, 1, 2]);
        assert_eq!(stats, RecordingStats { reused: 3, built: 0 });
    }

    #[test]
    fn nothing_is_kept_for_a_text_that_was_not_built() {
        let mut paragraphs = ParagraphCache::<u32>::default();
        let style = style(1.0);
        let mut asked = 0;
        for _ in 0..2 {
            let built = paragraphs.get_or_build(EntryText::Plain("a"), &style, AREA, || {
                asked += 1;
                None
            });
            assert!(built.is_none());
            assert_eq!(paragraphs.finish_recording(), RecordingStats::default());
        }
        assert_eq!(asked, 2);
    }

    #[test]
    fn an_area_that_is_not_a_number_is_never_the_same() {
        let mut paragraphs = ParagraphCache::default();
        let mut next = 0;
        let style = style(1.0);
        let text = (EntryText::Plain("a"), &style, [f32::NAN, 0.0, 10.0, 10.0]);
        assert_eq!(record(&mut paragraphs, &mut next, &[text]).0, [1]);
        assert_eq!(record(&mut paragraphs, &mut next, &[text]).0, [2]);
    }
}
