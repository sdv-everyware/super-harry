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

//! Framebuffer objects that the contexts of this crate draw into.

use crate::har_gl_error::ErrorKind;
use crate::har_gl_error::HarGlError;
use gl::types::GLuint;

/// Creates a (possibly multisample) offscreen framebuffer for drawing.
///
/// # Safety
///
/// A GL context must be current on the calling thread.
pub(crate) unsafe fn create_offscreen_framebuffer(
    width: u32,
    height: u32,
    samples: u32,
    gl_format: gl::types::GLenum,
) -> Result<GLuint, HarGlError> {
    let mut fbo: GLuint = 0;
    // SAFETY: The function's contract requires a current context. `gl::GenFramebuffers`
    // generates a new framebuffer object, and `gl::BindFramebuffer` makes it the active
    // target. `fbo` is a valid mutable pointer for the output.
    unsafe {
        gl::GenFramebuffers(1, &mut fbo);
        gl::BindFramebuffer(gl::FRAMEBUFFER, fbo);
    }

    let mut color_rb: GLuint = 0;
    // SAFETY: The function's contract requires a current context. `gl::GenRenderbuffers`
    // generates a new renderbuffer object, and `gl::BindRenderbuffer` makes it the active
    // one. `color_rb` is a valid mutable pointer for the output.
    unsafe {
        gl::GenRenderbuffers(1, &mut color_rb);
        gl::BindRenderbuffer(gl::RENDERBUFFER, color_rb);
    }

    // SAFETY: The function's contract requires a current context. This block allocates
    // storage for the color renderbuffer and attaches it to the currently bound
    // framebuffer. The parameters (`samples`, `width`, `height`) are validated or controlled
    // internally.
    unsafe {
        if samples > 1 {
            gl::RenderbufferStorageMultisample(
                gl::RENDERBUFFER,
                samples as i32,
                gl_format,
                width as i32,
                height as i32,
            );
        } else {
            gl::RenderbufferStorage(gl::RENDERBUFFER, gl_format, width as i32, height as i32);
        }
        gl::FramebufferRenderbuffer(
            gl::FRAMEBUFFER,
            gl::COLOR_ATTACHMENT0,
            gl::RENDERBUFFER,
            color_rb,
        );
        gl::BindRenderbuffer(gl::RENDERBUFFER, 0);
    }

    let mut depth_stencil_rb: gl::types::GLuint = 0;
    // SAFETY: The function's contract requires a current context. `gl::GenRenderbuffers`
    // generates a new renderbuffer object, and `gl::BindRenderbuffer` makes it the active
    // one. `depth_stencil_rb` is a valid mutable pointer for the output.
    unsafe {
        gl::GenRenderbuffers(1, &mut depth_stencil_rb);
        gl::BindRenderbuffer(gl::RENDERBUFFER, depth_stencil_rb);
    }

    // SAFETY: The function's contract requires a current context. This block allocates
    // storage for the depth/stencil renderbuffer and attaches it to the currently bound
    // framebuffer. The parameters are validated or controlled internally.
    unsafe {
        if samples > 1 {
            gl::RenderbufferStorageMultisample(
                gl::RENDERBUFFER,
                samples as i32,
                gl::DEPTH24_STENCIL8,
                width as i32,
                height as i32,
            );
        } else {
            gl::RenderbufferStorage(
                gl::RENDERBUFFER,
                gl::DEPTH24_STENCIL8,
                width as i32,
                height as i32,
            );
        }
        gl::FramebufferRenderbuffer(
            gl::FRAMEBUFFER,
            gl::DEPTH_ATTACHMENT,
            gl::RENDERBUFFER,
            depth_stencil_rb,
        );
        gl::FramebufferRenderbuffer(
            gl::FRAMEBUFFER,
            gl::STENCIL_ATTACHMENT,
            gl::RENDERBUFFER,
            depth_stencil_rb,
        );
        gl::BindRenderbuffer(gl::RENDERBUFFER, 0);
    }

    // SAFETY: The function's contract requires a current context. This call checks the
    // completeness of the framebuffer that was just configured.
    unsafe {
        verify_framebuffer_complete()?;
    }
    Ok(fbo)
}

/// Verifies that the current framebuffer bound to the gl::FRAMEBUFFER target
/// (if any) is complete, or returns an error.
///
/// # Safety
///
/// A GL context must be current on the calling thread.
pub(crate) unsafe fn verify_framebuffer_complete() -> Result<(), HarGlError> {
    // SAFETY: The function's contract requires a current context.
    // `gl::CheckFramebufferStatus` is a read-only call that checks the state of the
    // currently bound framebuffer, which is safe.
    let framebuffer_status = unsafe { gl::CheckFramebufferStatus(gl::FRAMEBUFFER) };
    if framebuffer_status != gl::FRAMEBUFFER_COMPLETE {
        return Err(HarGlError::new(
            ErrorKind::Gl,
            format!("Created GL Framebuffer is incomplete, status: {}", framebuffer_status),
        ));
    }
    Ok(())
}
