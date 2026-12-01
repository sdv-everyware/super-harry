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

use har_monitoring::har_performance_monitor::HarPerformanceMonitor;
use har_platform_api::audio::v2::audio_api::{BaseAudioDevice, PlaybackMetadata};
use har_platform_api::audio::v2::AudioApi;
use har_platform_api::audio::v2::AudioDeviceId;
use har_platform_api::audio::v2::PlaybackMode;
use har_platform_api::error::Error;
use log::info;
use log::warn;
use std::collections::HashMap;
use std::fmt;
use std::fmt::Debug;
use std::marker::PhantomData;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering as AtomicOrdering;
use std::sync::Arc;
use std::sync::Once;
use std::sync::RwLock;
use std::time::Duration;

use crate::assets::AudioAsset;
use crate::assets::AudioAssetId;
use crate::metadata::metadata_provider::AudioMetadataProvider;
use crate::metadata::playback_metadata_provider::PlaybackMetadataProvider;
use crate::playback::health::PlaybackRunnerHealth;
use crate::playback::playback_queue::EnqueueResult;
use crate::playback::playback_runner::AudioPlaybackRunner;
use crate::playback::playback_runner::FadeOutConfig;
use crate::playback::RunnerConfig;
use crate::stream::stream_builder::AudioStreamBuilder;
use crate::stream::stream_controller::AudioStreamController;
use crate::stream::AudioStream;
use crate::stream_behaviors::AudioStreamBehaviors;
use crate::utils::cancellation_token::CancellationToken;

static AUDIO_MANAGER_INITIALIZED: AtomicBool = AtomicBool::new(false);
static AUDIO_HAS_PLAYED: Once = Once::new();

/// Configuration options for the `AudioManager`.
pub struct AudioManagerConfig {
    /// After a buffer is sent to an audio device, the playback thread will poll, waiting for data
    /// to be digested. This controls the interval for the poll, which defines the frequency
    /// mixer controls can be executed.
    pub poll_interval: Option<Duration>,

    /// The maximum size of each playback queue. If more streams are scheduled than this
    /// the lowest priority stream in the Queue will be dropped.
    pub playback_queue_size: u8,

    /// When a thread has no playback, it yields until there is data to play.
    /// For health monitoring of the playback threads, a maximum yielding period is defined
    /// at which point the thread wakes up, verifies it's still active, there's no pending playback
    /// and then returns to yielding pending data.
    pub thread_max_yield_period: Duration,

    /// When a stream is interrupted it will (if circumstances allow) enter a "fade out" sequence
    /// rather than abruptly being cancelled. During fade out the stream will continue playing while
    /// volume is gradually decreased. This field configures properties of fade out.
    pub default_fade_out_config: FadeOutConfig,
}

/// Health report containing playback runner health metrics for all active audio devices.
#[derive(Debug)]
pub struct AudioManagerHealthReport {
    /// List of audio device IDs mapped to their corresponding playback runner health metrics.
    pub thread_health: Vec<(AudioDeviceId, Arc<PlaybackRunnerHealth>)>,
}

/// Result of the play function.
pub enum PlaybackResult {
    /// The stream was enqueued successfully, meaning it's either playing or pending playback.
    ScheduledOrPlaying(AudioStreamController),

    /// The stream was discarded due to prioritization.
    Discarded,
}

/// The audio manager, which handles the playback of audio.
pub struct AudioManager<
    PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
    FlushCompletionToken: Debug + 'static,
    PlatformPlaybackMetadata: PlaybackMetadata + Debug + 'static,
    PerformanceMonitor: HarPerformanceMonitor + 'static,
    MetadataProvider: PlaybackMetadataProvider<PlatformPlaybackMetadata> + 'static =
        AudioMetadataProvider,
