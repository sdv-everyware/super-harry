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

use protobuf::SpecialFields;

use crate::event_rate::EventRateCounter;
use crate::event_rate::Seconds;
use crate::frame_time::FrameTimeAccumulator;
use crate::har_performance_monitor::FirstFrameTiming;
use crate::har_performance_monitor::HarPerformanceMonitor;
use crate::har_performance_monitor::Renderer;
use crate::har_performance_monitor::DEFAULT_FIRST_FRAME_TIMEOUT;
use crate::latency_histogram::LatencyHistogram;
use crate::latency_tokens::resolution_token::ResolveLatencyToken;
use crate::monitoring::HarryLooperPerformanceReport;
use crate::monitoring::RendererPerformanceReport;
use crate::monitoring_error::MonitoringError;
use crate::time_provider::TimeProvider;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Condvar;
use std::sync::Mutex;
use std::sync::RwLock;
use std::time::Duration;
use std::time::Instant;

/// The number of seconds retained in Rate Counters. e.g. if looking at FPS for a renderer, this
/// defines the longest duration we can get the average frame rate for.
const RATE_RETAINED_SECONDS: Seconds = Seconds(30);

/// Default implementation of the HarPerformanceMonitor trait.

pub struct DefaultPerformanceMonitor {
    time_provider: Arc<TimeProvider>,
    /// Metrics per renderers.
    rendering_metrics: RwLock<HashMap<Renderer, Arc<RendererMetrics>>>,

    current_document: RwLock<Option<String>>,

    action_processing_rate: EventRateCounter,

    /// The time to first frame of each document and renderer so far, for `time_to_first_frame`.
    first_frames: Arc<FirstFrames>,
}

/// The time to first frame of each document on each renderer, and the threads waiting for one.
#[derive(Default)]
struct FirstFrames {
    frames: Mutex<Vec<FirstFrameTiming>>,
    recorded: Condvar,
}

impl FirstFrames {
    /// Adds a first frame and wakes the waiters. Called once per document and renderer, on
    /// the thread that resolves the frame's token: it holds the lock only to push.
    fn record(&self, frame: FirstFrameTiming) {
        match self.frames.lock() {
            Ok(mut frames) => {
                frames.push(frame);
                self.recorded.notify_all();
            }
            Err(e) => log::error!("First frame of {} not recorded: {}", frame.document_id, e),
        }
    }

    /// Waits for the first frame of `document_id` (on `renderer`, if given) until `timeout`.
    fn wait(
        &self,
        document_id: &str,
        renderer: Option<&Renderer>,
        timeout: Duration,
    ) -> Result<FirstFrameTiming, MonitoringError> {
        let deadline = Instant::now() + timeout;
        // The lock is held from the check to the wait, and `record` pushes and notifies
        // under it: a frame recorded in between cannot be missed.
        let mut frames = self.frames.lock()?;
        loop {
            let found = frames.iter().find(|frame| {
                frame.document_id == document_id && renderer.is_none_or(|r| *r == frame.renderer)
            });
            if let Some(frame) = found {
                return Ok(frame.clone());
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(MonitoringError::from(format!(
                    "No first frame of document {} on {:?} within {:?}",
                    document_id,
                    renderer.map_or("any renderer".to_string(), |r| format!("{:?}", r)),
                    timeout
                )));
            }
            frames = self.recorded.wait_timeout(frames, deadline - now)?.0;
        }
    }
}

/// Grouping of metrics which are measured per renderer.
#[derive(Debug)]
pub struct RendererMetrics {
    renderer: Renderer,

    /// First frame rendered per document id, used to measure and log startup latency.
    first_frame_rendered_millis: RwLock<HashMap<String, u64>>,

    /// Rate counter for frames rendered (Should match FPS.).
    render_rate: EventRateCounter,

    /// Measurement of latency in rendering a frame.
    render_latency: LatencyHistogram,

    /// Accumulator for frame time metrics.
    frame_time_accumulator: FrameTimeAccumulator,
}

impl RendererMetrics {
    fn new(renderer: Renderer, time_provider: Arc<TimeProvider>) -> Result<Self, MonitoringError> {
        Ok(Self {
            renderer,
            first_frame_rendered_millis: RwLock::new(HashMap::new()),
            render_rate: EventRateCounter::new(Arc::clone(&time_provider), RATE_RETAINED_SECONDS)?,
            render_latency: LatencyHistogram::new(),
            frame_time_accumulator: FrameTimeAccumulator::new(time_provider, 3.0)?,
        })
    }

