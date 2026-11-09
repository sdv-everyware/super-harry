// Copyright (C) 2026 The Android Open Source Project
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use core::fmt;
use har_types::resources::{
    RawImageData, ResourceManagerError, ResourceManagerMessage, ResourceToken,
};
use std::fmt::{Debug, Formatter};
use std::sync::{Arc, Mutex};
// --- Arena Implementation Start ---

/// A slot in the resource storage, which can either be occupied or free.
enum Slot<T> {
    /// Contains the item.
    Occupied(T),
    /// Contains the index of the NEXT free slot.
    Free(Option<usize>),
}

/// An entry in the resource storage.
struct Entry<T> {
    generation: u64,
    slot: Slot<T>,
}

/// A FreeList based arena allocator for storing resources.
///
/// This storage mechanism allows for O(1) insertion, deletion, and access.
/// It uses a generation counter to detect stale references (ABA problem).
#[derive(Default)]
pub struct ResourceStorage<T> {
    items: Vec<Entry<T>>,
    /// The index of the first available free slot.
    free_head: Option<usize>,
    /// Total number of occupied items.
    len: usize,
}

impl<T> Debug for ResourceStorage<T> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_struct("ResourceStorage")
            // "size of the storage" (using vector length, which is items.len())
            .field("storage_len", &self.items.len())
            // "number of free heads" (using free_head, which is an Option<usize>)
            .field("free_head", &self.free_head)
            // "size" (using the occupied count, len)
            .field("occupied_count", &self.len)
            .finish()
    }
}

impl<T> ResourceStorage<T> {
    /// Adds an item to the arena and returns its unique ID.
    /// Time Complexity: O(1)
    pub fn insert(&mut self, value: T) -> ResourceToken {
        self.len += 1;

        // Check if there is a reusable slot in the free list
        if let Some(free_idx) = self.free_head {
            // Get the entry at the free index
            let entry = &mut self.items[free_idx];

            // Extract the next free index from the current slot
            let next_free = match entry.slot {
                Slot::Free(next) => next,
                Slot::Occupied(_) => panic!("Corrupt free list"),
            };

            // Update the free head to point to the next available spot
            self.free_head = next_free;

            // Update the current slot to be occupied
            // Note: We keep the existing generation (or increment it on removal)
            entry.slot = Slot::Occupied(value);

            return ResourceToken::new(free_idx, entry.generation);
        }

        // If no free slots, push a new one to the end of the vector
        let new_idx = self.items.len();
        self.items.push(Entry { generation: 0, slot: Slot::Occupied(value) });

        ResourceToken::new(new_idx, 0)
    }

    /// Removes an item by ID. Returns the item if found.
    /// Time Complexity: O(1)
    pub fn remove(&mut self, id: ResourceToken) -> Option<T> {
        // 1. Bounds check
        if id.index() >= self.items.len() {
            return None;
        }

        let entry = &mut self.items[id.index()];

        // 2. Generation check (prevents ABA problem)
        if entry.generation != id.generation() {
            return None;
        }

        // 3. Check if actually occupied
        if let Slot::Occupied(_) = entry.slot {
            self.len -= 1;

            // Increment generation so old IDs become invalid
            entry.generation += 1;

            // Replace the occupied slot with a Free slot pointing to the current free_head
            let old_slot = std::mem::replace(&mut entry.slot, Slot::Free(self.free_head));

            // Make this index the new free_head
            self.free_head = Some(id.index());

            if let Slot::Occupied(item) = old_slot {
                return Some(item);
            }
        }

        None
    }

    /// Gets a reference to an item.
    /// Time Complexity: O(1)
    pub fn get(&self, id: ResourceToken) -> Option<&T> {
        if id.index() >= self.items.len() {
            return None;
        }

        let entry = &self.items[id.index()];

        // Only return data if generation matches and slot is occupied
        if entry.generation == id.generation() {
            if let Slot::Occupied(ref item) = entry.slot {
                return Some(item);
            }
        }
        None
    }

    /// Gets a mutable reference to an item.
    /// Time Complexity: O(1)
    pub fn get_mut(&mut self, id: ResourceToken) -> Option<&mut T> {
        if id.index() >= self.items.len() {
            return None;
        }

        let entry = &mut self.items[id.index()];

        if entry.generation == id.generation() {
            if let Slot::Occupied(ref mut item) = entry.slot {
                return Some(item);
            }
        }
        None
    }

