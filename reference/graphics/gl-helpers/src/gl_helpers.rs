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
use gl::types::GLsizei;
use gl::types::GLuint;

/// Validates whether the given shader compiled successfully.
///
/// # Safety
///
/// The user must ensure that the an OpenGL context is current and that the
/// provided shader identifier is a valid shader in the current context.
pub unsafe fn verify_shader_compilation(shader: GLuint) -> Result<(), Error> {
    let mut success: GLint = 0;
    // SAFETY: The user ensures that the provided shader is valid in the current
    // context. The provided buffer for the result was just created above.
    unsafe {
        gl::GetShaderiv(shader, gl::COMPILE_STATUS, &mut success);
        if success > 0 {
            return Ok(());
        }
    }

    let mut error_log_size: GLint = 0;
    // SAFETY: The user ensures that the provided shader is valid in the current
    // context. The provided buffer for the log size was just created above.
    unsafe {
        gl::GetShaderiv(shader, gl::INFO_LOG_LENGTH, &mut error_log_size);
    }

    // Allocate a buffer of the necessary size to receive the info logs, then
    // split it up into raw components (buffer pointer, size, and capacity) for
    // passing through ffi.
    let error_log_buf: Vec<u8> = Vec::with_capacity(error_log_size as usize);
    let (log_ptr, mut log_length, log_capacity) = vec_into_raw_parts(error_log_buf);

    let mut log_size = log_length as GLsizei;
    // SAFETY: The user ensures that the shader is valid in the current context.
    // The vector components were properly obtained above.
    unsafe {
        gl::GetShaderInfoLog(shader, log_capacity as GLsizei, &mut log_size, log_ptr as *mut _);
    }
    log_length = log_size as usize;

    // Reconstruct the info log vec from its raw parts, and then turn it into
    // a string.
    // SAFETY: The log_ptr, log_length, and log_capacity were obtained from the
    // Vec above and are guaranteed to be valid.
    let error_log_buf = unsafe { Vec::from_raw_parts(log_ptr, log_length, log_capacity) };
    let error_log = String::from_utf8(error_log_buf).unwrap();

    Err(Error::Msg(format!("Shader compilation error: {}", error_log)))
}

/// Validates whether the given program compiled successfully.
///
/// # Safety
///
/// The user must ensure that the an OpenGL context is current and that the
/// provided program identifier is a valid program in the current context.
pub unsafe fn verify_program_compilation(program: GLuint) -> Result<(), Error> {
    let mut success: GLint = 0;
    // SAFETY: The user ensures that the provided shader is valid in the current
    // context. The provided buffer for the result was just created above.
    unsafe {
        gl::GetProgramiv(program, gl::LINK_STATUS, &mut success);
    }
    if success > 0 {
        return Ok(());
    }

    let mut error_log_size: GLint = 0;
    // SAFETY: The user ensures that the provided shader is valid in the current
    // context. The provided buffer for the log size was just created above.
    unsafe {
        gl::GetProgramiv(program, gl::INFO_LOG_LENGTH, &mut error_log_size);
    }

    // Allocate a buffer of the necessary size to receive the info logs, then
    // split it up into raw components (buffer pointer, size, and capacity) for
    // passing through ffi.
    let error_log_buf: Vec<u8> = Vec::with_capacity(error_log_size as usize);
    let (log_ptr, mut log_length, log_capacity) = vec_into_raw_parts(error_log_buf);

    let mut log_size = log_length as GLsizei;
    // SAFETY: The user ensures that the shader is valid in the current context.
    // The vector components were properly obtained above.
    unsafe {
        gl::GetProgramInfoLog(program, log_capacity as GLsizei, &mut log_size, log_ptr as *mut _);
    }
    log_length = log_size as usize;

    // Reconstruct the info log vec from its raw parts, and then turn it into
    // a string.
    // SAFETY: The log_ptr, log_length, and log_capacity were obtained from the
    // Vec above and are guaranteed to be valid.
    let error_log_buf = unsafe { Vec::from_raw_parts(log_ptr, log_length, log_capacity) };
    let error_log = String::from_utf8(error_log_buf).unwrap();

    Err(Error::Msg(format!("Program linking error: {}", error_log)))
}

/// Splits a vec into a (pointer, size, capacity) tuple and discards the original vec.
///  This is useful for passing a vec through an ffi (i.e.: to OpenGL).
fn vec_into_raw_parts<T>(mut vec: Vec<T>) -> (*mut T, usize, usize) {
    let length = vec.len();
    let capacity = vec.capacity();
    let ptr = vec.as_mut_ptr();
    std::mem::forget(vec);

    (ptr, length, capacity)
}
