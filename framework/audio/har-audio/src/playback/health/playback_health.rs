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
use std::fmt::Debug;
use std::hash::Hash;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering as AtomicOrdering;
use std::time::Duration;
use std::time::SystemTime;

use har_monitoring::latency_histogram::LatencyHistogram;

use crate::playback::playback_runner::RunnerConfig;

const LATENCY_ALERT_THRESHOLD: Duration = Duration::from_millis(100);

/// Helper to collect data about an audio playback thread.
#[derive(Debug)]
pub struct PlaybackRunnerHealth {
    runner_config: RunnerConfig,
    last_playback_loop_epoch_millis: AtomicU64,
    /// When running audio playback with a blocking API, a subthread is also running for control
    /// signals. It will report health here.
    last_subthread_loop_epoch_millis: AtomicU64,
    error_count: AtomicU64,
    success_count: AtomicU64,

    scheduled_to_playing_latency: LatencyHistogram,
    playback_vs_expected_duration_diff: LatencyHistogram,
}

impl PlaybackRunnerHealth {
    /// Creates a new instance of the `PlaybackRunnerHealth` struct.
    pub(crate) fn new(runner_config: RunnerConfig) -> Self {
        PlaybackRunnerHealth {
            runner_config,
            last_playback_loop_epoch_millis: AtomicU64::new(0),
            last_subthread_loop_epoch_millis: AtomicU64::new(0),
            error_count: AtomicU64::new(0),
            success_count: AtomicU64::new(0),
            scheduled_to_playing_latency: LatencyHistogram::new(),
            playback_vs_expected_duration_diff: LatencyHistogram::new(),
        }
    }

    /// Increments playback success counter.
    pub(crate) fn increment_success(&self) {
        self.success_count.fetch_add(1, AtomicOrdering::Relaxed);
    }

    /// Increments playback error counter.
    pub(crate) fn increment_error(&self) {
        self.error_count.fetch_add(1, AtomicOrdering::Relaxed);
    }

    /// Registers that the playback loop did an iteration (heart beat).
    pub(crate) fn register_loop_iteration(&self) {
        let Ok(duration_since_epoch) = SystemTime::UNIX_EPOCH.elapsed() else {
            warn!("Error reading duration since epoch");
            return;
        };
        self.last_playback_loop_epoch_millis
            .store(duration_since_epoch.as_millis() as u64, AtomicOrdering::Relaxed);
    }

    /// Registers that the playback subthread ran an iteration.
    pub(crate) fn register_subthread_loop_iteration(&self) {
        let Ok(duration_since_epoch) = SystemTime::UNIX_EPOCH.elapsed() else {
            warn!("Error reading duration since epoch");
            return;
        };
        self.last_subthread_loop_epoch_millis
            .store(duration_since_epoch.as_millis() as u64, AtomicOrdering::Relaxed);
    }

    /// Registers latency in going from state Scheduled/ReScheduled to state Playing
    pub(crate) fn scheduled_to_playing_latency(&self, latency: Duration) {
        self.scheduled_to_playing_latency.increment(latency)
    }

    /// Registers difference in time to play stream against expected time defined for its asset.
    pub(crate) fn playback_vs_expected_duration_diff(&self, actual: Duration, expected: Duration) {
        let diff_millis = i128::abs(actual.as_millis() as i128 - expected.as_millis() as i128);
        self.playback_vs_expected_duration_diff
            .increment(Duration::from_millis(diff_millis as u64));
    }

    /// Performs a health check for the data, returning information about potential issues.
    pub fn health_check(&self) -> HealthCheckResult {
        let mut warnings = HashSet::new();
        match SystemTime::UNIX_EPOCH.checked_add(Duration::from_millis(
            self.last_playback_loop_epoch_millis.load(AtomicOrdering::Relaxed),
        )) {
            Some(last_playback_loop) => {
                match last_playback_loop.elapsed() {
                    Ok(time_since_last_playback) => {
                        if time_since_last_playback > self.runner_config.thread_max_yield_period {
                            warnings.insert(HealthWarning::ThreadStale(time_since_last_playback));
                        }
                    }
                    Err(_) => {
                        // Error calculating time since last iteration
                        warnings.insert(HealthWarning::FailedHealthCheck);
                    }
                }
            }
            None => {
                // Error calculating timestamp of last iteration.
                warnings.insert(HealthWarning::FailedHealthCheck);
            }
        }
        let count_above_latency_threshold = self
            .scheduled_to_playing_latency
            .approx_aggregated_count_greater_than(LATENCY_ALERT_THRESHOLD);
        if count_above_latency_threshold > 0 {
            warnings.insert(HealthWarning::PlaybackLatencyHigh(count_above_latency_threshold));
        }
        let errors = self.error_count.load(AtomicOrdering::Relaxed);
        if errors > 0 {
            warnings.insert(HealthWarning::PlaybackErrors(errors));
        }
        let status =
            if warnings.is_empty() { HealthStatus::Healthy } else { HealthStatus::NotHealthy };
        HealthCheckResult { status, warnings }
    }
}

/// Represents the result of a health check.
#[derive(Debug, Eq, PartialEq)]
pub struct HealthCheckResult {
    /// The status of the health check.
    pub status: HealthStatus,
    /// The warnings that were found during the health check.
    pub warnings: HashSet<HealthWarning>,
}

/// Represents the warnings that can be reported by the health check.
#[derive(Debug, Hash, Eq, PartialEq)]
pub enum HealthWarning {
    /// There was no thread iteration within configured max interval.
    ThreadStale(Duration),
    /// Playback latency occurred above given threshold (includes count to allow).
    PlaybackLatencyHigh(u64),
    /// Number of errors occurred during playback
    PlaybackErrors(u64),
    /// Something went wrong checking thread health.
    FailedHealthCheck,
}

