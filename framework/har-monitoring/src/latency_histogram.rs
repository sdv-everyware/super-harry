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
use std::cmp;
use std::collections::BTreeMap;
use std::fmt;
use std::fmt::Debug;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering as AtomicOrdering;
use std::time::Duration;

/// Helper to count distribution of latencies in exponentially sized buckets.
pub struct LatencyHistogram {
    counters: BTreeMap<u32, AtomicU64>,
}

const MAX_BUCKET: u32 = 16;

impl Default for LatencyHistogram {
    fn default() -> Self {
        Self::new()
    }
}

impl LatencyHistogram {
    /// Creates a new `LatencyHistogram` with exponentially sized buckets.
    ///
    /// The buckets are defined by powers of 2, starting from 2^0 (1ms).
    ///
    /// The minimum latency recorded is anything less than 2ms. The buckets then
    /// double in size until 2^MAX_BUCKET ms. All latencies greater than or equal
    /// to 2^MAX_BUCKET ms are counted in the last bucket.

    pub fn new() -> Self {
        LatencyHistogram {
            counters: BTreeMap::from_iter(
                (0..=MAX_BUCKET).map(|bucket| (bucket, AtomicU64::new(0))),
            ),
        }
    }

    /// Records a latency in the appropriate bucket.
    ///
    /// If the latency is less than 2ms, it is counted in the first bucket. Otherwise, it is
    /// counted in the bucket corresponding to its base-2 logarithm of milliseconds, capped at
    /// `MAX_BUCKET`.

    pub fn increment(&self, latency: Duration) {
        if latency.as_millis() < 2 {
            if let Some(counter) = self.counters.get(&0) {
                counter.fetch_add(1, AtomicOrdering::Relaxed);
            }
            return;
        }
        let Some(latency_bucket) = latency.as_millis().checked_ilog2() else {
            warn!("Error recording latency, failed to get logarithm of millis {:?}", latency);
            return;
        };
        // The MAX_BUCKET is collective for all values exceeding its latency.
        let latency_bucket_capped = cmp::min(MAX_BUCKET, latency_bucket);
        let Some(counter) = self.counters.get(&latency_bucket_capped) else {
            warn!("Error recording latency, There is no bucket for latency {:?}", latency);
            return;
        };
        counter.fetch_add(1, AtomicOrdering::Relaxed);
    }

    /// Returns the aggregated count of latencies greater than (or same bucket as) provided threshold.
    pub fn approx_aggregated_count_greater_than(&self, latency: Duration) -> u64 {
        let mut aggregated_count = 0;
        for (bucket, count) in self.counters.iter() {
            let bucket_start = Duration::from_millis(2_u64.pow(*bucket));
            if bucket_start >= latency {
                aggregated_count += count.load(AtomicOrdering::Relaxed);
            }
        }
        aggregated_count
    }

    /// Returns an approximate latency for the given percentile [0.0, 1.0].
    pub fn approx_latency_percentile(&self, percentile: f64) -> Duration {
        let total_count: u64 =
            self.counters.values().map(|atomic| atomic.load(AtomicOrdering::Relaxed)).sum();
        // Number of recorded latencies to discard to meet percentile criteria.
        let mut count_until_percentile = total_count as f64 * (1.0 - percentile);
        for (bucket, count) in self.counters.iter().rev() {
            let bucket_count = count.load(AtomicOrdering::Relaxed);
            if bucket_count == 0 {
                continue;
            }
            count_until_percentile -= bucket_count as f64;
            if count_until_percentile.is_sign_negative() || count_until_percentile == 0.0 {
                return Duration::from_millis(2u64.pow(*bucket));
            };
        }
        Duration::ZERO
    }
}

/// Custom debug implementation to print human readable keys for the latency buckets.
impl Debug for LatencyHistogram {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut debug_map = f.debug_map();
        let mut counters_iter = self.counters.iter().peekable();
        if let Some((_, first_counter)) = counters_iter.next() {
            debug_map.entry(&"< 2ms", &first_counter.load(AtomicOrdering::Relaxed));
        }
        while let Some((bucket, counter)) = counters_iter.next() {
            let range_start = Duration::from_millis(2_u64.pow(*bucket));
            match counters_iter.peek() {
                Some((next_bucket, _)) => {
                    let range_end = Duration::from_millis(2_u64.pow(**next_bucket));
                    let range_string = format!("{:?} - {:?}", range_start, range_end);
                    debug_map.entry(&range_string, &counter.load(AtomicOrdering::Relaxed));
                }
                None => {
                    let range_string = format!("{:?} <", range_start);
                    debug_map.entry(&range_string, &counter.load(AtomicOrdering::Relaxed));
                }
            }
        }
        debug_map.finish()
    }
}

