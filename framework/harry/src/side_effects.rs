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

use har_platform_api::commlib::api::{DocumentSwitch, DocumentUpdate, GenericResponse};
use har_platform_api::commlib::responder::ChannelResponder;

/// `SideEffects` in the `harry` library provide a mechanism for application developers to change
/// `harry` library internal state which is not otherwise available.
/// For example, a custom `SideEffect` could change the current `harry` document design.
pub enum SideEffects<CustomType> {
    /// Document swap side-effect is processed internally.
    SwapDocument(DocumentSwitch, ChannelResponder<GenericResponse>),
    /// Custom side effects are dispatched to the side effects receiver for processing.
    Custom(CustomType),
    /// Save and load document side-effect is processed internally.
    SaveAndLoadDocument(DocumentUpdate, ChannelResponder<GenericResponse>),
}
