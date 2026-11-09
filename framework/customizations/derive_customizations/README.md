# Derive Customizations (Procedural Macros)

This crate provides procedural macros that simplify the implementation of the
`customizations` framework within the High Availability Renderer (HAR)
application.

## Overview

`derive_customizations` contains two main procedural macros:

1. **`#[derive(DesignDocument)]`**: This macro is applied to structs that
   represent a UI model or a part of it. It automatically implements the
   `customizations::DesignDocument` trait.
1. **`#[derive(IntoVariantCustomizer)]`**: This macro is applied to enums. It
   automatically implements `From<EnumType> for CustomizerOutput`, allowing the
   enum to be used directly as a customizer that sets a design variant based on
   the enum variant.

These macros reduce boilerplate code and make it easier to define how an
application's data model drives UI customizations.

## `#[derive(DesignDocument)]`

This macro processes a struct and generates the necessary code for the `apply`
method of the `DesignDocument` trait. It also generates a companion
`YourStructNameCustomizers` struct.

### Attributes:

- **`#[DesignDocument(root)]`** (optional, on the struct): Marks this struct as
  the root design document. This is used by the `DesignDocumentRoot` trait to
  identify root nodes for different displays.
- **`#[Design(node = "figma_node_name")]`** (on a field): Links this field to a
  specific Figma node name. The macro will generate code to apply a customizer
  to this node based on the field's value.
  - **`customizer = "CustomizerType"`** (optional, within `#[Design(...)]`):
    Specifies a custom `Customizer` type to use for this field. If omitted, a
    default customizer is chosen based on the field's type:
    - `bool`: Uses `DefaultVisibilityCustomizer`.
    - `String`: Uses `DefaultTextContentCustomizer`.
    - `List<T>`: Uses `DefaultListCustomizer<T>`.
    - Other types: Uses `DefaultIntoCustomizer` (which expects an
      `Into<CustomizerOutput>` implementation for the field's type).
- **`#[Design(nested = true)]`** (on a field): Indicates that this field is
  itself another struct that implements `DesignDocument`. The `apply` method of
  the nested document will be called recursively.

### Generated Code:

1. **`YourStructNameCustomizers` Struct**: A struct is generated (e.g., if your
   model is `MyModel`, it generates `MyModelCustomizers`). This struct will have
   fields for each customizer instance needed by `MyModel`.

   - It derives `Clone`, `Debug`, and `Default` (initializing each customizer
     field with `CustomizerType::default()`).
   - The main model struct (e.g., `MyModel`) is expected to have a field named
     `customizers` of this generated type (e.g.,
     `customizers: MyModelCustomizers`).

1. **`impl DesignDocument for YourStructName`**: The `apply` method is
   implemented.

   - It iterates through fields marked with `#[Design(...)]`.
   - For `#[Design(node = "...")]` fields, it calls the `format` method of the
     corresponding customizer instance (from `self.customizers`) with the
     field's value. The resulting `RenderCustomization` is stored, and the
     `UpdatePolicy` is collected.
   - For `#[Design(nested = true)]` fields, it calls
     `self.field_name.apply(customizations)` recursively.

## `#[derive(IntoVariantCustomizer)]`

This macro is used for simple enums where each variant should map directly to a
design variant string (used for `RenderCustomization::Variant`).

### Attributes:

- **`#[DesignVariant(variant = "#cluster/prnd=P")]`** (on an enum variant):
  Specifies the string value that this enum variant should produce as a design
  variant customization.

### Generated Code:

- **`impl From<YourEnumType> for CustomizerOutput`**: An implementation is
  generated that matches on the enum variant and returns a `CustomizerOutput`
  containing `RenderCustomization::Variant("specified_string_value")` with an
  `UpdatePolicy::Finished`.

## Usage

These macros are used when defining the UI model and its interaction with the
`customizations` system.

**Example for `DesignDocument`:**

```rust
use customizations::{
    Customizer, CustomizerOutput, DesignDocument, DesignDocumentRoot, RenderCustomization,
    RenderCustomizations, UpdatePolicy,
};
use derive_customizations::DesignDocument;

// Assume DefaultVisibilityCustomizer, DefaultTextContentCustomizer, etc. are defined elsewhere
// or provided by the `customizations` crate.

#[derive(Clone, Debug, Default)]
struct MyCustomizer; // Example customizer
impl Customizer<f32> for MyCustomizer {
    fn format(&mut self, value: f32) -> CustomizerOutput {
        CustomizerOutput::new_finished(RenderCustomization::Opacity(value))
    }
}

#[derive(DesignDocument, Clone, Debug, Default)]
#[DesignDocument(root)] // Optional: if this is a root model
struct MyModel {
    customizers: MyModelCustomizers, // This field is expected by the macro

    #[Design(node = "title_text_node")]
    title: String,

    #[Design(node = "status_icon_node")]
    is_visible: bool,

    #[Design(node = "background_node", customizer = "MyCustomizer")]
    background_alpha: f32,
}

// Required if #[DesignDocument(root)] is used
impl DesignDocumentRoot for MyModel {
    fn get_root_node(&self, _display_id: u32) -> Option<String> {
        Some("RootNodeName".to_string())
    }
}
```

**Example for `IntoVariantCustomizer`:**

```rust
use customizations::CustomizerOutput;
use customizations::RenderCustomization;
use derive_customizations::IntoVariantCustomizer;

#[derive(Clone, Debug, Default, IntoVariantCustomizer)]
enum ThemeVariant {
    #[default]
    #[DesignVariant(variant = "theme/dark")]
    Dark,
    #[DesignVariant(variant = "theme/light")]
    Light,
}
```

By using these procedural macros, developers can significantly reduce the amount
of manual code required to integrate their UI models with the dynamic
customization system, leading to more maintainable and readable code.

License
-------

Copyright 2025 The Android Open Source Project

Licensed under the Apache License, Version 2.0 (the "License");
you may not use this file except in compliance with the License.
You may obtain a copy of the License at

     http://www.apache.org/licenses/LICENSE-2.0

Unless required by applicable law or agreed to in writing, software
distributed under the License is distributed on an "AS IS" BASIS,
WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
See the License for the specific language governing permissions and
limitations under the License.
