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
use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;
use std::time::Instant;
use uuid::Uuid;

use har_platform_api::audio::v2::AudioDeviceId;
use har_platform_api::audio::v2::Spatialization;
use har_platform_api::audio::v2::VolumeMillibel;
use har_platform_api::error::Error;

use crate::assets::AssetControlKeyFrame;
use crate::assets::AssetDataChunk;
use crate::assets::AssetDataFormat;
use crate::assets::AudioAsset;
use crate::assets::AudioAssetId;
use crate::pcm_data::linear_fade::LinearFadeAmplificationProvider;
use crate::pcm_data::linear_fade::LinearFadeKeyFrame;
use crate::stream::stream_behaviors::AudioStreamBehaviors;
use crate::stream::stream_behaviors::StreamEffects;
use crate::stream::stream_behaviors::StreamRepeatBehavior;
use crate::stream::stream_builder::AudioStreamBuilder;
use crate::stream::stream_events::event_for_state_transition;
use crate::stream::stream_events::AudioStreamEvent;
use crate::stream_behaviors::OverrunBehavior;
use crate::stream_behaviors::Urgency;

/// Metadata about the audio stream.
#[derive(Debug, PartialEq)]
pub struct AudioStreamMetadata {
    /// Unique identifier of the stream.
    pub id: AudioStreamId,
    /// [0.0, 1.0] indication of how much of the stream was played.
    pub stream_progress: f64,
    /// The number of times the stream has played (if repeated).
    pub repetitions_played: u32,
    /// The current state of the stream.
    pub state: PlaybackState,
}

/// Represents the state of the audio stream.
#[derive(Debug, Clone, PartialEq)]
pub enum PlaybackState {
    /// Stream is scheduled to be played
    Scheduled { scheduled_at: Instant },
    /// Stream was already played, but has been scheduled to play again.
    ReScheduled { rescheduled_at: Instant },
    /// Stream is pending playback(if higher priority stream is playing) or currently playing.
    Playing,
    /// Stream is paused.
    Paused { paused_at: Instant, timeout: Duration },
    /// Stream is fading out, and will transition to set "transition_to" state after fade-out.
    FadeOut { started_at: Instant, transition_to: Box<PlaybackState> },
    /// Stream finished playing and is ready to be cleaned up.
    Finished { final_event: AudioStreamEvent },
}

impl PlaybackState {
    fn is_fade_out(&self) -> bool {
        matches!(self, PlaybackState::FadeOut { .. })
    }
}

#[derive(Debug, Eq, PartialEq, Clone, Hash)]
pub struct AudioStreamId {
    pub device_id: AudioDeviceId,
    pub asset_id: AudioAssetId,
    unique_id: String,
}

/// Represents a single audio stream that can be played.
#[derive(Debug, Clone)]
pub struct AudioStream {
    id: AudioStreamId,
    asset: Arc<dyn AudioAsset>,
    behaviors: AudioStreamBehaviors,
    remaining_control_frames: BTreeSet<AssetControlKeyFrame>,
    created_at: Instant,
    playback_index: usize,
    state: PlaybackState,
    event_channels: Vec<mpsc::Sender<AudioStreamEvent>>,
    played_times: u32,
}

impl Eq for AudioStream {}

impl PartialEq for AudioStream {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Ord for AudioStream {
    // Playback in order of highest priority, and if equal priority, more recent should play first.
    // If either stream is in State FadeOut, this is prioritized the highest.
    fn cmp(&self, other: &Self) -> Ordering {
        match (self.playback_state().is_fade_out(), other.playback_state().is_fade_out()) {
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            _ => (self.behaviors.priority.cmp(&other.behaviors.priority))
                .then_with(|| self.created_at.cmp(&other.created_at)),
        }
    }
}

impl PartialOrd for AudioStream {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl AudioStream {
    /// Constructs a new stream from the given builder.
    pub fn from_builder(builder: AudioStreamBuilder) -> Result<Self, Error> {
        Ok(AudioStream {
            id: AudioStreamId {
                device_id: builder.device_id.clone(),
                asset_id: builder.asset.id(),
                unique_id: Uuid::new_v4().to_string(),
            },
            asset: Arc::clone(&builder.asset),
            behaviors: builder.stream_behaviors,
            remaining_control_frames: builder.asset.control_key_frames()?,
            created_at: Instant::now(),
            playback_index: 0,
            state: PlaybackState::Scheduled { scheduled_at: Instant::now() },
            event_channels: builder.event_sender.map(|sender| vec![sender]).unwrap_or_default(),
            played_times: 0,
        })
    }

