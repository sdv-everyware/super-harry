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

/// Volume defined in Millibel.
#[derive(Debug, Ord, PartialOrd, Eq, PartialEq, Clone, Copy, Hash)]
pub struct VolumeMillibel(i32);

impl VolumeMillibel {
    /// Creates a new `VolumeMillibel` from a u32.
    pub const fn new(volume: i32) -> Self {
        Self(volume)
    }

    /// Returns the volume as a u32.
    pub fn as_u32(&self) -> u32 {
        self.0 as u32
    }

    /// Returns the volume as a i32.
    pub fn as_i32(&self) -> i32 {
        self.0
    }

    /// Returns the volume as a f32.
    pub fn as_f32(&self) -> f32 {
        self.0 as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_new_and_as_i32() {
        let volume = VolumeMillibel::new(100);
        assert_eq!(volume.as_i32(), 100);
    }

    #[test]
    fn test_as_u32() {
        let volume = VolumeMillibel::new(100);
        assert_eq!(volume.as_u32(), 100u32);
    }

    #[test]
    fn test_as_f32() {
        let volume = VolumeMillibel::new(100);
        assert_eq!(volume.as_f32(), 100.0f32);
    }

    #[test]
    fn test_negative_volume() {
        let volume = VolumeMillibel::new(-100);
        assert_eq!(volume.as_i32(), -100);
        // Note: Casting a negative i32 to u32 results in wrapping.
        assert_eq!(volume.as_u32(), -100i32 as u32);
        assert_eq!(volume.as_f32(), -100.0f32);
    }

    #[test]
    fn test_ord() {
        assert!(VolumeMillibel::new(100) > VolumeMillibel::new(0));
        assert!(VolumeMillibel::new(-100) < VolumeMillibel::new(0));
        assert_eq!(VolumeMillibel::new(50), VolumeMillibel::new(50));
    }
}
