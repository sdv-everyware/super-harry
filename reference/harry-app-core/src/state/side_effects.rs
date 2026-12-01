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

use crate::audio::assets::AppAudioAsset;
use crate::audio::dispatcher::AudioCommand;
use crate::state::app_state::GuestState;
use har_audio::metadata::playback_metadata_provider::PlaybackMetadataProvider;
use har_audio::stream_behaviors::AudioStreamBehaviors;
use har_audio::AudioManager;
use har_audio::PlaybackResult;
use har_monitoring::har_performance_monitor::HarPerformanceMonitor;
use har_platform_api::audio::v2::audio_api::{BaseAudioDevice, PlaybackMetadata};
use har_platform_api::audio::v2::AudioApiFactory;
use har_platform_api::audio::v2::AudioBus;
use har_platform_api::host_console::{HostConsoleClient, HostConsoleMessage, HostConsoleResponse};
use harry_control_api::vehicle_data::{AdasLaneSurface, AdasObject, AdasSpline, AdasSystemState};
use log::info;
use log::{error, warn};
use std::collections::HashMap;
use std::fmt::Debug;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, RwLock};
use std::thread;
use std::thread::JoinHandle;
use std::time::Duration;

/// Application-level side-effects. This is the mechanism to add more side effects that the library
/// does not handle. An example of this is to save any custom user state to the disk.
/// Processing side-effects should be implemented in a separate thread to avoid blocking the
/// renderer.
#[derive(Clone, Debug, PartialEq)]
pub enum CustomSideEffects {
    /// Audio commands dispatched via the side effects channel.
    Audio(AudioCommand),
    /// Saves the state.
    SaveState,
    /// Plays a chime with default behaviors.
    Chime(AudioBus, AppAudioAsset),
    /// Plays a chime with custom behaviors (e.g. custom priority).
    ChimeWithBehaviors(AudioBus, AppAudioAsset, AudioStreamBehaviors),
    /// Updates the tracked ADAS objects.
    UpdateAdasObjects(Vec<AdasObject>),
    /// Updates the tracked ADAS splines.
    UpdateAdasSplines(Vec<AdasSpline>),
    /// Updates the tracked ADAS lane surfaces.
    UpdateAdasLaneSurfaces(Vec<AdasLaneSurface>),
    /// Updates the ADAS system state.
    UpdateAdasSystemState(AdasSystemState),
    /// Updates the ADAS parking sensors.
    UpdateAdasParkingSensors(Vec<f32>, Vec<f32>),
    /// Updates the ego car state (speed, gear).
    UpdateEgoState(EgoStatePayload),
    /// Publishes guest state to virtio-console.
    PublishHostConsoleEvent {
        /// The ID of the display.
        display_id: u32,
        /// The state of the guest.
        state: GuestState,
    },
}

/// Payload for the EgoState side effect.
#[derive(Clone, Debug, PartialEq)]
pub struct EgoStatePayload {
    /// Ego car speed in m/s (or mph/kph depending on source).
    pub speed: f32,
    /// Ego car gear ("P", "R", "N", "D").
    pub gear: String,
    /// Indicates if any of the vehicle doors are open.
    pub open_doors: bool,
    /// Indicates if the vehicle trunk is open.
    pub open_trunk: bool,
}

/// Type alias for the shared pending audio manager handle.
pub type PendingAudioManager<
    PlatformAudioDevice,
    PlatformFlushCompletionToken,
    PlatformPlaybackMetadata,
    PerformanceMonitor,
    PlatformPlaybackMetadataProvider,
> = Arc<
    RwLock<
        Option<
            Arc<
                AudioManager<
                    PlatformAudioDevice,
                    PlatformFlushCompletionToken,
                    PlatformPlaybackMetadata,
                    PerformanceMonitor,
                    PlatformPlaybackMetadataProvider,
                >,
            >,
        >,
    >,
>;

/// Processes state action side-effects.
pub struct SideEffectsProcessor<
    PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
    PlatformFlushCompletionToken: Debug + 'static,
    PlatformPlaybackMetadata: PlaybackMetadata + Debug + 'static,
    PerformanceMonitor: HarPerformanceMonitor + 'static,
    PlatformPlaybackMetadataProvider: PlaybackMetadataProvider<PlatformPlaybackMetadata> + 'static,
