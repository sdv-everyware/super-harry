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
use std::io::Error as IOError;
use std::sync::mpsc::RecvError;
use std::sync::mpsc::SendError;

#[derive(Debug)]
/// A harry crate error.
/// Harry interfaces return this error type, and clients
/// can convert it as needed.
pub enum Error {
    /// A generic error message, represented as a string.
    Msg(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Msg(msg) => write!(f, "{}", msg),
        }
    }
}

impl From<RecvError> for Error {
    /// Converts a `std::sync::mpsc::RecvError` into an `Error::Msg`.
    fn from(value: RecvError) -> Self {
        Error::Msg(format!("Error receiving data. Err: {}", value))
    }
}

impl<T> From<SendError<T>> for Error {
    /// Converts a `std::sync::mpsc::SendError<T>` into an `Error::Msg`.
    fn from(value: SendError<T>) -> Self {
        Error::Msg(format!("Error sending data. Err: {}", value))
    }
}

impl From<IOError> for Error {
    /// Converts a `std::io::Error` into an `Error::Msg`.
    fn from(value: IOError) -> Self {
        Error::Msg(format!("IO Error. Err: {}", value))
    }
}

impl From<external_image::Error> for Error {
    /// Converts an `external_image::Error` into an `Error::Msg`.
    fn from(value: external_image::Error) -> Self {
        match value {
            external_image::Error::Msg(m) => Error::Msg(m),
        }
    }
}

impl From<har_platform_api::error::Error> for Error {
    /// Converts a `har_platform_api::error::Error` into an `Error::Msg`.
    fn from(value: har_platform_api::error::Error) -> Self {
        Error::Msg(value.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;
    use std::sync::mpsc;

    #[test]
    fn test_from_recv_error() {
        let (tx, rx) = mpsc::channel::<()>();
        drop(tx);
        let recv_error = rx.recv().unwrap_err();
        let error = Error::from(recv_error);
        let Error::Msg(msg) = error;
        assert!(msg.contains("Error receiving data"));
    }

    #[test]
    fn test_from_send_error() {
        let (tx, rx) = mpsc::channel::<()>();
        drop(rx);
        let send_error = tx.send(()).unwrap_err();
        let error = Error::from(send_error);
        let Error::Msg(msg) = error;
        assert!(msg.contains("Error sending data"));
    }

    #[test]
    fn test_from_io_error() {
        let io_error = io::Error::other("test");
        let error = Error::from(io_error);
        let Error::Msg(msg) = error;
        assert!(msg.contains("IO Error"));
    }

    #[test]
    fn test_from_external_image_error() {
        let external_image_error = external_image::Error::Msg("test".to_string());
        let error = Error::from(external_image_error);
        let Error::Msg(msg) = error;
        assert_eq!(msg, "test");
    }
}
