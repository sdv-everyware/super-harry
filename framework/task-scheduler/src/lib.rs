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

//! A task scheduler to keep track of scheduling and executing tasks.
use chrono::Duration;
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration as StdDuration, Instant};

struct ScheduledTask {
    execute_at: Instant,
    task: Box<dyn FnOnce() + Send>,
    cancelled: Arc<Mutex<bool>>,
}

impl PartialEq for ScheduledTask {
    fn eq(&self, other: &Self) -> bool {
        self.execute_at == other.execute_at
    }
}

impl Eq for ScheduledTask {}

impl PartialOrd for ScheduledTask {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ScheduledTask {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.execute_at.cmp(&other.execute_at)
    }
}

/// A guard-like structure that cancels the scheduled task when it falls out of scope.
#[derive(Clone)]
pub struct TaskGuard {
    cancelled: Arc<Mutex<bool>>,
}

impl Drop for TaskGuard {
    fn drop(&mut self) {
        let mut cancelled = self.cancelled.lock().unwrap();
        *cancelled = true;
    }
}

/// Struct to hold the tasks which are scheduled to be run
pub struct TaskScheduler {
    tasks: Arc<Mutex<BinaryHeap<Reverse<ScheduledTask>>>>, // priority deque, sorted by time
    tx: mpsc::Sender<()>,
    exit_thread: Arc<AtomicBool>,
}

/// A Task Scheduler implementation that replaces the timer crate
/// The TaskScheduler keeps track of tasks using a priority deque for efficient sorting
/// TaskScheduler has a worker thread that is woken up when
/// 1) An mpsc::channel rx is triggered
/// 2) The next timeout has been reached
///
/// After the thread is awoken, it checks tasks from the top of the deque and compares their
/// time delay
/// To the current time.
///
/// When a task is ready to be executed, it is popped off the deque, and its guard will drop when
/// It falls out of scope.
impl TaskScheduler {
    /// Schedules a task to be executed after a delay.
    pub fn schedule_with_delay<F>(&self, delay: Duration, task: F) -> TaskGuard
    where
        F: FnOnce() + Send + 'static,
    {
        let execute_at = Instant::now() + delay.to_std().unwrap();
        let cancelled = Arc::new(Mutex::new(false));
        let cancelled_clone = cancelled.clone();

        let scheduled_task = ScheduledTask { execute_at, task: Box::new(task), cancelled };

        let mut tasks = self.tasks.lock().unwrap();
        tasks.push(Reverse(scheduled_task));

        self.tx.send(()).expect("TaskScheduler Timer died."); //wake up the worker

        TaskGuard { cancelled: cancelled_clone }
    }
}