> {
    api: Arc<dyn AudioApi<PlatformAudioDevice, FlushCompletionToken, PlatformPlaybackMetadata>>,
    config: AudioManagerConfig,
    cancellation_token: CancellationToken,
    playback_runners: RwLock<
        HashMap<
            AudioDeviceId,
            AudioPlaybackRunner<
                PlatformAudioDevice,
                FlushCompletionToken,
                PlatformPlaybackMetadata,
                MetadataProvider,
            >,
        >,
    >,
    assets: RwLock<HashMap<AudioAssetId, Arc<dyn AudioAsset>>>,
    performance_monitor: Option<PerformanceMonitor>,
    _metadata_provider: PhantomData<MetadataProvider>,
}

impl<
        PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
        FlushCompletionToken: Debug + 'static,
        PlatformPlaybackMetadata: PlaybackMetadata + Debug + 'static,
        PerformanceMonitor: HarPerformanceMonitor + 'static,
        MetadataProvider: PlaybackMetadataProvider<PlatformPlaybackMetadata> + 'static,
    >
    AudioManager<
        PlatformAudioDevice,
        FlushCompletionToken,
        PlatformPlaybackMetadata,
        PerformanceMonitor,
        MetadataProvider,
    >
{
    /// Creates a new audio manager.
    pub fn new(
        api: Arc<dyn AudioApi<PlatformAudioDevice, FlushCompletionToken, PlatformPlaybackMetadata>>,
        config: AudioManagerConfig,
        performance_monitor: Option<PerformanceMonitor>,
    ) -> Result<Self, Error> {
        if AUDIO_MANAGER_INITIALIZED.load(AtomicOrdering::Relaxed) {
            // There is technically no restrictions on having multiple instances of the audio
            // manager, but it is not designed or intended to be used as such, and there will be
            // resource contention issues if different instances interact with the same audio
            // device and API instance.
            warn!("AudioManager was initialized more than once, proceed with caution");
        }
        AUDIO_MANAGER_INITIALIZED.store(true, AtomicOrdering::Relaxed);
        if matches!(api.playback_mode(), PlaybackMode::NonBlocking)
            && config.poll_interval.is_none()
        {
            return Err(Error::from(
                "Audio manager config requires poll_interval for NonBlocking API playback",
            ));
        }
        Ok(AudioManager {
            api,
            config,
            cancellation_token: CancellationToken::new(),
            playback_runners: RwLock::new(HashMap::new()),
            assets: RwLock::new(HashMap::new()),
            performance_monitor,
            _metadata_provider: PhantomData,
        })
    }

    /// Adds an asset to the manager.
    #[deprecated(note = "Prefer add_or_replace_asset instead, allowing runtime asset management")]
    pub fn add_asset(&mut self, asset: Box<dyn AudioAsset>) -> Result<AudioAssetId, Error> {
        self.add_or_replace_asset(Arc::from(asset))
    }

    /// Adds an asset to the manager.
    /// Note: Replaced assets will not affect currently playing stream, but any new stream will
    /// use the new asset
    pub fn add_or_replace_asset(&self, asset: Arc<dyn AudioAsset>) -> Result<AudioAssetId, Error> {
        let mut assets_lock = self.assets.write()?;
        let asset_id = asset.id();
        if assets_lock.contains_key(&asset_id) {
            info!("Asset {:?} was already loaded, replacing the asset.", &asset_id);
        }
        assets_lock.insert(asset_id.clone(), asset);
        Ok(asset_id)
    }

    /// Drops the asset reference from the manager.
    /// Note: Dropping assets will not affect currently playing streams, the actual memory reference
    /// of the asset will be dropped once the final stream referencing it is finished.
    pub fn drop_asset(&self, asset_id: &AudioAssetId) -> Result<bool, Error> {
        let mut assets_lock = self.assets.write()?;
        Ok(assets_lock.remove(asset_id).is_some())
    }

    /// Returns a reference to the underlying AudioApi.
    pub fn api(
        &self,
    ) -> &Arc<dyn AudioApi<PlatformAudioDevice, FlushCompletionToken, PlatformPlaybackMetadata>>
    {
        &self.api
    }

    /// Starts playback thread for a given device.
    pub fn start_device(&self, device_id: &AudioDeviceId) -> Result<AudioDeviceId, Error> {
        let mut playback_runners_lock = self.playback_runners.write()?;
        if playback_runners_lock.contains_key(device_id) {
            return Err(Error::from(format!(
                "Device {:?} already has an active playback thread",
                device_id
            )));
        }
        let Some(device) = self.api.get_audio_device(device_id)? else {
            return Err(Error::from(format!("Unable to find device {:?}", device_id)));
        };
        let device_id = device.id.clone();
        let mut playback_runner = AudioPlaybackRunner::new(
            Arc::clone(&self.api),
            device,
            self.cancellation_token.clone(),
            self.config.playback_queue_size,
            RunnerConfig {
                non_blocking_poll_interval: self.config.poll_interval.unwrap_or(Duration::ZERO),
                thread_max_yield_period: self.config.thread_max_yield_period,
                fade_out_config: self.config.default_fade_out_config.clone(),
            },
        )?;
        playback_runner.start()?;
        playback_runners_lock.insert(device_id.clone(), playback_runner);
        Ok(device_id)
    }

    /// Stops the playback thread for the given device.
    ///
    /// Note: This function blocks until resources are cleaned up for the thread (e.g. sub-threads
    /// are fully terminated).
    pub fn stop_device(&self, device_id: &AudioDeviceId) -> Result<(), Error> {
        let mut playback_runners_lock = self.playback_runners.write()?;
        let Some(runner) = playback_runners_lock.remove(device_id) else {
            return Err(Error::from(format!(
                "Could not find thread for audio device {:?}",
                device_id
            )));
        };
        runner.stop();
        Ok(())
    }

    /// Creates a new stream builder with default behaviors.
    pub fn new_stream_builder(
        &self,
        device_id: AudioDeviceId,
        asset_id: AudioAssetId,
    ) -> Result<AudioStreamBuilder, Error> {
        self.new_stream_builder_with_behaviors(device_id, asset_id, AudioStreamBehaviors::default())
    }

    /// Creates a new stream builder with pre-specified behaviors.
    pub fn new_stream_builder_with_behaviors(
        &self,
        device_id: AudioDeviceId,
        asset_id: AudioAssetId,
        stream_behaviors: AudioStreamBehaviors,
    ) -> Result<AudioStreamBuilder, Error> {
        let playback_runners_lock = self.playback_runners.read()?;
        if !playback_runners_lock.contains_key(&device_id) {
            return Err(Error::from(format!("Unable to find device {:?}", device_id)));
        }
        let assets_lock = self.assets.read()?;
        let asset = Arc::clone(
            assets_lock
                .get(&asset_id)
                .ok_or(Error::from(format!("Unable to find asset {:?}", asset_id)))?,
        );
        Ok(AudioStreamBuilder::with_behaviors(device_id, asset, stream_behaviors))
    }

    /// Plays a chime on specified device with given behaviors.
    /// It's recommended to use the StreamBuilder structure to construct the stream.
    pub fn play(&self, stream: AudioStream) -> Result<PlaybackResult, Error> {
        let stream_id = stream.id().clone();
        let playback_runners_lock = self.playback_runners.read()?;
        let Some(playback_runner) = playback_runners_lock.get(&stream_id.device_id) else {
            return Err(Error::from(format!("Unable to play stream {:?}", &stream_id)));
        };
        let queue = Arc::clone(&playback_runner.get_playback_queue()?);
        match queue.enqueue(stream)? {
            EnqueueResult::Enqueued => {
                AUDIO_HAS_PLAYED.call_once(|| {
                    if let Some(performance_monitor) = &self.performance_monitor {
                        log::info!(
                            "First audio playback at {} ms",
                            performance_monitor.get_elapsed().as_millis()
                        );
                    } else {
                        log::info!("First audio playback");
                    }
                });
                playback_runner.wakeup_handle()?.wakeup()?;
                Ok(PlaybackResult::ScheduledOrPlaying(AudioStreamController::new(
                    playback_runner.wakeup_handle()?,
                    queue,
                    stream_id,
                )?))
            }
            EnqueueResult::Discarded => Ok(PlaybackResult::Discarded),
        }
    }

    /// Gets a list of available audio device IDs.
    pub fn available_devices(&self) -> Result<Vec<AudioDeviceId>, Error> {
        let playback_runners_lock = self.playback_runners.read()?;
        Ok(playback_runners_lock.keys().cloned().collect())
    }

    /// Returns a report of health data for the Audio Manager.
    pub fn get_health_report(&self) -> Result<AudioManagerHealthReport, Error> {
        let playback_runners_lock = self.playback_runners.read()?;
        Ok(AudioManagerHealthReport {
            thread_health: playback_runners_lock
                .iter()
                .map(|(device_id, thread)| (device_id.clone(), thread.thread_health()))
                .collect(),
        })
    }
}