    /// Returns the id of the stream.
    pub fn id(&self) -> AudioStreamId {
        self.id.clone()
    }

    /// Gets the next bytes to play from the Asset starting at current playback_index.
    pub fn get_chunk(&self, num_bytes: usize) -> Result<AssetDataChunk, Error> {
        let mut chunk = self.asset.asset_data_chunk(self.playback_index, num_bytes)?;
        let Some(data_format) = self.asset.data_format() else {
            // Stream effects can not be used unless asset provides data format information.
            if self.behaviors.effects.has_effect() {
                warn!("Tried to apply stream effect to asset which does not provide data format info. Effects will be ignored");
            }
            return Ok(chunk);
        };

        if let Some(fade_in) = self.behaviors.effects.fade_in {
            chunk = self.transform_chunk_with_fade_in(&data_format, chunk, fade_in)?;
        }
        if let Some(fade_out) = self.behaviors.effects.fade_out {
            chunk = self.transform_chunk_with_fade_out(&data_format, chunk, fade_out)?;
        }

        if let Some(crop_duration) = self.behaviors.effects.crop_duration {
            chunk = self.transform_chunk_with_crop_duration(&data_format, chunk, crop_duration)?;
        }
        Ok(chunk)
    }

    /// Transforms chunk, applying fade-in effect to the start of stream.
    fn transform_chunk_with_fade_in(
        &self,
        data_format: &AssetDataFormat,
        mut chunk: AssetDataChunk,
        fade_in: Duration,
    ) -> Result<AssetDataChunk, Error> {
        // Return immediately if chunk is not in fade-in period.
        if chunk.start_of_chunk > fade_in {
            return Ok(chunk);
        }

        // Calculates fade in start and end in secs relative to chunk start (may be negative).
        let fade_in_start_secs = -chunk.start_of_chunk.as_secs_f64();
        let fade_in_end_secs = fade_in.as_secs_f64() - chunk.start_of_chunk.as_secs_f64();

        chunk.bytes = data_format.pcm_format.amplify(
            &chunk.bytes,
            &LinearFadeAmplificationProvider::new(vec![
                LinearFadeKeyFrame {
                    byte_offset: (fade_in_start_secs * data_format.playback_rate_bytes) as i32,
                    amp: 0.0,
                },
                LinearFadeKeyFrame {
                    byte_offset: (fade_in_end_secs * data_format.playback_rate_bytes) as i32,
                    amp: 1.0,
                },
            ])?,
        )?;

        Ok(chunk)
    }

    /// Transforms chunk, applying fade out effect to the end of the stream.
    fn transform_chunk_with_fade_out(
        &self,
        data_format: &AssetDataFormat,
        mut chunk: AssetDataChunk,
        fade_out: Duration,
    ) -> Result<AssetDataChunk, Error> {
        let stream_length = self.stream_length()?;
        // Calculates fade out start and end in secs relative to chunk start (may be negative).
        let fade_out_end_secs = stream_length.as_secs_f64() - chunk.start_of_chunk.as_secs_f64();
        let fade_out_start_secs = fade_out_end_secs - fade_out.as_secs_f64();

        chunk.bytes = data_format.pcm_format.amplify(
            &chunk.bytes,
            &LinearFadeAmplificationProvider::new(vec![
                LinearFadeKeyFrame {
                    byte_offset: (fade_out_start_secs * data_format.playback_rate_bytes) as i32,
                    amp: 1.0,
                },
                LinearFadeKeyFrame {
                    byte_offset: (fade_out_end_secs * data_format.playback_rate_bytes) as i32,
                    amp: 0.0,
                },
            ])?,
        )?;

        Ok(chunk)
    }

    /// Transforms chunk, applying crop duration, not playing any data after the specified crop.
    fn transform_chunk_with_crop_duration(
        &self,
        data_format: &AssetDataFormat,
        mut chunk: AssetDataChunk,
        crop_duration: Duration,
    ) -> Result<AssetDataChunk, Error> {
        let crop_duration_bytes =
            (crop_duration.as_secs_f64() * data_format.playback_rate_bytes) as i32;
        let crop_bytes_relative_to_chunk = crop_duration_bytes - chunk.start_index as i32;

        if crop_bytes_relative_to_chunk > chunk.bytes.len() as i32 {
            // Crop starts after this chunk.
            return Ok(chunk);
        }
        for i in (crop_bytes_relative_to_chunk as usize)..chunk.bytes.len() {
            chunk.bytes[i] = 0;
        }
        chunk.is_final_chunk = true;
        Ok(chunk)
    }

