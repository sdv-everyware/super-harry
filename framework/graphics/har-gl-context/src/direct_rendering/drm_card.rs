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

use crate::har_gl_error::ErrorKind;
use crate::har_gl_error::HarGlError;
use drm::control::Device as ControlDevice;
use drm::Device as DrmDevice;
use std::io::Error;
use std::sync::Arc;
use std::sync::Mutex;

/// A DRM device node wrapped as a GBM device.
pub type GbmDevice = gbm::Device<DrmCard>;

/// The one GBM device of a card, shared by everything that uses the card: one DRM file
/// descriptor per card, behind one lock.
pub type SharedGbmDevice = Arc<Mutex<GbmDevice>>;

/// A simple wrapper for a DRM Device node.
pub struct DrmCard {
    file: std::fs::File,
}

/// Implementing `AsFd` is a prerequisite to implementing DrmDevice and ControlDevice.
impl std::os::unix::io::AsFd for DrmCard {
    fn as_fd(&self) -> std::os::unix::io::BorrowedFd<'_> {
        self.file.as_fd()
    }
}

impl DrmDevice for DrmCard {}
impl ControlDevice for DrmCard {}

const DRM_NODE_RETRY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(2);
const DRM_NODE_POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(50);

impl DrmCard {
    /// Opens the FD for a DRM Card (e.g. /dev/dri/card0) with a retry mechanism.
    pub fn open(path: &str) -> Result<Self, Error> {
        let mut options = std::fs::OpenOptions::new();
        options.read(true);
        options.write(true);

        let start_time = std::time::Instant::now();

        loop {
            match options.open(path) {
                Ok(file) => return Ok(DrmCard { file }),
                Err(err) => {
                    if start_time.elapsed() >= DRM_NODE_RETRY_TIMEOUT {
                        return Err(err);
                    }
                    std::thread::sleep(DRM_NODE_POLL_INTERVAL);
                }
            }
        }
    }

    /// Opens the FD for a DRM Card wrapped as a GBM Device.
    pub fn open_as_gbm_device(path: &str) -> Result<GbmDevice, HarGlError> {
        let drm_card = Self::open(path).map_err(|e| {
            HarGlError::new(ErrorKind::Io, format!("Failed to open DRM device {}: {}", path, e))
        })?;
        gbm::Device::new(drm_card).map_err(|e| {
            HarGlError::new(
                ErrorKind::Gbm,
                format!("Failed to create a GBM device on {}: {}", path, e),
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_that_does_not_open_is_named_in_the_error() {
        let Err(error) = DrmCard::open_as_gbm_device("/dev/dri/no-such-card") else {
            panic!("A missing card opened");
        };
        assert!(error.message.contains("/dev/dri/no-such-card"), "{}", error);
    }
}