impl<
        PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
        FlushCompletionToken: Debug + 'static,
        PlatformPlaybackMetadata: PlaybackMetadata + Debug + 'static,
        PerformanceMonitor: HarPerformanceMonitor + 'static,
        MetadataProvider: PlaybackMetadataProvider<PlatformPlaybackMetadata> + 'static,
    > Debug
    for AudioManager<
        PlatformAudioDevice,
        FlushCompletionToken,
        PlatformPlaybackMetadata,
        PerformanceMonitor,
        MetadataProvider,
    >
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let stringified_assets = self
            .assets
            .read()
            .map(|assets| {
                assets
                    .values()
                    .map(|asset| {
                        format!(
                            "{:?} - Duration: {:?}",
                            asset.id(),
                            asset.asset_length().unwrap_or(Duration::ZERO)
                        )
                    })
                    .collect::<Vec<String>>()
            })
            .unwrap_or(vec![String::from("ERROR READING ASSETS")]);

        let playback_runners_string = self
            .playback_runners
            .read()
            .map(|playback_runners_lock| format!("{:?}", playback_runners_lock.values()))
            .unwrap_or("ERROR READING RUNNERS".to_string());

        f.debug_struct("AudioManager")
            .field("available_assets", &stringified_assets)
            .field("playback_runners", &playback_runners_string)
            .finish_non_exhaustive()
    }
}

