// Copyright (C) 2026 The Android Open Source Project
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use log::info;
use std::time::{Duration, Instant};

const LOG_INTERVAL_SECONDS: u64 = 10;

/// Tracks the render duration for a single frame.
///
/// This token is used to accumulate the time spent rendering a frame, allowing for
/// discontinuous measurement if needed (e.g., pausing measurement during idle or
/// waiting periods).
pub struct FrameToken {
    render_start: Instant,
    total_render_duration: Duration,
}

impl FrameToken {
    fn new() -> Self {
        Self {
            // This is a dummy value, it will be overwritten.
            render_start: Instant::now(),
            total_render_duration: Duration::from_secs(0),
        }
    }

    /// Marks the beginning of a rendering work segment.
    ///
    /// Call this before a block of rendering code.
    pub fn render_started(&mut self) {
        self.render_start = Instant::now();
    }

    /// Marks the end of a rendering work segment.
    ///
    /// Call this after a block of rendering code. The elapsed time since `render_started`
    /// will be added to the total duration for this frame.
    pub fn render_finished(&mut self) {
        self.total_render_duration += self.render_start.elapsed();
    }

    /// Returns the time of the rendering work segments of this frame so far: the work alone,
    /// without the time the frame waits for the display.
    pub fn render_duration(&self) -> Duration {
        self.total_render_duration
    }
}

/// Monitors frame rate and average render times.
///
/// It aggregates frame statistics over a specified interval and logs the results.
pub struct FpsMonitor {
    name: &'static str,
    frame_count: u32,
    total_render_time_micros: u128,
    last_log_time: Instant,
    log_interval: Duration,
}

impl FpsMonitor {
    /// Creates a new `FpsMonitor` with a default logging interval.
    pub fn new(name: &'static str) -> Self {
        Self {
            name,
            frame_count: 0,
            total_render_time_micros: 0,
            last_log_time: Instant::now(),
            log_interval: Duration::from_secs(LOG_INTERVAL_SECONDS),
        }
    }

    /// Creates a new `FrameToken` to track a frame's rendering time.
    pub fn frame_start(&self) -> FrameToken {
        FrameToken::new()
    }

    /// Completes a frame, updating statistics and logging if the interval has passed.
    ///
    /// Consumes the `token`, adding its accumulated duration to the total render time.
    pub fn complete_frame(&mut self, token: FrameToken) {
        self.frame_count += 1;
        self.total_render_time_micros += token.total_render_duration.as_micros();

        let elapsed = self.last_log_time.elapsed();
        if elapsed >= self.log_interval {
            let elapsed_secs = elapsed.as_secs_f64();
            if elapsed_secs > 0.0 {
                let fps = self.frame_count as f64 / elapsed_secs;
                let avg_render_time_ms = if self.frame_count > 0 {
                    (self.total_render_time_micros as f64 / self.frame_count as f64) / 1000.0
                } else {
                    0.0
                };

                info!(
                    "{:?} FPS: {:.2}, Avg Render Time: {:.2} ms",
                    self.name, fps, avg_render_time_ms
                );
            }

            // Reset stats
            self.frame_count = 0;
            self.total_render_time_micros = 0;
            self.last_log_time = Instant::now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    #[test]
    fn test_frame_token_duration() {
        let mut token = FrameToken::new();

        token.render_started();
        thread::sleep(Duration::from_millis(10));
        token.render_finished();

        assert!(token.total_render_duration >= Duration::from_millis(10));

        // Accumulate more time
        let first_duration = token.total_render_duration;
        token.render_started();
        thread::sleep(Duration::from_millis(10));
        token.render_finished();

        assert!(token.total_render_duration >= first_duration + Duration::from_millis(10));
    }

    #[test]
    fn test_frame_token_tells_the_time_of_its_segments() {
        let monitor = FpsMonitor::new("test");
        let mut token = monitor.frame_start();
        assert_eq!(token.render_duration(), Duration::ZERO, "no segment yet");

        token.total_render_duration = Duration::from_micros(500);
        assert_eq!(token.render_duration(), Duration::from_micros(500));
        // the time between two segments is not part of it
        token.render_started();
        token.render_finished();
        assert!(token.render_duration() >= Duration::from_micros(500));
        assert!(token.render_duration() < Duration::from_millis(10));
    }

    #[test]
    fn test_fps_monitor_accumulation() {
        let mut monitor = FpsMonitor::new("test");
        let mut token = monitor.frame_start();

        // Simulate some render time
        token.total_render_duration = Duration::from_micros(500);

        monitor.complete_frame(token);

        assert_eq!(monitor.frame_count, 1);
        assert_eq!(monitor.total_render_time_micros, 500);

        let mut token2 = monitor.frame_start();
        token2.total_render_duration = Duration::from_micros(1500);
        monitor.complete_frame(token2);

        assert_eq!(monitor.frame_count, 2);
        assert_eq!(monitor.total_render_time_micros, 2000);
    }

    #[test]
    fn test_fps_monitor_logging_reset() {
        let mut monitor = FpsMonitor::new("test");

        // Simulate a frame
        let mut token = monitor.frame_start();
        token.total_render_duration = Duration::from_micros(1000);
        monitor.complete_frame(token);

        // Verify state before reset
        assert_eq!(monitor.frame_count, 1);
        assert_eq!(monitor.total_render_time_micros, 1000);

        // Force the last_log_time to be in the past to trigger a reset
        monitor.last_log_time = Instant::now() - Duration::from_secs(LOG_INTERVAL_SECONDS + 1);

        // Process another frame, which should trigger logging and reset
        let mut token2 = monitor.frame_start();
        token2.total_render_duration = Duration::from_micros(1000);
        monitor.complete_frame(token2);

        // Stats should be reset (technically 0 before this frame added, but logic adds frame then checks log)
        // Wait, `complete_frame` adds stats THEN checks time.
        // If time > interval, it logs THEN resets.
        // So the state AFTER `complete_frame` should be reset to 0, frame_count 0.

        assert_eq!(monitor.frame_count, 0);
        assert_eq!(monitor.total_render_time_micros, 0);
    }
}
