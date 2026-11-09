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
    camera::Camera,
    gl_shader::GlShader,
    gl_shadow::GlShadow,
    material::{MaterialCustomization, MaterialName},
    model, NodeCustomization,
};

use glow::HasContext;
use model::Uniform;
use std::collections::HashMap;

#[allow(clippy::too_many_arguments)]
fn draw_primitive(
    gl: &mut GlShadow,
    primitive: &model::Primitive,
    model_transform: &glam::Mat4,
    opacity: f32,
    custom_material: &Option<smallvec::SmallVec<[MaterialCustomization; 8]>>,
    camera: &Camera,
    shaders: &mut HashMap<u64, GlShader>,
    textures: &HashMap<usize, glow::Texture>,
) {
    let view_projection_matrix = camera.projection_matrix * camera.view_matrix;

    let mut custom_uniforms: Vec<Uniform> = Vec::new();

    // Either use a reference to the existing material uniforms, or build a new array.
    let uniforms = match custom_material {
        Some(customizations) => {
            let applicable =
                customizations.iter().find(|c| match (&c.name, &primitive.material_name) {
                    (MaterialName::Any, _) => true,
                    (MaterialName::Specific(name), Some(our_name)) => *name == our_name,
                    _ => false,
                });
            match applicable {
                Some(customization) => {
                    for u in primitive.shader.uniforms.as_ref() {
                        // Lame -- would be nice to not clone here.
                        custom_uniforms.push(u.clone());
                    }
                    // Would also be nice not to clone here, too.
                    custom_uniforms.extend(customization.uniforms.clone());
                    custom_uniforms.as_slice()
                }
                None => primitive.shader.uniforms.as_ref(),
            }
        }
        None => primitive.shader.uniforms.as_ref(),
    };

    // Bind and set up our shader.
    // SAFETY: The shader and textures maps contain valid glow objects. The `shader.bind` function
    // ensures correct OpenGL usage for binding the shader and its uniforms.
    unsafe {
        match shaders.get_mut(&primitive.shader.hash) {
            None => return,
            Some(shader) => shader.bind(
                gl,
                uniforms,
                model_transform,
                &view_projection_matrix,
                &camera.position,
                opacity,
                textures,
            ),
        }
    }

    gl.depth_mask(!primitive.shader.blend);
    gl.set_blend(primitive.shader.blend || opacity < 1.0);
    gl.set_cull_face(!primitive.shader.double_sided);
    // SAFETY: `gl.front_face` accepts standard glow enums (glow::CW, glow::CCW).
    unsafe {
        gl.front_face(if model_transform.determinant() < 0.0 { glow::CW } else { glow::CCW });
    }

    match primitive.draw_command {
        model::DrawCommand::DrawArrays { count, first } => {
            // SAFETY: `primitive.mode`, `first` and `count` are valid parameters for draw_arrays
            // provided by the model.
            unsafe {
                gl.draw_arrays(primitive.mode, first as _, count as _);
            }
        }
        model::DrawCommand::DrawElements { count, index_offset } => {
            // SAFETY: `primitive.mode`, `count`, and `index_offset` are valid parameters for
            // draw_elements provided by the model.
            unsafe {
                gl.draw_elements(primitive.mode, count as _, glow::UNSIGNED_INT, index_offset as _);
            }
        }
    };
}

/// A RenderNode wraps a node from a model (which correspond 1:1 with glTF nodes if the model was
/// imported from glTF).  A render node has a transform and can contain child nodes and primitives
/// to be rendered.
pub struct RenderNode {
    pub(crate) local_transform: glam::Mat4,
    // RenderGeometry updates the draw command after updating the underlying geometry.
    pub(crate) primitives: Vec<model::Primitive>,
    pub(crate) children: Vec<RenderNode>,
    pub(crate) name: Option<String>,
    #[allow(dead_code)]
    pub(crate) bounding_box: model::BoundingBox,
}

impl RenderNode {
    pub fn new(
        node: &model::Node,
        gl: &mut GlShadow,
        shaders: &mut HashMap<u64, GlShader>,
    ) -> RenderNode {
        // Compute the model transform; we will need to pull this out later on for animating
        // elements of models.
        let local_transform = glam::Mat4::from_scale_rotation_translation(
            glam::Vec3::from_array(node.scale),
            glam::Quat::from_xyzw(
                node.rotation[0],
                node.rotation[1],
                node.rotation[2],
                node.rotation[3],
            ),
            glam::Vec3::from_array(node.translation),
        );
        let mut loaded = RenderNode {
            primitives: node.primitives.clone(),
            children: Vec::with_capacity(node.children.len()),
            local_transform,
            name: node.name.clone(),
            bounding_box: node.bounding_box,
        };

        // load the shaders for each primitive into OpenGL
        for primitive in &node.primitives {
            shaders.entry(primitive.shader.hash).or_insert_with(|| {
                // SAFETY: We have a valid `GlShadow` instance `gl`, which guarantees an OpenGL
                // context is active for the underlying `glow` API calls in `GlShader::new`.
                unsafe { GlShader::new(&primitive.shader, gl) }
            });
        }
        for child in &node.children {
            loaded.children.push(RenderNode::new(child, gl, shaders));
        }
        loaded
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        gl: &mut GlShadow,
        blend_pass: bool,
        parent_transform: &glam::Mat4,
        opacity: f32,
        custom_material: &Option<smallvec::SmallVec<[MaterialCustomization; 8]>>,
        node_customizations: &Option<smallvec::SmallVec<[NodeCustomization; 32]>>,
        camera: &Camera,
        shaders: &mut HashMap<u64, GlShader>,
        textures: &HashMap<usize, glow::Texture>,
    ) {
        let mut transform = parent_transform * self.local_transform;
        let mut visible = true;
        let mut local_opacity = opacity;

        // If there is a node transform for this node, apply the transform to this
        // node as well as its children.
        if let (Some(name), Some(nc)) = (&self.name, node_customizations) {
            let maybe_customization = nc.iter().find(|c| c.name == name);
            if let Some(customization) = maybe_customization {
                if let Some(tx) = customization.transform {
                    transform *= tx;
                }
                if let Some(opacity) = customization.opacity {
                    local_opacity *= opacity;
                }
                if let Some(v) = customization.visible {
                    visible = v;
                }
            }
        };

        if !visible || local_opacity <= 0.0 {
            return;
        }

        for primitive in &self.primitives {
            if primitive.shader.blend != blend_pass {
                continue;
            }
            draw_primitive(
                gl,
                primitive,
                &transform,
                local_opacity,
                custom_material,
                camera,
                shaders,
                textures,
            );
        }
        for child in &self.children {
            child.draw(
                gl,
                blend_pass,
                &transform,
                local_opacity,
                custom_material,
                node_customizations,
                camera,
                shaders,
                textures,
            );
        }
    }
}