impl<
        S: BaseAudioDevice + Debug + Send + Sync,
        T: Debug,
        U: PlaybackMetadata + Debug,
        V: HarPerformanceMonitor + 'static,
        W: PlaybackMetadataProvider<U>,
    > Drop for AudioManager<S, T, U, V, W>
{
    fn drop(&mut self) {
        self.cancellation_token.cancel();
    }
}

#[cfg(test)]
mod tests {

    use std::collections::BTreeSet;

    use super::*;
    use crate::metadata::no_metadata_provider_impl::NoMetadataProviderImpl;
    use crate::stream::stream_events::AudioStreamEvent;
    use crate::testing::fake_audio_asset::FakeAudioAsset;
    use crate::testing::fake_audio_device::{FakeAudioDevice, FakePlaybackMetadata};
    use crate::testing::fake_blocking_api;
    use crate::testing::fake_blocking_api::FakeBlockingApi;
    use har_monitoring::default_performance_monitor::DefaultPerformanceMonitor;
    use har_platform_api::audio::v2::PcmFormat;

    // Helper to set up AudioManager and a device for tests
    fn setup_audio_manager_with_device(
        device_id_str: &str,
        api_buffer_size_bytes: usize,
        api_playback_rate_bytes_per_second: f64,
    ) -> (
        AudioManager<
            FakeAudioDevice,
            String,
            FakePlaybackMetadata,
            Arc<DefaultPerformanceMonitor>,
            NoMetadataProviderImpl,
        >,
        AudioDeviceId,
    ) {
        let audio_device_id = AudioDeviceId::new(device_id_str);
        let api_config = fake_blocking_api::FakeApiConfig {
            buffer_size_bytes: api_buffer_size_bytes as u32,
            playback_rate_bytes_per_second: api_playback_rate_bytes_per_second,
            pcm_format: PcmFormat::PcmFormatS16Le,
        };
        let api = Arc::new(FakeBlockingApi::<FakePlaybackMetadata>::with_audio_devices(
            api_config,
            vec![(audio_device_id.clone(), FakeAudioDevice::new())],
        ));

        let audio_manager = AudioManager::new(
            api.clone(),
            AudioManagerConfig {
                poll_interval: None, // For blocking API
                playback_queue_size: 10,
                thread_max_yield_period: Duration::from_millis(100), // Shorter for tests
                default_fade_out_config: FadeOutConfig {
                    fade_out_duration: Duration::from_millis(20), // Shorter for tests
                },
            },
            None,
        )
        .expect("Error creating audio_manager");
        audio_manager.start_device(&audio_device_id).expect("Error starting audio device");
        (audio_manager, audio_device_id)
    }

