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

use std::collections::BTreeSet;
use std::fmt;
use std::hash::Hash;

/// An error type for operations on the PrioritySet.
#[derive(Debug, PartialEq, Eq)]
pub enum PrioritySetError<T> {
    /// The item could not be added because the set has reached its maximum capacity.
    CapacityReached,
    /// The item could not be added because it is already present in the set.
    DuplicateItem(T),
    UnknownList,
}

// Implement the Display trait for nice error messages.
impl<T: fmt::Debug> fmt::Display for PrioritySetError<T> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            PrioritySetError::CapacityReached => {
                write!(f, "The priority set has reached its capacity")
            }
            PrioritySetError::DuplicateItem(item) => {
                write!(f, "Item {:?} already exists in the set", item)
            }
            PrioritySetError::UnknownList => write!(f, "An unknown error occurred."),
        }
    }
}

/// A fixed-size, ordered set that prioritizes items.
///
/// Items are stored in descending order of priority (highest priority first).
/// If two items have the same priority, their relative order is not guaranteed.
///
/// The type `T` must implement `Ord` for priority comparison, `Hash` and `Eq`
/// for set behavior, and `Clone` to be stored.
#[derive(Debug, Clone)]
pub struct PrioritySet<T: Ord + Hash + Eq + Clone> {
    items: BTreeSet<T>,
    capacity: usize,
}

#[allow(dead_code)]
impl<T: Ord + Hash + Eq + Clone> PrioritySet<T> {
    /// Creates a new, empty `PrioritySet` with a specified capacity.
    ///
    /// # Arguments
    ///
    /// * `capacity`: The maximum number of items the set can hold.
    ///
    /// # Example
    ///
    /// ```
    /// let mut set: PrioritySet<i32> = PrioritySet::new(5);
    /// ```
    pub fn new(capacity: usize) -> Self {
        PrioritySet { items: BTreeSet::new(), capacity }
    }

    /// Adds an item to the set.
    ///
    /// The item is inserted according to its priority. If the set is full
    /// or the item is a duplicate, an error is returned.
    ///
    /// # Returns
    ///
    /// * `Ok(())` if the item was successfully added.
    /// * `Err(PrioritySetError::CapacityReached)` if the set is full.
    /// * `Err(PrioritySetError::DuplicateItem(item))` if the item already exists.
    pub fn add(&mut self, item: T) -> Result<(), PrioritySetError<T>> {
        if self.items.len() >= self.capacity {
            return Err(PrioritySetError::CapacityReached);
        }

        if self.items.contains(&item) {
            return Err(PrioritySetError::DuplicateItem(item));
        }

        self.items.insert(item);
        Ok(())
    }

    /// Removes an item from the set.
    ///
    /// # Returns
    ///
    /// * `true` if the item was present in the set and was removed.
    /// * `false` if the item was not in the set.
    pub fn remove(&mut self, item: &T) -> bool {
        self.items.remove(item)
    }

    /// Finds the 0-indexed position of an item in the ordered set.
    ///
    /// # Returns
    ///
    /// * `Some(usize)` containing the index of the item if found.
    /// * `None` if the item is not in the set.
    pub fn position(&self, item: &T) -> Option<usize> {
        self.items.iter().rev().position(|i| i == item)
    }

    /// Checks if there is still space in the set.
    ///
    /// # Returns
    ///
    /// * `true` if the number of items is less than the capacity.
    /// * `false` if the set is full.
    pub fn has_space(&self) -> bool {
        self.len() < self.capacity()
    }

    /// Returns the number of items in the set.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Returns `true` if the set contains no items.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Returns the maximum number of items the set can hold.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Removes all items from the set.
    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// Returns an iterator over the items in the set, in priority order.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &T> {
        self.items.iter().rev()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_creates_empty_set_with_capacity() {
        let set: PrioritySet<i32> = PrioritySet::new(5);
        assert!(set.is_empty());
        assert_eq!(set.len(), 0);
        assert_eq!(set.capacity(), 5);
    }

    #[test]
    fn add_item_successfully() {
        let mut set = PrioritySet::new(3);
        assert_eq!(set.add(10), Ok(()));
        assert_eq!(set.len(), 1);
    }

    #[test]
    fn add_duplicate_item_returns_error() {
        let mut set = PrioritySet::new(3);
        set.add(10).unwrap();
        assert_eq!(set.add(10), Err(PrioritySetError::DuplicateItem(10)));
    }

    #[test]
    fn add_to_full_set_returns_error() {
        let mut set = PrioritySet::new(1);
        set.add(10).unwrap();
        assert_eq!(set.add(20), Err(PrioritySetError::CapacityReached));
    }

    #[test]
    fn remove_existing_item() {
        let mut set = PrioritySet::new(3);
        set.add(10).unwrap();
        assert!(set.remove(&10));
        assert_eq!(set.len(), 0);
    }

    #[test]
    fn remove_non_existent_item() {
        let mut set = PrioritySet::new(3);
        set.add(10).unwrap();
        assert!(!set.remove(&20));
        assert_eq!(set.len(), 1);
    }

    #[test]
    fn position_of_item() {
        let mut set = PrioritySet::new(5);
        set.add(10).unwrap();
        set.add(30).unwrap();
        set.add(20).unwrap();
        // Items are 30, 20, 10 in priority order (descending)
        assert_eq!(set.position(&30), Some(0));
        assert_eq!(set.position(&20), Some(1));
        assert_eq!(set.position(&10), Some(2));
        assert_eq!(set.position(&40), None);
    }

    #[test]
    fn has_space_and_is_empty() {
        let mut set = PrioritySet::new(2);
        assert!(set.is_empty());
        assert!(set.has_space());
        set.add(1).unwrap();
        assert!(!set.is_empty());
        assert!(set.has_space());
        set.add(2).unwrap();
        assert!(!set.is_empty());
        assert!(!set.has_space());
    }

    #[test]
    fn clear_removes_all_items() {
        let mut set = PrioritySet::new(3);
        set.add(10).unwrap();
        set.add(20).unwrap();
        set.clear();
        assert!(set.is_empty());
        assert_eq!(set.len(), 0);
    }

    #[test]
    fn iter_returns_items_in_descending_order() {
        let mut set = PrioritySet::new(5);
        set.add(10).unwrap();
        set.add(50).unwrap();
        set.add(30).unwrap();
        set.add(20).unwrap();
        set.add(40).unwrap();

        let mut iter = set.iter();
        assert_eq!(iter.next(), Some(&50));
        assert_eq!(iter.next(), Some(&40));
        assert_eq!(iter.next(), Some(&30));
        assert_eq!(iter.next(), Some(&20));
        assert_eq!(iter.next(), Some(&10));
        assert_eq!(iter.next(), None);
    }
}
