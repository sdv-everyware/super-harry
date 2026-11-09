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
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Instant;

use har_platform_api::error::Error;

use crate::stream::stream_events::AudioStreamEvent;
use crate::stream::AudioStream;
use crate::stream::AudioStreamId;
use crate::stream::AudioStreamMetadata;
use crate::stream::PlaybackState;
use crate::stream_behaviors::OverrunBehavior;
use crate::stream_behaviors::Urgency;

#[derive(Debug)]
pub struct AudioPlaybackQueue {
    queue: Arc<Mutex<Vec<AudioStream>>>,
    max_size: u8,
}

/// Result for when a stream is enqueued to play.
pub enum EnqueueResult {
    /// The stream was enqueued successfully.
    Enqueued,
    /// The stream was discarded due to prioritization.
    Discarded,
}

impl AudioPlaybackQueue {
    /// Creates a new Playback Queue with a specified max size.
    ///
    /// If elements are enqueued further than defined size, lowest priority streams are dropped.
    pub fn new(max_size: u8) -> Result<Self, Error> {
        Ok(AudioPlaybackQueue { queue: Arc::new(Mutex::new(Vec::new())), max_size })
    }

    /// Returns a clone of the top playable stream in the queue (the stream which should be played next).
    pub fn top_playable_stream_clone(&self) -> Result<Option<AudioStream>, Error> {
        let queue_lock = self.queue.lock()?;
        let top_playable_stream = queue_lock.iter().find(|stream| stream.is_playable());
        Ok(top_playable_stream.cloned())
    }

    /// Returns metadata for a given stream.
    pub fn get_stream_metadata(
        &self,
        stream_id: &AudioStreamId,
    ) -> Result<Option<AudioStreamMetadata>, Error> {
        let queue_lock = self.queue.lock()?;
        let Some(stream) = queue_lock.iter().find(|stream| &stream.id() == stream_id) else {
            return Ok(None);
        };
        Ok(Some(stream.metadata()?))
    }

    /// Adds a new stream to the queue. Note that the
    pub fn enqueue(&self, stream: AudioStream) -> Result<EnqueueResult, Error> {
        let mut queue_lock = self.queue.lock()?;

        if let Some(top_playable_stream) = queue_lock.iter_mut().find(|stream| stream.is_playable())
        {
            // There is a currently playing/playable stream.
            if *top_playable_stream <= stream
                && matches!(top_playable_stream.playback_state(), PlaybackState::Playing)
            {
                // Current top playable stream should fade out if allowed by new streams urgency.
                if matches!(stream.urgency(), Urgency::Standard) {
                    top_playable_stream.set_state(PlaybackState::FadeOut {
                        started_at: Instant::now(),
                        transition_to: Box::new(PlaybackState::Playing),
                    })?;
                }
            }
        }

        let stream_id = stream.id();
        // Note: Stream is inserted even if it will be immediately cancelled, to ensure interruption
        // behaviors are consistent and not timing/context dependent. (as opposed to returning error here).
        queue_lock.push(stream);

        let discarded_streams = self.sort_and_clean_up(&mut queue_lock)?;
        match discarded_streams.contains(&stream_id) {
            true => Ok(EnqueueResult::Discarded),
            false => Ok(EnqueueResult::Enqueued),
        }
    }

    /// Applies provided update function to the stream of the given ID.
    pub fn modify_stream<F, T>(
        &self,
        stream_id: AudioStreamId,
        update_stream_fn: F,
    ) -> Result<T, Error>
    where
        F: Fn(&mut AudioStream) -> Result<T, Error>,
    {
        let mut queue_lock = self.queue.lock()?;
        let Some(stream) = queue_lock.iter_mut().find(|stream| stream.id() == stream_id) else {
            return Err(Error::from(format!("Could not find stream with ID {:?}", &stream_id)));
        };
        let return_val = update_stream_fn(stream)?;
        self.sort_and_clean_up(&mut queue_lock)?;
        Ok(return_val)
    }