> {
    rx: Receiver<CustomSideEffects>,
    pending_audio_manager: PendingAudioManager<
        PlatformAudioDevice,
        PlatformFlushCompletionToken,
        PlatformPlaybackMetadata,
        PerformanceMonitor,
        PlatformPlaybackMetadataProvider,
    >,
    adas_tx: Option<Sender<CustomSideEffects>>,
    displays: HashMap<u32, String>,
    host_console_client: Option<HostConsoleClient>,
}

impl<
        PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
        PlatformFlushCompletionToken: Debug + 'static,
        PlatformPlaybackMetadata: PlaybackMetadata + Debug + 'static,
        PerformanceMonitor: HarPerformanceMonitor + 'static,
        PlatformPlaybackMetadataProvider: PlaybackMetadataProvider<PlatformPlaybackMetadata>,
    >
    SideEffectsProcessor<
        PlatformAudioDevice,
        PlatformFlushCompletionToken,
        PlatformPlaybackMetadata,
        PerformanceMonitor,
        PlatformPlaybackMetadataProvider,
    >
{
    /// Creates a new side effects processor.
    pub fn new(
        rx: Receiver<CustomSideEffects>,
        pending_audio_manager: PendingAudioManager<
            PlatformAudioDevice,
            PlatformFlushCompletionToken,
            PlatformPlaybackMetadata,
            PerformanceMonitor,
            PlatformPlaybackMetadataProvider,
        >,
        adas_tx: Option<Sender<CustomSideEffects>>,
        displays: HashMap<u32, String>,
        host_console: Option<String>,
    ) -> Self {
        let host_console_client = host_console.map(HostConsoleClient::new);
        SideEffectsProcessor { rx, pending_audio_manager, adas_tx, displays, host_console_client }
    }

    /// Starts the side-effect processor. Consumes self.
    pub fn execute<
        PlatformAudioApiFactory: AudioApiFactory<
            PlatformAudioDevice,
            PlatformFlushCompletionToken,
            PlatformPlaybackMetadata,
        >,
    >(
        self,
    ) -> JoinHandle<()> {
        thread::spawn(move || {
            let SideEffectsProcessor {
                rx,
                pending_audio_manager,
                adas_tx,
                displays,
                host_console_client,
            } = self;
            let (_, dummy_rx) = std::sync::mpsc::channel();
            let mut processor = SideEffectsProcessor {
                rx: dummy_rx,
                pending_audio_manager,
                adas_tx,
                displays,
                host_console_client,
            };
            for side_effect in rx {
                match side_effect {
                    CustomSideEffects::Audio(cmd) => {
                        processor.handle_audio_command::<PlatformAudioApiFactory>(cmd);
                    }
                    CustomSideEffects::SaveState => warn!("Saving state is not implemented"),
                    CustomSideEffects::Chime(audio_bus, asset_id) => {
                        let audio_manager_guard = processor
                            .pending_audio_manager
                            .read()
                            .expect("Failed to acquire read lock on pending_audio_manager");
                        play_chime::<
                            PlatformAudioDevice,
                            PlatformFlushCompletionToken,
                            PlatformPlaybackMetadata,
                            PlatformAudioApiFactory,
                            PerformanceMonitor,
                            PlatformPlaybackMetadataProvider,
                        >(&*audio_manager_guard, audio_bus, asset_id, None);
                    }
                    CustomSideEffects::ChimeWithBehaviors(audio_bus, asset_id, behaviours) => {
                        let audio_manager_guard = processor
                            .pending_audio_manager
                            .read()
                            .expect("Failed to acquire read lock on pending_audio_manager");
                        play_chime::<
                            PlatformAudioDevice,
                            PlatformFlushCompletionToken,
                            PlatformPlaybackMetadata,
                            PlatformAudioApiFactory,
                            PerformanceMonitor,
                            PlatformPlaybackMetadataProvider,
                        >(
                            &*audio_manager_guard, audio_bus, asset_id, Some(behaviours)
                        );
                    }
                    CustomSideEffects::UpdateAdasObjects(_)
                    | CustomSideEffects::UpdateAdasSplines(_)
                    | CustomSideEffects::UpdateAdasLaneSurfaces(_)
                    | CustomSideEffects::UpdateAdasSystemState(_)
                    | CustomSideEffects::UpdateAdasParkingSensors(_, _)
                    | CustomSideEffects::UpdateEgoState(_) => {
                        if let Some(ref tx) = processor.adas_tx {
                            if let Err(e) = tx.send(side_effect) {
                                warn!(
                                    "Failed to send ADAS/Ego update to external renderer: {:?}",
                                    e
                                );
                            }
                        }
                    }
                    CustomSideEffects::PublishHostConsoleEvent { display_id, state } => {
                        if let Some(client) = &processor.host_console_client {
                            let touch_state = match state {
                                GuestState::Running(_) => "inactive",
                                _ => "active",
                            };
                            let window_name =
                                processor.displays.get(&display_id).cloned().unwrap_or_default();
                            let msg = HostConsoleMessage::TouchInput {
                                display_id,
                                window_name,
                                touch_input: touch_state.to_string(),
                            };
                            let client_clone = client.clone();
                            thread::spawn(move || {
                                match client_clone.send_message(msg, Duration::from_secs(1)) {
                                    Ok(HostConsoleResponse::Success) => {
                                        log::info!("Host console responded with success.");
                                    }
                                    Ok(HostConsoleResponse::Failure) => {
                                        log::error!("Host console responded with failure.");
                                    }
                                    Err(e) => {
                                        log::error!("Host console communication failed: {}", e);
                                    }
                                }
                            });
                        }
                    }
                }
            }
        })
    }

    fn handle_audio_command<
        PlatformAudioApiFactory: AudioApiFactory<
            PlatformAudioDevice,
            PlatformFlushCompletionToken,
            PlatformPlaybackMetadata,
        >,
    >(
        &mut self,
        command: AudioCommand,
    ) {
        let audio_manager_guard = self
            .pending_audio_manager
            .read()
            .expect("Failed to acquire read lock on pending_audio_manager");
        match command {
            AudioCommand::PlayChime { audio_bus, asset_id, behaviors } => {
                play_chime::<
                    PlatformAudioDevice,
                    PlatformFlushCompletionToken,
                    PlatformPlaybackMetadata,
                    PlatformAudioApiFactory,
                    PerformanceMonitor,
                    PlatformPlaybackMetadataProvider,
                >(&*audio_manager_guard, audio_bus, asset_id, behaviors);
            }
            AudioCommand::PlayWelcomeChime => {
                if let Some(ref manager) = *audio_manager_guard {
                    if let Err(e) = crate::audio::welcome_chime::play_welcome_chime::<
                        PlatformAudioDevice,
                        PlatformFlushCompletionToken,
                        PlatformPlaybackMetadata,
                        PerformanceMonitor,
                        PlatformPlaybackMetadataProvider,
                    >(manager)
                    {
                        warn!("Failed to play welcome chime: {:?}", e);
                    }
                } else {
                    warn!("Failed to play welcome chime, audio_manager not initialized");
                }
            }
            AudioCommand::SetVolume { device_id, volume } => {
                if let Some(ref manager) = *audio_manager_guard {
                    let res = match manager.api().get_audio_device(&device_id) {
                        Ok(Some(device)) => manager.api().set_volume_millibel(&device, volume),
                        Ok(None) => Err(har_platform_api::error::Error::Msg(format!(
                            "Device {:?} not found",
                            device_id
                        ))),
                        Err(e) => Err(e),
                    };
                    if let Err(e) = res {
                        warn!("Failed to set volume for device {:?}: {:?}", device_id, e);
                    }
                } else {
                    warn!("Failed to set volume, audio_manager not initialized");
                }
            }
            AudioCommand::GetVolume { device_id, reply } => {
                let res = match &*audio_manager_guard {
                    Some(manager) => match manager.api().get_audio_device(&device_id) {
                        Ok(Some(device)) => manager.api().get_volume_millibel(&device),
                        Ok(None) => Err(har_platform_api::error::Error::Msg(format!(
                            "Device {:?} not found",
                            device_id
                        ))),
                        Err(e) => Err(e),
                    },
                    None => Err(har_platform_api::error::Error::Msg(
                        "AudioManager not initialized".to_string(),
                    )),
                };
                let _ = reply.send(res);
            }
            AudioCommand::GetAvailableDevices { reply } => {
                let res = match &*audio_manager_guard {
                    Some(manager) => manager.available_devices(),
                    None => Err(har_platform_api::error::Error::Msg(
                        "AudioManager not initialized".to_string(),
                    )),
                };
                let _ = reply.send(res);
            }
            AudioCommand::GetHealthReport { reply } => {
                let res = match &*audio_manager_guard {
                    Some(manager) => manager.get_health_report(),
                    None => Err(har_platform_api::error::Error::Msg(
                        "AudioManager not initialized".to_string(),
                    )),
                };
                let _ = reply.send(res);
            }
        }
    }
}

