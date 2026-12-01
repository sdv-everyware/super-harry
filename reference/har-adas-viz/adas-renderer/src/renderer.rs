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
    camera::Camera, gl_shader::GlShader, gl_shadow::GlShadow, gl_util,
    material::MaterialCustomization, model, node::NodeCustomization,
    render_geometry::RenderGeometry, render_geometry::RenderGeometryPrimitive,
    render_model::RenderModel,
};

use glow::*;
#[cfg(not(target_arch = "wasm32"))]
use std::ffi::c_void;
use std::{collections::HashMap, io};

#[cfg(not(target_arch = "wasm32"))]
const TEXTURE_CUBEMAP_SEAMLESS: u32 = 0x884f; // Not needed on GL ES 3.0, but needed on desktop GL.
const STENCIL_MASK_CLEAR_VALUE: u8 = 0x0; // Default alpha value when stencil mask turned on

/// The Renderer takes a list of RenderCommands describing what it should paint and where. This
/// allows multiple instances of the same model to be painted with different transforms and material
/// customizations.
#[allow(clippy::large_enum_variant)]
#[derive(Clone)]
pub enum RenderCommand<'a> {
    /// Clear causes the renderer to clear the depth buffer, and clear the color buffer to the
    /// specified color.
    Clear {
        /// Red clear value (0.0 to 1.0)
        r: f32,
        /// Green clear value (0.0 to 1.0)
        g: f32,
        /// Blue clear value (0.0 to 1.0)
        b: f32,
        /// Alpha clear value (0.0 to 1.0)
        a: f32,
    },
    /// Render a model with the given transform and opacity. Additionally materials and transforms
    /// of nodes can be optionally customized.
    Model {
        /// The model to render, loaded via Renderer::load_model_collection.
        model: &'a RenderModel,
        /// The model transform. The view transform is derived from the camera parameter given to
        /// the render method.
        transform: glam::Mat4,
        /// The opacity to render the model with. Using opacity costs extra memory bandwidth for
        /// blending, and extra command dispatch overhead because a depth-buffer pre-pass is
        /// performed to ensure that faces of the model that are occluded by other parts of the
        /// model (self occlusion) don't have their opacity improperly blend.
        opacity: f32,
        /// Optional customizations to the materials of the model. Customizations come in the form
        /// of override uniform values to the shader that the models use.
        material: Option<smallvec::SmallVec<[MaterialCustomization<'a>; 8]>>,
        /// Optional custom node customizations. The transform is mutliplied in on top of the parent
        /// transform so it doesn't replace the existing node transform. It is useful for
        /// implementing simple animations that affect the whole sub-hierarchy of models
        /// (without splitting it to multiple files). Node visibility and opacity can also be
        /// adjusted with this mechanism.
        node_customizations: Option<smallvec::SmallVec<[NodeCustomization<'a>; 32]>>,
    },
    /// Render a geometry object, created via Renderer::load_geometry. Geometry corresponds to a
    /// single mesh, so there are fewer customization options compared to RenderModel (because a
    /// model represents a group of hierarchically arranged primitives).
    Geometry {
        /// The geometry to render.
        geometry: &'a RenderGeometry,
        /// The transform to apply to the geometry.
        transform: glam::Mat4,
        /// Optional material customizations for the geometry.
        material: Option<smallvec::SmallVec<[MaterialCustomization<'a>; 8]>>,
        /// Optional Z ordering
        z_order: Option<i16>,
    },
}

#[allow(dead_code)]
#[derive(Copy, Clone, Debug, PartialEq)]
enum Depth {
    Clear,             // It's a clear command, it must come first.
    None,              // No depth information available, so draw early.
    ZIndexBefore(i16), // Specify a Z ordering for an item to draw before items with depth
    Translucent(f32),  // We have a depth value, and our object is translucent.
    Opaque(f32),       // We have a depth value, and our object is opaque.
    ZIndexAfter(i16),  // Specify a Z ordering for an item to draw after items with depth
}
impl Depth {
    // Return a numeric value for the phase so we only have to compare things that are equal.
    fn phase(&self) -> u8 {
        match self {
            Depth::Clear => 0,
            Depth::Opaque(_) => 1,
            Depth::None => 2,
            Depth::ZIndexBefore(_) => 3,
            Depth::Translucent(_) => 4,
            Depth::ZIndexAfter(_) => 5,
        }
    }
    // Return if this depth value can be compared against others. Depth values that are not
    // numbers cannot be compared.
    fn is_comparable(&self) -> bool {
        match self {
            Depth::Opaque(x) => x.is_normal() || *x == 0.0,
            Depth::Translucent(x) => x.is_normal() || *x == 0.0,
            _ => true,
        }
    }
}
struct CommandWithDepth<'a> {
    depth: Depth,
    command: RenderCommand<'a>,
}
impl Eq for Depth {}
impl PartialOrd for Depth {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Depth {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        // Using `unwrap_or(Equal)` gives us the same behavior as most other language's
        // sort method for NaN values, however we should have already removed them from
        // comparison prior to sorting using `Depth::is_comparable`.
        match (self, other) {
            // Front to back for opaque objects
            (Depth::Opaque(a), Depth::Opaque(b)) => {
                a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal)
            }
            // Back to front for translucent objects
            (Depth::Translucent(a), Depth::Translucent(b)) => {
                b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal)
            }
            // Low to high for objects with a specific Z index
            (Depth::ZIndexBefore(a), Depth::ZIndexBefore(b)) => {
                a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal)
            }
            (Depth::ZIndexAfter(a), Depth::ZIndexAfter(b)) => {
                a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal)
            }
            // No detailed comparison needed, just sort by render phase.
            (a, b) => a.phase().cmp(&b.phase()),
        }
    }
}
impl<'a> RenderCommand<'a> {
    fn to_command_with_depth(&self, model_view: &glam::Mat4) -> CommandWithDepth<'a> {
        let depth = match self {
            RenderCommand::Clear { .. } => Depth::Clear,
            RenderCommand::Model { model, transform, opacity, .. } => {
                let centroid = model.centroid();
                let local_model_view = model_view * transform;
                let position =
                    local_model_view * glam::vec4(centroid.x, centroid.y, centroid.z, 1.0);
                if *opacity < 1.0 {
                    Depth::Translucent(position.length())
                } else {
                    Depth::Opaque(position.length())
                }
            }
            RenderCommand::Geometry { geometry, z_order, .. } => {
                if let Some(z) = z_order {
                    Depth::ZIndexBefore(*z)
                } else if !geometry.root.primitives.is_empty()
                    && geometry.root.primitives[0].shader.blend
                {
                    Depth::Translucent(0.0)
                } else {
                    Depth::ZIndexAfter(0)
                }
            }
        };
        CommandWithDepth { depth, command: self.clone() }
    }
}

