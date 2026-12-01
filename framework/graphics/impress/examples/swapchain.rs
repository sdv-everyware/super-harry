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

//! Swapchain Example for Impress
//!
//! This example demonstrates how to set up off-screen rendering using Filament's
//! custom EglImageProvider and composite the resulting frames onto a host-side
//! window surface using a `SurfacePool`.

use har_gl_context::external_render_context::{SharedSurface, SurfacePool};
use impress::{EglImageProvider, Float3, LightType, View};
use khronos_egl::{DynamicInstance, EGL1_5};
use std::collections::HashMap;
use std::sync::{mpsc, Arc};
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::Window;

/// An implementation of Filament's [`EglImageProvider`] that serves as the bridge between
/// the main compositor thread and Filament's background rendering thread.
///
/// This structure receives pre-allocated, EGL-backed [`SharedSurface`] instances from the
/// main thread over a channel (`rx_acquire`), registers them for off-screen rendering inside
/// `acquire_image`, and sends the completed frames back via `tx_composite` upon `release_image`.
struct PoolImageProvider {
    rx_acquire: mpsc::Receiver<SharedSurface>,
    width: u32,
    height: u32,
    active_surfaces: HashMap<*mut std::ffi::c_void, SharedSurface>,
    tx_composite: mpsc::Sender<SharedSurface>,
    window: Arc<Window>,
}

impl EglImageProvider for PoolImageProvider {
    fn acquire_image(&mut self) -> Option<(*mut std::ffi::c_void, u32, u32)> {
        // Fetch pre-acquired SharedSurface from the channel populated by the main thread.
        let shared_surface = self
            .rx_acquire
            .try_recv()
            .inspect_err(|err| {
                eprintln!("[PoolImageProvider] acquire_image failed to receive surface: {err:?}");
            })
            .ok()?;
        let ptr = shared_surface.as_egl_image().as_ptr();

        self.active_surfaces.insert(ptr, shared_surface);

        Some((ptr, self.width, self.height))
    }

    fn release_image(&mut self, egl_image: *mut std::ffi::c_void) {
        if let Some(shared_surface) = self.active_surfaces.remove(&egl_image) {
            // Send the completed frame to the host thread for compositing.
            let _ = self.tx_composite.send(shared_surface);
            // Wake up the winit event loop to process the new frame.
            self.window.request_redraw();
        } else {
            eprintln!(
                "[PoolImageProvider] release_image warning: ptr={:?} not tracked!",
                egl_image
            );
        }
    }
}

/// Holds the active 3D model nodes (car anchor and lighting) loaded within Filament.
struct ExampleState {
    anchor_node: impress::Node,
    _light_node: impress::Node,
}

/// A simple host-side GLES renderer responsible for drawing a textured 3D cube onto the
/// window surface. The cube maps the off-screen rendered EGLImage frame onto its faces.
struct CubeRenderer {
    program: gl::types::GLuint,
    vao: gl::types::GLuint,
    vbo: gl::types::GLuint,
    u_mvp: gl::types::GLint,
    u_texture: gl::types::GLint,
}

