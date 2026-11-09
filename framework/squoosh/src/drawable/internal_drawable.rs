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

use super::shape::Shape;
use super::text::StyledTextRun;
use dc_bundle::variable::num_or_var::NumOrVarType;
use dc_bundle::variable::NumOrVar;
use dc_bundle::view::view_data::View_data_type;
use dc_bundle::view::ViewData as DcViewData;

/// Representation of the visible content of a view with all variables and options
/// fully resolved.
///
/// This largely mirrors ViewData from DesignCompose, but with all variables fully resolved.
#[derive(Debug, Clone, PartialEq)]
pub enum Drawable {
    /// Represents no drawable content.
    Nothing,
    /// Represents a geometric shape.
    Shape {
        /// The shape to be drawn.
        shape: Shape,
    },
    /// Represents a block of simple text.
    Text {
        /// The text content.
        content: String,
        /// A resource name used for localization or asset management.
        res_name: Option<String>,
    },
    /// Represents text with multiple style runs.
    StyledText {
        /// A vector of styled text runs.
        content: Vec<StyledTextRun>,
        /// A resource name used for localization or asset management.
        res_name: Option<String>,
    },
}

impl From<&Option<DcViewData>> for Drawable {
    fn from(data: &Option<DcViewData>) -> Self {
        if let Some(data) = data {
            Drawable::from(data)
        } else {
            log::warn!("ViewData is missing");
            Drawable::Nothing
        }
    }
}

impl From<&DcViewData> for Drawable {
    fn from(view_data: &DcViewData) -> Self {
        match &view_data.view_data_type {
            Some(View_data_type::Container(c)) => {
                let shape = c.shape.clone().into_option().and_then(|it| it.shape);
                Drawable::Shape {
                    shape: shape
                        .as_ref()
                        .map(Into::into)
                        .expect("Invalid shape specified on ViewData::Container"),
                }
            }
            Some(View_data_type::Text(t)) => {
                Drawable::Text { content: t.content.clone(), res_name: t.res_name.clone() }
            }
            Some(View_data_type::StyledText(s)) => Drawable::StyledText {
                content: s.styled_texts.iter().map(Into::into).collect(),
                res_name: s.res_name.clone(),
            },
            None => {
                panic!("View data is missing");
            }
            _ => {
                panic!("View data is missing or invalid");
            }
        }
    }
}

/// Returns the `f32` value from a resolved `NumOrVar` instance.
///
/// # Panics
///
/// Panics if the `NumOrVar` instance does not contain a resolved numeric value
/// (i.e., it's still a variable name or is unspecified).
pub fn get_num_or_die(num_or_var: &NumOrVar) -> f32 {
    if let NumOrVar { NumOrVarType: Some(NumOrVarType::Num(n)), .. } = num_or_var {
        return *n;
    }
    panic!("Internal error: Variable should have been resolved to a number")
}

#[cfg(test)]
mod tests {
    use super::*;
    use dc_bundle::variable::num_or_var::NumVar;
    use dc_bundle::view::view_data::Container;
    use dc_bundle::view::view_data::Text as DcText;
    use dc_bundle::view_shape::view_shape::Shape as DcShape;
    use dc_bundle::view_shape::ViewShape;
    use protobuf::MessageField;

    #[test]
    fn test_drawable_from_dc_view_data_container() {
        let dc_view_data = DcViewData {
            view_data_type: Some(View_data_type::Container(Container {
                shape: MessageField::some(ViewShape {
                    shape: Some(DcShape::Rect(Default::default())),
                    ..Default::default()
                }),
                ..Default::default()
            })),
            ..Default::default()
        };
        let drawable = Drawable::from(&dc_view_data);
        assert!(matches!(drawable, Drawable::Shape { .. }));
    }

    #[test]
    fn test_drawable_from_dc_view_data_text() {
        let dc_view_data = DcViewData {
            view_data_type: Some(View_data_type::Text(DcText {
                content: "Hello".to_string(),
                ..Default::default()
            })),
            ..Default::default()
        };
        let drawable = Drawable::from(&dc_view_data);
        if let Drawable::Text { content, .. } = drawable {
            assert_eq!(content, "Hello");
        } else {
            panic!("Wrong drawable type");
        }
    }

    #[test]
    #[should_panic]
    fn test_drawable_from_dc_view_data_missing() {
        let dc_view_data = DcViewData { view_data_type: None, ..Default::default() };
        let _ = Drawable::from(&dc_view_data);
    }

    #[test]
    fn test_get_num_or_die_with_num() {
        let num_or_var =
            NumOrVar { NumOrVarType: Some(NumOrVarType::Num(42.0)), ..Default::default() };
        assert_eq!(get_num_or_die(&num_or_var), 42.0);
    }

    #[test]
    #[should_panic]
    fn test_get_num_or_die_with_var() {
        let num_or_var = NumOrVar {
            NumOrVarType: Some(NumOrVarType::Var(NumVar {
                id: "my_var".to_string(),
                ..Default::default()
            })),
            ..Default::default()
        };
        get_num_or_die(&num_or_var);
    }
}
