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

use har_platform_api::audio::v2::AcceptedBytes;
use har_platform_api::audio::v2::AudioApi;
use har_platform_api::audio::v2::AudioDevice;
use har_platform_api::audio::v2::PcmFormat;
use har_platform_api::audio::v2::PlaybackMode;
use har_platform_api::audio::v2::Spatialization;
use har_platform_api::error::Error;

use std::time::Duration;

use crate::tinyalsa_audio_api::TinyalsaAudioApi;
use crate::tinyalsa_audio_api::TinyalsaFlushCompletionToken;
use crate::tinyalsa_audio_device::TinyalsaAudioDevice;
use crate::TinyalsaPlaybackMetadata;

/// Channel setting which ise used for input to the API.
///
/// This is mostly just defined to make the mono input explicit, there is no intention
/// to expand this API to support other formats.
pub enum InputChannels {
    /// Single channel input.
    Mono,
}

/// Tinyalsa API wrapper which enables playback using mono channel data on multi-channel devices.
/// Bytes played are extrapolated to play the same data on each PCM channel.
///
/// Note: Using this API is discouraged to use in production as it's less efficient and less reliable
/// than matching assets with audio hardware. Extrapolation as in this file is mainly intended to
/// support different hardware configurations during development.
pub struct TinyalsaChannelExtrapolatingApi {
    api: TinyalsaAudioApi,
    input_channels: InputChannels,
}

impl TinyalsaChannelExtrapolatingApi {
    /// Creates a new instance of the Api.
    pub fn from_device_config<S: Into<String>>(
        config_json: S,
        input_channels: InputChannels,
        playback_mode: PlaybackMode,
    ) -> Result<TinyalsaChannelExtrapolatingApi, Error> {
        Ok(TinyalsaChannelExtrapolatingApi {
            api: TinyalsaAudioApi::from_device_config(config_json, playback_mode)?,
            input_channels,
        })
    }
}