impl CubeRenderer {
    /// Compiles the vertex/fragment shaders, links the GL program, and uploads the
    /// static cube vertex buffers to the GPU.
    ///
    /// # Safety
    ///
    /// The host EGL context must be current on the calling thread.
    fn new() -> Self {
        let vs_source = "#version 300 es
            layout(location = 0) in vec3 position;
            layout(location = 1) in vec2 uv;
            uniform mat4 u_mvp;
            out vec2 v_uv;
            void main() {
                v_uv = uv;
                gl_Position = u_mvp * vec4(position, 1.0);
            }";

        let fs_source = "#version 300 es
            precision mediump float;
            uniform sampler2D u_texture;
            in vec2 v_uv;
            out vec4 color;
            void main() {
                color = texture(u_texture, v_uv);
            }";

        // SAFETY: The host EGL context is current, allowing GLES shader compilation.
        let vs = unsafe { Self::compile_shader(gl::VERTEX_SHADER, vs_source) };
        // SAFETY: The host EGL context is current, allowing GLES shader compilation.
        let fs = unsafe { Self::compile_shader(gl::FRAGMENT_SHADER, fs_source) };

        // SAFETY: The host EGL context is current, allowing shader program linking.
        let program = unsafe { Self::link_program(vs, fs) };

        // SAFETY: Shaders are compiled and linked into program, so we can delete
        // their temp handles.
        unsafe {
            gl::DeleteShader(vs);
            gl::DeleteShader(fs);
        }

        // SAFETY: The host EGL context is current, allowing uniform location queries.
        let (u_mvp, u_texture) = unsafe {
            let u_mvp = gl::GetUniformLocation(program, c"u_mvp".as_ptr());
            let u_texture = gl::GetUniformLocation(program, c"u_texture".as_ptr());
            (u_mvp, u_texture)
        };

        // SAFETY: The host EGL context is current, allowing VAO/VBO buffer creation.
        let (vao, vbo) = unsafe { Self::create_cube_buffers() };

        Self { program, vao, vbo, u_mvp, u_texture }
    }

    /// Compiles a vertex or fragment shader from GLSL source.
    ///
    /// # Safety
    ///
    /// The host EGL context must be current on this thread, and `source` must be a valid
    /// GLSL shader string.
    unsafe fn compile_shader(shader_type: gl::types::GLenum, source: &str) -> gl::types::GLuint {
        // SAFETY: The safety contract of this function requires the caller to ensure
        // a GLES context is current.
        unsafe {
            let shader = gl::CreateShader(shader_type);
            gl::ShaderSource(shader, 1, &(source.as_ptr() as *const i8), &(source.len() as i32));
            gl::CompileShader(shader);
            Self::check_shader_compile(shader);
            shader
        }
    }

    /// Links compiled vertex and fragment shaders into a shader program.
    ///
    /// # Safety
    ///
    /// The host EGL context must be current on this thread, and `vs`/`fs` must be valid,
    /// compiled GLES shader handles.
    unsafe fn link_program(vs: gl::types::GLuint, fs: gl::types::GLuint) -> gl::types::GLuint {
        // SAFETY: The safety contract of this function requires the caller to ensure
        // a GLES context is current.
        unsafe {
            let program = gl::CreateProgram();
            gl::AttachShader(program, vs);
            gl::AttachShader(program, fs);
            gl::LinkProgram(program);
            Self::check_program_link(program);
            program
        }
    }