impl Default for TaskScheduler {
    fn default() -> Self {
        let tasks = Arc::new(Mutex::new(BinaryHeap::<Reverse<ScheduledTask>>::new()));
        let (tx, rx) = mpsc::channel();

        let exit_thread = Arc::new(AtomicBool::new(false));
        let exit_thread_clone = exit_thread.clone();

        let tasks_clone = tasks.clone();

        // Start a background thread to execute scheduled tasks.
        let _ = thread::spawn(move || {
            loop {
                if exit_thread_clone.load(Ordering::SeqCst) {
                    break;
                }

                // Calculate the timeout
                let timeout = {
                    let tasks = tasks_clone.lock().unwrap();
                    if let Some(task) = tasks.peek() {
                        task.0.execute_at.saturating_duration_since(Instant::now())
                    } else {
                        StdDuration::from_secs(u64::MAX) // Wait forever if no tasks
                    }
                };

                match rx.recv_timeout(timeout) {
                    Ok(_) | Err(mpsc::RecvTimeoutError::Timeout) => {
                        let now = Instant::now();
                        let mut tasks = tasks_clone.lock().unwrap();

                        // Evaluate the tasks at the top of the queue.
                        // If a task is ready, pop it off the queue and execute if it wasn't
                        // cancelled.
                        // Cancelled tasks will be dropped when they fall out of scope.
                        while let Some(task) = tasks.peek() {
                            if task.0.execute_at <= now {
                                let to_execute = tasks.pop().unwrap().0;

                                let cancelled = *to_execute.cancelled.lock().unwrap();
                                if !cancelled {
                                    (to_execute.task)();
                                }
                            } else {
                                break;
                            }
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }

                std::thread::yield_now();
            }
        });

        TaskScheduler { tasks, tx, exit_thread }
    }
}

impl Drop for TaskScheduler {
    fn drop(&mut self) {
        self.exit_thread.store(true, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;
    use std::sync::atomic::Ordering;
    use std::sync::mpsc;
    use std::time::Duration as StdDuration;

    #[test]
    fn test_task_execution() {
        let scheduler = TaskScheduler::default();
        let (tx, rx) = mpsc::channel();
        let start_time = Instant::now();
        let delay = Duration::milliseconds(100);

        let _guard = scheduler.schedule_with_delay(delay, move || {
            tx.send(Instant::now()).unwrap();
        });

        if let Ok(execution_time) = rx.recv_timeout(StdDuration::from_millis(500)) {
            let elapsed = execution_time.duration_since(start_time);
            let expected_duration = delay.to_std().unwrap();

            assert!(elapsed >= expected_duration);
        } else {
            panic!("Task did not execute within timeout");
        }
    }

    #[test]
    fn test_task_cancellation() {
        let scheduler = TaskScheduler::default();
        let cancelled = Arc::new(AtomicBool::new(false));
        let cancelled_clone = cancelled.clone();

        let guard = scheduler.schedule_with_delay(Duration::milliseconds(500), move || {
            cancelled_clone.store(true, Ordering::SeqCst);
        });

        drop(guard);

        std::thread::sleep(StdDuration::from_millis(700));

        assert!(!cancelled.load(Ordering::SeqCst));
    }

    #[test]
    fn test_task_guard_clone_cancellation() {
        let scheduler = TaskScheduler::default();
        let cancelled = Arc::new(AtomicBool::new(false));
        let cancelled_clone = cancelled.clone();

        let guard = scheduler.schedule_with_delay(Duration::milliseconds(500), move || {
            cancelled_clone.store(true, Ordering::SeqCst);
        });

        let guard2 = guard.clone();
        drop(guard2);
        std::thread::sleep(StdDuration::from_millis(700));

        assert!(!cancelled.load(Ordering::SeqCst));
    }

    #[test]
    fn test_task_order() {
        let scheduler = TaskScheduler::default();
        let (tx, rx) = mpsc::channel();

        let guard1 = scheduler.schedule_with_delay(Duration::milliseconds(100), {
            let tx = tx.clone();
            move || {
                tx.send(1).unwrap();
            }
        });

        let guard2 = scheduler.schedule_with_delay(Duration::milliseconds(20), move || {
            tx.send(2).unwrap();
        });

        if let Ok(result) = rx.recv_timeout(StdDuration::from_millis(50)) {
            assert_eq!(result, 2);
        } else {
            panic!("Task with smaller delay did not execute first.");
        }

        drop(guard1);
        drop(guard2);
    }

    #[test]
    fn test_task_not_executed_if_guard_dropped() {
        let scheduler = TaskScheduler::default();
        let executed = Arc::new(AtomicBool::new(false));
        let executed_clone = executed.clone();

        let guard = scheduler.schedule_with_delay(Duration::milliseconds(100), move || {
            executed_clone.store(true, Ordering::SeqCst);
        });

        drop(guard);

        std::thread::sleep(StdDuration::from_millis(200));

        assert!(!executed.load(Ordering::SeqCst));
    }

    #[test]
    fn test_scheduler_drop() {
        let (tx, rx) = mpsc::channel();
        {
            let scheduler = TaskScheduler::default();
            scheduler.schedule_with_delay(Duration::milliseconds(100), move || {
                tx.send(()).unwrap();
            });
        }
        assert!(rx.recv_timeout(StdDuration::from_millis(200)).is_err());
    }

    #[test]
    fn test_scheduler_concurrent_stress() {
        let scheduler = Arc::new(TaskScheduler::default());
        let (tx, rx) = mpsc::channel();
        let num_threads = 10;
        let tasks_per_thread = 20;

        let mut handles = vec![];

        for i in 0..num_threads {
            let scheduler_clone = scheduler.clone();
            let tx_clone = tx.clone();
            handles.push(thread::spawn(move || {
                let mut guards = Vec::new();
                for j in 0..tasks_per_thread {
                    let delay = Duration::milliseconds((i * 10 + j) as i64);
                    let tx_for_task = tx_clone.clone();
                    let guard = scheduler_clone.schedule_with_delay(delay, move || {
                        let _ = tx_for_task.send(());
                    });
                    guards.push(guard);
                    // Yield occasionally to encourage interleaving
                    if j % 5 == 0 {
                        thread::yield_now();
                    }
                }
                // Keep guards alive until the thread finishes (which is fast, but better than
                // immediate drop)
                // Actually, we should probably wait a bit or just return them?
                // Since this thread just schedules and exits, if we drop guards here, they cancel.
                // We need to keep them alive until tasks execute.
                // But tasks execute on the scheduler thread.
                // The delay is up to ~200ms.
                // We can just sleep here enough to cover the max delay + buffer.
                thread::sleep(StdDuration::from_millis(500));
            }));
        }

        let total_tasks = num_threads * tasks_per_thread;
        for _ in 0..total_tasks {
            rx.recv_timeout(StdDuration::from_secs(30))
                .expect("Timed out waiting for concurrent tasks");
        }

        for handle in handles {
            handle.join().unwrap();
        }
    }
}
