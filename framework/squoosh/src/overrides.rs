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

use crate::drawable::drawable::Drawable;
use crate::drawable::style_bindings::VariableBinding;
use crate::drawable::style_override::StyleOverride;
use customizations::AnimationOverride;
use std::collections::HashMap;
use std::sync::Arc;

/// Represents overrides applied to a component instance.
///
/// Mirrors the `ComponentOverrides` message in the DesignCompose protocol.
#[derive(Debug, Clone, Default)]
pub struct SquooshComponentOverrides {
    /// The overridden style, if any.
    pub style: Option<StyleOverride>,
    /// The overridden content (drawable), if any.
    pub drawable: Option<Drawable>,
    /// Variable bindings associated with these overrides.
    pub variable_bindings: Vec<VariableBinding>,
    /// Custom keyframe animation timelines extracted from this component override.
    pub custom_timeline: Option<Arc<dc_squoosh_animation::PropertyLookup>>,
    /// Base animation specification (duration, easing, etc.) or Matrix extracted from
    // the Figma design override.
    pub animation_override: Option<AnimationOverride>,
}

/// Metadata about the component that a view is an instance of.
///
/// Mirrors the `ComponentInfo` message in the DesignCompose protocol.
#[derive(Debug, Clone)]
pub struct SquooshComponentInfo {
    /// The ID of the component.
    pub id: String,
    /// The name of the component.
    pub name: String,
    /// The name of the component set (if this component is a variant).
    pub component_set_name: String,
    /// A map of descendant view names to their overrides.
    pub overrides_table: HashMap<String, SquooshComponentOverrides>,
}