    /// Generates and uploads the static 3D cube vertex/UV buffer.
    ///
    /// # Safety
    ///
    /// The host EGL context must be current on this thread.
    unsafe fn create_cube_buffers() -> (gl::types::GLuint, gl::types::GLuint) {
        let mut vao = 0;
        let mut vbo = 0;
        // SAFETY: The safety contract of this function requires the caller to ensure
        // a GLES context is current.
        unsafe {
            gl::GenVertexArrays(1, &mut vao);
            gl::GenBuffers(1, &mut vbo);

            gl::BindVertexArray(vao);
            gl::BindBuffer(gl::ARRAY_BUFFER, vbo);
        }

        #[repr(C)]
        struct Vertex {
            pos: [f32; 3],
            uv: [f32; 2],
        }

        let vertices = [
            // Front face (Z = 0.5)
            Vertex { pos: [-0.5, -0.5, 0.5], uv: [0.0, 0.0] },
            Vertex { pos: [0.5, -0.5, 0.5], uv: [1.0, 0.0] },
            Vertex { pos: [-0.5, 0.5, 0.5], uv: [0.0, 1.0] },
            Vertex { pos: [-0.5, 0.5, 0.5], uv: [0.0, 1.0] },
            Vertex { pos: [0.5, -0.5, 0.5], uv: [1.0, 0.0] },
            Vertex { pos: [0.5, 0.5, 0.5], uv: [1.0, 1.0] },
            // Back face (Z = -0.5)
            Vertex { pos: [-0.5, -0.5, -0.5], uv: [1.0, 0.0] },
            Vertex { pos: [-0.5, 0.5, -0.5], uv: [1.0, 1.0] },
            Vertex { pos: [0.5, -0.5, -0.5], uv: [0.0, 0.0] },
            Vertex { pos: [0.5, -0.5, -0.5], uv: [0.0, 0.0] },
            Vertex { pos: [-0.5, 0.5, -0.5], uv: [1.0, 1.0] },
            Vertex { pos: [0.5, 0.5, -0.5], uv: [0.0, 1.0] },
            // Left face (X = -0.5)
            Vertex { pos: [-0.5, -0.5, -0.5], uv: [0.0, 0.0] },
            Vertex { pos: [-0.5, -0.5, 0.5], uv: [1.0, 0.0] },
            Vertex { pos: [-0.5, 0.5, -0.5], uv: [0.0, 1.0] },
            Vertex { pos: [-0.5, 0.5, -0.5], uv: [0.0, 1.0] },
            Vertex { pos: [-0.5, -0.5, 0.5], uv: [1.0, 0.0] },
            Vertex { pos: [-0.5, 0.5, 0.5], uv: [1.0, 1.0] },
            // Right face (X = 0.5)
            Vertex { pos: [0.5, -0.5, -0.5], uv: [1.0, 0.0] },
            Vertex { pos: [0.5, 0.5, -0.5], uv: [1.0, 1.0] },
            Vertex { pos: [0.5, -0.5, 0.5], uv: [0.0, 0.0] },
            Vertex { pos: [0.5, -0.5, 0.5], uv: [0.0, 0.0] },
            Vertex { pos: [0.5, 0.5, -0.5], uv: [1.0, 1.0] },
            Vertex { pos: [0.5, 0.5, 0.5], uv: [0.0, 1.0] },
            // Top face (Y = 0.5)
            Vertex { pos: [-0.5, 0.5, -0.5], uv: [0.0, 1.0] },
            Vertex { pos: [-0.5, 0.5, 0.5], uv: [0.0, 0.0] },
            Vertex { pos: [0.5, 0.5, -0.5], uv: [1.0, 1.0] },
            Vertex { pos: [0.5, 0.5, -0.5], uv: [1.0, 1.0] },
            Vertex { pos: [-0.5, 0.5, 0.5], uv: [0.0, 0.0] },
            Vertex { pos: [0.5, 0.5, 0.5], uv: [1.0, 0.0] },
            // Bottom face (Y = -0.5)
            Vertex { pos: [-0.5, -0.5, -0.5], uv: [0.0, 0.0] },
            Vertex { pos: [0.5, -0.5, -0.5], uv: [1.0, 0.0] },
            Vertex { pos: [-0.5, -0.5, 0.5], uv: [0.0, 1.0] },
            Vertex { pos: [-0.5, -0.5, 0.5], uv: [0.0, 1.0] },
            Vertex { pos: [0.5, -0.5, -0.5], uv: [1.0, 0.0] },
            Vertex { pos: [0.5, -0.5, 0.5], uv: [1.0, 1.0] },
        ];

        // SAFETY: The safety contract of this function requires the caller to ensure
        // a GLES context is current.
        unsafe {
            gl::BufferData(
                gl::ARRAY_BUFFER,
                (vertices.len() * std::mem::size_of::<Vertex>()) as gl::types::GLsizeiptr,
                vertices.as_ptr() as *const std::ffi::c_void,
                gl::STATIC_DRAW,
            );

            gl::EnableVertexAttribArray(0);
            gl::VertexAttribPointer(
                0,
                3,
                gl::FLOAT,
                gl::FALSE,
                std::mem::size_of::<Vertex>() as i32,
                std::ptr::null(),
            );

            gl::EnableVertexAttribArray(1);
            gl::VertexAttribPointer(
                1,
                2,
                gl::FLOAT,
                gl::FALSE,
                std::mem::size_of::<Vertex>() as i32,
                (3 * std::mem::size_of::<f32>()) as *const std::ffi::c_void,
            );

            gl::BindVertexArray(0);
        }

        (vao, vbo)
    }

