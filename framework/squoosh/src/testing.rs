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

use dc_bundle::design_compose_definition::DesignComposeDefinition;
use dc_bundle::view::View;
use protobuf::MessageField;
use std::collections::HashMap;

/// Helper to create a basic View with mandatory fields populated for testing.
pub fn create_test_view(name: &str, unique_id: u32) -> View {
    use dc_bundle::background::background::Background_type;
    use dc_bundle::font::FontWeight;
    use dc_bundle::variable::color_or_var::ColorOrVarType;
    use dc_bundle::variable::num_or_var::NumOrVarType;
    use dc_bundle::variable::{ColorOrVar, NumOrVar};

    let mut view = View { name: name.to_string(), unique_id, ..Default::default() };

    let node_style = dc_bundle::node_style::NodeStyle {
        // Populate mandatory fields to avoid panics in Style::from
        font_color: MessageField::some(dc_bundle::background::Background {
            background_type: Some(Background_type::Solid(ColorOrVar {
                ColorOrVarType: Some(ColorOrVarType::Color(dc_bundle::color::Color::default())),
                ..Default::default()
            })),
            ..Default::default()
        }),
        font_size: MessageField::some(NumOrVar {
            NumOrVarType: Some(NumOrVarType::Num(12.0)),
            ..Default::default()
        }),
        font_weight: MessageField::some(FontWeight {
            weight: Some(NumOrVar {
                NumOrVarType: Some(NumOrVarType::Num(400.0)),
                ..Default::default()
            })
            .into(),
            ..Default::default()
        }),
        stroke: MessageField::some(dc_bundle::path::Stroke::default()),
        node_size: MessageField::some(dc_bundle::geometry::Size {
            width: 100.0,
            height: 100.0,
            ..Default::default()
        }),
        ..Default::default()
    };

    view.style = MessageField::some(dc_bundle::view_style::ViewStyle {
        node_style: MessageField::some(node_style),
        layout_style: MessageField::some(dc_bundle::layout_style::LayoutStyle::default()),
        ..Default::default()
    });
    view
}

/// Helper to create a default Rect (Box) shape for containers.
pub fn create_test_rect_shape() -> dc_bundle::view_shape::ViewShape {
    use dc_bundle::view_shape::view_shape::Shape as ViewShapeType;
    dc_bundle::view_shape::ViewShape {
        shape: Some(ViewShapeType::Rect(dc_bundle::view_shape::view_shape::Box::default())),
        ..Default::default()
    }
}

/// Helper to create a mock DesignComposeDefinition.
pub fn create_test_doc(views: HashMap<String, View>) -> DesignComposeDefinition {
    DesignComposeDefinition { views, ..Default::default() }
}
