# HAR Customizations Framework

This crate provides the framework for applying dynamic customizations to UI
elements within a High Availability Renderer (HAR) application. It allows
developers to define how data from an application's model should translate into
visual changes or behaviors in the UI, often driven by design documents (e.g.,
Figma).

## Overview

The `customizations` crate introduces a system where:

- A `DesignDocument` (representing the application's UI model) can have fields
  annotated.
- `Customizer`s are defined to transform data from these annotated fields into
  specific `RenderCustomization`s (e.g., changing text, visibility, opacity, or
  triggering animations).
- An `UpdatePolicy` determines if and when a customizer needs to be re-applied.

This system enables a declarative way to link application state to UI appearance
and behavior, making UIs more dynamic and data-driven.

## Key Components

- **`DesignDocument` Trait**: Implemented by the main UI model struct. Its
  `apply` method is responsible for iterating through its fields and applying
  the relevant customizers.

  - The `derive_customizations::DesignDocument` procedural macro can
    auto-implement this trait.

- **`DesignDocumentRoot` Trait**: Implemented by the root UI model. Its
  `get_root_node` method maps a display ID to a root node name in the design
  document.

- **`Customizer<ValueType>` Trait**: Defines how a specific `ValueType` from the
  model is transformed into a `CustomizerOutput`.

  - `format(&mut self, value: ValueType) -> CustomizerOutput` is the core
    method.
  - Customizers must implement `Default`.
  - The `derive_customizations::IntoVariantCustomizer` procedural macro can
    generate a customizer for enums where each variant maps to a design variant
    string.

- **`CustomizerOutput` Struct**: The result of a `Customizer::format` call.

  - `result: RenderCustomization`: The actual visual change to apply.
  - `update_policy: UpdatePolicy`: Specifies if the customizer needs to run
    again.

- **`UpdatePolicy` Enum**: Determines the refresh strategy for a customization.

  - `Finished`: No more updates needed.
  - `UpdateInMillis(Duration)`: Update after a specific duration.
  - `NextFrame`: Update on the next rendering frame (often used for animations).

- **`render_customizations::RenderCustomization` Enum**: Represents the various
  types of visual or behavioral changes that can be applied to a UI node (e.g.,
  `TextContent`, `Visibility`, `Opacity`, `Variant`, `Image`, `ExternalImage`,
  `Animation`, `MeterValue`).

- **`render_customizations::RenderCustomizations` Struct**: A collection that
  stores `RenderCustomization`s keyed by UI node names.

- **`Customized` Trait**: Provides a way to query the applied customizations for
  a given node.

- **`ImageContentData` & `ExternalImageContent` Structs**: Define how image data
  (either raw pixels or references to externally rendered images) is represented
  for customization.

- **`AnimationSpec` Struct**: Defines the specification for an animation,
  including the animation type, initial delay, and interrupt behavior.

## List Customization Example

Here is an example of how to use the list customization to create a dynamic
list.

```rust
#[derive(Clone, PartialEq)]
pub enum MyListItem {
    NodeOne,
    NodeTwo {
        active: bool,
    },
}

impl CustomizableListItem for MyListItem {
    fn node_selector(&self) -> NodeSelector {
        match &self {
            MyListItem::NodeOne => NodeSelector::simple_node("#node-one"),
            MyListItem::NodeTwo { .. } => {
                NodeSelector::component_variant("#my-component", "state=two")
            }
        }
    }
    fn unique_id(&self) -> &String {
        match &self {
            MyListItem::NodeOne => "one",
            MyListItem::NodeTwo { .. } => "two",
        }
    }
    fn describe_content(&self) -> String {
        // Return a string that is unique to the content of this node.
        // For example, a checksum of the content, or a version number.
        match &self {
            MyListItem::NodeOne => "NodeOne".to_string(),
            MyListItem::NodeTwo { active } => {
                format!("NodeTwo - active: {}", active)
            }
        }
    }
}

#[derive(DesignDocument)]
pub struct UiModel {
    #[Design(node = "#my-list")]
    pub list_customization: List<MyListItem>,
}
```

This example defines a `UiModel` struct that contains a `list_customization`
field. The `#[Design]` attribute specifies that the `#list` node in the design.
Updating the entries in the `list_customization` will add a copy of the
specified Nodes to the `#my-list` node.

It is the responsibility of the design to define the correct layout for these
nodes.

The list items can also have their own customizations. This allows for creating
lists with items that have different styles and behaviors.

- **`default_customizers` Module**: Contains pre-built common customizers (e.g.,
  for converting basic types like `String`, `bool`, `f32` into
  `RenderCustomization`s).

## How it Works (Conceptual)

1. **Model Definition**: An application defines its UI model struct(s),
   annotating fields with `#[Design(...)]` attributes to link them to UI nodes
   and specify customizers.
1. **Customizer Implementation**: Customizers are implemented for various data
   types or specific logic.
1. **Apply Customizations**: During the UI update cycle, the
   `DesignDocument::apply` method is called on the model.
   - This method iterates through annotated fields.
   - For each field, it invokes the associated `Customizer`.
   - The `Customizer` returns a `CustomizerOutput` containing a
     `RenderCustomization` and an `UpdatePolicy`.
   - The `RenderCustomization` is stored in the `RenderCustomizations`
     collection.
   - The `UpdatePolicy` is collected to determine future updates.
1. **Rendering**: The rendering engine uses the `RenderCustomizations`
   collection to modify the appearance and behavior of UI nodes before drawing
   them.
1. **Scheduled Updates**: Based on the collected `UpdatePolicy`s, customizers
   are re-applied as needed (e.g., for ongoing animations or periodic data
   refreshes).

## Usage

This crate is a core part of the Harry framework, enabling dynamic UIs.
Application developers primarily interact with it by:

- Defining their UI model structs and annotating them.
- Implementing custom `Customizer`s for application-specific logic.
- Ensuring the `apply` method is called appropriately in their update loop.

This framework promotes separation of concerns, allowing UI logic (customizers)
to be distinct from the core application model and the rendering engine.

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
