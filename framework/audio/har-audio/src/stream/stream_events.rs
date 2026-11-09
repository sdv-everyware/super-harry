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

use log::warn;

use crate::stream::PlaybackState;

/// Events that can occur during the lifecycle of an audio stream.
#[derive(Debug, Clone, PartialEq)]
pub enum AudioStreamEvent {
    /// The Stream started playing.
    Started,
    /// The Stream was restarted (e.g. playing on repeat).
    Restarted,
    /// The Stream was paused.
    Paused,
    /// The Stream was resumed from a paused state
    Resumed,

    // Final Events:
    /// The Stream finished successfully.
    FinishedSuccessfully,
    /// The Stream was cancelled, deprioritized or via stop call.
    Cancelled,
    /// The Stream was stopped with fadeout
    StopWithFadeout,
    /// The Stream encountered an Error and will not continue playing
    Error,
}

/// Returns event to send for transition between two states, or Empty if no event should be sent.
pub fn event_for_state_transition(
    from: &PlaybackState,
    to: &PlaybackState,
) -> Option<AudioStreamEvent> {
    match to {
        // Scheduled is just initial state, should never transition to.
        PlaybackState::Scheduled { scheduled_at: _ } => None,
        PlaybackState::ReScheduled { rescheduled_at: _ } => Some(AudioStreamEvent::Restarted),
        PlaybackState::Playing => match from {
            PlaybackState::Paused { paused_at: _, timeout: _ } => Some(AudioStreamEvent::Resumed),
            PlaybackState::ReScheduled { rescheduled_at: _ } => None,
            PlaybackState::FadeOut { .. } => None,
            PlaybackState::Scheduled { scheduled_at: _ } => Some(AudioStreamEvent::Started),
            _ => {
                warn!("Unexpected stream transition from {:?} to {:?} occurred", from, to);
                None
            }
        },
        PlaybackState::Paused { paused_at: _, timeout: _ } => Some(AudioStreamEvent::Paused),
        PlaybackState::FadeOut { .. } => None,
        PlaybackState::Finished { final_event } => Some(final_event.clone()),
    }
}