/// Internal function to render an individual render command
fn render(
    cmd: &RenderCommand,
    camera: &Camera,
    gl_shadow: &mut GlShadow,
    shaders: &mut HashMap<u64, GlShader>,
) {
    match cmd {
        RenderCommand::Clear { r, g, b, a } => {
            // SAFETY: We hold a valid `&mut GlShadow` which ensures an active OpenGL context for
            // these GL state changes and clear commands.
            unsafe {
                gl_shadow.depth_mask(true);
                gl_shadow.stencil_mask(0xff);
                gl_shadow.clear_color(*r, *g, *b, *a);
                gl_shadow.clear_stencil(STENCIL_MASK_CLEAR_VALUE as i32);
                gl_shadow.clear(
                    glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT | glow::STENCIL_BUFFER_BIT,
                );
            }
        }
        RenderCommand::Model { model, transform, opacity, material, node_customizations } => {
            // If we need to render the model with less than full opacity then we first paint
            // the opaque parts to the depth buffer so that we only render the surfaces closest
            // to the eye when we paint the model to the color buffer.
            if *opacity < 1.0 {
                // SAFETY: We hold a valid `&mut GlShadow` which ensures an active OpenGL context.
                unsafe { gl_shadow.color_mask(false, false, false, false) };
                model.draw(
                    transform,
                    // we could pass any opacity here, and any material customizations, because
                    // ideally the GL driver doesn't even run our fragment shader since we've
                    // disabled writes to the color buffer.
                    1.0,
                    &None,
                    node_customizations,
                    false,
                    camera,
                    gl_shadow,
                    shaders,
                );
                // Now that the depth buffer has been prepared, we can proceed to do a normal
                // paint.
                // SAFETY: We hold a valid `&mut GlShadow` which ensures an active OpenGL context.
                unsafe { gl_shadow.color_mask(true, true, true, true) };
            }
            // 1. Draw opaque parts of the model
            model.draw(
                transform,
                *opacity,
                material,
                node_customizations,
                false,
                camera,
                gl_shadow,
                shaders,
            );
            // 2. Draw translucent parts of the model
            model.draw(
                transform,
                *opacity,
                material,
                node_customizations,
                true,
                camera,
                gl_shadow,
                shaders,
            );
        }
        RenderCommand::Geometry { geometry, transform, material, .. } => {
            // 1. Draw opaque parts of the geometry.
            geometry.draw(transform, material, false, camera, gl_shadow, shaders);
            // 2. Draw translucent parts of the geometry.
            geometry.draw(transform, material, true, camera, gl_shadow, shaders);
        }
    }
}

