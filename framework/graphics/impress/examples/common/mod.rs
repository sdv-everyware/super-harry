/*
 * Copyright (C) 2026 The Android Open Source Project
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

use impress::View;
use winit::event::{Event, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::Window;

/// Standard example application holding the window and the impress view.
pub struct ExampleApp {
    /// The winit window container.
    pub window: Window,
    /// Safe impress view handle.
    pub view: View,
}

impl ExampleApp {
    /// Creates and initializes the window and Hosted Impress View.
    pub fn new(event_loop: &ActiveEventLoop, title: &str) -> Self {
        // 1. Create winit window.
        let window_attributes = Window::default_attributes()
            .with_inner_size(winit::dpi::PhysicalSize::new(800, 600))
            .with_title(title);
        let window = event_loop.create_window(window_attributes).unwrap();

        // 2. Query raw window handle to obtain window XID.
        use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let raw_window = window.window_handle().unwrap().as_raw();
        let xid = match raw_window {
            RawWindowHandle::Xlib(h) => h.window,
            RawWindowHandle::Xcb(h) => h.window.get() as std::os::raw::c_ulong,
            _ => panic!("Expected X11 window handle (Xlib or Xcb)"),
        };

        // 3. Initialize hosted Impress view directly on the native window.
        // SAFETY: xid is a valid, active native window handle. We pass null for the
        // shared EGL context since we do not perform any host-side rendering.
        let view = unsafe {
            View::new_hosted_on_window(title, std::ptr::null_mut(), xid as *mut std::ffi::c_void)
        }
        .expect("Failed to create hosted Impress view on window");

        view.setup();
        view.resize(800, 600);

        Self { window, view }
    }
}

struct AppWrapper<F> {
    app: Option<ExampleApp>,
    title: &'static str,
    on_event: F,
}

impl<F> winit::application::ApplicationHandler for AppWrapper<F>
where
    F: FnMut(Event<()>, &mut ExampleApp, &ActiveEventLoop),
{
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.app.is_none() {
            self.app = Some(ExampleApp::new(event_loop, self.title));
        }
        if let Some(ref mut a) = self.app {
            (self.on_event)(Event::Resumed, a, event_loop);
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: winit::window::WindowId,
        event: WindowEvent,
    ) {
        if let Some(ref mut a) = self.app {
            match &event {
                WindowEvent::CloseRequested => {
                    event_loop.exit();
                    return;
                }
                WindowEvent::Resized(physical_size) => {
                    a.view.resize(physical_size.width, physical_size.height);
                    if let Some(camera_node) = a.view.get_camera_node() {
                        if let Some(camera) = camera_node.get_camera() {
                            camera.set_projection(
                                45.0,
                                physical_size.width as f32 / physical_size.height as f32,
                                0.1,
                                100.0,
                            );
                        }
                    }
                }
                _ => {}
            }

            let mapped_event = Event::WindowEvent { window_id, event };
            (self.on_event)(mapped_event, a, event_loop);
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(ref mut a) = self.app {
            (self.on_event)(Event::AboutToWait, a, event_loop);
        }
    }

    fn exiting(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(ref mut a) = self.app {
            (self.on_event)(Event::LoopExiting, a, event_loop);
        }
        self.app = None;
    }
}

/// Helper entry point to run an example scene event loop.
pub fn run_example<F>(title: &'static str, on_event: F)
where
    F: FnMut(Event<()>, &mut ExampleApp, &ActiveEventLoop),
{
    use winit::platform::x11::EventLoopBuilderExtX11;
    let event_loop = EventLoop::builder().with_x11().build().unwrap();

    let mut wrapper = AppWrapper { app: None, title, on_event };
    let _ = event_loop.run_app(&mut wrapper);
}
