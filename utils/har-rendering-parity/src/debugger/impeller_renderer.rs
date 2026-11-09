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

use std::ffi::CString;

use glutin::context::PossiblyCurrentContext;
use glutin::display::GetGlDisplay;
use glutin::display::GlDisplay;
use glutin::surface::GlSurface;
use glutin::surface::Surface;
use glutin::surface::WindowSurface;
use har_platform_api::error::Error;
use har_platform_api::graphics::Renderer;
use har_platform_api::looper::RendererHelper;
use har_rendering_parity::layout_helper::ParityLayoutHelper;

/// Sets up an impeller renderer to render to provided GL objects.
pub fn setup_impeller_renderer(
    gl_surface: Surface<WindowSurface>,
    gl_context: PossiblyCurrentContext,
) -> Result<(impeller_renderer::ImpellerRenderer, Option<ParityLayoutHelper>), Error> {
    let (Some(width), Some(height)) = (gl_surface.width(), gl_surface.height()) else {
        return Err(Error::from("Failed to get height/width from GL surface"));
    };
    let impeller_context = ImpellerContext { gl_surface, gl_context };
    let mut impeller_renderer = impeller_renderer::ImpellerRenderer::new(impeller_context)
        .map_err(|e| Error::Msg(format!("Failed to create ImpellerRenderer: {:?}", e)))?;

    let manager = har_rendering_parity::renderer_setup::RendererManager {};
    manager.initialize_renderer(&mut impeller_renderer)?;

    // # Safety: The renderer's context was just set up, so it's safe to set
    // the size of the rendering surface.
    unsafe {
        impeller_renderer.set_size(width, height, 160.0);
    }

    let mut layout_helper = ParityLayoutHelper::new();
    har_rendering_parity::renderer_setup::RendererManager::initialize_helper(&mut layout_helper)?;

    Ok((impeller_renderer, Some(layout_helper)))
}

struct ImpellerContext {
    gl_surface: Surface<WindowSurface>,
    gl_context: PossiblyCurrentContext,
}

// SAFETY: See individual method documentation for implementation safety notes.
unsafe impl har_platform_api::graphics::GLContext for ImpellerContext {
    // SAFETY: The returned pointer will either be a valid pointer to a static OpenGL library
    // function, or null.
    fn resolve_symbol(&self, name: &str) -> *const std::ffi::c_void {
        let name_cstring = CString::new(name).unwrap();
        self.gl_context.display().get_proc_address(name_cstring.as_c_str())
    }

    unsafe fn swap_buffers(&mut self) -> bool {
        self.gl_surface.swap_buffers(&self.gl_context).is_ok()
    }

    // SAFETY: No display is ever returned from this function.
    fn get_egl_display(&self) -> Option<har_platform_api::looper::HarGlDisplay> {
        // Not needed in this context.
        None
    }
}
