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
use std::sync::mpsc::{Receiver, RecvError};

/// An iterator that consumes a `Receiver` and yields vectors of all currently available items.
/// If no items are available, it blocks until at least one item is received.
#[derive(Debug)]
pub struct IterAvailable<T> {
    rx: Receiver<T>,
}

/// An iterator that consumes a `Receiver` and yields the last available item, prioritizing "important" items.
/// Deprecated: This iterator is scheduled to be removed in favor of using `IterAvailable`.
#[derive(Debug)]
pub struct IterLast<T> {
    rx: Receiver<T>,
}

/// Trait to be implemented for items in the message that we iterate with IterLast.
/// Deprecated: This trait scheduled to be removed in favor of using IterAvailable.
#[deprecated]
pub trait Importance {
    /// Tells if the message is so important we should not miss it even if there is a backpressure on the renderer.
    fn is_important(&self) -> bool;
}

/// An extension trait for `std::sync::mpsc::Receiver`.
/// Provides a method to receive all currently pending items in a blocking manner.
trait RecvAvailable<T> {
    /// Returns all pending items in a vector or block for a new message.
    fn recv_available(&self) -> Result<Vec<T>, RecvError>;
}

/// Extension trait for a Receiver.
/// Deprecated: This trait scheduled to be removed in favor of using IterAvailable.
#[deprecated]
pub trait RecvLast<T> {
    /// Returns the last pending item from this receiver.
    /// This works the same way as `Receiver::recv(..)`: blocks for a message or returns RecvError if the channel is broken.
    /// In case there are other pending messages, it will try_recv them all and return the last one.
    /// All other items are dropped.
    fn recv_last(&self) -> Result<T, RecvError>;
}

/// Implements an iterator that returns vectors of available items from the underlying `Receiver`.
impl<T> Iterator for IterAvailable<T> {
    type Item = Vec<T>;

    fn next(&mut self) -> Option<Vec<T>> {
        self.rx.recv_available().ok()
    }
}

/// Converts a Receiver<T> to an IterAvailable<T> to iterate on batches of already available data.
impl<T> IterAvailable<T> {
    /// The available items, waiting at most `timeout` for the first: an empty batch when
    /// nothing arrived in time, None when the channel is closed.
    pub fn next_within(&mut self, timeout: std::time::Duration) -> Option<Vec<T>> {
        match self.rx.recv_timeout(timeout) {
            Ok(first) => {
                let mut result = vec![first];
                while let Ok(item) = self.rx.try_recv() {
                    result.push(item);
                }
                Some(result)
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Some(Vec::new()),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => None,
        }
    }
}

impl<T> From<Receiver<T>> for IterAvailable<T> {
    fn from(value: Receiver<T>) -> Self {
        IterAvailable { rx: value }
    }
}

/// Implements the `RecvAvailable` trait for `std::sync::mpsc::Receiver`.
/// This allows calling `recv_available()` on a standard receiver to get all pending messages.
impl<T> RecvAvailable<T> for Receiver<T> {
    fn recv_available(&self) -> Result<Vec<T>, RecvError> {
        // Block and receive one item.
        let first = self.recv()?;

        let mut result: Vec<T> = vec![first];
        loop {
            let tmp = self.try_recv();

            match tmp {
                Ok(message) => {
                    result.push(message);
                }
                Err(_) => {
                    // Error doesn't matter, we have a result.
                    return Ok(result);
                }
            }
        }
    }
}

/// Implements an iterator that returns the last available item from the underlying `Receiver`,
/// giving precedence to items marked as important by the `Importance` trait.
#[allow(deprecated)]
impl<T: Importance> Iterator for IterLast<T> {
    type Item = T;

