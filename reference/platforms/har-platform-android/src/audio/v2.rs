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
use std::sync::Arc;

use har_platform_api::audio::v2::audio_api::{AcceptedBytes, BaseAudioDevice, PlaybackMetadata};
use har_platform_api::audio::v2::AudioApi;
use har_platform_api::audio::v2::AudioApiFactory;
use har_platform_api::audio::v2::AudioBus;
use har_platform_api::audio::v2::AudioDevice;
use har_platform_api::audio::v2::AudioDeviceId;
use har_platform_api::audio::v2::PcmFormat;
use har_platform_api::audio::v2::PlaybackMode;
use har_platform_api::audio::v2::Spatialization;
use har_platform_api::audio::v2::VolumeMillibel;
use har_platform_api::error::Error;

use com_google_displaysafety_audio::aidl::com::google::displaysafety::audio::AudioUsage::AudioUsage;
use com_google_displaysafety_audio::aidl::com::google::displaysafety::audio::IHarAudioVendor::IHarAudioVendor;
use com_google_displaysafety_audio::aidl::com::google::displaysafety::audio::PcmFormat::PcmFormat as AidlPcmFormat;
use com_google_displaysafety_audio::aidl::com::google::displaysafety::audio::PlaybackMode::PlaybackMode as AidlPlaybackMode;

/// Completion token for flush requests in non-blocking mode.
#[derive(Debug)]
pub struct PlatformFlushCompletionToken(pub i64);

/// Metadata associated with platform audio playback.
#[derive(Debug)]
pub struct PlatformPlaybackMetadata {
    /// The stream identifier.
    pub printable_stream_id: String,
    /// The playback completion percentage.
    pub percentage_completed: f64,
}

impl PlaybackMetadata for PlatformPlaybackMetadata {
    fn new(printable_stream_id: String, percentage_completed: f64) -> Self {
        Self { printable_stream_id, percentage_completed }
    }
}

/// Platform-specific audio device representation holding the Binder proxy.
pub struct PlatformAudioDevice {
    /// The AIDL audio usage type.
    pub usage: AudioUsage,
    /// The Binder strong proxy to the audio vendor daemon.
    pub vendor: binder::Strong<dyn IHarAudioVendor>,
}

impl Debug for PlatformAudioDevice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlatformAudioDevice").field("usage", &self.usage).finish()
    }
}

impl BaseAudioDevice for PlatformAudioDevice {
    fn has_volume_control(&self) -> bool {
        self.vendor.hasVolumeControl(self.usage).unwrap_or(false)
    }

    fn has_spatialization_control(&self) -> bool {
        self.vendor.hasSpatializationControl(self.usage).unwrap_or(false)
    }

    fn close_device(&self) -> Result<(), Error> {
        self.vendor
            .closeDevice(self.usage)
            .map_err(|e| Error::from(format!("closeDevice error: {:?}", e)))
    }
}

/// Factory for initializing the AIDL client audio API.
pub struct PlatformAudioApiFactory {}

impl AudioApiFactory<PlatformAudioDevice, PlatformFlushCompletionToken, PlatformPlaybackMetadata>
    for PlatformAudioApiFactory
{
    fn initialize_api() -> Result<
        Box<
            dyn AudioApi<
                PlatformAudioDevice,
                PlatformFlushCompletionToken,
                PlatformPlaybackMetadata,
            >,
        >,
        Error,
    > {
        let vendor = binder::wait_for_interface::<dyn IHarAudioVendor>(
            "com.google.displaysafety.audio.IHarAudioVendor/default",
        )
        .map_err(|e| Error::from(format!("Failed to connect to IHarAudioVendor: {:?}", e)))?;
        Ok(Box::new(PlatformAudioApi { vendor }))
    }

    fn audio_bus(audio_bus: AudioBus) -> Result<AudioDeviceId, Error> {
        match audio_bus {
            AudioBus::Default => Ok(AudioDeviceId::new("default_device")),
            AudioBus::Safety => Ok(AudioDeviceId::new("safety")),
            AudioBus::External => Ok(AudioDeviceId::new("external")),
        }
    }
}

/// Implementation of AudioApi acting as an AIDL IPC client.
pub struct PlatformAudioApi {
    vendor: binder::Strong<dyn IHarAudioVendor>,
}

