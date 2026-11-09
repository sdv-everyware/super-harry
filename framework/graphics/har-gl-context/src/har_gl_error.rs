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

use std::fmt;
use std::sync::PoisonError;

use gbm::{DeviceDestroyedError, FdError};

/// HarGlError is a custom error type for the har-gl-context crate.
#[derive(Debug)]
pub struct HarGlError {
    /// The specific kind of error that occurred.
    pub kind: ErrorKind,
    /// A human-readable message describing the error.
    pub message: String,
}

/// ErrorKind is an enum representing the different types of errors that can occur.
#[derive(Debug)]
pub enum ErrorKind {
    /// Generic error.
    Unknown,
    /// Resource not found.
    NotFound,
    /// EGL error.
    Egl,
    /// GL error.
    Gl,
    /// IO error.
    Io,
    /// GBM error.
    Gbm,
    /// Error due to a poisoned synchronization primitive.
    SynchronizationPoisonError,
}

impl HarGlError {
    /// Creates a new HarGlError.
    pub fn new<S>(kind: ErrorKind, message: S) -> Self
    where
        S: Into<String>,
    {
        HarGlError { kind, message: message.into() }
    }

    /// Creates a function that prefixes the error message of a given HarGlError
    /// with a specified message.
    pub fn prefixed_with<S, E>(message: S) -> Box<dyn Fn(E) -> HarGlError>
    where
        S: Into<String> + Copy,
        E: Into<HarGlError>,
    {
        let message_copy = message.into().clone();
        Box::new(move |error: E| {
            let err: HarGlError = error.into();
            HarGlError::new(err.kind, format!("{}: {}", message_copy, err.message))
        })
    }
}

impl fmt::Display for HarGlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.kind, self.message)
    }
}

impl From<khronos_egl::Error> for HarGlError {
    fn from(value: khronos_egl::Error) -> Self {
        HarGlError { kind: ErrorKind::Egl, message: value.to_string() }
    }
}
impl From<khronos_egl::LoadError<libloading::Error>> for HarGlError {
    fn from(value: khronos_egl::LoadError<libloading::Error>) -> Self {
        HarGlError { kind: ErrorKind::Egl, message: format!("{:?}", value) }
    }
}

impl From<std::io::Error> for HarGlError {
    fn from(value: std::io::Error) -> Self {
        HarGlError { kind: ErrorKind::Io, message: value.to_string() }
    }
}

impl From<libloading::Error> for HarGlError {
    fn from(value: libloading::Error) -> Self {
        HarGlError { kind: ErrorKind::Unknown, message: value.to_string() }
    }
}

impl From<DeviceDestroyedError> for HarGlError {
    fn from(value: DeviceDestroyedError) -> Self {
        HarGlError { kind: ErrorKind::Unknown, message: value.to_string() }
    }
}

impl From<FdError> for HarGlError {
    fn from(value: FdError) -> Self {
        HarGlError { kind: ErrorKind::Gbm, message: value.to_string() }
    }
}

impl<T> From<PoisonError<T>> for HarGlError {
    fn from(value: PoisonError<T>) -> Self {
        HarGlError { kind: ErrorKind::SynchronizationPoisonError, message: value.to_string() }
    }
}

impl From<HarGlError> for har_platform_api::graphics::GLContextError {
    fn from(val: HarGlError) -> Self {
        match val.kind {
            ErrorKind::Egl => har_platform_api::graphics::GLContextError::Egl(val.message),
            ErrorKind::Gl => har_platform_api::graphics::GLContextError::Gl(val.message),
            ErrorKind::Io => har_platform_api::graphics::GLContextError::Io(val.message),
            ErrorKind::Gbm => har_platform_api::graphics::GLContextError::Buffer(val.message),
            ErrorKind::SynchronizationPoisonError => {
                har_platform_api::graphics::GLContextError::Sync(val.message)
            }
            ErrorKind::NotFound => {
                har_platform_api::graphics::GLContextError::NotFound(val.message)
            }
            ErrorKind::Unknown => har_platform_api::graphics::GLContextError::Other(val.message),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;

    #[test]
    fn test_har_gl_error_new() {
        let error = HarGlError::new(ErrorKind::Gl, "OpenGL error");
        assert!(matches!(error.kind, ErrorKind::Gl));
        assert_eq!(error.message, "OpenGL error");
    }

    #[test]
    fn test_har_gl_error_to_string() {
        let error = HarGlError::new(ErrorKind::Egl, "EGL init failed");
        assert_eq!(error.to_string(), "Egl: EGL init failed");
    }

    #[test]
    fn test_har_gl_error_prefixed_with() {
        let prefix = "Initialization failed";
        let original_error = HarGlError::new(ErrorKind::Io, "File not found");
        let prefixed_error_fn = HarGlError::prefixed_with(prefix);
        let new_error = prefixed_error_fn(original_error);

        assert!(matches!(new_error.kind, ErrorKind::Io));
        assert_eq!(new_error.message, "Initialization failed: File not found");
    }

    #[test]
    fn test_from_io_error() {
        let io_error = io::Error::new(io::ErrorKind::NotFound, "file not found");
        let har_gl_error: HarGlError = io_error.into();
        assert!(matches!(har_gl_error.kind, ErrorKind::Io));
        assert_eq!(har_gl_error.message, "file not found");
    }

    // This test fails in the Android build environment, which uses panic = "abort".
    // The test relies on being able to catch the panic, which is not possible in that configuration.
    #[cfg_attr(soong, ignore)]
    #[test]
    fn test_from_poison_error() {
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        std::thread::spawn(move || {
            let _lock = tx;
            panic!(); // Induce panic to poison the mutex (simulated here with channel)
        });
        match rx.recv() {
            Ok(_) => (),
            Err(e) => {
                // We are interested in the PoisonError that would result from a poisoned Mutex
                // This is a stand-in to create a PoisonError for the test.
                let poison_error = PoisonError::new(e);
                let har_gl_error: HarGlError = poison_error.into();
                assert!(matches!(har_gl_error.kind, ErrorKind::SynchronizationPoisonError));
                // The actual message from PoisonError can vary, so just check it's not empty.
                assert!(!har_gl_error.message.is_empty());
            }
        }
    }
}
