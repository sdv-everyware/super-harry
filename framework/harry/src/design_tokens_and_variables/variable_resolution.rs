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

use crate::design_tokens_and_variables::local_variable_collection::LocalVariableCollection;
use crate::design_tokens_and_variables::variable_value_resolution;
use crate::design_tokens_and_variables::DesignTokensAndVariables;
use crate::design_tokens_and_variables::VariableMode;
use dc_bundle::variable::variable_value::Value;
use dc_bundle::variable::{Collection, VariableMap, VariableValue};
use har_platform_api::error::Error;
use log::warn;
use squoosh::view::SquooshView;
use std::borrow::Cow;
use std::collections::HashMap;

type CollectionId = String;
type ModeId = String;

/// Recursively resolves variables on a SquooshView tree.
#[tracing::instrument(skip_all)]
pub fn resolve_variables(
    variable_map: &VariableMap,
    design_tokens_and_variables: &DesignTokensAndVariables,
    local_variable_collection: Option<LocalVariableCollection>,
    root_view: &mut SquooshView,
) -> Result<(), Error> {
    resolve_variables_in_subtree(
        variable_map,
        design_tokens_and_variables,
        local_variable_collection,
        &HashMap::new(),
        root_view,
    )
}

/// Recursively resolves variables on a subtree of a SquooshView tree, as `resolve_variables`
/// resolves them there when it is given the whole tree.
///
/// `inherited_modes` are the explicit variable modes of the views above `view`, from the root
/// down (a view's own mode replaces the one of a view above it for the same collection).
#[tracing::instrument(skip_all)]
pub fn resolve_variables_in_subtree(
    variable_map: &VariableMap,
    design_tokens_and_variables: &DesignTokensAndVariables,
    local_variable_collection: Option<LocalVariableCollection>,
    inherited_modes: &HashMap<String, String>,
    view: &mut SquooshView,
) -> Result<(), Error> {
    let collection_name = design_tokens_and_variables
        .collection_name
        .as_ref()
        .and_then(|collection_name| variable_map.collection_ids_by_name.get(collection_name))
        .and_then(|collection_id| variable_map.collections_by_id.get(collection_id));

    let mut info = VariableResolutionInfo::new(
        collection_name,
        &design_tokens_and_variables.variable_mode,
        variable_map,
        local_variable_collection,
    );
    // As `resolve_variables_recursive` takes the modes of a view on its way down.
    if matches!(info.variable_mode, VariableMode::Default) {
        info.variable_mode_overrides.extend(inherited_modes.clone());
    }

    resolve_variables_recursive(&info, view);
    Ok(())
}

fn resolve_variables_recursive(resolution_info: &VariableResolutionInfo, view: &mut SquooshView) {
    // Create a modified resolution info if there are overrides
    let local_info = if !matches!(resolution_info.variable_mode, VariableMode::Default) {
        Cow::Borrowed(resolution_info)
    } else {
        let mut new_info = resolution_info.clone();
        new_info.variable_mode_overrides.extend(view.explicit_variable_modes().clone());
        Cow::Owned(new_info)
    };

    let resolver = |id: &str| -> Option<VariableValue> {
        let variable = local_info.variable_map.variables_by_id.get(id)?;

        // Check local variable collection first
        if let Some(collection) = &local_info.local_variable_collection {
            if let Some(color) = collection.get_color_by_name(&variable.name) {
                return Some(VariableValue {
                    Value: Some(Value::Color(color)),
                    ..Default::default()
                });
            } else {
                // If we have a local collection but the variable is missing, we fallback to
                // Hot Pink to indicate a missing local resource (legacy behavior).
                // Note: This overrides the remote value!
                warn!(
                    "[Variable Resolution]: Local collection could not find color for variable: \
                    \"{}\". Falling back to hot pink.",
                    &variable.name
                );
                return Some(VariableValue {
                    Value: Some(Value::Color(dc_bundle::color::Color::hot_pink())),
                    ..Default::default()
                });
            }
        }

        variable_value_resolution::get_variable_value(&local_info, variable).ok().cloned()
    };

    view.apply_variable_bindings(&resolver);

    for child in view.children_mut() {
        resolve_variables_recursive(&local_info, child);
    }
}

