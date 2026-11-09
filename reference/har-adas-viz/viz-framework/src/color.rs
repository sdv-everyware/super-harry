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

/// A 32-bit RGBA color representation using 4 u8 channels.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, Deserialize, Serialize)]
pub struct Color {
    /// Raw inner tuple containing (Red, Green, Blue, Alpha).
    pub color: (u8, u8, u8, u8),
}

impl Color {
    /// Constructs a color uniquely from unsigned 8-bit components.
    pub fn from_u8s(r: u8, g: u8, b: u8, a: u8) -> Color {
        Color { color: (r, g, b, a) }
    }

    /// Extrapolates the color components into a tuple of 32-bit floats spanning [0.0, 1.0].
    pub fn as_f32_tuple(&self) -> (f32, f32, f32, f32) {
        let tof32 = |c| c as f32 / 255.0;
        (tof32(self.color.0), tof32(self.color.1), tof32(self.color.2), tof32(self.color.3))
    }
    /// Extrapolates the color components into an array of 32-bit floats spanning [0.0, 1.0].
    pub fn as_f32_array(&self) -> [f32; 4] {
        let c = self.as_f32_tuple();
        [c.0, c.1, c.2, c.3]
    }
    /// The Red channel component (0-255).
    pub fn r(&self) -> u8 {
        self.color.0
    }
    /// The Green channel component (0-255).
    pub fn g(&self) -> u8 {
        self.color.1
    }
    /// The Blue channel component (0-255).
    pub fn b(&self) -> u8 {
        self.color.2
    }
    /// The Alpha channel component (0-255).
    pub fn a(&self) -> u8 {
        self.color.3
    }

    /// Solid White
    pub const WHITE: Color = Color { color: (255, 255, 255, 255) };
    /// Solid Black
    pub const BLACK: Color = Color { color: (0, 0, 0, 255) };
    /// Solid Red
    pub const RED: Color = Color { color: (255, 0, 0, 255) };
    /// Solid Green
    pub const GREEN: Color = Color { color: (0, 255, 0, 255) };
    /// Solid Blue
    pub const BLUE: Color = Color { color: (0, 0, 255, 255) };
    /// Solid Yellow
    pub const YELLOW: Color = Color { color: (255, 255, 0, 255) };
    /// Solid Magenta
    pub const MAGENTA: Color = Color { color: (255, 0, 255, 255) };
    /// Solid Cyan
    pub const CYAN: Color = Color { color: (0, 255, 255, 255) };
    /// Solid Gray
    pub const GRAY: Color = Color { color: (128, 128, 128, 255) };
    /// Solid Hot Pink
    pub const HOT_PINK: Color = Color { color: (255, 105, 180, 255) };
}