    /// Draws the textured cube using the specified active texture ID and MVP matrix.
    ///
    /// # Safety
    ///
    /// The host EGL context must be current on the calling thread.
    fn draw(&self, texture: gl::types::GLuint, mvp: &[f32; 16]) {
        // SAFETY: The host EGL context is current on this thread (no other thread has
        // access to it, and this thread never makes a different context current), and
        // we bind the active GL texture unit to draw 36 vertices using our compiled
        // shader program.
        unsafe {
            gl::UseProgram(self.program);
            gl::ActiveTexture(gl::TEXTURE0);
            gl::BindTexture(gl::TEXTURE_2D, texture);
            gl::Uniform1i(self.u_texture, 0);

            gl::UniformMatrix4fv(self.u_mvp, 1, gl::FALSE, mvp.as_ptr());

            gl::BindVertexArray(self.vao);
            gl::DrawArrays(gl::TRIANGLES, 0, 36);
            gl::BindVertexArray(0);
        }
    }

    /// Checks shader compile status.
    ///
    /// # Safety
    ///
    /// The host EGL context must be current on this thread, and `shader` must be a valid
    /// OpenGL shader handle.
    unsafe fn check_shader_compile(shader: gl::types::GLuint) {
        let mut success = 0;
        // SAFETY: The safety contract of this function requires the caller to ensure
        // a GLES context is current.
        unsafe {
            gl::GetShaderiv(shader, gl::COMPILE_STATUS, &mut success);
            if success == gl::FALSE as i32 {
                let mut len = 0;
                gl::GetShaderiv(shader, gl::INFO_LOG_LENGTH, &mut len);
                let mut log = vec![0; len as usize];
                gl::GetShaderInfoLog(
                    shader,
                    len,
                    std::ptr::null_mut(),
                    log.as_mut_ptr() as *mut i8,
                );
                panic!("Shader compile error: {}", String::from_utf8_lossy(&log));
            }
        }
    }

    /// Checks program link status.
    ///
    /// # Safety
    ///
    /// The host EGL context must be current on this thread, and `program` must be a valid
    /// OpenGL program handle.
    unsafe fn check_program_link(program: gl::types::GLuint) {
        let mut success = 0;
        // SAFETY: The safety contract of this function requires the caller to ensure
        // a GLES context is current.
        unsafe {
            gl::GetProgramiv(program, gl::LINK_STATUS, &mut success);
            if success == gl::FALSE as i32 {
                let mut len = 0;
                gl::GetProgramiv(program, gl::INFO_LOG_LENGTH, &mut len);
                let mut log = vec![0; len as usize];
                gl::GetProgramInfoLog(
                    program,
                    len,
                    std::ptr::null_mut(),
                    log.as_mut_ptr() as *mut i8,
                );
                panic!("Program link error: {}", String::from_utf8_lossy(&log));
            }
        }
    }
}

impl Drop for CubeRenderer {
    fn drop(&mut self) {
        // SAFETY: The host EGL context is current, allowing us to safely delete the compiled
        // program and vertex/buffer objects.
        unsafe {
            gl::DeleteProgram(self.program);
            gl::DeleteVertexArrays(1, &self.vao);
            gl::DeleteBuffers(1, &self.vbo);
        }
    }
}

const EGL_PLATFORM_X11_KHR: khronos_egl::Enum = 0x31D5;

