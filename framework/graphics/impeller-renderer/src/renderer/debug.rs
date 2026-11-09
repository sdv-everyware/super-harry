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

use impeller::DisplayListBuilder;
use impeller::ImpellerDrawStyle;
use impeller::ImpellerPoint;
use impeller::ImpellerRect;
use impeller::ImpellerRoundingRadii;
use impeller::Paint;
use impeller::Path;

use crate::renderer::path::build_impeller_path;
use display_list::display_list::ClipRegion;

const DEBUG: bool = false;

pub struct DebugActions {
    enabled: bool,
}

impl Default for DebugActions {
    fn default() -> Self {
        DebugActions { enabled: DEBUG }
    }
}

impl DebugActions {
    pub fn new() -> Self {
        Self::default()
    }

    #[cfg(test)]
    pub fn with_enabled_value(enabled: bool) -> Self {
        DebugActions { enabled }
    }
    pub fn draw_clip_region(&self, dlb: &mut DisplayListBuilder, region: &ClipRegion) {
        if !self.enabled {
            return;
        }

        match region {
            ClipRegion::Rect { rect, .. } => {
                let mut debug = Paint::new();
                debug.set_color(&impeller::ImpellerColor::from_rgba(0.0, 1.0, 1.0, 1.0));
                debug.set_stroke_width(1.0);
                debug.set_draw_style(ImpellerDrawStyle::kImpellerDrawStyleStroke);
                let irect =
                    ImpellerRect { x: rect.x, y: rect.y, width: rect.width, height: rect.height };
                dlb.draw_rect(&irect, &debug);
            }
            ClipRegion::RoundedRect { rect, corner_radius, .. } => {
                let mut debug = Paint::new();
                debug.set_color(&impeller::ImpellerColor::from_rgba(0.0, 1.0, 1.0, 1.0));
                debug.set_stroke_width(1.0);
                debug.set_draw_style(ImpellerDrawStyle::kImpellerDrawStyleStroke);
                let irect =
                    ImpellerRect { x: rect.x, y: rect.y, width: rect.width, height: rect.height };
                let icorners = ImpellerRoundingRadii {
                    top_left: ImpellerPoint { x: corner_radius[0], y: corner_radius[0] },
                    top_right: ImpellerPoint { x: corner_radius[1], y: corner_radius[1] },
                    bottom_right: ImpellerPoint { x: corner_radius[2], y: corner_radius[2] },
                    bottom_left: ImpellerPoint { x: corner_radius[3], y: corner_radius[3] },
                };
                dlb.draw_rounded_rect(&irect, &icorners, &debug);
            }
            ClipRegion::Path { path, .. } => {
                if let Some(impeller_path) = &build_impeller_path(path) {
                    let mut debug = Paint::new();
                    debug.set_color(&impeller::ImpellerColor::from_rgba(0.0, 1.0, 1.0, 1.0));
                    debug.set_stroke_width(1.0);
                    debug.set_draw_style(ImpellerDrawStyle::kImpellerDrawStyleStroke);
                    dlb.draw_path(impeller_path, &debug);
                }
            }
        }
    }

    pub fn draw_stroke_outlines(&self, dlb: &mut DisplayListBuilder, stroke_path: &Path) {
        if !self.enabled {
            return;
        }

        let mut debug = Paint::new();
        debug.set_color(&impeller::ImpellerColor::from_rgba(1.0, 0.0, 0.0, 1.0));
        debug.set_stroke_width(1.0);
        debug.set_draw_style(ImpellerDrawStyle::kImpellerDrawStyleStroke);
        dlb.draw_path(stroke_path, &debug);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use display_list::display_list::ClipRegion;
    use squoosh::drawable::bounds::Rect;

    #[test]
    fn test_debug_actions_new() {
        let debug_actions = DebugActions::new();
        // Default is disabled
        assert!(!debug_actions.enabled);
    }

    #[test]
    fn test_debug_actions_draw_clip_region_disabled() {
        let debug_actions = DebugActions::new(); // disabled
        let mut dlb = DisplayListBuilder::new(None);
        let region =
            ClipRegion::Rect { rect: Rect::new(0.0, 0.0, 100.0, 100.0), style: Default::default() };
        // Should do nothing and not crash
        debug_actions.draw_clip_region(&mut dlb, &region);
    }

    #[test]
    fn test_debug_actions_draw_clip_region_enabled() {
        let debug_actions = DebugActions::with_enabled_value(true);
        let mut dlb = DisplayListBuilder::new(None);
        let region =
            ClipRegion::Rect { rect: Rect::new(0.0, 0.0, 100.0, 100.0), style: Default::default() };
        // Should make calls to dlb.
        // Since DisplayListBuilder is opaque FFI wrapper, we mostly ensure it doesn't crash.
        debug_actions.draw_clip_region(&mut dlb, &region);
    }

    #[test]
    fn test_debug_actions_draw_stroke_outlines() {
        let debug_actions = DebugActions::with_enabled_value(true);
        let mut dlb = DisplayListBuilder::new(None);
        // Create an empty path to test drawing
        let path = impeller::PathBuilder::new()
            .take_path(impeller::ImpellerFillType::kImpellerFillTypeNonZero);
        debug_actions.draw_stroke_outlines(&mut dlb, &path);
    }
}
