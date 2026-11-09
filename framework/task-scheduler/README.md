# Task Scheduler

This crate provides a simple task scheduler for executing functions (tasks)
after a specified delay. It uses a background thread and a priority queue to
manage and run scheduled tasks.

## Overview

The `TaskScheduler` is designed to replace simpler timer mechanisms with a more
robust solution that can handle multiple scheduled tasks efficiently. It ensures
that tasks are executed at or after their scheduled time.

Key features include:

- Scheduling tasks with a specific delay.
- A `TaskGuard` mechanism that allows for cancellation of a scheduled task if
  the guard is dropped before the task executes.
- A background worker thread that manages task execution without blocking the
  main thread.
- Use of a `BinaryHeap` (priority queue) to efficiently manage tasks sorted by
  their execution time.

## Key Components

- **`TaskScheduler` Struct**: The main entry point for scheduling tasks.

  - It holds a shared, thread-safe priority queue (`BinaryHeap`) of
    `ScheduledTask`s.
  - It uses an `mpsc::channel` to signal its worker thread when new tasks are
    added or when it needs to re-evaluate timeouts.
  - Manages an `AtomicBool` (`exit_thread`) to signal the worker thread to
    terminate when the `TaskScheduler` is dropped.

- **`ScheduledTask` Struct**: Represents a task to be executed.

  - `execute_at`: An `Instant` specifying when the task should run.
  - `task`: A `Box<dyn FnOnce() + Send>` holding the closure to be executed.
  - `cancelled`: An `Arc<Mutex<bool>>` shared with its `TaskGuard` to indicate
    if the task has been cancelled.

- **`TaskGuard` Struct**: A guard object returned when a task is scheduled.

  - It holds an `Arc<Mutex<bool>>` that points to the `cancelled` flag of its
    associated `ScheduledTask`.
  - When a `TaskGuard` is dropped, it sets the `cancelled` flag to `true`,
    preventing the task from executing if it hasn't already started.
  - `TaskGuard` is cloneable; the task is only truly cancelled when all clones
    of its guard (and the original) are dropped.

## How it Works

1. **Initialization**: A `TaskScheduler` is typically created using
   `TaskScheduler::default()`. This spawns a background worker thread.

1. **Scheduling**: `scheduler.schedule_with_delay(delay, task_closure)` is
   called.

   - A `ScheduledTask` is created with the execution time and the task closure.
   - A `TaskGuard` is created, sharing a cancellation flag with the
     `ScheduledTask`.
   - The `ScheduledTask` is added to the priority queue (ordered by `execute_at`
     time).
   - The worker thread is signaled via the MPSC channel.

1. **Worker Thread Loop**:

   - The worker thread waits for a signal on the MPSC channel or for the timeout
     of the next task in the queue.
   - When awakened, it checks the priority queue.
   - If tasks are due (their `execute_at` time is in the past or now), they are
     popped from the queue.
   - Before executing a task, it checks its `cancelled` flag. If not cancelled,
     the task closure is called.
   - The loop continues until the `TaskScheduler` is dropped, which signals the
     worker thread to exit.

## Usage

```rust
use task_scheduler::TaskScheduler;
use chrono::Duration;
use std::thread;
use std::time::Duration as StdDuration;

fn main() {
    let scheduler = TaskScheduler::default();

    println!("Scheduling a task to run in 100ms.");
    let _guard1 = scheduler.schedule_with_delay(Duration::milliseconds(100), || {
        println!("Task 1 executed!");
    });

    println!("Scheduling a task to run in 50ms, then cancelling it.");
    let guard2 = scheduler.schedule_with_delay(Duration::milliseconds(50), || {
        println!("Task 2 executed! (This should not happen if cancelled)");
    });
    drop(guard2); // Cancel Task 2

    println!("Scheduling a task to run in 200ms.");
    let _guard3 = scheduler.schedule_with_delay(Duration::milliseconds(200), || {
        println!("Task 3 executed!");
    });

    // Keep the main thread alive to allow tasks to execute
    thread::sleep(StdDuration::from_millis(500));
    println!("Done.");
}
```

This crate provides a reliable way to schedule and manage delayed execution of
tasks in a non-blocking manner.

License
-------

Copyright 2025 The Android Open Source Project

Licensed under the Apache License, Version 2.0 (the "License");
you may not use this file except in compliance with the License.
You may obtain a copy of the License at

     http://www.apache.org/licenses/LICENSE-2.0

Unless required by applicable law or agreed to in writing, software
distributed under the License is distributed on an "AS IS" BASIS,
WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
See the License for the specific language governing permissions and
limitations under the License.