#[derive(Debug, Clone)]
pub(crate) struct VariableResolutionInfo<'a> {
    /// App level override for Collection/Theme to use.
    pub collection_name: Option<&'a Collection>,

    /// Sub-tree overrides for Mode, if choosing variables from a specific collection
    /// See View.explicit_variable_modes
    /// https://github.com/google/automotive-design-compose/blob/dcbcbf20058ad652e64f0da84e8469b0196f66ef/crates/figma_import/src/toolkit_schema.rs#L144
    pub variable_mode_overrides: HashMap<CollectionId, ModeId>,

    /// App level variable mode.
    pub variable_mode: &'a VariableMode,

    /// Variable map provided on the document.
    pub variable_map: &'a VariableMap,

    // Optional local variable collection to use for variable resolution.
    pub local_variable_collection: Option<LocalVariableCollection>,
}

impl<'a> VariableResolutionInfo<'a> {
    fn new(
        collection_name: Option<&'a Collection>,
        variable_mode: &'a VariableMode,
        variable_map: &'a VariableMap,
        local_variable_collection: Option<LocalVariableCollection>,
    ) -> Self {
        VariableResolutionInfo {
            collection_name,
            variable_mode_overrides: HashMap::new(),
            variable_mode,
            variable_map,
            local_variable_collection,
        }
    }
}

#[cfg(test)]
mod variable_resolution_tests {
    use crate::design_tokens_and_variables::local_variable_collection::LocalVariableCollection;
    use crate::design_tokens_and_variables::testing;
    use crate::design_tokens_and_variables::testing::variable_map::DARK_MODE_NAME;
    use crate::design_tokens_and_variables::testing::variable_map::DEFAULT_COLLECTION_DARK_MODE_ID;
    use crate::design_tokens_and_variables::testing::variable_map::DEFAULT_COLLECTION_ID;
    use crate::design_tokens_and_variables::testing::variable_map::DEFAULT_COLLECTION_LIGHT_MODE_ID;
    use crate::design_tokens_and_variables::testing::variable_map::LIGHT_MODE_NAME;
    use crate::design_tokens_and_variables::variable_resolution::resolve_variables;
    use crate::design_tokens_and_variables::variable_resolution::resolve_variables_in_subtree;
    use crate::design_tokens_and_variables::DesignTokensAndVariables;
    use crate::design_tokens_and_variables::VariableMode;
    use crate::design_tokens_and_variables::VariableSource;
    use dc_bundle::color::Color as DcColor;
    use dc_bundle::variable::variable::VariableValueMap;
    use dc_bundle::variable::variable_value::Value;
    use dc_bundle::variable::{Variable, VariableValue};
    use har_types::ColorStop;
    use squoosh::drawable::style::{Background, Style};
    use squoosh::drawable::style_bindings::{BindingTarget, VariableBinding};
    use squoosh::view::SquooshViewBuilder;
    use std::collections::HashMap;

    fn create_builder(name: &str) -> SquooshViewBuilder {
        SquooshViewBuilder::new().node_name(name.to_string()).unique_id(0)
    }

    // ... existing tests ...

