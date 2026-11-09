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

use grpcio::{ChannelBuilder, EnvBuilder};
use harry_control_api::driver_ui::MAX_DOCUMENT_SIZE;
use std::sync::Arc;
use std::time::Duration;

/// Creates a channel with default settings.
pub fn build_channel() -> ChannelBuilder {
    ChannelBuilder::new(Arc::new(EnvBuilder::new().build()))
        .max_receive_message_len(MAX_DOCUMENT_SIZE as _)
        .max_send_message_len(MAX_DOCUMENT_SIZE as _)
        .initial_reconnect_backoff(Duration::from_millis(10))
        .max_reconnect_backoff(Duration::from_millis(50))
}
