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
use har_platform_api::audio::v2::AudioApi;
use har_platform_api::audio::v2::AudioDevice;
use har_platform_api::audio::v2::Spatialization;
use har_platform_api::audio::v2::VolumeMillibel;
use har_platform_api::error::Error;
use log::error;
use log::info;
use log::warn;
use std::cmp;
use std::collections::BTreeMap;
use std::fmt::Debug;
use std::sync::mpsc;
use std::sync::mpsc::Receiver;
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::sync::Mutex;
use std::thread;
use std::thread::JoinHandle;
use std::time::Duration;
use std::time::Instant;

use crate::assets::AssetControlKeyFrame;
use crate::health::PlaybackRunnerHealth;
use crate::playback::RunnerConfig;
use crate::utils::cancellation_token::CancellationToken;

#[derive(Debug, Clone, Default)]
pub struct DelegatedKeyFrames {
    pub volume_override: Option<VolumeMillibel>,
    pub spatialization_override: Option<Spatialization>,
    pub key_frames: BTreeMap<Instant, AssetControlKeyFrame>,
}
impl DelegatedKeyFrames {
    pub fn overrides(&mut self, delegated_key_frames: &DelegatedKeyFrames) {
        self.volume_override = delegated_key_frames.volume_override;
        self.spatialization_override = delegated_key_frames.spatialization_override;
    }
}

pub struct ControlKeyframesThread {
    thread_handle: Option<JoinHandle<()>>,
    key_frames_sender: Sender<DelegatedKeyFrames>,
    cancellation_token: CancellationToken,
    previous_applied_control_key_frames: Arc<Mutex<DelegatedKeyFrames>>,
}

impl ControlKeyframesThread {
    /// Creates a new ControlKeyframesThread and starts its internal thread.
    pub fn start<
        PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
        FlushCompletionToken: Debug + 'static,
        PlatformPlaybackMetadata: PlaybackMetadata + Debug + 'static,
    >(
        api: Arc<dyn AudioApi<PlatformAudioDevice, FlushCompletionToken, PlatformPlaybackMetadata>>,
        audio_device: Arc<AudioDevice<PlatformAudioDevice>>,
        config: RunnerConfig,
        thread_health: Arc<PlaybackRunnerHealth>,
        cancellation_token: CancellationToken,
    ) -> Self {
        let (key_frames_sender, key_frames_receiver) = mpsc::channel();
        let delegated_control_key_frames: DelegatedKeyFrames = DelegatedKeyFrames::default();
        let previous_applied_control_key_frames =
            Arc::new(Mutex::new(delegated_control_key_frames));
        let shared_previous_applied_control_key_frames =
            previous_applied_control_key_frames.clone();
        let cancellation_token_ref = cancellation_token.clone();
        let thread_handle = Some(thread::spawn(move || {
            ControlKeyframesThread::digest_key_frames(
                api,
                audio_device,
                config,
                thread_health,
                cancellation_token_ref,
                key_frames_receiver,
                shared_previous_applied_control_key_frames,
            )
        }));
        ControlKeyframesThread {
            thread_handle,
            key_frames_sender,
            cancellation_token,
            previous_applied_control_key_frames,
        }
    }

    /// Replaces the currently delegated key frames only if the volume or spatialization overrides
    /// have changed.
    /// This method checks if the `volume_override` or `spatialization_override` in the provided
    /// `key_frames` differ from the last applied overrides. If they have changed, it sends the
    /// new `key_frames` to the control thread. Otherwise, it does nothing.
    pub fn replace_key_frames_if_controls_changed(
        &self,
        key_frames: DelegatedKeyFrames,
    ) -> Result<(), Error> {
        let previous_key_frames_locked = self.previous_applied_control_key_frames.lock().unwrap();
        if let (
            Some(current_spatialization),
            Some(spatialization),
            Some(current_volume),
            Some(volume),
        ) = (
            previous_key_frames_locked.spatialization_override,
            key_frames.spatialization_override,
            previous_key_frames_locked.volume_override,
            key_frames.volume_override,
        ) {
            if current_spatialization == spatialization && current_volume == volume {
                // As overridden values are taken in prior, do not trig update event if no change
                return Ok(());
            }
            info!(
                "replacing key with volume({:?}) and spatialization({:?}) changed",
                volume, spatialization
            );
        }
        self.key_frames_sender.send(key_frames)?;
        Ok(())
    }

    pub fn replace_key_frames(&self, key_frames: DelegatedKeyFrames) -> Result<(), Error> {
        self.key_frames_sender.send(key_frames)?;
        Ok(())
    }

