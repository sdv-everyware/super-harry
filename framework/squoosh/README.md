# Squoosh: Rust-Native Scene Graph and Animation Engine

Squoosh is a crate that provides the core **Rust-native, hierarchical scene
graph** that represents a Figma design. It serves as the mutable representation
of the UI tree, which the external `harry` UI Model interacts with.
Additionally, Squoosh incorporates a powerful **animation and interpolation
engine** for view parameters, enabling smooth transitions and dynamic visual
effects.

## Overview

The primary role of Squoosh is to provide an intermediate representation of the
input design document that has all customizations applied and all variables
resolved, which can be used as a platform for animations. It manages and
animates `SquooshViewParams`. These parameters typically define the visual
properties of a UI element, such as its position, size, rotation, opacity, and
colors. Squoosh uses an interpolation mechanism to smoothly transition these
parameters over time, creating animations.

The `SquooshView` is the fundamental unit of this Rust-native, hierarchical
scene graph in HAR. During each frame's pre-render pass, a `SquooshView` (and
its subtree) undergoes a series of transformations to become fully resolved and
animated:

- **Ingestion:** Initially, `SquooshView`s (especially component variants) are
  loaded as *base representations* or *templates* from a
  `DesignComposeDefinition` (the parsed Figma document) into a
  `SquooshVariantRepository`.
- **Customization:** The `harry` framework's `UI Model` applies dynamic
  overrides (e.g., text changes, style modifications, component variant swaps)
  directly to the mutable properties of the `SquooshView` tree.
- **Resolution:** Design tokens and variables defined in Figma or locally are
  resolved to concrete values, *modifying the `SquooshView`'s `Style`*.
- **Layout:** Computed bounds (`Rect`) from the layout engine (`DynamicLayout`)
  are stored *on each `SquooshView`*.
- **Animation:** Finally, Squoosh manages the interpolation of these resolved
  properties (`SquooshViewParams`) over time, preparing the view for rendering.

## Key Components

- **`SquooshView`**: The core, Rust-native, hierarchical, and mutable data
  structure representing a **node from a Figma design as it progresses through
  resolution and animation**. It encapsulates:

  - **Structure:** Children, parent relationships, and a stable unique ID.
  - **Appearance:** A `Drawable` (defining shapes, text, or images) and a
    `Style` (including colors, transformations, and **Meter Data** for dials and
    gauges).
  - **Layout:** The computed position and size (`Rect`) of the node.
  - **Identity:** Stable IDs used for diffing and animation across frames.

- **`SquooshVariantRepository`**: A centralized store within Squoosh that
  manages a collection of *initial* or *base* `SquooshView` templates and
  component variants loaded from the `DesignComposeDefinition`. It supports
  **lazy loading** of views only when they are explicitly referenced, optimizing
  memory and startup performance.

- **`SquooshViewParams`**: (Defined in `view_params` module) A struct that
  encapsulates all the animatable visual properties of a view or UI element.
  This includes:

  - Transformations (translation, rotation, scale)
  - Size (width, height)
  - Background color, border color, text color
  - Opacity
  - Corner radii
  - Other style attributes

- **`ViewParamsInterpolator`**: (Defined in
  `interpolator::view_params_interpolator`) The core interpolation logic for
  `SquooshViewParams`. It knows how to interpolate each field within
  `SquooshViewParams` between a start and end state.

- **`SquooshAnimation`**: A type alias for
  `AnimatedValue<SquooshViewParams, ViewParamsInterpolator>`. This represents an
  ongoing animation of `SquooshViewParams`.

  - `AnimatedValue` (from `harry-animation` crate) is a generic structure for
    managing time-based animations of any value type, given an appropriate
    interpolator.

- **Modules** (within `src/`):

  - `drawable`: Contains definitions for drawable elements or traits that can be
    animated by Squoosh. This includes shapes, text, and images, along with
    their style properties.
  - `interpolator`: Contains various interpolators for different data types
    (e.g., `ColorInterpolator`, `RectInterpolator`, `SizeInterpolator`,
    `DecomposedMatrixInterpolator`) that are used by `ViewParamsInterpolator`.
  - `transform`: Deals with 2D transformations (matrices, translation, rotation,
    scale) and their interpolation.
  - `transitions`: Defines predefined animation transitions or easing functions.
  - `view`: Defines `SquooshView` that owns `SquooshViewParams` and can be
    rendered.
  - `view_params`: Defines the `SquooshViewParams` struct itself.

