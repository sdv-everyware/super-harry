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

use crate::monitoring_error::MonitoringError;
use crate::time_provider::TimeProvider;
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::RwLock;
use std::time::Duration;

/// Utility to keep track of frame durations.
#[derive(Debug)]
pub struct FrameTimeAccumulator {
    time_provider: Arc<TimeProvider>,

    /// The length (duration) of the window to use for averaging frame times.
    aggregation_window: f32,

    /// History of event durations, each entry contains a timestamp (as a Duration from the start
    /// of the program) of the end of the frame and the actual duration of the frame.
    frame_time_history: RwLock<VecDeque<(Duration, Duration)>>,
}

impl FrameTimeAccumulator {
    /// Creates a new `FrameTimeAccumulator`.
    pub fn new(
        time_provider: Arc<TimeProvider>,
        window_length: f32,
    ) -> Result<Self, MonitoringError> {
        if window_length <= 0.0 {
            return Err(MonitoringError::from(
                "Invalid window length specified for FrameTimeAccumulator",
            ));
        }

        // Create the queue so that we can store frames at 100 FPS for the entire window duration
        // (the queue can still grow if we happen to collect more frames than that).
        let queue_length = window_length.ceil() as usize * 100;
        Ok(FrameTimeAccumulator {
            time_provider,
            aggregation_window: window_length,
            frame_time_history: RwLock::new(VecDeque::with_capacity(queue_length)),
        })
    }

    /// Increments the counter with a single event having occurred.
    pub fn add_frame(&self, timestamp: Duration, frame_time: Duration) {
        match self.frame_time_history.write() {
            Ok(mut queue) => {
                // Add the frame data to the queue.
                queue.push_back((timestamp, frame_time));

                // Trim the queue of any frames that are now outside the window.
                let now = self.time_provider.elapsed();
                if now > Duration::from_secs_f32(self.aggregation_window) {
                    let min_time = now - Duration::from_secs_f32(self.aggregation_window);
                    while queue.front().is_some() && min_time > queue.front().unwrap().0 {
                        queue.pop_front();
                    }
                }
            }
            Err(err) => log::error!("Error adding frame measurement {:?}", err),
        }
    }

    /// Returns the aggregated effective frame rate of all frames in the queue.
    ///
    /// This may not actually be representative of the number of frames that
    /// were rendered during the window, as HAR doesn't render continuously.
    /// (See `EventRateCounter` for a metric of actual frames rendered).
    pub fn effective_frame_rate(&self) -> Result<f32, MonitoringError> {
        let queue_read_lock = self.frame_time_history.read()?;
        let frame_count = queue_read_lock.len();
        if frame_count == 0 {
            return Ok(0.0);
        }

        let total_frame_time = queue_read_lock
            .iter()
            .map(|(_, frame_time)| frame_time.as_secs_f32())
            .reduce(|t, f| t + f)
            .unwrap();
        let avg_frame_time = total_frame_time / queue_read_lock.len() as f32;
        Ok(1.0 / avg_frame_time)
    }

    /// Returns the aggregated effective one percent low frame rate of all frames in the queue.
    pub fn effective_one_percent_low_frame_rate(&self) -> Result<f32, MonitoringError> {
        let queue_read_lock = self.frame_time_history.read()?;

        // Get the frame times and sort in descending order (longest frame times first).
        let mut frame_times: Vec<f32> =
            queue_read_lock.iter().map(|(_, frame_time)| frame_time.as_secs_f32()).collect();
        frame_times.sort_by(|a, b| b.partial_cmp(a).unwrap());

        // Determine how many frames fall in the 1 percentile bucket.
        let one_percent_count = frame_times.len() / 100;
        if one_percent_count == 0 {
            return Err(MonitoringError::from("Insufficient frames to calculate 1% low FPS"));
        }

        // Calculate the average of the 1 percentile frame times.
        let one_percent_fps: f32 =
            frame_times.iter().take(one_percent_count).copied().reduce(|a, b| a + b).unwrap_or(0.0);

        // Return the 1% low frames per second.
        let avg_one_percent_frame_time = one_percent_fps / one_percent_count as f32;
        Ok(1.0 / avg_one_percent_frame_time)
    }

