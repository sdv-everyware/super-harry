# HAR UI Model Derive Macros

This crate provides procedural macros to simplify the implementation of common
traits required by the Harry UI Model system within the High Availability
Renderer (HAR) framework.

## Overview

`har-ui-model-derive` offers two main procedural macros:

1. **`#[derive(HarUiModel)]`**: This macro is applied to structs that represent
   the main UI model for a Harry application. It automatically implements the
   `harry::ui_model::HarUiModel` trait with a stubbed (no-op) localization
   provider.
1. **`#[derive(NoDesignTokensOrVariables)]`**: This macro is applied to structs
   that need to implement the
   `harry::design_tokens_and_variables::DesignTokensAndVariablesProvider` trait
   but do not actually provide any design tokens or variables. It generates a
   default implementation that always returns `None`.

These macros help reduce boilerplate for common scenarios where default or
stubbed behavior is sufficient.

## `#[derive(HarUiModel)]`

This macro is intended for UI model structs that do not require complex
localization logic or want to defer its implementation.

### Generated Code:

- **`LocalizedContentProviderStub` Struct**: A private, empty struct is
  generated.
- **`impl har_platform_api::i18n::api::LocalizedContentProvider for LocalizedContentProviderStub`**:
  This implementation provides stubbed behavior:
  - `set_locale()`: Does nothing.
  - `current_locale()`: Always returns
    `har_platform_api::i18n::locale::Locale::DesignDefault`, indicating that
    default values from the serialized design should be used.
  - `localize()`: Always returns `None`.
- **`impl harry::ui_model::HarUiModel for YourStructName`**:
  - `set_locale()`: Does nothing.
  - `get_localized_content_provider()`: Returns an
    `Arc<Mutex<LocalizedContentProviderStub>>`, effectively providing the
    stubbed localization behavior.

### Usage:

```rust
use har_ui_model_derive::HarUiModel;
use harry::ui_model::HarUiModel; // Trait being derived
// ... other necessary imports from har_platform_api for Locale, etc.

#[derive(HarUiModel, Default)] // Default might be useful for initialization
struct MySimpleUiModel {
    // ... your model fields ...
}
```

This is useful for quickly setting up a UI model without needing to immediately
implement full localization support.

## `#[derive(NoDesignTokensOrVariables)]`

This macro is for UI model structs that are required to implement
`DesignTokensAndVariablesProvider` but do not have any design tokens or
variables to provide. This often occurs in simpler UIs or when design tokens are
not used.

### Generated Code:

- **`impl harry::design_tokens_and_variables::DesignTokensAndVariablesProvider for YourStructName {}`**:
  An empty implementation is generated. The trait's default methods (which
  typically return `None` or empty collections for token/variable lookups) will
  be used.

### Usage:

```rust
use har_ui_model_derive::NoDesignTokensOrVariables;
use harry::design_tokens_and_variables::DesignTokensAndVariablesProvider; // Trait being derived

#[derive(NoDesignTokensOrVariables, Default)]
struct MyModelWithoutTokens {
    // ... your model fields ...
}
```

This macro simplifies conformance to the `DesignTokensAndVariablesProvider`
trait when no actual token/variable data is present.

By using these derive macros, developers can reduce boilerplate and focus on the
unique aspects of their UI models, relying on these macros for common or default
trait implementations.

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
