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

/// Type alias for the name of a collection of variable values.
pub type CollectionName = String;

/// Enum representing the mode of a variable.
#[derive(Debug, Clone, Hash, PartialEq)]
pub enum VariableMode {
    /// Default mode.
    Default,
    /// For material theme defaults, this will use the names "Dark" and "Light"
    Named(String),
}

impl VariableMode {
    /// Creates a named VariableMode.
    pub fn named<S>(name: S) -> Self
    where
        S: Into<String>,
    {
        VariableMode::Named(name.into())
    }

    /// Returns the name of the variable mode.
    pub fn name(&self) -> &str {
        match self {
            // Note: "Default" generally won't exist in colormode definitions,
            // hence fallback (default) will be used in resolution. If there is
            // a "Default" mode, this will be used.
            VariableMode::Default => "Default",
            VariableMode::Named(name) => name.as_str(),
        }
    }
}

/// Enum representing the source of the variables.
#[derive(Debug, Clone, Hash, PartialEq)]
pub enum VariableSource {
    /// Use remote variables from the design file.
    Remote,
    /// Use the local variable collection.
    Local,
}

/// Structure representing the current state of Design Tokens & Variables.
#[derive(Debug, Clone, PartialEq)]
pub struct DesignTokensAndVariables {
    /// Source of the variables, remote from figma file or local collection.
    pub variable_source: VariableSource,

    /// Collection/theme to use in the application. If not specified variable defaults are used.
    pub collection_name: Option<CollectionName>,

    /// Mode to use in the application.
    pub variable_mode: VariableMode,

    /// Color tokens map overrides.
    pub color_tokens: std::collections::HashMap<String, dc_bundle::color::Color>,
}

impl Default for DesignTokensAndVariables {
    fn default() -> Self {
        DesignTokensAndVariables {
            variable_source: VariableSource::Remote,
            collection_name: None,
            variable_mode: VariableMode::Default,
            color_tokens: std::collections::HashMap::new(),
        }
    }
}

/// Trait to implement for Ui Models that support theming.
pub trait DesignTokensAndVariablesProvider {
    /// Returns the current DesignTokensAndVariables state.
    fn get_design_tokens_and_variables(&self) -> Option<&DesignTokensAndVariables> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_variable_mode_named() {
        assert_eq!(VariableMode::named("test"), VariableMode::Named("test".to_string()));
    }

    #[test]
    fn test_variable_mode_name() {
        assert_eq!(VariableMode::Default.name(), "Default");
        assert_eq!(VariableMode::Named("test".to_string()).name(), "test");
    }

    #[test]
    fn test_design_tokens_and_variables_default() {
        let dt = DesignTokensAndVariables::default();
        assert_eq!(dt.collection_name, None);
        assert_eq!(dt.variable_mode, VariableMode::Default);
    }

    struct TestProvider;
    impl DesignTokensAndVariablesProvider for TestProvider {}

    #[test]
    fn test_design_tokens_and_variables_provider() {
        let provider = TestProvider;
        assert_eq!(provider.get_design_tokens_and_variables(), None);
    }
}