    /// Updates the item associated with the given token.
    ///
    /// Returns `Ok(())` if the update was successful, or `Err` if the token was invalid.
    /// Time Complexity: O(1)
    pub fn update(&mut self, id: ResourceToken, data: T) -> Result<(), ResourceManagerError> {
        if id.index() >= self.items.len() {
            return Err(ResourceManagerError::InvalidToken(id));
        }

        let entry = &mut self.items[id.index()];
        if entry.generation == id.generation() {
            if let Slot::Occupied(ref mut item) = entry.slot {
                *item = data;
                log::trace!("Resource {id:?} updated.");
                return Ok(());
            }
        }
        Err(ResourceManagerError::InvalidToken(id))
    }

    /// Returns the number of occupied items in the storage.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Returns true if the Resource Manager is empty.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

// --- Arena Implementation End ---

/// `ResourceManager` is responsible for the actual storage and management of resources.
/// It processes messages sent by a `ResourceManagerClient`.
#[derive(Clone, Debug, Default)]
pub struct ResourceManager {
    storage: Arc<Mutex<ResourceStorage<Arc<RawImageData>>>>,
}

impl ResourceManager {
    /// Creates a new `ResourceManager`.
    pub fn new() -> Self {
        Self { storage: Mutex::new(ResourceStorage::default()).into() }
    }

    /// Handles a single `Message`, performing the requested operation.
    /// If a `Load` message is processed and the resulting `ResourceToken` cannot be
    /// sent back to the client, the newly added resource is removed from storage to prevent
    /// resource leaks.
    pub fn handle_message(&mut self, message: ResourceManagerMessage) -> Option<ResourceToken> {
        log::trace!("Handling message {message:?}");
        match message {
            ResourceManagerMessage::Load(data, response_sender) => {
                match self.add_resource(data) {
                    Ok(token) => {
                        let mut storage = match self.storage.lock() {
                            Ok(storage) => storage,
                            Err(err) => {
                                log::warn!("Failed to lock storage: {err:?}");
                                let _ =
                                    response_sender.send(Err(ResourceManagerError::InternalError(
                                        format!("Failed to lock storage: {err:?}"),
                                    )));
                                return None;
                            }
                        };

                        // Send the new token back to the client.
                        if response_sender.send(Ok(token)).is_err() {
                            log::warn!(
                                "Failed to send ResourceToken back to client. Removing resource from storage."
                            );
                            storage.remove(token);
                            None
                        } else {
                            Some(token)
                        }
                    }
                    Err(err) => {
                        log::warn!("Failed to add resource: {err:?}");
                        let _ = response_sender.send(Err(ResourceManagerError::InternalError(
                            format!("Failed to lock storage: {err:?}"),
                        )));
                        None
                    }
                }
            }
            ResourceManagerMessage::Update(token, data) => {
                let result = self.update_resource(token, data);
                if let Err(err) = result {
                    log::warn!("Error updating resource token {token:?}: {err:?}");
                    None
                } else {
                    Some(token)
                }
            }
        }
    }

    /// Updates the resource associated with the given token.
    pub fn update_resource(
        &mut self,
        token: ResourceToken,
        data: RawImageData,
    ) -> Result<(), ResourceManagerError> {
        let mut storage = match self.storage.lock() {
            Ok(storage) => storage,
            Err(err) => {
                log::warn!("Failed to lock storage: {err:?}");
                return Err(ResourceManagerError::InternalError("Cannot lock storage".to_owned()));
            }
        };

        storage.update(token, data.into())
    }

    /// Retrieves a mutable reference to the resource associated with the given token.
    pub fn get_resource_mut(&mut self, token: ResourceToken) -> Option<Arc<RawImageData>> {
        let mut storage = match self.storage.lock() {
            Ok(storage) => storage,
            Err(err) => {
                log::warn!("Failed to lock storage: {err:?}");
                return None;
            }
        };
        storage.get_mut(token).cloned()
    }

    /// Retrieves a reference to the resource associated with the given token.
    pub fn get_resource(&self, token: ResourceToken) -> Option<Arc<RawImageData>> {
        let storage = match self.storage.lock() {
            Ok(storage) => storage,
            Err(err) => {
                log::warn!("Failed to lock storage: {err:?}");
                return None;
            }
        };
        storage.get(token).cloned()
    }

