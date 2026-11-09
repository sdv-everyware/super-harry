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

use log::error;
use log::info;
use log::trace;
use log::warn;
use std::fmt;
use std::fmt::Debug;
use std::io;
use std::marker::PhantomData;
use std::sync::mpsc;
use std::sync::Arc;
use std::sync::Mutex;
use std::thread::JoinHandle;
use std::time::Duration;
use thread_priority::ThreadPriority;
use thread_priority::ThreadSchedulePolicy;

use har_platform_api::audio::v2::AudioApi;
use har_platform_api::audio::v2::AudioDevice;
use har_platform_api::audio::v2::PlaybackMode;
use har_platform_api::error::Error;

use crate::metadata::playback_metadata_provider::PlaybackMetadataProvider;
use crate::playback::health::PlaybackRunnerHealth;
use crate::playback::playback_queue::AudioPlaybackQueue;
use crate::playback::playback_runner::audio_chunk_player::AudioChunkPlayer;
use crate::playback::playback_runner::blocking_chunk_player::BlockingChunkPlayer;
use crate::playback::playback_runner::non_blocking_chunk_player::NonBlockingChunkPlayer;
use crate::stream::stream_events::AudioStreamEvent;
use crate::stream::PlaybackState;
use crate::utils::cancellation_token::CancellationToken;
use crate::AudioStream;

pub use fade_out::FadeOutConfig;
use har_platform_api::audio::v2::audio_api::{BaseAudioDevice, PlaybackMetadata};

mod audio_chunk_player;
mod blocking_chunk_player;
mod fade_out;
mod non_blocking_chunk_player;

#[derive(Debug, Clone)]
pub struct RunnerConfig {
    /// The interval of which the thread will poll with after writing bytes to device.
    /// Note: This property is ignored if Api is Blocking.
    pub non_blocking_poll_interval: Duration,

    /// The maximum period the thread idles between health checks. When the thread is
    /// idle with no data to play, it will wake up with this interval to notify health
    /// monitoring that it's still running.
    pub thread_max_yield_period: Duration,

    /// When a stream is interrupted it will (if circumstances allow) enter a "fade out" sequence
    /// rather than abruptly being cancelled. During fade out the stream will continue playing while
    /// volume is gradually decreased. This field configures properties of fade out.
    pub fade_out_config: FadeOutConfig,
}

/// Handle used to wake up an idle playback thread.
pub struct AudioRunnerControl(mpsc::Sender<()>);

impl AudioRunnerControl {
    pub fn wakeup(&self) -> Result<(), Error> {
        Ok(self.0.send(())?)
    }
}

/// Data representation for the playback runner.
pub struct AudioPlaybackRunner<
    PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
    FlushCompletionToken: Debug + 'static,
    PlatformPlaybackMetadata: PlaybackMetadata + Debug + 'static,
    MetadataProvider: PlaybackMetadataProvider<PlatformPlaybackMetadata> + 'static,
> {
    api: Arc<dyn AudioApi<PlatformAudioDevice, FlushCompletionToken, PlatformPlaybackMetadata>>,
    audio_framework_cancellation: CancellationToken,
    runner_cancellation: CancellationToken,
    audio_device: Arc<AudioDevice<PlatformAudioDevice>>,
    playback_queue: Arc<AudioPlaybackQueue>,
    thread_handle: Option<JoinHandle<()>>,
    wakeup_sender: Option<Mutex<mpsc::Sender<()>>>,
    config: RunnerConfig,
    thread_health: Arc<PlaybackRunnerHealth>,
    _metadata_provider: PhantomData<MetadataProvider>,
}

impl<
        PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
        FlushCompletionToken: Debug + 'static,
        PlatformPlaybackMetadata: PlaybackMetadata + Debug + 'static,
        MetadataProvider: PlaybackMetadataProvider<PlatformPlaybackMetadata> + 'static,
    > Debug
    for AudioPlaybackRunner<
        PlatformAudioDevice,
        FlushCompletionToken,
        PlatformPlaybackMetadata,
        MetadataProvider,
    >
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let thread_status = match self.thread_handle.as_ref().map(|handle| handle.is_finished()) {
            #[rustfmt::skip]
            Some(finished) => if finished { &"Terminated" } else { &"Running" },
            None => &"Not Started",
        };
        f.debug_struct("AudioPlaybackRunner")
            .field("playback_mode", &self.api.playback_mode())
            .field("thread_status", thread_status)
            .field("audio_device", &self.audio_device)
            .finish_non_exhaustive()
    }
}

