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

use dc_bundle::variable::{Collection, Variable, VariableValue};
use har_platform_api::error::Error;

use crate::design_tokens_and_variables::variable_resolution::VariableResolutionInfo;

/// Given current application resolution info for a variable, resolve the variable
/// value using a hierarchy of collections and modes.
#[tracing::instrument(skip_all)]
pub fn get_variable_value<'a>(
    resolution_info: &VariableResolutionInfo<'a>,
    variable: &'a Variable,
) -> Result<&'a VariableValue, Error> {
    // Use the current Collection override (if variable has a value in it).
    if let Some(collection_name) = resolution_info.collection_name {
        // Resolves value if variable exists in the collection.
        if let Some(variable_value) =
            variable_value_in_collection(resolution_info, collection_name, variable)
        {
            return Ok(variable_value);
        }

        // If there are other variables, matching by name in the override-collection, they are
        // used instead.
        if let Some(variable_id_in_collection) = resolution_info
            .variable_map
            .variable_name_id_maps_by_cid
            .get(&collection_name.id)
            .and_then(|variable_map| variable_map.m.get(&variable.name))
        {
            if let Some(variable_in_collection) =
                resolution_info.variable_map.variables_by_id.get(variable_id_in_collection)
            {
                if let Some(variable_value) = variable_value_in_collection(
                    resolution_info,
                    collection_name,
                    variable_in_collection,
                ) {
                    return Ok(variable_value);
                }
            }
        }
    }

    // If value was not found through collection override, fall back to collection defined on
    // variable.
    if let Some(collection) =
        resolution_info.variable_map.collections_by_id.get(&variable.variable_collection_id)
    {
        if let Some(variable_value) =
            variable_value_in_collection(resolution_info, collection, variable)
        {
            return Ok(variable_value);
        }
    }

    Err(Error::from(format!(
        "Unable to resolve value for variable \"{}\",
    this should only happen if figma doc is invalid or missing data",
        variable.name
    )))
}

/// Resolves the value for a variable in a given collection, or None if it could not be resolved.
/// NOTE: Mode Overrides for a collection are intended for temporary adjustments in Figma, and hence
/// will not be included in the ResolutionInfo if there is an application mode set.
#[tracing::instrument(skip_all)]
fn variable_value_in_collection<'a>(
    resolution_info: &VariableResolutionInfo<'a>,
    collection: &'a Collection,
    variable: &'a Variable,
) -> Option<&'a VariableValue> {
    // If there is a mode override for the collection, see if there is a variable value for it.
    if let Some(mode_override_id) = resolution_info.variable_mode_overrides.get(&collection.id) {
        if let Some(variable_value_map) = variable.values_by_mode.as_ref() {
            if let Some(variable_value) = variable_value_map.values_by_mode.get(mode_override_id) {
                return Some(variable_value);
            }
        }
    }

    // Check if variable has a value for the current app mode.
    if let Some(mode_id) = collection.mode_name_hash.get(resolution_info.variable_mode.name()) {
        if let Some(variable_value_map) = variable.values_by_mode.as_ref() {
            if let Some(variable_value) = variable_value_map.values_by_mode.get(mode_id) {
                return Some(variable_value);
            }
        }
    }

    // Fall back to collection default mode if value was not found already.
    if let Some(variable_value_map) = variable.values_by_mode.as_ref() {
        if let Some(variable_value) =
            variable_value_map.values_by_mode.get(&collection.default_mode_id)
        {
            return Some(variable_value);
        }
    }

    // The Variable does not have a value in provided collection.
    None
}

#[cfg(test)]
mod variable_value_resolution_test {
    use std::collections::HashMap;

    use crate::design_tokens_and_variables::testing;
    use crate::design_tokens_and_variables::testing::variable_map::DARK_MODE_NAME;
    use crate::design_tokens_and_variables::testing::variable_map::DEFAULT_COLLECTION_DARK_MODE_ID;
    use crate::design_tokens_and_variables::testing::variable_map::DEFAULT_COLLECTION_DEFAULT_MODE_ID;
    use crate::design_tokens_and_variables::testing::variable_map::DEFAULT_COLLECTION_ID;
    use crate::design_tokens_and_variables::testing::variable_map::DEFAULT_COLLECTION_LIGHT_MODE_ID;
    use crate::design_tokens_and_variables::testing::variable_map::LIGHT_MODE_NAME;
    use dc_bundle::variable::variable::VariableValueMap;
    use dc_bundle::variable::variable_value::Value;

    use super::*;
    use crate::design_tokens_and_variables::testing::variable_map::OVERRIDE_COLLECTION_ID;
    use crate::design_tokens_and_variables::testing::variable_map::OVERRIDE_COLLECTION_LIGHT_MODE_ID;
    use crate::design_tokens_and_variables::VariableMode;
    use crate::design_tokens_and_variables::VariableMode::Default;

