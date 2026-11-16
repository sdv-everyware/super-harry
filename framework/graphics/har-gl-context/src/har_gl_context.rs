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

use crate::har_gl_error::HarGlError;
use crate::har_gl_metrics::HarGlStats;
use har_platform_api::graphics::GLContext;
use har_platform_api::graphics::HarDirectRenderingContextId;
use har_platform_api::graphics::HarSurfacelessContextId;
use har_platform_api::graphics::HarWaylandSurfaceContextId;
use har_platform_api::graphics::HarWindowContextId;

/// Trait for HAR-specific GL context operations, extending the base GLContext.
pub trait HarGlContext: GLContext {
    /// Gets the width of the context in pixels.
    fn width(&self) -> u32;

    /// Gets the height of the context in pixels.
    fn height(&self) -> u32;

    /// Optional. Exposes rendering statistics such as current FPS.
    fn stats(&self) -> Option<HarGlStats> {
        None
    }

    /// Optional. Whether the current context is waiting for page flip.
    fn is_pending_page_flip(&self) -> Result<bool, HarGlError> {
        Ok(false)
    }
}

/// Enum to identify the type of `HarGlContext`.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Clone)]
pub enum HarGlContextId {
    /// Direct rendering context.
    DirectRendering(HarDirectRenderingContextId),
    /// Surfaceless context.
    Surfaceless(HarSurfacelessContextId),
    /// Window surface context.
    Window(HarWindowContextId),
    /// Wayland surface context: presents into a zone of a HAR master.
    WaylandSurface(HarWaylandSurfaceContextId),
}

#[cfg(test)]
mod tests {
    use super::*;
    use har_platform_api::graphics::GLContext;

    struct MockHarGlContext {
        width: u32,
        height: u32,
    }

    impl MockHarGlContext {
        fn new(width: u32, height: u32) -> Self {
            Self { width, height }
        }
    }

    // SAFETY: This mock implementation is safe for testing purposes as it does not perform
    // any actual unsafe operations or interact with hardware.
    unsafe impl GLContext for MockHarGlContext {
        /// Safety:
        ///   null is explicitly allowed as a valid return value. Returning null
        ///   imposes no further requirements.
        fn resolve_symbol(&self, _name: &str) -> *const std::ffi::c_void {
            std::ptr::null()
        }

        /// Safety:
        ///   This implementation is a no-op and does not access any pointers or hardware buffers.
        unsafe fn swap_buffers(&mut self) -> bool {
            true
        }

        /// Safety:
        ///   Returning None is valid if no EGL display is associated.
        fn get_egl_display(&self) -> Option<har_platform_api::looper::HarGlDisplay> {
            None
        }
    }

    impl HarGlContext for MockHarGlContext {
        fn width(&self) -> u32 {
            self.width
        }
        fn height(&self) -> u32 {
            self.height
        }
    }

    #[test]
    fn test_har_gl_context_defaults() {
        let ctx = MockHarGlContext::new(800, 600);
        assert_eq!(ctx.width(), 800);
        assert_eq!(ctx.height(), 600);
        assert!(ctx.stats().is_none());
        assert!(!ctx.is_pending_page_flip().unwrap());
    }

    #[test]
    #[allow(deprecated)]
    fn test_har_gl_context_id_variants() {
        let direct_id = HarDirectRenderingContextId {
            path: "".to_string(),
            connector_interface: None,
            interface_id: None,
            edid_hash: None,
            color_format: None,
            samples: None,
            width: None,
            height: None,
            use_preferred_mode: false,
            use_exact_size: false,
            use_msaa_resolve_buffer: false,
            z_order: None,
        };
        let ctx_id_direct = HarGlContextId::DirectRendering(direct_id.clone());

        let surfaceless_id = HarSurfacelessContextId { unique_id: None, width: 100, height: 100 };
        let ctx_id_surfaceless = HarGlContextId::Surfaceless(surfaceless_id.clone());

        match ctx_id_direct {
            HarGlContextId::DirectRendering(id) => assert_eq!(id.width, direct_id.width),
            _ => panic!("Expected DirectRendering variant"),
        }

        match ctx_id_surfaceless {
            HarGlContextId::Surfaceless(id) => assert_eq!(id.width, surfaceless_id.width),
            _ => panic!("Expected Surfaceless variant"),
        }
    }

    #[test]
    fn test_har_gl_context_id_traits() {
        let surfaceless_id = HarSurfacelessContextId { unique_id: None, width: 100, height: 100 };
        let ctx1 = HarGlContextId::Surfaceless(surfaceless_id.clone());
        let ctx2 = HarGlContextId::Surfaceless(surfaceless_id.clone());

        // Test Clone and Eq
        assert_eq!(ctx1, ctx2);
        assert_eq!(ctx1.clone(), ctx2);

        // Test Hash (implied by Eq/Hash derivation, just ensure it can be hashed)
        use std::collections::HashSet;
        let mut set = HashSet::new();
        set.insert(ctx1.clone());
        assert!(set.contains(&ctx2));

        // Test PartialOrd/Ord
        assert_eq!(ctx1.partial_cmp(&ctx2), Some(std::cmp::Ordering::Equal));
        assert_eq!(ctx1.cmp(&ctx2), std::cmp::Ordering::Equal);
    }
}
