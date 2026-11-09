# har-types

This crate defines the shared types for the High Availability Renderer (HAR)
framework. It provides fundamental data structures and enumerations used across
various components of the HAR ecosystem, ensuring consistency and type safety.

## Modules

### `color_format`

Defines the pixel color formats supported by the rendering system.

*   **`ColorFormat`**: Enum representing supported color formats.
    *   `ARGB8888`: 32-bit ARGB format (Alpha, Red, Green, Blue), 8 bits per
        channel. (Default)
    *   `ABGR8888`: 32-bit ABGR format (Alpha, Blue, Green, Red), 8 bits per
        channel.
    *   Implements `FromStr` for parsing from strings (e.g., "ARGB8888",
        "ABGR8888", case-insensitive) and `Display` for string representation.
*   **`ColorFormatError`**: Error type for invalid format strings returned by
    `FromStr`.

### `resources`

Provides types and structures for resource management within the HAR framework,
specifically for handling image data and resource identification.

*   **`ResourceToken`**: A unique identifier for a resource (e.g., a texture) in
    an arena or resource manager.
    *   `index`: The slot index in the storage.
    *   `generation`: A generation counter to detect stale tokens.
    *   `to_image_key()`: Returns a string representation (e.g., "res-1-2")
        suitable for use as a cache key.
*   **`RawImageData`**: Represents raw image data ready for processing or
    uploading to the GPU.
    *   `data`: `Arc<Vec<u8>>` containing the pixel bytes.
    *   `width`: Image width in pixels.
    *   `height`: Image height in pixels.
*   **`ResourceManagerMessage`**: Enum for communicating with a resource
    manager.
    *   `Load(RawImageData, Sender)`: Request to load new image data.
    *   `Update(ResourceToken, RawImageData)`: Request to update the content of
        an existing resource.
*   **`ResourceManagerError`**: Error types that can occur during resource
    operations.
    *   `SendError`: Failure to send a request.
    *   `RecvError`: Failure to receive a response.
    *   `InvalidToken`: The provided token is stale or invalid.
    *   `InternalError`: Generic internal processing error.

## Usage

Add this crate as a dependency in your `Cargo.toml`:

```toml
[dependencies]
har-types = { path = "framework/api/har-types" }
```

Then import the types as needed:

```rust
use har_types::color_format::ColorFormat;
use har_types::resources::{ResourceToken, RawImageData};
```

## License

Copyright 2025 The Android Open Source Project

Licensed under the Apache License, Version 2.0 (the "License"); you may not use
this file except in compliance with the License. You may obtain a copy of the
License at

```
 http://www.apache.org/licenses/LICENSE-2.0
```

Unless required by applicable law or agreed to in writing, software distributed
under the License is distributed on an "AS IS" BASIS, WITHOUT WARRANTIES OR
CONDITIONS OF ANY KIND, either express or implied. See the License for the
specific language governing permissions and limitations under the License.