    /// Returns the number of jank frames (frames taking longer than a specified threshold) in the queue.
    pub fn jank_frame_count(&self, threshold: Duration) -> Result<usize, MonitoringError> {
        let queue_read_lock = self.frame_time_history.read()?;
        let count =
            queue_read_lock.iter().filter(|(_, frame_time)| *frame_time > threshold).count();
        Ok(count)
    }

    /// Returns the percentage of jank frames (0.0 to 100.0) in the queue.
    pub fn jank_frame_percentage(&self, threshold: Duration) -> Result<f32, MonitoringError> {
        let queue_read_lock = self.frame_time_history.read()?;
        let total_frames = queue_read_lock.len();
        if total_frames == 0 {
            return Ok(0.0);
        }
        let jank_frames =
            queue_read_lock.iter().filter(|(_, frame_time)| *frame_time > threshold).count();
        Ok((jank_frames as f32 / total_frames as f32) * 100.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn add_frame_truncates_history() -> Result<(), MonitoringError> {
        let time_provider = Arc::new(TimeProvider::new());
        let accumulator = FrameTimeAccumulator::new(Arc::clone(&time_provider), 1.0)?;

        // Add a frame at T=0s
        accumulator.add_frame(time_provider.elapsed(), Duration::from_millis(16));
        assert_eq!(accumulator.frame_time_history.read()?.len(), 1);

        // Advance time by 0.5s, add another frame
        time_provider.progress_time(Duration::from_millis(500));
        accumulator.add_frame(time_provider.elapsed(), Duration::from_millis(16));
        assert_eq!(accumulator.frame_time_history.read()?.len(), 2);

        // Advance time by 0.6s (total 1.1s), add another frame.
        // The first frame (at T=0) should now be outside the 1.0s window.
        time_provider.progress_time(Duration::from_millis(600));
        accumulator.add_frame(time_provider.elapsed(), Duration::from_millis(16));
        assert_eq!(accumulator.frame_time_history.read()?.len(), 2);

        // Check that the timestamps of the remaining frames are correct
        let history = accumulator.frame_time_history.read()?;
        assert_eq!(history[0].0, Duration::from_millis(500));
        assert_eq!(history[1].0, Duration::from_millis(1100));

        Ok(())
    }

    #[test]
    fn effective_frame_rate_is_correct() -> Result<(), MonitoringError> {
        let time_provider = Arc::new(TimeProvider::new());
        let accumulator = FrameTimeAccumulator::new(Arc::clone(&time_provider), 1.0)?;

        // No frames, FPS should be 0
        assert_eq!(accumulator.effective_frame_rate()?, 0.0);

        // Add 3 frames, each 1/60s (16.666ms) long
        let frame_duration = Duration::from_secs_f32(1.0 / 60.0);
        accumulator.add_frame(time_provider.elapsed(), frame_duration);
        time_provider.progress_time(Duration::from_millis(10));
        accumulator.add_frame(time_provider.elapsed(), frame_duration);
        time_provider.progress_time(Duration::from_millis(10));
        accumulator.add_frame(time_provider.elapsed(), frame_duration);

        // Effective FPS should be close to 60
        let fps = accumulator.effective_frame_rate()?;
        assert!((fps - 60.0).abs() < 0.001);

        // Add a long frame (100ms), FPS should drop
        time_provider.progress_time(Duration::from_millis(10));
        accumulator.add_frame(time_provider.elapsed(), Duration::from_millis(100));

        // Total time for 4 frames: 3 * (1/60) + 0.1 = 0.05 + 0.1 = 0.15s
        // Avg frame time: 0.15 / 4 = 0.0375s
        // Expected FPS: 1 / 0.0375 = 26.666...
        let fps = accumulator.effective_frame_rate()?;
        assert!((fps - (1.0 / 0.0375)).abs() < 0.001);

        Ok(())
    }

    #[test]
    fn effective_one_percent_low_frame_rate_is_correct() -> Result<(), MonitoringError> {
        let time_provider = Arc::new(TimeProvider::new());
        // Using a 10s window to ensure all frames are kept for this test.
        let accumulator = FrameTimeAccumulator::new(Arc::clone(&time_provider), 10.0)?;

        // Not enough frames for 1% low (less than 100 frames)
        accumulator.add_frame(time_provider.elapsed(), Duration::from_millis(16));
        assert!(accumulator.effective_one_percent_low_frame_rate().is_err());

        // Add 100 frames. 99 frames at ~60 FPS (16.666ms), 1 frame at 10 FPS (100ms)
        let sixty_fps_duration = Duration::from_secs_f32(1.0 / 60.0);
        for _ in 0..99 {
            accumulator.add_frame(time_provider.elapsed(), sixty_fps_duration);
            time_provider.progress_time(Duration::from_millis(1)); // Ensure distinct timestamps
        }
        let ten_fps_duration = Duration::from_millis(100);
        accumulator.add_frame(time_provider.elapsed(), ten_fps_duration);

        // The 1% longest frame is the 100ms one.
        // So, 1% low FPS should be 1.0 / 0.1s = 10 FPS.
        let low_fps = accumulator.effective_one_percent_low_frame_rate()?;
        assert!((low_fps - 10.0).abs() < 0.001, "Expected ~10 FPS, got {}", low_fps);

        // Add another 100 frames, all at ~60 FPS.
        // Now we have 200 frames. 199 at ~60FPS, 1 at 10 FPS.
        // The 1% longest frames are the 100ms one and one 16.666ms one.
        for _ in 0..100 {
            accumulator.add_frame(time_provider.elapsed(), sixty_fps_duration);
            time_provider.progress_time(Duration::from_millis(1));
        }

        // Avg of 1% longest: (0.1s + 1/60s) / 2 = (0.1 + 0.016666) / 2 = 0.116666 / 2 = 0.058333s
        // Expected 1% low FPS: 1 / 0.058333s = ~17.14 FPS
        let low_fps = accumulator.effective_one_percent_low_frame_rate()?;
        assert!(
            (low_fps - (1.0 / ((0.1 + (1.0 / 60.0)) / 2.0))).abs() < 0.001,
            "Expected ~17.14 FPS, got {}",
            low_fps
        );

        Ok(())
    }

    #[test]
    fn jank_frame_metrics_are_correct() -> Result<(), MonitoringError> {
        let time_provider = Arc::new(TimeProvider::new());
        let accumulator = FrameTimeAccumulator::new(Arc::clone(&time_provider), 10.0)?;
        let threshold = Duration::from_micros(16666); // ~16.6ms

        // No frames initially
        assert_eq!(accumulator.jank_frame_count(threshold)?, 0);
        assert_eq!(accumulator.jank_frame_percentage(threshold)?, 0.0);

        // Add a smooth frame
        accumulator.add_frame(time_provider.elapsed(), Duration::from_millis(16));
        time_provider.progress_time(Duration::from_millis(16));
        assert_eq!(accumulator.jank_frame_count(threshold)?, 0);
        assert_eq!(accumulator.jank_frame_percentage(threshold)?, 0.0);

        // Add a jank frame
        accumulator.add_frame(time_provider.elapsed(), Duration::from_millis(20));
        time_provider.progress_time(Duration::from_millis(20));
        assert_eq!(accumulator.jank_frame_count(threshold)?, 1);
        assert_eq!(accumulator.jank_frame_percentage(threshold)?, 50.0); // 1 out of 2 frames

        // Add another smooth frame
        accumulator.add_frame(time_provider.elapsed(), Duration::from_millis(10));
        time_provider.progress_time(Duration::from_millis(10));
        assert_eq!(accumulator.jank_frame_count(threshold)?, 1);
        assert!((accumulator.jank_frame_percentage(threshold)? - 33.33).abs() < 0.1); // 1 out of 3 frames

        Ok(())
    }
}
