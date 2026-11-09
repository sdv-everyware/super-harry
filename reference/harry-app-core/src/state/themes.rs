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
use dc_bundle::color::Color;
use harry::design_tokens_and_variables::local_variable_collection::LocalVariableCollection;

/// Returns the default light theme.
pub fn light_theme() -> LocalVariableCollection {
    LocalVariableCollection {
        primary: Color { r: 26, g: 107, b: 81, a: 255, ..Default::default() },
        on_primary: Color { r: 255, g: 255, b: 255, a: 255, ..Default::default() },
        primary_container: Color { r: 166, g: 242, b: 210, a: 255, ..Default::default() },
        on_primary_container: Color { r: 0, g: 81, b: 59, a: 255, ..Default::default() },
        secondary: Color { r: 27, g: 107, b: 81, a: 255, ..Default::default() },
        on_secondary: Color { r: 255, g: 255, b: 255, a: 255, ..Default::default() },
        secondary_container: Color { r: 166, g: 242, b: 209, a: 255, ..Default::default() },
        on_secondary_container: Color { r: 0, g: 81, b: 59, a: 255, ..Default::default() },
        tertiary: Color { r: 63, g: 99, b: 117, a: 255, ..Default::default() },
        on_tertiary: Color { r: 255, g: 255, b: 255, a: 255, ..Default::default() },
        tertiary_container: Color { r: 194, g: 232, b: 253, a: 255, ..Default::default() },
        on_tertiary_container: Color { r: 38, g: 75, b: 92, a: 255, ..Default::default() },
        error: Color { r: 186, g: 26, b: 26, a: 255, ..Default::default() },
        on_error: Color { r: 255, g: 255, b: 255, a: 255, ..Default::default() },
        error_container: Color { r: 255, g: 218, b: 214, a: 255, ..Default::default() },
        on_error_container: Color { r: 147, g: 0, b: 10, a: 255, ..Default::default() },
        background: Color { r: 245, g: 251, b: 245, a: 255, ..Default::default() },
        on_background: Color { r: 23, g: 29, b: 26, a: 255, ..Default::default() },
        surface: Color { r: 245, g: 251, b: 245, a: 255, ..Default::default() },
        on_surface: Color { r: 23, g: 29, b: 26, a: 255, ..Default::default() },
        surface_variant: Color { r: 219, g: 229, b: 222, a: 255, ..Default::default() },
        on_surface_variant: Color { r: 64, g: 73, b: 68, a: 255, ..Default::default() },
        outline: Color { r: 112, g: 121, b: 116, a: 255, ..Default::default() },
        outline_variant: Color { r: 191, g: 201, b: 194, a: 255, ..Default::default() },
        scrim: Color { r: 0, g: 0, b: 0, a: 255, ..Default::default() },
        inverse_surface: Color { r: 44, g: 50, b: 46, a: 255, ..Default::default() },
        inverse_on_surface: Color { r: 236, g: 242, b: 237, a: 255, ..Default::default() },
        inverse_primary: Color { r: 138, g: 214, b: 182, a: 255, ..Default::default() },
        surface_dim: Color { r: 214, g: 219, b: 214, a: 255, ..Default::default() },
        surface_bright: Color { r: 245, g: 251, b: 245, a: 255, ..Default::default() },
        surface_container_lowest: Color { r: 255, g: 255, b: 255, a: 255, ..Default::default() },
        surface_container_low: Color { r: 239, g: 245, b: 240, a: 255, ..Default::default() },
        surface_container: Color { r: 233, g: 239, b: 234, a: 255, ..Default::default() },
        surface_container_high: Color { r: 228, g: 234, b: 228, a: 255, ..Default::default() },
        surface_container_highest: Color { r: 222, g: 228, b: 223, a: 255, ..Default::default() },
        ..LocalVariableCollection::default()
    }
}

