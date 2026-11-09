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

#[allow(dead_code)]
/// A 2D square that moves and changes color.
pub mod moving_square_2d;
#[allow(dead_code)]
/// A 3D rotating cube.
pub mod rotating_cube_3d;
#[allow(dead_code)]
/// The Utah teapot, a standard 3D test model created in 1975 by Martin Newell.
pub mod utah_teapot_3d;

/// Trait for renderable OpenGL content.
pub trait GLContent {
    /// Updates the animation state of the content.
    fn animate(&mut self);

    /// Renders the content to the current OpenGL context.
    ///
    /// # Safety
    ///
    /// The caller must ensure that a valid OpenGL context is current. Any OpenGL
    /// properties related to the content must also be valid in that context.
    unsafe fn render(&self, width: u32, height: u32);
}
