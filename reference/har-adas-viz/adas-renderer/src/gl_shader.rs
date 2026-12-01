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

use crate::{gl_shadow::GlShadow, model, model::Uniform};

use glow::HasContext;
use std::collections::HashMap;

struct UniformF32(Option<glow::UniformLocation>, f32);
struct UniformI32(Option<glow::UniformLocation>, i32);
struct UniformVec3(Option<glow::UniformLocation>, [f32; 3]);
struct UniformVec4(Option<glow::UniformLocation>, [f32; 4]);
struct UniformMat4(Option<glow::UniformLocation>, [f32; 16]);

/// Simple inline test for floating point equality with epislon.
/// Operands must but finite (i.e. not NAN or +/-INFINITY)
#[inline]
fn f32_eq(a: &f32, b: &f32) -> bool {
    if !a.is_finite() || !b.is_finite() {
        return false;
    }
    (a - b).abs() < f32::EPSILON
}

// TODO: in Rust 1.51 it will be possible to specify array length as a generic.
// see: https://stackoverflow.com/questions/28136739/is-it-possible-to-control-the-size-of-an-array-using-the-type-parameter-of-a-gen
#[inline]
fn f32_v3_eq(a: &[f32; 3], b: &[f32; 3]) -> bool {
    f32_eq(&a[0], &b[0]) && f32_eq(&a[1], &b[1]) && f32_eq(&a[2], &b[2])
}
#[inline]
fn f32_v4_eq(a: &[f32; 4], b: &[f32; 4]) -> bool {
    f32_eq(&a[0], &b[0]) && f32_eq(&a[1], &b[1]) && f32_eq(&a[2], &b[2]) && f32_eq(&a[3], &b[3])
}
#[inline]
fn f32_v16_eq(a: &[f32; 16], b: &[f32; 16]) -> bool {
    f32_eq(&a[0], &b[0])
        && f32_eq(&a[1], &b[1])
        && f32_eq(&a[2], &b[2])
        && f32_eq(&a[3], &b[3])
        && f32_eq(&a[4], &b[4])
        && f32_eq(&a[5], &b[5])
        && f32_eq(&a[6], &b[6])
        && f32_eq(&a[7], &b[7])
        && f32_eq(&a[8], &b[8])
        && f32_eq(&a[9], &b[9])
        && f32_eq(&a[10], &b[10])
        && f32_eq(&a[11], &b[11])
        && f32_eq(&a[12], &b[12])
        && f32_eq(&a[13], &b[13])
        && f32_eq(&a[14], &b[14])
        && f32_eq(&a[15], &b[15])
}

// Convenience method to update a uniform value if the shadowed state is different
impl UniformF32 {
    fn set(&mut self, gl: &GlShadow, value: f32) {
        if f32_eq(&value, &self.1) {
            return;
        }
        // SAFETY: The uniform location is valid as it comes from glow, and the f32 value provides
        // the correct type
        unsafe {
            gl.uniform_1_f32(self.0.as_ref(), value);
        }
        self.1 = value;
    }
}
impl UniformI32 {
    fn set(&mut self, gl: &GlShadow, value: i32) {
        if value == self.1 {
            return;
        }
        // SAFETY: The uniform location is valid as it comes from glow, and the i32 value provides
        // the correct type
        unsafe {
            gl.uniform_1_i32(self.0.as_ref(), value);
        }
        self.1 = value;
    }
}
impl UniformVec3 {
    fn set(&mut self, gl: &GlShadow, value: &[f32; 3]) {
        if f32_v3_eq(value, &self.1) {
            return;
        }
        // SAFETY: The uniform location is valid as it comes from glow, and the [f32; 3] length
        // matches the required slice length
        unsafe {
            gl.uniform_3_f32_slice(self.0.as_ref(), value);
        }
        self.1 = *value;
    }
}
impl UniformVec4 {
    fn set(&mut self, gl: &GlShadow, value: &[f32; 4]) {
        if f32_v4_eq(value, &self.1) {
            return;
        }
        // SAFETY: The uniform location is valid as it comes from glow, and the [f32; 4] length
        // matches the required slice length
        unsafe {
            gl.uniform_4_f32_slice(self.0.as_ref(), value);
        }
        self.1 = *value;
    }
}
impl UniformMat4 {
    fn set(&mut self, gl: &GlShadow, value: &[f32; 16]) {
        if f32_v16_eq(value, &self.1) {
            return;
        }
        // SAFETY: The uniform location is valid as it comes from glow, and the [f32; 16] length
        // matches the required matrix length
        unsafe {
            gl.uniform_matrix_4_f32_slice(self.0.as_ref(), false, value);
        }
        self.1 = *value;
    }
}
/// GlShader wraps an OpenGL shader program that most likely uses the uniform names that
/// our Physically-based Rendering reference shader uses. It handles assigning uniform
/// values from a model to the shader program, too (caching current uniform values to
/// reduce glUniform* calls).
pub struct GlShader {
    shader_program: glow::Program,
    // uniform locations for the common uniforms we support, -1 means no such uniform.
    u_model_matrix: UniformMat4,
    u_view_projection_matrix: UniformMat4,
    u_normal_matrix: UniformMat4,
    u_camera: UniformVec3,
    u_exposure: Option<glow::UniformLocation>,