    fn to_proto(&self) -> Result<RendererPerformanceReport, MonitoringError> {
        Ok(RendererPerformanceReport {
            renderer_id: Some(self.renderer.to_proto()).into(),
            actual_frames_per_second: self.render_rate.event_rate(Seconds(3))? as f32,
            approx_95_percentile_latency_millis: self
                .render_latency
                .approx_latency_percentile(0.95)
                .as_millis() as u64,
            first_frame_rendered_millis: self.first_frame_rendered_millis.read().unwrap().clone(),
            effective_frame_rate: self.frame_time_accumulator.effective_frame_rate().unwrap(),
            effective_one_percent_low_frame_rate: self
                .frame_time_accumulator
                .effective_one_percent_low_frame_rate()
                .unwrap_or_default(),
            special_fields: SpecialFields::new(),
        })
    }
}

impl DefaultPerformanceMonitor {
    /// Creates a new Performance Monitor
    pub fn new() -> Result<Self, MonitoringError> {
        let time_provider = Arc::new(TimeProvider::new());
        Self::new_internal(time_provider)
    }

    fn new_internal(time_provider: Arc<TimeProvider>) -> Result<Self, MonitoringError> {
        Ok(DefaultPerformanceMonitor {
            time_provider: Arc::clone(&time_provider),
            rendering_metrics: RwLock::new(HashMap::new()),
            current_document: RwLock::new(None),
            action_processing_rate: EventRateCounter::new(
                Arc::clone(&time_provider),
                RATE_RETAINED_SECONDS,
            )?,
            first_frames: Arc::default(),
        })
    }

    /// Returns a reference to the metrics object for the given renderer.
    fn get_or_create_rendering_metrics(
        &self,
        renderer: &Renderer,
    ) -> Result<Arc<RendererMetrics>, MonitoringError> {
        let read_lock = self.rendering_metrics.read()?;
        if let Some(renderer_metrics) = read_lock.get(renderer) {
            return Ok(Arc::clone(renderer_metrics));
        }
        drop(read_lock);

        let mut write_lock = self.rendering_metrics.write()?;
        // Checks again as this could have been instantiated between read and write locks.
        if let Some(renderer_metrics) = write_lock.get(renderer) {
            return Ok(Arc::clone(renderer_metrics));
        }
        let renderer_metrics =
            Arc::new(RendererMetrics::new(renderer.clone(), Arc::clone(&self.time_provider))?);
        write_lock.insert(renderer.clone(), Arc::clone(&renderer_metrics));
        Ok(renderer_metrics)
    }
}
impl HarPerformanceMonitor for Arc<DefaultPerformanceMonitor> {
    fn rendering_token(&self, renderer: &Renderer) -> Result<ResolveLatencyToken, MonitoringError> {
        let metrics_ref = self.get_or_create_rendering_metrics(renderer)?;
        let current_doc_id = self.current_document.read()?.clone();
        let time_provider_ref = Arc::clone(&self.time_provider);
        let first_frames = Arc::clone(&self.first_frames);
        Ok(ResolveLatencyToken::new(Arc::clone(&self.time_provider), move |latency| {
            if let Ok(mut first_frame_ref) = metrics_ref.first_frame_rendered_millis.write() {
                if let Some(current_doc_id) = &current_doc_id {
                    if !first_frame_ref.contains_key(current_doc_id.as_str()) {
                        let renderer = format!("{:?}", metrics_ref.renderer);
                        let doc = current_doc_id.as_str();
                        let elapsed = time_provider_ref.elapsed();
                        let time = elapsed.as_millis();
                        first_frame_ref.insert(current_doc_id.clone(), time as u64);
                        first_frames.record(FirstFrameTiming {
                            document_id: current_doc_id.clone(),
                            renderer: metrics_ref.renderer.clone(),
                            elapsed,
                            recorded_at: Instant::now(),
                        });
                        #[cfg(not(feature = "tracing"))]
                        log::info!(
                            "First frame was rendered for {:?} \
                            with document {} after app runtime {:?}",
                            renderer,
                            doc,
                            time
                        );
                        #[cfg(feature = "tracing")]
                        tracing::info!(renderer, doc, time, "First frame");
                    }
                }
                metrics_ref.render_rate.increment();
                metrics_ref.render_latency.increment(latency);
                metrics_ref.frame_time_accumulator.add_frame(time_provider_ref.elapsed(), latency);
            }
        }))
    }
    fn renderer_performance(
        &self,
        renderer: &Renderer,
    ) -> Result<RendererPerformanceReport, MonitoringError> {
        let rendering_lock = self.rendering_metrics.read()?;
        let Some(metrics) = rendering_lock.get(renderer) else {
            return Err(MonitoringError::from(format!(
                "Unable to find rendering metrics for {:?}",
                renderer
            )));
        };
        let report = metrics.to_proto()?;
        Ok(report)
    }