## How it Works (Conceptual)

1. **Define States**: Two sets of `SquooshViewParams` are defined: a starting
   state and an ending state for a UI element.
1. **Create Animation**: A `SquooshAnimation` is created with these start and
   end states, along with a duration and an optional easing function.
1. **Update Loop**: In an animation loop (typically driven by a timer or display
   refresh signal):
   - The `SquooshAnimation` is ticked with the elapsed time.
   - It uses the `ViewParamsInterpolator` to calculate the current
     `SquooshViewParams` based on the animation progress.
1. **Rendering**: The UI element is then rendered using these interpolated
   `SquooshViewParams`.

## Recursive Animation

Squoosh supports recursive animations. When a view's variant changes, Squoosh
doesn't just animate the view itself; it also looks at the children of that
view. If a child view exists in both the old and new view hierarchy (matched by
node ID), Squoosh will recursively create an animation for that child as well.
This allows for complex, multi-part animations where entire view trees can
transition smoothly from one state to another.

### Limitations and Conditions

The recursive animation will only continue as long as there is a matching child
between the old and new view hierarchies. Matching is primarily based on the
node's static ID. If a matching child can't be found in the previous state, or if its
properties are not interpolatable, the recursion stops for that entire branch of
the view hierarchy. Grandchildren of a non-matching node will not be considered
for animation. This means that for recursive animations to be effective, the
view hierarchies of the two variants must be structurally similar.

#### Structural Property Interpolation Constraints
To prevent visual tearing during layout transitions, Squoosh strictly enforces
structural compatibility checks before running linear or accelerated
interpolations. When states conflict structurally, continuous animations
revert to discrete snaps:

- **Background Layers (Arrays)**: Interpolation matches layer against layer
  positionally by index. If the start state has fewer background layers than
  the target, excess layers from the target instantly pop into existence
  without opacity/gradient interpolation. If the type of a layer changes
  (e.g., `Solid` to `Image`, `LinearGradient` to `RadialGradient`), no visual
  tweening takes place—the background layer defaults strictly to the complete
  target parameters mid-swap.
- **Gradient Color Stops**: The array lengths of stops between animated
  components must align element-for-element. Unequal counts of gradient color
  stops prevent continuous mapping.
- **Shapes (`ShapeInterpolator`)**:
  - `Rect` and `RoundRect` smoothly cross-interpolate (a sharp `Rect` operates
    internally like a `RoundRect` initialized at
    `corner_radii: [0.0, 0.0, 0.0, 0.0]`).
  - `Shape::Path` draws and outlines do **not** feature continuous point
    tweening; instead they toggle precisely down the center of transition
    timelines (`progress >= 0.5`).
  - Structured variants (`VectorRect`, `Arc`) cannot interpolate
    non-isomorphic structs. Transitioning from a regular `Rect` to an `Arc`
    swaps cleanly without animation overhead.
- **Strokes (`StrokeInterpolator`)**:
  - `StrokeAlign` (Inside, Center, Outside) does not transition smoothly over
    time—it inherits the static target setting instantaneously.
  - `StrokeWeight` limits interpolation to identical layouts (e.g. `Uniform`
    only interpolates to `Uniform`, `Individual` only interpolates to
    `Individual`). A mismatch (like `Uniform(2.0)` swapped to `Individual {
    top: 4.0... }`) defaults instantly to the target size array without
    animation processing.

## Usage

Squoosh is used by higher-level UI frameworks (like `harry`) to represent the
original Figma design in a native and performant format, as well as to implement
animations for UI components. When a UI element needs to change its appearance
or position smoothly, Squoosh drives that transition.

For example, when a button is pressed, its background color might animate. Or
when a new screen appears, it might slide in from the side. Squoosh provides the
underlying mechanism for these visual effects.

This crate plays a vital role in creating a polished and dynamic user experience
by enabling fluid animations and transitions.

## License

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
