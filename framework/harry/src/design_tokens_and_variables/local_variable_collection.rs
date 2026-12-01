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
use std::hash::{Hash, Hasher};

// Creating a local variable collection with key names mirroring those in the remote Figma variables
/// A collection of colors that define a UI theme, based on Material Design color roles.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LocalVariableCollection {
    /// The primary color of the theme.
    pub primary: Color,
    /// A color used for the surface tint effect.
    pub surface_tint: Color,
    /// A color that contrasts with the primary color, for text and icons on primary backgrounds.
    pub on_primary: Color,
    /// A color for components that need to stand out less than the primary color.
    pub primary_container: Color,
    /// A color for text and icons on primary_container backgrounds.
    pub on_primary_container: Color,
    /// The secondary color of the theme.
    pub secondary: Color,
    /// A color for text and icons on secondary backgrounds.
    pub on_secondary: Color,
    /// A color for components that need to stand out less than the secondary color.
    pub secondary_container: Color,
    /// A color for text and icons on secondary_container backgrounds.
    pub on_secondary_container: Color,
    /// The tertiary color of the theme.
    pub tertiary: Color,
    /// A color for text and icons on tertiary backgrounds.
    pub on_tertiary: Color,
    /// A color for components that need to stand out less than the tertiary color.
    pub tertiary_container: Color,
    /// A color for text and icons on tertiary_container backgrounds.
    pub on_tertiary_container: Color,
    /// The error color, used for indicating errors.
    pub error: Color,
    /// A color for text and icons on error backgrounds.
    pub on_error: Color,
    /// A color for components that contain errors.
    pub error_container: Color,
    /// A color for text and icons on error_container backgrounds.
    pub on_error_container: Color,
    /// The background color of the UI.
    pub background: Color,
    /// A color for text and icons on background surfaces.
    pub on_background: Color,
    /// The color of UI surfaces like cards, sheets, and menus.
    pub surface: Color,
    /// A color for text and icons on surface backgrounds.
    pub on_surface: Color,
    /// A variant of the surface color.
    pub surface_variant: Color,
    /// A color for text and icons on surface_variant backgrounds.
    pub on_surface_variant: Color,
    /// The color for outlines and dividers.
    pub outline: Color,
    /// A variant of the outline color.
    pub outline_variant: Color,
    /// The color for shadows.
    pub shadow: Color,
    /// The color for scrims (overlays that darken the background).
    pub scrim: Color,
    /// A surface color for inverted UI elements.
    pub inverse_surface: Color,
    /// A color for text and icons on inverse_surface backgrounds.
    pub inverse_on_surface: Color,
    /// An inverted primary color.
    pub inverse_primary: Color,
    /// A fixed primary color that doesn't change with theme variations.
    pub primary_fixed: Color,
    /// A color for text and icons on primary_fixed backgrounds.
    pub on_primary_fixed: Color,
    /// A dim variant of the fixed primary color.
    pub primary_fixed_dim: Color,
    /// A color for text and icons on primary_fixed_dim backgrounds.
    pub on_primary_fixed_variant: Color,
    /// A fixed secondary color.
    pub secondary_fixed: Color,
    /// A color for text and icons on secondary_fixed backgrounds.
    pub on_secondary_fixed: Color,
    /// A dim variant of the fixed secondary color.
    pub secondary_fixed_dim: Color,
    /// A color for text and icons on secondary_fixed_dim backgrounds.
    pub on_secondary_fixed_variant: Color,
    /// A fixed tertiary color.
    pub tertiary_fixed: Color,
    /// A color for text and icons on tertiary_fixed backgrounds.
    pub on_tertiary_fixed: Color,
    /// A dim variant of the fixed tertiary color.
    pub tertiary_fixed_dim: Color,
    /// A color for text and icons on tertiary_fixed_dim backgrounds.
    pub on_tertiary_fixed_variant: Color,
    /// A dim variant of the surface color.
    pub surface_dim: Color,
    /// A bright variant of the surface color.
    pub surface_bright: Color,
    /// The lowest-emphasis surface container color.
    pub surface_container_lowest: Color,
    /// A low-emphasis surface container color.
    pub surface_container_low: Color,
    /// The default surface container color.
    pub surface_container: Color,
    /// A high-emphasis surface container color.
    pub surface_container_high: Color,
    /// The highest-emphasis surface container color.
    pub surface_container_highest: Color,
}