    fn increment_action_processed(&self) -> Result<(), MonitoringError> {
        self.action_processing_rate.increment();
        Ok(())
    }

    fn document_swapped(&mut self, document_id: &str) -> Result<(), MonitoringError> {
        let Ok(mut current_doc_id) = self.current_document.write() else {
            return Err(MonitoringError::from(format!(
                "Unable to update document id to {} in performance monitor",
                document_id
            )));
        };
        *current_doc_id = Some(document_id.to_string());
        Ok(())
    }

    fn get_elapsed(&self) -> Duration {
        self.time_provider.elapsed()
    }

    fn looper_performance(&self) -> Result<HarryLooperPerformanceReport, MonitoringError> {
        Ok(HarryLooperPerformanceReport {
            actions_per_second: self.action_processing_rate.event_rate(Seconds(3))? as f32,
            special_fields: SpecialFields::new(),
        })
    }

    fn time_to_first_frame(
        &self,
        document_id: &str,
        renderer: Option<&Renderer>,
        timeout: Option<Duration>,
    ) -> Result<FirstFrameTiming, MonitoringError> {
        self.first_frames.wait(
            document_id,
            renderer,
            timeout.unwrap_or(DEFAULT_FIRST_FRAME_TIMEOUT),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitoring::RendererId;
    use std::time::Duration;

    fn add_frame(
        monitor: &Arc<DefaultPerformanceMonitor>,
        renderer: &Renderer,
        time: &TimeProvider,
        latency: Duration,
    ) -> Result<(), MonitoringError> {
        let token = monitor.rendering_token(renderer)?;
        time.progress_time(latency);
        token.resolve();
        Ok(())
    }

    #[test]
    fn har_performance_monitor_tracks_rendering_metrics() -> Result<(), MonitoringError> {
        let time_provider = Arc::new(TimeProvider::new());
        let mut performance_monitor =
            Arc::new(DefaultPerformanceMonitor::new_internal(Arc::clone(&time_provider))?);
        let display_0 = Renderer::DisplayId(0);
        let external_context = Renderer::ExternalContext("external-renderer".into());

        performance_monitor.document_swapped("Document1")?;

        // t=0ms
        time_provider.progress_time(Duration::from_millis(500));
        // t=500ms

        // t=500ms: display_0's first frame. Latency: 50ms. Frame ends at t=550ms.
        add_frame(&performance_monitor, &display_0, &time_provider, Duration::from_millis(50))?;
        // t=550ms. display_0: 1 frame.

        time_provider.progress_time(Duration::from_secs(1));
        // t=1550ms

        // t=1550ms: display_0 frame. Latency: 50ms. Frame ends at t=1600ms.
        add_frame(&performance_monitor, &display_0, &time_provider, Duration::from_millis(50))?;
        // t=1600ms. display_0: 2 frames.

        // t=1600ms: external_context's first frame. Latency: 100ms. Frame ends at t=1700ms.
        add_frame(
            &performance_monitor,
            &external_context,
            &time_provider,
            Duration::from_millis(100),
        )?;
        // t=1700ms. external_context: 1 frame.

        // t=1700ms: external_context frame. Latency: 100ms. Frame ends at t=1800ms.
        add_frame(
            &performance_monitor,
            &external_context,
            &time_provider,
            Duration::from_millis(100),
        )?;
        // t=1800ms. external_context: 2 frames.

        time_provider.progress_time(Duration::from_millis(750));
        // t=2550ms

        // t=2550ms: display_0 frame. Latency: 50ms. Frame ends at t=2600ms.
        add_frame(&performance_monitor, &display_0, &time_provider, Duration::from_millis(50))?;
        // t=2600ms. display_0: 3 frames.

        // t=2600ms: external_context frame. Latency: 100ms. Frame ends at t=2700ms.
        add_frame(
            &performance_monitor,
            &external_context,
            &time_provider,
            Duration::from_millis(100),
        )?;
        // t=2700ms. external_context: 3 frames.

        // t=2700ms: external_context frame. Latency: 100ms. Frame ends at t=2800ms.
        add_frame(
            &performance_monitor,
            &external_context,
            &time_provider,
            Duration::from_millis(100),
        )?;
        // t=2800ms. external_context: 4 frames.

        // Create a token for display_0 that will be resolved later for a long latency.
        // Token created at t=2800ms.
        let tail_latency_frame_token = performance_monitor.rendering_token(&display_0)?;

        time_provider.progress_time(Duration::from_secs(1));
        // t=3800ms

        // t=3800ms: display_0 frame. Latency: 50ms. Frame ends at t=3850ms.
        add_frame(&performance_monitor, &display_0, &time_provider, Duration::from_millis(50))?;
        // t=3850ms. display_0: 4 frames (excluding tail_latency_frame_token).

        // t=3850ms: external_context frame. Latency: 100ms. Frame ends at t=3950ms.
        add_frame(
            &performance_monitor,
            &external_context,
            &time_provider,
            Duration::from_millis(100),
        )?;
        // t=3950ms. external_context: 5 frames.

        // t=3950ms: external_context frame. Latency: 100ms. Frame ends at t=4050ms.
        add_frame(
            &performance_monitor,
            &external_context,
            &time_provider,
            Duration::from_millis(100),
        )?;
        // t=4050ms. external_context: 6 frames.

        time_provider.progress_time(Duration::from_millis(500));
        // t=4550ms

        // Resolve the tail_latency_frame_token. Created at t=2800ms, resolved at t=4550ms. Latency = 1750ms.
        // This is the 5th frame for display_0.
        tail_latency_frame_token.resolve();
        // t=4550ms. display_0: 5 frames total.

        assert_eq!(
            performance_monitor.renderer_performance(&display_0)?,
            RendererPerformanceReport {
                renderer_id: Some(RendererId {
                    id: Some(crate::monitoring::renderer_id::Id::DisplayId(0)),
                    ..Default::default()
                })
                .into(),
                // EventRateCounter (3s window): window like (1000ms, 4000ms] for query at t=4550ms.
                // Events at 1600ms, 2600ms, 3850ms. (3 events / 3s = 1.0 FPS)
                // Event at 4550ms is outside this window. Event at 550ms is too early.
                actual_frames_per_second: 1.0,
                // Latencies: {50, 50, 50, 50, 1750ms}. 95th percentile is 1750ms.
                // LatencyHistogram maps 1750ms to bucket representative 1024.
                approx_95_percentile_latency_millis: 1024,
                // First frame for "Document1" on display_0 resolved at t=550ms.
                first_frame_rendered_millis: HashMap::from([(String::from("Document1"), 550u64)]),
                // FrameTimeAccumulator (3s window ending at t=4550ms, i.e., (1550ms, 4550ms]):
                // Frames (finish_time, latency) in window:
                //     (1600, 50), (2600, 50), (3850, 50), (4550, 1750). (4 frames)
                // Latencies: {50, 50, 50, 1750}. Sum=1900ms. Count=4. Avg=475ms.
                //     FPS = 1/0.475s = 2.105263...
                effective_frame_rate: 1.0 / 0.475, // Approx 2.1052632
                // FrameTimeAccumulator (3s window, 4 frames).
                // For 1% low, floor(4 * 0.01) = 0 frames considered. Result is 0.0.
                effective_one_percent_low_frame_rate: 0.0,
                special_fields: SpecialFields::new(),
            }
        );
        assert_eq!(
            performance_monitor.renderer_performance(&external_context)?,
            RendererPerformanceReport {
                renderer_id: Some(RendererId {
                    id: Some(crate::monitoring::renderer_id::Id::ExternalContext(
                        "external-renderer".into()
                    )),
                    ..Default::default()
                })
                .into(),
                // EventRateCounter (3s window ending at t=4000ms, i.e., (1000ms, 4000ms)):
                // Events at 1700ms, 1800ms, 2700ms, 2800ms, 3950ms. (5 events / 3s = 1.666... FPS)
                // Event at 4050ms is outside this window.
                actual_frames_per_second: 1.6666666,
                // Latencies: {100, 100, 100, 100, 100, 100ms}. 95th percentile is 100ms.
                // LatencyHistogram maps 100ms to bucket representative 64.
                approx_95_percentile_latency_millis: 64,
                // First frame for "Document1" on external_context resolved at t=1700ms.
                first_frame_rendered_millis: HashMap::from([(String::from("Document1"), 1700u64),]),
                // FrameTimeAccumulator (3s window ending at t=4550ms, i.e., (1550ms, 4550ms]):
                // Frames (resolved_time, latency):
                //     (1700,100), (1800,100), (2700,100), (2800,100), (3950,100), (4050,100).
                // Durations: 6x100ms. Sum=600ms. Count=6. Avg=100ms.
                //     FPS = 1/0.1 = 10.0.
                effective_frame_rate: 10.0,
                // 6 frames in accumulator, 1% of 6 is 0.
                effective_one_percent_low_frame_rate: 0.0,
                special_fields: SpecialFields::new(),
            }
        );
        Ok(())
    }

    /// A monitor with fake time and `document` loaded.
    fn monitor_with_document(document: &str) -> Arc<DefaultPerformanceMonitor> {
        let time_provider = Arc::new(TimeProvider::new());
        let mut monitor = Arc::new(DefaultPerformanceMonitor::new_internal(time_provider).unwrap());
        monitor.document_swapped(document).unwrap();
        monitor
    }

    const SHORT: Option<Duration> = Some(Duration::from_millis(20));

    #[test]
    fn the_first_frame_wait_returns_at_once_for_a_recorded_frame() {
        let monitor = monitor_with_document("Document1");
        monitor.rendering_token(&Renderer::DisplayId(0)).unwrap().resolve();

        let frame = monitor.time_to_first_frame("Document1", None, SHORT).unwrap();
        assert_eq!(frame.document_id, "Document1");
        assert_eq!(frame.renderer, Renderer::DisplayId(0));
    }

    #[test]
    fn the_first_frame_wait_returns_when_another_thread_resolves_the_token() {
        let monitor = monitor_with_document("Document1");
        let waiting = Arc::clone(&monitor);
        let waiter = std::thread::spawn(move || {
            waiting.time_to_first_frame("Document1", None, Some(Duration::from_secs(30)))
        });
        std::thread::sleep(Duration::from_millis(20));
        monitor.rendering_token(&Renderer::DisplayId(0)).unwrap().resolve();

        let frame = waiter.join().unwrap().unwrap();
        assert_eq!(frame.document_id, "Document1");
    }

    #[test]
    fn the_first_frame_wait_starts_before_the_document_is_loaded() {
        let mut monitor = monitor_with_document("Splash");
        let waiting = Arc::clone(&monitor);
        let waiter = std::thread::spawn(move || {
            waiting.time_to_first_frame("Document1", None, Some(Duration::from_secs(30)))
        });
        // A frame of another document does not count.
        monitor.rendering_token(&Renderer::DisplayId(0)).unwrap().resolve();
        monitor.document_swapped("Document1").unwrap();
        monitor.rendering_token(&Renderer::DisplayId(0)).unwrap().resolve();

        assert_eq!(waiter.join().unwrap().unwrap().document_id, "Document1");
    }

    #[test]
    fn the_first_frame_wait_fails_after_its_time() {
        let monitor = monitor_with_document("Document1");
        monitor.rendering_token(&Renderer::DisplayId(0)).unwrap();
        assert!(monitor.time_to_first_frame("Document1", None, SHORT).is_err());
        assert!(monitor.time_to_first_frame("Document2", None, SHORT).is_err());
    }

    #[test]
    fn the_first_frame_wait_can_name_the_display() {
        let monitor = monitor_with_document("Document1");
        monitor.rendering_token(&Renderer::DisplayId(1)).unwrap().resolve();

        let on_display = |id| monitor.time_to_first_frame("Document1", Some(&id), SHORT);
        assert!(on_display(Renderer::DisplayId(0)).is_err());
        assert_eq!(on_display(Renderer::DisplayId(1)).unwrap().renderer, Renderer::DisplayId(1));
        assert!(monitor.time_to_first_frame("Document1", None, SHORT).is_ok());
    }

    #[test]
    fn har_performance_monitor_tracks_looper_metrics() -> Result<(), MonitoringError> {
        let time_provider = Arc::new(TimeProvider::new());
        let performance_monitor =
            Arc::new(DefaultPerformanceMonitor::new_internal(Arc::clone(&time_provider))?);

        time_provider.progress_time(Duration::from_millis(500));

        performance_monitor.increment_action_processed()?;
        performance_monitor.increment_action_processed()?;
        time_provider.progress_time(Duration::from_secs(1));

        performance_monitor.increment_action_processed()?;
        time_provider.progress_time(Duration::from_secs(1));

        performance_monitor.increment_action_processed()?;
        performance_monitor.increment_action_processed()?;
        time_provider.progress_time(Duration::from_secs(1));

        performance_monitor.increment_action_processed()?;
        time_provider.progress_time(Duration::from_secs(1));

        assert_eq!(
            performance_monitor.looper_performance()?,
            HarryLooperPerformanceReport {
                // 4 Increments over last 3 seconds.
                actions_per_second: 4.0 / 3.0,
                special_fields: SpecialFields::new(),
            }
        );
        Ok(())
    }
}