/// The main application state holding the active winit window, Filament View context,
/// raw EGL display/surface/context resources for the host compositor thread, the thread-bound
/// EGL surface pool, and the GLES textured cube renderer.
struct SwapchainApp {
    window: Arc<Window>,
    view: View,
    egl: DynamicInstance<EGL1_5>,
    egl_display: khronos_egl::Display,
    egl_surface: khronos_egl::Surface,
    egl_context: khronos_egl::Context,
    pool: Option<SurfacePool>,
    tx_acquire: mpsc::Sender<SharedSurface>,
    rx_composite: mpsc::Receiver<SharedSurface>,
    host_texture: gl::types::GLuint,
    cube_renderer: CubeRenderer,
    current_frame: Option<SharedSurface>,
    state: Option<ExampleState>,
    start_time: std::time::Instant,
}

impl SwapchainApp {
    /// Initializes EGL, configures and creates the display, context, and window surface,
    /// and makes the context current on this thread.
    ///
    /// # Safety
    ///
    /// The window handles provided inside `window` must be valid and persistent.
    unsafe fn init_egl(
        window: &Window,
    ) -> (DynamicInstance<EGL1_5>, khronos_egl::Display, khronos_egl::Surface, khronos_egl::Context)
    {
        use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let raw_window = window.window_handle().unwrap().as_raw();
        let xid = match raw_window {
            RawWindowHandle::Xlib(h) => h.window,
            RawWindowHandle::Xcb(h) => h.window.get() as std::os::raw::c_ulong,
            _ => panic!("Expected X11 window handle (Xlib or Xcb)"),
        };

        // SAFETY: Dynamically loading EGL library is safe as libEGL is a standard system library.
        let egl = unsafe {
            let lib = libloading::Library::new("libEGL.so.1")
                .or_else(|_| libloading::Library::new("libEGL.so"))
                .expect("Failed to load libEGL");
            DynamicInstance::<EGL1_5>::load_required_from(lib)
                .expect("Failed to load EGL entrypoints")
        };

        // SAFETY: The dynamic EGL instance is initialized, and we pass standard X11 platform tags.
        let egl_display = unsafe {
            egl.get_platform_display(
                EGL_PLATFORM_X11_KHR,
                std::ptr::null_mut(),
                &[khronos_egl::ATTRIB_NONE],
            )
        }
        .expect("Failed to get EGL display");

        egl.initialize(egl_display).expect("Failed to initialize EGL");

        let attribs = [
            khronos_egl::SURFACE_TYPE,
            khronos_egl::WINDOW_BIT,
            khronos_egl::RENDERABLE_TYPE,
            khronos_egl::OPENGL_ES3_BIT,
            khronos_egl::DEPTH_SIZE,
            24,
            khronos_egl::NONE,
        ];
        let config = egl
            .choose_first_config(egl_display, &attribs)
            .expect("Failed to choose EGL config")
            .expect("No matching EGL config found");

        let context_attribs = [khronos_egl::CONTEXT_CLIENT_VERSION, 3, khronos_egl::NONE];
        egl.bind_api(khronos_egl::OPENGL_ES_API).expect("Failed to bind OpenGL ES API");
        let egl_context = egl
            .create_context(egl_display, config, None, &context_attribs)
            .expect("Failed to create EGL context");

        // SAFETY: xid is a valid window handle created by winit, and config/egl_display are verified.
        let egl_surface = unsafe {
            egl.create_window_surface(
                egl_display,
                config,
                xid as khronos_egl::NativeWindowType,
                None,
            )
        }
        .expect("Failed to create EGL window surface");

        egl.make_current(egl_display, Some(egl_surface), Some(egl_surface), Some(egl_context))
            .expect("Failed to make EGL context current");

        (egl, egl_display, egl_surface, egl_context)
    }

