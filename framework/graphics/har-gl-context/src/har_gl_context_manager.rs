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

use std::collections::HashMap;
use std::sync::Arc;

use crate::HarGlContextId;
use har_platform_api::graphics::{GLContext, GLContextError, GlContextFactory};

/// Manages the different types of HarGlContexts.
pub struct HarGlContextManager {
    factory: Arc<dyn GlContextFactory>,
    // Instantiated HarGl Rendering Contexts, The key is a unique identifier for the context.
    contexts: HashMap<HarGlContextId, Box<dyn GLContext>>,
}

impl HarGlContextManager {
    /// Creates a new `HarGlContextManager`.
    pub fn new(factory: Arc<dyn GlContextFactory>) -> Self {
        HarGlContextManager { factory, contexts: HashMap::new() }
    }

    /// Retrieves a `HarGlContext` based on the provided `context_id`.
    pub fn get_context(
        &mut self,
        context_id: &HarGlContextId,
    ) -> Result<&mut Box<dyn GLContext>, GLContextError> {
        if !self.contexts.contains_key(context_id) {
            self.initialize_context(context_id)?;
        }
        Ok(self.contexts.get_mut(context_id).unwrap())
    }

    /// Whether the context of `context_id` exists.
    pub fn contains_context(&self, context_id: &HarGlContextId) -> bool {
        self.contexts.contains_key(context_id)
    }

    /// Drops the context of `context_id`, for example when its display goes away or could
    /// not be set up. Returns whether there was one. A renderer that draws with the context
    /// has to be dropped before it.
    pub fn remove_context(&mut self, context_id: &HarGlContextId) -> bool {
        self.contexts.remove(context_id).is_some()
    }

    #[allow(clippy::arc_with_non_send_sync)]
    fn initialize_context(&mut self, context_id: &HarGlContextId) -> Result<(), GLContextError> {
        let context = match context_id {
            HarGlContextId::DirectRendering(drm_context_id) => {
                self.factory.create_direct_rendering_context(drm_context_id)?
            }
            HarGlContextId::Surfaceless(surfaceless_context_id) => {
                self.factory.create_surfaceless_context(surfaceless_context_id)?
            }
            HarGlContextId::Window(window_context_id) => {
                self.factory.create_window_context(window_context_id)?
            }
            HarGlContextId::WaylandSurface(wayland_context_id) => {
                self.factory.create_wayland_surface_context(wayland_context_id)?
            }
        };
        self.contexts.insert(context_id.clone(), context);
        Ok(())
    }