    /// Returns the length of the stream.
    fn stream_length(&self) -> Result<Duration, Error> {
        if let Some(crop) = self.behaviors.effects.crop_duration {
            return Ok(crop);
        }
        self.asset.asset_length()
    }

    /// Gets playback Mode details, this will be used to handle special states of playback
    /// e.g. when a chime gets is interrupted and put in "fade-out" mode.
    pub fn playback_state(&self) -> &PlaybackState {
        &self.state
    }

    /// Time of which the stream was created.
    pub fn created_at(&self) -> &Instant {
        &self.created_at
    }

    /// Spatialization Override
    pub fn spatialization_override(&self) -> &Option<Spatialization> {
        &self.behaviors.override_spatialization
    }

    /// Returns the volume override of the stream.
    pub fn volume_override(&self) -> &Option<VolumeMillibel> {
        &self.behaviors.override_volume
    }

    /// Returns the overrun behavior of the stream.
    pub fn overrun_behavior(&self) -> &OverrunBehavior {
        &self.behaviors.overrun_behavior
    }

    /// Returns the urgency of the stream.
    pub fn urgency(&self) -> &Urgency {
        &self.behaviors.urgency
    }

    /// Returns the metadata of the stream.
    pub fn metadata(&self) -> Result<AudioStreamMetadata, Error> {
        Ok(AudioStreamMetadata {
            id: self.id(),
            repetitions_played: self.played_times,
            stream_progress: self.playback_index as f64 / self.asset.asset_length_bytes()? as f64,
            state: self.playback_state().clone(),
        })
    }

    /// Returns the remaining control frames that have not been processed yet.
    pub fn remaining_control_frames(&self) -> &BTreeSet<AssetControlKeyFrame> {
        &self.remaining_control_frames
    }

    /// Sets a new state of the chime, emitting events associated with the state transitions.
    pub fn set_state(&mut self, new_state: PlaybackState) -> Result<(), Error> {
        if let Some(event) = event_for_state_transition(&self.state, &new_state) {
            for sender in &self.event_channels {
                // If a channel is disconnected, we just ignore it, as it means the
                // consumer is not interested in further events.
                let _ = sender.send(event.clone());
            }
        }
        self.state = new_state;
        Ok(())
    }

    /// Handle the case when stream playback finishes, e.g. repeat the stream or mark it as finished.
    pub fn handle_stream_playback_finished(&mut self) -> Result<AudioStreamEvent, Error> {
        self.played_times += 1;
        match self.behaviors.repeat_behavior {
            Some(StreamRepeatBehavior::Forever) => {
                self.reschedule()?;
                return Ok(AudioStreamEvent::Restarted);
            }
            Some(StreamRepeatBehavior::Duration(repeat_duration)) => {
                if *self.created_at() + repeat_duration > Instant::now() {
                    self.reschedule()?;
                    return Ok(AudioStreamEvent::Restarted);
                }
            }
            Some(StreamRepeatBehavior::PlayNTimes(n_times)) => {
                if n_times > self.played_times {
                    self.reschedule()?;
                    return Ok(AudioStreamEvent::Restarted);
                }
            }
            _ => {}
        };
        self.set_state(PlaybackState::Finished {
            final_event: AudioStreamEvent::FinishedSuccessfully,
        })?;
        Ok(AudioStreamEvent::FinishedSuccessfully)
    }

    /// Schedule the stream to play again.
    fn reschedule(&mut self) -> Result<(), Error> {
        self.playback_index = 0;
        self.remaining_control_frames = self.asset.control_key_frames()?;
        self.set_state(PlaybackState::ReScheduled { rescheduled_at: Instant::now() })
    }

    /// Changes the repeat behavior of the stream.
    pub fn set_repeat_behavior(
        &mut self,
        repeat_behavior: Option<StreamRepeatBehavior>,
    ) -> Result<(), Error> {
        self.behaviors.repeat_behavior = repeat_behavior;
        Ok(())
    }

    /// Updates the spatialization. Overriding any asset key frames.
    pub fn set_spatialization_override(
        &mut self,
        spatialization: Spatialization,
    ) -> Result<(), Error> {
        self.behaviors.override_spatialization = Some(spatialization);
        Ok(())
    }

    /// Updates the volume. Overriding any asset key frames.
    pub fn set_volume_override(&mut self, volume: VolumeMillibel) -> Result<(), Error> {
        self.behaviors.override_volume = Some(volume);
        Ok(())
    }