#[cfg(test)]
mod latency_histogram_tests {
    use super::*;
    use crate::monitoring_error::MonitoringError;

    #[test]
    fn records_latencies_and_returns_aggregated_count() {
        let histogram = LatencyHistogram::new();
        histogram.increment(Duration::ZERO);
        histogram.increment(Duration::from_millis(10));
        histogram.increment(Duration::from_millis(50));
        histogram.increment(Duration::from_millis(50));

        histogram.increment(Duration::from_millis(1024));
        histogram.increment(Duration::from_millis(1024));
        histogram.increment(Duration::from_millis(1024));
        histogram.increment(Duration::from_secs(4000));

        assert_eq!(histogram.approx_aggregated_count_greater_than(Duration::from_millis(1_000)), 4);
    }

    #[test]
    fn aggregates_latencies_and_returns_zero_if_none_above_threshold() {
        let histogram = LatencyHistogram::new();
        histogram.increment(Duration::ZERO);
        histogram.increment(Duration::from_millis(10));
        histogram.increment(Duration::from_millis(50));
        histogram.increment(Duration::from_millis(50));
        histogram.increment(Duration::from_millis(1024));
        histogram.increment(Duration::from_millis(1024));
        histogram.increment(Duration::from_millis(1024));

        assert_eq!(histogram.approx_aggregated_count_greater_than(Duration::from_millis(4096)), 0);
    }

    #[test]
    fn pretty_prints_latency_buckets() {
        let histogram = LatencyHistogram::new();
        histogram.increment(Duration::ZERO);
        histogram.increment(Duration::from_millis(3));
        histogram.increment(Duration::from_millis(10));
        histogram.increment(Duration::from_millis(50));
        histogram.increment(Duration::from_millis(50));
        histogram.increment(Duration::from_millis(1024));
        histogram.increment(Duration::from_millis(1024));
        histogram.increment(Duration::from_millis(1024));
        histogram.increment(Duration::from_secs(4000));

        let pretty_printed_histogram = format!("{:#?}", histogram);
        #[rustfmt::skip]
        assert_eq!(
            pretty_printed_histogram,
"{
    \"< 2ms\": 1,
    \"2ms - 4ms\": 1,
    \"4ms - 8ms\": 0,
    \"8ms - 16ms\": 1,
    \"16ms - 32ms\": 0,
    \"32ms - 64ms\": 2,
    \"64ms - 128ms\": 0,
    \"128ms - 256ms\": 0,
    \"256ms - 512ms\": 0,
    \"512ms - 1.024s\": 0,
    \"1.024s - 2.048s\": 3,
    \"2.048s - 4.096s\": 0,
    \"4.096s - 8.192s\": 0,
    \"8.192s - 16.384s\": 0,
    \"16.384s - 32.768s\": 0,
    \"32.768s - 65.536s\": 0,
    \"65.536s <\": 1,
}");
    }

    #[test]
    fn returns_approximate_latency_percentiles() -> Result<(), MonitoringError> {
        let histogram = LatencyHistogram::new();

        histogram.increment(Duration::from_millis(500));
        histogram.increment(Duration::from_secs(1));
        histogram.increment(Duration::from_secs(10));
        // 10 latencies of 3 millis and 10 latencies of 20 millis.
        for _ in 0..10 {
            histogram.increment(Duration::from_millis(3));
            histogram.increment(Duration::from_millis(20));
        }

        histogram.increment(Duration::from_secs(1));
        histogram.increment(Duration::from_millis(500));

        // Latencies recorded:
        // 10x3ms (0 - 40 pct)
        // 10x20ms (40 - 80 pct)
        // 2x500ms (80 - 88 pct)
        // 2x1s (88 - 96 pct)
        // 1x10s (96 - 100 pct)

        // 0th percentile returns lowest bucket with entry.
        assert_eq!(histogram.approx_latency_percentile(0.0), Duration::from_millis(2));
        assert_eq!(histogram.approx_latency_percentile(0.5), Duration::from_millis(16));
        assert_eq!(histogram.approx_latency_percentile(0.8), Duration::from_millis(256));
        assert_eq!(histogram.approx_latency_percentile(0.90), Duration::from_millis(512));
        assert_eq!(histogram.approx_latency_percentile(0.95), Duration::from_millis(512));
        assert_eq!(histogram.approx_latency_percentile(1.0), Duration::from_millis(8_192));
        Ok(())
    }
}
