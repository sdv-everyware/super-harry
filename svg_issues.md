# SVG Rendering Known Issues

This file documents the known limitations and rendering discrepancies in the custom SVG parser (`framework/graphics/svg`) compared to `resvg` (the reference renderer).

These issues were identified using the `t3_complex_stress_test.svg` and other complex test cases in the parity suite.

## 1. Stroke Dash Arrays (`stroke-dasharray`)
*   **Description**: The `stroke-dasharray` attribute (used to create dashed or dotted lines) is currently ignored by the custom parser.
*   **Behavior**: Dashed strokes (like the outer decorative ring in `t3_complex_stress_test.svg`) are rendered as solid lines.
*   **Impact**: Visual discrepancy in designs that rely on dashed borders or lines.

## 2. Radial Gradient Focus Points (`fx`, `fy`)
*   **Description**: The `fx` and `fy` attributes on `<radialGradient>` (which define the focal point of the gradient, allowing off-center lighting effects) are ignored.
*   **Behavior**: The gradient is rendered as if the focal point is at the center (`cx`, `cy`).
*   **Impact**: Radial gradients with off-center highlights (like the background in `t3_complex_stress_test.svg`) will appear centered, causing a shift in the lighting effect.

## 3. Advanced Text Rendering (`<text>`, `<tspan>`)
*   **Description**: The parser does not support `<text>` or `<tspan>` elements.
*   **Behavior**: Text elements are ignored and not rendered.
*   **Impact**: SVGs containing text will not render the text. (Not used in the current stress test, but a known limitation).

## 4. Clipping Paths (`<clipPath>`)
*   **Description**: The parser does not support `<clipPath>` or the `clip-path` attribute.
*   **Behavior**: Clipping is ignored, and elements that should be clipped are rendered fully.
*   **Impact**: Visual errors in SVGs that rely on clipping masks.
