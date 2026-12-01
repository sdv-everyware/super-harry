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
    model, render_node::RenderNode, texture, NodeCustomization,
};
use glow::HasContext;
use std::{collections::HashMap, io::Read};

// Find the node transform of a named node within a model via a linear search
fn find_named_node_transform(roots: &Vec<RenderNode>, name: &str) -> Option<glam::Mat4> {
    for node in roots {
        if let Some(node_name) = &node.name {
            if node_name == name {
                return Some(node.local_transform);
            }
        }
        let child_node = find_named_node_transform(&node.children, name);
        if let Some(child_transform) = child_node {
            return Some(node.local_transform * child_transform);
        }
    }
    None
}

#[inline(never)]
fn custom_binary_pack<const COUNT: usize>(data: &[f32; COUNT], buffer: &mut Vec<u8>) {
    for v in data.iter() {
        let d = v.to_le_bytes();
        for pos in d.iter() {
            buffer.push(*pos);
        }
    }
}

/// An optimized representation of a multi-mesh 3D model, loaded and ready for rendering.
pub struct RenderModel {
    vbo: glow::Buffer,
    ebo: glow::Buffer,
    roots: Vec<RenderNode>,
    textures: HashMap<usize, glow::Texture>,
    bounding_box: model::BoundingBox,
}
impl RenderModel {
    pub(crate) fn new_collection(
        mut resource: impl Read,
        gl: &mut GlShadow,
        shaders: &mut HashMap<u64, GlShader>,
    ) -> Result<Vec<RenderModel>, bincode::error::DecodeError> {
        // Load our model collection
        let model_collection: model::ModelCollection =
            bincode::serde::decode_from_std_read(&mut resource, bincode::config::legacy())?;

        // This operation shows correct data for all toolchains
        // for vertex in model_collection.vertices.iter() {
        //     println!("P:{},{},{}", vertex.position[0], vertex.position[1], vertex.position[2]);
        //     println!("N:{},{},{}", vertex.normal[0], vertex.normal[1], vertex.normal[2]);
        //     println!("T:{},{}", vertex.tex_coord_0[0], vertex.tex_coord_0[1]);
        // }

        // SAFETY: We have a valid `GlShadow` instance `gl`, which guarantees an OpenGL context is
        // active. We unpack raw byte data and upload it to freshly created buffer allocations via
        // glow API calls.
        let (vbo, ebo) = unsafe {
            // Now load the vertex buffer; we don't use Vertex Array Objects to track bindings
            // because they are unavailable in OpenGL SC.
            // (We might have to use Vertex Array Objects on OpenGL ES, however, because the
            // implicit VAO that we use on non-SC OpenGL isn't available on ES).
            let vbo = gl.create_buffer().unwrap(); // XXX: unwrap!
            let ebo = gl.create_buffer().unwrap(); // XXX: unwrap!
            gl.bind_vbo_ebo(Some(vbo), Some(ebo));

            // on the qnx-std toolchain (even for a linux x64 target) the vertices array is corrupt
            // maybe the result of incorrect (or correct?) alignment in the toolchain.
            // let buffer_size =
            //     model_collection.vertices.len() * std::mem::size_of::<model::Vertex>();
            // let buffer_data = model_collection.vertices.as_ptr() as *const u8;
            // let vertices = std::slice::from_raw_parts(buffer_data, buffer_size);

            // To overcome the above alignment issues, we manually pack the vertices data.
            let mut vertices = Vec::new();
            for vertex in model_collection.vertices.iter() {
                custom_binary_pack(&vertex.position, &mut vertices);
                custom_binary_pack(&vertex.normal, &mut vertices);
                custom_binary_pack(&vertex.tangent, &mut vertices);
                custom_binary_pack(&vertex.tex_coord_0, &mut vertices);
                custom_binary_pack(&vertex.tex_coord_1, &mut vertices);
                custom_binary_pack(&vertex.color_0, &mut vertices);
            }

            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, vertices.as_slice(), glow::STATIC_DRAW);

            // Load the index buffer
            if !model_collection.indices.is_empty() {
                let buffer_size = model_collection.indices.len() * std::mem::size_of::<u32>();
                let buffer_data = model_collection.indices.as_ptr() as *const u8;
                let indices = std::slice::from_raw_parts(buffer_data, buffer_size);

                gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, indices, glow::STATIC_DRAW);
            }

            (vbo, ebo)
        };

        // We share the vbo and ebo with all models. Since we don't free them (or only free them)
        let result: Vec<RenderModel> = model_collection
            .models
            .iter()
            .map(|model| RenderModel::new_with_model(vbo, ebo, model, gl, shaders))
            .collect();

        Ok(result)
    }

    fn new_with_model(
        vbo: glow::Buffer,
        ebo: glow::Buffer,
        model: &model::Model,
        gl: &mut GlShadow,
        shaders: &mut HashMap<u64, GlShader>,
    ) -> RenderModel {
        // First load the render nodes that make up this model.
        let roots: Vec<RenderNode> =
            model.roots.iter().map(|node| RenderNode::new(node, gl, shaders)).collect();

        // Load all of the textures.
        // SAFETY: `load_textures` utilizes an active OpenGL context, guaranteed by
        // the `&mut GlShadow` reference `gl`.
        let textures = unsafe { texture::load_textures(&model.textures, gl) };

        RenderModel { vbo, ebo, roots, textures, bounding_box: model.bounding_box }
    }

    /// Reference the model's overall bounding box.
    pub fn bounding_box(&self) -> &model::BoundingBox {
        &self.bounding_box
    }

    /// Return the model transform for a named node. This transform also has the transforms of any
    /// parent nodes applied.
    ///
    /// If no node with the given name is found, then None is returned.
    pub fn node_transform(&self, node_name: &str) -> Option<glam::Mat4> {
        find_named_node_transform(&self.roots, node_name)
    }

    #[inline(never)]
    pub(crate) fn centroid(&self) -> glam::Vec3 {
        glam::Vec3::new(
            (self.bounding_box.min[0] + self.bounding_box.max[0]) / 2.0,
            (self.bounding_box.min[1] + self.bounding_box.max[1]) / 2.0,
            (self.bounding_box.min[2] + self.bounding_box.max[2]) / 2.0,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw(
        &self,
        transform: &glam::Mat4,
        opacity: f32,
        custom_material: &Option<smallvec::SmallVec<[MaterialCustomization; 8]>>,
        node_customizations: &Option<smallvec::SmallVec<[NodeCustomization; 32]>>,
        blend_pass: bool,
        camera: &Camera,
        gl: &mut GlShadow,
        shaders: &mut HashMap<u64, GlShader>,
    ) {
        // SAFETY: We have a valid `GlShadow` instance `gl` and valid buffer identifiers `self.vbo`
        // and `self.ebo` assigned during construction, which are safe to bind to the active OpenGL
        // context.
        unsafe {
            gl.bind_vbo_ebo(Some(self.vbo), Some(self.ebo));
        }

        // Two passes are called from above; first pass is opaque objects, second pass is
        // translucent.
        for node in &self.roots {
            node.draw(
                gl,
                blend_pass,
                transform,
                opacity,
                custom_material,
                node_customizations,
                camera,
                shaders,
                &self.textures,
            );
        }
    }
}