impl AudioApi<TinyalsaAudioDevice, TinyalsaFlushCompletionToken, TinyalsaPlaybackMetadata>
    for TinyalsaChannelExtrapolatingApi
{
    fn playback_mode(&self) -> har_platform_api::audio::v2::PlaybackMode {
        self.api.playback_mode()
    }

    fn get_audio_device(
        &self,
        device_id: &har_platform_api::audio::v2::AudioDeviceId,
    ) -> Result<Option<std::sync::Arc<AudioDevice<TinyalsaAudioDevice>>>, Error> {
        self.api.get_audio_device(device_id)
    }

    fn open_device(&self, audio_device: &AudioDevice<TinyalsaAudioDevice>) -> Result<(), Error> {
        self.api.open_device(audio_device)
    }

    fn try_play_bytes(
        &self,
        audio_device: &AudioDevice<TinyalsaAudioDevice>,
        buffer_bytes: &[u8],
        playback_metadata: Option<TinyalsaPlaybackMetadata>,
    ) -> Result<AcceptedBytes, Error> {
        if !matches!(self.input_channels, InputChannels::Mono) {
            return Err(Error::from("Channel extrapolation only supports mono channel input"));
        }
        if audio_device.platform_audio_device.pcm_config.format
            != tinyalsa_rs::pcm_format_PCM_FORMAT_S16_LE
        {
            return Err(Error::from("Channel extrapolation currently only supports S16_LE format"));
        }
        // SAFETY: Assumes buffer_bytes contains S16_LE PCM data, as checked prior. `align_to` is used to convert `&[u8]` to `&[i16]`.
        // This is safe if the buffer is correctly aligned and its length is a multiple of `size_of::<i16>()`.
        // The code relies on the input `buffer_bytes` being valid S16_LE PCM data.
        // The `.1` accesses the aligned middle part; unaligned prefix/suffix are discarded.
        let buffer_frames = unsafe { buffer_bytes.align_to::<i16>().1.to_vec() };
        let extrapolated_buffer: Vec<i16> = buffer_frames
            .into_iter()
            .flat_map(|frame| {
                vec![frame; audio_device.platform_audio_device.pcm_config.channels as usize]
            })
            .collect();
        // SAFETY: `extrapolated_buffer` is a `Vec<i16>`. `align_to::<u8>()` reinterprets it as `&[u8]`.
        // This is safe as `align_of::<u8>()` is 1, meaning any valid `&[i16]` slice is also valid as `&[u8]`.
        // The `.1` ensures we get the byte representation of the i16 data.
        let extrapolated_buffer_bytes = unsafe { extrapolated_buffer.align_to::<u8>().1.to_vec() };
        let bytes_accepted = self.api.try_play_bytes(
            audio_device,
            extrapolated_buffer_bytes.as_slice(),
            playback_metadata,
        )?;
        let mono_bytes_accepted =
            bytes_accepted / audio_device.platform_audio_device.pcm_config.channels as usize;
        Ok(mono_bytes_accepted as AcceptedBytes)
    }

    fn buffer_size_bytes(
        &self,
        audio_device: &AudioDevice<TinyalsaAudioDevice>,
    ) -> Result<u32, Error> {
        let pcm_buffer_size_bytes = self.api.buffer_size_bytes(audio_device)?;
        let mono_buffer_size_bytes =
            pcm_buffer_size_bytes / audio_device.platform_audio_device.pcm_config.channels;
        Ok(mono_buffer_size_bytes)
    }

    fn pcm_format(
        &self,
        audio_device: &AudioDevice<TinyalsaAudioDevice>,
    ) -> Result<PcmFormat, Error> {
        self.api.pcm_format(audio_device)
    }

    fn playback_rate(&self, audio_device: &AudioDevice<TinyalsaAudioDevice>) -> Result<f64, Error> {
        let pcm_playback_rate_bytes = self.api.playback_rate(audio_device)?;
        let mono_playback_rate_bytes =
            pcm_playback_rate_bytes / audio_device.platform_audio_device.pcm_config.channels as f64;
        Ok(mono_playback_rate_bytes)
    }

    fn is_ready_for_more_bytes(
        &self,
        audio_device: &AudioDevice<TinyalsaAudioDevice>,
        timeout: Duration,
    ) -> Result<bool, Error> {
        self.api.is_ready_for_more_bytes(audio_device, timeout)
    }

    fn flush_remaining_bytes(
        &self,
        audio_device: &AudioDevice<TinyalsaAudioDevice>,
        timeout: Duration,
    ) -> Result<TinyalsaFlushCompletionToken, Error> {
        self.api.flush_remaining_bytes(audio_device, timeout)
    }

    fn has_flush_completed(
        &self,
        audio_device: &AudioDevice<TinyalsaAudioDevice>,
        completion_token: &mut TinyalsaFlushCompletionToken,
    ) -> Result<bool, Error> {
        self.api.has_flush_completed(audio_device, completion_token)
    }

    fn bytes_pending_playback(
        &self,
        audio_device: &AudioDevice<TinyalsaAudioDevice>,
    ) -> Result<u32, Error> {
        let pcm_bytes_pending = self.api.bytes_pending_playback(audio_device)?;
        let mono_bytes_pending =
            pcm_bytes_pending / audio_device.platform_audio_device.pcm_config.channels;
        Ok(mono_bytes_pending)
    }

    fn close_device(&self, audio_device: &AudioDevice<TinyalsaAudioDevice>) -> Result<(), Error> {
        self.api.close_device(audio_device)
    }

    fn set_spatialization(
        &self,
        audio_device: &AudioDevice<TinyalsaAudioDevice>,
        spatialization: Spatialization,
    ) -> Result<(), Error> {
        self.api.set_spatialization(audio_device, spatialization)
    }

    fn set_volume_millibel(
        &self,
        audio_device: &AudioDevice<TinyalsaAudioDevice>,
        volume: har_platform_api::audio::v2::VolumeMillibel,
    ) -> Result<(), Error> {
        self.api.set_volume_millibel(audio_device, volume)
    }

    fn get_volume_millibel(
        &self,
        audio_device: &AudioDevice<TinyalsaAudioDevice>,
    ) -> Result<har_platform_api::audio::v2::VolumeMillibel, Error> {
        self.api.get_volume_millibel(audio_device)
    }
}