    fn next(&mut self) -> Option<T> {
        self.rx.recv_last().ok()
    }
}

/// Converts a `Receiver<T>` into an `IterLast<T>` where `T` implements `Importance`.
/// Deprecated: This conversion is scheduled to be removed.
#[allow(deprecated)]
impl<T: Importance> From<Receiver<T>> for IterLast<T> {
    fn from(value: Receiver<T>) -> Self {
        IterLast { rx: value }
    }
}

/// Implements the `RecvLast` trait for `std::sync::mpsc::Receiver` where the item type `T` implements `Importance`.
/// Deprecated: This implementation is scheduled to be removed.
#[allow(deprecated)]
impl<T: Importance> RecvLast<T> for Receiver<T> {
    fn recv_last(&self) -> Result<T, RecvError> {
        let mut result: T = self.recv()?;

        if result.is_important() {
            return Ok(result);
        }

        let mut dropped_frames = 0;
        loop {
            let tmp = self.try_recv();

            match tmp {
                Ok(ok) => {
                    if ok.is_important() {
                        return Ok(ok);
                    } else {
                        result = ok;
                        dropped_frames += 1;
                    }
                }
                Err(_) => {
                    if dropped_frames > 0 {
                        warn!("Warning: Dropped {} frames", &dropped_frames);
                    }
                    // Error doesn't matter, we have a result.
                    return Ok(result);
                }
            }
        }
    }
}

#[cfg(test)]
mod test {
    #[allow(deprecated)]
    use crate::utils::channel_ext::{Importance, IterAvailable, IterLast, RecvLast};
    use std::sync::mpsc::channel;
    use std::sync::{Arc, Mutex};
    use std::thread;

    #[allow(deprecated)]
    // Only "3" is important.
    impl Importance for i32 {
        fn is_important(&self) -> bool {
            *self == 3
        }
    }

    #[test]
    fn test_into_available_iter_receive_all() {
        let (tx, rx) = channel();
        tx.send(1).unwrap();
        tx.send(2).unwrap();
        let mut available = IterAvailable::from(rx);
        assert_eq!(available.next().unwrap(), vec![1, 2]);
    }

    #[test]
    fn test_into_available_iter_wont_miss_important() {
        let (tx, rx) = channel();
        tx.send(1).unwrap();
        // injecting not-last, but important item.
        tx.send(3).unwrap();
        tx.send(2).unwrap();
        let mut iterator = IterAvailable::from(rx);
        assert_eq!(iterator.next().unwrap(), vec![1, 3, 2]);
    }

    #[allow(deprecated)]
    #[test]
    fn test_receive_last() {
        let (tx, rx) = channel();
        tx.send(1).unwrap();
        tx.send(2).unwrap();
        assert_eq!(rx.recv_last().unwrap(), 2);
    }

    #[test]
    fn test_into_iter_last() {
        let (tx, rx) = channel();
        tx.send(1).unwrap();
        tx.send(2).unwrap();
        assert_eq!(IterLast::from(rx).next().unwrap(), 2);
    }

    #[test]
    fn test_into_iter_last_wont_miss_important() {
        let (tx, rx) = channel();
        tx.send(1).unwrap();
        // injecting not-last, but important item.
        tx.send(3).unwrap();
        tx.send(2).unwrap();
        let mut iterator = IterLast::from(rx);
        assert_eq!(iterator.next().unwrap(), 3);
        assert_eq!(iterator.next().unwrap(), 2);
    }

    #[test]
    fn test_into_iter_last_receive_blocks() {
        let (tx, rx) = channel();
        // Lock the worker thread to confirm there is no data before it.
        let mutex = Arc::new(Mutex::new(()));
        let local_mutex = mutex.clone();
        let local_lock = local_mutex.lock();

        let join_handle = thread::spawn(move || {
            let _lock = mutex.lock();
            tx.send(1).unwrap();
        });
        // We should not see the value yet
        assert!(rx.try_recv().is_err());
        // Drop the lock and wait for the worker to complete.
        drop(local_lock);
        join_handle.join().expect("Worker thread failed.");
        // But we should block for it.
        assert_eq!(IterLast::from(rx).next().unwrap(), 1);
    }
}
