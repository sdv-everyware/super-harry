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

//! The latency_tokens module provides a token-based approach to measuring latency. In essence
//! tokens are created by and connected to the monitoring framework, using their own lifetime
//! to measure time between different events.

// The drop_token implementation is not currently in use.
// pub mod drop_token;

///
/// The resolution token module.
///
pub mod resolution_token;