    /// Sorts and cleans up streams in the provided queue. This method should be called after any
    /// update in the queue to ensure ordering is correct. Returns a set of stream ids which were
    /// cleaned up (discarded).
    fn sort_and_clean_up(
        &self,
        queue: &mut Vec<AudioStream>,
    ) -> Result<HashSet<AudioStreamId>, Error> {
        queue.sort_by(|a, b| b.cmp(a));

        let mut ignored_top_playable = false;
        let mut discarded_streams = HashSet::new();

        queue.retain_mut(|stream| {
            // Stream currently in fadeout should always be retained.
            if matches!(stream.playback_state(), PlaybackState::FadeOut { .. }) {
                return true;
            }
            // The first playable stream (current playback) should always be retained.
            if !ignored_top_playable && stream.is_playable() {
                ignored_top_playable = true;
                return true;
            }
            // Streams which are not currently playing, and not resumable are cancelled.
            if stream.is_playable() && matches!(stream.overrun_behavior(), OverrunBehavior::Cancel)
            {
                match stream
                    .set_state(PlaybackState::Finished { final_event: AudioStreamEvent::Cancelled })
                {
                    Ok(()) => {}
                    Err(err) => warn!("Error cancelling stream {:?}: {:?}", stream.id(), err),
                }
                discarded_streams.insert(stream.id());
                return false;
            }
            match stream.playback_state() {
                // Streams paused for too long (timeout expired) are cancelled.
                PlaybackState::Paused { paused_at, timeout } => {
                    if (*paused_at + *timeout) < Instant::now() {
                        match stream.set_state(PlaybackState::Finished {
                            final_event: AudioStreamEvent::Cancelled,
                        }) {
                            Ok(()) => {}
                            Err(err) => {
                                warn!("Error cancelling stream {:?}: {:?}", stream.id(), err)
                            }
                        }
                        discarded_streams.insert(stream.id());
                        return false;
                    }
                }
                // Discard any stream which was already marked as finished.
                PlaybackState::Finished { final_event: _ } => {
                    discarded_streams.insert(stream.id());
                    return false;
                }
                _ => {}
            }

            // Keep any other stream
            true
        });

        while queue.len() > self.max_size as usize {
            if let Some(overflow_stream) = queue.pop() {
                discarded_streams.insert(overflow_stream.id());
            }
        }
        Ok(discarded_streams)
    }
}

#[cfg(test)]
mod audio_playback_queue_tests {
    use std::sync::mpsc;
    use std::time::Duration;

    use har_platform_api::audio::v2::AudioDeviceId;

    use crate::assets::AssetDataChunk;
    use crate::assets::AudioAsset;
    use crate::assets::AudioAssetId;
    use crate::stream::stream_builder::AudioStreamBuilder;

    use super::*;

    struct FakeAsset {}
    impl FakeAsset {
        fn new() -> Arc<Self> {
            Arc::new(FakeAsset {})
        }
    }
    impl AudioAsset for FakeAsset {
        fn id(&self) -> AudioAssetId {
            AudioAssetId::new("audio-asset-id")
        }
        fn asset_data_chunk(
            &self,
            _bytes_offset: usize,
            _num_bytes: usize,
        ) -> Result<AssetDataChunk, Error> {
            unimplemented!("Never called so does not need to be implemented")
        }

        fn asset_length(&self) -> Result<Duration, Error> {
            Ok(Duration::from_secs(1))
        }

        fn asset_length_bytes(&self) -> Result<usize, Error> {
            Ok(1000)
        }
    }

