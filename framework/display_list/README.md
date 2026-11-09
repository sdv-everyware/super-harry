# Display List

This crate defines the structure and components for representing a sequence of
drawing commands, known as a "Display List." It serves as an intermediary
representation of a scene to be rendered, decoupled from any specific rendering
backend.

## Overview

A Display List is a list of drawing operations (entries) that describe how to
render a graphical scene. This approach allows the scene description to be built
independently of the actual rendering process. The `display_list` crate provides
the necessary data structures to define these entries and their associated
properties.

## Key Components

- **`DisplayListEntry`**: This is the fundamental building block. It's an enum
  that represents various drawing and state-changing operations, such as:

  - Drawing shapes (e.g., paths, rectangles, circles)
  - Drawing text
  - Drawing images/textures
  - Applying transformations (e.g., translate, rotate, scale, matrix)
  - Setting clipping regions
  - Saving and restoring rendering state
  - Applying paint attributes (color, stroke, style, effects)
  - Masking operations (`MaskLayer`)

- **`DisplayListAppearance`**: A struct that likely holds common appearance
  attributes (like paint properties, transformations, clip regions) that can be
  applied to `DisplayListEntry` items. This helps in managing the rendering
  state.

- **`ClipRegion`**: Defines a region for clipping drawing operations. This could
  be a simple rectangle or a more complex path.

- **`MaskLayer`**: Represents a masking operation, where one set of drawing
  operations is used to define the alpha channel for another set.

This crate is a foundational piece in the graphics rendering pipeline of the
Display Safety project.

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