    #[test]
    fn resolve_variables_in_gradients() {
        let stop_color_variable_id = "stop_color_id";
        let stop_color_value = DcColor::blue();

        let mut root_view = create_builder("root_view")
            .style(Style {
                background: vec![
                    Background::LinearGradient {
                        start_x: 0.0,
                        start_y: 0.0,
                        end_x: 1.0,
                        end_y: 0.0,
                        color_stops: vec![
                            ColorStop { position: 0.0, color: DcColor::white().into() },
                            ColorStop { position: 1.0, color: DcColor::red().into() },
                        ],
                    },
                    Background::RadialGradient {
                        center_x: 0.5,
                        center_y: 0.5,
                        radius_x: 0.5,
                        radius_y: 0.5,
                        angle: 0.0,
                        color_stops: vec![
                            ColorStop { position: 0.0, color: DcColor::white().into() },
                            ColorStop { position: 1.0, color: DcColor::red().into() },
                        ],
                    },
                    Background::AngularGradient {
                        center_x: 0.5,
                        center_y: 0.5,
                        angle: 0.0,
                        scale: 1.0,
                        color_stops: vec![
                            ColorStop { position: 0.0, color: DcColor::white().into() },
                            ColorStop { position: 1.0, color: DcColor::red().into() },
                        ],
                    },
                ],
                ..Default::default()
            })
            .variable_bindings(vec![
                // Linear Gradient Stop 1
                VariableBinding {
                    var_id: stop_color_variable_id.to_string(),
                    target_field: BindingTarget::GradientStopColor {
                        background_index: 0,
                        stop_index: 1,
                    },
                },
                // Radial Gradient Stop 1
                VariableBinding {
                    var_id: stop_color_variable_id.to_string(),
                    target_field: BindingTarget::GradientStopColor {
                        background_index: 1,
                        stop_index: 1,
                    },
                },
                // Angular Gradient Stop 1
                VariableBinding {
                    var_id: stop_color_variable_id.to_string(),
                    target_field: BindingTarget::GradientStopColor {
                        background_index: 2,
                        stop_index: 1,
                    },
                },
            ])
            .build();

        let variables = vec![Variable {
            id: stop_color_variable_id.to_string(),
            variable_collection_id: DEFAULT_COLLECTION_ID.to_string(),
            values_by_mode: Some(VariableValueMap {
                values_by_mode: HashMap::from([(
                    DEFAULT_COLLECTION_LIGHT_MODE_ID.to_string(),
                    VariableValue {
                        Value: Some(Value::Color(stop_color_value.clone())),
                        ..Default::default()
                    },
                )]),
                special_fields: Default::default(),
            })
            .into(),
            ..testing::variables::irrelevant_variable_values()
        }];

        resolve_variables(
            &testing::variable_map::default_variable_map_with_variables(variables),
            &DesignTokensAndVariables {
                variable_source: VariableSource::Remote,
                collection_name: None,
                variable_mode: VariableMode::named(LIGHT_MODE_NAME),
            },
            None,
            &mut root_view,
        )
        .unwrap();

        // Assert Linear Gradient
        if let Background::LinearGradient { color_stops, .. } = &root_view.style().background[0] {
            assert_eq!(color_stops[1].color, stop_color_value.clone().into());
        } else {
            panic!("Expected LinearGradient");
        }

        // Assert Radial Gradient
        if let Background::RadialGradient { color_stops, .. } = &root_view.style().background[1] {
            assert_eq!(color_stops[1].color, stop_color_value.clone().into());
        } else {
            panic!("Expected RadialGradient");
        }

        // Assert Angular Gradient
        if let Background::AngularGradient { color_stops, .. } = &root_view.style().background[2] {
            assert_eq!(color_stops[1].color, stop_color_value.clone().into());
        } else {
            panic!("Expected AngularGradient");
        }
    }