    #[test]
    fn get_variable_value_with_default_settings_resolves_value() {
        let variable_id = "variable_id";
        let variable_name = "variable_name";
        let variable = Variable {
            id: variable_id.to_string(),
            name: variable_name.to_string(),
            variable_collection_id: DEFAULT_COLLECTION_ID.to_string(),
            values_by_mode: Some(VariableValueMap {
                values_by_mode: HashMap::from([(
                    DEFAULT_COLLECTION_DEFAULT_MODE_ID.to_string(),
                    VariableValue {
                        Value: Some(Value::Text("Default Mode Value".to_string())),
                        special_fields: std::default::Default::default(),
                    },
                )]),
                special_fields: std::default::Default::default(),
            })
            .into(),
            ..testing::variables::irrelevant_variable_values()
        };
        let resolution_info = VariableResolutionInfo {
            collection_name: None,
            variable_mode: &Default,
            variable_mode_overrides: HashMap::new(),
            variable_map: &testing::variable_map::default_variable_map_with_variables(vec![
                variable,
            ]),
            local_variable_collection: None,
        };
        let Some(variable_reference) =
            resolution_info.variable_map.variables_by_id.get(variable_id)
        else {
            panic!("Failed to read variable from variable map");
        };

        let variable_value = get_variable_value(&resolution_info, variable_reference)
            .expect("Error was returned from get_variable_value");

        let VariableValue { Value: Some(Value::Text(text_content)), .. } = variable_value else {
            panic!("Variable value returned was not Text format");
        };

        assert_eq!(text_content, &"Default Mode Value".to_string());
    }

    #[test]
    fn get_variable_value_with_mode_set_resolves_mode_value() {
        let variable_id = "variable_id";
        let variable_name = "variable_name";
        let variable = Variable {
            id: variable_id.to_string(),
            name: variable_name.to_string(),
            variable_collection_id: DEFAULT_COLLECTION_ID.to_string(),
            values_by_mode: Some(VariableValueMap {
                values_by_mode: HashMap::from([(
                    DEFAULT_COLLECTION_DARK_MODE_ID.to_string(),
                    VariableValue {
                        Value: Some(Value::Text("Dark Mode Value".to_string())),
                        special_fields: std::default::Default::default(),
                    },
                )]),
                special_fields: std::default::Default::default(),
            })
            .into(),
            ..testing::variables::irrelevant_variable_values()
        };
        let resolution_info = VariableResolutionInfo {
            collection_name: None,
            variable_mode: &VariableMode::named(DARK_MODE_NAME),
            variable_mode_overrides: HashMap::new(),
            variable_map: &testing::variable_map::default_variable_map_with_variables(vec![
                variable,
            ]),
            local_variable_collection: None,
        };
        let Some(variable_reference) =
            resolution_info.variable_map.variables_by_id.get(variable_id)
        else {
            panic!("Failed to read variable from variable map");
        };

        let variable_value = get_variable_value(&resolution_info, variable_reference)
            .expect("Error was returned from get_variable_value");

        let VariableValue { Value: Some(Value::Text(text_content)), .. } = variable_value else {
            panic!("Variable value returned was not Text format");
        };

        assert_eq!(text_content, &"Dark Mode Value".to_string());
    }

    #[test]
    fn get_variable_value_with_no_value_defined_for_mode_returns_error() {
        let variable_id = "variable_id";
        let variable_name = "variable_name";
        let variable = Variable {
            id: variable_id.to_string(),
            name: variable_name.to_string(),
            variable_collection_id: DEFAULT_COLLECTION_ID.to_string(),
            values_by_mode: Some(VariableValueMap {
                values_by_mode: HashMap::from([(
                    DEFAULT_COLLECTION_DARK_MODE_ID.to_string(),
                    VariableValue {
                        Value: Some(Value::Text("Dark Mode Value".to_string())),
                        special_fields: std::default::Default::default(),
                    },
                )]),
                special_fields: std::default::Default::default(),
            })
            .into(),
            ..testing::variables::irrelevant_variable_values()
        };
        let resolution_info = VariableResolutionInfo {
            collection_name: None,
            variable_mode: &VariableMode::named(LIGHT_MODE_NAME),
            variable_mode_overrides: HashMap::new(),
            variable_map: &testing::variable_map::default_variable_map_with_variables(vec![
                variable,
            ]),
            local_variable_collection: None,
        };
        let Some(variable_reference) =
            resolution_info.variable_map.variables_by_id.get(variable_id)
        else {
            panic!("Failed to read variable from variable map");
        };

        let result = get_variable_value(&resolution_info, variable_reference);

        assert!(result.is_err());
    }