#[allow(clippy::type_complexity)]
fn play_chime<
    PlatformAudioDevice,
    PlatformFlushCompletionToken,
    PlatformPlaybackMetadata,
    PlatformAudioApiFactory,
    PerformanceMonitor,
    PlatformPlaybackMetadataProvider,
>(
    audio_manager: &Option<
        Arc<
            AudioManager<
                PlatformAudioDevice,
                PlatformFlushCompletionToken,
                PlatformPlaybackMetadata,
                PerformanceMonitor,
                PlatformPlaybackMetadataProvider,
            >,
        >,
    >,
    audio_bus: AudioBus,
    asset_id: AppAudioAsset,
    behaviors: Option<AudioStreamBehaviors>,
) where
    PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync + 'static,
    PlatformFlushCompletionToken: Debug + 'static,
    PlatformPlaybackMetadata: PlaybackMetadata + Debug + 'static,
    PlatformAudioApiFactory: AudioApiFactory<
        PlatformAudioDevice,
        PlatformFlushCompletionToken,
        PlatformPlaybackMetadata,
    >,
    PerformanceMonitor: HarPerformanceMonitor + 'static,
    PlatformPlaybackMetadataProvider: PlaybackMetadataProvider<PlatformPlaybackMetadata>,
{
    let Some(manager) = audio_manager else {
        warn!("Failed to play asset {:?}, audio_manager not initialized", &asset_id);
        return;
    };
    let play_result = PlatformAudioApiFactory::audio_bus(audio_bus.clone())
        .and_then(|device_id| match behaviors {
            Some(stream_behaviors) => manager.new_stream_builder_with_behaviors(
                device_id,
                asset_id.into(),
                stream_behaviors,
            ),
            None => manager.new_stream_builder(device_id, asset_id.into()),
        })
        .and_then(|stream_builder| stream_builder.build())
        .and_then(|stream| manager.play(stream));
    match play_result {
        Ok(playback_result) => match playback_result {
            PlaybackResult::ScheduledOrPlaying(_) => {
                info!(
                    "Successfully playing side effect asset {:?} on bus {:?}",
                    asset_id, audio_bus
                );
            }
            PlaybackResult::Discarded => {
                info!(
                    "Stream {:?} was scheduled to play, but was cancelled by another stream",
                    asset_id
                )
            }
        },
        Err(err) => {
            error!(
                "Error playing stream for bus {:?} and asset_id {:?}: {:?}",
                audio_bus, asset_id, err
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use har_audio::metadata::no_metadata_provider_impl::NoMetadataProviderImpl;
    use har_monitoring::default_performance_monitor::DefaultPerformanceMonitor;
    use har_platform_api::audio::v2::audio_api::{AudioApi, BaseAudioDevice, PlaybackMetadata};
    use har_platform_api::audio::v2::{AudioDeviceId, VolumeMillibel};
    use har_platform_api::error::Error;
    use std::sync::mpsc::channel;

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

    #[derive(Debug, Clone, PartialEq)]
    struct MockPlaybackMetadata;

    impl PlaybackMetadata for MockPlaybackMetadata {
        fn new(_printable_stream_id: String, _percentage_completed: f64) -> Self {
            MockPlaybackMetadata
        }
    }

    #[derive(Default)]
    struct MockAudioApiFactory;

    impl AudioApiFactory<MockPlatformAudioDevice, MockFlushCompletionToken, MockPlaybackMetadata>
        for MockAudioApiFactory
    {
        fn initialize_api() -> Result<
            Box<
                dyn AudioApi<
                    MockPlatformAudioDevice,
                    MockFlushCompletionToken,
                    MockPlaybackMetadata,
                >,
            >,
            Error,
        > {
            Err(Error::Msg("Not implemented".to_string()))
        }

        fn audio_bus(audio_bus: AudioBus) -> Result<AudioDeviceId, Error> {
            match audio_bus {
                AudioBus::Default => Ok(AudioDeviceId::new("default_dev")),
                AudioBus::Safety => Ok(AudioDeviceId::new("safety_dev")),
                AudioBus::External => Ok(AudioDeviceId::new("external_dev")),
            }
        }
    }

    #[test]
    fn test_handle_audio_commands_when_manager_not_initialized() {
        let (_side_effects_tx, side_effects_rx) = channel();
        let pending_audio_manager: PendingAudioManager<
            MockPlatformAudioDevice,
            MockFlushCompletionToken,
            MockPlaybackMetadata,
            Arc<DefaultPerformanceMonitor>,
            NoMetadataProviderImpl,
        > = Arc::new(RwLock::new(None));

        let mut processor =
            SideEffectsProcessor::<
                MockPlatformAudioDevice,
                MockFlushCompletionToken,
                MockPlaybackMetadata,
                Arc<DefaultPerformanceMonitor>,
                NoMetadataProviderImpl,
            >::new(side_effects_rx, pending_audio_manager, None, HashMap::new(), None);

        // 1. PlayChime when not initialized (should not panic)
        processor.handle_audio_command::<MockAudioApiFactory>(AudioCommand::PlayChime {
            audio_bus: AudioBus::Default,
            asset_id: AppAudioAsset::WelcomeToHarry,
            behaviors: None,
        });

        // 2. PlayWelcomeChime when not initialized (should not panic)
        processor.handle_audio_command::<MockAudioApiFactory>(AudioCommand::PlayWelcomeChime);

        // 3. SetVolume when not initialized (should not panic)
        processor.handle_audio_command::<MockAudioApiFactory>(AudioCommand::SetVolume {
            device_id: AudioDeviceId::new("default_dev"),
            volume: VolumeMillibel::new(-500),
        });

        // 4. GetVolume when not initialized (should return Err)
        let (reply_tx, reply_rx) = channel();
        processor.handle_audio_command::<MockAudioApiFactory>(AudioCommand::GetVolume {
            device_id: AudioDeviceId::new("default_dev"),
            reply: crate::audio::dispatcher::ReplySender::new(reply_tx),
        });
        let vol_res = reply_rx.try_recv().expect("Should receive response");
        assert!(vol_res.is_err());
        assert!(format!("{:?}", vol_res.unwrap_err()).contains("AudioManager not initialized"));

        // 5. GetAvailableDevices when not initialized (should return Err)
        let (reply_tx, reply_rx) = channel();
        processor.handle_audio_command::<MockAudioApiFactory>(AudioCommand::GetAvailableDevices {
            reply: crate::audio::dispatcher::ReplySender::new(reply_tx),
        });
        let devs_res = reply_rx.try_recv().expect("Should receive response");
        assert!(devs_res.is_err());
        assert!(format!("{:?}", devs_res.unwrap_err()).contains("AudioManager not initialized"));

        // 6. GetHealthReport when not initialized (should return Err)
        let (reply_tx, reply_rx) = channel();
        processor.handle_audio_command::<MockAudioApiFactory>(AudioCommand::GetHealthReport {
            reply: crate::audio::dispatcher::ReplySender::new(reply_tx),
        });
        let health_res = reply_rx.try_recv().expect("Should receive response");
        assert!(health_res.is_err());
        assert!(format!("{:?}", health_res.unwrap_err()).contains("AudioManager not initialized"));
    }

    #[test]
    fn test_custom_side_effects_variants() {
        let ego_effect = CustomSideEffects::UpdateEgoState(EgoStatePayload {
            speed: 65.0,
            gear: "D".to_string(),
            open_doors: false,
            open_trunk: true,
        });
        let cloned_ego = ego_effect.clone();
        assert_eq!(ego_effect, cloned_ego);

        let audio_effect = CustomSideEffects::Audio(AudioCommand::PlayWelcomeChime);
        assert_eq!(audio_effect.clone(), CustomSideEffects::Audio(AudioCommand::PlayWelcomeChime));

        let chime_effect =
            CustomSideEffects::Chime(AudioBus::Default, AppAudioAsset::WelcomeToHarry);
        assert_eq!(
            chime_effect.clone(),
            CustomSideEffects::Chime(AudioBus::Default, AppAudioAsset::WelcomeToHarry)
        );
    }
}