    /// Loads OpenGL entrypoints and creates the textured cube renderer.
    ///
    /// # Safety
    ///
    /// The host EGL context must be current on the calling thread.
    unsafe fn init_host_compositor(
        egl: &DynamicInstance<EGL1_5>,
    ) -> (gl::types::GLuint, CubeRenderer) {
        gl::load_with(|s| {
            egl.get_proc_address(s)
                .map(|f| f as *const std::ffi::c_void)
                .unwrap_or(std::ptr::null())
        });

        let cube_renderer = CubeRenderer::new();

        let mut host_texture = 0;
        // SAFETY: The EGL context is current on this thread, allowing texture configuration.
        unsafe {
            gl::GenTextures(1, &mut host_texture);
            gl::BindTexture(gl::TEXTURE_2D, host_texture);
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_S, gl::CLAMP_TO_EDGE as i32);
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_T, gl::CLAMP_TO_EDGE as i32);
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::LINEAR as i32);
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::LINEAR as i32);
        }

        (host_texture, cube_renderer)
    }

    /// Creates the safe Filament `View` instance using the custom `PoolImageProvider`.
    ///
    /// # Safety
    ///
    /// `egl_display` must be a valid EGL display handle.
    unsafe fn init_filament_view(
        egl_display: khronos_egl::Display,
        provider: PoolImageProvider,
    ) -> View {
        // SAFETY: We pass std::ptr::null_mut() for the shared context to keep our context
        // completely isolated. EGLImage sharing is display-scoped and does not require
        // context sharing.
        let view = unsafe {
            View::new_hosted_with_egl_platform(
                "SwapchainView",
                egl_display.as_ptr(),
                std::ptr::null_mut(),
                Box::new(provider),
            )
        }
        .expect("Failed to create hosted Filament view");

        view.setup();
        view.resize(800, 600);

        view
    }

    /// Initializes winit window, host EGL platform context, textured GLES cube renderer,
    /// safe `SurfacePool` surface allocator, and triggers loading/compiling of the Filament View.
    fn new(event_loop: &ActiveEventLoop) -> Self {
        let window_attributes = Window::default_attributes()
            .with_inner_size(winit::dpi::PhysicalSize::new(800, 600))
            .with_title("Impress Off-Screen Swapchain Example");
        let window = Arc::new(event_loop.create_window(window_attributes).unwrap());

        // 1. Initialize EGL for Host Compositing
        // SAFETY: The window provided is valid.
        let (egl, egl_display, egl_surface, egl_context) = unsafe { Self::init_egl(&window) };

        // 2. Initialize host GLES resources
        // SAFETY: The EGL context is current on this thread.
        let (host_texture, cube_renderer) = unsafe { Self::init_host_compositor(&egl) };

        // 3. Initialize SurfacePool
        let display_wrapper = har_gl_context::DisplayConnection::from_egl_display(egl_display);
        let pool = SurfacePool::new(display_wrapper, egl_context, 800, 600, 3)
            .expect("Failed to create SurfacePool");

        // 4. Create image provider channels
        let (tx_acquire, rx_acquire) = mpsc::channel();
        let (tx_composite, rx_composite) = mpsc::channel();

        let provider = PoolImageProvider {
            rx_acquire,
            width: 800,
            height: 600,
            active_surfaces: HashMap::new(),
            tx_composite,
            window: window.clone(),
        };

        // 5. Initialize Filament View with custom EglImageProvider
        // SAFETY: egl_display is valid.
        let view = unsafe { Self::init_filament_view(egl_display, provider) };

        Self {
            window,
            view,
            egl,
            egl_display,
            egl_surface,
            egl_context,
            pool: Some(pool),
            tx_acquire,
            rx_composite,
            host_texture,
            cube_renderer,
            current_frame: None,
            state: None,
            start_time: std::time::Instant::now(),
        }
    }
}

impl Drop for SwapchainApp {
    fn drop(&mut self) {
        // Drop the pool first so it can use the EGL context to clean up its textures.
        self.pool.take();

        // SAFETY: The EGL display, context, and surface handles are valid, and the context
        // can be safely released and destroyed on teardown.
        unsafe {
            gl::DeleteTextures(1, &self.host_texture);
            // Tear down EGL
            let _ = self.egl.make_current(self.egl_display, None, None, None);
            let _ = self.egl.destroy_context(self.egl_display, self.egl_context);
            let _ = self.egl.destroy_surface(self.egl_display, self.egl_surface);
            let _ = self.egl.terminate(self.egl_display);
        }
    }
}