    #[test]
    fn enqueue_enqueues_stream() {
        let queue = AudioPlaybackQueue::new(5).expect("Error creating new queue");
        let stream = AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), FakeAsset::new())
            .build()
            .expect("Error building stream");
        let stream_id = stream.id();

        queue.enqueue(stream).expect("Error returned from equeue");

        let top_stream =
            queue.top_playable_stream_clone().expect("Failed to get top playable stream").unwrap();

        assert_eq!(top_stream.id(), stream_id);
    }

    #[test]
    fn top_playable_stream_returns_top_stream() {
        let queue = AudioPlaybackQueue::new(5).expect("Error creating new queue");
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
        let _low_prio_stream_id = low_prio_stream.id();
        let high_prio_stream_id = high_prio_stream.id();

        queue.enqueue(low_prio_stream).expect("Error returned from equeue");
        queue.enqueue(high_prio_stream).expect("Error returned from equeue");

        let top_stream =
            queue.top_playable_stream_clone().expect("Failed to get top playable stream").unwrap();

        assert_eq!(top_stream.id(), high_prio_stream_id);
    }

    #[test]
    fn top_playable_stream_ignores_paused_streams() {
        let queue = AudioPlaybackQueue::new(5).expect("Error creating new queue");
        let stream = AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), FakeAsset::new())
            .build()
            .expect("Error building stream");
        let stream_id = stream.id();

        queue.enqueue(stream).expect("Error returned from equeue");

        queue
            .modify_stream(stream_id.clone(), |stream| {
                stream.set_state(PlaybackState::Paused {
                    paused_at: Instant::now(),
                    timeout: Duration::from_secs(5),
                })
            })
            .expect("Error modifying stream");

        let top_stream =
            queue.top_playable_stream_clone().expect("Failed to get top playable stream");

        assert_eq!(top_stream, None);
    }

    #[test]
    fn enqueue_with_higher_priority_sets_previous_stream_to_fadeout() {
        let queue = AudioPlaybackQueue::new(5).expect("Error creating new queue");
        let low_prio_stream =
            AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), FakeAsset::new())
                .set_priority(5)
                .set_overrun_behavior(OverrunBehavior::PauseAndResume)
                .build()
                .expect("Error building stream");
        let high_prio_stream =
            AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), FakeAsset::new())
                .set_priority(15)
                .set_urgency(Urgency::Standard)
                .build()
                .expect("Error building stream");
        let low_prio_stream_id = low_prio_stream.id();
        let high_prio_stream_id = high_prio_stream.id();

        queue.enqueue(low_prio_stream).expect("Error returned from equeue");

        // Stream will only update to fadeout if it's already playing.
        queue
            .modify_stream(low_prio_stream_id.clone(), |stream| {
                stream.set_state(PlaybackState::Playing)
            })
            .expect("Error modifying stream");

        queue.enqueue(high_prio_stream).expect("Error returned from equeue");

        let top_playable_stream =
            queue.top_playable_stream_clone().expect("Failed to get top playable stream").unwrap();

        assert_eq!(top_playable_stream.id(), low_prio_stream_id);
        let PlaybackState::FadeOut { transition_to, .. } = top_playable_stream.playback_state()
        else {
            panic!("Error, top_playable_stream was not in state FadeOut");
        };
        assert_eq!(transition_to, &Box::new(PlaybackState::Playing));

        // When fade out completes and stream goes back to playing, high prio stream gets prio.
        queue
            .modify_stream(low_prio_stream_id, |stream| stream.set_state(PlaybackState::Playing))
            .expect("Error modifying stream");

        let top_playable_stream_after_fadeout =
            queue.top_playable_stream_clone().expect("Failed to get top playable stream").unwrap();

        assert_eq!(top_playable_stream_after_fadeout.id(), high_prio_stream_id);
    }

    #[test]
    fn enqueue_with_urgency_skips_fadeout() {
        let queue = AudioPlaybackQueue::new(5).expect("Error creating new queue");
        let low_prio_stream =
            AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), FakeAsset::new())
                .set_priority(5)
                .build()
                .expect("Error building stream");
        let high_prio_stream =
            AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), FakeAsset::new())
                .set_priority(15)
                .set_urgency(Urgency::PlayImmediately)
                .build()
                .expect("Error building stream");
        let low_prio_stream_id = low_prio_stream.id();
        let high_prio_stream_id = high_prio_stream.id();

        queue.enqueue(low_prio_stream).expect("Error returned from equeue");

        // Stream will only update to fadeout if it's already playing.
        queue
            .modify_stream(low_prio_stream_id, |stream| stream.set_state(PlaybackState::Playing))
            .expect("Error modifying stream");

        queue.enqueue(high_prio_stream).expect("Error returned from equeue");

        let top_playable_stream =
            queue.top_playable_stream_clone().expect("Failed to get top playable stream").unwrap();

        // High priority stream immediately takes priority.
        assert_eq!(top_playable_stream.id(), high_prio_stream_id);
    }

    #[test]
    fn enqueue_low_prio_stream_with_cancel_on_override_cancels_new_stream_immediately() {
        let (sender, receiver) = mpsc::channel::<AudioStreamEvent>();
        let queue = AudioPlaybackQueue::new(5).expect("Error creating new queue");
        let low_prio_stream =
            AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), FakeAsset::new())
                .set_priority(5)
                .set_overrun_behavior(OverrunBehavior::Cancel)
                .add_event_channel(sender)
                .build()
                .expect("Error building stream");
        let high_prio_stream =
            AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), FakeAsset::new())
                .set_priority(15)
                .build()
                .expect("Error building stream");
        let _low_prio_stream_id = low_prio_stream.id();
        let high_prio_stream_id = high_prio_stream.id();

        let high_prio_enqueue_result =
            queue.enqueue(high_prio_stream).expect("Error returned from equeue");
        let low_prio_enqueue_result =
            queue.enqueue(low_prio_stream).expect("Error returned from equeue");

        assert!(matches!(high_prio_enqueue_result, EnqueueResult::Enqueued));
        assert!(matches!(low_prio_enqueue_result, EnqueueResult::Discarded));

        let top_playable_stream =
            queue.top_playable_stream_clone().expect("Failed to get top playable stream").unwrap();

        assert_eq!(top_playable_stream.id(), high_prio_stream_id);

        let event = receiver.recv_timeout(Duration::from_secs(1)).expect("Error getting event");
        assert_eq!(event, AudioStreamEvent::Cancelled);
    }

    #[test]
    fn enqueue_with_cancel_on_override_cancels_previous_stream() {
        let (sender, receiver) = mpsc::channel::<AudioStreamEvent>();
        let queue = AudioPlaybackQueue::new(5).expect("Error creating new queue");
        let low_prio_stream =
            AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), FakeAsset::new())
                .set_priority(5)
                .set_overrun_behavior(OverrunBehavior::Cancel)
                .add_event_channel(sender)
                .build()
                .expect("Error building stream");
        let high_prio_stream =
            AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), FakeAsset::new())
                .set_priority(15)
                .build()
                .expect("Error building stream");
        let _low_prio_stream_id = low_prio_stream.id();
        let high_prio_stream_id = high_prio_stream.id();

        queue.enqueue(low_prio_stream).expect("Error returned from equeue");
        queue.enqueue(high_prio_stream).expect("Error returned from equeue");

        let top_playable_stream =
            queue.top_playable_stream_clone().expect("Failed to get top playable stream").unwrap();

        assert_eq!(top_playable_stream.id(), high_prio_stream_id);

        let event = receiver.recv_timeout(Duration::from_secs(1)).expect("Error getting event");
        assert_eq!(event, AudioStreamEvent::Cancelled);
    }

    #[test]
    fn modify_stream_affecting_priority_reorders_streams() {
        let queue = AudioPlaybackQueue::new(5).expect("Error creating new queue");
        let low_prio_stream =
            AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), FakeAsset::new())
                .set_priority(5)
                .set_overrun_behavior(OverrunBehavior::PauseAndResume)
                .build()
                .expect("Error building stream");
        let high_prio_stream =
            AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), FakeAsset::new())
                .set_priority(5)
                .build()
                .expect("Error building stream");
        let low_prio_stream_id = low_prio_stream.id();
        let high_prio_stream_id = high_prio_stream.id();

        queue.enqueue(low_prio_stream).expect("Error returned from equeue");
        queue.enqueue(high_prio_stream).expect("Error returned from equeue");

        let top_playable_stream =
            queue.top_playable_stream_clone().expect("Failed to get top playable stream").unwrap();

        assert_eq!(top_playable_stream.id(), high_prio_stream_id);

        queue
            .modify_stream(low_prio_stream_id.clone(), |stream| {
                stream.set_state(PlaybackState::FadeOut {
                    started_at: Instant::now(),
                    transition_to: Box::new(PlaybackState::Playing),
                })
            })
            .expect("Error modifying stream");

        let top_playable_stream_after_modify =
            queue.top_playable_stream_clone().expect("Failed to get top playable stream").unwrap();

        assert_eq!(top_playable_stream_after_modify.id(), low_prio_stream_id);
    }

    #[test]
    fn modify_stream_cleans_up_finished_streams() {
        let queue = AudioPlaybackQueue::new(5).expect("Error creating new queue");
        let stream = AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), FakeAsset::new())
            .set_priority(5)
            .build()
            .expect("Error building stream");
        let stream_id = stream.id();

        queue.enqueue(stream).expect("Error returned from equeue");

        let top_playable_stream =
            queue.top_playable_stream_clone().expect("Failed to get top playable stream").unwrap();

        assert_eq!(top_playable_stream.id(), stream_id);

        queue
            .modify_stream(stream_id, |stream| {
                stream.set_state(PlaybackState::Finished { final_event: AudioStreamEvent::Error })
            })
            .expect("Error modifying stream");

        let top_playable_stream_after_modify =
            queue.top_playable_stream_clone().expect("Failed to get top playable stream");

        assert_eq!(top_playable_stream_after_modify, None);
    }
}
