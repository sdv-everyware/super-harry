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

use log::info;
use std::sync::{
    mpsc::{self, Receiver, Sender},
    Arc,
};
use std::time::{Duration, Instant};

use har_platform_api::audio::v2::Spatialization;
use har_platform_api::audio::v2::VolumeMillibel;
use har_platform_api::error::Error;

use crate::playback::playback_queue::AudioPlaybackQueue;
use crate::playback::playback_runner::AudioRunnerControl;
use crate::stream::stream_behaviors::StreamEffects;
use crate::stream::stream_events::AudioStreamEvent;
use crate::stream::AudioStreamId;
use crate::stream::AudioStreamMetadata;
use crate::stream::PlaybackState;

/// The stream controller provides an interface to control a stream after it was scheduled to be played.
pub struct AudioStreamController {
    playback_queue: Arc<AudioPlaybackQueue>,
    thread_wakeup: AudioRunnerControl,
    stream_id: AudioStreamId,
    event_receiver: Receiver<AudioStreamEvent>,
    event_sender: Sender<AudioStreamEvent>,
}

/// Control-behaviors which are used when stopping a stream playback.
#[derive(Debug)]
pub enum StopBehavior {
    /// Stops the stream immediately.
    StopImmediately,
    /// Stops the stream with a fadeout.
    StopWithFadeout,
}

impl AudioStreamController {
    /// Creates a new stream controller.
    pub fn new(
        thread_wakeup: AudioRunnerControl,
        playback_queue: Arc<AudioPlaybackQueue>,
        stream_id: AudioStreamId,
    ) -> Result<Self, Error> {
        let (sender, receiver) = mpsc::channel::<AudioStreamEvent>();
        playback_queue.modify_stream(stream_id.clone(), |stream| {
            stream.attach_event_channel(sender.clone())
        })?;
        Ok(AudioStreamController {
            thread_wakeup,
            playback_queue,
            stream_id,
            event_receiver: receiver,
            event_sender: sender,
        })
    }

    /// Stops the stream.
    /// If behavior is specified as StopWithFadeout, the default configured fade-out is used to
    /// linearly fade out the stream.
    pub fn stop(&self, behavior: StopBehavior) -> Result<(), Error> {
        match behavior {
            StopBehavior::StopImmediately => {
                self.playback_queue.modify_stream(self.stream_id.clone(), |stream| {
                    stream.set_state(PlaybackState::Finished {
                        final_event: AudioStreamEvent::Cancelled,
                    })
                })
            }
            StopBehavior::StopWithFadeout => {
                self.playback_queue.modify_stream(self.stream_id.clone(), |stream| {
                    stream.set_state(PlaybackState::FadeOut {
                        started_at: Instant::now(),
                        transition_to: Box::new(PlaybackState::Finished {
                            final_event: AudioStreamEvent::Cancelled,
                        }),
                    })
                })
            }
        }
    }

    /// Returns a clone of the event sender for the stream controller.
    pub fn clone_sender(&self) -> Sender<AudioStreamEvent> {
        self.event_sender.clone()
    }

    /// Stops a repeating stream, allowing the current repetition to finish.
    pub fn stop_repeating(&self) -> Result<(), Error> {
        self.playback_queue
            .modify_stream(self.stream_id.clone(), |stream| stream.set_repeat_behavior(None))
    }

    /// Pauses the stream, if the specified duration expires the stream is cancelled.
    /// Timeout is required to make sure there are no paused streams left indefinitely.
    pub fn pause(&self, timeout: Duration) -> Result<(), Error> {
        self.playback_queue.modify_stream(self.stream_id.clone(), |stream| {
            stream.set_state(PlaybackState::Paused { paused_at: Instant::now(), timeout })
        })
    }

    /// Resumes a paused stream.
    pub fn resume(&self) -> Result<(), Error> {
        self.playback_queue.modify_stream(self.stream_id.clone(), |stream| {
            stream.set_state(PlaybackState::Playing)
        })?;
        self.thread_wakeup.wakeup()?;
        Ok(())
    }

    /// Updates the spatialization of the stream.
    pub fn override_spatialization(&self, spatialization: Spatialization) -> Result<(), Error> {
        self.playback_queue.modify_stream(self.stream_id.clone(), |stream| {
            stream.set_spatialization_override(spatialization)
        })
    }

    /// Updates the volume of the stream.
    pub fn override_volume(&self, volume: VolumeMillibel) -> Result<(), Error> {
        self.playback_queue
            .modify_stream(self.stream_id.clone(), |stream| stream.set_volume_override(volume))
    }

    /// Gets the current state/metadata of a stream (e.g. progress).
    pub fn metadata(&self) -> Result<AudioStreamMetadata, Error> {
        let metadata = self.playback_queue.get_stream_metadata(&self.stream_id)?;
        metadata.ok_or(Error::from("Error reading stream metadata"))
    }

    /// Block until the chime has finished playing
    pub fn await_completion(&self, timeout: Duration) -> Result<AudioStreamEvent, Error> {
        info!("await_completion called for stream {:?}", self.stream_id);
        let start_time = Instant::now();

        loop {
            let Some(time_remaining) = timeout.checked_sub(start_time.elapsed()) else {
                return Err(Error::from("Timed out waiting for completion"));
            };
            let event = self.event_receiver.recv_timeout(time_remaining)?;
            match event {
                AudioStreamEvent::Cancelled => return Ok(event),
                AudioStreamEvent::Error => return Ok(event),
                AudioStreamEvent::FinishedSuccessfully => return Ok(event),
                AudioStreamEvent::StopWithFadeout => {
                    info!("Request received for stop with fadeout");
                    self.stop(StopBehavior::StopWithFadeout)?;
                    return Ok(AudioStreamEvent::Cancelled);
                }

                _ => {} // Non final event
            }
        }
    }

    /// Updates what effects are currently applied to the stream.
    ///
    /// Note: Effects will apply to the next chunk played, which may cause side effects. E.g., if
    /// crop-duration is reduced during playback past the new crop-point, the stream will still
    /// produce one (zero-byte-only) chunk as the chunk will still be requested by the framework.
    pub fn update_effects(&self, update_fn: impl Fn(&mut StreamEffects)) -> Result<(), Error> {
        self.playback_queue
            .modify_stream(self.stream_id.clone(), |stream| stream.update_effects(&update_fn))
    }
}