    #[test]
    fn resolve_variables_resolves_all_values_in_provided_view() {
        let font_size_variable_id = "font_size_id";
        let font_size_variable_value = 20.0;
        let font_weight_variable_id = "font_weight_id";
        let font_weight_variable_value = 500.0;
        let corner_radius_variable_id = "corner_radius_id";
        // let corner_radius_variable_value = 10.0;
        let background_variable_id = "background_variable_id";
        let background_variable_value = DcColor::hot_pink();

        let mut root_view = create_builder("root_view")
            .style(Style {
                font_weight: 15.0,
                background: vec![
                    Background::Solid(DcColor::white().into()),
                    Background::Solid(DcColor::blue().into()),
                ],
                ..Default::default()
            })
            .variable_bindings(vec![
                VariableBinding {
                    var_id: font_weight_variable_id.to_string(),
                    target_field: BindingTarget::FontWeight,
                },
                VariableBinding {
                    var_id: background_variable_id.to_string(),
                    target_field: BindingTarget::BackgroundColor(0),
                },
                VariableBinding {
                    var_id: background_variable_id.to_string(),
                    target_field: BindingTarget::BackgroundColor(1),
                },
                VariableBinding {
                    var_id: corner_radius_variable_id.to_string(),
                    target_field: BindingTarget::CornerRadius(0),
                },
            ])
            .children(vec![
                create_builder("View Child 1")
                    .style(Style {
                        background: vec![Background::Solid(DcColor::green().into())],
                        ..Default::default()
                    })
                    .variable_bindings(vec![VariableBinding {
                        var_id: background_variable_id.to_string(),
                        target_field: BindingTarget::BackgroundColor(0),
                    }])
                    .build(),
                create_builder("View Child 2")
                    .style(Style { font_size: 30.0, ..Default::default() })
                    .variable_bindings(vec![VariableBinding {
                        var_id: font_size_variable_id.to_string(),
                        target_field: BindingTarget::FontSize,
                    }])
                    .build(),
            ])
            .build();

        let variables = vec![
            Variable {
                id: font_size_variable_id.to_string(),
                variable_collection_id: DEFAULT_COLLECTION_ID.to_string(),
                values_by_mode: Some(VariableValueMap {
                    values_by_mode: HashMap::from([(
                        DEFAULT_COLLECTION_LIGHT_MODE_ID.to_string(),
                        VariableValue {
                            Value: Some(Value::Number(font_size_variable_value)),
                            ..Default::default()
                        },
                    )]),
                    special_fields: Default::default(),
                })
                .into(),
                ..testing::variables::irrelevant_variable_values()
            },
            Variable {
                id: font_weight_variable_id.to_string(),
                variable_collection_id: DEFAULT_COLLECTION_ID.to_string(),
                values_by_mode: Some(VariableValueMap {
                    values_by_mode: HashMap::from([(
                        DEFAULT_COLLECTION_LIGHT_MODE_ID.to_string(),
                        VariableValue {
                            Value: Some(Value::Number(font_weight_variable_value)),
                            ..Default::default()
                        },
                    )]),
                    ..Default::default()
                })
                .into(),
                ..testing::variables::irrelevant_variable_values()
            },
            Variable {
                id: background_variable_id.to_string(),
                variable_collection_id: DEFAULT_COLLECTION_ID.to_string(),
                values_by_mode: Some(VariableValueMap {
                    values_by_mode: HashMap::from([(
                        DEFAULT_COLLECTION_LIGHT_MODE_ID.to_string(),
                        VariableValue {
                            Value: Some(Value::Color(background_variable_value.clone())),
                            ..Default::default()
                        },
                    )]),
                    ..Default::default()
                })
                .into(),
                ..testing::variables::irrelevant_variable_values()
            },
        ];

        resolve_variables(
            &testing::variable_map::default_variable_map_with_variables(variables),
            &DesignTokensAndVariables {
                variable_source: VariableSource::Remote,
                collection_name: None,
                variable_mode: VariableMode::named(LIGHT_MODE_NAME),
            },
            None,
            &mut root_view,
        )
        .unwrap();

        assert_eq!(root_view.style().font_weight, font_weight_variable_value);
        assert_eq!(
            root_view.style().background[0],
            Background::Solid(background_variable_value.clone().into())
        );
        // Child 1
        assert_eq!(
            root_view.children()[0].style().background[0],
            Background::Solid(background_variable_value.into())
        );
        // Child 2
        assert_eq!(root_view.children()[1].style().font_size, font_size_variable_value);
    }

    #[test]
    #[tracing::instrument(skip_all)]
    fn resolve_variables_with_missing_values_uses_fallback() {
        let font_weight_variable_id = "font_weight_id";
        let background_variable_id = "background_variable_id";

        let mut root_view = create_builder("root_view")
            .style(Style {
                font_weight: 15.0,
                background: vec![Background::Solid(DcColor::green().into())],
                ..Default::default()
            })
            .variable_bindings(vec![
                VariableBinding {
                    var_id: font_weight_variable_id.to_string(),
                    target_field: BindingTarget::FontWeight,
                },
                VariableBinding {
                    var_id: background_variable_id.to_string(),
                    target_field: BindingTarget::BackgroundColor(0),
                },
            ])
            .build();

        // No variables
        let variables = vec![];

        resolve_variables(
            &testing::variable_map::default_variable_map_with_variables(variables),
            &DesignTokensAndVariables {
                variable_source: VariableSource::Remote,
                collection_name: None,
                variable_mode: VariableMode::named(LIGHT_MODE_NAME),
            },
            None,
            &mut root_view,
        )
        .unwrap();

        assert_eq!(root_view.style().font_weight, 15.0);
        assert_eq!(root_view.style().background[0], Background::Solid(DcColor::green().into()));
    }