    /// Adds a new resource to the manager and returns a token for it.
    pub fn add_resource(&mut self, data: RawImageData) -> Result<ResourceToken, String> {
        let mut storage = match self.storage.lock() {
            Ok(storage) => storage,
            Err(err) => {
                return Err(format!("Failed to lock storage: {err:?}"));
            }
        };
        let token = storage.insert(data.into());
        log::info!("Registered resource: {token:?}");

        Ok(token)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    #[test]
    fn test_resource_storage_insert_and_get() {
        let mut storage = ResourceStorage::default();
        let val = 42;
        let token = storage.insert(val);

        assert_eq!(storage.get(token), Some(&val));
        assert_eq!(storage.len(), 1);
    }

    #[test]
    fn test_resource_storage_remove() {
        let mut storage = ResourceStorage::default();
        let val = 100;
        let token = storage.insert(val);

        let removed = storage.remove(token);
        assert_eq!(removed, Some(val));
        assert_eq!(storage.get(token), None);
        assert_eq!(storage.len(), 0);
    }

    #[test]
    fn test_resource_storage_reuse_slot() {
        let mut storage = ResourceStorage::default();
        let t1 = storage.insert(10);
        let _t2 = storage.insert(20);

        storage.remove(t1);
        let t3 = storage.insert(30);

        // Should reuse index 0 but with incremented generation
        assert_eq!(t3.index(), t1.index());
        assert_ne!(t3.generation(), t1.generation());
    }

    #[test]
    fn test_resource_storage_generation_check() {
        let mut storage = ResourceStorage::default();
        let t1 = storage.insert(10);
        storage.remove(t1);

        // Slot is reused
        let t2 = storage.insert(20);

        // Accessing with t1 should fail because generation doesn't match
        assert_eq!(storage.get(t1), None);
        assert_eq!(storage.get(t2), Some(&20));
    }

    #[test]
    fn test_resource_storage_update() {
        let mut storage = ResourceStorage::default();
        let token = storage.insert(10);

        assert!(storage.update(token, 20).is_ok());
        assert_eq!(storage.get(token), Some(&20));

        // Invalid token update
        let bad_token = ResourceToken::new(token.index(), token.generation() + 1);
        assert!(storage.update(bad_token, 30).is_err());
    }

    #[test]
    fn test_resource_storage_remove_twice() {
        let mut storage = ResourceStorage::default();
        let token = storage.insert(10);

        assert_eq!(storage.remove(token), Some(10));
        assert_eq!(storage.remove(token), None);
    }

    #[test]
    fn test_resource_manager_add_and_get() {
        let mut manager = ResourceManager::new();
        let data = RawImageData::new(vec![1, 2, 3], 10, 10);
        let token = manager.add_resource(data.clone()).unwrap();

        let retrieved = manager.get_resource(token).unwrap();
        assert_eq!(retrieved.data, data.data);
        assert_eq!(retrieved.width, data.width);
        assert_eq!(retrieved.height, data.height);
    }

    #[test]
    fn test_resource_manager_update() {
        let mut manager = ResourceManager::new();
        let data1 = RawImageData::new(vec![1], 1, 1);
        let token = manager.add_resource(data1).unwrap();

        let data2 = RawImageData::new(vec![2], 2, 2);
        manager.update_resource(token, data2.clone()).unwrap();

        let retrieved = manager.get_resource(token).unwrap();
        assert_eq!(retrieved.width, 2);
    }

    #[test]
    fn test_resource_manager_invalid_update() {
        let mut manager = ResourceManager::new();
        let data = RawImageData::new(vec![1], 1, 1);
        // Create a token that was never added
        let invalid_token = ResourceToken::new(999, 0);

        let result = manager.update_resource(invalid_token, data);
        assert!(result.is_err());
    }

    #[test]
    fn test_resource_manager_handle_load() {
        let mut manager = ResourceManager::new();
        let (tx, rx) = std::sync::mpsc::channel();
        let data = RawImageData::new(vec![10], 5, 5);

        let msg = ResourceManagerMessage::Load(data, tx);
        let token_opt = manager.handle_message(msg);
        assert!(token_opt.is_some());

        let result = rx.recv().unwrap();
        assert!(result.is_ok());
    }

    #[test]
    fn test_resource_manager_concurrency() {
        let manager = ResourceManager::new();
        let mut handles = vec![];

        // Spawn threads to add resources
        for i in 0..10 {
            let mut manager_clone = manager.clone();
            handles.push(thread::spawn(move || {
                let data = RawImageData::new(vec![i as u8], 1, 1);
                manager_clone.add_resource(data).unwrap()
            }));
        }

        let tokens: Vec<ResourceToken> = handles.into_iter().map(|h| h.join().unwrap()).collect();

        // Verify all resources exist
        for (i, token) in tokens.iter().enumerate() {
            let retrieved = manager.get_resource(*token).unwrap();
            assert_eq!(retrieved.data[0], i as u8);
        }

        // Spawn threads to update resources concurrently
        let mut update_handles = vec![];
        for token in tokens {
            let mut manager_clone = manager.clone();
            update_handles.push(thread::spawn(move || {
                let new_data = RawImageData::new(vec![100], 1, 1);
                manager_clone.update_resource(token, new_data).unwrap();
            }));
        }

        for h in update_handles {
            h.join().unwrap();
        }

        // Verify updates
        // (We can pick any token to verify since we updated them all to the same value)
        // In a more complex test we might update to unique values.
    }
}