    // Helper to create an asset with a specific duration
    fn create_asset_with_duration(
        asset_id_str: &str,
        duration: Duration,
        playback_rate_bytes_per_second: f64,
    ) -> (Arc<FakeAudioAsset>, AudioAssetId) {
        let asset_id = AudioAssetId::new(asset_id_str);
        let num_bytes = (duration.as_secs_f64() * playback_rate_bytes_per_second).ceil() as usize;
        let data = vec![0u8; num_bytes];

        let asset = Arc::new(FakeAudioAsset {
            id: asset_id.clone(),
            bytes: data,
            asset_rate_bytes_per_second: playback_rate_bytes_per_second,
            data_format: None,
            control_key_frames: BTreeSet::new(),
        });

        (asset, asset_id)
    }
    #[test]
    fn test_new_audio_manager_invalid_config() {
        let api = Arc::new(crate::testing::fake_non_blocking_api::FakeNonBlockingApi::<
            FakePlaybackMetadata,
        >::new(crate::testing::fake_non_blocking_api::FakeApiConfig {
            buffer_size_bytes: 1,
            playback_rate_bytes_per_second: 2.0,
            pcm_format: PcmFormat::PcmFormatS16Le,
        }));
        let config = AudioManagerConfig {
            poll_interval: None, // Invalid for non-blocking API
            playback_queue_size: 10,
            thread_max_yield_period: Duration::from_secs(30),
            default_fade_out_config: FadeOutConfig {
                fade_out_duration: Duration::from_millis(200),
            },
        };
        let result: Result<
            AudioManager<
                FakeAudioDevice,
                String,
                FakePlaybackMetadata,
                Arc<DefaultPerformanceMonitor>,
                NoMetadataProviderImpl,
            >,
            Error,
        > = AudioManager::new(api, config, None);
        assert!(result.is_err());
    }

    #[test]
    fn test_start_device_already_started() {
        let (audio_manager, device_id) = setup_audio_manager_with_device("dev1", 1024, 48000.0);
        let result = audio_manager.start_device(&device_id);
        assert!(result.is_err());
    }

    #[test]
    fn test_stop_device_not_started() {
        let (audio_manager, _) = setup_audio_manager_with_device("dev1", 1024, 48000.0);
        let device_id = AudioDeviceId::new("non_existent_device");
        let result = audio_manager.stop_device(&device_id);
        assert!(result.is_err());
    }

    #[test]
    fn test_get_health_report() {
        let (audio_manager, device_id) = setup_audio_manager_with_device("dev1", 1024, 48000.0);
        let report = audio_manager.get_health_report().unwrap();
        assert_eq!(report.thread_health.len(), 1);
        assert_eq!(report.thread_health[0].0, device_id);
    }