    /// Sets the current effects applied on the stream.
    /// Note: Effects will apply to the next chunk played, which may cause side effects. E.g. if
    /// crop-duration is reduced during playback past the new crop-point, the stream will still
    /// produce one (zero-byte-only) chunk as the chunk will still be requested by the framework.
    pub fn update_effects(&mut self, update_fn: &impl Fn(&mut StreamEffects)) -> Result<(), Error> {
        update_fn(&mut self.behaviors.effects);
        Ok(())
    }

    /// Progresses the playback by the given number of bytes.
    pub fn increment_playback_iter(&mut self, num_bytes: usize) -> Result<(), Error> {
        self.playback_index += num_bytes;
        Ok(())
    }

    /// Attaches a new event channel to the stream.
    pub fn attach_event_channel(
        &mut self,
        event_sender: mpsc::Sender<AudioStreamEvent>,
    ) -> Result<(), Error> {
        if let PlaybackState::Finished { final_event } = &self.state {
            event_sender.send(final_event.clone())?
        };
        self.event_channels.push(event_sender);
        Ok(())
    }

    /// Digests and returns control frames up to the given playback duration.
    pub fn digest_control_frames_until(
        &mut self,
        playback_duration: Duration,
    ) -> Result<Vec<AssetControlKeyFrame>, Error> {
        let mut digested_frames = Vec::new();
        loop {
            let Some(first_frame) = self.remaining_control_frames.first() else {
                break;
            };
            if first_frame.time_offset > playback_duration {
                break;
            }
            digested_frames.push(
                self.remaining_control_frames
                    .pop_first()
                    .ok_or(Error::from("Internal error digesting control frames for stream"))?,
            );
        }
        Ok(digested_frames)
    }

    /// Whether the current stream is in a state where it can be played or not.
    pub fn is_playable(&self) -> bool {
        !matches!(
            self.state,
            PlaybackState::Finished { final_event: _ }
                | PlaybackState::Paused { paused_at: _, timeout: _ }
        )
    }

    /// Returns the expected duration of the stream, if configured.
    pub fn expected_duration(&self) -> Result<Option<Duration>, Error> {
        if self.behaviors.effects.crop_duration.is_some() {
            // Cropped assets do not estimate duration as it might have changed during playback.
            return Ok(None);
        }
        match self.behaviors.repeat_behavior {
            Some(StreamRepeatBehavior::Duration(configured_duration)) => {
                Ok(Some(configured_duration))
            }
            _ => Ok(Some(self.asset.asset_length()? * self.metadata()?.repetitions_played)),
        }
    }
}

#[cfg(test)]
mod stream_tests {
    use std::sync::mpsc;
    use std::time::Duration;

    use har_platform_api::audio::v2::AudioDeviceId;

    use crate::assets::AssetDataChunk;
    use crate::assets::AudioAsset;
    use crate::assets::AudioAssetId;
    use crate::stream::stream_builder::AudioStreamBuilder;

    use super::*;
    use crate::assets::AssetDataFormat;
    use crate::testing::fake_audio_asset::FakeAudioAsset;
    use har_platform_api::audio::v2::PcmFormat;

    struct FakeAsset {
        key_frames: BTreeSet<AssetControlKeyFrame>,
    }
    impl FakeAsset {
        fn new() -> Arc<Self> {
            Arc::new(FakeAsset { key_frames: BTreeSet::new() })
        }
        fn with_key_frames(frames: Vec<AssetControlKeyFrame>) -> Arc<dyn AudioAsset> {
            Arc::new(FakeAsset { key_frames: BTreeSet::from_iter(frames) })
        }
    }
    impl AudioAsset for FakeAsset {
        fn id(&self) -> AudioAssetId {
            AudioAssetId::new("audio-asset-id")
        }
        fn asset_data_chunk(
            &self,
            bytes_offset: usize,
            num_bytes: usize,
        ) -> Result<AssetDataChunk, Error> {
            Ok(AssetDataChunk {
                bytes: vec![0; num_bytes],
                start_index: bytes_offset,
                is_final_chunk: false,
                start_of_chunk: Duration::from_millis(bytes_offset as u64),
            })
        }

        fn asset_length(&self) -> Result<Duration, Error> {
            Ok(Duration::from_secs(1))
        }

        fn asset_length_bytes(&self) -> Result<usize, Error> {
            Ok(1000)
        }

        fn control_key_frames(&self) -> Result<BTreeSet<AssetControlKeyFrame>, Error> {
            Ok(self.key_frames.clone())
        }
    }

