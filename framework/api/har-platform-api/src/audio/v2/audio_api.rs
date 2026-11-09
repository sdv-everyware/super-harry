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
use std::time::Duration;

use crate::audio::v2::AudioDevice;
use crate::audio::v2::AudioDeviceId;
use crate::audio::v2::PcmFormat;
use crate::audio::v2::Spatialization;
use crate::audio::v2::VolumeMillibel;
use crate::error::Error;
use crate::vehicle_data::VehicleDataType;
use std::sync::Arc;

/// Type alias for the number of bytes accepted by an audio device during a write operation.
pub type AcceptedBytes = usize;

/// Audio PAL API can be implemented using either blocking or non blocking writes.
///
/// If blocking mode is used, try_play_bytes is expected to block until the bytes have
/// been digested, where as for Non Blocking mode, try_play_bytes should return immediately.
///
/// Playback Mode will impact thread management in the audio framework, where non blocking API
/// will execute playback and control commands in the same thread, where as blocking will run
/// separate threads for control and playback.
///
#[derive(Debug, Clone, Copy)]
pub enum PlaybackMode {
    /// Calls to try_play_bytes block until bytes are digested.
    Blocking,
    /// Calls to try_play_bytes return immediately.
    NonBlocking,
}

/// Trait for platform-specific playback metadata.
///
/// This allows platforms to associate custom metadata with audio playback,
/// such as stream identifiers or progress information.
pub trait PlaybackMetadata {
    /// Creates new playback metadata.
    fn new(printable_stream_id: String, percentage_completed: f64) -> Self;
}

impl PlaybackMetadata for () {
    fn new(_printable_stream_id: String, _percentage_completed: f64) -> Self {}
}

/// BaseAudioDevice trait for shared functionality between blocking and non-blocking devices.
pub trait BaseAudioDevice {
    /// Returns whether the audio device has volume control or not.
    fn has_volume_control(&self) -> bool;
    /// Returns whether the audio device has spatialization control or not.
    fn has_spatialization_control(&self) -> bool;
    /// Closes the PCM device and clears the pointer.
    fn close_device(&self) -> Result<(), Error>;
}

/// Defines the Platform Abstraction Layer (PAL) API for audio playback.
///
/// This trait outlines the contract for platform-specific audio implementations,
/// enabling the audio framework to interact with various audio backends in a
/// standardized way. It supports both blocking and non-blocking playback modes.
/// Implementors must provide functionality for device discovery, playback control,
/// volume and spatialization adjustments, and PCM format handling.
pub trait AudioApi<
    PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync,
    FlushCompletionToken: Debug,
    PlatformPlaybackMetadata: PlaybackMetadata + Debug,