impl AudioApi<PlatformAudioDevice, PlatformFlushCompletionToken, PlatformPlaybackMetadata>
    for PlatformAudioApi
{
    fn playback_mode(&self) -> PlaybackMode {
        match self.vendor.getPlaybackMode() {
            Ok(AidlPlaybackMode::BLOCKING) => PlaybackMode::Blocking,
            Ok(AidlPlaybackMode::NON_BLOCKING) => PlaybackMode::NonBlocking,
            _ => PlaybackMode::Blocking,
        }
    }

    fn get_audio_device(
        &self,
        device_id: &AudioDeviceId,
    ) -> Result<Option<Arc<AudioDevice<PlatformAudioDevice>>>, Error> {
        let usage = match device_id.as_string().as_str() {
            "safety" => AudioUsage::SAFETY_CHIME,
            "external" => AudioUsage::SYSTEM_SOUND,
            _ => AudioUsage::MEDIA_PLAYBACK,
        };
        let platform_audio_device = PlatformAudioDevice { usage, vendor: self.vendor.clone() };
        Ok(Some(Arc::new(AudioDevice::new(device_id.clone(), platform_audio_device))))
    }

    fn try_play_bytes(
        &self,
        audio_device: &AudioDevice<PlatformAudioDevice>,
        bytes: &[u8],
        _metadata: Option<PlatformPlaybackMetadata>,
    ) -> Result<AcceptedBytes, Error> {
        match audio_device
            .platform_audio_device
            .vendor
            .queuePlayBytes(audio_device.platform_audio_device.usage, bytes)
        {
            Ok(accepted) => Ok(accepted as AcceptedBytes),
            Err(e) => Err(Error::from(format!("queuePlayBytes error: {:?}", e))),
        }
    }

    fn buffer_size_bytes(
        &self,
        audio_device: &AudioDevice<PlatformAudioDevice>,
    ) -> Result<u32, Error> {
        match audio_device
            .platform_audio_device
            .vendor
            .getBufferSizeBytes(audio_device.platform_audio_device.usage)
        {
            Ok(size) => Ok(size as u32),
            Err(e) => Err(Error::from(format!("getBufferSizeBytes error: {:?}", e))),
        }
    }

    fn playback_rate(&self, audio_device: &AudioDevice<PlatformAudioDevice>) -> Result<f64, Error> {
        match audio_device
            .platform_audio_device
            .vendor
            .getPlaybackRate(audio_device.platform_audio_device.usage)
        {
            Ok(rate) => Ok(rate),
            Err(e) => Err(Error::from(format!("getPlaybackRate error: {:?}", e))),
        }
    }

    fn pcm_format(
        &self,
        audio_device: &AudioDevice<PlatformAudioDevice>,
    ) -> Result<PcmFormat, Error> {
        match audio_device
            .platform_audio_device
            .vendor
            .getPcmFormat(audio_device.platform_audio_device.usage)
        {
            Ok(AidlPcmFormat::PCM_FORMAT_S16_LE) => Ok(PcmFormat::PcmFormatS16Le),
            Ok(AidlPcmFormat::PCM_FORMAT_S32_LE) => Ok(PcmFormat::PcmFormatS32Le),
            Ok(AidlPcmFormat::PCM_FORMAT_S8) => Ok(PcmFormat::PcmFormatS8),
            Ok(AidlPcmFormat::PCM_FORMAT_S16_BE) => Ok(PcmFormat::PcmFormatS16Be),
            Ok(AidlPcmFormat::PCM_FORMAT_S32_BE) => Ok(PcmFormat::PcmFormatS32Be),
            Ok(AidlPcmFormat::PCM_FORMAT_FLOAT_LE) => Ok(PcmFormat::PcmFormatFloatLe),
            Ok(AidlPcmFormat::PCM_FORMAT_FLOAT_BE) => Ok(PcmFormat::PcmFormatFloatBe),
            _ => Err(Error::from("Unknown or unsupported PcmFormat from AIDL")),
        }
    }

    fn open_device(&self, audio_device: &AudioDevice<PlatformAudioDevice>) -> Result<(), Error> {
        audio_device
            .platform_audio_device
            .vendor
            .openDevice(audio_device.platform_audio_device.usage)
            .map_err(|e| Error::from(format!("openDevice error: {:?}", e)))
    }

    fn close_device(&self, audio_device: &AudioDevice<PlatformAudioDevice>) -> Result<(), Error> {
        audio_device
            .platform_audio_device
            .vendor
            .closeDevice(audio_device.platform_audio_device.usage)
            .map_err(|e| Error::from(format!("closeDevice error: {:?}", e)))
    }

    fn set_volume_millibel(
        &self,
        audio_device: &AudioDevice<PlatformAudioDevice>,
        volume: VolumeMillibel,
    ) -> Result<(), Error> {
        audio_device
            .platform_audio_device
            .vendor
            .setVolumeMillibel(audio_device.platform_audio_device.usage, volume.as_i32())
            .map_err(|e| Error::from(format!("setVolumeMillibel error: {:?}", e)))
    }

    fn get_volume_millibel(
        &self,
        audio_device: &AudioDevice<PlatformAudioDevice>,
    ) -> Result<VolumeMillibel, Error> {
        match audio_device
            .platform_audio_device
            .vendor
            .getVolumeMillibel(audio_device.platform_audio_device.usage)
        {
            Ok(mb) => Ok(VolumeMillibel::new(mb)),
            Err(e) => Err(Error::from(format!("getVolumeMillibel error: {:?}", e))),
        }
    }

    fn set_spatialization(
        &self,
        audio_device: &AudioDevice<PlatformAudioDevice>,
        spatialization: Spatialization,
    ) -> Result<(), Error> {
        let val = match spatialization {
            Spatialization::Center => 0,
            _ => 1,
        };
        audio_device
            .platform_audio_device
            .vendor
            .setSpatialization(audio_device.platform_audio_device.usage, val)
            .map_err(|e| Error::from(format!("setSpatialization error: {:?}", e)))
    }
}