    #[test]
    #[tracing::instrument(skip_all)]
    fn resolves_all_values_in_provided_view_with_requested_mode() {
        let font_weight_variable_id = "font_weight_id";
        let font_weight_light_variable_value = 20.0;
        let font_weight_dark_variable_value = 40.0;
        let background_variable_id = "background_variable_id";
        let background_light_variable_value = DcColor::hot_pink();
        let background_dark_variable_value = DcColor::magenta();

        // Helper to create a fresh template view since SquooshViewBuilder/View
        // might not be cloneable
        let create_root = || {
            create_builder("root_view")
                .style(Style {
                    font_weight: 15.0,
                    background: vec![Background::Solid(DcColor::green().into())],
                    ..Default::default()
                })
                .variable_bindings(vec![
                    VariableBinding {
                        var_id: font_weight_variable_id.to_string(),
                        target_field: BindingTarget::FontWeight,
                    },
                    VariableBinding {
                        var_id: background_variable_id.to_string(),
                        target_field: BindingTarget::BackgroundColor(0),
                    },
                ])
                .build()
        };

        let variables = vec![
            Variable {
                id: font_weight_variable_id.to_string(),
                variable_collection_id: DEFAULT_COLLECTION_ID.to_string(),
                values_by_mode: Some(VariableValueMap {
                    values_by_mode: HashMap::from([
                        (
                            DEFAULT_COLLECTION_LIGHT_MODE_ID.to_string(),
                            VariableValue {
                                Value: Some(Value::Number(font_weight_light_variable_value)),
                                ..Default::default()
                            },
                        ),
                        (
                            DEFAULT_COLLECTION_DARK_MODE_ID.to_string(),
                            VariableValue {
                                Value: Some(Value::Number(font_weight_dark_variable_value)),
                                ..Default::default()
                            },
                        ),
                    ]),
                    ..Default::default()
                })
                .into(),
                ..testing::variables::irrelevant_variable_values()
            },
            Variable {
                id: background_variable_id.to_string(),
                variable_collection_id: DEFAULT_COLLECTION_ID.to_string(),
                values_by_mode: Some(VariableValueMap {
                    values_by_mode: HashMap::from([
                        (
                            DEFAULT_COLLECTION_LIGHT_MODE_ID.to_string(),
                            VariableValue {
                                Value: Some(Value::Color(background_light_variable_value.clone())),
                                ..Default::default()
                            },
                        ),
                        (
                            DEFAULT_COLLECTION_DARK_MODE_ID.to_string(),
                            VariableValue {
                                Value: Some(Value::Color(background_dark_variable_value.clone())),
                                ..Default::default()
                            },
                        ),
                    ]),
                    ..Default::default()
                })
                .into(),
                ..testing::variables::irrelevant_variable_values()
            },
        ];

        let mut dark_value_resolution_root = create_root();
        let mut light_value_resolution_root = create_root();

        resolve_variables(
            &testing::variable_map::default_variable_map_with_variables(variables.clone()),
            &DesignTokensAndVariables {
                variable_source: VariableSource::Remote,
                collection_name: None,
                variable_mode: VariableMode::named(LIGHT_MODE_NAME),
            },
            None,
            &mut light_value_resolution_root,
        )
        .unwrap();

        resolve_variables(
            &testing::variable_map::default_variable_map_with_variables(variables),
            &DesignTokensAndVariables {
                variable_source: VariableSource::Remote,
                collection_name: None,
                variable_mode: VariableMode::named(DARK_MODE_NAME),
            },
            None,
            &mut dark_value_resolution_root,
        )
        .unwrap();

        // Check Light Mode
        assert_eq!(
            light_value_resolution_root.style().font_weight,
            font_weight_light_variable_value
        );
        assert_eq!(
            light_value_resolution_root.style().background[0],
            Background::Solid(background_light_variable_value.into())
        );

        // Check Dark Mode
        assert_eq!(dark_value_resolution_root.style().font_weight, font_weight_dark_variable_value);
        assert_eq!(
            dark_value_resolution_root.style().background[0],
            Background::Solid(background_dark_variable_value.into())
        );
    }

    #[test]
    fn test_resolve_variables_with_local_collection() {
        let background_variable_id = "background_variable_id";
        let mut root_view = create_builder("root_view")
            .style(Style {
                background: vec![Background::Solid(DcColor::green().into())],
                ..Default::default()
            })
            .variable_bindings(vec![VariableBinding {
                var_id: background_variable_id.to_string(),
                target_field: BindingTarget::BackgroundColor(0),
            }])
            .build();

        let local_collection =
            LocalVariableCollection { primary: DcColor::red(), ..Default::default() };
        let variables = vec![Variable {
            id: background_variable_id.to_string(),
            name: "primary".to_string(),
            ..testing::variables::irrelevant_variable_values()
        }];
        resolve_variables(
            &testing::variable_map::default_variable_map_with_variables(variables),
            &DesignTokensAndVariables {
                variable_source: VariableSource::Local,
                collection_name: None,
                variable_mode: VariableMode::named(LIGHT_MODE_NAME),
            },
            Some(local_collection),
            &mut root_view,
        )
        .unwrap();

        assert_eq!(root_view.style().background[0], Background::Solid(DcColor::red().into()));
    }

