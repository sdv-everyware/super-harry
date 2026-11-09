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
use gl::types::GLint;
use gl::types::GLuint;
use std::ffi::CString;

use crate::verify_program_compilation;
use crate::verify_shader_compilation;

use super::GLContent;

/// A 2D square that moves around the screen, bouncing off the edges.
#[derive(Debug)]
pub struct MovingSquare2D {
    program: GLuint,
    buffer_id: GLuint,
    offset: (f32, f32),
    speed: (f32, f32),
}

/// Vertex shader which takes position and color as buffers, and an adjustable "offset".
const VERTEX_SHADER: &str = r#"
    uniform vec2 offset;

    attribute vec2 vPosition;
    attribute vec4 vColor;

    varying vec4 interpolated_color;

    void main()
    {
      interpolated_color = vColor;
      gl_Position = vec4(vPosition, 0, 1) + vec4(offset, 0, 0);
    }
    "#;

/// Fragment shader which simply interpolates between vertex colors.
const FRAGMENT_SHADER: &str = r#"
    #version 100
    precision mediump float;

    varying vec4 interpolated_color;

    void main()
    {
        gl_FragColor = interpolated_color;
    }
    "#;

impl GLContent for MovingSquare2D {
    /// Animates the square by updating its offset based on its speed.
    /// The square will bounce off the edges of the screen.
    fn animate(&mut self) {
        // Update offset based on current speed.
        self.offset = (self.offset.0 + self.speed.0, self.offset.1 + self.speed.1);
        // Change direction if cube has reached edge.
        if self.offset.0 >= 0.75 || self.offset.0 <= -1f32 {
            self.speed.0 = -self.speed.0;
        }
        if self.offset.1 >= 0.75 || self.offset.1 <= -1f32 {
            self.speed.1 = -self.speed.1;
        }
    }

    /// Renders the square.
    ///
    /// # Safety
    ///
    /// The caller must ensure that the same OpenGL context that was current during the call
    /// to init() is current when calling this function.
    unsafe fn render(&self, _: u32, _: u32) {
        // SAFETY: The caller ensures that the correct OpenGL context is current.
        unsafe {
            gl::UseProgram(self.program);
            gl::BindBuffer(gl::ARRAY_BUFFER, self.buffer_id);
            self.update_attribs();
        }

        // SAFETY: The program ID is valid, and "offset" is a valid uniform specified in the
        // vertex shader code above.
        unsafe {
            let offset_uniform_name = CString::new("offset").unwrap();
            let offset: GLint = gl::GetUniformLocation(self.program, offset_uniform_name.as_ptr());
            gl::Uniform2f(offset, self.offset.0, self.offset.1);
        }

        // SAFETY: Simple ffi calls to clear the screen and draw a square, using the current
        // context state.
        unsafe {
            gl::ClearColor(0.0, 0.0, 0.0, 0.0);
            gl::Clear(gl::COLOR_BUFFER_BIT);
            gl::DrawArrays(gl::TRIANGLE_STRIP, 0, 4);

            gl::BindBuffer(gl::ARRAY_BUFFER, 0);
        }
    }
}

impl MovingSquare2D {
    /// Initializes the moving square, creating the GL program and buffers.
    ///
    /// # Safety
    ///
    /// A valid OpenGL context must be current on the calling thread.
    pub unsafe fn init() -> Result<Self, Error> {
        // SAFETY: The caller ensures that a valid OpenGL context is current.
        let program = unsafe { setup_animation_gl_program()? };
        // SAFETY: The caller ensures that a valid OpenGL context is current.
        let buffer_id = unsafe { bind_buffer_data() };
        Ok(MovingSquare2D {
            program,
            buffer_id,
            offset: (0.0, 0.0),
            speed: (
                0.01f32 + (0.01 * rand::random::<f32>()),
                0.01f32 + (0.01 * rand::random::<f32>()),
            ),
        })
    }