impl Hash for LocalVariableCollection {
    fn hash<H: Hasher>(&self, state: &mut H) {
        // Helper to hash a dc_bundle::color::Color efficiently
        #[inline]
        fn hash_color<H: Hasher>(color: &Color, state: &mut H) {
            color.r.hash(state);
            color.g.hash(state);
            color.b.hash(state);
            color.a.hash(state);
        }

        hash_color(&self.primary, state);
        hash_color(&self.surface_tint, state);
        hash_color(&self.on_primary, state);
        hash_color(&self.primary_container, state);
        hash_color(&self.on_primary_container, state);
        hash_color(&self.secondary, state);
        hash_color(&self.on_secondary, state);
        hash_color(&self.secondary_container, state);
        hash_color(&self.on_secondary_container, state);
        hash_color(&self.tertiary, state);
        hash_color(&self.on_tertiary, state);
        hash_color(&self.tertiary_container, state);
        hash_color(&self.on_tertiary_container, state);
        hash_color(&self.error, state);
        hash_color(&self.on_error, state);
        hash_color(&self.error_container, state);
        hash_color(&self.on_error_container, state);
        hash_color(&self.background, state);
        hash_color(&self.on_background, state);
        hash_color(&self.surface, state);
        hash_color(&self.on_surface, state);
        hash_color(&self.surface_variant, state);
        hash_color(&self.on_surface_variant, state);
        hash_color(&self.outline, state);
        hash_color(&self.outline_variant, state);
        hash_color(&self.shadow, state);
        hash_color(&self.scrim, state);
        hash_color(&self.inverse_surface, state);
        hash_color(&self.inverse_on_surface, state);
        hash_color(&self.inverse_primary, state);
        hash_color(&self.primary_fixed, state);
        hash_color(&self.on_primary_fixed, state);
        hash_color(&self.primary_fixed_dim, state);
        hash_color(&self.on_primary_fixed_variant, state);
        hash_color(&self.secondary_fixed, state);
        hash_color(&self.on_secondary_fixed, state);
        hash_color(&self.secondary_fixed_dim, state);
        hash_color(&self.on_secondary_fixed_variant, state);
        hash_color(&self.tertiary_fixed, state);
        hash_color(&self.on_tertiary_fixed, state);
        hash_color(&self.tertiary_fixed_dim, state);
        hash_color(&self.on_tertiary_fixed_variant, state);
        hash_color(&self.surface_dim, state);
        hash_color(&self.surface_bright, state);
        hash_color(&self.surface_container_lowest, state);
        hash_color(&self.surface_container_low, state);
        hash_color(&self.surface_container, state);
        hash_color(&self.surface_container_high, state);
        hash_color(&self.surface_container_highest, state);
    }
}

impl LocalVariableCollection {
    // Mapping remote variables like Scheme/Primary Container to local variable primarycontainer.
    /// Gets a color from the collection by its name.
    ///
    /// The name is matched case-insensitively and spaces are removed.
    /// It also handles names with slashes, using only the part after the last slash.
    pub fn get_color_by_name(&self, name: &str) -> Option<Color> {
        let token_name = name.split('/').next_back().unwrap_or(name);
        match token_name.to_lowercase().replace(" ", "").as_str() {
            "primary" => Some(self.primary.clone()),
            "surfacetint" => Some(self.surface_tint.clone()),
            "onprimary" => Some(self.on_primary.clone()),
            "primarycontainer" => Some(self.primary_container.clone()),
            "onprimarycontainer" => Some(self.on_primary_container.clone()),
            "secondary" => Some(self.secondary.clone()),
            "onsecondary" => Some(self.on_secondary.clone()),
            "secondarycontainer" => Some(self.secondary_container.clone()),
            "onsecondarycontainer" => Some(self.on_secondary_container.clone()),
            "tertiary" => Some(self.tertiary.clone()),
            "ontertiary" => Some(self.on_tertiary.clone()),
            "tertiarycontainer" => Some(self.tertiary_container.clone()),
            "ontertiarycontainer" => Some(self.on_tertiary_container.clone()),
            "error" => Some(self.error.clone()),
            "onerror" => Some(self.on_error.clone()),
            "errorcontainer" => Some(self.error_container.clone()),
            "onerrorcontainer" => Some(self.on_error_container.clone()),
            "background" => Some(self.background.clone()),
            "onbackground" => Some(self.on_background.clone()),
            "surface" => Some(self.surface.clone()),
            "onsurface" => Some(self.on_surface.clone()),
            "surfacevariant" => Some(self.surface_variant.clone()),
            "onsurfacevariant" => Some(self.on_surface_variant.clone()),
            "outline" => Some(self.outline.clone()),
            "outlinevariant" => Some(self.outline_variant.clone()),
            "shadow" => Some(self.shadow.clone()),
            "scrim" => Some(self.scrim.clone()),
            "inversesurface" => Some(self.inverse_surface.clone()),
            "inverseonsurface" => Some(self.inverse_on_surface.clone()),
            "inverseprimary" => Some(self.inverse_primary.clone()),
            "primaryfixed" => Some(self.primary_fixed.clone()),
            "onprimaryfixed" => Some(self.on_primary_fixed.clone()),
            "primaryfixeddim" => Some(self.primary_fixed_dim.clone()),
            "onprimaryfixedvariant" => Some(self.on_primary_fixed_variant.clone()),
            "secondaryfixed" => Some(self.secondary_fixed.clone()),
            "onsecondaryfixed" => Some(self.on_secondary_fixed.clone()),
            "secondaryfixeddim" => Some(self.secondary_fixed_dim.clone()),
            "onsecondaryfixedvariant" => Some(self.on_secondary_fixed_variant.clone()),
            "tertiaryfixed" => Some(self.tertiary_fixed.clone()),
            "ontertiaryfixed" => Some(self.on_tertiary_fixed.clone()),
            "tertiaryfixeddim" => Some(self.tertiary_fixed_dim.clone()),
            "ontertiaryfixedvariant" => Some(self.on_tertiary_fixed_variant.clone()),
            "surfacedim" => Some(self.surface_dim.clone()),
            "surfacebright" => Some(self.surface_bright.clone()),
            "surfacecontainerlowest" => Some(self.surface_container_lowest.clone()),
            "surfacecontainerlow" => Some(self.surface_container_low.clone()),
            "surfacecontainer" => Some(self.surface_container.clone()),
            "surfacecontainerhigh" => Some(self.surface_container_high.clone()),
            "surfacecontainerhighest" => Some(self.surface_container_highest.clone()),
            _ => None,
        }
    }