    #[test]
    fn get_variable_value_missing_value_in_collection_finds_other_variable_with_matching_name() {
        let variable_id_1 = "variable_id_1";
        let variable_id_2 = "variable_id_2";
        let variable_name = "variable_name";
        let variable_1 = Variable {
            id: variable_id_1.to_string(),
            name: variable_name.to_string(),
            variable_collection_id: DEFAULT_COLLECTION_ID.to_string(),
            values_by_mode: Some(VariableValueMap {
                values_by_mode: HashMap::from([(
                    DEFAULT_COLLECTION_LIGHT_MODE_ID.to_string(),
                    VariableValue {
                        Value: Some(Value::Text("Variable 1 Value".to_string())),
                        special_fields: std::default::Default::default(),
                    },
                )]),
                special_fields: std::default::Default::default(),
            })
            .into(),
            ..testing::variables::irrelevant_variable_values()
        };
        let variable_2 = Variable {
            id: variable_id_2.to_string(),
            name: variable_name.to_string(),
            variable_collection_id: OVERRIDE_COLLECTION_ID.to_string(),
            values_by_mode: Some(VariableValueMap {
                values_by_mode: HashMap::from([(
                    OVERRIDE_COLLECTION_LIGHT_MODE_ID.to_string(),
                    VariableValue {
                        Value: Some(Value::Text("Variable 2 Value".to_string())),
                        special_fields: std::default::Default::default(),
                    },
                )]),
                special_fields: std::default::Default::default(),
            })
            .into(),
            ..testing::variables::irrelevant_variable_values()
        };
        let variable_map = testing::variable_map::default_variable_map_with_variables(vec![
            variable_1, variable_2,
        ]);
        let resolution_info = VariableResolutionInfo {
            collection_name: Some(
                variable_map
                    .collections_by_id
                    .get(OVERRIDE_COLLECTION_ID)
                    .expect("Failed to read collection"),
            ),
            variable_mode: &VariableMode::named(LIGHT_MODE_NAME),
            variable_mode_overrides: HashMap::new(),
            variable_map: &variable_map,
            local_variable_collection: None,
        };
        let Some(variable_1_reference) =
            resolution_info.variable_map.variables_by_id.get(variable_id_1)
        else {
            panic!("Failed to read variable from variable map");
        };

        let variable_value = get_variable_value(&resolution_info, variable_1_reference)
            .expect("Error was returned from get_variable_value");

        let VariableValue { Value: Some(Value::Text(text_content)), .. } = variable_value else {
            panic!("Variable value returned was not Text format");
        };

        assert_eq!(text_content, &"Variable 2 Value".to_string());
    }

    #[test]
    fn get_variable_value_missing_value_in_collection_fallback_to_default_collection() {
        let variable_id_1 = "variable_id_1";
        let variable_id_2 = "variable_id_2";
        let variable_name = "variable_name";
        let variable_1 = Variable {
            id: variable_id_1.to_string(),
            name: variable_name.to_string(),
            variable_collection_id: DEFAULT_COLLECTION_ID.to_string(),
            values_by_mode: Some(VariableValueMap {
                values_by_mode: HashMap::from([
                    (
                        DEFAULT_COLLECTION_LIGHT_MODE_ID.to_string(),
                        VariableValue {
                            Value: Some(Value::Text("Variable 1 Light Mode Value".to_string())),
                            special_fields: std::default::Default::default(),
                        },
                    ),
                    (
                        DEFAULT_COLLECTION_DARK_MODE_ID.to_string(),
                        VariableValue {
                            Value: Some(Value::Text("Variable 1 Dark Mode Value".to_string())),
                            special_fields: std::default::Default::default(),
                        },
                    ),
                ]),
                special_fields: std::default::Default::default(),
            })
            .into(),
            ..testing::variables::irrelevant_variable_values()
        };
        let variable_2 = Variable {
            id: variable_id_2.to_string(),
            name: variable_name.to_string(),
            variable_collection_id: OVERRIDE_COLLECTION_ID.to_string(),
            values_by_mode: Some(VariableValueMap {
                values_by_mode: HashMap::from([(
                    // NOTE: Variable 2 has no value for Dark mode in the override collection
                    OVERRIDE_COLLECTION_LIGHT_MODE_ID.to_string(),
                    VariableValue {
                        Value: Some(Value::Text("Variable 2 Value".to_string())),
                        special_fields: std::default::Default::default(),
                    },
                )]),
                special_fields: std::default::Default::default(),
            })
            .into(),
            ..testing::variables::irrelevant_variable_values()
        };
        let variable_map = testing::variable_map::default_variable_map_with_variables(vec![
            variable_1, variable_2,
        ]);
        let resolution_info = VariableResolutionInfo {
            collection_name: Some(
                variable_map
                    .collections_by_id
                    .get(OVERRIDE_COLLECTION_ID)
                    .expect("Failed to read collection"),
            ),
            variable_mode: &VariableMode::named(DARK_MODE_NAME),
            variable_mode_overrides: HashMap::new(),
            variable_map: &variable_map,
            local_variable_collection: None,
        };
        let Some(variable_1_reference) =
            resolution_info.variable_map.variables_by_id.get(variable_id_1)
        else {
            panic!("Failed to read variable from variable map");
        };

        let variable_value = get_variable_value(&resolution_info, variable_1_reference)
            .expect("Error was returned from get_variable_value");

        let VariableValue { Value: Some(Value::Text(text_content)), .. } = variable_value else {
            panic!("Variable value returned was not Text format");
        };

        assert_eq!(text_content, &"Variable 1 Dark Mode Value".to_string());
    }

