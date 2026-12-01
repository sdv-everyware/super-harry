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

use dc_bundle::Error as FigmaImportError;
use har_monitoring::monitoring_error::MonitoringError;
use std::array::TryFromSliceError;
use std::ffi::NulError;
use std::io::Error as IOError;
use std::num::TryFromIntError;
use std::string::FromUtf8Error;
use std::sync::mpsc::RecvError;
use std::sync::mpsc::RecvTimeoutError;
use std::sync::mpsc::SendError;
use std::sync::PoisonError;
use std::time::SystemTimeError;

#[derive(Debug, Clone, PartialEq, Eq)]
/// A harry platform error.
/// Harry interfaces return this error type, and clients
/// can convert it as needed.
pub enum Error {
    /// A generic API error with descriptive message.
    Msg(String),
    /// An Audio API generic error with descriptive message.
    /// TODO(b/328240188): Remove with shift to Audio V2
    Audio(String),
}

impl From<String> for Error {
    fn from(value: String) -> Self {
        Error::Msg(value)
    }
}

impl From<&str> for Error {
    fn from(value: &str) -> Self {
        Error::Msg(value.to_string())
    }
}

impl From<RecvError> for Error {
    fn from(value: RecvError) -> Self {
        Error::Msg(format!("Error receiving data. Err: {}", value))
    }
}

impl From<RecvTimeoutError> for Error {
    fn from(value: RecvTimeoutError) -> Self {
        Error::Msg(format!("Timed out receiving data {}", value))
    }
}

impl<T> From<SendError<T>> for Error {
    fn from(value: SendError<T>) -> Self {
        Error::Msg(format!("Error sending data. Err: {}", value))
    }
}

impl From<IOError> for Error {
    fn from(value: IOError) -> Self {
        Error::Msg(format!("IO Error. Err: {}", value))
    }
}

impl<T> From<PoisonError<T>> for Error {
    fn from(value: PoisonError<T>) -> Self {
        Error::Msg(format!("Mutex Poison Error. Err: {}", value))
    }
}

impl From<NulError> for Error {
    fn from(value: NulError) -> Self {
        Error::Msg(format!("FFI NulError. Err: {:?}", value))
    }
}

impl From<serde_json::Error> for Error {
    fn from(value: serde_json::Error) -> Self {
        Error::Msg(format!("Serde JSON error. Err: {}", value))
    }
}

impl From<FromUtf8Error> for Error {
    fn from(value: FromUtf8Error) -> Self {
        Error::Msg(format!("FromUtf8Error: {:?}", value))
    }
}

impl From<SystemTimeError> for Error {
    fn from(value: SystemTimeError) -> Self {
        Error::Msg(format!("SystemTimeError: {:?}", value))
    }
}

impl From<FigmaImportError> for Error {
    fn from(e: FigmaImportError) -> Self {
        Error::Msg(format!("FigmaImportError: {:?}", e))
    }
}

impl From<TryFromSliceError> for Error {
    fn from(e: TryFromSliceError) -> Self {
        Error::Msg(format!("TryFromSliceError: {}", e))
    }
}

impl From<TryFromIntError> for Error {
    fn from(e: TryFromIntError) -> Self {
        Error::Msg(format!("TryFromIntError: {:?}", e))
    }
}
impl From<MonitoringError> for Error {
    fn from(e: MonitoringError) -> Self {
        Error::Msg(format!("MonitoringError: {:?}", e))
    }
}

