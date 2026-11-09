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

use crate::side_effects::SideEffects;
use dc_bundle::design_compose_definition::{
    DesignComposeDefinition, DesignComposeDefinitionHeader,
};
use har_platform_api::error::Error;
use std::cell::RefCell;

/// Action trait that can be applied on the a state.
pub trait StateAction<StateType, SideEffectsType> {
    /// Applies the action to the state and collects side effects.
    fn apply(&self, state: &mut StateType, side_effects: &mut Vec<SideEffects<SideEffectsType>>);
}

/// A trait for loading documents.
/// An implementation should guarantee that an id references the same resource when loading/saving.
pub trait FigmaDocumentLoader {
    /// Loads the document from the disk by id
    fn load_document(
        &self,
        id: &str,
    ) -> Result<(DesignComposeDefinitionHeader, DesignComposeDefinition), Error>;
    /// Saves a document by id.
    fn save_document(
        &self,
        id: &str,
        header: &DesignComposeDefinitionHeader,
        doc: &DesignComposeDefinition,
    ) -> Result<(), Error>;
}

/// Utility struct to store a value that can be changed.
/// Offers handling methods to react to changes.
/// It uses interior mutability to avoid handling a change more than once.
#[derive(Debug, Clone)]
pub struct Remember<T: Copy> {
    value: T,
    changed: RefCell<bool>,
}

impl<T: Eq + Copy> Remember<T> {
    /// Creates a new Remember instance.
    /// - `value`: is the initial value.
    pub fn new(value: T) -> Self {
        Self { value, changed: RefCell::new(false) }
    }

    /// Updates the value.
    /// - `value`: is the new value.
    pub fn update(&mut self, value: T) {
        if value != self.value {
            self.value = value;
            self.changed = RefCell::new(true);
        }
    }

    /// Marks the value as changed.
    pub fn mark_changed(&mut self) {
        self.changed = RefCell::new(true);
    }

    /// Invokes the callback function if the contained value was updated
    /// - `callback_fn`: is the callback function.
    pub fn on_change(&self, mut callback_fn: impl FnMut(T)) {
        let mut changed_state = self.changed.borrow_mut();
        if *changed_state {
            callback_fn(self.value)
        }
        *changed_state = false;
    }

    /// Returns the current value.
    /// Calling this method will not handle the change event.
    pub fn value(&self) -> T {
        self.value
    }
}

// Implement default for Remember using types with a default.
impl<T: Default + Copy + Eq> Default for Remember<T> {
    fn default() -> Self {
        Remember::new(T::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_remember_new() {
        let r = Remember::new(5);
        assert_eq!(r.value(), 5);
        assert!(!*r.changed.borrow());
    }

    #[test]
    fn test_remember_update() {
        let mut r = Remember::new(5);
        r.update(10);
        assert_eq!(r.value(), 10);
        assert!(*r.changed.borrow());
        r.update(10);
        assert_eq!(r.value(), 10);
        assert!(*r.changed.borrow());
    }

    #[test]
    fn test_remember_mark_changed() {
        let mut r = Remember::new(5);
        r.mark_changed();
        assert!(*r.changed.borrow());
    }

    #[test]
    fn test_remember_on_change() {
        let r = Remember::new(5);
        *r.changed.borrow_mut() = true;
        let mut called = false;
        r.on_change(|val| {
            assert_eq!(val, 5);
            called = true;
        });
        assert!(called);
        assert!(!*r.changed.borrow());

        // Should not be called again
        let mut called = false;
        r.on_change(|_| {
            called = true;
        });
        assert!(!called);
    }

    #[test]
    fn test_remember_default() {
        let r: Remember<i32> = Default::default();
        assert_eq!(r.value(), 0);
        assert!(!*r.changed.borrow());
    }
}
