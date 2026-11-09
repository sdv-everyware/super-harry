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

#[cfg(test)]
pub(crate) mod variable_map {
    use dc_bundle::variable::{Collection, Mode, Variable, VariableMap};
    use std::collections::HashMap;

    pub const DEFAULT_COLLECTION_ID: &str = "default_collection_id";
    pub const DEFAULT_COLLECTION_NAME: &str = "default_collection";

    pub const OVERRIDE_COLLECTION_ID: &str = "override_collection_id";
    pub const OVERRIDE_COLLECTION_NAME: &str = "override_collection";

    pub const DEFAULT_COLLECTION_LIGHT_MODE_ID: &str = "default_collection_light_mode_id";
    pub const DEFAULT_COLLECTION_DARK_MODE_ID: &str = "default_collection_dark_mode_id";
    pub const DEFAULT_COLLECTION_DEFAULT_MODE_ID: &str = DEFAULT_COLLECTION_LIGHT_MODE_ID;

    pub const OVERRIDE_COLLECTION_LIGHT_MODE_ID: &str = "override_collection_light_mode_id";
    pub const OVERRIDE_COLLECTION_DARK_MODE_ID: &str = "override_collection_dark_mode_id";
    pub const OVERRIDE_COLLECTION_DEFAULT_MODE_ID: &str = OVERRIDE_COLLECTION_DARK_MODE_ID;

    pub const LIGHT_MODE_NAME: &str = "Light";
    pub const DARK_MODE_NAME: &str = "Dark";

    pub fn default_variable_map() -> VariableMap {
        VariableMap {
            collection_ids_by_name: HashMap::from([
                (DEFAULT_COLLECTION_NAME.to_string(), DEFAULT_COLLECTION_ID.to_string()),
                (OVERRIDE_COLLECTION_NAME.to_string(), OVERRIDE_COLLECTION_ID.to_string()),
            ]),
            collections_by_id: HashMap::from([
                (
                    DEFAULT_COLLECTION_ID.to_string(),
                    Collection {
                        id: DEFAULT_COLLECTION_ID.to_string(),
                        name: DEFAULT_COLLECTION_NAME.to_string(),
                        default_mode_id: DEFAULT_COLLECTION_DEFAULT_MODE_ID.to_string(),
                        mode_name_hash: HashMap::from([
                            (
                                LIGHT_MODE_NAME.to_string(),
                                DEFAULT_COLLECTION_LIGHT_MODE_ID.to_string(),
                            ),
                            (
                                DARK_MODE_NAME.to_string(),
                                DEFAULT_COLLECTION_DARK_MODE_ID.to_string(),
                            ),
                        ]),
                        mode_id_hash: HashMap::from([
                            (
                                DEFAULT_COLLECTION_LIGHT_MODE_ID.to_string(),
                                Mode {
                                    id: DEFAULT_COLLECTION_LIGHT_MODE_ID.to_string(),
                                    name: LIGHT_MODE_NAME.to_string(),
                                    ..Default::default()
                                },
                            ),
                            (
                                DEFAULT_COLLECTION_DARK_MODE_ID.to_string(),
                                Mode {
                                    id: DEFAULT_COLLECTION_DARK_MODE_ID.to_string(),
                                    name: DARK_MODE_NAME.to_string(),
                                    ..Default::default()
                                },
                            ),
                        ]),
                        ..Default::default()
                    },
                ),
                (
                    OVERRIDE_COLLECTION_ID.to_string(),
                    Collection {
                        id: OVERRIDE_COLLECTION_ID.to_string(),
                        name: OVERRIDE_COLLECTION_NAME.to_string(),
                        default_mode_id: OVERRIDE_COLLECTION_DEFAULT_MODE_ID.to_string(),
                        mode_name_hash: HashMap::from([
                            (
                                LIGHT_MODE_NAME.to_string(),
                                OVERRIDE_COLLECTION_LIGHT_MODE_ID.to_string(),
                            ),
                            (
                                DARK_MODE_NAME.to_string(),
                                OVERRIDE_COLLECTION_DARK_MODE_ID.to_string(),
                            ),
                        ]),
                        mode_id_hash: HashMap::from([
                            (
                                OVERRIDE_COLLECTION_LIGHT_MODE_ID.to_string(),
                                Mode {
                                    id: OVERRIDE_COLLECTION_LIGHT_MODE_ID.to_string(),
                                    name: LIGHT_MODE_NAME.to_string(),
                                    ..Default::default()
                                },
                            ),
                            (
                                OVERRIDE_COLLECTION_DARK_MODE_ID.to_string(),
                                Mode {
                                    id: OVERRIDE_COLLECTION_DARK_MODE_ID.to_string(),
                                    name: DARK_MODE_NAME.to_string(),
                                    ..Default::default()
                                },
                            ),
                        ]),
                        ..Default::default()
                    },
                ),
            ]),
            // Variables left empty as they should be defined per test.
            variable_name_id_maps_by_cid: HashMap::new(),
            variables_by_id: HashMap::new(),
            ..Default::default()
        }
    }

    pub fn default_variable_map_with_variables(variables: Vec<Variable>) -> VariableMap {
        let mut variable_map = default_variable_map();
        for variable in variables {
            let variable_name_map = variable_map
                .variable_name_id_maps_by_cid
                .entry(variable.variable_collection_id.clone())
                .or_default();
            variable_name_map.m.insert(variable.name.clone(), variable.id.clone());
            variable_map.variables_by_id.insert(variable.id.clone(), variable);
        }
        variable_map
    }
}

#[cfg(test)]
pub(crate) mod variables {
    use dc_bundle::variable::variable::{VariableType, VariableValueMap};
    use dc_bundle::variable::Variable;
    use std::collections::HashMap;

    /// Creates a variable with some redundant data, just to not have to redefine fields every
    /// time a variable is constructed.
    pub fn irrelevant_variable_values() -> Variable {
        Variable {
            id: String::from("PLACEHOLDER: DO NOT RELY ON THIS VALUE"),
            name: String::from("PLACEHOLDER: DO NOT RELY ON THIS VALUE"),
            remote: false,
            key: String::from("PLACEHOLDER: DO NOT RELY ON THIS VALUE"),
            variable_collection_id: String::from("PLACEHOLDER: DO NOT RELY ON THIS VALUE"),
            var_type: VariableType::VARIABLE_TYPE_NUMBER.into(),
            values_by_mode: Some(VariableValueMap {
                values_by_mode: HashMap::new(),
                ..Default::default()
            })
            .into(),
            ..Default::default()
        }
    }
}

#[cfg(test)]
pub(crate) mod styles {}
