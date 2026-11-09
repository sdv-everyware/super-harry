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

//! This module contains shared data structures.

use std::collections::hash_map::{IntoIter, Iter, IterMut};
use std::collections::HashMap;

use harry_control_api::vehicle_data::Telltale;

/// Sleep duration for monitoring loops in milliseconds.
pub const MONITOR_LOOP_SLEEP_MS: u64 = 100;

/// Hold duration for detected telltales in milliseconds (hysteresis).
pub const MONITOR_HOLD_TIME_MS: u64 = 200;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TelltaleStatus {
    // Telltale topic
    pub topic: Telltale,
    // Visibility of the telltale
    pub visibility: bool,
}

// Tracks the state of the telltales from incoming vehicle data.

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct TelltaleState {
    // Hashmap mapping a telltale name to visibility
    map: HashMap<String, bool>,
}

impl Default for TelltaleState {
    fn default() -> Self {
        Self::new()
    }
}

impl TelltaleState {
    // Constructor
    pub fn new() -> Self {
        Self { map: HashMap::new() }
    }

    // Add a value to the map
    pub fn add(&mut self, name: String, value: bool) {
        self.map.insert(name, value);
    }

    // Retrieve value associated with a key
    pub fn get_value(&self, name: &String) -> bool {
        *self.map.get(name).unwrap_or(&false)
    }

    // Set the value for a key
    pub fn set_value(&mut self, key: String, value: bool) {
        self.map.insert(key, value);
    }

    // Method to get an immutable iterator over the HashMap's key-value pairs
    pub fn iter(&self) -> Iter<'_, String, bool> {
        self.map.iter()
    }

    // Method to get a mutable iterator over the HashMap's key-value pairs
    pub fn iter_mut(&mut self) -> IterMut<'_, String, bool> {
        self.map.iter_mut()
    }

    // Method to get an iterator that consumes the HashMap
    pub fn into_iter(self) -> IntoIter<String, bool> {
        self.map.into_iter()
    }
}

// Implement IntoIterator for MyStruct to enable `for` loops that consume the struct
impl IntoIterator for TelltaleState {
    type Item = (String, bool);
    type IntoIter = IntoIter<String, bool>;

    fn into_iter(self) -> Self::IntoIter {
        self.map.into_iter()
    }
}

// Implement IntoIterator for &MyStruct to enable `for` loops with immutable references
impl<'a> IntoIterator for &'a TelltaleState {
    type Item = (&'a String, &'a bool);
    type IntoIter = Iter<'a, String, bool>;

    fn into_iter(self) -> Self::IntoIter {
        self.map.iter()
    }
}

// Implement IntoIterator for &mut MyStruct to enable `for` loops with mutable references
impl<'a> IntoIterator for &'a mut TelltaleState {
    type Item = (&'a String, &'a mut bool);
    type IntoIter = IterMut<'a, String, bool>;

    fn into_iter(self) -> Self::IntoIter {
        self.map.iter_mut()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_telltale_state_new() {
        let state = TelltaleState::new();
        assert!(state.map.is_empty());
    }

    #[test]
    fn test_telltale_state_add() {
        let mut state = TelltaleState::new();
        state.add("test".to_string(), true);
        assert_eq!(state.map.get("test"), Some(&true));
    }

    #[test]
    fn test_telltale_state_get_value() {
        let mut state = TelltaleState::new();
        state.add("test".to_string(), true);
        assert!(state.get_value(&"test".to_string()));
        assert!(!state.get_value(&"nonexistent".to_string()));
    }

    #[test]
    fn test_telltale_state_set_value() {
        let mut state = TelltaleState::new();
        state.add("test".to_string(), true);
        state.set_value("test".to_string(), false);
        assert!(!state.get_value(&"test".to_string()));
    }
}