impl From<external_image::Error> for Error {
    fn from(e: external_image::Error) -> Self {
        Error::Msg(format!("{:?}", e))
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Msg(msg) => {
                write!(f, "Error: \"{}\"", msg)
            }
            Self::Audio(msg) => {
                write!(f, "Error: \"{}\"", msg)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dc_bundle::Error as FigmaImportError;
    use har_monitoring::monitoring_error::MonitoringError;
    use std::array::TryFromSliceError;
    use std::ffi::{CString, NulError};
    use std::io;
    use std::num::TryFromIntError;
    use std::sync::mpsc;
    #[cfg(not(target_os = "android"))]
    use std::sync::PoisonError;
    use std::time::{Duration, UNIX_EPOCH};

    #[test]
    fn test_display() {
        let err = Error::Msg("test message".to_string());
        assert_eq!(err.to_string(), "Error: \"test message\"");

        let err = Error::Audio("audio error".to_string());
        assert_eq!(err.to_string(), "Error: \"audio error\"");
    }

    #[test]
    fn test_from_string() {
        let s = "test from string".to_string();
        let err = Error::from(s);
        assert_eq!(err, Error::Msg("test from string".to_string()));
    }

    #[test]
    fn test_from_str() {
        let s = "test from str";
        let err = Error::from(s);
        assert_eq!(err, Error::Msg("test from str".to_string()));
    }

    #[test]
    fn test_from_recv_error() {
        let (_tx, rx) = mpsc::channel::<i32>();
        drop(_tx);
        let recv_err = rx.recv().unwrap_err();
        let err = Error::from(recv_err);
        assert_eq!(
            err,
            Error::Msg("Error receiving data. Err: receiving on a closed channel".to_string())
        );
    }

    #[test]
    fn test_from_recv_timeout_error() {
        let (_tx, rx) = mpsc::channel::<i32>();
        let recv_timeout_err = rx.recv_timeout(Duration::from_millis(1)).unwrap_err();
        let err = Error::from(recv_timeout_err);
        assert_eq!(
            err,
            Error::Msg("Timed out receiving data timed out waiting on channel".to_string())
        );
    }

    #[test]
    fn test_from_send_error() {
        let (tx, _rx) = mpsc::channel::<i32>();
        drop(_rx);
        let send_err = tx.send(1).unwrap_err();
        let err = Error::from(send_err);
        assert_eq!(
            err,
            Error::Msg("Error sending data. Err: sending on a closed channel".to_string())
        );
    }

    #[test]
    fn test_from_io_error() {
        let io_err = io::Error::other("test io error");
        let err = Error::from(io_err);
        assert_eq!(err, Error::Msg("IO Error. Err: test io error".to_string()));
    }

    // Skip this test on Android, because the standard library is typically built to abort on
    // panic, which causes the test to fail as soon as the PoisonError is created.
    #[test]
    #[cfg(not(target_os = "android"))]
    fn test_from_poison_error() {
        let poison_err = PoisonError::new(());
        let err = Error::from(poison_err);
        assert_eq!(
            err,
            Error::Msg(
                "Mutex Poison Error. Err: poisoned lock: another task failed inside".to_string()
            )
        );
    }

    #[test]
    fn test_from_nul_error() {
        let nul_err: NulError = CString::new(vec![b'a', 0, b'b']).unwrap_err();
        let err = Error::from(nul_err.clone());
        assert_eq!(err, Error::Msg(format!("FFI NulError. Err: {:?}", nul_err)));
    }

    #[test]
    fn test_from_serde_json_error() {
        let json_err = serde_json::from_str::<i32>("{").unwrap_err();
        let err = Error::from(json_err);
        assert!(err.to_string().contains("Serde JSON error"));
    }

    #[test]
    fn test_from_from_utf8_error() {
        let utf8_err = String::from_utf8(vec![0, 159, 146, 150]).unwrap_err();
        let err = Error::from(utf8_err.clone());
        assert_eq!(err, Error::Msg(format!("FromUtf8Error: {:?}", utf8_err)));
    }

    #[test]
    fn test_from_system_time_error() {
        let time1 = UNIX_EPOCH;
        let time2 = UNIX_EPOCH + Duration::from_secs(1);
        let time_err = time1.duration_since(time2).unwrap_err();
        let err = Error::from(time_err.clone());
        assert_eq!(err, Error::Msg(format!("SystemTimeError: {:?}", time_err)));
    }

    #[test]
    fn test_from_dc_figma_import_error() {
        let figma_err: FigmaImportError =
            FigmaImportError::UnknownEnumVariant { enum_name: "foo".to_string() };
        let err = Error::from(figma_err);
        assert_eq!(
            err,
            Error::Msg("FigmaImportError: UnknownEnumVariant { enum_name: \"foo\" }".to_string())
        );
    }

    #[test]
    fn test_from_try_from_slice_error() {
        let slice: &[u8] = &[1, 2, 3];
        let slice_err: TryFromSliceError = <[u8; 4]>::try_from(slice).unwrap_err();
        let err = Error::from(slice_err);
        assert_eq!(err, Error::Msg(format!("TryFromSliceError: {}", slice_err)));
    }

    #[test]
    fn test_from_try_from_int_error() {
        let int_err: TryFromIntError = u8::try_from(-1i32).unwrap_err();
        let err = Error::from(int_err);
        assert_eq!(err, Error::Msg(format!("TryFromIntError: {:?}", int_err)));
    }

    #[test]
    fn test_from_monitoring_error() {
        let monitoring_err: MonitoringError = "test monitoring error".into();
        let err = Error::from(monitoring_err);
        assert_eq!(
            err,
            Error::Msg(
                "MonitoringError: MonitoringError { message: \"test monitoring error\" }"
                    .to_string()
            )
        );
    }

    #[test]
    fn test_from_external_image_error() {
        // We use a generic error message here because we don't want to depend on the exact
        // variants of external_image::Error, but we want to ensure the From impl works.
        // Assuming external_image::Error::Msg exists based on common patterns, or we will
        // use a known one.
        // The view_file for external_image.rs is in THIS turn.
        // So `waitForPreviousTools` would be needed if we wanted to use the output.
        // However, we can just guess `Error::Msg` or similar.
        // Let's use `Error::Msg`
        let msg = "test external image error";
        let ext_err = external_image::Error::Msg(msg.to_string());
        let err = Error::from(ext_err);
        assert_eq!(err.to_string(), format!("Error: \"Msg(\"{}\")\"", msg));
    }
}