>: Send + Sync
{
    /// Returns the playback mode for the API.
    ///
    /// Note: Playback mode must remain constant for an instance of the API, if playback mode
    /// were to change during execution, this will break audio playback.
    fn playback_mode(&self) -> PlaybackMode;

    /// DEPRECATED: Returns a list of available devices.
    #[deprecated(note = "With the change to deliberate device use (not auto-starting threads for
        all devices) this function is no longer used by the audio framework, and should not be
        implemented by new API Implementations. ")]
    fn available_devices(&self) -> Result<Vec<AudioDevice<PlatformAudioDevice>>, Error> {
        Ok(vec![])
    }

    /// Returns a reference to an audio device, identified by AudioDeviceId.
    ///
    /// It is expected (but not strictly required) that this returns a reference to the same
    /// object if called multiple times, to ensure audio device pointers are unique.
    fn get_audio_device(
        &self,
        device_id: &AudioDeviceId,
    ) -> Result<Option<Arc<AudioDevice<PlatformAudioDevice>>>, Error>;

    /// Tries to play a slice of bytes to the given device.
    ///
    /// The function does not block waiting for the device to digest data, but returns
    /// once bytes are accepted by the device buffer.
    ///
    /// NOTE: This function does not guarantee all the bytes provided will be accepted by
    /// the device, but returns the amount of bytes which were accepted.
    ///
    /// In Tinyalsa: pcm_writei with PCM_NONBLOCK.
    fn try_play_bytes(
        &self,
        audio_device: &AudioDevice<PlatformAudioDevice>,
        bytes: &[u8],
        metadata: Option<PlatformPlaybackMetadata>,
    ) -> Result<AcceptedBytes, Error>;

    /// Gets the expected size of buffers written to the device.
    /// Size returned should be aligned with device parameters for buffer, startup/stop
    /// thresholds etc.
    fn buffer_size_bytes(
        &self,
        audio_device: &AudioDevice<PlatformAudioDevice>,
    ) -> Result<u32, Error>;

    /// Returns the device playback rate in bytes per second.
    /// IMPORTANT: This method exposes bytes rather than the more common frames
    /// per second of an audio device, this abstraction exists to enable the call
    /// site to be unaware of device properties, and manage audio as bytes.
    ///
    /// In Tinyalsa: pcm_frames_to_bytes(PCM -> config -> sample_rate)
    fn playback_rate(&self, audio_device: &AudioDevice<PlatformAudioDevice>) -> Result<f64, Error>;

    /// Audio Sample format expected by the API Implementation.
    ///
    /// In Tinyalsa: PCM -> config -> format
    fn pcm_format(
        &self,
        audio_device: &AudioDevice<PlatformAudioDevice>,
    ) -> Result<PcmFormat, Error>;

    /// Opens the given Audio Device, ensuring it is ready to play sound.
    ///
    /// In Tinyalsa: pcm_open + pcm_is_ready.
    fn open_device(&self, audio_device: &AudioDevice<PlatformAudioDevice>) -> Result<(), Error>;

    /// Checks if the AudioDevice is ready to accept more bytes.
    /// This method is used for asynchronous playback, where bytes are written to the
    /// device, followed by polling to enable other operations and to allow other
    /// operations during playback.
    ///
    /// Note: This function is only required for PlaybackMode::NonBlocking
    ///
    /// In Tinyalsa: pcm_wait
    fn is_ready_for_more_bytes(
        &self,
        _audio_device: &AudioDevice<PlatformAudioDevice>,
        _timeout: Duration,
    ) -> Result<bool, Error> {
        unimplemented!("is_ready_for_more_bytes only required for NonBlocking Playback Mode")
    }

    /// Gets the number of bytes which are in the device buffer pending playback.
    ///
    /// Note: This function is only required for PlaybackMode::NonBlocking
    ///
    /// In Tinyalsa: pcm_get_buffer_size - pcm_mmap_avail
    fn bytes_pending_playback(
        &self,
        _audio_device: &AudioDevice<PlatformAudioDevice>,
    ) -> Result<u32, Error> {
        unimplemented!("bytes_pending_playback only required for NonBlocking Playback Mode")
    }

    /// Closes a device connection.
    ///
    /// In Tinyalsa: pcm_close
    fn close_device(&self, audio_device: &AudioDevice<PlatformAudioDevice>) -> Result<(), Error>;

    /// Triggers flush of all pending bytes for the device
    ///
    /// Note: This function is only required for PlaybackMode::NonBlocking
    ///
    /// EXPERIMENTAL: The API for this function is currently work in progress and likely to change.
    /// TODO(http://b/331156169): Finalize how playback completion is handled.
    fn flush_remaining_bytes(
        &self,
        _audio_device: &AudioDevice<PlatformAudioDevice>,
        _timeout: Duration,
    ) -> Result<FlushCompletionToken, Error> {
        unimplemented!("flush_remaining_bytes only required for NonBlocking Playback Mode")
    }

    /// Triggers flush of all pending bytes for the device.
    ///
    /// Note: This function is only required for PlaybackMode::NonBlocking
    ///
    /// EXPERIMENTAL: The API for this function is currently work in progress and likely to change.
    /// TODO(http://b/331156169): Finalize how playback completion is handled.
    fn has_flush_completed(
        &self,
        _audio_device: &AudioDevice<PlatformAudioDevice>,
        _completion_token: &mut FlushCompletionToken,
    ) -> Result<bool, Error> {
        unimplemented!("has_flush_completed only required for NonBlocking Playback Mode")
    }

    /// Updates the volume of a device with given amount of Millibels.
    ///
    /// Note: The default Audio Framework will always use this function
    fn set_volume_millibel(
        &self,
        audio_device: &AudioDevice<PlatformAudioDevice>,
        volume: VolumeMillibel,
    ) -> Result<(), Error>;

    /// Updates the volume of a device with given amount of Millibels.
    ///
    /// Note: The default Audio Framework will always use this function
    fn get_volume_millibel(
        &self,
        audio_device: &AudioDevice<PlatformAudioDevice>,
    ) -> Result<VolumeMillibel, Error>;

    /// Updates the spatialization for an audio device.
    ///
    /// In Tinyalsa: mixer_ctl_set_value
    fn set_spatialization(
        &self,
        audio_device: &AudioDevice<PlatformAudioDevice>,
        spatialization: Spatialization,
    ) -> Result<(), Error>;

    /// Request changing a target vendor parameter value.
    fn set_custom_parameter(
        &self,
        _id: &str,
        _value: VehicleDataType,
    ) -> Result<VehicleDataType, Error> {
        Err(Error::from("AudioApi: set_custom_parameter is not implemented"))
    }

    /// Read a current value of a given vendor parameter.
    fn get_custom_parameter(&self, _id: &str) -> Result<VehicleDataType, Error> {
        Err(Error::from("AudioApi: get_custom_parameter is not implemented"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::v2::AudioDevice;
    use crate::vehicle_data::VehicleData;

    #[derive(Debug, PartialEq, Eq)]
    struct MockPlatformAudioDevice;

    impl BaseAudioDevice for MockPlatformAudioDevice {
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

    #[derive(Debug)]
    struct MockFlushCompletionToken;

    #[derive(Debug)]
    struct MockPlaybackMetadata;

    impl PlaybackMetadata for MockPlaybackMetadata {
        fn new(_printable_stream_id: String, _percentage_completed: f64) -> Self {
            Self
        }
    }

    struct MockAudioApi {
        playback_mode: PlaybackMode,
        device: Arc<AudioDevice<MockPlatformAudioDevice>>,
    }

    impl MockAudioApi {
        fn new(playback_mode: PlaybackMode) -> Self {
            Self {
                playback_mode,
                device: Arc::new(AudioDevice::new(
                    AudioDeviceId::new("mock_device"),
                    MockPlatformAudioDevice,
                )),
            }
        }
    }

    impl AudioApi<MockPlatformAudioDevice, MockFlushCompletionToken, MockPlaybackMetadata>
        for MockAudioApi
    {
        fn playback_mode(&self) -> PlaybackMode {
            self.playback_mode
        }

        fn get_audio_device(
            &self,
            _device_id: &AudioDeviceId,
        ) -> Result<Option<Arc<AudioDevice<MockPlatformAudioDevice>>>, Error> {
            Ok(Some(self.device.clone()))
        }

        fn try_play_bytes(
            &self,
            _audio_device: &AudioDevice<MockPlatformAudioDevice>,
            bytes: &[u8],
            _metadata: Option<MockPlaybackMetadata>,
        ) -> Result<AcceptedBytes, Error> {
            Ok(bytes.len())
        }

        fn buffer_size_bytes(
            &self,
            _audio_device: &AudioDevice<MockPlatformAudioDevice>,
        ) -> Result<u32, Error> {
            Ok(1024)
        }

        fn playback_rate(
            &self,
            _audio_device: &AudioDevice<MockPlatformAudioDevice>,
        ) -> Result<f64, Error> {
            Ok(48000.0)
        }

        fn pcm_format(
            &self,
            _audio_device: &AudioDevice<MockPlatformAudioDevice>,
        ) -> Result<PcmFormat, Error> {
            Ok(PcmFormat::PcmFormatS16Le)
        }

        fn open_device(
            &self,
            _audio_device: &AudioDevice<MockPlatformAudioDevice>,
        ) -> Result<(), Error> {
            Ok(())
        }

        fn close_device(
            &self,
            _audio_device: &AudioDevice<MockPlatformAudioDevice>,
        ) -> Result<(), Error> {
            Ok(())
        }

        fn set_volume_millibel(
            &self,
            _audio_device: &AudioDevice<MockPlatformAudioDevice>,
            _volume: VolumeMillibel,
        ) -> Result<(), Error> {
            Ok(())
        }

        fn get_volume_millibel(
            &self,
            _audio_device: &AudioDevice<MockPlatformAudioDevice>,
        ) -> Result<VolumeMillibel, Error> {
            Ok(VolumeMillibel::new(0))
        }

        fn set_spatialization(
            &self,
            _audio_device: &AudioDevice<MockPlatformAudioDevice>,
            _spatialization: Spatialization,
        ) -> Result<(), Error> {
            Ok(())
        }
    }

    #[test]
    fn test_playback_metadata_for_unit() {
        <() as PlaybackMetadata>::new("test".to_string(), 0.5);
        // This test mainly checks that the implementation for () exists and can be called.
    }

    #[test]
    fn test_default_available_devices() {
        let api = MockAudioApi::new(PlaybackMode::Blocking);
        #[allow(deprecated)]
        let devices = api.available_devices().unwrap();
        assert!(devices.is_empty());
    }

    #[test]
    #[should_panic(
        expected = "is_ready_for_more_bytes only required for NonBlocking Playback Mode"
    )]
    fn test_default_is_ready_for_more_bytes_panics() {
        let api = MockAudioApi::new(PlaybackMode::Blocking);
        let device = api.get_audio_device(&AudioDeviceId::new("mock_device")).unwrap().unwrap();
        let _ = api.is_ready_for_more_bytes(&device, Duration::from_secs(1));
    }

    #[test]
    #[should_panic(expected = "bytes_pending_playback only required for NonBlocking Playback Mode")]
    fn test_default_bytes_pending_playback_panics() {
        let api = MockAudioApi::new(PlaybackMode::Blocking);
        let device = api.get_audio_device(&AudioDeviceId::new("mock_device")).unwrap().unwrap();
        let _ = api.bytes_pending_playback(&device);
    }

    #[test]
    #[should_panic(expected = "flush_remaining_bytes only required for NonBlocking Playback Mode")]
    fn test_default_flush_remaining_bytes_panics() {
        let api = MockAudioApi::new(PlaybackMode::Blocking);
        let device = api.get_audio_device(&AudioDeviceId::new("mock_device")).unwrap().unwrap();
        let _ = api.flush_remaining_bytes(&device, Duration::from_secs(1));
    }

    #[test]
    #[should_panic(expected = "has_flush_completed only required for NonBlocking Playback Mode")]
    fn test_default_has_flush_completed_panics() {
        let api = MockAudioApi::new(PlaybackMode::Blocking);
        let device = api.get_audio_device(&AudioDeviceId::new("mock_device")).unwrap().unwrap();
        let mut token = MockFlushCompletionToken;
        let _ = api.has_flush_completed(&device, &mut token);
    }

    #[test]
    fn test_default_set_custom_parameter() {
        let api = MockAudioApi::new(PlaybackMode::Blocking);
        let result = api.set_custom_parameter(
            "param",
            VehicleDataType::String(VehicleData::new("param", "value".to_string())),
        );
        assert!(matches!(
            result,
            Err(Error::Msg(msg)) if msg == "AudioApi: set_custom_parameter is not implemented"
        ));
    }

    #[test]
    fn test_default_get_custom_parameter() {
        let api = MockAudioApi::new(PlaybackMode::Blocking);
        let result = api.get_custom_parameter("param");
        assert!(matches!(
            result,
            Err(Error::Msg(msg)) if msg == "AudioApi: get_custom_parameter is not implemented"
        ));
    }
}
