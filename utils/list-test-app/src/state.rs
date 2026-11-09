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

use crate::priority_set::{PrioritySet, PrioritySetError};
use std::cmp::Ordering;
use std::time::Instant;

// TODO: implement ord, where Alert has higher priority.
// same type has the same priority.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash)]
pub enum Telltale {
    Warning { added: Instant, num: u8 },

    Alert { added: Instant, num: u8 },
}

// `Ord` requires `PartialOrd`. We can delegate to our `cmp` implementation.
impl PartialOrd for Telltale {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

// Implement the `Ord` trait for total ordering.
impl Ord for Telltale {
    fn cmp(&self, other: &Self) -> Ordering {
        // First, compare by the enum variant. `Alert` has higher priority.
        match (self, other) {
            // If both are Alerts, compare by their `added` timestamp.
            (
                Telltale::Alert { added: self_added, .. },
                Telltale::Alert { added: other_added, .. },
            ) => self_added.cmp(other_added),
            // If both are Warnings, compare by their `added` timestamp.
            (
                Telltale::Warning { added: self_added, .. },
                Telltale::Warning { added: other_added, .. },
            ) => self_added.cmp(other_added),
            // An Alert is always greater than a Warning.
            (Telltale::Alert { .. }, Telltale::Warning { .. }) => Ordering::Greater,
            // A Warning is always less than an Alert.
            (Telltale::Warning { .. }, Telltale::Alert { .. }) => Ordering::Less,
        }
    }
}

#[derive(Debug)]
pub struct State {
    list1: PrioritySet<Telltale>,
    list2: PrioritySet<Telltale>,
    list3: PrioritySet<Telltale>,
    list4: PrioritySet<Telltale>,
    list5: PrioritySet<Telltale>,
    list6: PrioritySet<Telltale>,
    available_telltales: Vec<Telltale>,
}

impl State {
    pub fn new() -> Self {
        State {
            list1: PrioritySet::new(9),
            list2: PrioritySet::new(4),
            list3: PrioritySet::new(2),
            list4: PrioritySet::new(3),
            list5: PrioritySet::new(6),
            list6: PrioritySet::new(6),
            available_telltales: create_available_telltales(),
        }
    }

    pub fn add_to_list(
        &mut self,
        list_num: u8,
        telltale: Telltale,
    ) -> Result<(), PrioritySetError<Telltale>> {
        let list = self.get_list_mut(list_num);
        if let Some(list) = list {
            list.add(telltale)
        } else {
            Err(PrioritySetError::UnknownList)
        }
    }

    fn get_list_mut(&mut self, list_num: u8) -> Option<&mut PrioritySet<Telltale>> {
        match list_num {
            1 => Some(&mut self.list1),
            2 => Some(&mut self.list2),
            3 => Some(&mut self.list3),
            4 => Some(&mut self.list4),
            5 => Some(&mut self.list5),
            6 => Some(&mut self.list6),
            _ => {
                log::debug!("Not handling add telltale for list: {list_num:?}");
                None
            }
        }
    }

    pub fn list1(&self) -> &PrioritySet<Telltale> {
        &self.list1
    }
    pub fn list2(&self) -> &PrioritySet<Telltale> {
        &self.list2
    }
    pub fn list3(&self) -> &PrioritySet<Telltale> {
        &self.list3
    }
    pub fn list4(&self) -> &PrioritySet<Telltale> {
        &self.list4
    }
    pub fn list5(&self) -> &PrioritySet<Telltale> {
        &self.list5
    }
    pub fn list6(&self) -> &PrioritySet<Telltale> {
        &self.list6
    }

    pub fn take_next_available(&mut self) -> Option<Telltale> {
        self.available_telltales.pop().map(|mut it| {
            match &mut it {
                Telltale::Warning { added, .. } => {
                    *added = Instant::now();
                }
                Telltale::Alert { added, .. } => {
                    *added = Instant::now();
                }
            };
            it
        })
    }

    pub fn add6_enabled(&self) -> bool {
        self.list6.has_space()
    }

    pub fn add5_enabled(&self) -> bool {
        self.list5.has_space()
    }

    pub fn add4_enabled(&self) -> bool {
        self.list4.has_space()
    }

    pub fn add3_enabled(&self) -> bool {
        self.list3.has_space()
    }

    pub fn add2_enabled(&self) -> bool {
        self.list2.has_space()
    }

    pub fn add1_enabled(&self) -> bool {
        self.list1.has_space()
    }

    pub fn available_len(&self) -> usize {
        self.available_telltales.len()
    }

    pub fn reset_telltales(&mut self) {
        self.list1.clear();
        self.list2.clear();
        self.list3.clear();
        self.list4.clear();
        self.list5.clear();
        self.list6.clear();
        self.available_telltales = create_available_telltales();
    }

    pub fn available_telltales(&self) -> &Vec<Telltale> {
        &self.available_telltales
    }
}

fn create_available_telltales() -> Vec<Telltale> {
    (0u8..10u8)
        // Add items in reverse order to avoid removing the first item in the array later.
        .rev()
        .map(|num| {
            let alert: bool = rand::random();
            if alert {
                Telltale::Alert { num, added: Instant::now() }
            } else {
                Telltale::Warning { num, added: Instant::now() }
            }
        })
        .collect()
}
