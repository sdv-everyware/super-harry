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

use har_platform_api::audio::v2::audio_api::{BaseAudioDevice, PlaybackMetadata};
use har_platform_api::audio::v2::Spatialization;
use har_platform_api::audio::v2::VolumeMillibel;
use har_platform_api::error::Error;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Instant;

#[derive(Debug, Eq, PartialEq, Clone)]
pub enum PlaybackEvent {
    BytesPlayed(Vec<u8>, Option<String>),
    SetVolume(VolumeMillibel),
    SetSpatialization(Spatialization),
    Opened,
    Closed,
    BytesFlushed,
}

/// Fake Audio Device, which stores significant API events in a list.
#[derive(Debug, Clone)]
pub struct FakeAudioDevice {
    pub events: Arc<Mutex<BTreeMap<Instant, PlaybackEvent>>>,
}

#[derive(Debug, Clone)]
pub struct FakePlaybackMetadata {}

impl PlaybackMetadata for FakePlaybackMetadata {
    fn new(_printable_stream_id: String, _percentage_completed: f64) -> Self {
        Self {}
    }
}

impl BaseAudioDevice for FakeAudioDevice {
    fn has_volume_control(&self) -> bool {
        true
    }

    fn has_spatialization_control(&self) -> bool {
        true
    }

    fn close_device(&self) -> Result<(), Error> {
        Ok(())
    }
}

impl Default for FakeAudioDevice {
    fn default() -> Self {
        Self::new()
    }
}

impl FakeAudioDevice {
    pub fn new() -> Self {
        FakeAudioDevice { events: Arc::new(Mutex::new(BTreeMap::new())) }
    }

    pub fn add_event(&self, event: PlaybackEvent) -> Result<(), Error> {
        self.events.lock()?.insert(Instant::now(), event);
        Ok(())
    }

    pub fn last_volume_setting(&self) -> Result<VolumeMillibel, Error> {
        if let Some(PlaybackEvent::SetVolume(last_volume)) =
            self.events.lock()?.values().rfind(|event| matches!(event, PlaybackEvent::SetVolume(_)))
        {
            return Ok(*last_volume);
        }
        Err(Error::from("Error, tried to get volume from fake device which never had volume set"))
    }

    pub fn last_spatialization_setting(&self) -> Result<Spatialization, Error> {
        if let Some(PlaybackEvent::SetSpatialization(spatialization)) = self
            .events
            .lock()?
            .values()
            .rfind(|event| matches!(event, PlaybackEvent::SetSpatialization(_)))
        {
            return Ok(*spatialization);
        }
        Err(Error::from("Error, tried to get spatialization from fake device which never had spatialization set"))
    }

    pub fn last_played_bytes(&self) -> Result<(Instant, Vec<u8>), Error> {
        if let Some((time, PlaybackEvent::BytesPlayed(bytes, _))) = self
            .events
            .lock()?
            .iter()
            .rfind(|(_time, event)| matches!(event, PlaybackEvent::BytesPlayed(_, _)))
        {
            return Ok((*time, bytes.clone()));
        }
        Err(Error::from(
            "Error, tried to get played bytes from fake device which never had bytes played",
        ))
    }
}
