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

use std::time::Instant;

#[derive(Debug)]
pub struct HarGlMetrics {
    context_start_time: Instant,
    total_buffer_swaps: u64,
    fence_timeouts: u64,

    last_buffer_swap_second: u64,
    // 0: Last second page flips, 1: Current second page flips.
    buffer_swaps_current_and_last_second: (u32, u32),
}

#[allow(dead_code)]
#[derive(Debug)]
pub struct HarGlStats {
    avg_fps_since_start: u32,
    current_fps: u32,
}

impl HarGlMetrics {
    pub fn new() -> Self {
        let now = Instant::now();
        HarGlMetrics {
            context_start_time: now,
            total_buffer_swaps: 0,
            fence_timeouts: 0,
            last_buffer_swap_second: 0,
            buffer_swaps_current_and_last_second: (0, 0),
        }
    }

    pub fn buffer_swap(&mut self) {
        let now = Instant::now();
        let elapsed_seconds = now.duration_since(self.context_start_time).as_secs();

        if elapsed_seconds != self.last_buffer_swap_second {
            self.last_buffer_swap_second = elapsed_seconds;
            self.buffer_swaps_current_and_last_second.0 =
                self.buffer_swaps_current_and_last_second.1;
            self.buffer_swaps_current_and_last_second.1 = 0;
        }

        self.total_buffer_swaps += 1;
        self.buffer_swaps_current_and_last_second.1 += 1;
    }

    pub fn increment_fence_timeouts(&mut self) {
        self.fence_timeouts += 1;
    }

    pub fn stats(&self) -> Option<HarGlStats> {
        let now = Instant::now();
        let seconds_since_start = now.duration_since(self.context_start_time).as_secs_f64();
        if seconds_since_start == 0.0 {
            return None;
        }
        Some(HarGlStats {
            avg_fps_since_start: (self.total_buffer_swaps as f64 / seconds_since_start).floor()
                as u32,
            current_fps: self.buffer_swaps_current_and_last_second.0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;
    use std::time::Duration;

    #[test]
    fn test_metrics_initialization() {
        let metrics = HarGlMetrics::new();
        assert_eq!(metrics.total_buffer_swaps, 0);
        assert_eq!(metrics.last_buffer_swap_second, 0);
        assert_eq!(metrics.buffer_swaps_current_and_last_second, (0, 0));

        if let Some(stats) = metrics.stats() {
            assert_eq!(stats.current_fps, 0);
            assert_eq!(stats.avg_fps_since_start, 0);
        }
    }

    #[test]
    fn test_buffer_swap_increments_counts() {
        let mut metrics = HarGlMetrics::new();

        metrics.buffer_swap();
        assert_eq!(metrics.total_buffer_swaps, 1);
        assert_eq!(metrics.buffer_swaps_current_and_last_second.1, 1);

        metrics.buffer_swap();
        assert_eq!(metrics.total_buffer_swaps, 2);
        assert_eq!(metrics.buffer_swaps_current_and_last_second.1, 2);
    }

    #[test]
    fn test_stats_calculation() {
        let mut metrics = HarGlMetrics::new();

        // We need to simulate time passing to get stats.
        // Since we can't easily mock Instant without refactoring, we'll sleep a tiny bit.
        // But 0 seconds results in None.

        thread::sleep(Duration::from_millis(10));

        metrics.buffer_swap();

        // Wait a bit more to ensure > 0.0s
        thread::sleep(Duration::from_millis(10));

        let stats = metrics.stats();
        assert!(stats.is_some());
        let stats = stats.unwrap();

        // Check Debug impl
        let debug_str = format!("{:?}", stats);
        assert!(debug_str.contains("HarGlStats"));
        assert!(debug_str.contains("avg_fps_since_start"));

        // Basic value checks
        // current_fps requires > 1s to be populated (it shows last second's count)
        // so it will likely be 0 here.
        assert_eq!(stats.current_fps, 0);
        // avg_fps_since_start should be valid (1 frame / ~0.02s = ~50fps)
        assert!(stats.avg_fps_since_start > 0);

        // Check HarGlMetrics debug impl
        let debug_metrics = format!("{:?}", metrics);
        assert!(debug_metrics.contains("HarGlMetrics"));
    }
}