impl<
        PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
        FlushCompletionToken: Debug + 'static,
        PlatformPlaybackMetadata: PlaybackMetadata + Debug + 'static,
        MetadataProvider: PlaybackMetadataProvider<PlatformPlaybackMetadata> + 'static,
    >
    AudioPlaybackRunner<
        PlatformAudioDevice,
        FlushCompletionToken,
        PlatformPlaybackMetadata,
        MetadataProvider,
    >
{
    pub fn new(
        api: Arc<dyn AudioApi<PlatformAudioDevice, FlushCompletionToken, PlatformPlaybackMetadata>>,
        audio_device: Arc<AudioDevice<PlatformAudioDevice>>,
        audio_framework_cancellation: CancellationToken,
        max_queue_size: u8,
        config: RunnerConfig,
    ) -> Result<Self, Error> {
        let config_clone = config.clone();
        Ok(AudioPlaybackRunner {
            api,
            audio_device,
            audio_framework_cancellation,
            runner_cancellation: CancellationToken::new(),
            playback_queue: Arc::new(AudioPlaybackQueue::new(max_queue_size)?),
            config,
            thread_handle: None,
            wakeup_sender: None,
            thread_health: Arc::new(PlaybackRunnerHealth::new(config_clone)),
            _metadata_provider: PhantomData,
        })
    }

    pub fn start(&mut self) -> Result<(), Error> {
        let (wakeup_sender, wakeup_receiver) = mpsc::channel::<()>();
        self.wakeup_sender = Some(Mutex::new(wakeup_sender));

        // Creates cloned references to "move" to the playback thread.
        let api_ref = Arc::clone(&self.api);
        let audio_device_ref = Arc::clone(&self.audio_device);
        let audio_framework_cancellation_ref = self.audio_framework_cancellation.clone();
        let runner_cancellation_ref = self.runner_cancellation.clone();
        let playback_queue_ref = Arc::clone(&self.playback_queue);
        let config = self.config.clone();
        let thread_health_ref = Arc::clone(&self.thread_health);

        // Set the thread to the maximum priority possible, while still using non-realtime
        // scheduling.
        // TODO(b/423660825): Figure out why we can't switch to a realtime scheduling policy, like
        //                    SCHED_DEADLINE or SCHED_FIFO.
        let priority = ThreadPriority::Max;
        let policy =
            ThreadSchedulePolicy::Normal(thread_priority::NormalThreadSchedulePolicy::Other);
        self.thread_handle = Some(
            thread_priority::ThreadBuilder::default()
                .name("Audio Playback Thread")
                .priority(priority)
                .policy(policy)
                .spawn(move |result| {
                    if result.is_ok() {
                        log::info!(
                            "Playback runner thread set to policy: {:?}, priority {:?}",
                            policy,
                            priority
                        );
                    } else if let thread_priority::Error::OS(errno) = result.as_ref().err().unwrap()
                    {
                        log::warn!(
                            "Failed to change priority of playback runner thread ({:?})",
                            io::Error::from_raw_os_error(*errno),
                        );
                    } else {
                        log::warn!(
                            "Failed to change priority of playback runner thread {:?}",
                            result.as_ref().err()
                        );
                    }
                    playback_loop::<
                        PlatformAudioDevice,
                        FlushCompletionToken,
                        PlatformPlaybackMetadata,
                        MetadataProvider,
                    >(
                        api_ref,
                        audio_device_ref,
                        audio_framework_cancellation_ref,
                        runner_cancellation_ref,
                        playback_queue_ref,
                        config,
                        wakeup_receiver,
                        thread_health_ref,
                    )
                })?,
        );
        Ok(())
    }

    /// Returns a reference to the Queue which the thread is playing from.
    pub fn get_playback_queue(&self) -> Result<Arc<AudioPlaybackQueue>, Error> {
        Ok(Arc::clone(&self.playback_queue))
    }

    /// Returns a reference to a handle used to notify the thread that the queue has new data.
    pub fn wakeup_handle(&self) -> Result<AudioRunnerControl, Error> {
        let sender = self
            .wakeup_sender
            .as_ref()
            .ok_or(Error::from("Tried to get wakeup_handle for non started thread"))?
            .lock()?
            .clone();
        Ok(AudioRunnerControl(sender))
    }

    /// Returns a printable health string
    pub fn thread_health(&self) -> Arc<PlaybackRunnerHealth> {
        Arc::clone(&self.thread_health)
    }

    /// Terminates the thread, blocking until the thread has been cleaned up.
    pub fn stop(self) {}
}

impl<
        S: BaseAudioDevice + Debug + Send + Sync,
        T: Debug,
        U: PlaybackMetadata + Debug,
        V: PlaybackMetadataProvider<U>,
    > Drop for AudioPlaybackRunner<S, T, U, V>
{
    fn drop(&mut self) {
        self.runner_cancellation.cancel();

        if let Err(err) = self.wakeup_handle().and_then(|handle| handle.wakeup()) {
            error!("Error waking up thread for termination {:?}", err);
        }
        if let Some(thread_handle) = self.thread_handle.take() {
            if let Err(err) = thread_handle.join() {
                error!("Error waiting for thread to terminate {:?}", err);
            }
        }
        info!("Audio Playback for device {:?} terminated", self.audio_device.id);
    }
}

/// Runs the playback loop, intended to run continuously through the application lifetime.
#[allow(clippy::too_many_arguments)]
fn playback_loop<
    PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
    FlushCompletionToken: Debug + 'static,
    PlatformPlaybackMetadata: PlaybackMetadata + Debug + 'static,
    MetadataProvider: PlaybackMetadataProvider<PlatformPlaybackMetadata> + 'static,
>(
    api: Arc<dyn AudioApi<PlatformAudioDevice, FlushCompletionToken, PlatformPlaybackMetadata>>,
    audio_device: Arc<AudioDevice<PlatformAudioDevice>>,
    audio_framework_cancellation: CancellationToken,
    runner_cancellation: CancellationToken,
    playback_queue: Arc<AudioPlaybackQueue>,
    config: RunnerConfig,
    wakeup_receiver: mpsc::Receiver<()>,
    thread_health: Arc<PlaybackRunnerHealth>,
) {
    if let Err(err) = api.open_device(&audio_device) {
        error!("Failed to open audio device. {:?}, Terminating playback thread.", err);
        return;
    }
    info!("Started Audio Playback thread for device {:?}", &audio_device.id);
    let chunk_player = match create_chunk_player::<
        PlatformAudioDevice,
        FlushCompletionToken,
        PlatformPlaybackMetadata,
        MetadataProvider,
    >(
        Arc::clone(&api),
        Arc::clone(&audio_device),
        config.clone(),
        Arc::clone(&thread_health),
        runner_cancellation.clone(),
    ) {
        Ok(player) => player,
        Err(err) => {
            error!("Failed to instantiate chunk player for device {:?}. Terminating playback thread. {:?}", &audio_device.id,  err);
            return;
        }
    };
    loop {
        thread_health.register_loop_iteration();
        if audio_framework_cancellation.is_cancelled() || runner_cancellation.is_cancelled() {
            // Makes sure runner is cancelled internally if cancel came from framework.
            runner_cancellation.cancel();
            break;
        }
        // Creates a clone of the top playable stream. This ignores concurrent changes for the next played buffer.
        let Ok(top_stream) = playback_queue.top_playable_stream_clone() else {
            error!("Error obtaining top playable stream for device {:?}", audio_device);
            // TODO(b/331399852): Handle this error scenario.
            continue;
        };
        let Some(stream_clone) = top_stream else {
            yield_until_wakeup(&wakeup_receiver, &config.thread_max_yield_period);
            continue;
        };
        match play_buffer(
            &api,
            &audio_device,
            &playback_queue,
            &stream_clone,
            &thread_health,
            &chunk_player,
        ) {
            Ok(()) => {}
            Err(err) => {
                error!("There was an error playing stream {:?}: {:?}", stream_clone.id(), err);
                update_state_to_error(&playback_queue, &stream_clone, &thread_health);
            }
        }
    }
    warn!("Audio playback loop for device {:?} terminated.", audio_device.id);
    api.close_device(&audio_device).expect("Error closing device");
}

