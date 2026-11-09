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

use har_platform_api::error::Error;
use har_platform_api::looper::DisplayId;
use har_platform_api::looper::Looper;
use har_platform_api::looper::LooperOptions;
use har_platform_api::looper::RendererHelper;
use std::collections::HashMap;

use crate::har_platform_impl::looper::LooperImpl;

use display_list::DisplayList;
use display_list::DisplayListAppearance;
use display_list::DisplayListEntry;
use squoosh::drawable::bounds::Rect;
use squoosh::drawable::style::Background;
use squoosh::drawable::style::Color;
use squoosh::drawable::style::Style;
use squoosh::drawable::transform::Transform;

/// Helper to instantiate a looper
///
pub fn instantiate_looper<T>(
    helper: T,
    display_id: &DisplayId,
    width: u32,
    height: u32,
) -> Result<LooperImpl<T>, Error>
where
    T: RendererHelper + 'static,
{
    let options = LooperOptions {
        display_id: Some(display_id.clone()),
        display_params: HashMap::new(),
        root_node_id: String::from("#Stage"),
        width,
        height,
        dpi: 160.0,
        take_screenshots: false,
        driverui_health_node_id: String::new(),
    };

    LooperImpl::new(options, helper)
}

/// Draw a simple rectangle in a window
///
pub fn draw_color_rect(
    r: f32,
    g: f32,
    b: f32,
    a: f32,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
) -> DisplayList {
    let mut style = Style::default();
    style.background = vec![Background::Solid(Color::from((r, g, b, a)))];

    vec![DisplayListEntry {
        bounds: Rect::new(x, y, width, height),
        absolute_bounds: Rect::new(x, y, width, height),
        appearance: DisplayListAppearance::Rect { style, rect: Rect::new(0.0, 0.0, width, height) },
        name: Some("Background".to_string()),
        interactive: false,
    }]
    .into()
}

/// Draw a simple test pattern in a window
///
pub fn draw_test_pattern(x: f32, y: f32, width: f32, height: f32, counter: i32) -> DisplayList {
    // Yellow background
    let mut yellow_style = Style::default();
    yellow_style.background = vec![Background::Solid(Color::from((1.0, 1.0, 0.0, 1.0)))];

    // black rectangles
    let mut black_style = Style::default();
    black_style.background = vec![Background::Solid(Color::from((0.0, 0.0, 0.0, 1.0)))];

    // blue rectangles
    let mut blue_style = Style::default();
    blue_style.background = vec![Background::Solid(Color::from((0.0, 0.0, 1.0, 1.0)))];

    let quarter_width = width / 4.0f32;
    let quarter_height = height / 4.0f32;

    let display_list = if counter % 2 == 0 {
        vec![
            // background
            DisplayListEntry {
                bounds: Rect::new(x, y, width, height),
                absolute_bounds: Rect::new(x, y, width, height),
                appearance: DisplayListAppearance::Rect {
                    style: yellow_style.clone(),
                    rect: Rect::new(0.0, 0.0, width, height),
                },
                name: None,
                interactive: false,
            },
            // Upper left corner
            DisplayListEntry {
                bounds: Rect::new(x, y, quarter_width, quarter_height),
                absolute_bounds: Rect::new(x, y, quarter_width, quarter_height),
                appearance: DisplayListAppearance::Rect {
                    style: black_style.clone(),
                    rect: Rect::new(0.0, 0.0, width, height),
                },
                name: None,
                interactive: false,
            },
            // Lower right corner
            DisplayListEntry {
                bounds: Rect::new(x, y, quarter_width, quarter_height),
                absolute_bounds: Rect::new(x, y, quarter_width, quarter_height),
                appearance: DisplayListAppearance::PushTransform3D {
                    transform: Transform::make_translate(
                        x + 3.0 * quarter_width,
                        y + 3.0 * quarter_height,
                        0.0,
                    ),
                    level: 0,
                },
                name: None,
                interactive: false,
            },
            DisplayListEntry {
                bounds: Rect::new(x, y, quarter_width, quarter_height),
                absolute_bounds: Rect::new(x, y, quarter_width, quarter_height),
                appearance: DisplayListAppearance::Rect {
                    style: black_style.clone(),
                    rect: Rect::new(0.0, 0.0, width, height),
                },
                name: None,
                interactive: false,
            },
            DisplayListEntry {
                bounds: Rect::new(x, y, quarter_width, quarter_height),
                absolute_bounds: Rect::new(x, y, quarter_width, quarter_height),
                appearance: DisplayListAppearance::PopTransform3D { level: 0 },
                name: None,
                interactive: false,
            },
        ]
        .into()
    } else {
        vec![
            // background
            DisplayListEntry {
                bounds: Rect::new(x, y, width, height),
                absolute_bounds: Rect::new(x, y, width, height),
                appearance: DisplayListAppearance::Rect {
                    style: blue_style.clone(),
                    rect: Rect::new(0.0, 0.0, width, height),
                },
                name: None,
                interactive: false,
            },
            // Upper right corner
            DisplayListEntry {
                bounds: Rect::new(x, y, quarter_width, quarter_height),
                absolute_bounds: Rect::new(x, y, quarter_width, quarter_height),
                appearance: DisplayListAppearance::PushTransform3D {
                    transform: Transform::make_translate(x + 3.0 * quarter_width, y, 0.0),
                    level: 0,
                },
                name: None,
                interactive: false,
            },
            DisplayListEntry {
                bounds: Rect::new(x, y, quarter_width, quarter_height),
                absolute_bounds: Rect::new(x, y, quarter_width, quarter_height),
                appearance: DisplayListAppearance::Rect {
                    style: yellow_style.clone(),
                    rect: Rect::new(0.0, 0.0, width, height),
                },
                name: None,
                interactive: false,
            },
            DisplayListEntry {
                bounds: Rect::new(x, y, quarter_width, quarter_height),
                absolute_bounds: Rect::new(x, y, quarter_width, quarter_height),
                appearance: DisplayListAppearance::PopTransform3D { level: 0 },
                name: None,
                interactive: false,
            },
            // Lower left corner
            DisplayListEntry {
                bounds: Rect::new(x, y, quarter_width, quarter_height),
                absolute_bounds: Rect::new(x, y, quarter_width, quarter_height),
                appearance: DisplayListAppearance::PushTransform3D {
                    transform: Transform::make_translate(x, y + 3.0 * quarter_height, 0.0),
                    level: 0,
                },
                name: None,
                interactive: false,
            },
            DisplayListEntry {
                bounds: Rect::new(x, y, quarter_width, quarter_height),
                absolute_bounds: Rect::new(x, y, quarter_width, quarter_height),
                appearance: DisplayListAppearance::Rect {
                    style: yellow_style.clone(),
                    rect: Rect::new(0.0, 0.0, width, height),
                },
                name: None,
                interactive: false,
            },
            DisplayListEntry {
                bounds: Rect::new(x, y, quarter_width, quarter_height),
                absolute_bounds: Rect::new(x, y, quarter_width, quarter_height),
                appearance: DisplayListAppearance::PopTransform3D { level: 0 },
                name: None,
                interactive: false,
            },
        ]
        .into()
    };

    display_list
}
