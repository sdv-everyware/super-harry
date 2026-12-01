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
use har_platform_api::audio::v2::AudioDeviceId;
use har_platform_api::audio::v2::PcmFormat;
use har_platform_api::audio::v2::PlaybackMode;
use har_platform_api::audio::v2::Spatialization;
use har_platform_api::audio::v2::VolumeMillibel;
use har_platform_api::error::Error;

use crate::mixer::TinyalsaMixerPointer;
use crate::tinyalsa_audio_device::TinyalsaAudioDevice;
use crate::tinyalsa_audio_device::TinyalsaPCMPointer;
use crate::tinyalsa_config_parser;
use har_platform_api::audio::v2::audio_api::{BaseAudioDevice, PlaybackMetadata};
use log::trace;
use log::warn;
use std::cmp;
use std::cmp::max;
use std::collections::HashMap;
use std::ffi::c_int;
use std::ffi::c_void;
use std::ffi::CStr;
use std::sync::atomic::Ordering as AtomicOrdering;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::MutexGuard;
use std::time::Duration;
use std::time::Instant;

/// Type alias for the sound card number.
pub type SoundCardNumber = u32;

/// Metadata to provide on each call to try_play_bytes.
#[derive(Debug)]
pub struct TinyalsaPlaybackMetadata {
    /// A unique identifier for the stream, for logging purposes.
    pub printable_stream_id: String,
    /// Percentage of the stream that has been completed, between 0.0 and 1.0.
    pub percentage_completed: f64,
}

impl TinyalsaPlaybackMetadata {
    fn trace_log(&self) {
        trace!(
            "Audio playback stream {:?}, completed {:.0}%",
            self.printable_stream_id,
            self.percentage_completed * 100.0
        )
    }
}

impl PlaybackMetadata for TinyalsaPlaybackMetadata {
    fn new(printable_stream_id: String, percentage_completed: f64) -> Self {
        Self { printable_stream_id, percentage_completed }
    }
}

/// Implementation for har-audio-pal Audio API using Tinyalsa.
pub struct TinyalsaAudioApi {
    playback_mode: PlaybackMode,
    devices: HashMap<AudioDeviceId, Arc<AudioDevice<TinyalsaAudioDevice>>>,
    mixers: Mutex<HashMap<SoundCardNumber, Arc<Mutex<TinyalsaMixerPointer>>>>,
}

impl TinyalsaAudioApi {
    /// Creates a new instance of the Tinyalsa Audio Api.
    pub fn from_device_config<S: Into<String>>(
        config_json: S,
        playback_mode: PlaybackMode,
    ) -> Result<TinyalsaAudioApi, Error> {
        Ok(TinyalsaAudioApi {
            mixers: Mutex::new(HashMap::new()),
            devices: tinyalsa_config_parser::parse_json_string(config_json)?
                .into_iter()
                .map(|device| (device.id.clone(), Arc::new(device)))
                .collect(),
            playback_mode,
        })
    }

    /// Gets the mixer for the given sound card.
    ///
    /// If the mixer was not already opened, it is opened here.
    fn get_mixer(
        &self,
        sound_card_number: &SoundCardNumber,
    ) -> Result<Arc<Mutex<TinyalsaMixerPointer>>, Error> {
        let mut mixers_locked = self.mixers.lock()?;
        if let Some(mixer_ptr) = mixers_locked.get(sound_card_number) {
            return Ok(Arc::clone(mixer_ptr));
        }
        let mixer = Arc::new(Mutex::new(TinyalsaMixerPointer::open(sound_card_number)?));
        mixers_locked.insert(*sound_card_number, Arc::clone(&mixer));
        Ok(mixer)
    }