/// Plays a single buffer from the given stream.
#[allow(clippy::borrowed_box)]
fn play_buffer<
    PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
    FlushCompletionToken: Debug + 'static,
    PlatformPlaybackMetadata: PlaybackMetadata + Debug + 'static,
>(
    api: &Arc<dyn AudioApi<PlatformAudioDevice, FlushCompletionToken, PlatformPlaybackMetadata>>,
    audio_device: &Arc<AudioDevice<PlatformAudioDevice>>,
    playback_queue: &Arc<AudioPlaybackQueue>,
    stream_clone: &AudioStream,
    thread_health: &Arc<PlaybackRunnerHealth>,
    chunk_player: &Box<dyn AudioChunkPlayer>,
) -> Result<(), Error> {
    update_state_to_playing(playback_queue, stream_clone, thread_health)?;
    let chunk = stream_clone.get_chunk(api.buffer_size_bytes(audio_device)? as usize)?;
    let chunk_playback_result = chunk_player.play_chunk(stream_clone, &chunk)?;

    playback_queue.modify_stream(stream_clone.id(), |stream| {
        stream.increment_playback_iter(chunk_playback_result.bytes_digested)
    })?;

    if let Some(stream_progress) = chunk_playback_result.control_frames_digested_until {
        // Removes all control frames which were digested from the stream.
        playback_queue.modify_stream(stream_clone.id(), move |stream| {
            stream.digest_control_frames_until(stream_progress)?;
            Ok(())
        })?;
    }

    if chunk_playback_result.is_end_of_fade_out {
        if let PlaybackState::FadeOut { transition_to, .. } = stream_clone.playback_state() {
            playback_queue.modify_stream(stream_clone.id(), move |stream| {
                stream.set_state(*transition_to.clone())
            })?;
        }
    }

    if chunk.is_final_chunk {
        let finished_event = playback_queue.modify_stream(stream_clone.id(), move |stream| {
            stream.handle_stream_playback_finished()
        })?;
        if matches!(finished_event, AudioStreamEvent::FinishedSuccessfully) {
            if let Some(expected_duration) = stream_clone.expected_duration()? {
                thread_health.playback_vs_expected_duration_diff(
                    stream_clone.created_at().elapsed(),
                    expected_duration,
                );
            }
            thread_health.increment_success();
        }
    }
    Ok(())
}

fn create_chunk_player<
    PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
    FlushCompletionToken: Debug + 'static,
    PlatformPlaybackMetadata: PlaybackMetadata + Debug + 'static,
    MetadataProvider: PlaybackMetadataProvider<PlatformPlaybackMetadata> + 'static,
>(
    api: Arc<dyn AudioApi<PlatformAudioDevice, FlushCompletionToken, PlatformPlaybackMetadata>>,
    audio_device: Arc<AudioDevice<PlatformAudioDevice>>,
    config: RunnerConfig,
    thread_health: Arc<PlaybackRunnerHealth>,
    runner_cancellation: CancellationToken,
) -> Result<Box<dyn AudioChunkPlayer>, Error> {
    match api.playback_mode() {
        PlaybackMode::Blocking => {
            Ok(Box::new(BlockingChunkPlayer::<
                PlatformAudioDevice,
                FlushCompletionToken,
                PlatformPlaybackMetadata,
                MetadataProvider,
            >::new(
                api, audio_device, config, thread_health, runner_cancellation
            )?))
        }
        PlaybackMode::NonBlocking => Ok(Box::new(NonBlockingChunkPlayer::<
            PlatformAudioDevice,
            FlushCompletionToken,
            PlatformPlaybackMetadata,
            MetadataProvider,
        >::new(api, audio_device, config)?)),
    }
}

/// Updates the state of the provided stream to "Playing".
fn update_state_to_playing(
    playback_queue: &Arc<AudioPlaybackQueue>,
    stream_clone: &AudioStream,
    thread_health: &Arc<PlaybackRunnerHealth>,
) -> Result<(), Error> {
    match stream_clone.playback_state() {
        PlaybackState::Playing | PlaybackState::FadeOut { .. } => {} // No update needed.
        PlaybackState::ReScheduled { rescheduled_at } => {
            trace!("Re-starting playback for stream {:?}", stream_clone.id());
            thread_health.scheduled_to_playing_latency(rescheduled_at.elapsed());
            playback_queue.modify_stream(stream_clone.id(), |stream| {
                stream.set_state(PlaybackState::Playing)
            })?
        }
        PlaybackState::Scheduled { scheduled_at } => {
            trace!("Starting playback for stream {:?}", stream_clone.id());
            thread_health.scheduled_to_playing_latency(scheduled_at.elapsed());
            playback_queue.modify_stream(stream_clone.id(), |stream| {
                stream.set_state(PlaybackState::Playing)
            })?
        }
        _ => warn!("Reached playback for a stream in state {:?}", stream_clone.playback_state()),
    };
    Ok(())
}

/// Updates the state of the provided stream to "Error"
fn update_state_to_error(
    playback_queue: &Arc<AudioPlaybackQueue>,
    stream_clone: &AudioStream,
    thread_health: &Arc<PlaybackRunnerHealth>,
) {
    thread_health.increment_error();
    let update_result = playback_queue.modify_stream(stream_clone.id(), |stream| {
        stream.set_state(PlaybackState::Finished { final_event: AudioStreamEvent::Error })
    });
    if update_result.is_err() {
        // TODO(b/331399852): Handle this error scenario.
        warn!("Error updating stream with playback error {:?}", stream_clone);
    }
}

fn yield_until_wakeup(wakeup_receiver: &mpsc::Receiver<()>, timeout: &Duration) {
    match wakeup_receiver.recv_timeout(*timeout) {
        Ok(_) => {}
        Err(_) => trace!("Audio Playback thread resumed due to timeout event."),
    }
}

#[cfg(test)]
mod playback_runner_tests {

    use std::collections::BTreeSet;
    use std::sync::mpsc::Receiver;
    use std::time::Instant;

