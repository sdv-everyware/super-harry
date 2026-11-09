// Copyright (C) 2024 The Android Open Source Project
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//      http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use crate::billboard::Billboard;
use crate::path2d::Path2D;
use adas_renderer::{
    model, MaterialCustomization, RenderCommand, RenderGeometry, RenderGeometryPrimitive, Renderer,
};
use glam::{Mat4, Vec2, Vec3};

fn cast_material_smallvec<'a, 'c>(
    materials: smallvec::SmallVec<[MaterialCustomization<'a>; 8]>,
) -> smallvec::SmallVec<[MaterialCustomization<'c>; 8]>
where
    'a: 'c,
{
    materials
        .into_iter()
        .map(|m| MaterialCustomization {
            name: match m.name {
                adas_renderer::MaterialName::Any => adas_renderer::MaterialName::Any,
                adas_renderer::MaterialName::Specific(n) => {
                    adas_renderer::MaterialName::Specific(n)
                }
            },
            uniforms: m.uniforms,
        })
        .collect()
}

/// Configuration for stroking a `Path2D`.
///
/// Supports custom line widths, colors, Z-ordering, shaders, and dashing patterns.
///
/// ```rust
/// use viz_framework::{StrokeStyle, Color};
/// use adas_renderer::model::Shader;
/// # fn dummy_shader() -> Shader {
/// #    Shader {
/// #        vertex_source: "".into(),
/// #        fragment_source: "".into(),
/// #        hash: 0,
/// #        uniforms: std::borrow::Cow::Borrowed(&[]),
/// #        blend: false,
/// #        double_sided: false
/// #    }
/// # }
///
/// let style = StrokeStyle::new(dummy_shader())
///     .with_width(0.2)
///     .with_color(Color::WHITE)
///     .with_dash_pattern(smallvec::smallvec![1.0, 1.0]);
/// ```
pub struct StrokeStyle<'a> {
    /// Path line width in world space coordinates.
    pub width: f32,
    /// Solid fallback color or tint for the line.
    pub color: crate::Color,
    /// Opt-in overrides for shader uniforms via material customization.
    pub material: Option<smallvec::SmallVec<[MaterialCustomization<'a>; 8]>>,
    /// Fixed z-order override to circumvent transparent sorting issues.
    pub z_order: Option<i16>,
    /// Backing shader program describing how this is drawn.
    pub shader: model::Shader,
    /// Global absolute height at which the path lies.
    pub elevation: f32,
    /// Optional sequence specifying alternating lengths of dashes and gaps.
    pub dash_pattern: Option<smallvec::SmallVec<[f32; 2]>>,
    /// Distance into the dash pattern to begin drawing.
    pub dash_offset: f32,
}

impl<'a> StrokeStyle<'a> {
    /// Sets the path stroke width.
    pub fn with_width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Sets the base color multiplier.
    pub fn with_color(mut self, color: crate::Color) -> Self {
        self.color = color;
        self
    }

    /// Overrides transparent sorting with a strict z_order layer.
    pub fn with_z_order(mut self, z_order: i16) -> Self {
        self.z_order = Some(z_order);
        self
    }

    /// Adjusts the Y elevation (height) array layout of generated vertices.
    pub fn with_elevation(mut self, elevation: f32) -> Self {
        self.elevation = elevation;
        self
    }

    /// Create a new style with the provided shader.
    pub fn new(shader: model::Shader) -> Self {
        Self {
            width: 0.1,
            color: crate::Color::WHITE,
            material: None,
            z_order: None,
            shader,
            elevation: 0.0,
            dash_pattern: None,
            dash_offset: 0.0,
        }
    }

    /// Extract the shader and uniforms from a typed ShaderMaterial derivation.
    pub fn from_material<'b, T: crate::shader_material::ShaderMaterialTrait>(
        material: T,
    ) -> StrokeStyle<'b> {
        let mut style = StrokeStyle::new(T::build_shader());
        let mat = cast_material_smallvec(material.into_material());
        // SAFETY: The casted material has 'static lifetime, which safely outlives 'b.
        // We transmute here because SmallVec/MaterialCustomization invariance prevents coercion.
        style.material = unsafe {
            std::mem::transmute::<
                std::option::Option<
                    smallvec::SmallVec<[adas_renderer::MaterialCustomization<'_>; 8]>,
                >,
                std::option::Option<
                    smallvec::SmallVec<[adas_renderer::MaterialCustomization<'_>; 8]>,
                >,
            >(Some(mat))
        };
        style
    }

    /// Provide raw material uniforms directly.
    pub fn with_material_customization(
        mut self,
        material: smallvec::SmallVec<[MaterialCustomization<'a>; 8]>,
    ) -> Self {
        self.material = Some(material);
        self
    }

    /// Define a dash/gap ratio (e.g. `[1.0, 1.0]`).
    pub fn with_dash_pattern(mut self, dash_pattern: smallvec::SmallVec<[f32; 2]>) -> Self {
        self.dash_pattern = Some(dash_pattern);
        self
    }

    /// Push the dash starting phase forward or backward.
    pub fn with_dash_offset(mut self, dash_offset: f32) -> Self {
        self.dash_offset = dash_offset;
        self
    }
}

/// Configuration for filling a `Path2D`.
///
/// Supports custom colors, Z-ordering, custom shaders, and elevations.
///
/// ```rust
/// use viz_framework::{FillStyle, Color};
/// use adas_renderer::model::Shader;
/// # fn dummy_shader() -> Shader {
/// #     Shader {
/// #         vertex_source: "".into(),
/// #         fragment_source: "".into(),
/// #         hash: 0,
/// #         uniforms: std::borrow::Cow::Borrowed(&[]),
/// #         blend: false,
/// #         double_sided: false,
/// #     }
/// # }
///
/// let style = FillStyle::new(dummy_shader())
///     .with_color(Color::from_u8s(255, 0, 0, 128))
///     .with_elevation(0.5);
/// ```
pub struct FillStyle<'a> {
    /// Base tint color.
    pub color: crate::Color,
    /// Uniform inputs overriding material defaults.
    pub material: Option<smallvec::SmallVec<[MaterialCustomization<'a>; 8]>>,
    /// Fixed z-order array layer to override transparent Z sorting.
    pub z_order: Option<i16>,
    /// GLSL definition for pipeline state.
    pub shader: model::Shader,
    /// Constant ground altitude / elevation over the domain.
    pub elevation: f32,
}

impl<'a> FillStyle<'a> {
    /// Base tint setter.
    pub fn with_color(mut self, color: crate::Color) -> Self {
        self.color = color;
        self
    }

    /// Overrides transparent sorting with a strict z_order layer.
    pub fn with_z_order(mut self, z_order: i16) -> Self {
        self.z_order = Some(z_order);
        self
    }

    /// Raises or lowers the Y elevation.
    pub fn with_elevation(mut self, elevation: f32) -> Self {
        self.elevation = elevation;
        self
    }

    /// Create a new style with the provided shader.
    pub fn new(shader: model::Shader) -> Self {
        Self { color: crate::Color::WHITE, material: None, z_order: None, shader, elevation: 0.0 }
    }

    /// Extract the shader and uniforms from a typed ShaderMaterial derivation.
    pub fn from_material<'b, T: crate::shader_material::ShaderMaterialTrait>(
        material: T,
    ) -> FillStyle<'b> {
        let mut style = FillStyle::new(T::build_shader());
        let mat = cast_material_smallvec(material.into_material());
        // SAFETY: The casted material has 'static lifetime, which safely outlives 'b.
        // We transmute here because SmallVec/MaterialCustomization invariance prevents coercion.
        style.material = unsafe {
            std::mem::transmute::<
                std::option::Option<
                    smallvec::SmallVec<[adas_renderer::MaterialCustomization<'_>; 8]>,
                >,
                std::option::Option<
                    smallvec::SmallVec<[adas_renderer::MaterialCustomization<'_>; 8]>,
                >,
            >(Some(mat))
        };
        style
    }

    /// Provide raw material uniforms directly.
    pub fn with_material_customization(
        mut self,
        material: smallvec::SmallVec<[MaterialCustomization<'a>; 8]>,
    ) -> Self {
        self.material = Some(material);
        self
    }
}

/// Internal context containing mesh and tessellation state pooled across frames.
pub struct FrameContext {
    /// Active 3D allocations retained throughout drawing sequences.
    pub geometry_pool: Vec<Box<RenderGeometry>>,
    /// Used pool geometries counter preventing leaks.
    pub used_this_frame: usize,
    /// Pre-allocated mutable target vector arrays for Lyon vertex ingestion.
    pub scratch_buffer: lyon_tessellation::VertexBuffers<model::Vertex, u32>,
    /// Persisted structure capable of tessellating unclosed polylines into strokes.
    pub stroke_tessellator: lyon_tessellation::StrokeTessellator,
    /// Persisted structure capable of tessellating closed polygon chains into surfaces.
    pub fill_tessellator: lyon_tessellation::FillTessellator,
    /// Internal queue of rendering instructions that defer pushing to the renderer.
    pub commands_pool: Vec<Vec<RenderCommand<'static>>>,
    /// Toggles buffer commits, ideal for synthetic backend benchmarks.
    pub skip_gl_upload: bool,
}

impl Default for FrameContext {
    fn default() -> Self {
        Self::new()
    }
}

impl FrameContext {
    /// Allocates an empty frame state context.
    pub fn new() -> Self {
        Self {
            geometry_pool: Vec::new(),
            used_this_frame: 0,
            scratch_buffer: lyon_tessellation::VertexBuffers::new(),
            stroke_tessellator: lyon_tessellation::StrokeTessellator::new(),
            fill_tessellator: lyon_tessellation::FillTessellator::new(),
            commands_pool: Vec::new(),
            skip_gl_upload: false,
        }
    }

    /// Clears allocations returning structures back to an origin state representing T=0.
    pub fn begin_frame(&mut self) {
        self.used_this_frame = 0;
    }
}

/// The immediate-mode drawing API for a single frame.
///
/// `Frame` provides methods to clear the screen, draw custom 2D paths (`stroke_path2d`, `fill_path2d`),
/// and queue 3D models.
///
/// ## Example
/// ```rust
/// # use viz_framework::{Frame, FrameContext, Color, Path2D, StrokeStyle};
/// # // we can't easily mock adas_renderer::Renderer here for a doctest
/// # // so this is illustrative
/// # fn dummy_shader() -> adas_renderer::model::Shader {
/// #     adas_renderer::model::Shader {
/// #         vertex_source: "".into(),
/// #         fragment_source: "".into(),
/// #         hash: 0,
/// #         uniforms: std::borrow::Cow::Borrowed(&[]),
/// #         blend: false,
/// #         double_sided: false,
/// #     }
/// # }
/// # fn draw_frame(frame: &mut Frame) {
/// frame.clear(Color::from_u8s(0, 0, 0, 255));
///
/// let line = Path2D::from(vec![(0.0, 0.0), (1.0, 1.0)]);
/// frame.stroke_path2d(line, StrokeStyle::new(dummy_shader()).with_color(Color::WHITE));
/// # }
/// ```
pub struct Frame<'a, 'c> {
    commands: Vec<RenderCommand<'c>>,
    /// Active reference directly communicating buffer offsets to the inner GL wrapper.
    pub renderer: &'a mut Renderer,
    /// Extrapolated state storage bridging multiple frames for zero-allocation patterns.
    pub ctx: &'a mut FrameContext,
}

impl<'a, 'c> Frame<'a, 'c> {
    /// Leases contextual arrays to spawn a new Frame bound rendering pass.
    pub fn new(renderer: &'a mut Renderer, ctx: &'a mut FrameContext) -> Self {
        let commands = ctx.commands_pool.pop().unwrap_or_default();
        // SAFETY: Safely coerce the lifetime of the pooled commands vector to match
        // the frame. This is safe because we clear the commands vector on drop/return,
        // ensuring no invalid references escape.
        let commands = unsafe {
            std::mem::transmute::<Vec<RenderCommand<'static>>, Vec<RenderCommand<'c>>>(commands)
        };
        Self { commands, renderer, ctx }
    }

    /// Evaluates `lyon` stroked subpaths utilizing the contextual `StrokeStyle`.
    pub fn stroke_path2d(&mut self, path: impl Into<Path2D>, style: StrokeStyle<'c>) {
        let p = path.into();
        if p.is_empty() {
            return;
        }

        self.ctx.scratch_buffer.vertices.clear();
        self.ctx.scratch_buffer.indices.clear();

        let stroke_options =
            lyon_tessellation::StrokeOptions::default().with_line_width(style.width);
        let color_array = style.color.as_f32_array();

        let mut build_path = |subpath: &[Vec2], closed: bool| {
            if subpath.is_empty() {
                return;
            }

            let iter = subpath
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let point = lyon_tessellation::math::point(p.x, p.y);
                    if i == 0 {
                        lyon_tessellation::path::PathEvent::Begin { at: point }
                    } else {
                        lyon_tessellation::path::PathEvent::Line {
                            to: point,
                            from: lyon_tessellation::math::point(
                                subpath[i - 1].x,
                                subpath[i - 1].y,
                            ),
                        }
                    }
                })
                .chain(if closed {
                    let last = subpath.last().unwrap();
                    let first = subpath.first().unwrap();
                    Some(lyon_tessellation::path::PathEvent::End {
                        last: lyon_tessellation::math::point(last.x, last.y),
                        first: lyon_tessellation::math::point(first.x, first.y),
                        close: true,
                    })
                } else {
                    let last = subpath.last().unwrap();
                    let first = subpath.first().unwrap();
                    Some(lyon_tessellation::path::PathEvent::End {
                        last: lyon_tessellation::math::point(last.x, last.y),
                        first: lyon_tessellation::math::point(first.x, first.y),
                        close: false,
                    })
                });

            if let Err(e) = self.ctx.stroke_tessellator.tessellate(
                iter,
                &stroke_options,
                &mut lyon_tessellation::BuffersBuilder::new(
                    &mut self.ctx.scratch_buffer,
                    |v: lyon_tessellation::StrokeVertex| model::Vertex {
                        position: [v.position().x, style.elevation, -v.position().y],
                        normal: [0.0, 1.0, 0.0],
                        color_0: color_array,
                        ..Default::default()
                    },
                ),
            ) {
                println!("Warning: Failed to tessellate stroke path: {:?}", e);
            }
        };

        if let Some(dash_pattern) = &style.dash_pattern {
            let sum: f32 = dash_pattern.iter().sum();
            if !dash_pattern.is_empty() && sum > 0.0 {
                let mut offset = style.dash_offset % sum;
                if offset < 0.0 {
                    offset += sum;
                }

                let mut dash_idx = 0;
                let mut drawing = true;
                while offset >= dash_pattern[dash_idx] {
                    offset -= dash_pattern[dash_idx];
                    dash_idx = (dash_idx + 1) % dash_pattern.len();
                    drawing = !drawing;
                }
                let mut dash_remaining = dash_pattern[dash_idx] - offset;

                let mut current_subpath = Vec::with_capacity(64);

                let mut current_point = p.points[0];
                if drawing {
                    current_subpath.push(current_point);
                }

                for i in 1..p.points.len() {
                    let target_point = p.points[i];
                    let mut segment_vec = target_point - current_point;
                    let mut segment_len = segment_vec.length();

                    while segment_len > 0.0 {
                        if segment_len <= dash_remaining {
                            if drawing {
                                current_subpath.push(target_point);
                            } else {
                                current_point = target_point;
                                current_subpath.clear();
                                current_subpath.push(current_point);
                            }
                            dash_remaining -= segment_len;
                            segment_len = 0.0;
                            current_point = target_point;
                            if dash_remaining <= 0.0001 {
                                dash_idx = (dash_idx + 1) % dash_pattern.len();
                                dash_remaining = dash_pattern[dash_idx];
                                drawing = !drawing;
                                if drawing {
                                    current_subpath.clear();
                                    current_subpath.push(current_point);
                                } else {
                                    if current_subpath.len() > 1 {
                                        build_path(&current_subpath, false);
                                    }
                                    current_subpath.clear();
                                }
                            }
                        } else {
                            let dir = segment_vec / segment_len;
                            let mid_point = current_point + dir * dash_remaining;
                            if drawing {
                                current_subpath.push(mid_point);
                                if current_subpath.len() > 1 {
                                    build_path(&current_subpath, false);
                                }
                                current_subpath.clear();
                            } else {
                                current_subpath.clear();
                                current_subpath.push(mid_point);
                            }
                            current_point = mid_point;
                            segment_vec = target_point - current_point;
                            segment_len = segment_vec.length();

                            dash_idx = (dash_idx + 1) % dash_pattern.len();
                            dash_remaining = dash_pattern[dash_idx];
                            drawing = !drawing;
                            if drawing {
                                current_subpath.push(current_point);
                            }
                        }
                    }
                }
                if drawing && current_subpath.len() > 1 {
                    build_path(&current_subpath, false);
                }
            } else {
                build_path(&p.points, p.closed);
            }
        } else {
            build_path(&p.points, p.closed);
        }

        if self.ctx.scratch_buffer.indices.is_empty() {
            return;
        }

        let shader = style.shader;

        let primitive = RenderGeometryPrimitive {
            index_offset: 0,
            count: self.ctx.scratch_buffer.indices.len(),
            shader,
            material_name: None,
        };

        let pool_index = self.ctx.used_this_frame;
        if self.ctx.skip_gl_upload {
            // In a pure tessellation benchmark, we just want to run the Lyon engines
            // and skip touching the GL contexts or maintaining the render command queue.
            return;
        }

        if pool_index == self.ctx.geometry_pool.len() {
            let render_geom = self.renderer.load_geometry(
                &self.ctx.scratch_buffer.vertices,
                &self.ctx.scratch_buffer.indices,
                &[primitive],
                &[],
            );
            self.ctx.geometry_pool.push(Box::new(render_geom));
        } else {
            self.renderer.update_geometry(
                &mut self.ctx.geometry_pool[pool_index],
                &self.ctx.scratch_buffer.vertices,
                &self.ctx.scratch_buffer.indices,
                &[primitive],
            );
        }
        self.ctx.used_this_frame += 1;

        let geometry_ref = self.ctx.geometry_pool[pool_index].as_ref();
        let geometry_ptr: *const RenderGeometry = geometry_ref;
        // SAFETY: Extending the lifetime of the geometry reference to 'a to store it in
        // the command list. This is safe because the geometry pool is owned by the
        // context which outlives the frame, and the command list is explicitly cleared
        // when the frame is dropped.
        let geometry_ref = unsafe { &*geometry_ptr };

        self.commands.push(RenderCommand::Geometry {
            geometry: geometry_ref,
            transform: Mat4::IDENTITY, // default identity
            material: style.material,
            z_order: style.z_order,
        });
    }

    /// Evaluates `lyon` filled geometries utilizing the contextual `FillStyle`.
    pub fn fill_path2d(&mut self, path: impl Into<Path2D>, style: FillStyle<'c>) {
        let p = path.into();
        if p.is_empty() {
            return;
        }

        self.ctx.scratch_buffer.vertices.clear();
        self.ctx.scratch_buffer.indices.clear();

        let iter = p
            .points
            .iter()
            .enumerate()
            .map(|(i, pt)| {
                let point = lyon_tessellation::math::point(pt.x, pt.y);
                if i == 0 {
                    lyon_tessellation::path::PathEvent::Begin { at: point }
                } else {
                    lyon_tessellation::path::PathEvent::Line {
                        to: point,
                        from: lyon_tessellation::math::point(p.points[i - 1].x, p.points[i - 1].y),
                    }
                }
            })
            .chain(if p.closed {
                let last = p.points.last().unwrap();
                let first = p.points.first().unwrap();
                Some(lyon_tessellation::path::PathEvent::End {
                    last: lyon_tessellation::math::point(last.x, last.y),
                    first: lyon_tessellation::math::point(first.x, first.y),
                    close: true,
                })
            } else {
                let last = p.points.last().unwrap();
                let first = p.points.first().unwrap();
                Some(lyon_tessellation::path::PathEvent::End {
                    last: lyon_tessellation::math::point(last.x, last.y),
                    first: lyon_tessellation::math::point(first.x, first.y),
                    close: false,
                })
            });

        let color_array = style.color.as_f32_array();

        if let Err(e) = self.ctx.fill_tessellator.tessellate(
            iter,
            &lyon_tessellation::FillOptions::default(),
            &mut lyon_tessellation::BuffersBuilder::new(
                &mut self.ctx.scratch_buffer,
                |v: lyon_tessellation::FillVertex| model::Vertex {
                    position: [v.position().x, style.elevation, -v.position().y],
                    normal: [0.0, 1.0, 0.0],
                    color_0: color_array,
                    ..Default::default()
                },
            ),
        ) {
            println!("Warning: Failed to tessellate fill path: {:?}", e);
            return;
        }

        let shader = style.shader;

        let primitive = RenderGeometryPrimitive {
            index_offset: 0,
            count: self.ctx.scratch_buffer.indices.len(),
            shader,
            material_name: None,
        };

        let pool_index = self.ctx.used_this_frame;
        if self.ctx.skip_gl_upload {
            // In a pure tessellation benchmark, we just want to run the Lyon engines
            // and skip touching the GL contexts or maintaining the render command queue.
            return;
        }

        if pool_index == self.ctx.geometry_pool.len() {
            let render_geom = self.renderer.load_geometry(
                &self.ctx.scratch_buffer.vertices,
                &self.ctx.scratch_buffer.indices,
                &[primitive],
                &[],
            );
            self.ctx.geometry_pool.push(Box::new(render_geom));
        } else {
            self.renderer.update_geometry(
                &mut self.ctx.geometry_pool[pool_index],
                &self.ctx.scratch_buffer.vertices,
                &self.ctx.scratch_buffer.indices,
                &[primitive],
            );
        }
        self.ctx.used_this_frame += 1;

        let geometry_ref = self.ctx.geometry_pool[pool_index].as_ref();
        let geometry_ptr: *const RenderGeometry = geometry_ref;
        // SAFETY: Extending the lifetime of the geometry reference to 'a to store it in
        // the command list. This is safe because the geometry pool is owned by the
        // context which outlives the frame, and the command list is explicitly cleared
        // when the frame is dropped.
        let geometry_ref = unsafe { &*geometry_ptr };

        self.commands.push(RenderCommand::Geometry {
            geometry: geometry_ref,
            transform: Mat4::IDENTITY, // default identity
            material: style.material,
            z_order: style.z_order,
        });
    }

    /// Adds a camera-aligned or static texture billboard to the draw stack.
    pub fn draw_billboard(&mut self, billboard: Billboard, camera_pos: Vec3) {
        let _matrix = billboard.calculate_matrix(camera_pos);
        // Map to a cached quad geometry and push RenderCommand
    }

    /// Emits a screen wipe back to a specific background color layer.
    pub fn clear(&mut self, color: crate::Color) {
        self.commands.push(RenderCommand::Clear {
            r: color.r() as f32 / 255.0,
            g: color.g() as f32 / 255.0,
            b: color.b() as f32 / 255.0,
            a: color.a() as f32 / 255.0,
        });
    }

    /// Defers a 3D instantiated external model mesh directly via transform hierarchies.
    pub fn draw_model(
        &mut self,
        model: &'c adas_renderer::RenderModel,
        transform: Mat4,
        opacity: f32,
        node_customizations: Option<smallvec::SmallVec<[adas_renderer::NodeCustomization<'c>; 32]>>,
        materials: Option<smallvec::SmallVec<[MaterialCustomization<'static>; 8]>>,
    ) {
        self.commands.push(RenderCommand::Model {
            model,
            transform,
            opacity,
            node_customizations,
            material: materials.map(cast_material_smallvec),
        });
    }

    /// Transmits arbitrary loaded geometries into the inner pipeline.
    pub fn draw_geometry(
        &mut self,
        geometry: &'c adas_renderer::RenderGeometry,
        transform: Mat4,
        material: Option<smallvec::SmallVec<[MaterialCustomization<'static>; 8]>>,
        z_order: Option<i16>,
    ) {
        self.commands.push(RenderCommand::Geometry {
            geometry,
            transform,
            material: material.map(cast_material_smallvec),
            z_order,
        });
    }

    /// Translates inner queued sequences converting to underlying context flushes.
    pub fn render(self, camera: &adas_renderer::Camera) {
        self.renderer.draw(camera, &self.commands);
    }
}

impl<'a, 'c> Drop for Frame<'a, 'c> {
    fn drop(&mut self) {
        let mut commands = std::mem::take(&mut self.commands);
        commands.clear();
        // SAFETY: We clear the commands list before transmuting its lifetime back to
        // 'static to return it to the pool. This ensures no short-lived references
        // escape the frame.
        let commands = unsafe {
            std::mem::transmute::<Vec<RenderCommand<'c>>, Vec<RenderCommand<'static>>>(commands)
        };
        self.ctx.commands_pool.push(commands);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dummy_shader() -> model::Shader {
        model::Shader {
            vertex_source: "".into(),
            fragment_source: "".into(),
            hash: 0,
            uniforms: std::borrow::Cow::Borrowed(&[]),
            blend: false,
            double_sided: false,
        }
    }

    #[test]
    fn test_styles_and_cache_default() {
        let stroke = StrokeStyle::new(dummy_shader());
        assert_eq!(stroke.width, 0.1);
        assert_eq!(stroke.elevation, 0.0);

        let fill = FillStyle::new(dummy_shader());
        assert_eq!(fill.elevation, 0.0);

        let cache = FrameContext::new();
        assert!(cache.geometry_pool.is_empty());
    }
}