    mod stream_order {
        use har_platform_api::audio::v2::AudioDeviceId;

        use crate::stream::stream_builder::AudioStreamBuilder;

        use super::*;

        #[test]
        fn ordered_by_priority() {
            let low_prio_stream =
                AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), FakeAsset::new())
                    .set_priority(5)
                    .build()
                    .expect("Error building stream");
            let high_prio_stream =
                AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), FakeAsset::new())
                    .set_priority(15)
                    .build()
                    .expect("Error building stream");

            assert!(high_prio_stream > low_prio_stream);
        }

        #[test]
        fn ordered_by_more_recent_if_equal_priority() {
            let low_prio_stream =
                AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), FakeAsset::new())
                    .set_priority(5)
                    .build()
                    .expect("Error building stream");
            let high_prio_stream =
                AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), FakeAsset::new())
                    .set_priority(5)
                    .build()
                    .expect("Error building stream");

            assert!(high_prio_stream > low_prio_stream);
        }

        #[test]
        fn fade_out_state_is_top_priority() {
            let mut high_prio_stream =
                AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), FakeAsset::new())
                    .set_priority(5)
                    .build()
                    .expect("Error building stream");
            let low_prio_stream =
                AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), FakeAsset::new())
                    .set_priority(15)
                    .build()
                    .expect("Error building stream");

            high_prio_stream
                .set_state(PlaybackState::FadeOut {
                    started_at: Instant::now(),
                    transition_to: Box::new(PlaybackState::Playing),
                })
                .expect("Error setting state");

            assert!(high_prio_stream > low_prio_stream);
        }
    }

    #[test]
    pub fn from_builder_constructs_new_stream() {
        let (sender, _) = mpsc::channel();
        let stream = AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), FakeAsset::new())
            .set_overrun_behavior(OverrunBehavior::PauseAndResume)
            .set_urgency(Urgency::PlayImmediately)
            .set_priority(15)
            .set_repeat_behavior(StreamRepeatBehavior::PlayNTimes(10))
            .override_spatialization(Spatialization::FrontLeft)
            .override_volume(VolumeMillibel::new(3_000))
            .add_event_channel(sender)
            .build()
            .expect("Error building stream");

        assert_eq!(stream.behaviors.overrun_behavior, OverrunBehavior::PauseAndResume);
        assert_eq!(stream.behaviors.urgency, Urgency::PlayImmediately);
        assert_eq!(stream.behaviors.priority, 15);
        assert_eq!(stream.behaviors.repeat_behavior, Some(StreamRepeatBehavior::PlayNTimes(10)));
        assert_eq!(stream.behaviors.override_spatialization, Some(Spatialization::FrontLeft));
        assert_eq!(stream.behaviors.override_volume, Some(VolumeMillibel::new(3_000)));
        assert_eq!(stream.event_channels.len(), 1);
    }

    #[test]
    pub fn get_chunk_returns_next_sample_from_asset() {
        let stream = AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), FakeAsset::new())
            .build()
            .expect("Error building stream");

        let chunk = stream.get_chunk(1000).expect("Error returned when getting sample");

        assert_eq!(
            chunk,
            AssetDataChunk {
                bytes: vec![0; 1000],
                start_index: 0,
                is_final_chunk: false,
                start_of_chunk: Duration::from_millis(0),
            }
        );
    }

    #[test]
    pub fn increments_playback_progress() {
        let mut stream =
            AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), FakeAsset::new())
                .build()
                .expect("Error building stream");

        let chunk = stream.get_chunk(1000).expect("Error returned when getting sample");

        assert_eq!(
            chunk,
            AssetDataChunk {
                bytes: vec![0; 1000],
                start_index: 0,
                is_final_chunk: false,
                start_of_chunk: Duration::from_millis(0),
            }
        );

        stream.increment_playback_iter(500).unwrap();

        let chunk = stream.get_chunk(1000).expect("Error returned when getting sample");
        assert_eq!(
            chunk,
            AssetDataChunk {
                bytes: vec![0; 1000],
                start_index: 500,
                is_final_chunk: false,
                start_of_chunk: Duration::from_millis(500),
            }
        );
    }

    #[test]
    pub fn can_get_and_set_volume_override() {
        let mut stream =
            AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), FakeAsset::new())
                .build()
                .expect("Error building stream");

        assert_eq!(stream.volume_override(), &None);

        stream.set_volume_override(VolumeMillibel::new(3_000)).unwrap();

        assert_eq!(stream.volume_override(), &Some(VolumeMillibel::new(3_000)));
    }

    #[test]
    pub fn can_get_and_set_spatialization_override() {
        let mut stream =
            AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), FakeAsset::new())
                .build()
                .expect("Error building stream");

        assert_eq!(stream.spatialization_override(), &None);

        stream.set_spatialization_override(Spatialization::Left).unwrap();

        assert_eq!(stream.spatialization_override(), &Some(Spatialization::Left));
    }

    #[test]
    pub fn returns_metadata_based_on_current_playback() {
        let mut stream =
            AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), FakeAsset::new())
                .build()
                .expect("Error building stream");

        stream.set_state(PlaybackState::Playing).unwrap();
        stream.increment_playback_iter(500).unwrap();

        // Fake asset returns 1000 bytes length.
        assert_eq!(
            stream.metadata().unwrap(),
            AudioStreamMetadata {
                id: stream.id.clone(),
                repetitions_played: 0,
                stream_progress: 0.5,
                state: PlaybackState::Playing
            }
        );
    }

    #[test]
    pub fn set_state_updates_state() {
        let mut stream =
            AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), FakeAsset::new())
                .build()
                .expect("Error building stream");

        assert!(matches!(stream.playback_state(), PlaybackState::Scheduled { scheduled_at: _ }));

        stream.set_state(PlaybackState::Playing).unwrap();

        assert_eq!(stream.playback_state(), &PlaybackState::Playing);
    }

    #[test]
    pub fn set_state_triggers_events_base_on_transition() {
        let (sender, receiver) = mpsc::channel();
        let mut stream =
            AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), FakeAsset::new())
                .add_event_channel(sender)
                .build()
                .expect("Error building stream");

        stream.set_state(PlaybackState::Playing).unwrap();
        let event = receiver.recv_timeout(Duration::from_secs(1)).expect("Error waiting for event");
        assert_eq!(event, AudioStreamEvent::Started);

        stream
            .set_state(PlaybackState::Paused {
                paused_at: Instant::now(),
                timeout: Duration::from_secs(1),
            })
            .unwrap();
        let event = receiver.recv_timeout(Duration::from_secs(1)).expect("Error waiting for event");
        assert_eq!(event, AudioStreamEvent::Paused);

        stream.set_state(PlaybackState::Playing).unwrap();
        let event = receiver.recv_timeout(Duration::from_secs(1)).expect("Error waiting for event");
        assert_eq!(event, AudioStreamEvent::Resumed);

        stream.set_state(PlaybackState::Finished { final_event: AudioStreamEvent::Error }).unwrap();
        let event = receiver.recv_timeout(Duration::from_secs(1)).expect("Error waiting for event");
        assert_eq!(event, AudioStreamEvent::Error);
    }

    #[test]
    pub fn handles_playback_finished_without_repeat() {
        let mut stream =
            AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), FakeAsset::new())
                .build()
                .expect("Error building stream");

        stream.set_state(PlaybackState::Playing).unwrap();
        stream.increment_playback_iter(500).unwrap();

        assert_eq!(stream.playback_index, 500);
        assert_eq!(stream.playback_state(), &PlaybackState::Playing);

        stream.handle_stream_playback_finished().unwrap();

        assert_eq!(stream.playback_index, 500);
        assert_eq!(
            stream.playback_state(),
            &PlaybackState::Finished { final_event: AudioStreamEvent::FinishedSuccessfully }
        );
    }

    #[test]
    pub fn handles_playback_finished_with_repeat() {
        let mut stream =
            AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), FakeAsset::new())
                .set_repeat_behavior(StreamRepeatBehavior::PlayNTimes(2))
                .build()
                .expect("Error building stream");

        stream.set_state(PlaybackState::Playing).unwrap();
        stream.increment_playback_iter(500).unwrap();

        assert_eq!(stream.playback_index, 500);
        assert_eq!(stream.playback_state(), &PlaybackState::Playing);

        stream.handle_stream_playback_finished().unwrap();

        assert_eq!(stream.playback_index, 0);
        assert!(matches!(
            stream.playback_state(),
            PlaybackState::ReScheduled { rescheduled_at: _ }
        ));

        stream.set_state(PlaybackState::Playing).unwrap();
        stream.increment_playback_iter(500).unwrap();

        assert_eq!(stream.playback_index, 500);
        assert_eq!(stream.playback_state(), &PlaybackState::Playing);

        stream.handle_stream_playback_finished().unwrap();

        assert_eq!(stream.playback_index, 500);
        assert_eq!(
            stream.playback_state(),
            &PlaybackState::Finished { final_event: AudioStreamEvent::FinishedSuccessfully }
        );
    }

    #[test]
    pub fn allows_attaching_additional_event_channels() {
        let (sender1, receiver1) = mpsc::channel();
        let (sender2, receiver2) = mpsc::channel();

        let mut stream =
            AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), FakeAsset::new())
                .add_event_channel(sender1)
                .build()
                .expect("Error building stream");

        stream.set_state(PlaybackState::Playing).unwrap();
        let event =
            receiver1.recv_timeout(Duration::from_secs(1)).expect("Error waiting for event");
        assert_eq!(event, AudioStreamEvent::Started);

        stream.attach_event_channel(sender2).unwrap();

        stream
            .set_state(PlaybackState::Finished {
                final_event: AudioStreamEvent::FinishedSuccessfully,
            })
            .unwrap();

        let event =
            receiver1.recv_timeout(Duration::from_secs(1)).expect("Error waiting for event");
        assert_eq!(event, AudioStreamEvent::FinishedSuccessfully);

        let event =
            receiver2.recv_timeout(Duration::from_secs(1)).expect("Error waiting for event");
        assert_eq!(event, AudioStreamEvent::FinishedSuccessfully);
    }

    #[test]
    pub fn re_sends_final_event_if_attaching_channel_to_finished_stream() {
        let mut stream =
            AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), FakeAsset::new())
                .build()
                .expect("Error building stream");

        stream.set_state(PlaybackState::Playing).unwrap();
        stream
            .set_state(PlaybackState::Finished {
                final_event: AudioStreamEvent::FinishedSuccessfully,
            })
            .unwrap();

        let (sender, receiver) = mpsc::channel();
        stream.attach_event_channel(sender).unwrap();

        let event = receiver.recv_timeout(Duration::from_secs(1)).expect("Error waiting for event");
        assert_eq!(event, AudioStreamEvent::FinishedSuccessfully);
    }

    #[test]
    pub fn digests_control_frames() {
        let key_frame_1 = AssetControlKeyFrame {
            time_offset: Duration::from_millis(100),
            spatialization: Some(Spatialization::Front),
            volume: None,
        };
        let key_frame_2 = AssetControlKeyFrame {
            time_offset: Duration::from_millis(200),
            spatialization: None,
            volume: Some(VolumeMillibel::new(10_000)),
        };
        let key_frame_3 = AssetControlKeyFrame {
            time_offset: Duration::from_millis(300),
            spatialization: Some(Spatialization::Rear),
            volume: None,
        };
        let mut stream = AudioStreamBuilder::new(
            AudioDeviceId::new("audio-device"),
            FakeAsset::with_key_frames(vec![
                key_frame_1.clone(),
                key_frame_2.clone(),
                key_frame_3.clone(),
            ]),
        )
        .build()
        .expect("Error building stream");

        assert_eq!(
            stream.remaining_control_frames(),
            &BTreeSet::from_iter(vec![
                key_frame_1.clone(),
                key_frame_2.clone(),
                key_frame_3.clone()
            ])
        );

        stream.digest_control_frames_until(Duration::from_millis(150)).unwrap();

        assert_eq!(
            stream.remaining_control_frames(),
            &BTreeSet::from_iter(vec![key_frame_2.clone(), key_frame_3.clone()])
        );

        stream.digest_control_frames_until(Duration::from_millis(300)).unwrap();

        assert_eq!(stream.remaining_control_frames(), &BTreeSet::new());
    }

    #[test]
    pub fn returns_whether_stream_is_playable() {
        let mut stream =
            AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), FakeAsset::new())
                .build()
                .expect("Error building stream");

        assert!(stream.is_playable());

        stream.set_state(PlaybackState::Playing).unwrap();
        assert!(stream.is_playable());

        stream
            .set_state(PlaybackState::Paused {
                paused_at: Instant::now(),
                timeout: Duration::from_secs(1),
            })
            .unwrap();
        assert!(!stream.is_playable());

        stream.set_state(PlaybackState::Playing).unwrap();
        assert!(stream.is_playable());

        stream.set_state(PlaybackState::Finished { final_event: AudioStreamEvent::Error }).unwrap();
        assert!(!stream.is_playable());
    }

    #[test]
    fn get_chunk_with_fade_in_fades_in_stream_start() {
        let mut stream = AudioStreamBuilder::new(
            AudioDeviceId::new("audio-device"),
            Arc::new(FakeAudioAsset {
                bytes: [10; 10].to_vec(),
                id: AudioAssetId::new("asset-id"),
                asset_rate_bytes_per_second: 1.0,
                control_key_frames: BTreeSet::new(),
                data_format: Some(AssetDataFormat {
                    pcm_format: PcmFormat::PcmFormatS8,
                    playback_rate_bytes: 1.0,
                }),
            }),
        )
        .set_fade_in(Duration::from_secs(3))
        .build()
        .expect("Error building stream");

        let chunk = stream.get_chunk(5).expect("Error getting data chunk");
        stream.increment_playback_iter(5).expect("Error incrementing playback iter");
        let chunk_2 = stream.get_chunk(5).expect("Error getting data chunk");

        assert_eq!(chunk.bytes, [0, 3, 7, 10, 10].to_vec());
        assert_eq!(
            chunk,
            AssetDataChunk {
                // Assertion on bytes is kept separate for better error messages.
                bytes: Vec::from_iter(chunk.bytes.iter().cloned()),
                is_final_chunk: false,
                start_index: 0,
                start_of_chunk: Duration::ZERO,
            }
        );

        assert_eq!(chunk_2.bytes, [10, 10, 10, 10, 10].to_vec());
        assert_eq!(
            chunk_2,
            AssetDataChunk {
                // Assertion on bytes is kept separate for better error messages.
                bytes: Vec::from_iter(chunk_2.bytes.iter().cloned()),
                is_final_chunk: true,
                start_index: 5,
                start_of_chunk: Duration::from_secs(5),
            }
        );
    }

    #[test]
    fn get_chunk_with_fade_out_fades_out_stream_end() {
        let mut stream = AudioStreamBuilder::new(
            AudioDeviceId::new("audio-device"),
            Arc::new(FakeAudioAsset {
                bytes: [10; 10].to_vec(),
                id: AudioAssetId::new("asset-id"),
                asset_rate_bytes_per_second: 1.0,
                control_key_frames: BTreeSet::new(),
                data_format: Some(AssetDataFormat {
                    pcm_format: PcmFormat::PcmFormatS8,
                    playback_rate_bytes: 1.0,
                }),
            }),
        )
        .set_fade_out(Duration::from_secs(3))
        .build()
        .expect("Error building stream");

        let chunk = stream.get_chunk(5).expect("Error getting data chunk");
        stream.increment_playback_iter(5).expect("Error incrementing playback iter");
        let chunk_2 = stream.get_chunk(5).expect("Error getting data chunk");

        assert_eq!(chunk.bytes, [10, 10, 10, 10, 10].to_vec());
        assert_eq!(
            chunk,
            AssetDataChunk {
                // Assertion on bytes is kept separate for better error messages.
                bytes: Vec::from_iter(chunk.bytes.iter().cloned()),
                is_final_chunk: false,
                start_index: 0,
                start_of_chunk: Duration::ZERO,
            }
        );

        assert_eq!(chunk_2.bytes, [10, 10, 10, 7, 3].to_vec());
        assert_eq!(
            chunk_2,
            AssetDataChunk {
                // Assertion on bytes is kept separate for better error messages.
                bytes: Vec::from_iter(chunk_2.bytes.iter().cloned()),
                is_final_chunk: true,
                start_index: 5,
                start_of_chunk: Duration::from_secs(5),
            }
        );
    }

    #[test]
    fn get_chunk_with_crop_duration_returns_final_chunk_early() {
        let stream = AudioStreamBuilder::new(
            AudioDeviceId::new("audio-device"),
            Arc::new(FakeAudioAsset {
                bytes: [10; 10].to_vec(),
                id: AudioAssetId::new("asset-id"),
                asset_rate_bytes_per_second: 1.0,
                control_key_frames: BTreeSet::new(),
                data_format: Some(AssetDataFormat {
                    pcm_format: PcmFormat::PcmFormatS8,
                    playback_rate_bytes: 1.0,
                }),
            }),
        )
        .set_crop_duration(Duration::from_secs(3))
        .build()
        .expect("Error building stream");

        let chunk = stream.get_chunk(5).expect("Error getting data chunk");

        assert_eq!(chunk.bytes, [10, 10, 10, 0, 0].to_vec());
        assert_eq!(
            chunk,
            AssetDataChunk {
                // Assertion on bytes is kept separate for better error messages.
                bytes: Vec::from_iter(chunk.bytes.iter().cloned()),
                is_final_chunk: true,
                start_index: 0,
                start_of_chunk: Duration::ZERO,
            }
        );
    }
}