/// Returns the default dark theme.
pub fn dark_theme() -> LocalVariableCollection {
    LocalVariableCollection {
        primary: Color { r: 138, g: 214, b: 182, a: 255, ..Default::default() },
        on_primary: Color { r: 0, g: 56, b: 40, a: 255, ..Default::default() },
        primary_container: Color { r: 0, g: 81, b: 59, a: 255, ..Default::default() },
        on_primary_container: Color { r: 166, g: 242, b: 210, a: 255, ..Default::default() },
        secondary: Color { r: 139, g: 214, b: 182, a: 255, ..Default::default() },
        on_secondary: Color { r: 0, g: 56, b: 40, a: 255, ..Default::default() },
        secondary_container: Color { r: 0, g: 81, b: 59, a: 255, ..Default::default() },
        on_secondary_container: Color { r: 166, g: 242, b: 209, a: 255, ..Default::default() },
        tertiary: Color { r: 166, g: 204, b: 224, a: 255, ..Default::default() },
        on_tertiary: Color { r: 10, g: 53, b: 69, a: 255, ..Default::default() },
        tertiary_container: Color { r: 38, g: 75, b: 92, a: 255, ..Default::default() },
        on_tertiary_container: Color { r: 194, g: 232, b: 253, a: 255, ..Default::default() },
        error: Color { r: 255, g: 180, b: 171, a: 255, ..Default::default() },
        on_error: Color { r: 105, g: 0, b: 5, a: 255, ..Default::default() },
        error_container: Color { r: 147, g: 0, b: 10, a: 255, ..Default::default() },
        on_error_container: Color { r: 255, g: 218, b: 214, a: 255, ..Default::default() },
        background: Color { r: 15, g: 21, b: 18, a: 255, ..Default::default() },
        on_background: Color { r: 222, g: 228, b: 223, a: 255, ..Default::default() },
        surface: Color { r: 15, g: 21, b: 18, a: 255, ..Default::default() },
        on_surface: Color { r: 222, g: 228, b: 223, a: 255, ..Default::default() },
        surface_variant: Color { r: 64, g: 73, b: 68, a: 255, ..Default::default() },
        on_surface_variant: Color { r: 191, g: 201, b: 194, a: 255, ..Default::default() },
        outline: Color { r: 137, g: 147, b: 141, a: 255, ..Default::default() },
        outline_variant: Color { r: 64, g: 73, b: 68, a: 255, ..Default::default() },
        scrim: Color { r: 0, g: 0, b: 0, a: 255, ..Default::default() },
        inverse_surface: Color { r: 222, g: 228, b: 223, a: 255, ..Default::default() },
        inverse_on_surface: Color { r: 44, g: 50, b: 46, a: 255, ..Default::default() },
        inverse_primary: Color { r: 26, g: 107, b: 81, a: 255, ..Default::default() },
        surface_dim: Color { r: 15, g: 21, b: 18, a: 255, ..Default::default() },
        surface_bright: Color { r: 52, g: 59, b: 55, a: 255, ..Default::default() },
        surface_container_lowest: Color { r: 10, g: 15, b: 13, a: 255, ..Default::default() },
        surface_container_low: Color { r: 23, g: 29, b: 26, a: 255, ..Default::default() },
        surface_container: Color { r: 27, g: 33, b: 30, a: 255, ..Default::default() },
        surface_container_high: Color { r: 37, g: 43, b: 40, a: 255, ..Default::default() },
        surface_container_highest: Color { r: 48, g: 54, b: 51, a: 255, ..Default::default() },
        ..LocalVariableCollection::default()
    }
}

/// Returns a custom light theme.
pub fn light_theme_custom() -> LocalVariableCollection {
    LocalVariableCollection {
        primary: Color { r: 109, g: 94, b: 15, a: 255, ..Default::default() },
        on_primary: Color { r: 255, g: 255, b: 255, a: 255, ..Default::default() },
        primary_container: Color { r: 248, g: 226, b: 135, a: 255, ..Default::default() },
        on_primary_container: Color { r: 83, g: 70, b: 0, a: 255, ..Default::default() },
        secondary: Color { r: 108, g: 94, b: 15, a: 255, ..Default::default() },
        on_secondary: Color { r: 255, g: 255, b: 255, a: 255, ..Default::default() },
        secondary_container: Color { r: 247, g: 227, b: 136, a: 255, ..Default::default() },
        on_secondary_container: Color { r: 83, g: 70, b: 0, a: 255, ..Default::default() },
        tertiary: Color { r: 67, g: 102, b: 78, a: 255, ..Default::default() },
        on_tertiary: Color { r: 255, g: 255, b: 255, a: 255, ..Default::default() },
        tertiary_container: Color { r: 197, g: 236, b: 206, a: 255, ..Default::default() },
        on_tertiary_container: Color { r: 44, g: 78, b: 56, a: 255, ..Default::default() },
        error: Color { r: 186, g: 26, b: 26, a: 255, ..Default::default() },
        on_error: Color { r: 255, g: 255, b: 255, a: 255, ..Default::default() },
        error_container: Color { r: 255, g: 218, b: 214, a: 255, ..Default::default() },
        on_error_container: Color { r: 147, g: 0, b: 10, a: 255, ..Default::default() },
        background: Color { r: 255, g: 249, b: 238, a: 255, ..Default::default() },
        on_background: Color { r: 30, g: 27, b: 19, a: 255, ..Default::default() },
        surface: Color { r: 255, g: 249, b: 238, a: 255, ..Default::default() },
        on_surface: Color { r: 30, g: 27, b: 19, a: 255, ..Default::default() },
        surface_variant: Color { r: 234, g: 226, b: 208, a: 255, ..Default::default() },
        on_surface_variant: Color { r: 75, g: 71, b: 57, a: 255, ..Default::default() },
        outline: Color { r: 124, g: 119, b: 103, a: 255, ..Default::default() },
        outline_variant: Color { r: 205, g: 198, b: 180, a: 255, ..Default::default() },
        scrim: Color { r: 0, g: 0, b: 0, a: 255, ..Default::default() },
        inverse_surface: Color { r: 51, g: 48, b: 39, a: 255, ..Default::default() },
        inverse_on_surface: Color { r: 247, g: 240, b: 226, a: 255, ..Default::default() },
        inverse_primary: Color { r: 219, g: 198, b: 110, a: 255, ..Default::default() },
        surface_dim: Color { r: 224, g: 217, b: 204, a: 255, ..Default::default() },
        surface_bright: Color { r: 255, g: 249, b: 238, a: 255, ..Default::default() },
        surface_container_lowest: Color { r: 255, g: 255, b: 255, a: 255, ..Default::default() },
        surface_container_low: Color { r: 250, g: 243, b: 229, a: 255, ..Default::default() },
        surface_container: Color { r: 244, g: 237, b: 223, a: 255, ..Default::default() },
        surface_container_high: Color { r: 238, g: 232, b: 218, a: 255, ..Default::default() },
        surface_container_highest: Color { r: 232, g: 226, b: 212, a: 255, ..Default::default() },
        ..LocalVariableCollection::default()
    }
}

