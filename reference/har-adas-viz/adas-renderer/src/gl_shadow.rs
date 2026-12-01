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

use crate::model;
use glow::*;
use std::ops::Deref;

/// GlShadow wraps an OpenGL context and shadows some state to avoid redundant assignments.
pub struct GlShadow {
    gl: glow::Context,
    clear_color: (f32, f32, f32, f32),
    active_program: Option<glow::Program>,
    depth_mask: bool,
    blend: bool,
    cull_face: bool,
    vbo: Option<glow::Buffer>,
    ebo: Option<glow::Buffer>,
}
impl GlShadow {
    pub fn new(gl: glow::Context) -> GlShadow {
        GlShadow {
            gl,
            clear_color: (0.0, 0.0, 0.0, 0.0),
            active_program: None,
            depth_mask: true,
            blend: false,
            cull_face: false,
            vbo: None,
            ebo: None,
        }
    }
    pub fn use_program(&mut self, shader_program: Option<glow::Program>) {
        if shader_program == self.active_program {
            return;
        }
        // SAFETY: The `shader_program` is a valid OpenGL program object identifier managed by
        // `glow`
        unsafe {
            self.gl.use_program(shader_program);
        }
        self.active_program = shader_program;
    }
    pub fn set_blend(&mut self, blend: bool) {
        if blend == self.blend {
            return;
        }
        // SAFETY: We are enabling/disabling a valid OpenGL capability state, `glow::BLEND`.
        unsafe {
            if blend {
                self.gl.enable(glow::BLEND);
            } else {
                self.gl.disable(glow::BLEND);
            }
        }
        self.blend = blend;
    }
    pub fn set_cull_face(&mut self, cull_face: bool) {
        if cull_face == self.cull_face {
            return;
        }
        // SAFETY: We are enabling/disabling a valid OpenGL capability state, `glow::CULL_FACE`.
        unsafe {
            if cull_face {
                self.gl.enable(glow::CULL_FACE);
            } else {
                self.gl.disable(glow::CULL_FACE);
            }
        }
        self.cull_face = cull_face;
    }
    pub fn clear_color(&mut self, r: f32, g: f32, b: f32, a: f32) {
        if self.clear_color == (r, g, b, a) {
            return;
        }
        // SAFETY: The provided f32 values are valid arguments to set the clear color.
        unsafe {
            self.gl.clear_color(r, g, b, a);
        }
        self.clear_color = (r, g, b, a);
    }
    pub fn depth_mask(&mut self, depth_mask: bool) {
        if self.depth_mask == depth_mask {
            return;
        }
        // SAFETY: The provided bool value is a valid argument to set the depth mask.
        unsafe {
            self.gl.depth_mask(depth_mask);
        }
        self.depth_mask = depth_mask;
    }
    /// Binds the given Element Buffer Object and Vertex Buffer Object to the active OpenGL context,
    /// tracking their state to avoid redundant binding calls.
    ///
    /// # Safety
    ///
    /// The caller must ensure that `vbo` and `ebo` are valid buffer identifiers created by the
    /// same OpenGL context managed by this `GlShadow` instance, and that they correspond
    /// to a valid Vertex Buffer Object and Element Buffer Object containing appropriate data.
    pub unsafe fn bind_vbo_ebo(&mut self, vbo: Option<glow::Buffer>, ebo: Option<glow::Buffer>) {
        if (vbo, ebo) == (self.vbo, self.ebo) {
            return;
        }
        // SAFETY: Caller guarantees valid GL context
        unsafe { self.gl.bind_buffer(glow::ARRAY_BUFFER, vbo) };
        // since we only support a single vertex type, tell gl where to find all of our attributes;
        // these calls to glVertexAttribPointer tell OpenGL how to parse our memory buffer to
        // extract the individual components of model::Vertex out. We assume that Rust performs a
        // tight packing of the fields, which it does since they're all multiples of the machine's
        // word size.
        //
        // There are various implementations of an "offset_of!" macro that we could use to calculate
        // the last parameter.
        let size = std::mem::size_of::<model::Vertex>() as i32;
        // POSITION
        // SAFETY: Caller guarantees valid GL context
        unsafe {
            self.gl.enable_vertex_attrib_array(0);
            self.gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, size, 0);
            // NORMAL
            self.gl.enable_vertex_attrib_array(1);
            self.gl.vertex_attrib_pointer_f32(
                1,
                3,
                glow::FLOAT,
                false,
                size,
                (std::mem::size_of::<f32>() * 3) as _,
            );
            // TANGENT
            self.gl.enable_vertex_attrib_array(2);
            self.gl.vertex_attrib_pointer_f32(
                2,
                4,
                glow::FLOAT,
                false,
                size,
                (std::mem::size_of::<f32>() * (3 + 3)) as _,
            );
            // TEXCOORD_0
            self.gl.enable_vertex_attrib_array(3);
            self.gl.vertex_attrib_pointer_f32(
                3,
                2,
                glow::FLOAT,
                false,
                size,
                (std::mem::size_of::<f32>() * (3 + 3 + 4)) as _,
            );
            // TEXCOORD_1
            self.gl.enable_vertex_attrib_array(4);
            self.gl.vertex_attrib_pointer_f32(
                4,
                2,
                glow::FLOAT,
                false,
                size,
                (std::mem::size_of::<f32>() * (3 + 3 + 4 + 2)) as _,
            );
            // COLOR_0
            self.gl.enable_vertex_attrib_array(5);
            self.gl.vertex_attrib_pointer_f32(
                5,
                4,
                glow::FLOAT,
                false,
                size,
                (std::mem::size_of::<f32>() * (3 + 3 + 4 + 2 + 2)) as _,
            );
            self.gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, ebo)
        };

        self.vbo = vbo;
        self.ebo = ebo;
    }
}
impl Deref for GlShadow {
    type Target = glow::Context;
    fn deref(&self) -> &glow::Context {
        &self.gl
    }
}