/// Represents the health status of the audio playback thread.
#[derive(Debug, Eq, PartialEq)]
pub enum HealthStatus {
    /// The thread is running as expected.
    Healthy,
    /// General status indicating that the thread is not running as expected.
    NotHealthy,
}

#[cfg(test)]
mod playback_health_tests {
    use std::thread;

    use super::*;

    #[test]
    fn registers_events_and_updates_internal_data_structures() {
        let playback_health = PlaybackRunnerHealth::new(RunnerConfig {
            non_blocking_poll_interval: Duration::ZERO,
            thread_max_yield_period: Duration::from_secs(1),
            fade_out_config: crate::FadeOutConfig { fade_out_duration: Duration::from_millis(100) },
        });
        playback_health.register_loop_iteration();
        playback_health.increment_success();
        playback_health.increment_error();
        playback_health.increment_error();
        playback_health.scheduled_to_playing_latency(Duration::from_millis(5));
        playback_health
            .playback_vs_expected_duration_diff(Duration::from_secs(1), Duration::from_secs(2));

        let playback_health_printed = format!("{:?}", playback_health);
        println!("{}", playback_health_printed); // Note: This output is suppressed if tests pass.

        assert!(playback_health_printed.contains("success_count: 1"));
        assert!(playback_health_printed.contains("error_count: 2"));
        assert!(playback_health_printed.contains("\"4ms - 8ms\": 1"));
        assert!(playback_health_printed.contains("\"512ms - 1.024s\": 1"));
    }

    #[test]
    fn returns_healthy_if_no_errors_occurred() {
        let playback_health = PlaybackRunnerHealth::new(RunnerConfig {
            non_blocking_poll_interval: Duration::ZERO,
            thread_max_yield_period: Duration::from_secs(1),
            fade_out_config: crate::FadeOutConfig { fade_out_duration: Duration::from_millis(100) },
        });
        playback_health.register_loop_iteration();
        playback_health.increment_success();

        let report = playback_health.health_check();

        assert_eq!(
            report,
            HealthCheckResult { status: HealthStatus::Healthy, warnings: HashSet::new() }
        );
    }

    #[test]
    fn health_reports_pass_equals_check_if_no_new_issues_occurred() {
        let playback_health = PlaybackRunnerHealth::new(RunnerConfig {
            non_blocking_poll_interval: Duration::ZERO,
            thread_max_yield_period: Duration::from_secs(1),
            fade_out_config: crate::FadeOutConfig { fade_out_duration: Duration::from_millis(100) },
        });
        playback_health.register_loop_iteration();
        playback_health.increment_error();

        let report_1 = playback_health.health_check();
        playback_health.increment_success();

        let report_2 = playback_health.health_check();

        assert_eq!(report_1, report_2);

        playback_health.increment_error();
        let report_3 = playback_health.health_check();

        assert_ne!(report_1, report_3);
    }

    #[test]
    fn returns_health_issues_for_errors() {
        let playback_health = PlaybackRunnerHealth::new(RunnerConfig {
            non_blocking_poll_interval: Duration::ZERO,
            thread_max_yield_period: Duration::from_secs(1),
            fade_out_config: crate::FadeOutConfig { fade_out_duration: Duration::from_millis(100) },
        });
        playback_health.register_loop_iteration();
        playback_health.increment_success();
        playback_health.increment_error();

        let report = playback_health.health_check();

        assert_eq!(
            report,
            HealthCheckResult {
                status: HealthStatus::NotHealthy,
                warnings: HashSet::from_iter(vec![HealthWarning::PlaybackErrors(1)]),
            }
        );
    }

    #[test]
    fn returns_health_issues_for_high_latency() {
        let playback_health = PlaybackRunnerHealth::new(RunnerConfig {
            non_blocking_poll_interval: Duration::ZERO,
            thread_max_yield_period: Duration::from_secs(1),
            fade_out_config: crate::FadeOutConfig { fade_out_duration: Duration::from_millis(100) },
        });
        playback_health.register_loop_iteration();
        playback_health.increment_success();
        playback_health
            .scheduled_to_playing_latency(LATENCY_ALERT_THRESHOLD + Duration::from_millis(500));

        let report = playback_health.health_check();

        assert_eq!(
            report,
            HealthCheckResult {
                status: HealthStatus::NotHealthy,
                warnings: HashSet::from_iter(vec![HealthWarning::PlaybackLatencyHigh(1)]),
            }
        );
    }

    #[test]
    fn returns_health_issues_for_stale_thread() {
        let playback_health = PlaybackRunnerHealth::new(RunnerConfig {
            non_blocking_poll_interval: Duration::ZERO,
            thread_max_yield_period: Duration::from_millis(500),
            fade_out_config: crate::FadeOutConfig { fade_out_duration: Duration::from_millis(100) },
        });
        playback_health.register_loop_iteration();
        playback_health.increment_success();

        // Sleeps 1 second (expiring 500ms expected max loop yield).
        thread::sleep(Duration::from_secs(1));

        let report = playback_health.health_check();

        assert_eq!(report.status, HealthStatus::NotHealthy);

        let warning = report.warnings.iter().next().unwrap();
        match warning {
            HealthWarning::ThreadStale(stale_duration) => {
                assert!(stale_duration > &Duration::from_millis(500))
            }
            _ => panic!("Got unexpected warning"),
        }
    }
}
