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

//! This module provides the data structures for creating and managing display lists.

/// Defines the structure and components of a display list, used for rendering.
pub mod display_list;

/// Re-export of `ClipRegion` for defining clipping areas.
pub use display_list::ClipRegion;
/// Re-export of `DisplayList` representing the entire display list.
pub use display_list::DisplayList;
/// Re-export of `DisplayListAppearance` which describes how an item should be rendered.
pub use display_list::DisplayListAppearance;
/// Re-export of `DisplayListEntry` representing a single item in the display list.
pub use display_list::DisplayListEntry;
/// Re-export of `MaskLayer` for applying alpha masks.
pub use display_list::MaskLayer;
/// Re-export of `OwnedTexts`: the texts of a copied entry in memory of their own.
pub use display_list::OwnedTexts;
/// Re-export of `TextStore`: where the texts of a copied entry go.
pub use display_list::TextStore;
/// Re-export of `StyledTextRunRef` for borrowed styled text runs.
pub use display_list::StyledTextRunRef;