    #[test]
    fn get_variable_value_returns_value_based_on_mode() {
        let variable_id = "variable_id";
        let variable_name = "variable_name";
        let variable = Variable {
            id: variable_id.to_string(),
            name: variable_name.to_string(),
            variable_collection_id: DEFAULT_COLLECTION_ID.to_string(),
            values_by_mode: Some(VariableValueMap {
                values_by_mode: HashMap::from([
                    (
                        DEFAULT_COLLECTION_LIGHT_MODE_ID.to_string(),
                        VariableValue {
                            Value: Some(Value::Text("Light Mode Value".to_string())),
                            special_fields: std::default::Default::default(),
                        },
                    ),
                    (
                        DEFAULT_COLLECTION_DARK_MODE_ID.to_string(),
                        VariableValue {
                            Value: Some(Value::Text("Dark Mode Value".to_string())),
                            special_fields: std::default::Default::default(),
                        },
                    ),
                ]),
                special_fields: std::default::Default::default(),
            })
            .into(),
            ..testing::variables::irrelevant_variable_values()
        };
        let resolution_info = VariableResolutionInfo {
            collection_name: None,
            variable_mode: &VariableMode::named(DARK_MODE_NAME),
            variable_mode_overrides: HashMap::new(),
            variable_map: &testing::variable_map::default_variable_map_with_variables(vec![
                variable,
            ]),
            local_variable_collection: None,
        };
        let Some(variable_reference) =
            resolution_info.variable_map.variables_by_id.get(variable_id)
        else {
            panic!("Failed to read variable from variable map");
        };

        let variable_value = get_variable_value(&resolution_info, variable_reference)
            .expect("Error was returned from get_variable_value");

        let VariableValue { Value: Some(Value::Text(text_content)), .. } = variable_value else {
            panic!("Variable value returned was not Text format");
        };

        assert_eq!(text_content, &"Dark Mode Value".to_string());
    }

    #[test]
    fn get_variable_value_with_mode_override_uses_override_as_selected_mode() {
        let variable_id = "variable_id";
        let variable_name = "variable_name";
        let variable = Variable {
            id: variable_id.to_string(),
            name: variable_name.to_string(),
            variable_collection_id: DEFAULT_COLLECTION_ID.to_string(),
            values_by_mode: Some(VariableValueMap {
                values_by_mode: HashMap::from([
                    (
                        DEFAULT_COLLECTION_LIGHT_MODE_ID.to_string(),
                        VariableValue {
                            Value: Some(Value::Text("Light Mode Value".to_string())),
                            special_fields: std::default::Default::default(),
                        },
                    ),
                    (
                        DEFAULT_COLLECTION_DARK_MODE_ID.to_string(),
                        VariableValue {
                            Value: Some(Value::Text("Dark Mode Value".to_string())),
                            special_fields: std::default::Default::default(),
                        },
                    ),
                ]),
                special_fields: std::default::Default::default(),
            })
            .into(),
            ..testing::variables::irrelevant_variable_values()
        };
        let resolution_info = VariableResolutionInfo {
            collection_name: None,
            variable_mode: &VariableMode::named(DARK_MODE_NAME),
            variable_mode_overrides: HashMap::from([(
                DEFAULT_COLLECTION_ID.to_string(),
                DEFAULT_COLLECTION_LIGHT_MODE_ID.to_string(),
            )]),
            variable_map: &testing::variable_map::default_variable_map_with_variables(vec![
                variable,
            ]),
            local_variable_collection: None,
        };
        let Some(variable_reference) =
            resolution_info.variable_map.variables_by_id.get(variable_id)
        else {
            panic!("Failed to read variable from variable map");
        };

        let variable_value = get_variable_value(&resolution_info, variable_reference)
            .expect("Error was returned from get_variable_value");

        let VariableValue { Value: Some(Value::Text(text_content)), .. } = variable_value else {
            panic!("Variable value returned was not Text format");
        };

        assert_eq!(text_content, &"Light Mode Value".to_string());
    }
}