/// Renderer is the main entry point to the vehicle.software safety critical rendering engine.
pub struct Renderer {
    gl_shadow: GlShadow,
    shaders: HashMap<u64, GlShader>,
    width: u32,
    height: u32,

    msaa_samples: u32,
    msaa_fbo: Option<glow::Framebuffer>,
    msaa_color: Option<glow::Renderbuffer>,
    msaa_depth_stencil: Option<glow::Renderbuffer>,
    resolve_fbo: Option<glow::Framebuffer>,
    resolve_color: Option<glow::Renderbuffer>,
}

impl Renderer {
    /// Create a new Renderer, using a function to resolve symbols in your OpenGL implementation and
    /// readers for the specular environment, diffuse environment and GGX lookup table textures.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new<F: FnMut(&str) -> *const c_void>(
        gl_sym: F,
        specular: impl io::Read + io::Seek,
        diffuse: impl io::Read + io::Seek,
        ggx_lookup: impl io::BufRead + io::Seek,
    ) -> io::Result<Renderer> {
        // SAFETY: The `gl_sym` loader function is assumed to return valid OpenGL function pointers
        // for the currently active context. This is a common pattern for OpenGL initialization.
        let gl = unsafe { glow::Context::from_loader_function(gl_sym) };
        Self::new_with_gl(gl, specular, diffuse, ggx_lookup)
    }

    /// Create a new Renderer from a WebGL2 context.
    #[cfg(target_arch = "wasm32")]
    pub fn new_web(
        webgl2_context: web_sys::WebGl2RenderingContext,
        specular: impl io::Read + io::Seek,
        diffuse: impl io::Read + io::Seek,
        ggx_lookup: impl io::BufRead + io::Seek,
    ) -> io::Result<Renderer> {
        let gl = glow::Context::from_webgl2_context(webgl2_context);
        Self::new_with_gl(gl, specular, diffuse, ggx_lookup)
    }

    fn new_with_gl(
        gl: glow::Context,
        specular: impl io::Read + io::Seek,
        diffuse: impl io::Read + io::Seek,
        ggx_lookup: impl io::BufRead + io::Seek,
    ) -> io::Result<Renderer> {
        // SAFETY: The provided `glow::Context` `gl` is assumed to be valid and active for the
        // current thread.
        // The GL state setup uses basic, universally supported OpenGL commands.
        unsafe {
            // Set up the GL context with our constant state.
            gl.enable(glow::DEPTH_TEST);
            #[cfg(not(target_arch = "wasm32"))]
            gl.enable(TEXTURE_CUBEMAP_SEAMLESS);
            gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
            // GL's default depth function is LESS; we use LEQUAL (less-than-or-equal-to) because we
            // render translucent objects by first drawing them to the depth buffer and then drawing
            // them to the color buffer (so that if the object self occludes, we don't render any
            // occluded faces thru the translucent face nearest to the camera).
            gl.depth_func(glow::LEQUAL);

            // Don't allow writes to the stencil buffer unless explicitly set
            gl.disable(glow::STENCIL_TEST);
            gl.stencil_op(glow::KEEP, glow::KEEP, glow::KEEP);
            gl.stencil_mask(0);

            // We upload these, bind them to some texture units, and then forget the IDs because we
            // never need them again (since they stay bound in those 3 units)
            let specular_tex_id = gl_util::upload_ktx(&gl, specular, true)?;
            let diffuse_tex_id = gl_util::upload_ktx(&gl, diffuse, true)?;
            let ggx_lookup_table_tex_id = gl_util::upload_raw_rgb(&gl, ggx_lookup)?;

            // Set up the samplers for our textures.
            // We always use texture units 0, 1 and 2 for the BRDF lookup, specular cube and diffuse
            // cube.
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(ggx_lookup_table_tex_id));
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as _);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as _);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as _);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as _);
            gl.active_texture(glow::TEXTURE1);
            gl.bind_texture(glow::TEXTURE_CUBE_MAP, Some(specular_tex_id));
            gl.tex_parameter_i32(
                glow::TEXTURE_CUBE_MAP,
                glow::TEXTURE_MAG_FILTER,
                glow::LINEAR as _,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_CUBE_MAP,
                glow::TEXTURE_MIN_FILTER,
                glow::LINEAR_MIPMAP_LINEAR as _,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_CUBE_MAP,
                glow::TEXTURE_WRAP_S,
                glow::CLAMP_TO_EDGE as _,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_CUBE_MAP,
                glow::TEXTURE_WRAP_T,
                glow::CLAMP_TO_EDGE as _,
            );
            gl.active_texture(glow::TEXTURE2);
            gl.bind_texture(glow::TEXTURE_CUBE_MAP, Some(diffuse_tex_id));
            gl.tex_parameter_i32(
                glow::TEXTURE_CUBE_MAP,
                glow::TEXTURE_MAG_FILTER,
                glow::LINEAR as _,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_CUBE_MAP,
                glow::TEXTURE_MIN_FILTER,
                glow::LINEAR_MIPMAP_LINEAR as _,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_CUBE_MAP,
                glow::TEXTURE_WRAP_S,
                glow::CLAMP_TO_EDGE as _,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_CUBE_MAP,
                glow::TEXTURE_WRAP_T,
                glow::CLAMP_TO_EDGE as _,
            );

            // GLES requires a vertex array object
            let vao = gl.create_vertex_array().unwrap(); // XXX: unwrap
            gl.bind_vertex_array(Some(vao));

            Ok(Renderer {
                gl_shadow: GlShadow::new(gl),
                shaders: HashMap::new(),
                width: 0,
                height: 0,
                msaa_samples: 4,
                msaa_fbo: None,
                msaa_color: None,
                msaa_depth_stencil: None,
                resolve_fbo: None,
                resolve_color: None,
            })
        }
    }

    /// Load a collection of models from a read stream. This model collection is assembled by the
    /// "convert" tool which is typically called from `build.rs` and creates a modelcollection file
    /// from a number of glTF input files.
    pub fn load_model_collection(
        &mut self,
        resource: impl std::io::Read,
    ) -> io::Result<Vec<RenderModel>> {
        let render_model =
            match RenderModel::new_collection(resource, &mut self.gl_shadow, &mut self.shaders) {
                Ok(render_model) => render_model,
                Err(e) => return Err(io::Error::other(e)),
            };
        Ok(render_model)
    }

    /// Load raw geometry from a list of vertices, indices and primitives. A RenderGeometry is
    /// returned, which is an opaque handle managed by Renderer.d buffers and the binding of
    /// triangles to shaders.
    pub fn load_geometry(
        &mut self,
        vertices: &[model::Vertex],
        indices: &[u32],
        primitives: &[RenderGeometryPrimitive],
        textures: &[model::Texture],
    ) -> RenderGeometry {
        RenderGeometry::new(
            vertices,
            indices,
            primitives,
            &mut self.gl_shadow,
            &mut self.shaders,
            textures,
        )
    }
    /// Update a RenderGeometry handle with new geometry. New shaders can be introduced at runtime
    /// by referencing them in the primitives list, however it is recommended that all shaders be
    /// included in the first frame in order to avoid dropped frames due to shader validation. In
    /// the future, only precompiled shaders will be supported in order to fix this problem
    /// entirely.
    pub fn update_geometry(
        &mut self,
        geometry: &mut RenderGeometry,
        vertices: &[model::Vertex],
        indices: &[u32],
        primitives: &[RenderGeometryPrimitive],
    ) {
        geometry.update(&mut self.gl_shadow, vertices, indices, primitives, &mut self.shaders);
    }

    #[doc(hidden)]
    pub fn _cover_load_textures(&self) {
        let dummy_texture = model::Texture {
            id: 999,
            width: 1,
            height: 1,
            format: model::TextureFormat::Ktx2,
            data: vec![0, 1, 2, 3], // invalid ktx2 data
            gen_mipmaps: false,
            sampler: model::Sampler { min_filter: 0, mag_filter: 0, wrap_s: 0, wrap_t: 0 },
        };
        // SAFETY: `load_textures` uses OpenGL features that require an active context, guaranteed
        // by `self.gl_shadow`.
        unsafe {
            let _ = crate::texture::load_textures(&[dummy_texture], &self.gl_shadow);
        }
    }

    /// Deletes all MSAA and resolve framebuffers/renderbuffers.
    ///
    /// # Safety
    ///
    /// The OpenGL context managed by `self.gl_shadow` must be valid and active on the current
    /// thread.
    unsafe fn delete_framebuffers(&mut self) {
        if let Some(fbo) = self.msaa_fbo.take() {
            // SAFETY: Caller guarantees valid GL context
            unsafe { self.gl_shadow.delete_framebuffer(fbo) };
        }
        if let Some(rb) = self.msaa_color.take() {
            // SAFETY: Caller guarantees valid GL context
            unsafe { self.gl_shadow.delete_renderbuffer(rb) };
        }
        if let Some(rb) = self.msaa_depth_stencil.take() {
            // SAFETY: Caller guarantees valid GL context
            unsafe { self.gl_shadow.delete_renderbuffer(rb) };
        }
        if let Some(fbo) = self.resolve_fbo.take() {
            // SAFETY: Caller guarantees valid GL context
            unsafe { self.gl_shadow.delete_framebuffer(fbo) };
        }
        if let Some(rb) = self.resolve_color.take() {
            // SAFETY: Caller guarantees valid GL context
            unsafe { self.gl_shadow.delete_renderbuffer(rb) };
        }
    }

    /// Reallocate multi-sampled and resolve framebuffers.
    ///
    /// # Safety
    ///
    /// The OpenGL context managed by `self.gl_shadow` must be valid and active on the current
    /// thread.
    unsafe fn reallocate_framebuffers(&mut self) {
        // SAFETY: Caller guarantees valid GL context
        unsafe { self.delete_framebuffers() };

        if self.width == 0 || self.height == 0 || self.msaa_samples <= 1 {
            return;
        }

        let gl = &self.gl_shadow;

        // SAFETY: Caller guarantees valid GL context
        let preserved_fbo = unsafe { gl.get_parameter_framebuffer(glow::FRAMEBUFFER_BINDING) };

        let width = self.width as i32;
        let height = self.height as i32;
        let samples = self.msaa_samples as i32;

        // SAFETY: Caller guarantees valid GL context
        self.msaa_fbo = unsafe { gl.create_framebuffer() }.ok();
        // SAFETY: Caller guarantees valid GL context
        unsafe { gl.bind_framebuffer(glow::FRAMEBUFFER, self.msaa_fbo) };

        // SAFETY: Caller guarantees valid GL context
        self.msaa_color = unsafe { gl.create_renderbuffer() }.ok();
        // SAFETY: Caller guarantees valid GL context
        unsafe {
            gl.bind_renderbuffer(glow::RENDERBUFFER, self.msaa_color);
            gl.renderbuffer_storage_multisample(
                glow::RENDERBUFFER,
                samples,
                glow::RGBA8,
                width,
                height,
            );
            gl.framebuffer_renderbuffer(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::RENDERBUFFER,
                self.msaa_color,
            )
        };

        // SAFETY: Caller guarantees valid GL context
        self.msaa_depth_stencil = unsafe { gl.create_renderbuffer() }.ok();
        // SAFETY: Caller guarantees valid GL context
        unsafe {
            gl.bind_renderbuffer(glow::RENDERBUFFER, self.msaa_depth_stencil);
            gl.renderbuffer_storage_multisample(
                glow::RENDERBUFFER,
                samples,
                glow::DEPTH24_STENCIL8,
                width,
                height,
            );
            gl.framebuffer_renderbuffer(
                glow::FRAMEBUFFER,
                glow::DEPTH_ATTACHMENT,
                glow::RENDERBUFFER,
                self.msaa_depth_stencil,
            );
            gl.framebuffer_renderbuffer(
                glow::FRAMEBUFFER,
                glow::STENCIL_ATTACHMENT,
                glow::RENDERBUFFER,
                self.msaa_depth_stencil,
            )
        };

        // SAFETY: Caller guarantees valid GL context
        self.resolve_fbo = unsafe { gl.create_framebuffer() }.ok();
        // SAFETY: Caller guarantees valid GL context
        unsafe { gl.bind_framebuffer(glow::FRAMEBUFFER, self.resolve_fbo) };

        // SAFETY: Caller guarantees valid GL context
        self.resolve_color = unsafe { gl.create_renderbuffer() }.ok();
        // SAFETY: Caller guarantees valid GL context
        unsafe {
            gl.bind_renderbuffer(glow::RENDERBUFFER, self.resolve_color);
            gl.renderbuffer_storage(glow::RENDERBUFFER, glow::RGBA8, width, height);
            gl.framebuffer_renderbuffer(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::RENDERBUFFER,
                self.resolve_color,
            );

            gl.bind_framebuffer(glow::FRAMEBUFFER, preserved_fbo)
        };
    }

    /// Set the viewport width & height; these values are passed to `glViewport` prior to rendering.
    #[inline(never)]
    pub fn viewport(&mut self, width: u32, height: u32) {
        if self.width == width && self.height == height {
            return;
        }
        self.width = width;
        self.height = height;
        // SAFETY: The OpenGL context is active.
        unsafe {
            self.reallocate_framebuffers();
        }
    }

    /// Dynamically adjust the MSAA sample count at runtime.
    pub fn set_msaa_samples(&mut self, samples: u32) {
        if self.msaa_samples == samples {
            return;
        }
        self.msaa_samples = samples;
        // SAFETY: The OpenGL context is active.
        unsafe {
            self.reallocate_framebuffers();
        }
    }

    /// Get an array of pixels from the current render buffer
    /// Y coordinates are in pixel space( 0,0 location at surface LL corner, increasing upwards).
    pub fn get_pixels(&mut self, x: u32, y: u32, width: u32, height: u32) -> Vec<u8> {
        // SAFETY: The `self.gl_shadow` reference guarantees an active OpenGL context.
        // The buffer size is precisely allocated to match `width * height * 4`, safely fitting the
        // RGBA UNSIGNED_BYTE pixel data.
        let pixel_buffer = unsafe {
            let mut buffer = vec![0; (width * height * 4) as usize];

            self.gl_shadow.read_pixels(
                x as _,
                y as _,
                width as _,
                height as _,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::Slice(Some(buffer.as_mut_slice())),
            );

            buffer
        };
        let flipped_chunks: Vec<&[u8]> = pixel_buffer.rchunks(4 * width as usize).collect();
        flipped_chunks.concat()
    }

    /// Draw the given list of RenderCommands to the framebuffer connected to the GL state. The list
    /// of commands are sorted before being issued to decrease API overhead as much as possible.
    pub fn draw(&mut self, camera: &Camera, render_commands: &[RenderCommand]) {
        let original_fbo: Option<glow::Framebuffer>;

        // SAFETY: `&mut self` ensures we have exclusive access to a valid `GlShadow` and its
        // active context.
        unsafe {
            original_fbo = self.gl_shadow.get_parameter_framebuffer(glow::FRAMEBUFFER_BINDING);

            if self.msaa_samples > 1 && self.msaa_fbo.is_some() {
                self.gl_shadow.bind_framebuffer(glow::FRAMEBUFFER, self.msaa_fbo);
            }

            // Set up the viewport
            self.gl_shadow.viewport(0, 0, self.width as _, self.height as _);
        }
        let model_view_matrix = camera.projection_matrix * camera.view_matrix;
        let mut with_depth: Vec<CommandWithDepth> = render_commands
            .iter()
            // Create a CommandWithDepth from the raw RenderCommand
            .map(|cmd| cmd.to_command_with_depth(&model_view_matrix))
            // Throw away RenderCommands that have an invalid depth value.
            .filter(|x| {
                if !x.depth.is_comparable() {
                    println!(
                        "WARNING: skipping render command with incomparable depth value {:?}",
                        x.depth
                    );
                    false
                } else {
                    true
                }
            })
            // Gather the values with a depth into a Vec
            .collect();

        // Sort by depth
        with_depth.sort_by_key(|a| a.depth);

        #[cfg(feature = "alpha_mask")]
        // SAFETY: `self.gl_shadow` ensures an active OpenGL context. Modifying stencil state is a
        // safe GL operation.
        unsafe {
            self.gl_shadow.enable(glow::STENCIL_TEST);
            self.gl_shadow.stencil_op(glow::KEEP, glow::KEEP, glow::REPLACE);
            self.gl_shadow.stencil_mask(0xff);
            self.gl_shadow.stencil_func(glow::ALWAYS, STENCIL_MASK_CLEAR_VALUE as i32, 0xff);
        }

        // Perform the render
        for command_with_depth in with_depth.iter() {
            render(&command_with_depth.command, camera, &mut self.gl_shadow, &mut self.shaders);
        }

        #[cfg(feature = "alpha_mask")]
        // SAFETY: `self.gl_shadow` ensures an active OpenGL context. Modifying stencil state is a
        // safe GL operation.
        unsafe {
            self.gl_shadow.disable(glow::STENCIL_TEST);
            self.gl_shadow.stencil_op(glow::KEEP, glow::KEEP, glow::KEEP);
            self.gl_shadow.stencil_mask(0x0);
        }

        // If MSAA is not enabled or its framebuffers are missing, we don't need to perform
        // the resolve blits.
        if self.msaa_samples <= 1 || self.msaa_fbo.is_none() || self.resolve_fbo.is_none() {
            return;
        }

        // --- MSAA Resolve Blit ---
        // SAFETY: `&mut self` guarantees exclusive access to our valid internal GL resources.
        unsafe {
            let w = self.width as i32;
            let h = self.height as i32;

            // 1. MSAA -> Resolve Texture
            self.gl_shadow.bind_framebuffer(glow::READ_FRAMEBUFFER, self.msaa_fbo);
            self.gl_shadow.bind_framebuffer(glow::DRAW_FRAMEBUFFER, self.resolve_fbo);
            self.gl_shadow.blit_framebuffer(
                0,
                0,
                w,
                h,
                0,
                0,
                w,
                h,
                glow::COLOR_BUFFER_BIT,
                glow::NEAREST,
            );

            // 2. Resolve Texture -> Original Target (EGLImage)
            self.gl_shadow.bind_framebuffer(glow::READ_FRAMEBUFFER, self.resolve_fbo);
            self.gl_shadow.bind_framebuffer(glow::DRAW_FRAMEBUFFER, original_fbo);
            self.gl_shadow.blit_framebuffer(
                0,
                0,
                w,
                h,
                0,
                0,
                w,
                h,
                glow::COLOR_BUFFER_BIT,
                glow::NEAREST,
            );

            // Restore original back to generic Framebuffer binding
            self.gl_shadow.bind_framebuffer(glow::FRAMEBUFFER, original_fbo);
        }
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        // SAFETY: The `Renderer` does not outlive its owning `GLContent` implementation
        // (`AdasVizRenderer`), which is strictly managed by the platform event looper.
        // The looper guarantees that the rendering thread's OpenGL context is fully
        // active and bound when tearing down and dropping `GLContent` instances.
        unsafe {
            self.delete_framebuffers();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cmp::Ordering;
    #[test]
    fn depth_ord() {
        assert_eq!(Depth::Clear.cmp(&Depth::Clear), Ordering::Equal);
        assert_eq!(Depth::None.cmp(&Depth::None), Ordering::Equal);
        assert_eq!(Depth::ZIndexBefore(0).cmp(&Depth::ZIndexBefore(0)), Ordering::Equal);
        assert_eq!(Depth::Translucent(0.0).cmp(&Depth::Translucent(0.0)), Ordering::Equal);
        assert_eq!(Depth::Opaque(0.0).cmp(&Depth::Opaque(0.0)), Ordering::Equal);
        assert_eq!(Depth::ZIndexAfter(0).cmp(&Depth::ZIndexAfter(0)), Ordering::Equal);

        // General phase ordering (see phase() method above)
        assert_eq!(Depth::Clear.cmp(&Depth::Opaque(0.0)), Ordering::Less);
        assert_eq!(Depth::Opaque(0.0).cmp(&Depth::None), Ordering::Less);
        assert_eq!(Depth::None.cmp(&Depth::ZIndexBefore(0)), Ordering::Less);
        assert_eq!(Depth::ZIndexBefore(0).cmp(&Depth::Translucent(0.0)), Ordering::Less);
        assert_eq!(Depth::Translucent(0.0).cmp(&Depth::ZIndexAfter(0)), Ordering::Less);

        assert_eq!(Depth::ZIndexBefore(1).cmp(&Depth::ZIndexBefore(0)), Ordering::Greater);
        assert_eq!(Depth::ZIndexBefore(0).cmp(&Depth::ZIndexBefore(-1)), Ordering::Greater);
        assert_eq!(Depth::ZIndexBefore(0).cmp(&Depth::ZIndexBefore(1)), Ordering::Less);
        assert_eq!(Depth::ZIndexBefore(-1).cmp(&Depth::ZIndexBefore(0)), Ordering::Less);
        // NOTE: lessthan/greater comparison here is counter-intuitive
        assert_eq!(Depth::Translucent(1.0).cmp(&Depth::Translucent(0.0)), Ordering::Less);
        assert_eq!(Depth::Translucent(0.0).cmp(&Depth::Translucent(1.0)), Ordering::Greater);
        assert_eq!(Depth::Translucent(f32::NAN).cmp(&Depth::Translucent(0.0)), Ordering::Equal);
        assert_eq!(Depth::Translucent(0.0).cmp(&Depth::Translucent(f32::NAN)), Ordering::Equal);

        assert_eq!(Depth::Opaque(1.0).cmp(&Depth::Opaque(0.0)), Ordering::Greater);
        assert_eq!(Depth::Opaque(0.0).cmp(&Depth::Opaque(1.0)), Ordering::Less);
        assert_eq!(Depth::Opaque(f32::NAN).cmp(&Depth::Opaque(0.0)), Ordering::Equal);
        assert_eq!(Depth::Opaque(0.0).cmp(&Depth::Opaque(f32::NAN)), Ordering::Equal);

        assert_eq!(Depth::ZIndexAfter(1).cmp(&Depth::ZIndexAfter(0)), Ordering::Greater);
        assert_eq!(Depth::ZIndexAfter(0).cmp(&Depth::ZIndexAfter(1)), Ordering::Less);
    }

    #[test]
    fn depth_partialord() {
        assert_eq!(Depth::Clear.partial_cmp(&Depth::Clear), Some(Ordering::Equal));
        assert_eq!(Depth::None.partial_cmp(&Depth::None), Some(Ordering::Equal));
        assert_eq!(
            Depth::ZIndexBefore(0).partial_cmp(&Depth::ZIndexBefore(0)),
            Some(Ordering::Equal)
        );
        assert_eq!(
            Depth::Translucent(0.0).partial_cmp(&Depth::Translucent(0.0)),
            Some(Ordering::Equal)
        );
        assert_eq!(Depth::Opaque(0.0).partial_cmp(&Depth::Opaque(0.0)), Some(Ordering::Equal));
        assert_eq!(
            Depth::ZIndexAfter(0).partial_cmp(&Depth::ZIndexAfter(0)),
            Some(Ordering::Equal)
        );

        // General phase ordering (see phase() method above)
        assert_eq!(Depth::Clear.partial_cmp(&Depth::Opaque(0.0)), Some(Ordering::Less));
        assert_eq!(Depth::Opaque(0.0).partial_cmp(&Depth::None), Some(Ordering::Less));
        assert_eq!(Depth::None.partial_cmp(&Depth::ZIndexBefore(0)), Some(Ordering::Less));
        assert_eq!(
            Depth::ZIndexBefore(0).partial_cmp(&Depth::Translucent(0.0)),
            Some(Ordering::Less)
        );
        assert_eq!(
            Depth::Translucent(0.0).partial_cmp(&Depth::ZIndexAfter(0)),
            Some(Ordering::Less)
        );

        assert_eq!(
            Depth::ZIndexBefore(1).partial_cmp(&Depth::ZIndexBefore(0)),
            Some(Ordering::Greater)
        );
        assert_eq!(
            Depth::ZIndexBefore(0).partial_cmp(&Depth::ZIndexBefore(-1)),
            Some(Ordering::Greater)
        );
        assert_eq!(
            Depth::ZIndexBefore(0).partial_cmp(&Depth::ZIndexBefore(1)),
            Some(Ordering::Less)
        );
        assert_eq!(
            Depth::ZIndexBefore(-1).partial_cmp(&Depth::ZIndexBefore(0)),
            Some(Ordering::Less)
        );
        assert_eq!(
            Depth::Translucent(1.0).partial_cmp(&Depth::Translucent(0.0)),
            Some(Ordering::Less)
        );
        assert_eq!(
            Depth::Translucent(0.0).partial_cmp(&Depth::Translucent(1.0)),
            Some(Ordering::Greater)
        );
        assert_eq!(
            Depth::Translucent(f32::NAN).partial_cmp(&Depth::Translucent(0.0)),
            Some(Ordering::Equal)
        );
        assert_eq!(
            Depth::Translucent(0.0).partial_cmp(&Depth::Translucent(f32::NAN)),
            Some(Ordering::Equal)
        );
        assert_eq!(Depth::Opaque(1.0).partial_cmp(&Depth::Opaque(0.0)), Some(Ordering::Greater));
        assert_eq!(Depth::Opaque(0.0).partial_cmp(&Depth::Opaque(1.0)), Some(Ordering::Less));
        assert_eq!(Depth::Opaque(f32::NAN).partial_cmp(&Depth::Opaque(0.0)), Some(Ordering::Equal));
        assert_eq!(Depth::Opaque(0.0).partial_cmp(&Depth::Opaque(f32::NAN)), Some(Ordering::Equal));

        assert_eq!(
            Depth::ZIndexAfter(1).partial_cmp(&Depth::ZIndexAfter(0)),
            Some(Ordering::Greater)
        );
        assert_eq!(Depth::ZIndexAfter(0).partial_cmp(&Depth::ZIndexAfter(1)), Some(Ordering::Less));
    }
}
