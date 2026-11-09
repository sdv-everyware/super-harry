# ADAS Visualization Framework

This crate provides the foundational building blocks for defining 2D and 3D
visualizations for Advanced Driver Assistance Systems (ADAS). It abstracts away
raw OpenGL/WebGL commands, exposing an immediate-mode inspired API focused on
constructing paths, dashing lines, and instantiating custom shaders via materials.

## Creating Custom Materials

You can define custom shader materials easily using the `ShaderMaterial` derive macro
(provided by the `viz-macros` crate) alongside the `ShaderMaterialTrait` trait.

```rust
# use viz_framework::{Color, ShaderMaterialTrait};
# // This is a mock to simulate the macro without importing viz-macros
# struct MyMaterial { pub opacity: f32, pub base_color: Color }
# impl Into<smallvec::SmallVec<[adas_renderer::model::Uniform; 8]>> for MyMaterial { fn into(self) -> smallvec::SmallVec<[adas_renderer::model::Uniform; 8]> { smallvec::smallvec![] } }
# impl ShaderMaterialTrait for MyMaterial {
#     fn build_shader() -> adas_renderer::model::Shader { adas_renderer::model::Shader { vertex_source: "".into(), fragment_source: "".into(), hash: 0, uniforms: std::borrow::Cow::Borrowed(&[]), blend: true, double_sided: true } }
#     fn into_material(self) -> smallvec::SmallVec<[adas_renderer::MaterialCustomization<'static>; 8]> { smallvec::smallvec![] }
# }
// Example using the macro (in your actual code):
// #[derive(ShaderMaterial, Clone)]
// #[shader(vertex = "path/to/vert", fragment = "path/to/frag")]
// pub struct MyMaterial {
//     pub opacity: f32,
//     pub base_color: Color,
// }
```

## Drawing Paths

Use `Path2D` and `Frame` to stroke or fill geometric shapes.

```rust
# use viz_framework::{Path2D, Frame, FillStyle, Color};
# use adas_renderer::model::Shader;
# fn dummy_shader() -> Shader {
#     Shader {
#         vertex_source: "".into(),
#         fragment_source: "".into(),
#         hash: 0,
#         uniforms: std::borrow::Cow::Borrowed(&[]),
#         blend: false,
#         double_sided: false,
#     }
# }
# fn draw(frame: &mut Frame) {
let left_spline = vec![(0.0, 0.0), (0.0, 10.0)];
let right_spline = vec![(3.0, 0.0), (3.0, 10.0)];

// Automatically construct a polygon from left and right lane boundaries
let lane_polygon = Path2D::from_lane_splines(&left_spline, &right_spline);

frame.fill_path2d(
    lane_polygon,
    FillStyle::new(dummy_shader()).with_color(Color::WHITE)
);
# }
```

## Dashed Lines

The framework provides native stroke dashing capabilities via `StrokeStyle`.

```rust
# use viz_framework::{Path2D, Frame, StrokeStyle, Color};
# use adas_renderer::model::Shader;
# fn dummy_shader() -> Shader {
#     Shader {
#         vertex_source: "".into(),
#         fragment_source: "".into(),
#         hash: 0,
#         uniforms: std::borrow::Cow::Borrowed(&[]),
#         blend: false,
#         double_sided: false,
#     }
# }
# fn draw_dash(frame: &mut Frame) {
let spline = vec![(0.0, 0.0), (0.0, 10.0)];
let path = Path2D::from_spline_with_offset(&spline, 0.0, 0.0);

frame.stroke_path2d(
    path,
    StrokeStyle::new(dummy_shader())
        .with_width(0.1)
        .with_color(Color::WHITE)
        // 2.0 units on, 2.0 units off
        .with_dash_pattern(smallvec::smallvec![2.0, 2.0])
        .with_dash_offset(0.5)
);
# }
```
