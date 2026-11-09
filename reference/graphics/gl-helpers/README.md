# `gl-helpers` Crate

This crate is a repository for the following:

- Helper functions meant to ease the use of the `gl` crate for common tasks such
  as shader compilation and OpenGL object management.
- GL examples and demo content, such as drawing a moving square, a rotating
  cube, or the Utah teapot on the screen.

## Key Modules

- **`gl_helpers`**: Contains utility functions for OpenGL operations, such as:
  - `compile_shader()`: Compiles GLSL shader source code.
  - `link_program()`: Links compiled vertex and fragment shaders into a GL
    program.
  - Functions for creating and managing buffers (VBOs, EBOs), vertex array
    objects (VAOs), and textures.
- **`gl_content`**: Provides example renderable content. Each piece of content
  typically encapsulates its own shaders, vertex data, and rendering logic.
  - `moving_square_2d`: A simple 2D animated square.
  - `rotating_cube_3d`: A 3D cube that rotates.
  - `utah_teapot_3d`: Renders the classic Utah teapot model.
- **`error`**: Defines error types specific to this crate, such as shader
  compilation or linking errors.

## To Use Examples

Using all examples should follow a similar process.

1. Import the `gl` crate and provide it with GL functions.

```rust
// For example:
gl::load_with(|name: &str| get_gl_proc_address(name));
```

2. Create a GL Context `gl` can draw to and make it current.

1. Instantiate the example via its `init` method.

```rust
use gl_helpers::gl_content::RotatingCube3D; // Or other example content

// Ensure GL context is current before this
let mut cube = RotatingCube3D::init().expect("Failed to initialize cube example!");
```

4. Update the example as necessary (once per frame) if it's animated.

```rust
cube.animate(); // If the example has an animate method
```

5. When the GL Context is current, invoke `render`.

```rust
// Clear buffers, set viewport, etc.
cube.render();
// Swap buffers
```

This crate is useful for testing OpenGL setups, learning basic OpenGL concepts
in Rust, or for providing simple placeholder graphics in HAR applications,
especially during early development or for the `ego-car` external rendering
feature.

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
