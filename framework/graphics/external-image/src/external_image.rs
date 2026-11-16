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

/// An abstract image that can be shared via ownership transfer (not via reference) between OpenGL
/// contexts.
pub trait ExternalImage: Send + std::fmt::Debug {
    /// The width of the image in pixels
    fn width(&self) -> u32;

    /// The height of the image in pixels
    fn height(&self) -> u32;

    /// A unique tag to identify the role or purpose of the image.
    fn tag(&self) -> &str;

    /// Associates this ExternalImage implementation with an OpenGL texture object that is the
    /// current TEXTURE_2D target of the OpenGL context that is current on the thread.
    ///
    /// For example, if the ExternalImage represents an EGLImage, this will associate the EGLImage
    /// as the target data for the currently bound GL texture.
    ///
    /// This is expected to change the rendering context to reference this image but not to change
    /// this image itself, hence the self-reference here is non-exclusive. Multiple contexts can
    /// reference this image simultaneously.
    ///
    /// # Safety
    ///
    /// A valid OpenGL ES context must be current on the calling thread.
    unsafe fn bind_texture_backing(&self) -> Result<(), Error>;

    /// Whether row 0 of the image is its top. Images rendered by GL (a camera frame drawn into
    /// an FBO, an offscreen game) have row 0 at the bottom and are drawn flipped; a Wayland
    /// client's buffer (wl_shm, dmabuf from any toolkit or browser) has it at the top and is
    /// drawn as is.
    fn top_down(&self) -> bool {
        false
    }

    /// Where the renderer draws the image this frame, in screen pixels: x, y of the top left
    /// corner, width and height. None when it is drawn with a transform that a display plane
    /// cannot show (a rotation, a skew, a flip, a rotated display). Called every frame the
    /// image's node is drawn; an image that a display plane can show (a Wayland zone) needs it
    /// to place the plane, others ignore it.
    fn place(&self, _at: Option<(f32, f32, f32, f32)>) {}

    /// True when a display plane under the UI shows this image: the renderer then draws a
    /// transparent hole where the image would be, instead of the image.
    fn on_plane(&self) -> bool {
        false
    }
}

/// Error message from ExternalImage calls that go wrong.
#[derive(Debug)]
pub enum Error {
    /// A generic error message string
    Msg(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug)]
    #[allow(dead_code)]
    struct MockExternalImage {
        width: u32,
        height: u32,
        tag: String,
    }

    impl ExternalImage for MockExternalImage {
        fn width(&self) -> u32 {
            self.width
        }

        fn height(&self) -> u32 {
            self.height
        }

        fn tag(&self) -> &str {
            &self.tag
        }

        unsafe fn bind_texture_backing(&self) -> Result<(), Error> {
            Ok(())
        }
    }
}