    u_light_direction: Option<glow::UniformLocation>,
    u_light_color_intensity: Option<glow::UniformLocation>,

    u_mip_count: Option<glow::UniformLocation>,
    u_ggx_env_table: Option<glow::UniformLocation>,
    u_ggx_lookup_table: Option<glow::UniformLocation>,
    u_lambertian_env_sampler: Option<glow::UniformLocation>,
    u_charlie_lookup_table: Option<glow::UniformLocation>,
    u_charlie_env_sampler: Option<glow::UniformLocation>,

    // These uniform locations also have the last set value of the uniform.
    u_metallic_factor: UniformF32,
    u_roughness_factor: UniformF32,
    u_base_color_factor: UniformVec4,
    u_emissive_factor: UniformVec3,

    u_alpha_cutoff: UniformF32,
    u_normal_sampler: UniformI32,
    u_normal_uv_set: UniformI32,
    u_normal_scale: UniformF32,
    u_base_color_sampler: UniformI32,
    u_base_color_uv_set: UniformI32,
    u_metallic_roughness_sampler: UniformI32,
    u_metallic_roughness_set: UniformI32,
    u_emissive_sampler: UniformI32,
    u_emissive_set: UniformI32,
    u_occlusion_sampler: UniformI32,
    u_occlusion_set: UniformI32,
    u_occlusion_strength: UniformF32,
    // we don't bother caching custom uniforms values yet -- we also don't use any yet.
}

// We patch shaders for platforms that have legacy OpenGL implementations.
fn patch_shader(shader: &str) -> String {
    let trimmed = shader.trim_start().to_string();
    #[cfg(target_os = "macos")]
    return trimmed.replace("#version 300 es", "#version 330");
    #[cfg(not(target_os = "macos"))]
    trimmed
}