    /// Clears all instantiated contexts, destroying them explicitly.
    pub fn clear(&mut self) {
        self.contexts.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::har_gl_context::HarGlContext;
    use crate::har_gl_context_factory::MockDefaultHarGlContextFactory;
    use crate::har_gl_error::HarGlError;
    use crate::har_gl_metrics::HarGlStats;
    use har_platform_api::graphics::{GLContext, GLContextError, HarSurfacelessContextId};
    use mockall::mock;
    use std::ptr::addr_of_mut;
    use std::sync::Arc;

    mock! {
        pub HarGlContext {}

        unsafe impl GLContext for HarGlContext {
            fn resolve_symbol(&self, name: &str) -> *const std::ffi::c_void;
            unsafe fn make_current(&self) -> Result<(), GLContextError>;
            unsafe fn swap_buffers(&mut self) -> bool;
            fn get_egl_display(&self) -> Option<har_platform_api::looper::HarGlDisplay>;
        }

        impl HarGlContext for HarGlContext {
            fn width(&self) -> u32;
            fn height(&self) -> u32;
            fn stats(&self) -> Option<HarGlStats>;
            fn is_pending_page_flip(&self) -> Result<bool, HarGlError>;
        }
    }

    #[test]
    fn instantiates_surfaceless_context() {
        let context_id: HarGlContextId = HarGlContextId::Surfaceless(HarSurfacelessContextId {
            unique_id: Some(String::from("whatever-unique-id")),
            width: 1024,
            height: 768,
        });

        let mut factory = MockDefaultHarGlContextFactory::new();
        factory
            .expect_create_surfaceless_context()
            .returning(|_| Ok(Box::new(MockHarGlContext::new())));

        let mut manager = HarGlContextManager::new(Arc::new(factory));
        let context = manager.get_context(&context_id).unwrap();

        assert_ne!(addr_of_mut!(*context), std::ptr::null_mut());
    }

    #[test]
    fn returns_existing_instances_for_initialized_contexts() {
        let context_id: HarGlContextId = HarGlContextId::Surfaceless(HarSurfacelessContextId {
            unique_id: Some(String::from("unique-id-1")),
            width: 100,
            height: 60,
        });

        let mut factory = MockDefaultHarGlContextFactory::new();
        factory
            .expect_create_surfaceless_context()
            .times(1)
            .returning(|_| Ok(Box::new(MockHarGlContext::new())));

        let mut manager = HarGlContextManager::new(Arc::new(factory));

        // Gets the same context twice and verifies both were the same instance.
        let context_fetch_1 = manager.get_context(&context_id).unwrap();
        let ptr1 = addr_of_mut!(*context_fetch_1);
        let context_fetch_2 = manager.get_context(&context_id).unwrap();
        let ptr2 = addr_of_mut!(*context_fetch_2);

        assert_eq!(ptr1, ptr2);
    }

    #[test]
    fn supports_storing_and_returning_multiple_distinct_contexts() {
        let surf_id_1: HarGlContextId = HarGlContextId::Surfaceless(HarSurfacelessContextId {
            unique_id: Some(String::from("unique-id-1")),
            width: 100,
            height: 60,
        });
        let surf_id_2: HarGlContextId = HarGlContextId::Surfaceless(HarSurfacelessContextId {
            unique_id: Some(String::from("unique-id-2")),
            width: 100,
            height: 60,
        });

        let mut factory = MockDefaultHarGlContextFactory::new();
        factory
            .expect_create_surfaceless_context()
            .times(2)
            .returning(|_| Ok(Box::new(MockHarGlContext::new())));

        let mut manager = HarGlContextManager::new(Arc::new(factory));

        let surf_1 = manager.get_context(&surf_id_1).unwrap();
        let ptr1 = addr_of_mut!(*surf_1);
        let surf_2 = manager.get_context(&surf_id_2).unwrap();
        let ptr2 = addr_of_mut!(*surf_2);

        assert_ne!(ptr1, ptr2);

        let surf_1_again = manager.get_context(&surf_id_1).unwrap();
        let ptr1_again = addr_of_mut!(*surf_1_again);
        let surf_2_again = manager.get_context(&surf_id_2).unwrap();
        let ptr2_again = addr_of_mut!(*surf_2_again);

        assert_eq!(ptr1, ptr1_again);
        assert_eq!(ptr2, ptr2_again);
    }

    #[test]
    fn a_removed_context_is_dropped_and_made_again_on_the_next_ask() {
        let context_id: HarGlContextId = HarGlContextId::Surfaceless(HarSurfacelessContextId {
            unique_id: Some(String::from("unique-id-1")),
            width: 100,
            height: 60,
        });

        let mut factory = MockDefaultHarGlContextFactory::new();
        factory
            .expect_create_surfaceless_context()
            .times(2)
            .returning(|_| Ok(Box::new(MockHarGlContext::new())));
        let mut manager = HarGlContextManager::new(Arc::new(factory));

        manager.get_context(&context_id).unwrap();
        assert!(manager.contains_context(&context_id));
        assert!(manager.remove_context(&context_id));
        assert!(!manager.contains_context(&context_id));
        assert!(!manager.remove_context(&context_id));
        manager.get_context(&context_id).unwrap();
    }
}
