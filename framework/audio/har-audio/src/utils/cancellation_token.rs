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

use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct CancellationToken {
    /// Note: boolean indicating cancellation is in an Arc so that clones
    /// of an instance are connected to the same value.
    cancelled: Arc<AtomicBool>,
}

impl CancellationToken {
    /// Creates a new CancellationToken
    /// The instance can safely be `clone()`d, and clones will refer to the token.
    pub fn new() -> Self {
        CancellationToken { cancelled: Arc::new(AtomicBool::new(false)) }
    }

    /// Returns whether the token has been cancelled
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    /// Cancels the token
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed)
    }
}

#[cfg(test)]
mod cancellation_token_tests {
    use super::CancellationToken;

    #[test]
    fn token_is_possible_to_cancel() {
        let token = CancellationToken::new();

        assert!(!token.is_cancelled());

        token.cancel();

        assert!(token.is_cancelled());
    }

    #[test]
    fn cancelling_token_cancels_clones() {
        let token = CancellationToken::new();
        let token_clone = token.clone();

        assert!(!token_clone.is_cancelled());

        token.cancel();

        assert!(token_clone.is_cancelled());
    }

    #[test]
    fn cancelling_clone_cancels_original_token() {
        let token = CancellationToken::new();
        let token_clone = token.clone();

        assert!(!token.is_cancelled());

        token_clone.cancel();

        assert!(token.is_cancelled());
    }
}