impl GlShader {
    /// Compiles a new OpenGL shader program given the vertex and fragment shader definitions
    /// from the provided `model::Shader`. Returns the constructed `GlShader` encapsulating
    /// the program and its cached uniform locations.
    ///
    /// # Safety
    ///
    /// The provided `gl` context must be valid and the calling thread must have a
    /// current OpenGL context that matches `gl`.
    pub unsafe fn new(shader: &model::Shader, gl: &mut GlShadow) -> GlShader {
        // This is quite dreadful, in the real thing we'll load pre-compiled shader programs so
        // this ugliness will vanish.
        // SAFETY: Caller guarantees valid GL context
        let _ = unsafe { gl.get_error() };
        // SAFETY: Caller guarantees valid GL context
        let fragment_shader = unsafe { gl.create_shader(glow::FRAGMENT_SHADER) }.unwrap(); // XXX: unwrap!
        let fragment_source = patch_shader(&shader.fragment_source);

        // SAFETY: Caller guarantees valid GL context
        unsafe {
            gl.shader_source(fragment_shader, fragment_source.as_str());
            gl.compile_shader(fragment_shader)
        };

        // SAFETY: Caller guarantees valid GL context
        if !unsafe { gl.get_shader_compile_status(fragment_shader) } {
            // SAFETY: Caller guarantees valid GL context
            panic!("Can't compile fragment shader: {}", unsafe {
                gl.get_shader_info_log(fragment_shader)
            });
        }

        // SAFETY: Caller guarantees valid GL context
        let vertex_shader = unsafe { gl.create_shader(glow::VERTEX_SHADER) }.unwrap(); // XXX: unwrap!
        let vertex_source = patch_shader(&shader.vertex_source);
        // SAFETY: Caller guarantees valid GL context
        unsafe {
            gl.shader_source(vertex_shader, vertex_source.as_str());
            gl.compile_shader(vertex_shader)
        };

        // SAFETY: Caller guarantees valid GL context
        if !unsafe { gl.get_shader_compile_status(vertex_shader) } {
            // SAFETY: Caller guarantees valid GL context
            panic!("Can't compile vertex shader: {}", unsafe {
                gl.get_shader_info_log(vertex_shader)
            });
        }

        // SAFETY: Caller guarantees valid GL context
        let shader_program = unsafe { gl.create_program() }.unwrap(); // XXX: unwrap!

        // SAFETY: Caller guarantees valid GL context
        unsafe {
            gl.attach_shader(shader_program, vertex_shader);
            gl.attach_shader(shader_program, fragment_shader);
            // XXX: Use constants for these locations.
            gl.bind_attrib_location(shader_program, 0, "a_Position");
            gl.bind_attrib_location(shader_program, 1, "a_Normal");
            gl.bind_attrib_location(shader_program, 2, "a_Tangent");
            gl.bind_attrib_location(shader_program, 3, "a_UV1");
            gl.bind_attrib_location(shader_program, 4, "a_UV2");
            gl.bind_attrib_location(shader_program, 5, "a_Color");
            gl.link_program(shader_program)
        };

        // SAFETY: Caller guarantees valid GL context
        if !unsafe { gl.get_program_link_status(shader_program) } {
            // SAFETY: Caller guarantees valid GL context
            panic!("Can't link shader program: {}", unsafe {
                gl.get_program_info_log(shader_program)
            });
        }

        let shader = GlShader {
            shader_program,

            u_model_matrix: UniformMat4(
                // SAFETY: Caller guarantees valid GL context
                unsafe { gl.get_uniform_location(shader_program, "u_ModelMatrix") },
                [0.0; 16],
            ),
            u_view_projection_matrix: UniformMat4(
                // SAFETY: Caller guarantees valid GL context
                unsafe { gl.get_uniform_location(shader_program, "u_ViewProjectionMatrix") },
                [0.0; 16],
            ),
            u_normal_matrix: UniformMat4(
                // SAFETY: Caller guarantees valid GL context
                unsafe { gl.get_uniform_location(shader_program, "u_NormalMatrix") },
                [0.0; 16],
            ),
            u_camera: UniformVec3(
                // SAFETY: Caller guarantees valid GL context
                unsafe { gl.get_uniform_location(shader_program, "u_Camera") },
                [0.0, 0.0, 0.0],
            ),
            // SAFETY: Caller guarantees valid GL context
            u_exposure: unsafe { gl.get_uniform_location(shader_program, "u_Exposure") },
            // SAFETY: Caller guarantees valid GL context
            u_light_direction: unsafe {
                gl.get_uniform_location(shader_program, "u_LightDirection")
            },
            // SAFETY: Caller guarantees valid GL context
            u_light_color_intensity: unsafe {
                gl.get_uniform_location(shader_program, "u_LightColorIntensity")
            },
            // SAFETY: Caller guarantees valid GL context
            u_mip_count: unsafe { gl.get_uniform_location(shader_program, "u_MipCount") },
            // SAFETY: Caller guarantees valid GL context
            u_ggx_lookup_table: unsafe { gl.get_uniform_location(shader_program, "u_GGXLUT") },
            // SAFETY: Caller guarantees valid GL context
            u_ggx_env_table: unsafe { gl.get_uniform_location(shader_program, "u_GGXEnvSampler") },
            // SAFETY: Caller guarantees valid GL context
            u_lambertian_env_sampler: unsafe {
                gl.get_uniform_location(shader_program, "u_LambertianEnvSampler")
            },
            // SAFETY: Caller guarantees valid GL context
            u_charlie_lookup_table: unsafe {
                gl.get_uniform_location(shader_program, "u_CharlieLUT")
            },
            // SAFETY: Caller guarantees valid GL context
            u_charlie_env_sampler: unsafe {
                gl.get_uniform_location(shader_program, "u_CharlieEnvSampler")
            },
            u_metallic_factor: UniformF32(
                // SAFETY: Caller guarantees valid GL context
                unsafe { gl.get_uniform_location(shader_program, "u_MetallicFactor") },
                0.0,
            ),
            u_roughness_factor: UniformF32(
                // SAFETY: Caller guarantees valid GL context
                unsafe { gl.get_uniform_location(shader_program, "u_RoughnessFactor") },
                0.0,
            ),
            u_base_color_factor: UniformVec4(
                // SAFETY: Caller guarantees valid GL context
                unsafe { gl.get_uniform_location(shader_program, "u_BaseColorFactor") },
                [0.0, 0.0, 0.0, 0.0],
            ),
            u_emissive_factor: UniformVec3(
                // SAFETY: Caller guarantees valid GL context
                unsafe { gl.get_uniform_location(shader_program, "u_EmissiveFactor") },
                [0.0, 0.0, 0.0],
            ),
            u_alpha_cutoff: UniformF32(
                // SAFETY: Caller guarantees valid GL context
                unsafe { gl.get_uniform_location(shader_program, "u_AlphaFactor") }
                    // SAFETY: Caller guarantees valid GL context
                    .or_else(|| unsafe {
                        gl.get_uniform_location(shader_program, "u_AlphaCutoff")
                    }),
                0.0,
            ),
            u_normal_sampler: UniformI32(
                // SAFETY: Caller guarantees valid GL context
                unsafe { gl.get_uniform_location(shader_program, "u_NormalSampler") },
                0,
            ),
            u_normal_uv_set: UniformI32(
                // SAFETY: Caller guarantees valid GL context
                unsafe { gl.get_uniform_location(shader_program, "u_NormalUVSet") },
                0,
            ),
            u_normal_scale: UniformF32(
                // SAFETY: Caller guarantees valid GL context
                unsafe { gl.get_uniform_location(shader_program, "u_NormalScale") },
                0.0,
            ),
            u_base_color_sampler: UniformI32(
                // SAFETY: Caller guarantees valid GL context
                unsafe { gl.get_uniform_location(shader_program, "u_BaseColorSampler") },
                0,
            ),
            u_base_color_uv_set: UniformI32(
                // SAFETY: Caller guarantees valid GL context
                unsafe { gl.get_uniform_location(shader_program, "u_BaseColorUVSet") },
                0,
            ),
            u_metallic_roughness_sampler: UniformI32(
                // SAFETY: Caller guarantees valid GL context
                unsafe { gl.get_uniform_location(shader_program, "u_MetallicRoughnessSampler") },
                0,
            ),
            u_metallic_roughness_set: UniformI32(
                // SAFETY: Caller guarantees valid GL context
                unsafe { gl.get_uniform_location(shader_program, "u_MetallicRoughnessUVSet") },
                0,
            ),
            u_emissive_sampler: UniformI32(
                // SAFETY: Caller guarantees valid GL context
                unsafe { gl.get_uniform_location(shader_program, "u_EmissiveSampler") },
                0,
            ),
            u_emissive_set: UniformI32(
                // SAFETY: Caller guarantees valid GL context
                unsafe { gl.get_uniform_location(shader_program, "u_EmissiveUVSet") },
                0,
            ),
            u_occlusion_sampler: UniformI32(
                // SAFETY: Caller guarantees valid GL context
                unsafe { gl.get_uniform_location(shader_program, "u_OcclusionSampler") },
                0,
            ),
            u_occlusion_set: UniformI32(
                // SAFETY: Caller guarantees valid GL context
                unsafe { gl.get_uniform_location(shader_program, "u_OcclusionUVSet") },
                0,
            ),
            u_occlusion_strength: UniformF32(
                // SAFETY: Caller guarantees valid GL context
                unsafe { gl.get_uniform_location(shader_program, "u_OcclusionStrength") },
                0.0,
            ),
        };

        // Set up the uniforms that don't change between binds.
        gl.use_program(Some(shader_program));
        // SAFETY: Caller guarantees valid GL context
        unsafe {
            gl.uniform_1_f32(shader.u_exposure.as_ref(), 1.0);
            gl.uniform_1_i32(shader.u_mip_count.as_ref(), 10);
            gl.uniform_1_i32(shader.u_ggx_lookup_table.as_ref(), 0);
            gl.uniform_1_i32(shader.u_ggx_env_table.as_ref(), 1);
            gl.uniform_1_i32(shader.u_lambertian_env_sampler.as_ref(), 2);
            // TODO: mix into the blue channel of the ggx lookup table
            gl.uniform_1_i32(shader.u_charlie_lookup_table.as_ref(), 0);
            // TODO: load charlie environment texture
            gl.uniform_1_i32(shader.u_charlie_env_sampler.as_ref(), 0)
        };

        shader
    }
    /// Binds this shader program to the active OpenGL context, applying the given model, view,
    /// and projection transforms. It also binds any required scene textures, opacity settings,
    /// and general unvarying uniform locations.
    ///
    /// # Safety
    ///
    /// The provided `gl` context must be valid and the calling thread must have an
    /// current OpenGL context that matches `gl`.
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn bind(
        &mut self,
        gl: &mut GlShadow,
        uniforms: &[model::Uniform],
        model_matrix: &glam::Mat4,
        view_projection_matrix: &glam::Mat4,
        camera_position: &glam::Vec3,
        opacity: f32,
        textures: &HashMap<usize, glow::Texture>,
    ) {
        let normal_matrix = model_matrix.try_inverse().unwrap_or_default().transpose();
        // We allocate texture units to every new texture required by this model; we also keep track
        // of whether we've already bound a particular texture to a unit so we can avoid binding the
        // same texture to multiple units (and just use that same unit again). This happens very
        // often with models imported from glTF since the spec explicitly provisions exclusive
        // channels for different functions (but doesn't require it, hence the ability to have a
        // different channel
        // for each function).
        let mut texture_bindings = vec![None, None, None];

        let mut bind_texture = |gl: &GlShadow, texture_id: Option<glow::Texture>| {
            let texture_unit = texture_bindings.len() as u32;
            for unit in 0..texture_unit {
                if texture_bindings[unit as usize] == texture_id {
                    return unit as i32;
                }
            }
            // SAFETY: Caller guarantees valid GL context
            unsafe {
                gl.active_texture(glow::TEXTURE0 + texture_unit);
                gl.bind_texture(glow::TEXTURE_2D, texture_id)
            };

            texture_bindings.push(texture_id);
            texture_unit as i32
        };

        gl.use_program(Some(self.shader_program));

        for uniform in uniforms {
            match uniform {
                Uniform::ModelMatrix => self.u_model_matrix.set(gl, &model_matrix.to_cols_array()),
                Uniform::ViewProjectionMatrix => {
                    self.u_view_projection_matrix.set(gl, &view_projection_matrix.to_cols_array())
                }
                Uniform::NormalMatrix => {
                    self.u_normal_matrix.set(gl, &normal_matrix.to_cols_array())
                }
                Uniform::Camera => self.u_camera.set(gl, &camera_position.to_array()),
                Uniform::LightDirection => {
                    // SAFETY: Caller guarantees valid GL context
                    unsafe { gl.uniform_3_f32(self.u_light_direction.as_ref(), 0.0, 0.0, -1.0) }
                }
                Uniform::LightColorIntensity => {
                    // SAFETY: Caller guarantees valid GL context
                    unsafe {
                        gl.uniform_3_f32(self.u_light_color_intensity.as_ref(), 1.0, 1.0, 1.0)
                    }
                }
                // Skip setting uniform values that never change (which we could have compiled into
                // the shader...).
                Uniform::MipCount => (), // gl.uniform_1i(self.u_mip_count, 10),
                Uniform::GGXLookupTable => (), // gl.uniform_1i(self.u_ggx_lookup_table, 0),
                Uniform::GGXEnvSampler => (), //gl.uniform_1i(self.u_ggx_env_table, 1),
                Uniform::LambertianEnvSampler => (), // gl.uniform_1i(self.u_lambertian_env_sampler,
                // 2),
                Uniform::CharlieLookupTable => (),
                Uniform::CharlieEnvSampler => (),
                Uniform::MetallicFactor(metallic) => self.u_metallic_factor.set(gl, *metallic),
                Uniform::RoughnessFactor(roughness) => self.u_roughness_factor.set(gl, *roughness),
                Uniform::BaseColorFactor(base_color) => self.u_base_color_factor.set(
                    gl,
                    &[base_color[0], base_color[1], base_color[2], base_color[3] * opacity],
                ),
                Uniform::EmissiveFactor(emissive_factor) => {
                    self.u_emissive_factor.set(gl, emissive_factor)
                }
                Uniform::AlphaCutoff(cutoff) => self.u_alpha_cutoff.set(gl, *cutoff),
                Uniform::NormalSampler(model::TextureRef { id }) => {
                    self.u_normal_sampler.set(gl, bind_texture(gl, textures.get(id).cloned()))
                }
                Uniform::NormalUVSet(set) => self.u_normal_uv_set.set(gl, *set as _),
                Uniform::NormalScale(scale) => self.u_normal_scale.set(gl, *scale),
                Uniform::BaseColorSampler(model::TextureRef { id }) => {
                    self.u_base_color_sampler.set(gl, bind_texture(gl, textures.get(id).cloned()))
                }
                Uniform::BaseColorUVSet(set) => self.u_base_color_uv_set.set(gl, *set as _),
                Uniform::MetallicRoughnessSampler(model::TextureRef { id }) => self
                    .u_metallic_roughness_sampler
                    .set(gl, bind_texture(gl, textures.get(id).cloned())),
                Uniform::MetallicRoughnessSet(set) => {
                    self.u_metallic_roughness_set.set(gl, *set as _)
                }
                Uniform::EmissiveSampler(model::TextureRef { id }) => {
                    self.u_emissive_sampler.set(gl, bind_texture(gl, textures.get(id).cloned()))
                }
                Uniform::EmissiveSet(set) => self.u_emissive_set.set(gl, *set as _),
                Uniform::OcclusionSampler(model::TextureRef { id }) => {
                    self.u_occlusion_sampler.set(gl, bind_texture(gl, textures.get(id).cloned()))
                }
                Uniform::OcclusionSet(set) => self.u_occlusion_set.set(gl, *set as _),
                Uniform::OcclusionStrength(strength) => {
                    self.u_occlusion_strength.set(gl, *strength)
                }
                // Slow, looking up uniform locations every time, and no shadow to prevent
                // redundant assignments.
                // SAFETY: Caller guarantees valid GL context
                Uniform::UniformFloat(location, value) => unsafe {
                    gl.uniform_1_f32(
                        gl.get_uniform_location(self.shader_program, location.as_ref()).as_ref(),
                        *value,
                    )
                },
                // SAFETY: Caller guarantees valid GL context
                Uniform::UniformInt(location, value) => unsafe {
                    gl.uniform_1_i32(
                        gl.get_uniform_location(self.shader_program, location.as_ref()).as_ref(),
                        *value,
                    )
                },
                // SAFETY: Caller guarantees valid GL context
                Uniform::UniformVec2(location, value) => unsafe {
                    gl.uniform_2_f32_slice(
                        gl.get_uniform_location(self.shader_program, location.as_ref()).as_ref(),
                        value,
                    )
                },
                // SAFETY: Caller guarantees valid GL context
                Uniform::UniformVec3(location, value) => unsafe {
                    gl.uniform_3_f32_slice(
                        gl.get_uniform_location(self.shader_program, location.as_ref()).as_ref(),
                        value,
                    )
                },
                // SAFETY: Caller guarantees valid GL context
                Uniform::UniformVec4(location, value) => unsafe {
                    gl.uniform_4_f32_slice(
                        gl.get_uniform_location(self.shader_program, location.as_ref()).as_ref(),
                        value,
                    )
                },
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_v3(a: f32, b: f32, c: f32) -> [f32; 3] {
        [a, b, c]
    }

    fn make_v4(a: f32, b: f32, c: f32, d: f32) -> [f32; 4] {
        [a, b, c, d]
    }

    #[allow(clippy::too_many_arguments)]
    fn make_v16(
        a: f32,
        b: f32,
        c: f32,
        d: f32,
        e: f32,
        f: f32,
        g: f32,
        h: f32,
        i: f32,
        j: f32,
        k: f32,
        l: f32,
        m: f32,
        n: f32,
        o: f32,
        p: f32,
    ) -> [f32; 16] {
        [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p]
    }

    #[test]
    fn test_f32_eq() {
        assert!(f32_eq(&1.0, &1.0));
        assert!(f32_eq(&-1.0, &-1.0));
        assert!(f32_eq(&0.0, &0.0));
        assert!(!f32_eq(&1.0, &2.0));
        assert!(!f32_eq(&2.0, &1.0));
        assert!(!f32_eq(&1.0, &-1.0));
        assert!(f32_eq(&f32::MIN, &f32::MIN));
        assert!(f32_eq(&f32::MAX, &f32::MAX));
        assert!(!f32_eq(&f32::MAX, &f32::MIN));
        assert!(!f32_eq(&f32::MIN, &f32::MAX));
        assert!(!f32_eq(&0.0, &f32::MIN));
        assert!(!f32_eq(&f32::MIN, &0.0));
        assert!(!f32_eq(&0.0, &f32::MAX));
        assert!(!f32_eq(&f32::MAX, &0.0));
    }

    #[test]
    fn test_f32_nan() {
        assert!(!f32_eq(&f32::NAN, &f32::NAN));
    }

    #[test]
    fn test_f32_inf() {
        assert!(!f32_eq(&f32::INFINITY, &0.0));
    }

    #[test]
    fn test_f32_neg_inf() {
        assert!(!f32_eq(&f32::NEG_INFINITY, &0.0));
    }

    #[test]
    fn test_f32_v3_eq() {
        assert!(f32_v3_eq(&make_v3(0.0, 0.0, 0.0), &make_v3(0.0, 0.0, 0.0)));
        assert!(f32_v3_eq(&make_v3(1.0, 2.0, 3.0), &make_v3(1.0, 2.0, 3.0)));
        assert!(f32_v3_eq(&make_v3(-1.0, -2.0, -3.0), &make_v3(-1.0, -2.0, -3.0)));
        assert!(f32_v3_eq(
            &make_v3(f32::MIN, f32::MIN, f32::MIN),
            &make_v3(f32::MIN, f32::MIN, f32::MIN)
        ));
        assert!(f32_v3_eq(
            &make_v3(f32::MAX, f32::MAX, f32::MAX),
            &make_v3(f32::MAX, f32::MAX, f32::MAX)
        ));

        assert!(!f32_v3_eq(&make_v3(1.0, 0.0, 0.0), &make_v3(0.0, 0.0, 0.0)));
        assert!(!f32_v3_eq(&make_v3(1.0, -2.0, 3.0), &make_v3(1.0, 2.0, 3.0)));
        assert!(!f32_v3_eq(&make_v3(-1.0, -2.0, 3.0), &make_v3(-1.0, -2.0, -3.0)));
        assert!(!f32_v3_eq(
            &make_v3(f32::MIN, f32::MIN, 0.0),
            &make_v3(f32::MIN, f32::MIN, f32::MIN)
        ));
        assert!(!f32_v3_eq(
            &make_v3(f32::MAX, f32::MAX, -1.0),
            &make_v3(f32::MAX, f32::MAX, f32::MAX)
        ));
    }

    #[test]
    fn test_f32_v3_nan() {
        assert!(!f32_v3_eq(&make_v3(f32::NAN, 0.0, 0.0), &make_v3(0.0, 0.0, 0.0)));
    }

    #[test]
    fn test_f32_v3_inf() {
        assert!(!f32_v3_eq(&make_v3(1.0, f32::INFINITY, 3.0), &make_v3(1.0, 2.0, 3.0)));
    }
    #[test]
    fn test_f32_v3_neg_inf() {
        assert!(!f32_v3_eq(&make_v3(-1.0, -2.0, f32::NEG_INFINITY), &make_v3(-1.0, -2.0, -3.0)));
    }

    #[test]
    fn test_f32_v4_eq() {
        assert!(f32_v4_eq(&make_v4(0.0, 0.0, 0.0, 0.0), &make_v4(0.0, 0.0, 0.0, 0.0)));
        assert!(f32_v4_eq(&make_v4(1.0, 2.0, 3.0, 4.0), &make_v4(1.0, 2.0, 3.0, 4.0)));
        assert!(f32_v4_eq(&make_v4(-1.0, -2.0, -3.0, -4.0), &make_v4(-1.0, -2.0, -3.0, -4.0)));
        assert!(f32_v4_eq(
            &make_v4(f32::MIN, f32::MIN, f32::MIN, f32::MIN),
            &make_v4(f32::MIN, f32::MIN, f32::MIN, f32::MIN)
        ));
        assert!(f32_v4_eq(
            &make_v4(f32::MAX, f32::MAX, f32::MAX, f32::MAX),
            &make_v4(f32::MAX, f32::MAX, f32::MAX, f32::MAX)
        ));

        assert!(!f32_v4_eq(&make_v4(1.0, 0.0, 0.0, 0.0), &make_v4(0.0, 0.0, 0.0, 0.0)));
        assert!(!f32_v4_eq(&make_v4(1.0, -2.0, 3.0, 4.0), &make_v4(1.0, 2.0, 3.0, 4.0)));
        assert!(!f32_v4_eq(&make_v4(-1.0, -2.0, 3.0, -4.0), &make_v4(-1.0, -2.0, -3.0, -4.0)));
        assert!(!f32_v4_eq(
            &make_v4(f32::MIN, f32::MIN, f32::MIN, 0.0),
            &make_v4(f32::MIN, f32::MIN, f32::MIN, f32::MIN)
        ));
        assert!(!f32_v4_eq(
            &make_v4(f32::MAX, f32::MAX, f32::MAX, -1.0),
            &make_v4(f32::MAX, f32::MAX, f32::MAX, f32::MAX)
        ));
    }

    #[test]
    fn test_f32_v4_nan() {
        assert!(!f32_v4_eq(&make_v4(f32::NAN, 0.0, 0.0, 0.0), &make_v4(0.0, 0.0, 0.0, 0.0)));
    }

    #[test]
    fn test_f32_v4_inf() {
        assert!(!f32_v4_eq(&make_v4(1.0, f32::INFINITY, 3.0, 4.0), &make_v4(1.0, 2.0, 3.0, 4.0)));
    }
    #[test]
    fn test_f32_v4_neg_inf() {
        assert!(!f32_v4_eq(
            &make_v4(-1.0, -2.0, f32::NEG_INFINITY, -4.0),
            &make_v4(-1.0, -2.0, -3.0, -4.0)
        ));
    }

    #[test]
    fn test_f32_v16_eq() {
        assert!(f32_v16_eq(
            &make_v16(
                0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0
            ),
            &make_v16(
                0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0
            ),
        ));

        assert!(f32_v16_eq(
            &make_v16(
                1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0,
                16.0
            ),
            &make_v16(
                1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0,
                16.0
            ),
        ));

        assert!(f32_v16_eq(
            &make_v16(
                -1.0, -2.0, -3.0, -4.0, -5.0, -6.0, -7.0, -8.0, -9.0, -10.0, -11.0, -12.0, -13.0,
                -14.0, -15.0, -16.0
            ),
            &make_v16(
                -1.0, -2.0, -3.0, -4.0, -5.0, -6.0, -7.0, -8.0, -9.0, -10.0, -11.0, -12.0, -13.0,
                -14.0, -15.0, -16.0
            ),
        ));

        assert!(f32_v16_eq(
            &make_v16(
                f32::MIN,
                f32::MIN,
                f32::MIN,
                f32::MIN,
                f32::MAX,
                f32::MAX,
                f32::MAX,
                f32::MAX,
                f32::MIN,
                f32::MIN,
                f32::MIN,
                f32::MIN,
                f32::MAX,
                f32::MAX,
                f32::MAX,
                f32::MAX
            ),
            &make_v16(
                f32::MIN,
                f32::MIN,
                f32::MIN,
                f32::MIN,
                f32::MAX,
                f32::MAX,
                f32::MAX,
                f32::MAX,
                f32::MIN,
                f32::MIN,
                f32::MIN,
                f32::MIN,
                f32::MAX,
                f32::MAX,
                f32::MAX,
                f32::MAX
            ),
        ));

        // Failure cases

        assert!(!f32_v16_eq(
            &make_v16(
                1.0, 0.0, 0.0, 0.0, // 1.0
                0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0
            ),
            &make_v16(
                0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0
            ),
        ));

        assert!(!f32_v16_eq(
            &make_v16(
                1.0, 2.0, 3.0, 4.0, 5.0, -6.0, 7.0, 8.0, // -6.0
                9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0, 16.0
            ),
            &make_v16(
                1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0,
                16.0
            ),
        ));

        assert!(!f32_v16_eq(
            &make_v16(
                -1.0, -2.0, -3.0, -4.0, -5.0, -6.0, -7.0, -8.0, -9.0, -10.0, 11.0,
                -12.0, // +11.0
                -13.0, -14.0, -15.0, -16.0
            ),
            &make_v16(
                -1.0, -2.0, -3.0, -4.0, -5.0, -6.0, -7.0, -8.0, -9.0, -10.0, -11.0, -12.0, -13.0,
                -14.0, -15.0, -16.0
            ),
        ));

        assert!(!f32_v16_eq(
            &make_v16(
                f32::MIN,
                f32::MIN,
                f32::MIN,
                f32::MIN,
                f32::MAX,
                f32::MAX,
                f32::MAX,
                f32::MAX,
                f32::MIN,
                f32::MIN,
                f32::MIN,
                f32::MIN,
                f32::MAX,
                f32::MAX,
                f32::MAX,
                0.0
            ), // 0.0
            &make_v16(
                f32::MIN,
                f32::MIN,
                f32::MIN,
                f32::MIN,
                f32::MAX,
                f32::MAX,
                f32::MAX,
                f32::MAX,
                f32::MIN,
                f32::MIN,
                f32::MIN,
                f32::MIN,
                f32::MAX,
                f32::MAX,
                f32::MAX,
                f32::MAX
            ),
        ));
    }

    #[test]
    fn test_f32_v16_nan() {
        assert!(!f32_v16_eq(
            &make_v16(
                f32::NAN,
                2.0,
                3.0,
                4.0,
                5.0,
                6.0,
                7.0,
                8.0,
                9.0,
                10.0,
                11.0,
                12.0,
                13.0,
                14.0,
                15.0,
                16.0,
            ),
            &make_v16(
                1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0,
                16.0,
            ),
        ));
    }

    #[test]
    fn test_f32_v16_inf() {
        assert!(!f32_v16_eq(
            &make_v16(
                1.0,
                f32::INFINITY,
                3.0,
                4.0,
                5.0,
                6.0,
                7.0,
                8.0,
                9.0,
                10.0,
                11.0,
                12.0,
                13.0,
                14.0,
                15.0,
                16.0,
            ),
            &make_v16(
                1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0,
                16.0,
            ),
        ));
    }
    #[test]
    fn test_patch_shader() {
        let shader = "  \n\t \n#version 300 es\nvoid main() {}".to_string();
        let patched = patch_shader(&shader);
        assert!(patched.starts_with("#version"));
        #[cfg(target_os = "macos")]
        assert!(patched.contains("#version 330"));
        #[cfg(not(target_os = "macos"))]
        assert!(patched.contains("#version 300 es"));
    }
}
