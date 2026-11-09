// Copyright (C) 2024 The Android Open Source Project
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//      http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::HashMap;

/// A runtime-configurable tweak value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value")]
pub enum TweakValue {
    /// A floating point value.
    Float(f32),
    /// An RGBA color value represented as [f32; 4].
    Color([f32; 4]),
    /// An RGB color value represented as (u8, u8, u8).
    RGB((u8, u8, u8)),
    /// A boolean value.
    Bool(bool),
}

thread_local! {
    /// The global thread-local registry for storing all registered tweaks.
    pub static TWEAK_REGISTRY: RefCell<HashMap<String, TweakValue>> = RefCell::new(HashMap::new());
}

/// A trait for types that can be registered as tweaks.
pub trait Tweakable {
    /// Registers a new tweak with the given name and default value, returning the current value.
    fn register(name: &str, default: Self) -> Self;
}

impl Tweakable for f32 {
    fn register(name: &str, default: f32) -> f32 {
        TWEAK_REGISTRY.with(|reg| {
            let mut map = reg.borrow_mut();
            if let Some(TweakValue::Float(v)) = map.get(name) {
                *v
            } else {
                map.insert(name.to_string(), TweakValue::Float(default));
                default
            }
        })
    }
}

impl Tweakable for [f32; 4] {
    fn register(name: &str, default: [f32; 4]) -> [f32; 4] {
        TWEAK_REGISTRY.with(|reg| {
            let mut map = reg.borrow_mut();
            if let Some(TweakValue::Color(v)) = map.get(name) {
                *v
            } else {
                map.insert(name.to_string(), TweakValue::Color(default));
                default
            }
        })
    }
}

impl Tweakable for (u8, u8, u8) {
    fn register(name: &str, default: (u8, u8, u8)) -> (u8, u8, u8) {
        TWEAK_REGISTRY.with(|reg| {
            let mut map = reg.borrow_mut();
            if let Some(TweakValue::RGB(v)) = map.get(name) {
                *v
            } else {
                map.insert(name.to_string(), TweakValue::RGB(default));
                default
            }
        })
    }
}

impl Tweakable for bool {
    fn register(name: &str, default: bool) -> bool {
        TWEAK_REGISTRY.with(|reg| {
            let mut map = reg.borrow_mut();
            if let Some(TweakValue::Bool(v)) = map.get(name) {
                *v
            } else {
                map.insert(name.to_string(), TweakValue::Bool(default));
                default
            }
        })
    }
}

/// Helper macro to cleanly register and access a tweak value.
#[macro_export]
macro_rules! tweak {
    ($name:expr, $default:expr) => {
        $crate::tweaks::Tweakable::register($name, $default)
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tweak_float() {
        let v1 = f32::register("test_float", 1.0);
        assert_eq!(v1, 1.0);

        TWEAK_REGISTRY.with(|reg| {
            reg.borrow_mut().insert("test_float".to_string(), TweakValue::Float(2.0));
        });

        let v2 = f32::register("test_float", 1.0);
        assert_eq!(v2, 2.0);
    }

    #[test]
    fn test_tweak_macro() {
        let v1 = tweak!("macro_float", 5.0);
        assert_eq!(v1, 5.0);
    }
}