    #[test]
    fn new_stream_builder_returns_new_stream_if_device_and_asset_exists() {
        let audio_device_id = AudioDeviceId::new("audio-device");

        let api = Arc::new(FakeBlockingApi::<FakePlaybackMetadata>::with_audio_devices(
            fake_blocking_api::FakeApiConfig {
                buffer_size_bytes: 1,
                playback_rate_bytes_per_second: 2.0,
                pcm_format: PcmFormat::PcmFormatS16Le,
            },
            vec![(audio_device_id.clone(), FakeAudioDevice::new())],
        ));

        let audio_manager: AudioManager<
            FakeAudioDevice,
            String,
            FakePlaybackMetadata,
            Arc<DefaultPerformanceMonitor>,
            NoMetadataProviderImpl,
        > = AudioManager::new(
            api,
            AudioManagerConfig {
                poll_interval: None,
                playback_queue_size: 10,
                thread_max_yield_period: Duration::from_secs(30),
                default_fade_out_config: FadeOutConfig {
                    fade_out_duration: Duration::from_millis(200),
                },
            },
            None,
        )
        .expect("Error creating audio_manager");
        audio_manager.start_device(&audio_device_id).expect("Error starting audio device");

        let asset = FakeAudioAsset::with_any_data();
        let asset_id = asset.id.clone();
        audio_manager
            .add_or_replace_asset(Arc::new(asset))
            .expect("Error adding asset to asset manager");

        assert_eq!(
            audio_manager
                .new_stream_builder(
                    AudioDeviceId::new("non-existing-audio-device"),
                    asset_id.clone()
                )
                .err(),
            Some(Error::from("Unable to find device AudioDeviceId(\"non-existing-audio-device\")"))
        );

        assert_eq!(
            audio_manager
                .new_stream_builder(
                    audio_device_id.clone(),
                    AudioAssetId::new("non-existing-asset-id")
                )
                .err(),
            Some(Error::from("Unable to find asset AudioAssetId(\"non-existing-asset-id\")"))
        );

        assert!(audio_manager
            .new_stream_builder(audio_device_id.clone(), asset_id.clone())
            .is_ok());
    }

    #[test]
    fn asset_management_adds_and_removes_assets() {
        let audio_device_id = AudioDeviceId::new("audio-device");

        let api = Arc::new(FakeBlockingApi::<FakePlaybackMetadata>::with_audio_devices(
            fake_blocking_api::FakeApiConfig {
                buffer_size_bytes: 1,
                playback_rate_bytes_per_second: 2.0,
                pcm_format: PcmFormat::PcmFormatS16Le,
            },
            vec![(audio_device_id.clone(), FakeAudioDevice::new())],
        ));

        let audio_manager: AudioManager<
            FakeAudioDevice,
            String,
            FakePlaybackMetadata,
            Arc<DefaultPerformanceMonitor>,
            NoMetadataProviderImpl,
        > = AudioManager::new(
            api,
            AudioManagerConfig {
                poll_interval: None,
                playback_queue_size: 10,
                thread_max_yield_period: Duration::from_secs(30),
                default_fade_out_config: FadeOutConfig {
                    fade_out_duration: Duration::from_millis(200),
                },
            },
            None,
        )
        .expect("Error creating audio_manager");
        audio_manager.start_device(&audio_device_id).expect("Error starting audio device");

        let asset = FakeAudioAsset::with_any_data();
        let asset_id = asset.id.clone();

        assert!(audio_manager
            .new_stream_builder(audio_device_id.clone(), asset_id.clone())
            .is_err());

        audio_manager
            .add_or_replace_asset(Arc::new(asset))
            .expect("Error adding asset to asset manager");

        assert!(audio_manager
            .new_stream_builder(audio_device_id.clone(), asset_id.clone())
            .is_ok());

        audio_manager.drop_asset(&asset_id).expect("Error occurred removing asset");

        assert!(audio_manager
            .new_stream_builder(audio_device_id.clone(), asset_id.clone())
            .is_err());
    }