    use har_platform_api::audio;
    use har_platform_api::audio::v2::AudioDeviceId;
    use har_platform_api::audio::v2::Spatialization;
    use har_platform_api::audio::v2::VolumeMillibel;
    use har_platform_api::error::Error;

    use crate::assets::AssetControlKeyFrame;
    use crate::assets::AudioAsset;
    use crate::assets::AudioAssetId;
    use crate::metadata::no_metadata_provider_impl::NoMetadataProviderImpl;
    use crate::stream::stream_builder::AudioStreamBuilder;
    use crate::stream::stream_events::AudioStreamEvent;
    use crate::testing::fake_audio_asset::FakeAudioAsset;
    use crate::testing::fake_audio_device::FakeAudioDevice;
    use crate::testing::fake_audio_device::PlaybackEvent;

    use super::*;

    const BUFFER_SIZE_BYTES: u32 = 3;
    const PLAYBACK_RATE_BYTES_PER_SECOND: f64 = 10.0;

    fn await_final_event(
        receiver: &Receiver<AudioStreamEvent>,
        timeout: Duration,
    ) -> Result<AudioStreamEvent, Error> {
        let start = Instant::now();
        loop {
            if start.elapsed() > timeout {
                return Err(Error::from("Timeout waiting for final event"));
            }
            let event = receiver.recv_timeout(timeout).expect("Error waiting for event");
            match event {
                AudioStreamEvent::Cancelled
                | AudioStreamEvent::Error
                | AudioStreamEvent::FinishedSuccessfully => return Ok(event),
                _ => {}
            }
        }
    }

    mod non_blocking_api {

        use crate::testing::fake_non_blocking_api;
        use crate::testing::fake_non_blocking_api::FakeNonBlockingApi;

        use super::*;

        fn setup_device_and_runner<
            PlatformPlaybackMetadata: PlaybackMetadata + Debug + Send + Sync + 'static,
            MetadataProvider: PlaybackMetadataProvider<PlatformPlaybackMetadata> + 'static,
        >() -> (
            Arc<AudioDevice<FakeAudioDevice>>,
            AudioPlaybackRunner<
                FakeAudioDevice,
                String,
                PlatformPlaybackMetadata,
                MetadataProvider,
            >,
        ) {
            let audio_device = Arc::new(AudioDevice::new(
                AudioDeviceId::new("audio-device"),
                FakeAudioDevice::new(),
            ));
            let runner = AudioPlaybackRunner::<
                FakeAudioDevice,
                String,
                PlatformPlaybackMetadata,
                MetadataProvider,
            >::new(
                Arc::new(FakeNonBlockingApi::<PlatformPlaybackMetadata>::new(
                    fake_non_blocking_api::FakeApiConfig {
                        buffer_size_bytes: BUFFER_SIZE_BYTES,
                        playback_rate_bytes_per_second: PLAYBACK_RATE_BYTES_PER_SECOND,
                        pcm_format: audio::v2::PcmFormat::PcmFormatS16Le,
                    },
                )),
                Arc::clone(&audio_device),
                CancellationToken::new(),
                /* max_queue_size= */ 10,
                RunnerConfig {
                    non_blocking_poll_interval: Duration::from_millis(1),
                    thread_max_yield_period: Duration::from_millis(500),
                    fade_out_config: crate::FadeOutConfig {
                        fade_out_duration: Duration::from_millis(100),
                    },
                },
            )
            .expect("Error creating playback thread");

            (audio_device, runner)
        }

        #[test]
        fn plays_an_asset() {
            let (audio_device, mut runner) =
                setup_device_and_runner::<(), NoMetadataProviderImpl>();
            assert!(matches!(runner.api.playback_mode(), PlaybackMode::NonBlocking));
            runner.api.set_volume_millibel(&audio_device, VolumeMillibel::new(1_234)).unwrap();
            runner.start().expect("Failed to start playback thread");

            let (sender, receiver) = mpsc::channel();
            let asset = Arc::new(FakeAudioAsset {
                id: AudioAssetId::new("asset-id"),
                bytes: vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
                asset_rate_bytes_per_second: PLAYBACK_RATE_BYTES_PER_SECOND,
                control_key_frames: BTreeSet::new(),
                data_format: None,
            });
            let stream = AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), asset)
                .add_event_channel(sender)
                .build()
                .expect("Failed to build stream");

            runner.get_playback_queue().expect("Failed to get queue").enqueue(stream).unwrap();
            runner.wakeup_handle().expect("Failed to get wakeup handle").wakeup().unwrap();

            let event = await_final_event(&receiver, Duration::from_secs(2))
                .expect("Error waiting for final event");
            assert_eq!(event, AudioStreamEvent::FinishedSuccessfully);

