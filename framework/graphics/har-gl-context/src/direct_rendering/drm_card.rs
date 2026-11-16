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
use std::path::Path;
use std::sync::Arc;
use std::sync::Mutex;

/// Where the kernel lists the DRM devices and their connectors.
const DRM_SYSFS: &str = "/sys/class/drm";

/// The card a display goes to when no card lists a connector.
const FALLBACK_CARD: &str = "/dev/dri/card0";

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

    /// The node of the card that drives displays, for a display whose parameters name none:
    /// the first card (by number) with a connector, as compositors pick their device, or
    /// /dev/dri/card0 when no card lists one. A GPU that only renders has no connectors: on a
    /// Raspberry Pi 5, card0 is the v3d GPU and card1 the display controller.
    pub fn default_display_path() -> String {
        first_card_with_connectors(Path::new(DRM_SYSFS))
            .unwrap_or_else(|| FALLBACK_CARD.to_string())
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

/// The node of the first card, by number, that has a connector in the sysfs directory
/// `sysfs`. There a card is an entry `cardN` and each of its connectors an entry
/// `cardN-<connector>`, such as `card1-HDMI-A-1`.
fn first_card_with_connectors(sysfs: &Path) -> Option<String> {
    std::fs::read_dir(sysfs)
        .ok()?
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter_map(|name| {
            let (card, _connector) = name.strip_prefix("card")?.split_once('-')?;
            card.parse::<u32>().ok()
        })
        .min()
        .map(|card| format!("/dev/dri/card{card}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A directory laid out as /sys/class/drm with the given entries, new for each test.
    fn fake_sysfs(test: &str, entries: &[&str]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("har-drm-{}-{}", std::process::id(), test));
        let _ = std::fs::remove_dir_all(&dir);
        for entry in entries {
            std::fs::create_dir_all(dir.join(entry)).unwrap();
        }
        dir
    }

    #[test]
    fn a_card_with_connectors_drives_the_displays() {
        // One device that renders and drives the display (a Qualcomm SoC).
        let soc = fake_sysfs("soc", &["card0", "card0-HDMI-A-1", "renderD128", "version"]);
        assert_eq!(first_card_with_connectors(&soc).as_deref(), Some("/dev/dri/card0"));

        // A render-only GPU first, the display controller second (a Raspberry Pi 5).
        let pi = fake_sysfs(
            "pi",
            &["card0", "card1", "card1-HDMI-A-1", "card1-HDMI-A-2", "card1-Writeback-1"],
        );
        assert_eq!(first_card_with_connectors(&pi).as_deref(), Some("/dev/dri/card1"));

        // Two cards with connectors: the lower number, not the first name in order.
        let two = fake_sysfs("two", &["card10", "card10-DP-1", "card2", "card2-HDMI-A-1"]);
        assert_eq!(first_card_with_connectors(&two).as_deref(), Some("/dev/dri/card2"));
    }

    #[test]
    fn without_a_connector_there_is_no_display_card() {
        let render_only = fake_sysfs("render-only", &["card0", "renderD128"]);
        assert_eq!(first_card_with_connectors(&render_only), None);
        let missing = std::env::temp_dir().join("har-drm-no-such-sysfs");
        assert_eq!(first_card_with_connectors(&missing), None);
    }

    #[test]
    fn a_device_that_does_not_open_is_named_in_the_error() {
        let Err(error) = DrmCard::open_as_gbm_device("/dev/dri/no-such-card") else {
            panic!("A missing card opened");
        };
        assert!(error.message.contains("/dev/dri/no-such-card"), "{}", error);
    }
}
