# har-utils

A collection of simple, dependency-free utilities for the HAR (High Availability
Renderer) framework. This crate is designed to provide common functionality that
can be shared across various HAR components without introducing heavy
dependencies.

## Modules

### `hash`

Provides hashing utilities.

*   **`fnv1a_hash_and_format`**: Computes the 64-bit FNV-1a hash of a byte slice
    and returns it as a hexadecimal string.

    *   **Algorithm**: FNV-1a (Fowler–Noll–Vo) is a fast, non-cryptographic hash
        function with good distribution properties.
    *   **Purpose**: This function is primarily used for generating stable,
        deterministic identifiers from content such as shader source code or
        other assets. Stability is crucial to ensure that hashes generated at
        build time match those generated at runtime across different platforms.
    *   **Usage**: ```rust use har_utils::hash::fnv1a_hash_and_format;

        let data = b"some data to hash"; let hash_string =
        fnv1a_hash_and_format(data); println!("Hash: {}", hash_string); ```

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
