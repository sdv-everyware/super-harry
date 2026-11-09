// Copyright (C) 2026 The Android Open Source Project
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

use crate::{
    camera::Camera, gl_shader::GlShader, gl_shadow::GlShadow, material::MaterialCustomization,
    model, render_node::RenderNode, texture,
};
use std::collections::HashMap;

use glow::HasContext;

/// RenderGeometryPrimitive associates a run of vertices with a shader.
#[derive(Debug)]
pub struct RenderGeometryPrimitive {
    /// Start offset in the indices to fetch vertices for triangles from.
    pub index_offset: usize,
    /// Number of vertices to create triangles from.
    pub count: usize,
    /// Shader to render vertices with.
    pub shader: model::Shader,
    /// The name of the "material" which this primitive & shader represent, if customization of
    /// materials when rendering is desired (use None if you only have one primative in a
    /// RenderGeometry or don't want to customize it).al customization when rendering).
    pub material_name: Option<String>,
}

/// RenderGeometry represents a vertex & index buffer of triangles, and the shaders to
/// render that buffer with. Because we target OpenGL SC, buffers are never deleted but
/// can be updated with new vertices and indices. For this reason, it is recommended
/// that a given scene have a static number of RenderGeometry instances which are updated
/// as needed, rather than creating new RenderGeometry instances each time an object
/// changes.
///
/// Because the vertex & index buffers are interpreted as individual triangles (i.e.:
/// GL_TRIANGLES) you can include many distinct objects in a single RenderGeometry
/// instance (and use different shaders to render them if desired), with no need for
/// degenerate triangles between them.
///
/// RenderGeometry instances are created and updated using [crate::Renderer]'s
/// `load_geometry` and `update_geometry` methods.
pub struct RenderGeometry {
    vbo: glow::Buffer,
    ebo: glow::Buffer,
    // We synthesize a RenderNode and model::Primitive for our custom geometry, and then
    // we can later update the index count if we receive new data to draw (with the same
    // shader).
    pub(crate) root: RenderNode,
    // We don't yet support textures on RenderGeometry, so this will always be empty.
    textures: HashMap<usize, glow::Texture>,
}

impl RenderGeometry {
    pub(crate) fn new(
        vertices: &[model::Vertex],
        indices: &[u32],
        primitives: &[RenderGeometryPrimitive],
        gl: &mut GlShadow,
        shaders: &mut HashMap<u64, GlShader>,
        textures: &[model::Texture],
    ) -> RenderGeometry {
        // First create some buffers and upload our geometry and indices.
        // SAFETY: `gl.create_buffer` requires an active OpenGL context, which is guaranteed by
        // the `&mut GlShadow` reference `gl`.
        let vbo = unsafe { gl.create_buffer().unwrap() };
        // SAFETY: `gl.create_buffer` requires an active OpenGL context, which is guaranteed by
        // the `&mut GlShadow` reference `gl`.
        let ebo = unsafe { gl.create_buffer().unwrap() };

        let node = model::Node {
            name: None,
            rotation: [1.0, 0.0, 0.0, 0.0],
            translation: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            bounding_box: model::BoundingBox { min: [0.0, 0.0, 0.0], max: [0.0, 0.0, 0.0] },
            children: Vec::new(),
            primitives: Vec::new(),
        };
        // SAFETY: `load_textures` uses OpenGL features that require an active context, which is
        // guaranteed by the mutable `GlShadow` reference.
        let textures = unsafe { texture::load_textures(textures, gl) };
        let mut us =
            RenderGeometry { vbo, ebo, root: RenderNode::new(&node, gl, shaders), textures };

        us.update(gl, vertices, indices, primitives, shaders);

        us
    }
    pub(crate) fn update(
        &mut self,
        gl: &mut GlShadow,
        vertices: &[model::Vertex],
        indices: &[u32],
        primitives: &[RenderGeometryPrimitive],
        shaders: &mut HashMap<u64, GlShader>,
    ) {
        // SAFETY: We have a valid `GlShadow` instance, meaning an OpenGL context is active.
        // We ensure that `vertices` and `indices` slices are safely converted into raw byte slices
        // with the correct byte size before passing them to the underlying `glow` buffer data
        // functions.
        unsafe {
            gl.bind_vbo_ebo(Some(self.vbo), Some(self.ebo));
            if vertices.is_empty() {
                gl.buffer_data_size(glow::ARRAY_BUFFER, 0, glow::STATIC_DRAW);
            } else {
                let vertex_buffer_size = std::mem::size_of_val(vertices);
                let vertex_buffer_data =
                    std::slice::from_raw_parts(vertices.as_ptr() as *const u8, vertex_buffer_size);
                gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, vertex_buffer_data, glow::STATIC_DRAW);
            }

            if indices.is_empty() {
                gl.buffer_data_size(glow::ELEMENT_ARRAY_BUFFER, 0, glow::STATIC_DRAW);
            } else {
                let element_buffer_size = std::mem::size_of_val(indices);
                let element_buffer_data =
                    std::slice::from_raw_parts(indices.as_ptr() as *const u8, element_buffer_size);
                gl.buffer_data_u8_slice(
                    glow::ELEMENT_ARRAY_BUFFER,
                    element_buffer_data,
                    glow::STATIC_DRAW,
                );
            }
        }

        self.root.primitives.clear();
        self.root.primitives.extend(primitives.iter().map(|p| {
            // For performance reasons, would prefer that callers not add shaders after the first
            // frame, but the API permits it, so we check for any shaders with new hashes here.
            shaders.entry(p.shader.hash).or_insert_with(|| {
                // SAFETY: We have a valid `GlShadow` instance `gl`, which guarantees an OpenGL
                // context is active for the underlying `glow` API calls in `GlShader::new`.
                unsafe { GlShader::new(&p.shader, gl) }
            });
            model::Primitive {
                material_name: p.material_name.clone(),
                draw_command: model::DrawCommand::DrawElements {
                    count: p.count as _,
                    index_offset: p.index_offset as _,
                },
                mode: glow::TRIANGLES,
                shader: p.shader.clone(),
            }
        }));
    }
    pub(crate) fn draw(
        &self,
        transform: &glam::Mat4,
        custom_material: &Option<smallvec::SmallVec<[MaterialCustomization; 8]>>,
        blend_pass: bool,
        camera: &Camera,
        gl: &mut GlShadow,
        shaders: &mut HashMap<u64, GlShader>,
    ) {
        // SAFETY: We have a valid `GlShadow` instance `gl` and valid buffer identifiers
        // `self.vbo` and `self.ebo` assigned during construction, which are safe to bind
        // to the active OpenGL context.
        unsafe {
            gl.bind_vbo_ebo(Some(self.vbo), Some(self.ebo));
        }
        self.root.draw(
            gl,
            blend_pass,
            transform,
            1.0,
            custom_material,
            &None,
            camera,
            shaders,
            &self.textures,
        );
    }
}