    fn digest_key_frames<
        PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
        FlushCompletionToken: Debug + 'static,
        PlatformPlaybackMetadata: PlaybackMetadata + Debug + 'static,
    >(
        api: Arc<dyn AudioApi<PlatformAudioDevice, FlushCompletionToken, PlatformPlaybackMetadata>>,
        audio_device: Arc<AudioDevice<PlatformAudioDevice>>,
        config: RunnerConfig,
        thread_health: Arc<PlaybackRunnerHealth>,
        cancellation_token: CancellationToken,
        receiver: Receiver<DelegatedKeyFrames>,
        shared_previous_applied_control_key_frames: Arc<Mutex<DelegatedKeyFrames>>,
    ) {
        info!(
            "Audio playback mode \"Blocking\". Starting mixer control thread for device {:?}.",
            audio_device.id
        );
        let mut delegated_key_frames: DelegatedKeyFrames = DelegatedKeyFrames::default();
        loop {
            thread_health.register_subthread_loop_iteration();
            if cancellation_token.is_cancelled() {
                break;
            }

            let now = Instant::now();

            // We could also skip if controls are overridden and no changes are detected.
            if let Err(err) = update_controls(&api, &audio_device, &now, &mut delegated_key_frames)
            {
                error!("Error updating audio controls {:?}", err);
            };

            let time_until_next_keyframe =
                delegated_key_frames.key_frames.first_key_value().map(|(key_frame_time, _)| {
                    key_frame_time.checked_duration_since(now).unwrap_or(Duration::ZERO)
                });
            let time_until_wakeup = time_until_next_keyframe
                .map(|time| cmp::min(time, config.thread_max_yield_period))
                .unwrap_or(config.thread_max_yield_period);

            // Sleeps until next action should be taken or there is new delegated key frames.
            if let Ok(new_key_frames) = receiver.recv_timeout(time_until_wakeup) {
                delegated_key_frames = new_key_frames;

                let mut updated_key_frames =
                    shared_previous_applied_control_key_frames.lock().unwrap();
                updated_key_frames.overrides(&delegated_key_frames);
            }
        }
        warn!("Mixer control thread terminated for device {:?}.", audio_device.id);
    }
}

impl Drop for ControlKeyframesThread {
    fn drop(&mut self) {
        // Note that this will cancel the parent playback_runner as well.
        self.cancellation_token.cancel();
        if let Err(err) = self.replace_key_frames(DelegatedKeyFrames::default()) {
            error!("Error waking up ControlKeyframesThread for termination {:?}", err);
        }
        if let Some(thread_handle) = self.thread_handle.take() {
            if let Err(err) = thread_handle.join() {
                error!("Error waiting for ControlKeyframesThread termination {:?}", err);
            }
        }
    }
}

fn update_controls<
    PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
    FlushCompletionToken: Debug + 'static,
    PlatformPlaybackMetadata: PlaybackMetadata + Debug + 'static,
>(
    api: &Arc<dyn AudioApi<PlatformAudioDevice, FlushCompletionToken, PlatformPlaybackMetadata>>,
    audio_device: &Arc<AudioDevice<PlatformAudioDevice>>,
    now: &Instant,
    delegated_key_frames: &mut DelegatedKeyFrames,
) -> Result<(), Error> {
    let (new_volume, new_spatialization) = digest_frames_until(delegated_key_frames, now);

    if let Some(spatialization) = delegated_key_frames.spatialization_override {
        api.set_spatialization(audio_device, spatialization)?;
    } else if let Some(spatialization) = new_spatialization {
        api.set_spatialization(audio_device, spatialization)?;
    }

    if let Some(volume) = delegated_key_frames.volume_override {
        api.set_volume_millibel(audio_device, volume)?;
    } else if let Some(volume) = new_volume {
        api.set_volume_millibel(audio_device, volume)?;
    }
    Ok(())
}

fn digest_frames_until(
    delegated_key_frames: &mut DelegatedKeyFrames,
    now: &Instant,
) -> (Option<VolumeMillibel>, Option<Spatialization>) {
    let mut new_volume = None;
    let mut new_spatialization = None;
    loop {
        let Some((key_frame_time, _)) = delegated_key_frames.key_frames.first_key_value() else {
            // No key frames pending.
            break;
        };
        if key_frame_time > now {
            // Next key frame is in the future.
            break;
        }
        let Some((_, key_frame)) = delegated_key_frames.key_frames.pop_first() else {
            error!("Internal error happened parsing key frames");
            break;
        };
        if let Some(volume) = key_frame.volume {
            new_volume = Some(volume);
        }
        if let Some(spatialization) = key_frame.spatialization {
            new_spatialization = Some(spatialization)
        }
    }
    (new_volume, new_spatialization)
}
