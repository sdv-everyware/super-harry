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

use std::fmt::Debug;
use std::marker::PhantomData;
use std::time::Duration;
use std::time::Instant;

use har_platform_api::audio::v2::audio_api::PlaybackMetadata;
use har_platform_api::audio::v2::AcceptedBytes;
use har_platform_api::audio::v2::AudioApi;
use har_platform_api::audio::v2::AudioDevice;
use har_platform_api::audio::v2::PcmFormat;
use har_platform_api::audio::v2::PlaybackMode;
use har_platform_api::audio::v2::VolumeMillibel;
use har_platform_api::error::Error;

use crate::testing::fake_audio_device::FakeAudioDevice;
use crate::testing::fake_audio_device::PlaybackEvent;

pub struct FakeApiConfig {
    pub buffer_size_bytes: u32,
    pub playback_rate_bytes_per_second: f64,
    pub pcm_format: PcmFormat,
}

/// Fake Audio API implementation with NON blocking playback behaviors.
pub struct FakeNonBlockingApi<PlatformPlaybackMetadata> {
    config: FakeApiConfig,
    _platform_playback_metadata: PhantomData<PlatformPlaybackMetadata>,
}

impl<PlatformPlaybackMetadata: PlaybackMetadata + Debug + Send + Sync>
    FakeNonBlockingApi<PlatformPlaybackMetadata>
{
    pub fn new(config: FakeApiConfig) -> Self {
        FakeNonBlockingApi { config, _platform_playback_metadata: PhantomData {} }
    }
}

impl<PlatformPlaybackMetadata: PlaybackMetadata + Debug + Send + Sync>
    AudioApi<FakeAudioDevice, String, PlatformPlaybackMetadata>
    for FakeNonBlockingApi<PlatformPlaybackMetadata>
{
    fn playback_mode(&self) -> PlaybackMode {
        PlaybackMode::NonBlocking
    }

    fn get_audio_device(
        &self,
        _device_id: &har_platform_api::audio::v2::AudioDeviceId,
    ) -> Result<Option<std::sync::Arc<AudioDevice<FakeAudioDevice>>>, Error> {
        unimplemented!("Non blocking Fake API does not support getting device")
    }

    fn try_play_bytes(
        &self,
        audio_device: &AudioDevice<FakeAudioDevice>,
        bytes: &[u8],
        playback_metadata: Option<PlatformPlaybackMetadata>,
    ) -> Result<AcceptedBytes, Error> {
        audio_device.platform_audio_device.add_event(PlaybackEvent::BytesPlayed(
            bytes.to_vec(),
            playback_metadata.map(|val| format!("{:?}", val)),
        ))?;
        Ok(bytes.len())
    }

    fn buffer_size_bytes(
        &self,
        _audio_device: &AudioDevice<FakeAudioDevice>,
    ) -> Result<u32, Error> {
        Ok(self.config.buffer_size_bytes)
    }

    fn pcm_format(&self, _audio_device: &AudioDevice<FakeAudioDevice>) -> Result<PcmFormat, Error> {
        Ok(self.config.pcm_format)
    }

    fn playback_rate(&self, _audio_device: &AudioDevice<FakeAudioDevice>) -> Result<f64, Error> {
        Ok(self.config.playback_rate_bytes_per_second)
    }

    fn open_device(&self, audio_device: &AudioDevice<FakeAudioDevice>) -> Result<(), Error> {
        audio_device.platform_audio_device.add_event(PlaybackEvent::Opened)
    }

    fn is_ready_for_more_bytes(
        &self,
        audio_device: &AudioDevice<FakeAudioDevice>,
        _timeout: Duration,
    ) -> Result<bool, Error> {
        let (time, bytes) = audio_device.platform_audio_device.last_played_bytes()?;
        let byte_playback_duration = Duration::from_secs_f64(
            bytes.len() as f64 / self.config.playback_rate_bytes_per_second,
        );

        Ok(Instant::now() > time + byte_playback_duration)
    }

    fn bytes_pending_playback(
        &self,
        _audio_device: &AudioDevice<FakeAudioDevice>,
    ) -> Result<u32, Error> {
        Ok(0)
    }

    fn close_device(&self, audio_device: &AudioDevice<FakeAudioDevice>) -> Result<(), Error> {
        audio_device.platform_audio_device.add_event(PlaybackEvent::Closed)
    }

    fn flush_remaining_bytes(
        &self,
        _audio_device: &AudioDevice<FakeAudioDevice>,
        _timeout: Duration,
    ) -> Result<String, Error> {
        Ok("Flush token".to_string())
    }

    fn has_flush_completed(
        &self,
        _audio_device: &AudioDevice<FakeAudioDevice>,
        _completion_token: &mut String,
    ) -> Result<bool, Error> {
        Ok(true)
    }

    fn set_volume_millibel(
        &self,
        audio_device: &AudioDevice<FakeAudioDevice>,
        volume: VolumeMillibel,
    ) -> Result<(), Error> {
        audio_device.platform_audio_device.add_event(PlaybackEvent::SetVolume(volume))
    }

    fn get_volume_millibel(
        &self,
        audio_device: &AudioDevice<FakeAudioDevice>,
    ) -> Result<VolumeMillibel, Error> {
        audio_device.platform_audio_device.last_volume_setting()
    }

    fn set_spatialization(
        &self,
        audio_device: &AudioDevice<FakeAudioDevice>,
        spatialization: har_platform_api::audio::v2::Spatialization,
    ) -> Result<(), Error> {
        audio_device
            .platform_audio_device
            .add_event(PlaybackEvent::SetSpatialization(spatialization))
    }
}
