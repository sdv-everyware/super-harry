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

use crate::direct_rendering::drm_card::DrmCard;
use crate::direct_rendering::drm_card::GbmDevice;
use crate::direct_rendering::HarDirectRenderingContext;
use crate::surfaceless_context::HarSurfacelessContext;
use har_platform_api::graphics::{
    GLContext, GLContextError, GlContextFactory, HarDirectRenderingContextId,
    HarSurfacelessContextId, HarWindowContextId,
};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::RwLock;

#[cfg(test)]
use mockall::automock;

/// Manages shared state needed for creating HarGlContexts.
pub struct DefaultHarGlContextFactory {
    // Instantiated GBM Devices
    gbm_devices: RwLock<HashMap<String, Arc<Mutex<GbmDevice>>>>,
}

#[cfg_attr(test, automock)]
impl GlContextFactory for DefaultHarGlContextFactory {
    fn create_surfaceless_context(
        &self,
        surfaceless_context_id: &HarSurfacelessContextId,
    ) -> Result<Box<dyn GLContext>, GLContextError> {
        HarSurfacelessContext::init_boxed(surfaceless_context_id).map_err(|e| e.into())
    }

    fn create_direct_rendering_context(
        &self,
        context_id: &HarDirectRenderingContextId,
    ) -> Result<Box<dyn GLContext>, GLContextError> {
        let drm_path = context_id.path.as_str();
        if !self
            .gbm_devices
            .read()
            .map_err(|e| GLContextError::Sync(e.to_string()))?
            .contains_key(drm_path)
        {
            self.gbm_devices.write().map_err(|e| GLContextError::Sync(e.to_string()))?.insert(
                context_id.path.to_string(),
                Arc::new(Mutex::new(DrmCard::open_as_gbm_device(drm_path)?)),
            );
        }
        let gbm_device = Arc::clone(
            self.gbm_devices
                .read()
                .map_err(|e| GLContextError::Sync(e.to_string()))?
                .get(drm_path)
                .ok_or_else(|| {
                    GLContextError::NotFound(format!(
                        "Unable to get GBM device for path {}",
                        drm_path
                    ))
                })?,
        );

        // # Safety: The gbm_device provided to init_boxed is valid, otherwise
        // the above call to `DrmCard::open_as_gbm_device` would have failed.
        HarDirectRenderingContext::init_boxed(context_id, gbm_device).map_err(|e| e.into())
    }

    fn create_window_context(
        &self,
        id: &HarWindowContextId,
    ) -> Result<Box<dyn GLContext>, GLContextError> {
        crate::window_surface::HarWindowSurfaceContext::init_boxed(id).map_err(|e| e.into())
    }
}

impl Default for DefaultHarGlContextFactory {
    fn default() -> Self {
        Self::new()
    }
}

impl DefaultHarGlContextFactory {
    /// Creates a new `HarGlContextFactoryImpl`.
    pub fn new() -> Self {
        DefaultHarGlContextFactory { gbm_devices: RwLock::new(HashMap::new()) }
    }
}
