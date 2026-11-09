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

/// Representation of a spatial area in sound infrastructure.
#[derive(Debug, Eq, PartialEq, Clone, Copy, Hash)]
pub enum Spatialization {
    /// Sound source is perceived as being in front of the listener.
    Front,
    /// Sound source is perceived as being in front and to the left of the listener.
    FrontLeft,
    /// Sound source is perceived as being in front and to the right of the listener.
    FrontRight,
    /// Sound source is perceived as being at the center, with no specific spatialization applied.
    Center, // No spatialization
    /// Sound source is perceived as being behind the listener.
    Rear,
    /// Sound source is perceived as being behind and to the left of the listener.
    RearLeft,
    /// Sound source is perceived as being behind and to the right of the listener.
    RearRight,
    /// Sound source is perceived as being directly to the right of the listener.
    Right,
    /// Sound source is perceived as being directly to the left of the listener.
    Left,
}
