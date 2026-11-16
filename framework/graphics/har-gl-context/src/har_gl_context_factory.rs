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
use crate::direct_rendering::drm_card::SharedGbmDevice;
use crate::direct_rendering::scanout::with_scanout_listener;
use crate::direct_rendering::HarDirectRenderingContext;
use crate::har_gl_error::HarGlError;
use crate::surfaceless_context::HarSurfacelessContext;
use har_platform_api::graphics::{
    GLContext, GLContextError, GlContextFactory, HarDirectRenderingContextId,
    HarSurfacelessContextId, HarWaylandSurfaceContextId, HarWindowContextId,
};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;

#[cfg(test)]
use mockall::automock;

/// Manages shared state needed for creating HarGlContexts.
///
/// The EGL displays are shared process-wide (`Display`); the factory keeps the devices: one
/// GBM device per card path, shared by every KMS context on the card.
pub struct DefaultHarGlContextFactory {
    // Instantiated GBM Devices
    gbm_devices: Mutex<HashMap<String, SharedGbmDevice>>,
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
        let gbm_device = self.gbm_device(&context_id.path)?;

        // A waiting scanout listener goes to the first context that comes up; later contexts
        // are on other CRTCs and get none.
        // # Safety: The gbm_device provided to init_boxed is valid, otherwise
        // the above call to `DrmCard::open_as_gbm_device` would have failed.
        with_scanout_listener(|listener| {
            HarDirectRenderingContext::init_boxed(context_id, gbm_device, listener)
        })
        .map_err(|e| e.into())
    }

    fn create_window_context(
        &self,
        id: &HarWindowContextId,
    ) -> Result<Box<dyn GLContext>, GLContextError> {
        crate::window_surface::HarWindowSurfaceContext::init_boxed(id).map_err(|e| e.into())
    }

    fn create_wayland_surface_context(
        &self,
        context_id: &HarWaylandSurfaceContextId,
    ) -> Result<Box<dyn GLContext>, GLContextError> {
        // The backend needs the bindings of the C shim over libwayland, which only the Soong
        // build generates: a Cargo build has the feature off and answers as a factory without
        // Wayland surfaces does.
        #[cfg(feature = "wayland")]
        {
            crate::wayland_surface::HarWaylandSurfaceContext::init_boxed(context_id)
                .map_err(|e| e.into())
        }
        #[cfg(not(feature = "wayland"))]
        {
            Err(GLContextError::NotFound(format!(
                "Built without the wayland feature, no Wayland surface for zone {}",
                context_id.tag
            )))
        }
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
        DefaultHarGlContextFactory { gbm_devices: Mutex::new(HashMap::new()) }
    }

    /// The GBM device of the card at `path`, opened the first time it is asked for. Every KMS
    /// context on the card uses this one device.
    pub fn gbm_device(&self, path: &str) -> Result<SharedGbmDevice, HarGlError> {
        let mut gbm_devices = self.gbm_devices.lock()?;
        if let Some(gbm_device) = gbm_devices.get(path) {
            return Ok(Arc::clone(gbm_device));
        }
        let gbm_device = Arc::new(Mutex::new(DrmCard::open_as_gbm_device(path)?));
        gbm_devices.insert(path.to_string(), Arc::clone(&gbm_device));
        Ok(gbm_device)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_that_does_not_open_is_an_error_naming_it() {
        let factory = DefaultHarGlContextFactory::new();
        let Err(error) = factory.gbm_device("/dev/dri/no-such-card") else {
            panic!("A missing card opened");
        };
        assert!(error.message.contains("/dev/dri/no-such-card"), "{}", error);

        let context_id = HarDirectRenderingContextId {
            path: "/dev/dri/no-such-card".to_string(),
            ..Default::default()
        };
        let Err(error) = factory.create_direct_rendering_context(&context_id) else {
            panic!("A context on a missing card");
        };
        assert!(error.to_string().contains("/dev/dri/no-such-card"), "{}", error);
    }
}
