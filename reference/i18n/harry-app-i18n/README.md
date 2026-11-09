# Harry App Internationalization (i18n) Implementation

This crate provides the internationalization (i18n) and localization (l10n)
services for HAR (High Availability Renderer) applications, particularly for
`harry-app`. It implements the `LocalizedContentProvider` trait from
`har-platform-api`.

## Overview

`harry-app-i18n` is responsible for:

- Loading localized resources (strings, potentially other assets) for different
  locales.
- Providing a runtime service to look up localized resources based on the
  current application locale and a resource identifier.
- Managing the current locale of the application.

It typically works with pre-processed and packaged localization data, often in a
binary format derived from Protocol Buffers (as defined in the `i18n-protos`
crate).

## Key Components

- **`localized_content_provider::HarryAppLocalizedContentProvider`**: This is
  the core struct that implements the
  `har-platform-api::i18n::api::LocalizedContentProvider` trait.

  - It holds the currently loaded localization data for one or more locales.
  - Manages the active locale for the application.
  - Provides the `localize()` method to retrieve a `LocalizedResource` (e.g., a
    string) given a locale and a resource name (ID).
  - Provides `set_locale()` to change the application's current locale, which
    might trigger reloading of resources.
  - Provides `current_locale()` to get the active locale.

- **`locale_loading` Module**: Contains the logic for loading localization data.

  - This module would be responsible for finding and reading the packaged
    localization files (e.g., `.bin` files containing serialized
    `LocaleResources` protobuf messages from `i18n-protos`).
  - It deserializes this data into a runtime-usable format, likely a map or
    collection of `i18n_protos::locale_resources::LocaleResources` structs.

- **`locale_files` Module**: May contain utilities for discovering or managing
  paths to locale-specific resource files within the application's asset
  package.

## How it Works

1. **Initialization**: An instance of `HarryAppLocalizedContentProvider` is
   created, typically at application startup.

   - During initialization, it might preload localization data for a default
     locale or all available locales, using the `locale_loading` module.

1. **Set Locale**: The application (e.g., `harry-app`) sets the desired locale
   using `set_locale()` on the provider. This might be based on system settings
   or user preference.

   - If the data for the new locale isn't already loaded, the provider will
     attempt to load it.

1. **Resource Lookup**: When a UI component or other part of the application
   needs a localized string or resource:

   - It calls the `localize()` method on the `HarryAppLocalizedContentProvider`,
     passing the current locale (or letting the provider use its internally set
     current locale) and the resource ID.
   - The provider looks up the resource ID in its loaded data for the specified
     locale and returns the `LocalizedResource` if found.

1. **Integration with UI Model**: The `harry-app` UI model (`HarUiModel`) holds
   an instance of this `LocalizedContentProvider` (usually wrapped in an
   `Arc<Mutex<...>>`). Design documents or UI components can then access this
   provider to get localized text.

## Usage

This crate is a crucial dependency for `harry-app` and any other HAR application
that requires internationalization.

- The main application instantiates `HarryAppLocalizedContentProvider`.
- The UI model (implementing `HarUiModel`) returns this provider via its
  `get_localized_content_provider()` method.
- The Harry rendering framework or customizers can then use this provider to
  fetch localized strings for display in the UI.

**Example (Conceptual within `harry-app`):**

```rust
// In harry-app, when setting up the UI model:
// let i18n_provider = Arc::new(Mutex::new(HarryAppLocalizedContentProvider::new(/* paths to locale data */)));
// ui_model.set_i18n_provider(i18n_provider.clone());

// When a UI element needs a localized string:
// let locale = ui_model.get_localized_content_provider().lock().unwrap().current_locale().clone();
// let greeting = ui_model.get_localized_content_provider().lock().unwrap().localize(&locale, "greeting_key");
// if let Some(LocalizedResource::Text(text)) = greeting {
//     // display text
// }
```

This crate ensures that `harry-app` can display text and other resources in the
user's preferred language, making the application globally accessible.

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
