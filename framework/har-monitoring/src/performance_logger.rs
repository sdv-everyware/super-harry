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

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::thread::JoinHandle;
use std::time::Instant;

use crate::har_performance_monitor::{HarPerformanceMonitor, Renderer};
use crate::monitoring::RendererPerformanceReport;

/// Error type for PerformanceLogger-related error responses.
#[derive(Debug)]
pub enum PerformanceLoggerError {
    /// Error when the performance logger thread fails to join.
    FailedToJoinThread,
    // Add other specific error types if needed
}

impl fmt::Display for PerformanceLoggerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PerformanceLoggerError::FailedToJoinThread => {
                write!(f, "Failed to join performance logger thread")
            }
        }
    }
}

impl std::error::Error for PerformanceLoggerError {}

/// Trait for formatting performance log messages.
///
/// This allows applications to tailor the performance log outputs to their needs.
pub trait PerformanceLogFormatter: Send + Sync {
    /// Formats a performance log message for a given renderer and report.
    fn format_log(&self, renderer_id: &Renderer, report: &RendererPerformanceReport) -> String;
}

/// Interface for a threaded logger that periodically outputs performance metrics.
pub trait AbstractPerformanceLogger {
    /// Starts the performance logging.
    fn start(&mut self);
    /// Cancels the performance logging.
    fn cancel(&mut self) -> Result<(), PerformanceLoggerError>;
}

/// Default implementation of AbstractPerformanceLogger.
pub struct DefaultPerformanceLogger<F: PerformanceLogFormatter> {
    performance_monitor: Box<dyn HarPerformanceMonitor>,
    display_ids: Vec<Renderer>,
    formatter: Arc<F>,
    running: AtomicBool,
    thread_handle: RwLock<Option<JoinHandle<()>>>,
    interval: std::time::Duration,
}

impl<F: PerformanceLogFormatter + 'static> DefaultPerformanceLogger<F> {
    /// Creates a new `DefaultPerformanceLogger` with default interval (3.0 seconds).
    pub fn new(
        monitor: impl HarPerformanceMonitor + 'static,
        display_ids: Vec<Renderer>,
        formatter: Arc<F>,
    ) -> Self {
        Self::with_interval(monitor, display_ids, formatter, std::time::Duration::from_secs(3))
    }

    /// Creates a new `DefaultPerformanceLogger` with custom interval.
    pub fn with_interval(
        monitor: impl HarPerformanceMonitor + 'static,
        display_ids: Vec<Renderer>,
        formatter: Arc<F>,
        interval: std::time::Duration,
    ) -> Self {
        Self {
            performance_monitor: Box::new(monitor),
            display_ids,
            formatter,
            running: AtomicBool::new(false),
            thread_handle: RwLock::new(None),
            interval,
        }
    }
}