    #[test]
    fn starts_and_stops_audio_devices() -> Result<(), Error> {
        let audio_device_id_one = AudioDeviceId::new("audio-device-one");
        let audio_device_id_two = AudioDeviceId::new("audio-device-two");

        let api = Arc::new(FakeBlockingApi::<FakePlaybackMetadata>::with_audio_devices(
            fake_blocking_api::FakeApiConfig {
                buffer_size_bytes: 1,
                playback_rate_bytes_per_second: 1_000.0,
                pcm_format: PcmFormat::PcmFormatS16Le,
            },
            vec![
                (audio_device_id_one.clone(), FakeAudioDevice::new()),
                (audio_device_id_two.clone(), FakeAudioDevice::new()),
            ],
        ));

        let audio_manager: AudioManager<
            FakeAudioDevice,
            String,
            FakePlaybackMetadata,
            Arc<DefaultPerformanceMonitor>,
            NoMetadataProviderImpl,
        > = AudioManager::new(
            api.clone(),
            AudioManagerConfig {
                poll_interval: None,
                playback_queue_size: 10,
                thread_max_yield_period: Duration::from_secs(30),
                default_fade_out_config: FadeOutConfig {
                    fade_out_duration: Duration::from_millis(200),
                },
            },
            None,
        )?;
        let asset = FakeAudioAsset::with_any_data();
        let asset_id = asset.id.clone();
        audio_manager.add_or_replace_asset(Arc::new(asset))?;

        // API references:
        // - This test
        // - Audio Manager
        assert_eq!(Arc::strong_count(&api), 2);

        audio_manager.start_device(&audio_device_id_one)?;
        audio_manager.start_device(&audio_device_id_two)?;

        // Playing audio on each device to guarantee playback threads are fully started.
        let PlaybackResult::ScheduledOrPlaying(controller_one) = audio_manager.play(
            audio_manager
                .new_stream_builder(audio_device_id_one.clone(), asset_id.clone())?
                .build()?,
        )?
        else {
            return Err(Error::from("Error playing stream on device one"));
        };
        let PlaybackResult::ScheduledOrPlaying(controller_two) = audio_manager.play(
            audio_manager
                .new_stream_builder(audio_device_id_two.clone(), asset_id.clone())?
                .build()?,
        )?
        else {
            return Err(Error::from("Error playing stream on device two"));
        };
        controller_one.await_completion(Duration::from_secs(1))?;
        controller_two.await_completion(Duration::from_secs(1))?;

        // API references:
        // - This test
        // - Audio Manager
        // 2x Audio Playback Runner (one per device)
        // 2x Playback Threads (one per device)
        // 2x Blocking Chunk Players (one per device)
        // 2x Control Keyframe Threads (one per device)
        assert_eq!(Arc::strong_count(&api), 10);

        audio_manager.stop_device(&audio_device_id_one)?;
        audio_manager.stop_device(&audio_device_id_two)?;

        // API references:
        // - This test
        // - Audio Manager
        assert_eq!(Arc::strong_count(&api), 2);

        Ok(())
    }

    #[test]
    fn await_completion_after_stop_with_fadeout() -> Result<(), Error> {
        let playback_rate = 48000.0 * 2.0 * 2.0;
        let buffer_size = (playback_rate / 20.0) as usize; // 50ms buffer
        let fade_out_duration = Duration::from_millis(50);
        let (mut audio_manager, device_id) =
            setup_audio_manager_with_device("dev_fadeout", buffer_size, playback_rate);
        audio_manager.config.default_fade_out_config.fade_out_duration = fade_out_duration;

        // Asset longer than fadeout + await timeout
        let asset_duration = Duration::from_millis(300);
        let (asset, asset_id) =
            create_asset_with_duration("asset_fadeout", asset_duration, playback_rate);
        audio_manager.add_or_replace_asset(asset)?;

        let stream = audio_manager.new_stream_builder(device_id, asset_id)?.build()?;
        let PlaybackResult::ScheduledOrPlaying(controller) = audio_manager.play(stream)? else {
            return Err(Error::from("Stream was not scheduled"));
        };

        // Stop the stream with fadeout
        controller.stop(crate::stream_controller::StopBehavior::StopWithFadeout)?;

        let result = controller.await_completion(fade_out_duration + Duration::from_secs(10));
        assert_eq!(
            result,
            Ok(AudioStreamEvent::Cancelled),
            "await_completion should return Cancelled after StopWithFadeout"
        );
        Ok(())
    }
}
