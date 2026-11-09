/*
 * Copyright (C) 2025 The Android Open Source Project
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *      http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

use crate::error::Error;
use gl::types::{GLfloat, GLuint};
use glam;
use std::f32::consts::PI;
use std::ffi::CString;
use std::time::Instant;

use crate::verify_program_compilation;
use crate::verify_shader_compilation;

use super::GLContent;

/// A 3D rotating cube.
pub struct RotatingCube3D {
    program: gl::types::GLuint,
    array_buffer: gl::types::GLuint,
    element_array_buffer: gl::types::GLuint,
    start_time: Instant,
    rotation: f32,
}

impl RotatingCube3D {
    /// Initializes the rotating cube, creating the GL program and buffers.
    ///
    /// # Safety
    ///
    /// The caller must ensure that a valid OpenGL context is current.
    pub unsafe fn init() -> Result<Self, Error> {
        // SAFETY: The caller ensures that a valid OpenGL context is current.
        let program = unsafe { initialize_program()? };

        // SAFETY: The caller ensures that a valid OpenGL context is current.
        let (array_buffer, element_array_buffer) = unsafe { initialize_buffers() };

        Ok(RotatingCube3D {
            program,
            array_buffer,
            element_array_buffer,
            start_time: Instant::now(),
            rotation: 0.0,
        })
    }

    /// Updates Vertex attributes for drawing.
    ///
    /// # Safety
    ///
    /// The caller must ensure that the same OpenGL context that was used during the init()
    /// call is current when calling this method.
    unsafe fn update_vertex_attribs(&self) {
        // SAFETY: The caller ensures that the program and array_buffer are valid and that
        // an OpenGL context is current. vPosition is a valid vertex attribute defined in
        // the vertex shader code below.
        unsafe {
            gl::BindBuffer(gl::ARRAY_BUFFER, self.array_buffer);
            let v_position_name = CString::new("vPosition").unwrap();
            let v_position: gl::types::GLint =
                gl::GetAttribLocation(self.program, v_position_name.as_ptr());

            gl::VertexAttribPointer(
                v_position as u32,
                3,
                gl::FLOAT,
                gl::FALSE,
                (7 * std::mem::size_of::<f32>()) as gl::types::GLint,
                std::ptr::null(),
            );
            gl::EnableVertexAttribArray(v_position as u32);
        }

        // SAFETY: The caller ensures that the program and array_buffer are valid and that
        // an OpenGL context is current. vColor is a valid vertex attribute defined in the
        // vertex shader code below.
        unsafe {
            let v_color_name = CString::new("vColor").unwrap();
            let v_color: gl::types::GLint =
                gl::GetAttribLocation(self.program, v_color_name.as_ptr());
            gl::VertexAttribPointer(
                v_color as u32,
                4,
                gl::FLOAT,
                gl::FALSE,
                (7 * std::mem::size_of::<f32>()) as gl::types::GLint,
                (3 * std::mem::size_of::<f32>()) as *const std::ffi::c_void,
            );
            gl::EnableVertexAttribArray(v_color as u32);
            gl::BindBuffer(gl::ARRAY_BUFFER, 0);
        }
    }

    /// Updates the MVP uniform matrix.
    ///
    /// # Safety
    ///
    /// The caller must ensure that the same OpenGL context that was used during the init()
    /// call is current when calling this method.
    unsafe fn update_uniforms(&self, width: u32, height: u32) {
        let model = glam::Mat4::from_rotation_y(self.rotation);

        let view = glam::Mat4::look_at_rh(
            glam::vec3(3.0, 3.0, 0.0), // Eye
            glam::vec3(0.0, 0.0, 0.0), // Center
            glam::Vec3::Y,             // Up
        );
        let perspective = glam::Mat4::perspective_rh_gl(
            45.0f32.to_radians(),
            width as f32 / height as f32,
            1.0,
            10.0,
        );
        let mvp = perspective * view * model;

        // SAFETY: The caller ensures that a valid OpenGL context is current and
        // that self.program is a valid program id. "mvp" is a valid uniform in the vertex
        // shader code below.
        unsafe {
            let transform_name = CString::new("mvp").unwrap();
            let transform_uniform = gl::GetUniformLocation(self.program, transform_name.as_ptr());
            gl::UniformMatrix4fv(
                transform_uniform,
                1,
                gl::FALSE,
                mvp.as_ref().as_ptr() as *const GLfloat,
            );
        }
    }
}

impl GLContent for RotatingCube3D {
    /// Updates the rendered animation (rotates the cube).
    fn animate(&mut self) {
        let secs_since_start = Instant::now().duration_since(self.start_time).as_secs_f32();
        // elapsed_seconds * 0.5 * PI gives 0.25 revolutions per second.
        self.rotation = secs_since_start * 0.5 * PI;
    }

    /// Renders the cube.
    ///
    /// # Safety
    ///
    /// The caller must ensure that the same OpenGL context that was used during the init()
    /// call is current when calling this method.
    unsafe fn render(&self, width: u32, height: u32) {
        // SAFETY: The caller ensures that the correct OpenGL context is current, which is
        // sufficient to make all of the calls below safe.
        unsafe {
            gl::Viewport(0, 0, width as i32, height as i32);
            gl::UseProgram(self.program);

            gl::ClearColor(0.0, 0.0, 0.0, 0.0); // Zero opacity background
            gl::Clear(gl::COLOR_BUFFER_BIT | gl::DEPTH_BUFFER_BIT);
            gl::Enable(gl::DEPTH_TEST);
            gl::DepthFunc(gl::LESS);

            self.update_vertex_attribs();
            self.update_uniforms(width, height);

            gl::BindBuffer(gl::ELEMENT_ARRAY_BUFFER, self.element_array_buffer);
            gl::DrawElements(
                gl::TRIANGLES,
                BUFFER_ELEMENTS.len() as i32,
                gl::UNSIGNED_BYTE,
                std::ptr::null(),
            );
            gl::BindBuffer(gl::ELEMENT_ARRAY_BUFFER, 0);

            //gl::Finish();
        }
    }
}

static VERTEX_SHADER: &str = r#"
    uniform mat4 mvp;

    attribute vec3 vPosition;
    attribute vec4 vColor;

    varying vec4 interpolated_color;

    void main()
    {
      interpolated_color = vColor;
      gl_Position = mvp * vec4(vPosition, 1.0);
    }
    "#;

static FRAGMENT_SHADER: &str = r#"
    #version 100
    precision mediump float;

    varying vec4 interpolated_color;

    void main()
    {
        gl_FragColor = interpolated_color;
    }
    "#;

/// Compiles and links GL program.
///
/// # Safety
///
/// The caller must ensure that a valid OpenGL context is current.
unsafe fn initialize_program() -> Result<GLuint, Error> {
    let vertex_shader_source = CString::new(VERTEX_SHADER).unwrap();
    // SAFETY: The caller ensures that a valid OpenGL context is current.
    let vertex_shader = unsafe {
        let vertex_shader = gl::CreateShader(gl::VERTEX_SHADER);
        gl::ShaderSource(vertex_shader, 1, &vertex_shader_source.as_ptr(), std::ptr::null());
        gl::CompileShader(vertex_shader);
        verify_shader_compilation(vertex_shader)?;
        vertex_shader
    };

    let fragment_shader_source = CString::new(FRAGMENT_SHADER).unwrap();
    // SAFETY: The caller ensures that a valid OpenGL context is current.
    let fragment_shader = unsafe {
        let fragment_shader = gl::CreateShader(gl::FRAGMENT_SHADER);
        gl::ShaderSource(fragment_shader, 1, &fragment_shader_source.as_ptr(), std::ptr::null());
        gl::CompileShader(fragment_shader);
        verify_shader_compilation(fragment_shader)?;
        fragment_shader
    };

    // SAFETY: The caller ensures that a valid OpenGL context is current.
    let program = unsafe {
        let program = gl::CreateProgram();
        gl::AttachShader(program, vertex_shader);
        gl::AttachShader(program, fragment_shader);
        gl::LinkProgram(program);
        verify_program_compilation(program)?;
        program
    };
    Ok(program)
}

/// Vertices of the cube interleaved with RGBA values for color.
#[rustfmt::skip]
const BUFFER_DATA: [f32; 56] = [
    -1.0, -1.0, 1.0,      1.0, 0.0, 0.0, 1.0,
     1.0, -1.0, 1.0,      1.0, 1.0, 0.0, 1.0,
     1.0,  1.0, 1.0,      0.0, 1.0, 0.0, 1.0,
    -1.0,  1.0, 1.0,      0.0, 1.0, 1.0, 1.0,

    -1.0, -1.0, -1.0,      0.0, 0.0, 1.0, 1.0,
     1.0, -1.0, -1.0,      1.0, 0.0, 1.0, 1.0,
     1.0,  1.0, -1.0,      0.0, 0.0, 0.0, 1.0,
    -1.0,  1.0, -1.0,      1.0, 1.0, 1.0, 1.0,
];

/// Element buffer describing rendering order for the sides of the cube.
#[rustfmt::skip]
const BUFFER_ELEMENTS: [u8; 36] = [
    0, 1, 2,    2, 3, 0, // Side 1
    1, 5, 6,    6, 2, 1, // Side 2
    7, 6, 5,    5, 4, 7, // Side 3
    4, 0, 3,    3, 7, 4, // Side 4
    4, 5, 1,    1, 0, 4, // Side 5
    3, 2, 6,    6, 7, 3, // Side 6
];

/// Initializes buffers to draw the cube.
///
/// # Safety
///
/// The caller must ensure that a valid OpenGL context is current.
unsafe fn initialize_buffers() -> (GLuint, GLuint) {
    let mut array_buffer: GLuint = 0;
    let mut element_array_buffer: GLuint = 0;

    // SAFETY: The caller ensures that a valid OpenGL context is current.
    // The array_buffer and element_array_buffer ID placeholders are allocated above.
    unsafe {
        gl::GenBuffers(1, &mut array_buffer);
        gl::BindBuffer(gl::ARRAY_BUFFER, array_buffer);
        gl::BufferData(
            gl::ARRAY_BUFFER,
            (BUFFER_DATA.len() * std::mem::size_of::<f32>()) as isize,
            BUFFER_DATA.as_ptr() as *const std::ffi::c_void,
            gl::STATIC_DRAW,
        );

        gl::GenBuffers(1, &mut element_array_buffer);
        gl::BindBuffer(gl::ELEMENT_ARRAY_BUFFER, element_array_buffer);
        gl::BufferData(
            gl::ELEMENT_ARRAY_BUFFER,
            (BUFFER_ELEMENTS.len() * std::mem::size_of::<u8>()) as isize,
            BUFFER_ELEMENTS.as_ptr() as *const std::ffi::c_void,
            gl::STATIC_DRAW,
        );

        gl::BindBuffer(gl::ARRAY_BUFFER, 0);
        gl::BindBuffer(gl::ELEMENT_ARRAY_BUFFER, 0);
    }

    (array_buffer, element_array_buffer)
}