    /// Internal API method to define the buffer size in bytes.
    #[allow(clippy::unnecessary_cast)]
    fn buffer_size_bytes_internal(pcm: &MutexGuard<TinyalsaPCMPointer>) -> usize {
        // SAFETY: pcm.raw_ptr() provides a valid pointer due to the MutexGuard.
        let pcm_config = unsafe { tinyalsa_rs::pcm_get_config(pcm.raw_ptr()) };
        // Using the start threshold as buffer size ensure audio is played immediately.
        // Start threshold in Tinyalsa is default configured to PCM buffer / 2.
        // SAFETY: pcm_config is a valid pointer obtained from a valid PCM stream.
        let frames_per_buffer: u32 = unsafe { (*pcm_config).start_threshold as u32 };
        // SAFETY: pcm.raw_ptr() is a valid pointer, and frames_per_buffer is
        // derived from a valid pcm_config.
        unsafe { tinyalsa_rs::pcm_frames_to_bytes(pcm.raw_ptr(), frames_per_buffer) as usize }
    }
}

impl AudioApi<TinyalsaAudioDevice, TinyalsaFlushCompletionToken, TinyalsaPlaybackMetadata>
    for TinyalsaAudioApi
{
    fn playback_mode(&self) -> PlaybackMode {
        self.playback_mode
    }

    fn get_audio_device(
        &self,
        device_id: &AudioDeviceId,
    ) -> Result<Option<Arc<AudioDevice<TinyalsaAudioDevice>>>, Error> {
        Ok(self.devices.get(device_id).map(Arc::clone))
    }

    fn try_play_bytes(
        &self,
        audio_device: &AudioDevice<TinyalsaAudioDevice>,
        buffer_bytes: &[u8],
        playback_metadata: Option<TinyalsaPlaybackMetadata>,
    ) -> Result<AcceptedBytes, Error> {
        if let Some(metadata) = playback_metadata {
            metadata.trace_log()
        }
        let pcm = audio_device.platform_audio_device.pcm_pointer.lock()?;
        let pcm_buffer_size_bytes = Self::buffer_size_bytes_internal(&pcm);

        let mut buffer = buffer_bytes.to_vec();

        // If the bytes provided are less than a full buffer, they are padded with 0s.
        if let Some(padding_size) = pcm_buffer_size_bytes.checked_sub(buffer.len()) {
            buffer.extend(vec![0; padding_size]);
        }
        // SAFETY: pcm.raw_ptr() is a valid pointer, and buffer.len() is the byte count.
        let buffer_frames =
            unsafe { tinyalsa_rs::pcm_bytes_to_frames(pcm.raw_ptr(), buffer.len() as u32) };

        // Write buffer to PCM.
        // Note: The PCM might not accept the whole buffer, hence the amount of frames accepted is returned.
        // SAFETY: pcm.raw_ptr() is a valid PCM pointer. buffer.as_ptr() points to valid data owned by `buffer`. buffer_frames is the calculated number of frames to write.
        let frames_accepted: c_int = unsafe {
            tinyalsa_rs::pcm_writei(pcm.raw_ptr(), buffer.as_ptr() as *const c_void, buffer_frames)
        };

        // pcm_writei returns negative number in case of an error.
        if frames_accepted < 0 {
            // SAFETY: pcm.raw_ptr() is a valid PCM pointer. This is called when pcm_writei indicates an error.
            return Err(unsafe { Error::Msg(get_pcm_error(pcm.raw_ptr())) });
        }
        // SAFETY: pcm.raw_ptr() is a valid PCM pointer. frames_accepted is the valid number of frames written by pcm_writei.
        let mut bytes_accepted =
            unsafe { tinyalsa_rs::pcm_frames_to_bytes(pcm.raw_ptr(), frames_accepted as u32) };

        // For padded buffers, the API never returns that it accepted more than what was played.
        bytes_accepted = cmp::min(bytes_accepted, buffer_bytes.len() as u32);
        Ok(bytes_accepted as AcceptedBytes)
    }

    fn buffer_size_bytes(
        &self,
        audio_device: &AudioDevice<TinyalsaAudioDevice>,
    ) -> Result<u32, Error> {
        let pcm = audio_device.platform_audio_device.pcm_pointer.lock()?;
        Ok(Self::buffer_size_bytes_internal(&pcm) as u32)
    }

    fn playback_rate(&self, audio_device: &AudioDevice<TinyalsaAudioDevice>) -> Result<f64, Error> {
        let pcm = audio_device.platform_audio_device.pcm_pointer.lock()?;
        // SAFETY: pcm.raw_ptr() is a valid PCM pointer.
        let frames_per_second = unsafe { tinyalsa_rs::pcm_get_rate(pcm.raw_ptr()) };
        // SAFETY: pcm.raw_ptr() is a valid PCM pointer.
        let bytes_per_frame: u32 = unsafe { tinyalsa_rs::pcm_frames_to_bytes(pcm.raw_ptr(), 1) };
        Ok(frames_per_second as f64 * bytes_per_frame as f64)
    }

    fn pcm_format(
        &self,
        audio_device: &AudioDevice<TinyalsaAudioDevice>,
    ) -> Result<PcmFormat, Error> {
        let pcm = audio_device.platform_audio_device.pcm_pointer.lock()?;
        // SAFETY: The `pcm` pointer is from a successfully opened and checked device.
        // The tinyalsa API guarantees `pcm_get_config` returns a valid, non-null
        // pointer for a valid PCM device. Therefore, `pcm_config` can be safely
        // dereferenced.
        let pcm_config = unsafe { tinyalsa_rs::pcm_get_config(pcm.raw_ptr()) };
        // SAFETY: `pcm_config` is a valid pointer, as established above. It is safe
        // to dereference it to access the `format` field.
        match unsafe { (*pcm_config).format } {
            tinyalsa_rs::pcm_format_PCM_FORMAT_S8 => Ok(PcmFormat::PcmFormatS8),
            tinyalsa_rs::pcm_format_PCM_FORMAT_S16_LE => Ok(PcmFormat::PcmFormatS16Le),
            tinyalsa_rs::pcm_format_PCM_FORMAT_S32_LE => Ok(PcmFormat::PcmFormatS32Le),
            _ => Err(Error::from(format!(
                "Unable to find Pcm Format mapping for format {:?}",
                // SAFETY: pcm_config is a valid pointer obtained from a valid PCM stream.
                unsafe { (*pcm_config).format }
            ))),
        }
    }

    fn open_device(&self, audio_device: &AudioDevice<TinyalsaAudioDevice>) -> Result<(), Error> {
        let mut pcm = audio_device.platform_audio_device.pcm_pointer.lock()?;
        if pcm.is_open() {
            return Ok(());
        }
        let mut flags = tinyalsa_rs::PCM_OUT | tinyalsa_rs::PCM_MMAP;
        if matches!(self.playback_mode, PlaybackMode::NonBlocking) {
            flags |= tinyalsa_rs::PCM_NONBLOCK;
        }
        // SAFETY: Card and device numbers are valid u32. Flags are correctly set. pcm_config is a valid pointer to the configuration for this device.
        let opened_pcm: *mut tinyalsa_rs::pcm = unsafe {
            tinyalsa_rs::pcm_open(
                audio_device.platform_audio_device.card_number,
                audio_device.platform_audio_device.device_number,
                flags,
                &audio_device.platform_audio_device.pcm_config,
            )
        };
        // SAFETY: opened_pcm is the pointer returned by pcm_open. pcm_is_ready checks its validity for I/O.
        if unsafe { tinyalsa_rs::pcm_is_ready(opened_pcm) } == 0 {
            // SAFETY: opened_pcm is the pointer from pcm_open. This is called when pcm_is_ready indicates an error or not ready.
            return Err(unsafe { Error::Msg(get_pcm_error(opened_pcm)) });
        }
        pcm.update(opened_pcm);
        Ok(())
    }

    fn is_ready_for_more_bytes(
        &self,
        audio_device: &AudioDevice<TinyalsaAudioDevice>,
        timeout: Duration,
    ) -> Result<bool, Error> {
        let pcm = audio_device.platform_audio_device.pcm_pointer.lock()?;
        // Returns 0 if timeout occurred, 1 if a frame is available, and negative if error.
        // SAFETY: pcm.raw_ptr() is a valid PCM pointer. The timeout is correctly converted to milliseconds.
        let poll_response = unsafe {
            tinyalsa_rs::pcm_wait(
                pcm.raw_ptr(),
                /* timeout_millis= */ timeout.as_millis() as i32,
            )
        };
        if poll_response < 0 {
            return Err(Error::Msg(format!("pcm_wait returned error code {}", poll_response)));
        }
        Ok(poll_response == 1)
    }

    fn bytes_pending_playback(
        &self,
        audio_device: &AudioDevice<TinyalsaAudioDevice>,
    ) -> Result<u32, Error> {
        let pcm = audio_device.platform_audio_device.pcm_pointer.lock()?;
        // SAFETY: pcm.raw_ptr() is a valid PCM pointer.
        let pcm_buffer_frames = unsafe { tinyalsa_rs::pcm_get_buffer_size(pcm.raw_ptr()) };
        // Note that the number of frames available can actually be > the pcm_buffer frames due hardware and software buffers.
        // Hence the number returned here is an approximation.
        // SAFETY: pcm.raw_ptr() is a valid PCM pointer.
        let frames_available = unsafe { tinyalsa_rs::pcm_mmap_avail(pcm.raw_ptr()) as u32 };
        let pending_frames = max(pcm_buffer_frames as i32 - frames_available as i32, 0) as u32;
        // SAFETY: pcm.raw_ptr() is a valid PCM pointer. pending_frames is calculated from valid PCM properties.
        Ok(unsafe { tinyalsa_rs::pcm_frames_to_bytes(pcm.raw_ptr(), pending_frames) })
    }

    fn close_device(&self, audio_device: &AudioDevice<TinyalsaAudioDevice>) -> Result<(), Error> {
        audio_device.platform_audio_device.close_device()
    }

    fn flush_remaining_bytes(
        &self,
        audio_device: &AudioDevice<TinyalsaAudioDevice>,
        timeout: Duration,
    ) -> Result<TinyalsaFlushCompletionToken, Error> {
        // TODO(http://b/331156169): Flushing data / Completion is currently WIP.
        // It would be expected for this to call Tinyalsa pcm_drain or similar API function.
        // At the moment this call seems to break for non blocking PCMs, hence the completion
        // token does a heuristic.
        let pending_bytes = self.bytes_pending_playback(audio_device)?;
        Ok(TinyalsaFlushCompletionToken {
            timeout,
            start_time: Instant::now(),
            last_change_in_pending_bytes: Instant::now(),
            last_pending_bytes: pending_bytes,
        })
    }

    fn has_flush_completed(
        &self,
        audio_device: &AudioDevice<TinyalsaAudioDevice>,
        completion_token: &mut TinyalsaFlushCompletionToken,
    ) -> Result<bool, Error> {
        // TODO(http://b/331156169): Flushing data / Completion is currently WIP.
        let pending_bytes = self.bytes_pending_playback(audio_device)?;
        if pending_bytes == 0 {
            return Ok(true);
        }
        if pending_bytes > completion_token.last_pending_bytes {
            // More data was scheduled to play, making previous flush redundant.
            return Ok(true);
        }
        let now = Instant::now();
        if pending_bytes != completion_token.last_pending_bytes {
            completion_token.last_change_in_pending_bytes = now;
            completion_token.last_pending_bytes = pending_bytes;
        }
        if completion_token.last_change_in_pending_bytes.elapsed() > Duration::from_millis(10) {
            // There has not been any bytes digested for 10 ms.
            return Ok(true);
        }
        if completion_token.start_time.elapsed() > completion_token.timeout {
            return Ok(true);
        }
        Ok(false)
    }

    fn set_volume_millibel(
        &self,
        audio_device: &AudioDevice<TinyalsaAudioDevice>,
        volume: VolumeMillibel,
    ) -> Result<(), Error> {
        let last_volume_cache = &audio_device.platform_audio_device.last_volume_millibel_setting;
        if last_volume_cache.load(AtomicOrdering::Relaxed) == volume.as_u32() {
            // Do nothing if volume did not change since last call.
            return Ok(());
        }
        last_volume_cache.store(volume.as_u32(), AtomicOrdering::Relaxed);
        if !audio_device.platform_audio_device.has_volume_control() {
            warn!("Setting volume on audio device which does not have volume control, device {:?}, volume {:?}", &audio_device.id, &volume);
            return Ok(());
        }
        let volume_control = &audio_device.platform_audio_device.volume_control;
        let volume_control_value = volume_control.convert_millibel_to_control_value(&volume)?;
        let mixer = self.get_mixer(&audio_device.platform_audio_device.card_number)?;
        let mixer_lock = mixer.lock()?;
        // SAFETY: mixer_lock.raw_ptr() provides a valid mixer pointer. control_id is the identifier for the mixer control.
        let control =
            unsafe { tinyalsa_rs::mixer_get_ctl(mixer_lock.raw_ptr(), volume_control.control_id) };
        if control.is_null() {
            return Err(Error::Msg(format!(
                "Unable to get mixer control id {} on card {}",
                volume_control.control_id, audio_device.platform_audio_device.card_number
            )));
        }
        let control_numbers = if !volume_control.control_numbers.is_empty() {
            volume_control.control_numbers.clone()
        } else {
            // If there are no specified control numbers on device all are updated.
            // SAFETY: control is a non-null pointer to a mixer control, validated by the preceding null check.
            (0..unsafe { tinyalsa_rs::mixer_ctl_get_num_values(control) }).collect()
        };
        for value_num in control_numbers {
            // SAFETY: control is a non-null pointer. value_num is a valid index. volume_control_value is the value to be set.
            unsafe {
                tinyalsa_rs::mixer_ctl_set_value(control, value_num, volume_control_value as i32)
            };
        }
        Ok(())
    }

    fn get_volume_millibel(
        &self,
        audio_device: &AudioDevice<TinyalsaAudioDevice>,
    ) -> Result<VolumeMillibel, Error> {
        if !audio_device.platform_audio_device.has_volume_control() {
            return Ok(VolumeMillibel::new(0));
        }

        let volume_control = &audio_device.platform_audio_device.volume_control;
        let mixer = self.get_mixer(&audio_device.platform_audio_device.card_number)?;
        let mixer_lock = mixer.lock()?;
        // SAFETY: mixer_lock.raw_ptr() provides a valid mixer pointer. control_id is the identifier for the mixer control.
        let control =
            unsafe { tinyalsa_rs::mixer_get_ctl(mixer_lock.raw_ptr(), volume_control.control_id) };
        if control.is_null() {
            return Err(Error::Msg(format!(
                "Unable to get mixer control id {} on card {}",
                volume_control.control_id, audio_device.platform_audio_device.card_number
            )));
        }
        let control_number = volume_control.control_numbers.first().unwrap_or(&0);
        // SAFETY: control is a non-null pointer, validated by the preceding null check. control_number is a valid index for the control value.
        let control_volume_value =
            unsafe { tinyalsa_rs::mixer_ctl_get_value(control, *control_number) as u32 };
        let millibel_value =
            volume_control.convert_control_to_millibel_value(&control_volume_value)?;
        Ok(millibel_value)
    }

    fn set_spatialization(
        &self,
        audio_device: &AudioDevice<TinyalsaAudioDevice>,
        spatialization: Spatialization,
    ) -> Result<(), Error> {
        if !audio_device.platform_audio_device.has_spatialization_control() {
            warn!("Setting spatialization on audio device which does not have spatialization control, device {:?}, spatialization {:?}", &audio_device, &spatialization);
            return Ok(());
        }
        unimplemented!("Spatialization using Tinyalsa not implemented")
    }
}

/// # Safety
///
///  This function is unsafe because it dereferences a raw pointer from
/// `tinyalsa_rs::pcm_get_error`. The caller must ensure `pcm` is a valid pointer,
/// typically one that has just resulted in an error from another tinyalsa function.
unsafe fn get_pcm_error(pcm: *mut tinyalsa_rs::pcm) -> String {
    // SAFETY: `tinyalsa_rs::pcm_get_error` is guaranteed to return
    // a pointer to a valid, null-terminated C string with a static lifetime,
    // which is required by `CStr::from_ptr`.
    unsafe {
        let message: &CStr = CStr::from_ptr(tinyalsa_rs::pcm_get_error(pcm));
        message.to_str().unwrap().to_string()
    }
}

/// Token used to track state of completion after a flush_remaining_bytes call was issued.
#[derive(Debug)]
pub struct TinyalsaFlushCompletionToken {
    start_time: Instant,
    last_change_in_pending_bytes: Instant,
    last_pending_bytes: u32,
    timeout: Duration,
}
