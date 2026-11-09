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
use log::error;
use std::collections::VecDeque;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering as AtomicOrdering;
use std::sync::Arc;
use std::sync::RwLock;

/// Newtype to help readability and understanding, representing elapsed seconds from some
/// point in time. (In production this would generally be seconds since application start).
#[derive(Debug)]
pub struct Seconds(pub u64);

/// Utility to keep track of event rates. Events are aggregated per elapsed second, storing history
/// over the last X seconds, so that when rates are fetched, calling code can specify interval.
#[derive(Debug)]
pub struct EventRateCounter {
    time_provider: Arc<TimeProvider>,

    /// The maximum amount of entries which should be retained in the counter history.
    max_retained_entries: usize,

    /// History of event rates, each entry contains a counter, for the number of events,
    /// ordered by elapsed seconds.
    counter_history: RwLock<VecDeque<(Seconds, Arc<AtomicU64>)>>,
}

impl EventRateCounter {
    /// Creates a new event rate counter.
    pub fn new(
        time_provider: Arc<TimeProvider>,
        max_retained_seconds: Seconds,
    ) -> Result<Self, MonitoringError> {
        if max_retained_seconds.0 == 0 {
            return Err(MonitoringError::from("Can not create event rate counter with size ZERO"));
        }

        let max_retained_entries = max_retained_seconds.0 as usize + 1;
        Ok(EventRateCounter {
            time_provider,
            max_retained_entries,
            // Capacity set to one larger than max_retained_entries since behavior for new entry
            // is ADD -> TRUNCATE (temporarily requiring one element more than max retained).
            counter_history: RwLock::new(VecDeque::with_capacity(max_retained_entries + 1)),
        })
    }

    fn get_current_counter(&self) -> Result<Arc<AtomicU64>, MonitoringError> {
        let current_second = self.time_provider.elapsed().as_secs();
        let queue_read_lock = self.counter_history.read()?;
        if let Some((entry_second, entry_counter)) = queue_read_lock.front() {
            if entry_second.0 == current_second {
                return Ok(Arc::clone(entry_counter));
            }
        }
        drop(queue_read_lock);
        // Current latest counter either did not exist, or did not match current second.
        // A new entry needs to be added.

        let mut queue_write_lock = self.counter_history.write()?;
        // Note: We have to re-validate first entry since more than one thread could have reached
        // this point while swapping from read to write-locks.
        if let Some((entry_second, entry_counter)) = queue_write_lock.front() {
            if entry_second.0 == current_second {
                return Ok(Arc::clone(entry_counter));
            }
        }
        let new_counter = Arc::new(AtomicU64::new(0));
        queue_write_lock.push_front((Seconds(current_second), Arc::clone(&new_counter)));
        queue_write_lock.truncate(self.max_retained_entries);
        Ok(new_counter)
    }

    /// Increments the counter with a single event having occurred.
    pub fn increment(&self) {
        match self.get_current_counter() {
            Ok(counter) => {
                counter.fetch_add(1, AtomicOrdering::Relaxed);
            }
            Err(err) => {
                error!("Error incrementing event rate counter {:?}", err);
            }
        };
    }

    /// Returns the aggregated event rate over specified number of seconds.
    /// NOTE: Event rate always excludes events for the current second since it will be partially
    /// completed, and maximum granularity in the struct is 1 second.
    pub fn event_rate(&self, period_length_seconds: Seconds) -> Result<f64, MonitoringError> {
        if period_length_seconds.0 >= self.max_retained_entries as u64 {
            return Err(MonitoringError::from(
                "Requested event rate for period longer than the maximum stored period.",
            ));
        }
        let current_second = self.time_provider.elapsed().as_secs();
        let requested_period_start = current_second.saturating_sub(period_length_seconds.0);

        let mut agg_count = 0u64;
        let queue_read_lock = self.counter_history.read()?;
        for (entry_seconds, counter) in queue_read_lock.iter() {
            if entry_seconds.0 == current_second {
                continue;
            }
            if entry_seconds.0 < requested_period_start {
                break;
            }
            agg_count += counter.load(AtomicOrdering::Relaxed);
        }
        Ok(agg_count as f64 / period_length_seconds.0 as f64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn counts_event_rate_over_given_span() -> Result<(), MonitoringError> {
        let time_provider = Arc::new(TimeProvider::new());

        let event_rate_counter = EventRateCounter::new(Arc::clone(&time_provider), Seconds(10))?;

        event_rate_counter.increment();
        event_rate_counter.increment();
        time_provider.progress_time(Duration::from_millis(500)); // Time: 0.5

        // Returns 0 since the current second is not included in count.
        assert_eq!(event_rate_counter.event_rate(Seconds(3))?, 0.0);

        time_provider.progress_time(Duration::from_secs(1)); // Time: 1.5

        event_rate_counter.increment();
        event_rate_counter.increment();
        time_provider.progress_time(Duration::from_secs(1)); // Time: 2.5

        // All previous 4 increments are within the 3 second span.
        assert_eq!(event_rate_counter.event_rate(Seconds(3))?, 4.0 / 3.0);

        event_rate_counter.increment();
        time_provider.progress_time(Duration::from_secs(2)); // Time 4.5

        // The first 2 events are out of the 3 second range. There is 1 new event.
        assert_eq!(event_rate_counter.event_rate(Seconds(3))?, 1.0);

        // In total there was 5 events over 10 seconds.
        assert_eq!(event_rate_counter.event_rate(Seconds(10))?, 5.0 / 10.0);

        Ok(())
    }

    #[test]
    fn with_events_expiring_drops_old_counts_from_memory() -> Result<(), MonitoringError> {
        let time_provider = Arc::new(TimeProvider::new());

        let event_rate_counter = EventRateCounter::new(Arc::clone(&time_provider), Seconds(3))?;

        event_rate_counter.increment();
        time_provider.progress_time(Duration::from_secs(1));

        event_rate_counter.increment();
        time_provider.progress_time(Duration::from_secs(1));

        event_rate_counter.increment();
        time_provider.progress_time(Duration::from_secs(1));

        assert_eq!(event_rate_counter.event_rate(Seconds(3))?, 1.0);

        time_provider.progress_time(Duration::from_secs(1));
        assert_eq!(event_rate_counter.event_rate(Seconds(3))?, 2.0 / 3.0);
        Ok(())
    }

    #[test]
    fn does_not_allow_getting_rate_for_more_than_max_entries() -> Result<(), MonitoringError> {
        let time_provider = Arc::new(TimeProvider::new());

        let event_rate_counter = EventRateCounter::new(Arc::clone(&time_provider), Seconds(3))?;

        assert!(event_rate_counter.event_rate(Seconds(4)).is_err());
        assert_eq!(event_rate_counter.event_rate(Seconds(3))?, 0.0);

        Ok(())
    }
}
