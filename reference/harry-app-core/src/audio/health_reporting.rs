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

use std::collections::HashMap;
use std::fmt::Debug;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use har_audio::health::HealthStatus;
use har_audio::metadata::playback_metadata_provider::PlaybackMetadataProvider;
use har_audio::AudioManager;
use har_monitoring::har_performance_monitor::HarPerformanceMonitor;
use har_platform_api::audio::v2::audio_api::{BaseAudioDevice, PlaybackMetadata};
use har_platform_api::error::Error;
use log::debug;
use log::warn;

/// Spawns a thread which checks and logs audio health info with the given interval.
///
/// Note: In the current state this thread simply logs warnings if there are any issues present,
/// eventually this checker should connect to the wider system.
#[cfg(feature = "health-monitoring")]
pub fn start_audio_health_checker<
    PlatformAudioDevice: BaseAudioDevice + Debug + Send + Sync,
    PlatformFlushCompletionToken: Debug + 'static,
    PlatformPlaybackMetadata: PlaybackMetadata + Debug + 'static,
    PerformanceMonitor: HarPerformanceMonitor + 'static,
    PlatformPlaybackMetadataProvider: PlaybackMetadataProvider<PlatformPlaybackMetadata>,
>(
    audio_manager: Arc<
        AudioManager<
            PlatformAudioDevice,
            PlatformFlushCompletionToken,
            PlatformPlaybackMetadata,
            PerformanceMonitor,
            PlatformPlaybackMetadataProvider,
        >,
    >,
    check_interval: Duration,
) -> Result<(), Error> {
    let mut previous_not_healthy_result = HashMap::new();
    thread::spawn(move || {
        debug!(
            "Started audio health monitoring thread, interval for health checks {:?}.",
            check_interval
        );
        loop {
            thread::sleep(check_interval);
            let Ok(health_report) = audio_manager.get_health_report() else {
                warn!("Error reading audio health report");
                continue;
            };
            for (audio_device_id, thread_health) in health_report.thread_health {
                let health_check_result = thread_health.health_check();
                match health_check_result.status {
                    HealthStatus::Healthy => {}
                    HealthStatus::NotHealthy => {
                        if let Some(previous_result) =
                            previous_not_healthy_result.get(&audio_device_id)
                        {
                            if previous_result == &health_check_result {
                                debug!(
                                    "Audio Device {:?} logged previous health issues, no new \
                                     issues detected.",
                                    audio_device_id
                                );
                                continue;
                            }
                        }
                        warn!(
                            "Health issues {:?} reported on audio device {:?}
                        Data: {:#?}",
                            &health_check_result, audio_device_id, thread_health
                        );
                        previous_not_healthy_result
                            .insert(audio_device_id.clone(), health_check_result);
                    }
                }
            }
        }
    });
    Ok(())
}
