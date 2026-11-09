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

#[cfg(debug_assertions)]
use crate::ErrorKind;
use crate::HarGlError;

/// Checks the OpenGL context that is current on the calling thread for errors.
///
/// # Safety
///
/// A valid OpenGL context must be current on the calling thread.
#[inline(always)]
pub unsafe fn gl_check_error() -> Result<(), HarGlError> {
    #[cfg(debug_assertions)]
    {
        let e = gl::GetError();
        if e != gl::NO_ERROR {
            log::error!("GL error: {:?}", e);
            Err(HarGlError::new(ErrorKind::Gl, format!("GL Error {:?}.", e)))
        } else {
            Ok(())
        }
    }
    #[cfg(not(debug_assertions))]
    Ok(())
}