            let events_lock = audio_device.platform_audio_device.events.lock().unwrap();
            let device_events: Vec<PlaybackEvent> = events_lock.values().cloned().collect();
            assert_eq!(
                device_events,
                vec![
                    PlaybackEvent::SetVolume(VolumeMillibel::new(1_234)), // Done as part of device setup.
                    PlaybackEvent::Opened,
                    PlaybackEvent::BytesPlayed(vec![0, 1, 2], None),
                    PlaybackEvent::BytesPlayed(vec![3, 4, 5], None),
                    PlaybackEvent::BytesPlayed(vec![6, 7, 8], None),
                    PlaybackEvent::BytesPlayed(vec![9], None),
                ]
            )
        }

        #[test]
        fn plays_streams_in_sequence() {
            let (audio_device, mut runner) =
                setup_device_and_runner::<(), NoMetadataProviderImpl>();
            assert!(matches!(runner.api.playback_mode(), PlaybackMode::NonBlocking));
            runner.api.set_volume_millibel(&audio_device, VolumeMillibel::new(1_234)).unwrap();
            runner.start().expect("Failed to start playback thread");

            let (sender, receiver) = mpsc::channel();
            let asset: Arc<dyn AudioAsset> = Arc::new(FakeAudioAsset {
                id: AudioAssetId::new("asset-id"),
                bytes: vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
                asset_rate_bytes_per_second: PLAYBACK_RATE_BYTES_PER_SECOND,
                control_key_frames: BTreeSet::new(),
                data_format: None,
            });
            let stream_1 =
                AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), Arc::clone(&asset))
                    .set_priority(10)
                    .build()
                    .expect("Failed to build stream");
            let stream_2 = AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), asset)
                .set_priority(5)
                .set_overrun_behavior(crate::stream_behaviors::OverrunBehavior::PauseAndResume)
                .add_event_channel(sender)
                .build()
                .expect("Failed to build stream");

            runner.get_playback_queue().expect("Failed to get queue").enqueue(stream_1).unwrap();
            runner.get_playback_queue().expect("Failed to get queue").enqueue(stream_2).unwrap();

            runner.wakeup_handle().expect("Failed to get wakeup handle").wakeup().unwrap();

            let event = await_final_event(&receiver, Duration::from_secs(2))
                .expect("Error waiting for final event");
            assert_eq!(event, AudioStreamEvent::FinishedSuccessfully);

            let events_lock = audio_device.platform_audio_device.events.lock().unwrap();
            let device_events: Vec<PlaybackEvent> = events_lock.values().cloned().collect();
            assert_eq!(
                device_events,
                vec![
                    PlaybackEvent::SetVolume(VolumeMillibel::new(1_234)), // Done as part of device setup.
                    PlaybackEvent::Opened,
                    PlaybackEvent::BytesPlayed(vec![0, 1, 2], None),
                    PlaybackEvent::BytesPlayed(vec![3, 4, 5], None),
                    PlaybackEvent::BytesPlayed(vec![6, 7, 8], None),
                    PlaybackEvent::BytesPlayed(vec![9], None),
                    PlaybackEvent::BytesPlayed(vec![0, 1, 2], None),
                    PlaybackEvent::BytesPlayed(vec![3, 4, 5], None),
                    PlaybackEvent::BytesPlayed(vec![6, 7, 8], None),
                    PlaybackEvent::BytesPlayed(vec![9], None),
                ]
            )
        }

        #[test]
        fn plays_an_asset_with_control_key_frames() {
            let (audio_device, mut runner) =
                setup_device_and_runner::<(), NoMetadataProviderImpl>();
            assert!(matches!(runner.api.playback_mode(), PlaybackMode::NonBlocking));
            runner.api.set_volume_millibel(&audio_device, VolumeMillibel::new(1_234)).unwrap();
            runner.start().expect("Failed to start playback thread");

            let (sender, receiver) = mpsc::channel();
            let asset = Arc::new(FakeAudioAsset {
                id: AudioAssetId::new("asset-id"),
                bytes: vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
                asset_rate_bytes_per_second: PLAYBACK_RATE_BYTES_PER_SECOND,
                control_key_frames: BTreeSet::from([
                    AssetControlKeyFrame {
                        time_offset: Duration::from_millis(100),
                        spatialization: Some(Spatialization::Left),
                        volume: Some(VolumeMillibel::new(3_000)),
                    },
                    AssetControlKeyFrame {
                        time_offset: Duration::from_millis(700),
                        spatialization: Some(Spatialization::Right),
                        volume: Some(VolumeMillibel::new(6_000)),
                    },
                ]),
                data_format: None,
            });
            let stream = AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), asset)
                .add_event_channel(sender)
                .build()
                .expect("Failed to build stream");

            runner.get_playback_queue().expect("Failed to get queue").enqueue(stream).unwrap();

            runner.wakeup_handle().expect("Failed to get wakeup handle").wakeup().unwrap();

            let event = await_final_event(&receiver, Duration::from_secs(2))
                .expect("Error waiting for final event");
            assert_eq!(event, AudioStreamEvent::FinishedSuccessfully);

            let events_lock = audio_device.platform_audio_device.events.lock().unwrap();
            let device_events: Vec<PlaybackEvent> = events_lock.values().cloned().collect();
            assert_eq!(
                device_events,
                vec![
                    PlaybackEvent::SetVolume(VolumeMillibel::new(1_234)), // Done as part of device setup.
                    PlaybackEvent::Opened,
                    PlaybackEvent::BytesPlayed(vec![0, 1, 2], None),
                    PlaybackEvent::SetSpatialization(Spatialization::Left),
                    PlaybackEvent::SetVolume(VolumeMillibel::new(3_000)),
                    PlaybackEvent::BytesPlayed(vec![3, 4, 5], None),
                    PlaybackEvent::BytesPlayed(vec![6, 7, 8], None),
                    PlaybackEvent::SetSpatialization(Spatialization::Right),
                    PlaybackEvent::SetVolume(VolumeMillibel::new(6_000)),
                    PlaybackEvent::BytesPlayed(vec![9], None),
                ]
            )
        }

        #[test]
        fn plays_an_asset_with_metadata() {
            #[derive(Debug)]
            #[allow(dead_code)] // The field is used via the Debug trait.
            struct ProgressMetadata(f64);

            impl PlaybackMetadata for ProgressMetadata {
                fn new(_printable_stream_id: String, percentage_completed: f64) -> Self {
                    ProgressMetadata(percentage_completed)
                }
            }

            struct ProgressMetadataProvider {}
            impl PlaybackMetadataProvider<ProgressMetadata> for ProgressMetadataProvider {
                fn provide_metadata(
                    stream_metadata: crate::AudioStreamMetadata,
                ) -> Result<Option<ProgressMetadata>, Error> {
                    Ok(Some(ProgressMetadata(stream_metadata.stream_progress)))
                }
            }
            let (audio_device, mut runner) =
                setup_device_and_runner::<ProgressMetadata, ProgressMetadataProvider>();
            assert!(matches!(runner.api.playback_mode(), PlaybackMode::NonBlocking));
            runner.api.set_volume_millibel(&audio_device, VolumeMillibel::new(1_234)).unwrap();
            runner.start().expect("Failed to start playback thread");

            let (sender, receiver) = mpsc::channel();
            let asset = Arc::new(FakeAudioAsset {
                id: AudioAssetId::new("asset-id"),
                bytes: vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
                asset_rate_bytes_per_second: PLAYBACK_RATE_BYTES_PER_SECOND,
                control_key_frames: BTreeSet::new(),
                data_format: None,
            });
            let stream = AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), asset)
                .add_event_channel(sender)
                .build()
                .expect("Failed to build stream");

            runner.get_playback_queue().expect("Failed to get queue").enqueue(stream).unwrap();
            runner.wakeup_handle().expect("Failed to get wakeup handle").wakeup().unwrap();

            let event = await_final_event(&receiver, Duration::from_secs(2))
                .expect("Error waiting for final event");
            assert_eq!(event, AudioStreamEvent::FinishedSuccessfully);

            let events_lock = audio_device.platform_audio_device.events.lock().unwrap();
            let device_events: Vec<PlaybackEvent> = events_lock.values().cloned().collect();
            assert_eq!(
                device_events,
                vec![
                    PlaybackEvent::SetVolume(VolumeMillibel::new(1_234)), // Done as part of device setup.
                    PlaybackEvent::Opened,
                    PlaybackEvent::BytesPlayed(
                        vec![0, 1, 2],
                        Some("ProgressMetadata(0.0)".to_string())
                    ),
                    PlaybackEvent::BytesPlayed(
                        vec![3, 4, 5],
                        Some("ProgressMetadata(0.3)".to_string())
                    ),
                    PlaybackEvent::BytesPlayed(
                        vec![6, 7, 8],
                        Some("ProgressMetadata(0.6)".to_string())
                    ),
                    PlaybackEvent::BytesPlayed(vec![9], Some("ProgressMetadata(0.9)".to_string())),
                ]
            )
        }

        #[test]
        fn starts_and_stops_without_delay() {
            let (audio_device, mut runner) =
                setup_device_and_runner::<(), NoMetadataProviderImpl>();
            let (sender, receiver) = mpsc::channel();
            let asset = Arc::new(FakeAudioAsset {
                id: AudioAssetId::new("asset-id"),
                bytes: vec![10; PLAYBACK_RATE_BYTES_PER_SECOND as usize],
                asset_rate_bytes_per_second: PLAYBACK_RATE_BYTES_PER_SECOND,
                control_key_frames: BTreeSet::new(),
                data_format: None,
            });
            let stream = AudioStreamBuilder::new(audio_device.id.clone(), asset)
                .add_event_channel(sender)
                .build()
                .expect("Failed to build stream");

            let api_ref = Arc::clone(&runner.api);

            // References from test + runner-class.
            assert_eq!(Arc::strong_count(&api_ref), 2);

            let start_time = Instant::now();
            runner.start().expect("Failed to start playback thread");

            runner.get_playback_queue().expect("Failed to get queue").enqueue(stream).unwrap();
            runner.wakeup_handle().expect("Failed to get wakeup handle").wakeup().unwrap();

            // Asset is expected to take 1 second to play
            let event = await_final_event(&receiver, Duration::from_secs(2))
                .expect("Error waiting for final event");
            assert_eq!(event, AudioStreamEvent::FinishedSuccessfully);

            // API references:
            // - Test
            // - Runner-struct
            // - Runner playback-thread
            // - Chunk Player
            assert_eq!(Arc::strong_count(&api_ref), 4);

            runner.stop();

            // Asserting that thread completes within reasonable time currently validates that it
            // does the cancel + wakeup correctly.
            assert!(start_time.elapsed() < Duration::from_secs_f32(10.5));

            // Only reference remaining is the test-reference.
            assert_eq!(Arc::strong_count(&api_ref), 1);
        }
    }

    mod blocking_api {
        use super::*;
        use crate::testing::fake_blocking_api;
        use crate::testing::fake_blocking_api::FakeBlockingApi;

        fn setup_blocking_device_and_runner<
            PlatformPlaybackMetadata: PlaybackMetadata + Debug + Send + Sync + 'static,
            MetadataProvider: PlaybackMetadataProvider<PlatformPlaybackMetadata> + 'static,
        >() -> (
            Arc<AudioDevice<FakeAudioDevice>>,
            AudioPlaybackRunner<
                FakeAudioDevice,
                String,
                PlatformPlaybackMetadata,
                MetadataProvider,
            >,
        ) {
            let audio_device = Arc::new(AudioDevice::new(
                AudioDeviceId::new("audio-device"),
                FakeAudioDevice::new(),
            ));
            let runner = AudioPlaybackRunner::<
                FakeAudioDevice,
                String,
                PlatformPlaybackMetadata,
                MetadataProvider,
            >::new(
                Arc::new(FakeBlockingApi::new(fake_blocking_api::FakeApiConfig {
                    buffer_size_bytes: BUFFER_SIZE_BYTES,
                    playback_rate_bytes_per_second: PLAYBACK_RATE_BYTES_PER_SECOND,
                    pcm_format: audio::v2::PcmFormat::PcmFormatS16Le,
                })),
                Arc::clone(&audio_device),
                CancellationToken::new(),
                /* max_queue_size= */ 10,
                RunnerConfig {
                    non_blocking_poll_interval: Duration::ZERO,
                    thread_max_yield_period: Duration::from_secs(10),
                    fade_out_config: crate::FadeOutConfig {
                        fade_out_duration: Duration::from_millis(100),
                    },
                },
            )
            .expect("Error creating playback thread");

            (audio_device, runner)
        }

        #[test]
        fn plays_an_asset() {
            let (audio_device, mut runner) =
                setup_blocking_device_and_runner::<(), NoMetadataProviderImpl>();
            assert!(matches!(runner.api.playback_mode(), PlaybackMode::Blocking));
            runner.api.set_volume_millibel(&audio_device, VolumeMillibel::new(1_234)).unwrap();
            runner.start().expect("Failed to start playback thread");

            let (sender, receiver) = mpsc::channel();
            let asset = Arc::new(FakeAudioAsset {
                id: AudioAssetId::new("asset-id"),
                bytes: vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
                asset_rate_bytes_per_second: PLAYBACK_RATE_BYTES_PER_SECOND,
                control_key_frames: BTreeSet::new(),
                data_format: None,
            });
            let stream = AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), asset)
                .add_event_channel(sender)
                .build()
                .expect("Failed to build stream");

            runner.get_playback_queue().expect("Failed to get queue").enqueue(stream).unwrap();
            runner.wakeup_handle().expect("Failed to get wakeup handle").wakeup().unwrap();

            let event = await_final_event(&receiver, Duration::from_secs(2))
                .expect("Error waiting for final event");
            assert_eq!(event, AudioStreamEvent::FinishedSuccessfully);

            let events_lock = audio_device.platform_audio_device.events.lock().unwrap();
            let device_events: Vec<PlaybackEvent> = events_lock.values().cloned().collect();
            assert_eq!(
                device_events,
                vec![
                    PlaybackEvent::SetVolume(VolumeMillibel::new(1_234)), // Done as part of device setup.
                    PlaybackEvent::Opened,
                    PlaybackEvent::BytesPlayed(vec![0, 1, 2], None),
                    PlaybackEvent::BytesPlayed(vec![3, 4, 5], None),
                    PlaybackEvent::BytesPlayed(vec![6, 7, 8], None),
                    PlaybackEvent::BytesPlayed(vec![9], None),
                ]
            )
        }

        #[test]
        fn plays_an_asset_with_control_key_frames_and_blocking_api() {
            let (audio_device, mut runner) =
                setup_blocking_device_and_runner::<(), NoMetadataProviderImpl>();
            assert!(matches!(runner.api.playback_mode(), PlaybackMode::Blocking));
            runner.api.set_volume_millibel(&audio_device, VolumeMillibel::new(1_234)).unwrap();
            runner.start().expect("Failed to start playback thread");

            let (sender, receiver) = mpsc::channel();
            let asset = Arc::new(FakeAudioAsset {
                id: AudioAssetId::new("asset-id"),
                bytes: vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
                asset_rate_bytes_per_second: PLAYBACK_RATE_BYTES_PER_SECOND,
                control_key_frames: BTreeSet::from([
                    AssetControlKeyFrame {
                        time_offset: Duration::from_millis(100),
                        spatialization: Some(Spatialization::Left),
                        volume: Some(VolumeMillibel::new(3_000)),
                    },
                    AssetControlKeyFrame {
                        time_offset: Duration::from_millis(700),
                        spatialization: Some(Spatialization::Right),
                        volume: Some(VolumeMillibel::new(6_000)),
                    },
                ]),
                data_format: None,
            });
            let stream = AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), asset)
                .add_event_channel(sender)
                .build()
                .expect("Failed to build stream");

            runner.get_playback_queue().expect("Failed to get queue").enqueue(stream).unwrap();
            runner.wakeup_handle().expect("Failed to get wakeup handle").wakeup().unwrap();

            let event = await_final_event(&receiver, Duration::from_secs(2))
                .expect("Error waiting for final event");
            assert_eq!(event, AudioStreamEvent::FinishedSuccessfully);

            let events_lock = audio_device.platform_audio_device.events.lock().unwrap();
            let device_events: Vec<PlaybackEvent> = events_lock.values().cloned().collect();
            assert_eq!(
                device_events,
                vec![
                    PlaybackEvent::SetVolume(VolumeMillibel::new(1_234)), // Done as part of device setup.
                    PlaybackEvent::Opened,
                    PlaybackEvent::BytesPlayed(vec![0, 1, 2], None),
                    PlaybackEvent::SetSpatialization(Spatialization::Left),
                    PlaybackEvent::SetVolume(VolumeMillibel::new(3_000)),
                    PlaybackEvent::BytesPlayed(vec![3, 4, 5], None),
                    PlaybackEvent::BytesPlayed(vec![6, 7, 8], None),
                    PlaybackEvent::SetSpatialization(Spatialization::Right),
                    PlaybackEvent::SetVolume(VolumeMillibel::new(6_000)),
                    PlaybackEvent::BytesPlayed(vec![9], None),
                ]
            )
        }

        #[test]
        fn plays_an_asset_with_metadata() {
            #[derive(Debug)]
            #[allow(dead_code)] // The field is used via the Debug trait.
            struct ProgressMetadata(f64);

            struct ProgressMetadataProvider {}
            impl PlaybackMetadataProvider<ProgressMetadata> for ProgressMetadataProvider {
                fn provide_metadata(
                    stream_metadata: crate::AudioStreamMetadata,
                ) -> Result<Option<ProgressMetadata>, Error> {
                    Ok(Some(ProgressMetadata(stream_metadata.stream_progress)))
                }
            }

            impl PlaybackMetadata for ProgressMetadata {
                fn new(_printable_stream_id: String, percentage_completed: f64) -> Self {
                    ProgressMetadata(percentage_completed)
                }
            }
            let (audio_device, mut runner) =
                setup_blocking_device_and_runner::<ProgressMetadata, ProgressMetadataProvider>();
            assert!(matches!(runner.api.playback_mode(), PlaybackMode::Blocking));
            runner.api.set_volume_millibel(&audio_device, VolumeMillibel::new(1_234)).unwrap();
            runner.start().expect("Failed to start playback thread");

            let (sender, receiver) = mpsc::channel();
            let asset = Arc::new(FakeAudioAsset {
                id: AudioAssetId::new("asset-id"),
                bytes: vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
                asset_rate_bytes_per_second: PLAYBACK_RATE_BYTES_PER_SECOND,
                control_key_frames: BTreeSet::new(),
                data_format: None,
            });
            let stream = AudioStreamBuilder::new(AudioDeviceId::new("audio-device"), asset)
                .add_event_channel(sender)
                .build()
                .expect("Failed to build stream");

            runner.get_playback_queue().expect("Failed to get queue").enqueue(stream).unwrap();
            runner.wakeup_handle().expect("Failed to get wakeup handle").wakeup().unwrap();

            let event = await_final_event(&receiver, Duration::from_secs(2))
                .expect("Error waiting for final event");
            assert_eq!(event, AudioStreamEvent::FinishedSuccessfully);

            let events_lock = audio_device.platform_audio_device.events.lock().unwrap();
            let device_events: Vec<PlaybackEvent> = events_lock.values().cloned().collect();
            assert_eq!(
                device_events,
                vec![
                    PlaybackEvent::SetVolume(VolumeMillibel::new(1_234)), // Done as part of device setup.
                    PlaybackEvent::Opened,
                    PlaybackEvent::BytesPlayed(
                        vec![0, 1, 2],
                        Some("ProgressMetadata(0.0)".to_string())
                    ),
                    PlaybackEvent::BytesPlayed(
                        vec![3, 4, 5],
                        Some("ProgressMetadata(0.3)".to_string())
                    ),
                    PlaybackEvent::BytesPlayed(
                        vec![6, 7, 8],
                        Some("ProgressMetadata(0.6)".to_string())
                    ),
                    PlaybackEvent::BytesPlayed(vec![9], Some("ProgressMetadata(0.9)".to_string())),
                ]
            )
        }

        #[test]
        fn starts_and_stops_without_delay() {
            let (audio_device, mut runner) =
                setup_blocking_device_and_runner::<(), NoMetadataProviderImpl>();
            let (sender, receiver) = mpsc::channel();
            let asset = Arc::new(FakeAudioAsset {
                id: AudioAssetId::new("asset-id"),
                bytes: vec![10; PLAYBACK_RATE_BYTES_PER_SECOND as usize],
                asset_rate_bytes_per_second: PLAYBACK_RATE_BYTES_PER_SECOND,
                control_key_frames: BTreeSet::new(),
                data_format: None,
            });
            let stream = AudioStreamBuilder::new(audio_device.id.clone(), asset)
                .add_event_channel(sender)
                .build()
                .expect("Failed to build stream");

            let api_ref = Arc::clone(&runner.api);

            // References from test + runner-class.
            assert_eq!(Arc::strong_count(&api_ref), 2);

            let start_time = Instant::now();
            runner.start().expect("Failed to start playback thread");

            runner.get_playback_queue().expect("Failed to get queue").enqueue(stream).unwrap();
            runner.wakeup_handle().expect("Failed to get wakeup handle").wakeup().unwrap();

            // Asset is expected to take 1 second to play
            let event = await_final_event(&receiver, Duration::from_secs(2))
                .expect("Error waiting for final event");
            assert_eq!(event, AudioStreamEvent::FinishedSuccessfully);

            // API references:
            // - Test
            // - Runner-struct
            // - Runner playback-thread
            // - Chunk Player
            // - Control KeyFrames Thread
            assert_eq!(Arc::strong_count(&api_ref), 5);

            runner.stop();

            // Asserting that thread completes within reasonable time currently validates that it
            // does the cancel + wakeup correctly.
            assert!(start_time.elapsed() < Duration::from_secs_f32(10.5));

            // Only reference remaining is the test-reference.
            assert_eq!(Arc::strong_count(&api_ref), 1);
        }

        #[test]
        fn blocking_player_skips_sending_keyframes_if_overrides_unchanged() {
            let (audio_device, mut runner) =
                setup_blocking_device_and_runner::<(), NoMetadataProviderImpl>();
            runner.start().expect("Failed to start playback thread");

            let (stream_event_sender, stream_event_receiver) = mpsc::channel();

            // Define keyframes that would apply if not for overrides
            let kf1_time = Duration::from_millis(100); // During first chunk
            let kf1_vol = VolumeMillibel::new(500);
            let kf1_spat = Spatialization::Center;

            // During second chunk (chunk duration is 300ms)
            let kf2_time = Duration::from_millis(400);
            let kf2_vol = VolumeMillibel::new(600);
            let kf2_spat = Spatialization::Right;

            let asset_bytes = vec![0, 1, 2, 3, 4, 5]; // Two chunks for BUFFER_SIZE_BYTES = 3
            let asset = Arc::new(FakeAudioAsset {
                id: AudioAssetId::new("asset-override-skip-test"),
                bytes: asset_bytes.clone(),
                asset_rate_bytes_per_second: PLAYBACK_RATE_BYTES_PER_SECOND, // 10 bytes/sec
                control_key_frames: BTreeSet::from([
                    AssetControlKeyFrame {
                        time_offset: kf1_time,
                        volume: Some(kf1_vol),
                        spatialization: Some(kf1_spat),
                    },
                    AssetControlKeyFrame {
                        time_offset: kf2_time,
                        volume: Some(kf2_vol),
                        spatialization: Some(kf2_spat),
                    },
                ]),
                data_format: None,
            });

            let override_vol = VolumeMillibel::new(1000);
            let override_spat = Spatialization::Left;

            let stream = AudioStreamBuilder::new(audio_device.id.clone(), asset)
                .add_event_channel(stream_event_sender)
                .override_volume(override_vol)
                .override_spatialization(override_spat)
                .build()
                .expect("Failed to build stream");

            let queue = runner.get_playback_queue().unwrap();
            queue.enqueue(stream).unwrap();
            runner.wakeup_handle().unwrap().wakeup().unwrap();

            // Wait for the entire stream to be processed
            await_final_event(&stream_event_receiver, Duration::from_secs(3))
                .expect("Stream did not finish processing");

            let all_device_events: Vec<PlaybackEvent> = audio_device
                .platform_audio_device
                .events
                .lock()
                .unwrap()
                .values()
                .cloned()
                .collect();

            // Assert that the override volume and spatialization were set.
            // Due to the control thread's loop, they might be set multiple times
            // (once per chunk effectively).
            assert!(
                all_device_events.contains(&PlaybackEvent::SetVolume(override_vol)),
                "Override volume was not set"
            );
            assert!(
                all_device_events.contains(&PlaybackEvent::SetSpatialization(override_spat)),
                "Override spatialization was not set"
            );

            // CRITICAL CHECK: Assert that the asset's internal keyframes (kf1_vol, kf2_vol, etc.)
            // were NEVER applied because the overrides took precedence, and for the second chunk,
            // the keyframes weren't even sent to the control thread due to unchanged overrides.
            assert!(
                !all_device_events.contains(&PlaybackEvent::SetVolume(kf1_vol)),
                "Asset keyframe 1 volume should not have been applied"
            );
            assert!(
                !all_device_events.contains(&PlaybackEvent::SetSpatialization(kf1_spat)),
                "Asset keyframe 1 spatialization should not have been applied"
            );
            assert!(
                !all_device_events.contains(&PlaybackEvent::SetVolume(kf2_vol)),
                "Asset keyframe 2 volume should not have been applied"
            );
            assert!(
                !all_device_events.contains(&PlaybackEvent::SetSpatialization(kf2_spat)),
                "Asset keyframe 2 spatialization should not have been applied"
            );

            // Verify that both chunks of bytes were played
            let bytes_played_events_count = all_device_events
                .iter()
                .filter(|event| matches!(event, PlaybackEvent::BytesPlayed(_, _)))
                .count();
            assert_eq!(bytes_played_events_count, 2, "Expected two BytesPlayed events.");
        }
    }
}