// Implementation of AbstractPerformanceLogger for Arc<DefaultPerformanceLogger<F>>
impl<F: PerformanceLogFormatter + 'static> AbstractPerformanceLogger
    for Arc<DefaultPerformanceLogger<F>>
{
    /// Starts the performance logger thread.
    fn start(&mut self) {
        if !self.running.load(Ordering::Relaxed) {
            self.running.store(true, Ordering::Relaxed);

            log::info!("Starting FPS reporting thread for displays: {:?}...", self.display_ids);

            let logger = self.clone();
            let interval = self.interval;
            let handle = std::thread::spawn(move || {
                let mut base_time = Instant::now();

                while logger.running.load(Ordering::Relaxed) {
                    let delta_time = base_time.elapsed();
                    if delta_time >= interval {
                        for id in &logger.display_ids {
                            match logger.performance_monitor.renderer_performance(id) {
                                Ok(report) => {
                                    let log_message = logger.formatter.format_log(id, &report);
                                    log::info!("{}", log_message);
                                }
                                Err(e) => log::warn!(
                                    "Failed to get performance report for display {:?} ({:?})",
                                    id,
                                    e,
                                ),
                            }
                        }
                        base_time = Instant::now();
                    } else {
                        let sleep_time = interval - delta_time;
                        std::thread::sleep(sleep_time);
                    }
                }
            });

            if let Ok(mut my_handle) = self.thread_handle.write() {
                *my_handle = Some(handle);
            }
        }
    }

    /// Cancels and joins the performance logger thread.
    fn cancel(&mut self) -> Result<(), PerformanceLoggerError> {
        if self.running.load(Ordering::Relaxed) {
            self.running.store(false, Ordering::Relaxed);
            if let Ok(mut handle) = self.thread_handle.write() {
                let my_handle = handle.take();
                if let Some(h) = my_handle {
                    if h.join().is_ok() {
                        return Ok(());
                    }
                }
            }
            return Err(PerformanceLoggerError::FailedToJoinThread);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::latency_tokens::resolution_token::ResolveLatencyToken;
    use crate::monitoring::{HarryLooperPerformanceReport, RendererPerformanceReport};
    use crate::monitoring_error::MonitoringError;
    use std::sync::atomic::AtomicU64;
    use std::sync::Mutex;
    use std::time::Duration;

    struct MockHarPerformanceMonitor {
        call_count: Arc<AtomicU64>,
    }

    impl MockHarPerformanceMonitor {
        fn new() -> Self {
            Self { call_count: Arc::new(AtomicU64::new(0)) }
        }
    }

    impl HarPerformanceMonitor for MockHarPerformanceMonitor {
        fn rendering_token(
            &self,
            _renderer: &Renderer,
        ) -> Result<ResolveLatencyToken, MonitoringError> {
            let time_provider = Arc::new(crate::time_provider::TimeProvider::new());
            Ok(ResolveLatencyToken::new(time_provider, |_| {}))
        }

        fn renderer_performance(
            &self,
            _renderer: &Renderer,
        ) -> Result<RendererPerformanceReport, MonitoringError> {
            self.call_count.fetch_add(1, Ordering::Relaxed);
            Ok(RendererPerformanceReport::default())
        }

        fn increment_action_processed(&self) -> Result<(), MonitoringError> {
            Ok(())
        }

        fn document_swapped(&mut self, _document_id: &str) -> Result<(), MonitoringError> {
            Ok(())
        }

        fn get_elapsed(&self) -> Duration {
            Duration::ZERO
        }

        fn looper_performance(&self) -> Result<HarryLooperPerformanceReport, MonitoringError> {
            Ok(HarryLooperPerformanceReport::default())
        }

        fn wait_for_first_frame(&self, _document_id: &str) -> Result<(), MonitoringError> {
            Ok(())
        }
    }

    struct MockPerformanceLogFormatter {
        last_log: Arc<Mutex<String>>,
    }

    impl MockPerformanceLogFormatter {
        fn new() -> Self {
            Self { last_log: Arc::new(Mutex::new(String::new())) }
        }
    }

    impl PerformanceLogFormatter for MockPerformanceLogFormatter {
        fn format_log(
            &self,
            _renderer_id: &Renderer,
            _report: &RendererPerformanceReport,
        ) -> String {
            let log = "Formatted Log";
            let mut last = self.last_log.lock().unwrap();
            *last = log.to_string();
            log.to_string()
        }
    }

    #[test]
    fn test_logger_lifecycle() {
        let monitor = MockHarPerformanceMonitor::new();
        let display_ids = vec![Renderer::DisplayId(0)];
        let formatter = Arc::new(MockPerformanceLogFormatter::new());

        let mut logger = Arc::new(DefaultPerformanceLogger::new(monitor, display_ids, formatter));

        logger.start();
        assert!(logger.running.load(Ordering::Relaxed));

        let res = logger.cancel();
        assert!(res.is_ok());
        assert!(!logger.running.load(Ordering::Relaxed));
    }

    #[test]
    fn test_logger_logging() {
        let monitor = MockHarPerformanceMonitor::new();
        let call_count = monitor.call_count.clone();
        let display_ids = vec![Renderer::DisplayId(0)];
        let formatter = Arc::new(MockPerformanceLogFormatter::new());
        let last_log = formatter.last_log.clone();

        // Use a short interval for testing
        let mut logger = Arc::new(DefaultPerformanceLogger::with_interval(
            monitor,
            display_ids,
            formatter,
            Duration::from_millis(100),
        ));
        logger.start();

        std::thread::sleep(Duration::from_millis(500));

        let count = call_count.load(Ordering::Relaxed);
        assert!(count > 0, "Expected at least one performance check");

        let log = last_log.lock().unwrap();
        assert_eq!(*log, "Formatted Log");

        logger.cancel().unwrap();
    }
}
