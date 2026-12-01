/*
 * Copyright (C) 2026 The Android Open Source Project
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

//! Module for animation-related types.

use std::sync::Arc;

/// A type-safe wrapper for an animation name.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AnimationName(pub(crate) Arc<str>);

impl From<Arc<str>> for AnimationName {
    fn from(s: Arc<str>) -> Self {
        AnimationName(s)
    }
}

impl From<String> for AnimationName {
    fn from(s: String) -> Self {
        AnimationName(Arc::from(s.into_boxed_str()))
    }
}

impl From<&str> for AnimationName {
    fn from(s: &str) -> Self {
        AnimationName(Arc::from(s))
    }
}

impl AsRef<str> for AnimationName {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl std::ops::Deref for AnimationName {
    type Target = str;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::fmt::Display for AnimationName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}
