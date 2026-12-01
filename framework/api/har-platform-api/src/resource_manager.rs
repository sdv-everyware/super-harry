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
use har_graphics_types::{Resource, ResourceManagerMessage, VectorImage};
use har_types::resources::{RawImageData, ResourceManagerError, ResourceToken};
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
    storage: Arc<Mutex<ResourceStorage<Resource>>>,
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
            ResourceManagerMessage::Load(resource, response_sender) => {
                let mut storage = match self.storage.lock() {
                    Ok(storage) => storage,
                    Err(err) => {
                        log::warn!("Failed to lock storage: {err:?}");
                        let _ = response_sender.send(Err(ResourceManagerError::InternalError(
                            format!("Failed to lock storage: {err:?}"),
                        )));
                        return None;
                    }
                };

                let token = storage.insert(resource);
                log::info!("Registered resource: {token:?}");

                // Send the new token back to the client.
                if response_sender.send(Ok(token)).is_err() {
                    log::warn!(
                        "Failed to send ResourceToken back to client. \
                         Removing resource from storage."
                    );
                    storage.remove(token);
                    None
                } else {
                    Some(token)
                }
            }
            ResourceManagerMessage::Update(token, resource) => {
                let mut storage = match self.storage.lock() {
                    Ok(storage) => storage,
                    Err(err) => {
                        log::warn!("Failed to lock storage: {err:?}");
                        return None;
                    }
                };
                if let Err(err) = storage.update(token, resource) {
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

        storage.update(token, Resource::Raster(Arc::new(data)))
    }

    /// Retrieves a mutable reference to the resource associated with the given token.
    pub fn get_resource_mut(&mut self, token: ResourceToken) -> Option<Resource> {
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
    pub fn get_resource(&self, token: ResourceToken) -> Option<Resource> {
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
        let token = storage.insert(Resource::Raster(Arc::new(data)));
        log::info!("Registered resource: {token:?}");

        Ok(token)
    }

    /// Adds a vector resource to the manager and returns a token for it.
    pub fn add_vector_resource(&mut self, data: VectorImage) -> Result<ResourceToken, String> {
        let mut storage = match self.storage.lock() {
            Ok(storage) => storage,
            Err(err) => {
                return Err(format!("Failed to lock storage: {err:?}"));
            }
        };
        let token = storage.insert(Resource::Vector(Arc::new(data)));
        log::info!("Registered vector resource: {token:?}");

        Ok(token)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use har_graphics_types::{
        AffineTransform, Background, Color, PathCommand, PathElement, VectorElement,
        VectorPathElement, WindingRule,
    };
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
        if let Resource::Raster(retrieved) = retrieved {
            assert_eq!(retrieved.data, data.data);
            assert_eq!(retrieved.width, data.width);
            assert_eq!(retrieved.height, data.height);
        } else {
            panic!("Expected Resource::Raster");
        }
    }

    #[test]
    fn test_resource_manager_update() {
        let mut manager = ResourceManager::new();
        let data1 = RawImageData::new(vec![1], 1, 1);
        let token = manager.add_resource(data1).unwrap();

        let data2 = RawImageData::new(vec![2], 2, 2);
        manager.update_resource(token, data2.clone()).unwrap();

        let retrieved = manager.get_resource(token).unwrap();
        if let Resource::Raster(retrieved) = retrieved {
            assert_eq!(retrieved.width, 2);
        } else {
            panic!("Expected Resource::Raster");
        }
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

        let msg = ResourceManagerMessage::Load(Resource::Raster(Arc::new(data)), tx);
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
            if let Resource::Raster(retrieved) = retrieved {
                assert_eq!(retrieved.data[0], i as u8);
            } else {
                panic!("Expected Resource::Raster");
            }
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
    }

    #[test]
    fn test_resource_manager_vector() {
        let mut manager = ResourceManager::new();
        let element = VectorElement::Path(Box::new(VectorPathElement {
            path: vec![PathElement {
                commands: vec![PathCommand::MoveTo { x: 0.0, y: 0.0 }],
                winding_rule: WindingRule::NonZero,
            }],
            stroke: vec![],
            fill: Some(Background::Solid { color: Color::RED, opacity: 1.0 }),
            stroke_brush: None,
            stroke_width: 2.0,
            transform: AffineTransform::IDENTITY,
            opacity: 1.0,
        }));
        let data = VectorImage { width: 100.0, height: 100.0, elements: vec![element] };
        let token = manager.add_vector_resource(data.clone()).unwrap();

        let retrieved = manager.get_resource(token).unwrap();
        if let Resource::Vector(retrieved) = retrieved {
            assert_eq!(*retrieved, data);
        } else {
            panic!("Expected Resource::Vector");
        }
    }

    #[test]
    fn test_resource_manager_high_concurrency_stress() {
        use std::sync::Barrier;

        let manager = ResourceManager::new();
        let active_tokens = Arc::new(Mutex::new(Vec::new()));
        let mut handles = vec![];
        let num_threads = 50;
        let ops_per_thread = 500;
        let barrier = Arc::new(Barrier::new(num_threads));

        for t_idx in 0..num_threads {
            let mut manager_clone = manager.clone();
            let active_tokens_clone = active_tokens.clone();
            let barrier_clone = barrier.clone();
            handles.push(thread::spawn(move || {
                barrier_clone.wait();

                let mut local_tokens = vec![];

                for i in 0..ops_per_thread {
                    let choice = (t_idx * ops_per_thread + i) % 5;
                    match choice {
                        0 => {
                            let data = RawImageData::new(vec![i as u8], 1, 1);
                            if let Ok(token) = manager_clone.add_resource(data) {
                                local_tokens.push(token);
                                active_tokens_clone.lock().unwrap().push(token);
                            }
                        }
                        1 => {
                            let element = VectorElement::Path(Box::new(VectorPathElement {
                                path: vec![],
                                stroke: vec![],
                                fill: None,
                                stroke_brush: None,
                                stroke_width: 0.0,
                                transform: AffineTransform::IDENTITY,
                                opacity: 1.0,
                            }));
                            let data =
                                VectorImage { width: 1.0, height: 1.0, elements: vec![element] };
                            if let Ok(token) = manager_clone.add_vector_resource(data) {
                                local_tokens.push(token);
                                active_tokens_clone.lock().unwrap().push(token);
                            }
                        }
                        2 => {
                            let token_to_read = {
                                let tokens = active_tokens_clone.lock().unwrap();
                                if tokens.is_empty() {
                                    None
                                } else {
                                    let idx = (i * 7) % tokens.len();
                                    Some(tokens[idx])
                                }
                            };
                            if let Some(token) = token_to_read {
                                let _ = manager_clone.get_resource(token);
                            }
                        }
                        3 => {
                            let token_to_update = {
                                let tokens = active_tokens_clone.lock().unwrap();
                                if tokens.is_empty() {
                                    None
                                } else {
                                    let idx = (i * 13) % tokens.len();
                                    Some(tokens[idx])
                                }
                            };
                            if let Some(token) = token_to_update {
                                let new_data = RawImageData::new(vec![(i % 256) as u8], 1, 1);
                                let _ = manager_clone.update_resource(token, new_data);
                            }
                        }
                        _ => {
                            let token_to_get_mut = {
                                let tokens = active_tokens_clone.lock().unwrap();
                                if tokens.is_empty() {
                                    None
                                } else {
                                    let idx = (i * 17) % tokens.len();
                                    Some(tokens[idx])
                                }
                            };
                            if let Some(token) = token_to_get_mut {
                                let _ = manager_clone.get_resource_mut(token);
                            }
                        }
                    }
                }
            }));
        }

        for h in handles {
            h.join().unwrap();
        }
    }

    #[test]
    fn test_resource_storage_large_volume_tokens() {
        let mut storage = ResourceStorage::default();
        let mut tokens = Vec::new();
        let num_elements = 10000;

        for i in 0..num_elements {
            let token = storage.insert(i);
            tokens.push(token);
        }

        let token_set: std::collections::HashSet<ResourceToken> = tokens.iter().cloned().collect();
        assert_eq!(token_set.len(), num_elements);

        for (i, &token) in tokens.iter().enumerate() {
            assert_eq!(storage.get(token), Some(&i));
        }

        let mut removed_tokens = Vec::new();
        let mut remaining_tokens = Vec::new();
        for (i, &token) in tokens.iter().enumerate() {
            if i % 2 == 0 {
                let val = storage.remove(token);
                assert_eq!(val, Some(i));
                removed_tokens.push(token);
            } else {
                remaining_tokens.push(token);
            }
        }

        for &token in &removed_tokens {
            assert_eq!(storage.get(token), None);
            assert!(storage.update(token, 999).is_err());
        }

        for &token in &remaining_tokens {
            let &val = storage.get(token).unwrap();
            assert_eq!(val % 2, 1);
        }

        let mut new_tokens = Vec::new();
        for i in 0..removed_tokens.len() {
            let val = 100000 + i;
            let new_token = storage.insert(val);
            new_tokens.push(new_token);

            let old_token = removed_tokens[removed_tokens.len() - 1 - i];
            log::debug!(
                "i={}, new_idx={}, old_idx={}, removed_len={}",
                i,
                new_token.index(),
                old_token.index(),
                removed_tokens.len()
            );
            assert_eq!(new_token.index(), old_token.index());
            assert!(new_token.generation() > old_token.generation());

            assert_eq!(storage.get(old_token), None);
            assert!(storage.update(old_token, 9999).is_err());
        }

        for (i, &token) in new_tokens.iter().enumerate() {
            assert_eq!(storage.get(token), Some(&(100000 + i)));
        }
    }

    #[test]
    fn test_resource_updates_correctness_and_cache() {
        let mut manager = ResourceManager::new();
        let data1 = RawImageData::new(vec![1, 2, 3], 3, 1);
        let token = manager.add_resource(data1.clone()).unwrap();

        // Verify initial state
        let retrieved1 = manager.get_resource(token).unwrap();
        if let Resource::Raster(r) = retrieved1 {
            assert_eq!(*r.data, vec![1, 2, 3]);
            assert_eq!(r.width, 3);
        } else {
            panic!("Expected Resource::Raster");
        }

        // Update 1
        let data2 = RawImageData::new(vec![4, 5], 2, 1);
        manager.update_resource(token, data2.clone()).unwrap();
        let retrieved2 = manager.get_resource(token).unwrap();
        if let Resource::Raster(r) = retrieved2 {
            assert_eq!(*r.data, vec![4, 5]);
            assert_eq!(r.width, 2);
        } else {
            panic!("Expected Resource::Raster");
        }

        // Update 2
        let data3 = RawImageData::new(vec![6, 7, 8, 9], 4, 1);
        manager.update_resource(token, data3.clone()).unwrap();
        let retrieved3 = manager.get_resource_mut(token).unwrap();
        if let Resource::Raster(r) = retrieved3 {
            assert_eq!(*r.data, vec![6, 7, 8, 9]);
            assert_eq!(r.width, 4);
        } else {
            panic!("Expected Resource::Raster");
        }
    }

    #[test]
    fn test_resource_manager_empty_image() {
        let mut manager = ResourceManager::new();
        let data = RawImageData::new(vec![], 0, 0);
        let token = manager.add_resource(data.clone()).unwrap();

        let retrieved = manager.get_resource(token).unwrap();
        if let Resource::Raster(retrieved) = retrieved {
            assert!(retrieved.data.is_empty());
            assert_eq!(retrieved.width, 0);
            assert_eq!(retrieved.height, 0);
        } else {
            panic!("Expected Resource::Raster");
        }
    }

    #[test]
    fn test_resource_manager_huge_image() {
        let mut manager = ResourceManager::new();
        let data_size = 55 * 1024 * 1024; // 55 MB
        let data = RawImageData::new(vec![0xAA; data_size], 1024, 1024);
        let token = manager.add_resource(data).unwrap();

        let retrieved = manager.get_resource(token).unwrap();
        if let Resource::Raster(retrieved) = retrieved {
            assert_eq!(retrieved.data.len(), data_size);
            assert_eq!(retrieved.data[0], 0xAA);
            assert_eq!(retrieved.data[data_size - 1], 0xAA);
        } else {
            panic!("Expected Resource::Raster");
        }
    }

    #[test]
    fn test_resource_manager_empty_vector_image() {
        let mut manager = ResourceManager::new();
        let data = VectorImage { width: 0.0, height: 0.0, elements: vec![] };
        let token = manager.add_vector_resource(data.clone()).unwrap();

        let retrieved = manager.get_resource(token).unwrap();
        if let Resource::Vector(retrieved) = retrieved {
            assert_eq!(*retrieved, data);
            assert!(retrieved.elements.is_empty());
        } else {
            panic!("Expected Resource::Vector");
        }
    }

    #[test]
    fn test_resource_manager_non_existent_token() {
        let manager = ResourceManager::new();
        let bad_token = ResourceToken::new(999, 0);
        assert!(manager.get_resource(bad_token).is_none());
    }

    #[test]
    fn test_resource_manager_invalid_index() {
        let mut storage = ResourceStorage::<i32>::default();
        let token = storage.insert(42);

        storage.remove(token).unwrap();

        let stale_token = token;
        assert!(storage.get(stale_token).is_none());
        assert!(storage.get_mut(stale_token).is_none());
        assert!(storage.remove(stale_token).is_none());
        assert!(storage.update(stale_token, 99).is_err());

        let out_of_bounds_token = ResourceToken::new(999999, 0);
        assert!(storage.get(out_of_bounds_token).is_none());
        assert!(storage.get_mut(out_of_bounds_token).is_none());
        assert!(storage.remove(out_of_bounds_token).is_none());
        assert!(storage.update(out_of_bounds_token, 99).is_err());
    }

    #[test]
    fn test_resource_manager_update_invalid_token_error() {
        let mut manager = ResourceManager::new();
        let bad_token = ResourceToken::new(9999, 1);
        let data = RawImageData::new(vec![1, 2, 3], 3, 1);

        let result = manager.update_resource(bad_token, data);
        assert!(result.is_err());
        match result.unwrap_err() {
            ResourceManagerError::InvalidToken(token) => {
                assert_eq!(token, bad_token);
            }
            other => panic!("Expected ResourceManagerError::InvalidToken, got {:?}", other),
        }
    }

    #[test]
    fn test_resource_storage_concurrency_stress() {
        use std::collections::HashSet;
        use std::sync::{Arc, Barrier, Mutex};
        use std::thread;

        let storage = Arc::new(Mutex::new(ResourceStorage::<u32>::default()));
        let num_threads = 20;
        let ops_per_thread = 500;
        let barrier = Arc::new(Barrier::new(num_threads));
        let all_inserted_tokens = Arc::new(Mutex::new(Vec::new()));

        let mut handles = vec![];

        for t_idx in 0..num_threads {
            let storage_clone = storage.clone();
            let barrier_clone = barrier.clone();
            let all_inserted_tokens_clone = all_inserted_tokens.clone();

            handles.push(thread::spawn(move || {
                barrier_clone.wait();
                let mut local_tokens = vec![];

                for i in 0..ops_per_thread {
                    let val = (t_idx * 100000 + i) as u32;

                    // 1. Insert
                    let token = {
                        let mut guard = storage_clone.lock().unwrap();
                        guard.insert(val)
                    };
                    local_tokens.push(token);

                    // 2. Query
                    if i % 2 == 0 {
                        let guard = storage_clone.lock().unwrap();
                        let &retrieved = guard.get(token).unwrap();
                        assert_eq!(retrieved, val);
                    }

                    // 3. Update
                    if i % 4 == 0 {
                        let mut guard = storage_clone.lock().unwrap();
                        guard.update(token, val + 10000).unwrap();
                    }

                    // 4. Remove (to trigger slot reuse)
                    if i % 10 == 0 {
                        let token_to_remove = local_tokens.pop().unwrap();
                        let mut guard = storage_clone.lock().unwrap();
                        let removed = guard.remove(token_to_remove);
                        assert!(removed.is_some());
                    }
                }

                let mut global_tokens = all_inserted_tokens_clone.lock().unwrap();
                global_tokens.extend(local_tokens);
            }));
        }

        for h in handles {
            h.join().unwrap();
        }

        // Verify remaining tokens uniqueness
        let tokens = all_inserted_tokens.lock().unwrap();
        let token_set: HashSet<ResourceToken> = tokens.iter().cloned().collect();
        assert_eq!(token_set.len(), tokens.len());

        let guard = storage.lock().unwrap();
        for &token in tokens.iter() {
            let val = guard.get(token);
            assert!(val.is_some());
        }
    }

    #[test]
    fn test_resource_manager_concurrency_correctness_stress() {
        use std::collections::HashSet;
        use std::sync::{Arc, Barrier, Mutex};
        use std::thread;

        let manager = ResourceManager::new();
        let num_threads = 20;
        let ops_per_thread = 200;
        let barrier = Arc::new(Barrier::new(num_threads));
        let all_tokens = Arc::new(Mutex::new(Vec::new()));

        let mut handles = vec![];
        for t_idx in 0..num_threads {
            let mut manager_clone = manager.clone();
            let barrier_clone = barrier.clone();
            let all_tokens_clone = all_tokens.clone();

            handles.push(thread::spawn(move || {
                let mut local_tokens = vec![];
                barrier_clone.wait();

                for i in 0..ops_per_thread {
                    let unique_val = (t_idx * 100000 + i) as u32;
                    let data = RawImageData::new(unique_val.to_be_bytes().to_vec(), 1, 1);
                    let token = manager_clone.add_resource(data).unwrap();
                    local_tokens.push((token, unique_val));
                }

                // Verify reads
                for &(token, expected_val) in &local_tokens {
                    let resource = manager_clone.get_resource(token).unwrap();
                    if let Resource::Raster(img) = resource {
                        let val = u32::from_be_bytes(img.data[..4].try_into().unwrap());
                        assert_eq!(val, expected_val);
                    } else {
                        panic!("Expected Resource::Raster");
                    }
                }

                // Concurrently update half
                for j in 0..(ops_per_thread / 2) {
                    let (token, old_val) = local_tokens[j * 2];
                    let new_val = old_val + 50000;
                    let new_data = RawImageData::new(new_val.to_be_bytes().to_vec(), 1, 1);
                    manager_clone.update_resource(token, new_data).unwrap();
                    local_tokens[j * 2] = (token, new_val);
                }

                // Verify updates
                for &(token, expected_val) in &local_tokens {
                    let resource = manager_clone.get_resource(token).unwrap();
                    if let Resource::Raster(img) = resource {
                        let val = u32::from_be_bytes(img.data[..4].try_into().unwrap());
                        assert_eq!(val, expected_val);
                    } else {
                        panic!("Expected Resource::Raster");
                    }
                }

                let mut guard = all_tokens_clone.lock().unwrap();
                for &(token, _) in &local_tokens {
                    guard.push(token);
                }
            }));
        }

        for h in handles {
            h.join().unwrap();
        }

        // Check global token uniqueness
        let tokens_guard = all_tokens.lock().unwrap();
        let total_tokens = tokens_guard.len();
        let unique_tokens: HashSet<ResourceToken> = tokens_guard.iter().cloned().collect();
        assert_eq!(unique_tokens.len(), total_tokens);
        assert_eq!(total_tokens, num_threads * ops_per_thread);
    }

    #[test]
    fn test_resource_manager_boundary_stress() {
        use std::sync::Barrier;

        let manager = ResourceManager::new();
        let active_tokens = Arc::new(Mutex::new(Vec::new()));
        let mut handles = vec![];
        let num_threads = 10;
        let ops_per_thread = 200;
        let barrier = Arc::new(Barrier::new(num_threads));

        // We will pre-generate a huge buffer to share across threads to avoid
        // allocating 50MB repeatedly, which might OOM the test runner if done
        // simultaneously by multiple threads.
        let huge_data_size = 50 * 1024 * 1024; // 50 MB
        let huge_arc_data = Arc::new(vec![0x55; huge_data_size]);

        for t_idx in 0..num_threads {
            let mut manager_clone = manager.clone();
            let active_tokens_clone = active_tokens.clone();
            let barrier_clone = barrier.clone();
            let huge_data_clone = huge_arc_data.clone();
            handles.push(thread::spawn(move || {
                barrier_clone.wait();

                let mut local_tokens = vec![];

                for i in 0..ops_per_thread {
                    let choice = (t_idx * ops_per_thread + i) % 7;
                    match choice {
                        0 => {
                            // Empty image load
                            let data = RawImageData::new(vec![], 0, 0);
                            if let Ok(token) = manager_clone.add_resource(data) {
                                local_tokens.push(token);
                                active_tokens_clone.lock().unwrap().push(token);
                            }
                        }
                        1 => {
                            // Empty vector image load
                            let data = VectorImage { width: 0.0, height: 0.0, elements: vec![] };
                            if let Ok(token) = manager_clone.add_vector_resource(data) {
                                local_tokens.push(token);
                                active_tokens_clone.lock().unwrap().push(token);
                            }
                        }
                        2 => {
                            // Huge image load (shares the pre-allocated 50MB Arc data)
                            let data =
                                RawImageData::from_arc_data(huge_data_clone.clone(), 4096, 3200);
                            if let Ok(token) = manager_clone.add_resource(data) {
                                local_tokens.push(token);
                                active_tokens_clone.lock().unwrap().push(token);
                            }
                        }
                        3 => {
                            // Access non-existent / invalid tokens
                            let bad_token = ResourceToken::new(99999 + i, 0);
                            assert!(manager_clone.get_resource(bad_token).is_none());
                            assert!(manager_clone.get_resource_mut(bad_token).is_none());
                            let update_data = RawImageData::new(vec![1, 2], 2, 1);
                            assert!(manager_clone.update_resource(bad_token, update_data).is_err());
                        }
                        4 => {
                            // Get/Read random active token
                            let token_to_read = {
                                let tokens = active_tokens_clone.lock().unwrap();
                                if tokens.is_empty() {
                                    None
                                } else {
                                    let idx = (i * 7) % tokens.len();
                                    Some(tokens[idx])
                                }
                            };
                            if let Some(token) = token_to_read {
                                let _ = manager_clone.get_resource(token);
                            }
                        }
                        5 => {
                            // Update random active token with empty image
                            let token_to_update = {
                                let tokens = active_tokens_clone.lock().unwrap();
                                if tokens.is_empty() {
                                    None
                                } else {
                                    let idx = (i * 13) % tokens.len();
                                    Some(tokens[idx])
                                }
                            };
                            if let Some(token) = token_to_update {
                                let empty_data = RawImageData::new(vec![], 0, 0);
                                let _ = manager_clone.update_resource(token, empty_data);
                            }
                        }
                        _ => {
                            // Remove some local tokens
                            if let Some(token) = local_tokens.pop() {
                                if let Ok(mut storage) = manager_clone.storage.lock() {
                                    let _ = storage.remove(token);
                                }
                                if let Ok(mut tokens) = active_tokens_clone.lock() {
                                    if let Some(idx) = tokens.iter().position(|&t| t == token) {
                                        tokens.swap_remove(idx);
                                    }
                                }
                            }
                        }
                    }
                }
            }));
        }

        for h in handles {
            h.join().unwrap();
        }

        let remaining_count = {
            let storage = manager.storage.lock().unwrap();
            storage.len()
        };
        log::info!("Stress test finished. Remaining resources in storage: {}", remaining_count);
    }
}