    /// Updates the vertex attributes for the square.
    ///
    /// # Safety
    ///
    /// The caller must ensure that the same OpenGL context that was current during the call
    /// to init() is current when calling this function.
    unsafe fn update_attribs(&self) {
        let v_position_name = CString::new("vPosition").unwrap();
        // SAFETY: self.program is a valid program object.
        let v_position: GLint =
            unsafe { gl::GetAttribLocation(self.program, v_position_name.as_ptr()) };

        let v_color_name = CString::new("vColor").unwrap();
        // SAFETY: self.program is a valid program object.
        let v_color: GLint = unsafe { gl::GetAttribLocation(self.program, v_color_name.as_ptr()) };

        // SAFETY: v_position is a valid attribute location in the vertex shader code.
        unsafe {
            gl::VertexAttribPointer(
                v_position as u32,
                2,
                gl::FLOAT,
                gl::FALSE,
                (6 * std::mem::size_of::<f32>()) as gl::types::GLint,
                std::ptr::null(),
            );
            gl::EnableVertexAttribArray(v_position as u32);
        }

        // SAFETY: v_color is a valid attribute location in the vertex shader code.
        unsafe {
            gl::VertexAttribPointer(
                v_color as u32,
                4,
                gl::FLOAT,
                gl::FALSE,
                (6 * std::mem::size_of::<f32>()) as gl::types::GLint,
                (2 * std::mem::size_of::<f32>()) as *const std::ffi::c_void,
            );
            gl::EnableVertexAttribArray(v_color as u32);
        }
    }
}

/// Creates and binds the GL program.
///
/// # Safety
///
/// This function assumes that a valid OpenGL context is current.
unsafe fn setup_animation_gl_program() -> Result<GLuint, Error> {
    let vertex_shader_source = CString::new(VERTEX_SHADER).unwrap();

    // SAFETY: vertex_shader_source is a valid string containing GLSL source code to be passed
    // to OpenGL. The compile result is checked before allowing the shader to be used in subsequent
    // tasks.
    let vertex_shader = unsafe {
        let vertex_shader = gl::CreateShader(gl::VERTEX_SHADER);
        gl::ShaderSource(vertex_shader, 1, &vertex_shader_source.as_ptr(), std::ptr::null());
        gl::CompileShader(vertex_shader);

        // Make sure the shader compiled properly.
        verify_shader_compilation(vertex_shader)?;

        vertex_shader
    };

    let fragment_shader_source = CString::new(FRAGMENT_SHADER).unwrap();
    // SAFETY: fragment_shader_source is a valid string containing GLSL source code to be passed
    // to OpenGL. The compile result is checked before allowing the shader to be used in subsequent
    // tasks.
    let fragment_shader = unsafe {
        let fragment_shader = gl::CreateShader(gl::FRAGMENT_SHADER);
        gl::ShaderSource(fragment_shader, 1, &fragment_shader_source.as_ptr(), std::ptr::null());
        gl::CompileShader(fragment_shader);

        // Make sure the shader compiled properly.
        verify_shader_compilation(fragment_shader)?;

        fragment_shader
    };

    // SAFETY: vertex_shader and fragment_shader are properly allocated and compiled above.
    let program = unsafe {
        let program = gl::CreateProgram();
        gl::AttachShader(program, vertex_shader);
        gl::AttachShader(program, fragment_shader);
        gl::LinkProgram(program);

        // Make sure the program linked properly before using it in the context.
        verify_program_compilation(program)?;
        gl::UseProgram(program);

        program
    };

    Ok(program)
}

// 4 vertices for triangle_fan rendered square, interleaved with RGBA color values
#[rustfmt::skip]
static BUFFER_DATA: [f32; 24] = [
    0.0,  0.0,           1.0, 0.0, 0.0, 1.0, // Vertex 1
    0.0,  0.25,          0.0, 1.0, 0.0, 1.0, // Vertex 2
    0.25, 0.0,           0.0, 0.0, 1.0, 1.0, // Vertex 3
    0.25, 0.25,          1.0, 1.0, 0.0, 1.0, // Vertex 4
];

/// Binds the buffer data for the square.
///
/// # Safety
///
/// This function assumes that a valid OpenGL context is current.
unsafe fn bind_buffer_data() -> GLuint {
    // Allocate an identifier for this buffer.
    let mut buffer_id = 0;

    // SAFETY: The space for the buffer ID is allocated above. The buffer is filled with
    // valid vertex data, which is statically created above.
    unsafe {
        gl::GenBuffers(1, &mut buffer_id);
        gl::BindBuffer(gl::ARRAY_BUFFER, buffer_id);
        gl::BufferData(
            gl::ARRAY_BUFFER,
            (BUFFER_DATA.len() * std::mem::size_of::<f32>()) as isize,
            BUFFER_DATA.as_ptr() as *const std::ffi::c_void,
            gl::STATIC_DRAW,
        );
        gl::BindBuffer(gl::ARRAY_BUFFER, 0);
    }

    buffer_id
}