    /// Updates the colors of the collection based on the values in the map.
    pub fn update_from_map(&mut self, map: &std::collections::HashMap<String, Color>) {
        for (k, v) in map {
            let key = k.split('/').next_back().unwrap_or(k).to_lowercase().replace(' ', "");
            match key.as_str() {
                "primary" => self.primary = v.clone(),
                "surfacetint" => self.surface_tint = v.clone(),
                "onprimary" => self.on_primary = v.clone(),
                "primarycontainer" => self.primary_container = v.clone(),
                "onprimarycontainer" => self.on_primary_container = v.clone(),
                "secondary" => self.secondary = v.clone(),
                "onsecondary" => self.on_secondary = v.clone(),
                "secondarycontainer" => self.secondary_container = v.clone(),
                "onsecondarycontainer" => self.on_secondary_container = v.clone(),
                "tertiary" => self.tertiary = v.clone(),
                "ontertiary" => self.on_tertiary = v.clone(),
                "tertiarycontainer" => self.tertiary_container = v.clone(),
                "ontertiarycontainer" => self.on_tertiary_container = v.clone(),
                "error" => self.error = v.clone(),
                "onerror" => self.on_error = v.clone(),
                "errorcontainer" => self.error_container = v.clone(),
                "onerrorcontainer" => self.on_error_container = v.clone(),
                "background" => self.background = v.clone(),
                "onbackground" => self.on_background = v.clone(),
                "surface" => self.surface = v.clone(),
                "onsurface" => self.on_surface = v.clone(),
                "surfacevariant" => self.surface_variant = v.clone(),
                "onsurfacevariant" => self.on_surface_variant = v.clone(),
                "outline" => self.outline = v.clone(),
                "outlinevariant" => self.outline_variant = v.clone(),
                "shadow" => self.shadow = v.clone(),
                "scrim" => self.scrim = v.clone(),
                "inversesurface" => self.inverse_surface = v.clone(),
                "inverseonsurface" => self.inverse_on_surface = v.clone(),
                "inverseprimary" => self.inverse_primary = v.clone(),
                "primaryfixed" => self.primary_fixed = v.clone(),
                "onprimaryfixed" => self.on_primary_fixed = v.clone(),
                "primaryfixeddim" => self.primary_fixed_dim = v.clone(),
                "onprimaryfixedvariant" => self.on_primary_fixed_variant = v.clone(),
                "secondaryfixed" => self.secondary_fixed = v.clone(),
                "onsecondaryfixed" => self.on_secondary_fixed = v.clone(),
                "secondaryfixeddim" => self.secondary_fixed_dim = v.clone(),
                "onsecondaryfixedvariant" => self.on_secondary_fixed_variant = v.clone(),
                "tertiaryfixed" => self.tertiary_fixed = v.clone(),
                "ontertiaryfixed" => self.on_tertiary_fixed = v.clone(),
                "tertiaryfixeddim" => self.tertiary_fixed_dim = v.clone(),
                "ontertiaryfixedvariant" => self.on_tertiary_fixed_variant = v.clone(),
                "surfacedim" => self.surface_dim = v.clone(),
                "surfacebright" => self.surface_bright = v.clone(),
                "surfacecontainerlowest" => self.surface_container_lowest = v.clone(),
                "surfacecontainerlow" => self.surface_container_low = v.clone(),
                "surfacecontainer" => self.surface_container = v.clone(),
                "surfacecontainerhigh" => self.surface_container_high = v.clone(),
                "surfacecontainerhighest" => self.surface_container_highest = v.clone(),
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_get_color_by_name() {
        let collection = LocalVariableCollection {
            primary: Color::red(),
            on_primary: Color::green(),
            secondary: Color::blue(),
            ..Default::default()
        };

        assert_eq!(collection.get_color_by_name("primary"), Some(Color::red()));
        assert_eq!(collection.get_color_by_name("onPrimary"), Some(Color::green()));
        assert_eq!(collection.get_color_by_name("Scheme/Secondary"), Some(Color::blue()));
        assert_eq!(collection.get_color_by_name("non_existent_color"), None);
    }
}
