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
use crate::error::Error;
use external_image::ExternalImage;
use impeller::FragmentProgram;
use impeller::ImpellerMapping;
use impeller::Texture;

use har_graphics_types::VectorImage;
use std::collections::HashMap;
use std::sync::Arc;

use super::shader_meta;

/// Represents an image resource, including its Impeller texture and dimensions.
#[derive(Clone)]
pub struct Image {
    /// The Impeller texture object.
    pub texture: Arc<Texture>,
    /// The width of the image in pixels.
    pub width: u32,
    /// The height of the image in pixels.
    pub height: u32,
    /// Whether the image is dirty and needs to be re-uploaded to the GPU.
    pub is_dirty: bool,
}

/// An image resource that is backed by external pixel data.
/// What does that mean? It means the actual pixel data may
/// not be managed by OpenGL in some implementations. It may
/// be handled by an EGLImage KHR, for example. The implementation
/// here is abstracted so that it can vary by platform.
/// This struct tracks an impeller `Image` and the associated
/// `ExternalImage` backing data, ensuring they go out of scope
/// at the same time when all references are dropped.
#[derive(Clone)]
struct ExternallyBackedImage {
    /// An impeller `image` containing a reference to an OpenGL texture, along
    /// with its size.
    image: Image,
    /// An external image implementation referring to the texture backing data
    /// (in other words, the actual pixel data).
    /// Using an Arc because this image might be shared among several displays
    /// (and hence, several renderers).
    _backing: Arc<dyn ExternalImage>,
}

impl ExternallyBackedImage {
    fn image(&self) -> Image {
        self.image.clone()
    }
}

/// A compiled shader program and its associated metadata.
#[derive(Clone)]
pub struct ShaderAsset {
    /// The compiled Impeller fragment program.
    pub program: Arc<FragmentProgram>,
    /// The metadata describing the shader's uniforms and samplers.
    pub metadata: Arc<shader_meta::ShaderMetadata>,
}

/// Manages collections of image resources, both internally loaded and externally backed.
#[derive(Default)]
pub struct Resources {
    /// Stores images loaded directly into the renderer, keyed by a unique string identifier.
    images: HashMap<String, Image>,
    /// Holds references to external images, keyed by a unique string identifier.
    external_images: HashMap<String, ExternallyBackedImage>,
    /// Stores compiled shaders and their metadata, keyed by a unique string identifier.
    shaders: HashMap<String, ShaderAsset>,
    /// Stores parsed vector images, keyed by a unique string identifier.
    vector_images: HashMap<String, Arc<VectorImage>>,
}

impl Resources {
    /// Creates a new, empty `Resources` manager.
    pub fn new() -> Resources {
        Resources {
            images: HashMap::new(),
            external_images: HashMap::new(),
            shaders: HashMap::new(),
            vector_images: HashMap::new(),
        }
    }

    /// Adds an internally managed image to the resources or updates it if it already exists.
    pub fn add_image(
        &mut self,
        image_key: String,
        texture: Texture,
        width: u32,
        height: u32,
    ) -> &mut Image {
        let arc_texture: Arc<Texture> = texture.into();
        // TODO refactor so the clippy allow is no longer needed.
        #[allow(clippy::arc_with_non_send_sync)]
        self.images
            .entry(image_key)
            .and_modify(|it| {
                it.width = width;
                it.height = height;
                it.texture = arc_texture.clone();
                it.is_dirty = false;
            })
            .or_insert(Image { texture: arc_texture.clone(), width, height, is_dirty: false })
    }

    /// Retrieves an image (either internal or external) by its key.
    pub fn get_image(&self, image_key: &str) -> Option<Image> {
        if let Some(image) = self.images.get(image_key) {
            return Some(image.clone());
        };
        if let Some(backed_image) = self.external_images.get(image_key) {
            return Some(backed_image.image());
        };
        None
    }

    /// Marks the image with the given key as dirty, so it will be re-uploaded to the GPU.
    pub fn invalidate_image(&mut self, image_key: &str) {
        if let Some(image) = self.images.get_mut(image_key) {
            log::trace!("Marked {image_key:?} dirty");
            image.is_dirty = true;
        } else {
            log::trace!("Not marked {image_key:?} dirty, image not found.");
        };
    }

    /// Marks the image with the given key as clean.
    pub fn mark_clean(&mut self, image_key: &str) {
        if let Some(image) = self.images.get_mut(image_key) {
            image.is_dirty = false;
        }
    }

    pub fn _remove_image(&mut self, image_key: &str) {
        self.images.remove(image_key);
    }

    /// Adds an externally backed image to the resources.
    pub fn add_external_image(
        &mut self,
        image_key: String,
        image: Image,
        backing: Arc<dyn ExternalImage>,
    ) {
        self.external_images.insert(image_key, ExternallyBackedImage { image, _backing: backing });
    }

    /// Retrieves a reference to an externally backed image by its key.
    pub fn get_external_image(&self, image_key: &str) -> Option<&Image> {
        self.external_images.get(image_key).map(|e| &e.image)
    }