    #[test]
    fn test_resolve_variables_with_local_collection_missing_variable() {
        let background_variable_id = "background_variable_id";
        let mut root_view = create_builder("root_view")
            .style(Style {
                background: vec![Background::Solid(DcColor::green().into())],
                ..Default::default()
            })
            .variable_bindings(vec![VariableBinding {
                var_id: background_variable_id.to_string(),
                target_field: BindingTarget::BackgroundColor(0),
            }])
            .build();

        let local_collection = LocalVariableCollection { ..Default::default() };
        let variables = vec![Variable {
            id: background_variable_id.to_string(),
            name: "a_variable_that_does_not_exist".to_string(),
            ..testing::variables::irrelevant_variable_values()
        }];
        resolve_variables(
            &testing::variable_map::default_variable_map_with_variables(variables),
            &DesignTokensAndVariables {
                variable_source: VariableSource::Local,
                collection_name: None,
                variable_mode: VariableMode::named(LIGHT_MODE_NAME),
            },
            Some(local_collection),
            &mut root_view,
        )
        .unwrap();

        // Fallback to hot pink as per implementation logic for missing local var
        assert_eq!(root_view.style().background[0], Background::Solid(DcColor::hot_pink().into()));
    }
    #[test]
    fn resolve_variables_in_subtree_takes_the_modes_of_the_views_above() {
        let font_weight_variable_id = "font_weight_id";
        let variables = vec![Variable {
            id: font_weight_variable_id.to_string(),
            variable_collection_id: DEFAULT_COLLECTION_ID.to_string(),
            values_by_mode: Some(VariableValueMap {
                values_by_mode: HashMap::from([
                    (
                        DEFAULT_COLLECTION_LIGHT_MODE_ID.to_string(),
                        VariableValue { Value: Some(Value::Number(20.0)), ..Default::default() },
                    ),
                    (
                        DEFAULT_COLLECTION_DARK_MODE_ID.to_string(),
                        VariableValue { Value: Some(Value::Number(40.0)), ..Default::default() },
                    ),
                ]),
                ..Default::default()
            })
            .into(),
            ..testing::variables::irrelevant_variable_values()
        }];
        let variable_map = testing::variable_map::default_variable_map_with_variables(variables);
        let tokens = DesignTokensAndVariables {
            variable_source: VariableSource::Remote,
            collection_name: None,
            variable_mode: VariableMode::Default,
        };
        let child = || {
            create_builder("child")
                .style(Style { font_weight: 15.0, ..Default::default() })
                .variable_bindings(vec![VariableBinding {
                    var_id: font_weight_variable_id.to_string(),
                    target_field: BindingTarget::FontWeight,
                }])
                .build()
        };
        // a frame in the dark mode of the collection, with the child in it
        let dark = HashMap::from([(
            DEFAULT_COLLECTION_ID.to_string(),
            DEFAULT_COLLECTION_DARK_MODE_ID.to_string(),
        )]);
        let mut root_view = create_builder("root_view")
            .explicit_variable_modes(dark.clone())
            .children(vec![child()])
            .build();
        resolve_variables(&variable_map, &tokens, None, &mut root_view).unwrap();
        let in_the_tree = root_view.children()[0].style().font_weight;
        assert_eq!(in_the_tree, 40.0, "the child takes the mode of the frame it is in");

        // the child alone, with the modes of the views above it
        let mut alone = child();
        resolve_variables_in_subtree(&variable_map, &tokens, None, &dark, &mut alone).unwrap();
        assert_eq!(alone.style().font_weight, in_the_tree, "as in the whole tree");

        let mut without = child();
        resolve_variables_in_subtree(&variable_map, &tokens, None, &HashMap::new(), &mut without)
            .unwrap();
        assert_eq!(without.style().font_weight, 20.0, "no mode above: the default mode");
    }
}
