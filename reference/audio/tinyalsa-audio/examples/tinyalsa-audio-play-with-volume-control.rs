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

//! Demonstrates using the tinyalsa-audio crate to adjust audio device controls.

use har_platform_api::audio::v2::audio_api::{BaseAudioDevice, PlaybackMetadata};
use har_platform_api::audio::v2::AudioDeviceId;
use har_platform_api::audio::v2::PlaybackMode;
use log::error;
use log::info;
use std::f64::consts::PI;
use std::fmt::Debug;
use std::thread;
use std::time::Duration;
use std::time::Instant;
use tinyalsa_audio::tinyalsa_channel_extrapolating_api::InputChannels;
use tinyalsa_audio::tinyalsa_channel_extrapolating_api::TinyalsaChannelExtrapolatingApi;
use tinyalsa_audio::TinyalsaPlaybackMetadata;

use har_platform_api::audio::v2::AudioApi;
use har_platform_api::audio::v2::AudioDevice;
use har_platform_api::audio::v2::VolumeMillibel;
use har_platform_api::error::Error;

use tinyalsa_audio::TinyalsaAudioDevice;
use tinyalsa_audio::TinyalsaFlushCompletionToken;

const AUDIO_DEVICE_CONFIG: &str = include_str!("example_device_config.json");

/// Example app which:
/// 1. Instantiates the Tinyalsa API
/// 2. Plays a synthesized constant tone to the sound output configured in
///    example_device_config.json
/// 3. Modulates the volume using a sine curve during playback.
///
/// NOTE: The example requires having both PCM device and mixer controls available.
/// Hence it will commonly fail on Cloudtop.
fn main() {
    har_log::init_logger("tinyalsa-audio-play-with-volume-control");
    info!("Tinyalsa playback sample: Starting");
    let start_time = Instant::now();

    if let Err(err) = tinyalsa_audio::validate_config(AUDIO_DEVICE_CONFIG) {
        error!("Audio Device config is invalid, exiting. {:?}", err);
        return;
    }

    let api: &dyn AudioApi<
        TinyalsaAudioDevice,
        TinyalsaFlushCompletionToken,
        TinyalsaPlaybackMetadata,
    > = &TinyalsaChannelExtrapolatingApi::from_device_config(
        AUDIO_DEVICE_CONFIG,
        InputChannels::Mono,
        PlaybackMode::NonBlocking,
    )
    .expect("Failed to initialize Tinyalsa API");

    let device_id = AudioDeviceId::new("default_device".to_string());
    let playback_device_option =
        api.get_audio_device(&device_id).expect("Failed to get audio device");
    let playback_device = playback_device_option.expect("Audio device not found");
    info!("Using playback device: {:#?}", &playback_device);

    api.open_device(&playback_device).expect("Failed to open playback device");

    playback_loop(api, &playback_device).expect("Error happened during playback loop");

    await_playback_completion(api, &playback_device)
        .expect("Error waiting for playback to complete");

    api.close_device(&playback_device).expect("Failed to close playback device");
    info!("Tinyalsa playback sample: Finished after ({:?})", start_time.elapsed());
}

fn playback_loop<
    PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
    FlushCompletionToken: Debug + Send + Sync + 'static,
    PlatformPlaybackMetadata: PlaybackMetadata + Debug + Send + Sync + 'static,
>(
    api: &dyn AudioApi<PlatformAudioDevice, FlushCompletionToken, PlatformPlaybackMetadata>,
    playback_device: &AudioDevice<PlatformAudioDevice>,
) -> Result<(), Error> {
    let chunk_size = api.buffer_size_bytes(playback_device)? as usize;
    let byte_rate = api.playback_rate(playback_device)?;

    let start_time = Instant::now();
    let mut playback_iter = 0;
    while start_time.elapsed() < Duration::from_secs(10) {
        let chunk = generate_chunk(byte_rate, playback_iter, chunk_size);
        let accepted_bytes = api.try_play_bytes(playback_device, chunk.as_slice(), None)?;

        playback_iter += accepted_bytes;
        loop {
            let ready_for_bytes =
                api.is_ready_for_more_bytes(playback_device, Duration::from_millis(5))?;
            if ready_for_bytes {
                break;
            }
            update_volume(api, playback_device, start_time.elapsed());
        }
    }
    Ok(())
}

/// Updates volume based on a sine curve with a period of 3 seconds.
fn update_volume<
    PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
    FlushCompletionToken: Debug + Send + Sync + 'static,
    PlatformPlaybackMetadata: PlaybackMetadata + Debug + Send + Sync + 'static,
>(
    api: &dyn AudioApi<PlatformAudioDevice, FlushCompletionToken, PlatformPlaybackMetadata>,
    playback_device: &AudioDevice<PlatformAudioDevice>,
    elapsed_time: Duration,
) {
    const MAX_VOLUME_MILLIBEL: f64 = 6_000.0;
    let sin_amp = f64::sin(2.0 * PI * elapsed_time.as_secs_f64() / 3.0);
    let volume_millibel = MAX_VOLUME_MILLIBEL * sin_amp / 2.0 + (MAX_VOLUME_MILLIBEL / 2.0);

    api.set_volume_millibel(playback_device, VolumeMillibel::new(volume_millibel as i32))
        .expect("Failed to set volume")
}

/// Generates a chunk of S16_LE formatted audio bytes, synthesized as a sine wave.
fn generate_chunk(byte_rate: f64, offset_bytes: usize, chunk_size: usize) -> Vec<u8> {
    // Sample format: "PCM_FORMAT_S16_LE"
    const AMPLITUDE: f64 = 10_000.0;
    const FREQUENCY: f64 = 1000.0;

    let mut chunk_in_s16_le = Vec::new();
    for i in 0..(chunk_size / 2) {
        let offset_time = Duration::from_secs_f64((offset_bytes + i) as f64 / byte_rate);
        let value = AMPLITUDE * f64::sin(2.0 * PI * offset_time.as_secs_f64() * FREQUENCY);
        chunk_in_s16_le.push(value as i16)
    }

    // SAFETY: This is safe because we know the offset and alignment of all of the samples that
    // we generated above.
    unsafe { chunk_in_s16_le.align_to::<u8>().1.to_vec() }
}

fn await_playback_completion<
    PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
    FlushCompletionToken: Debug + Send + Sync + 'static,
    PlatformPlaybackMetadata: PlaybackMetadata + Debug + Send + Sync + 'static,
>(
    api: &dyn AudioApi<PlatformAudioDevice, FlushCompletionToken, PlatformPlaybackMetadata>,
    playback_device: &AudioDevice<PlatformAudioDevice>,
) -> Result<(), Error> {
    // TODO(http://b/331156169): Flushing data / Completion is currently WIP, hence this function
    // will change.
    // Since device is configured with 48 Khz, and max buffer 6144 frames, 128 ms should be the
    // theoretical maximum to flush remaining data.
    let mut completion_token =
        api.flush_remaining_bytes(playback_device, Duration::from_millis(128))?;
    loop {
        if api.has_flush_completed(playback_device, &mut completion_token)? {
            break;
        }
        thread::sleep(Duration::from_millis(1));
    }
    Ok(())
}