    /// Whether the external image with this key has row 0 at the top (see
    /// `ExternalImage::top_down`); false for internal images and unknown keys.
    pub fn external_image_top_down(&self, image_key: &str) -> bool {
        self.external_images.get(image_key).is_some_and(|e| e._backing.top_down())
    }

    /// The backing of the external image with this key, if any.
    pub fn external_image_backing(&self, image_key: &str) -> Option<&Arc<dyn ExternalImage>> {
        self.external_images.get(image_key).map(|e| &e._backing)
    }

    /// Replaces the backing data of an existing externally backed image.
    ///
    /// This enables updating of the texture image without copying pixel data.
    pub fn replace_external_image_backing(
        &mut self,
        image_key: &str,
        backing: Arc<dyn ExternalImage>,
    ) -> Option<Arc<dyn ExternalImage>> {
        if let Some(external_image) = self.external_images.get_mut(image_key) {
            let old_backing = std::mem::replace(&mut external_image._backing, backing);
            Some(old_backing)
        } else {
            None
        }
    }

    /// Loads a compiled shader and its metadata into the resource manager.
    ///
    /// # Arguments
    ///
    /// * `shader_key`: A unique string identifier for the shader.
    /// * `iplr_bytes`: The raw byte data of the compiled `.iplr` shader file.
    /// * `json_bytes`: The raw byte data of the `.json` reflection metadata file.
    ///
    /// # Returns
    ///
    /// Returns `Ok(())` on success, or an error string if deserialization or program creation
    /// fails.
    ///
    /// # Safety
    ///
    /// The provided `iplr_bytes` must be a valid shader in compiled .iplr format as produced
    /// by the impellerc compiler.
    #[allow(dead_code)]
    pub unsafe fn add_shader(
        &mut self,
        shader_key: String,
        iplr_bytes: &[u8],
        json_bytes: &[u8],
    ) -> Result<(), Error> {
        // Deserialize the JSON metadata into a ShaderMetadata structure.
        let metadata: shader_meta::ShaderMetadata = serde_json::from_slice(json_bytes)
            .map_err(|e| Error::Msg(format!("Failed to deserialize shader metadata: {}", e)))?;

        // Create a mapping for the shader data.
        let mapping = ImpellerMapping {
            data: iplr_bytes.as_ptr(),
            length: iplr_bytes.len() as u64,
            on_release: None,
        };

        // SAFETY: The user ensures that the iplr_bytes slice contains valid shader code compiled
        // by impellerc.  The data and length fields of the mapping are properly set above. The
        // on_release callback is not specified, which is allowed.
        let program = unsafe {
            FragmentProgram::new(&mapping, std::ptr::null_mut())
                .ok_or(Error::Msg("Failed to create fragment program".to_string()))?
        };

        #[allow(clippy::arc_with_non_send_sync)]
        let asset = ShaderAsset { program: Arc::new(program), metadata: Arc::new(metadata) };

        self.shaders.insert(shader_key, asset);
        Ok(())
    }

    /// Retrieves a shader asset by its key.
    pub fn get_shader(&self, shader_key: &str) -> Option<ShaderAsset> {
        self.shaders.get(shader_key).cloned()
    }

    /// Adds a vector image to the resources.
    #[allow(dead_code)]
    pub fn add_vector_image(&mut self, image_key: String, image: Arc<VectorImage>) {
        self.vector_images.insert(image_key, image);
    }

    /// Retrieves a vector image by its key.
    pub fn get_vector_image(&self, image_key: &str) -> Option<Arc<VectorImage>> {
        self.vector_images.get(image_key).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug)]
    #[allow(dead_code)]
    struct MockExternalImage;
    impl ExternalImage for MockExternalImage {
        fn width(&self) -> u32 {
            100
        }
        fn height(&self) -> u32 {
            100
        }
        fn tag(&self) -> &str {
            "mock_image"
        }
        unsafe fn bind_texture_backing(&self) -> Result<(), external_image::Error> {
            Ok(())
        }
    }

    #[test]
    fn test_resources_lifecycle() {
        let mut resources = Resources::new();

        // For now, let's just test Resources::new() to at least have some coverage.
        // And check empty gets.
        assert!(resources.get_image("missing").is_none());
        assert!(resources.get_external_image("missing").is_none());
        assert!(resources.get_shader("missing").is_none());

        // Test invalidation on missing image (should not panic)
        resources.invalidate_image("missing");
        resources.mark_clean("missing");
    }

    #[test]
    fn test_resources_vector_image() {
        let mut resources = Resources::new();
        assert!(resources.get_vector_image("test_vector").is_none());

        let image = Arc::new(VectorImage { width: 100.0, height: 100.0, elements: vec![] });
        resources.add_vector_image("test_vector".to_string(), image.clone());

        let retrieved = resources.get_vector_image("test_vector").unwrap();
        assert_eq!(retrieved.width, 100.0);
        assert_eq!(retrieved.height, 100.0);
    }
}