/// Adapts winit's lifecycle event loop and maps OS window messages to our active
/// [`SwapchainApp`] instance.
struct AppRunner {
    app: Option<SwapchainApp>,
}

impl ApplicationHandler for AppRunner {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.app.is_none() {
            self.app = Some(SwapchainApp::new(event_loop));
        }

        let app = self.app.as_mut().unwrap();
        if app.state.is_none() {
            // Configure camera viewpoint and projection
            if let Some(camera_node) = app.view.get_camera_node() {
                camera_node.set_local_position(Float3 { x: 0.0, y: 2.0, z: 6.0 });
                camera_node.set_local_rotation(impress::glam_to_quat(glam::Quat::from_rotation_x(
                    -18.4f32.to_radians(),
                )));
            }

            // Load a 3D model and light to render something visible
            let anchor_node = app.view.create_node().expect("Failed to create anchor node");
            let light_node = app.view.create_node().expect("Failed to create light node");

            // Set up directional light source pointing forward-down
            {
                let light_comp = light_node
                    .add_light(LightType::IMPRESS_LIGHT_DIRECTIONAL)
                    .expect("Failed to add light component");
                light_comp.set_color(Float3 { x: 1.0, y: 1.0, z: 1.0 });
                light_comp.set_intensity(300.0);

                light_node.set_local_rotation(impress::glam_to_quat(glam::Quat::from_rotation_x(
                    60.0f32.to_radians(),
                )));
            }

            // Load the sample ego-car model
            let model_path = get_asset_url(
                "service/harry-prebuilt/data/assets/common/adas/build/road_scene/google_car/google_car.glb",
            );
            if let Some(future) = app.view.load_model(&model_path) {
                future.keep_alive_by_node(&anchor_node);
                future.then(&app.view, move |result, _view| {
                    if let Ok(model_node) = result {
                        model_node.set_parent(&anchor_node);
                        model_node.set_local_position(Float3 { x: 0.0, y: 0.0, z: 0.0 });
                        model_node.set_local_scale(Float3 { x: 1.0, y: 1.0, z: 1.0 });

                        if let Some(renderer) = model_node.get_gltf_renderer() {
                            let materials = renderer.get_materials_by_name();
                            if let Some(body_paint) = materials.get("body_paint") {
                                body_paint.set_parameter_float4(
                                    "baseColorFactor",
                                    impress_rs_bindgen::ImpressFloat4 {
                                        x: 1.0,
                                        y: 0.0,
                                        z: 0.0,
                                        w: 1.0,
                                    },
                                );
                            }
                            if let Some(tire) = materials.get("Tire") {
                                tire.set_parameter_float4(
                                    "baseColorFactor",
                                    impress_rs_bindgen::ImpressFloat4 {
                                        x: 0.05,
                                        y: 0.05,
                                        z: 0.05,
                                        w: 1.0,
                                    },
                                );
                            }
                        }
                    } else if let Err(err) = result {
                        eprintln!("Failed to load model: {err}");
                    }
                });
            }

            app.state = Some(ExampleState { anchor_node, _light_node: light_node });
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: winit::window::WindowId,
        event: WindowEvent,
    ) {
        let app = match self.app.as_mut() {
            Some(a) => a,
            None => return,
        };

        match event {
            WindowEvent::CloseRequested => {
                event_loop.exit();
            }
            WindowEvent::RedrawRequested => {
                let Some(ref mut s) = app.state else {
                    return;
                };

                // 1. Slowly rotate the car model around the Y axis
                let elapsed = app.start_time.elapsed().as_secs_f32();
                let angle = elapsed * 0.1745;
                s.anchor_node
                    .set_local_rotation(impress::glam_to_quat(glam::Quat::from_rotation_y(angle)));

                // 2. Pre-acquire a surface from the pool on the main thread
                //    (where context is current).
                let local_surface = app
                    .pool
                    .as_mut()
                    .unwrap()
                    .get_surface()
                    .expect("Failed to get surface from pool");
                let shared_surface = app.pool.as_mut().unwrap().share_surface(local_surface);
                app.tx_acquire
                    .send(shared_surface)
                    .expect("Failed to send shared surface to EGL provider");

                // 3. Trigger Filament to render into EGLImage
                let now_ns = app.start_time.elapsed().as_nanos() as u64;
                app.view.render_next_frame(now_ns.saturating_sub(16_666_666), now_ns);

                // 4. Block waiting for the completed render frame from Filament
                let new_frame = app.rx_composite.recv().expect("Render thread disconnected");

                // Recycle the previous frame if we had one
                if let Some(old_frame) = app.current_frame.replace(new_frame) {
                    if let Err(err) = app.pool.as_mut().unwrap().unshare_surface(old_frame) {
                        eprintln!("Failed to recycle surface: {err:?}");
                    }
                }

                // 5. Draw the current frame on the rotating cube
                if let Some(ref frame) = app.current_frame {
                    // SAFETY: The host EGL context is current, allowing us to safely
                    // configure GL state (depth test, clear color), and bind the shared
                    // EGLImage texture target.
                    unsafe {
                        gl::Enable(gl::DEPTH_TEST);
                        gl::ClearColor(0.2, 0.2, 0.2, 1.0);
                        gl::Clear(gl::COLOR_BUFFER_BIT | gl::DEPTH_BUFFER_BIT);

                        gl::BindTexture(gl::TEXTURE_2D, app.host_texture);
                        if let Err(err) = frame.bind_to_current_texture() {
                            eprintln!("Failed to bind shared surface texture: {err:?}");
                        }
                    }

                    // Compute MVP matrix for the rotating cube
                    let proj =
                        glam::Mat4::perspective_rh(45.0f32.to_radians(), 800.0 / 600.0, 0.1, 10.0);
                    let view = glam::Mat4::look_at_rh(
                        glam::Vec3::new(0.0, 0.0, 2.0),
                        glam::Vec3::ZERO,
                        glam::Vec3::Y,
                    );
                    let model = glam::Mat4::from_rotation_y(elapsed * 0.5)
                        * glam::Mat4::from_rotation_x(elapsed * 0.3);
                    let mvp = proj * view * model;

                    // SAFETY: The host EGL context is current, allowing us to draw
                    // the cube using the bound shared EGLImage texture target.
                    app.cube_renderer.draw(app.host_texture, &mvp.to_cols_array());

                    // Swap the composited frame onto the window surface
                    let _ = app.egl.swap_buffers(app.egl_display, app.egl_surface);
                } else {
                    eprintln!("[Compositor] No current frame available to draw!");
                }

                // 6. Request another redraw to keep the event loop driving
                app.window.request_redraw();
            }
            _ => {}
        }
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(mut app) = self.app.take() {
            app.state = None;
            if let Some(frame) = app.current_frame.take() {
                let _ = app.pool.as_mut().unwrap().unshare_surface(frame);
            }
        }
    }
}

fn main() {
    use winit::platform::x11::EventLoopBuilderExtX11;
    let event_loop = EventLoop::builder().with_x11().build().unwrap();
    let mut runner = AppRunner { app: None };
    let _ = event_loop.run_app(&mut runner);
}

/// Resolves a relative path to an absolute file:// URL by checking typical running locations.
fn get_asset_url(relative_path: &str) -> String {
    let candidates = [
        std::path::PathBuf::from(relative_path),
        std::path::Path::new("framework/graphics/impress").join(relative_path),
        std::path::Path::new("../../..").join(relative_path),
    ];

    for path in &candidates {
        if path.exists() {
            if let Ok(abs_path) = path.canonicalize() {
                return format!("file://{}", abs_path.to_string_lossy());
            }
        }
    }

    format!("file://{}", relative_path)
}