/// Returns a custom dark theme.
pub fn dark_theme_custom() -> LocalVariableCollection {
    LocalVariableCollection {
        primary: Color { r: 219, g: 198, b: 110, a: 255, ..Default::default() },
        on_primary: Color { r: 58, g: 48, b: 0, a: 255, ..Default::default() },
        primary_container: Color { r: 83, g: 70, b: 0, a: 255, ..Default::default() },
        on_primary_container: Color { r: 248, g: 226, b: 135, a: 255, ..Default::default() },
        secondary: Color { r: 218, g: 199, b: 111, a: 255, ..Default::default() },
        on_secondary: Color { r: 57, g: 48, b: 0, a: 255, ..Default::default() },
        secondary_container: Color { r: 83, g: 70, b: 0, a: 255, ..Default::default() },
        on_secondary_container: Color { r: 247, g: 227, b: 136, a: 255, ..Default::default() },
        tertiary: Color { r: 169, g: 208, b: 179, a: 255, ..Default::default() },
        on_tertiary: Color { r: 20, g: 55, b: 35, a: 255, ..Default::default() },
        tertiary_container: Color { r: 44, g: 78, b: 56, a: 255, ..Default::default() },
        on_tertiary_container: Color { r: 197, g: 236, b: 206, a: 255, ..Default::default() },
        error: Color { r: 255, g: 180, b: 171, a: 255, ..Default::default() },
        on_error: Color { r: 105, g: 0, b: 5, a: 255, ..Default::default() },
        error_container: Color { r: 147, g: 0, b: 10, a: 255, ..Default::default() },
        on_error_container: Color { r: 255, g: 218, b: 214, a: 255, ..Default::default() },
        background: Color { r: 21, g: 19, b: 11, a: 255, ..Default::default() },
        on_background: Color { r: 232, g: 226, b: 212, a: 255, ..Default::default() },
        surface: Color { r: 21, g: 19, b: 11, a: 255, ..Default::default() },
        on_surface: Color { r: 232, g: 226, b: 212, a: 255, ..Default::default() },
        surface_variant: Color { r: 75, g: 71, b: 57, a: 255, ..Default::default() },
        on_surface_variant: Color { r: 205, g: 198, b: 180, a: 255, ..Default::default() },
        outline: Color { r: 150, g: 144, b: 128, a: 255, ..Default::default() },
        outline_variant: Color { r: 75, g: 71, b: 57, a: 255, ..Default::default() },
        scrim: Color { r: 0, g: 0, b: 0, a: 255, ..Default::default() },
        inverse_surface: Color { r: 232, g: 226, b: 212, a: 255, ..Default::default() },
        inverse_on_surface: Color { r: 51, g: 48, b: 39, a: 255, ..Default::default() },
        inverse_primary: Color { r: 109, g: 94, b: 15, a: 255, ..Default::default() },
        surface_dim: Color { r: 21, g: 19, b: 11, a: 255, ..Default::default() },
        surface_bright: Color { r: 60, g: 57, b: 48, a: 255, ..Default::default() },
        surface_container_lowest: Color { r: 16, g: 14, b: 7, a: 255, ..Default::default() },
        surface_container_low: Color { r: 30, g: 27, b: 19, a: 255, ..Default::default() },
        surface_container: Color { r: 34, g: 32, b: 23, a: 255, ..Default::default() },
        surface_container_high: Color { r: 45, g: 42, b: 33, a: 255, ..Default::default() },
        surface_container_highest: Color { r: 56, g: 53, b: 43, a: 255, ..Default::default() },
        ..LocalVariableCollection::default()
    }
}
