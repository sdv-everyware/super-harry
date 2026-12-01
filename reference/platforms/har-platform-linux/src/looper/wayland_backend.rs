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

//! Wayland protocol backend implementation for desktop window management.

use har_platform_api::error::Error;
use har_platform_api::graphics::{
    DesktopBackend, HarGlDisplay, HarGlWindow, PlatformEvent, WindowBackend,
};
use har_platform_api::looper::DisplayId;
use har_platform_api::user_input::key_code::KeyCode;
use har_platform_api::user_input::{KeyAction, KeyEvent, RawInputEventType, RawUserInputEvent};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_keyboard::{Event as KeyboardEvent, KeyState};
use wayland_client::protocol::wl_pointer::{ButtonState, Event as PointerEvent};
use wayland_client::protocol::wl_seat::{Capability, WlSeat};
use wayland_client::protocol::wl_shm::WlShm;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Display, EventQueue, GlobalManager, Main};
use wayland_cursor::CursorTheme;
use wayland_egl::WlEglSurface;
use wayland_protocols::unstable::xdg_decoration::v1::client::zxdg_decoration_manager_v1::ZxdgDecorationManagerV1;
use wayland_protocols::unstable::xdg_decoration::v1::client::zxdg_toplevel_decoration_v1::{
    Mode, ZxdgToplevelDecorationV1,
};
use wayland_protocols::xdg_shell::client::xdg_surface::XdgSurface;
use wayland_protocols::xdg_shell::client::xdg_toplevel::XdgToplevel;
use wayland_protocols::xdg_shell::client::xdg_wm_base::XdgWmBase;
use zbus::zvariant;

/// Internal state tracking for Wayland pointer events.
///
/// In Wayland, unlike X11 or Windows, the display server does not manage or
/// draw window cursors. Clients must explicitly create a dedicated cursor
/// surface (`wl_surface`), load shared memory buffers via `wayland-cursor`,
/// and attach/commit them when `wl_pointer::Enter` arrives.
struct PointerState {
    x: f64,
    y: f64,
    #[allow(dead_code)]
    serial: u32,
    seat: Option<Main<WlSeat>>,
    xdg_toplevel: Main<XdgToplevel>,
    width: u32,
    csd_active: Arc<AtomicBool>,
    close_hovered: Arc<AtomicBool>,
    pointer_in_window: bool,
    wl_surface: Main<WlSurface>,
    events: Arc<Mutex<Vec<PlatformEvent>>>,
    cursor_theme: Option<CursorTheme>,
    cursor_surface: Main<WlSurface>,
}

/// Implementation of `WindowBackend` for native Wayland windows.
pub struct WaylandWindowBackend {
    #[allow(dead_code)]
    display: Arc<Display>,
    event_queue: EventQueue,
    #[allow(dead_code)]
    wl_surface: Main<WlSurface>,
    #[allow(dead_code)]
    xdg_surface: Main<XdgSurface>,
    #[allow(dead_code)]
    xdg_toplevel: Main<XdgToplevel>,
    #[allow(dead_code)]
    decoration: Option<Main<ZxdgToplevelDecorationV1>>,
    egl_surface: Option<WlEglSurface>,
    events: Arc<Mutex<Vec<PlatformEvent>>>,
    #[allow(dead_code)]
    width: u32,
    #[allow(dead_code)]
    height: u32,
    csd_active: Arc<AtomicBool>,
    csd_theme_is_dark: bool,
    is_active: Arc<AtomicBool>,
    close_hovered: Arc<AtomicBool>,
    #[allow(dead_code)]
    seat: Option<Main<WlSeat>>,
}

/// Static cache for the global Wayland connection.
///
/// Sharing `Arc<Display>` across multiple open windows and background EGL
/// threads keeps the underlying Wayland socket open across looper teardowns.
/// This eliminates multi-threaded race conditions and segfaults during exit.
static WAYLAND_DISPLAY_CONN: Mutex<Option<Arc<Display>>> = Mutex::new(None);

impl WindowBackend for WaylandWindowBackend {
    fn new(width: u32, height: u32, title: &str) -> Result<Self, Error> {
        // 1. Establish or Reuse Wayland Connection
        // Connects to the Wayland socket indicated by `WAYLAND_DISPLAY`.
        // We cache the connection statically to share it across multiple windows.
        let mut conn_lock = WAYLAND_DISPLAY_CONN.lock().unwrap();
        let display = if let Some(d) = &*conn_lock {
            Arc::clone(d)
        } else {
            let d = Arc::new(
                Display::connect_to_env()
                    .map_err(|e| Error::Msg(format!("Wayland connect failed: {:?}", e)))?,
            );
            *conn_lock = Some(Arc::clone(&d));
            d
        };

        // 2. Initialize Event Queue and Registry Globals
        // Every window creates its own event queue to process window-specific events.
        // A roundtrip ensures the registry binds all available compositor globals.
        let mut event_queue = display.create_event_queue();
        let attached_display = display.attach(event_queue.token());
        let globals = GlobalManager::new(&attached_display);

        event_queue
            .sync_roundtrip(&mut (), |_, _, _| {})
            .map_err(|e| Error::Msg(format!("Wayland roundtrip failed: {:?}", e)))?;

        // 3. Instantiate Core XDG Shell Protocols
        // `XdgWmBase` is the foundational desktop window manager interface.
        // We must acknowledge ping events to prevent the compositor from marking us unresponsive.
        let compositor = globals
            .instantiate_exact::<WlCompositor>(1)
            .map_err(|e| Error::Msg(format!("WlCompositor not found: {:?}", e)))?;

        let xdg_wm_base = globals
            .instantiate_exact::<XdgWmBase>(1)
            .map_err(|e| Error::Msg(format!("XdgWmBase not found: {:?}", e)))?;

        xdg_wm_base.quick_assign(|xdg_wm_base, event, _| {
            if let wayland_protocols::xdg_shell::client::xdg_wm_base::Event::Ping { serial } = event
            {
                xdg_wm_base.pong(serial);
            }
        });

        // 4. Create Window Surface and Toplevel Roles
        // Wraps the basic `wl_surface` with XDG desktop roles (`xdg_surface` and `xdg_toplevel`).
        // Configure events inform us of window resizing, activation state, and close requests.
        let wl_surface = compositor.create_surface();
        wl_surface.quick_assign(|_, _, _| {});

        let xdg_surface = xdg_wm_base.get_xdg_surface(&wl_surface);
        xdg_surface.quick_assign(|xdg_surface, event, _| {
            if let wayland_protocols::xdg_shell::client::xdg_surface::Event::Configure { serial } =
                event
            {
                xdg_surface.ack_configure(serial);
            }
        });

        let xdg_toplevel = xdg_surface.get_toplevel();
        xdg_toplevel.set_title(title.to_string());

        let events = Arc::new(Mutex::new(Vec::new()));
        let events_clone = Arc::clone(&events);

        let is_active = Arc::new(AtomicBool::new(true));
        let is_active_clone = Arc::clone(&is_active);

        xdg_toplevel.quick_assign(move |_, event, _| match event {
            wayland_protocols::xdg_shell::client::xdg_toplevel::Event::Configure {
                width,
                height,
                states,
            } => {
                let active = states.contains(&4);
                is_active_clone.store(active, Ordering::SeqCst);
                if width > 0 && height > 0 {
                    events_clone.lock().unwrap().push(PlatformEvent::Resized {
                        width: width as u32,
                        height: height as u32,
                    });
                }
            }
            wayland_protocols::xdg_shell::client::xdg_toplevel::Event::Close => {
                events_clone.lock().unwrap().push(PlatformEvent::CloseRequested);
            }
            _ => {}
        });

        // 5. Negotiate Window Decorations
        // Probes for the unstable `zxdg_decoration_manager_v1` protocol to request server-side
        // frames. GNOME/Mutter rejects server-side decorations, forcing us to fall back to CSD.
        let decoration_manager = globals.instantiate_exact::<ZxdgDecorationManagerV1>(1).ok();
        let is_gnome = std::env::var("XDG_CURRENT_DESKTOP")
            .map(|s| s.to_lowercase().contains("gnome") || s.to_lowercase().contains("ubuntu"))
            .unwrap_or(false);
        let csd_active = Arc::new(AtomicBool::new(decoration_manager.is_none() || is_gnome));
        let csd_clone = Arc::clone(&csd_active);

        let decoration = if let Some(mgr) = decoration_manager {
            let deco = mgr.get_toplevel_decoration(&xdg_toplevel);
            deco.set_mode(Mode::ServerSide);
            deco.quick_assign(move |_, event, _| {
                if let wayland_protocols::unstable::xdg_decoration::v1::client::zxdg_toplevel_decoration_v1::Event::Configure { mode } = event {
                    if mode == Mode::ClientSide {
                        csd_clone.store(true, Ordering::SeqCst);
                    }
                }
            });
            Some(deco)
        } else {
            None
        };

        // 6. Query System Color Scheme via DBus
        // Inspects the Freedesktop Desktop Portal settings to determine if the user prefers
        // a dark mode theme, ensuring our Client-Side Decorations match system aesthetics.
        let csd_theme_is_dark = match zbus::blocking::Connection::session() {
            Ok(conn) => match conn.call_method(
                Some("org.freedesktop.portal.Desktop"),
                "/org/freedesktop/portal/desktop",
                Some("org.freedesktop.portal.Settings"),
                "Read",
                &("org.freedesktop.appearance", "color-scheme"),
            ) {
                Ok(reply) => {
                    // Collapsing four nested enum unwraps into a single pattern would harm
                    // readability of DBus parsing.
                    #[allow(clippy::collapsible_match)]
                    if let Ok(val) = reply.body::<zvariant::Value>() {
                        if let zvariant::Value::Structure(s) = val {
                            if let Some(zvariant::Value::U32(scheme)) = s.fields().first() {
                                *scheme == 1
                            } else {
                                true
                            }
                        } else {
                            true
                        }
                    } else {
                        true
                    }
                }
                Err(_) => true,
            },
            Err(_) => true,
        };

        // 7. Initialize Input Devices and Cursor Themes
        // Binds the global `wl_seat` singleton representing keyboard and pointer devices.
        // Allocates a shared memory pool (`wl_shm`) to load standard cursor theme buffers.
        let shm = globals.instantiate_exact::<WlShm>(1).ok();
        let cursor_theme = shm.map(|shm_obj| CursorTheme::load(24, &shm_obj));
        let cursor_surface = compositor.create_surface();
        cursor_surface.quick_assign(|_, _, _| {});

        let close_hovered = Arc::new(AtomicBool::new(false));
        let close_hovered_clone = Arc::clone(&close_hovered);

        let seat = globals.instantiate_exact::<WlSeat>(1).ok();

        if let Some(s) = &seat {
            // Wayland event proxies are thread-local (!Send/!Sync) by design, but wrapped in
            // Arc<Mutex> solely to share state across event closures running on the single
            // looper thread.
            #[allow(clippy::arc_with_non_send_sync)]
            let ptr_state = Arc::new(Mutex::new(PointerState {
                x: 0.0,
                y: 0.0,
                serial: 0,
                seat: Some(s.clone()),
                xdg_toplevel: xdg_toplevel.clone(),
                width,
                csd_active: Arc::clone(&csd_active),
                close_hovered: close_hovered_clone,
                pointer_in_window: false,
                wl_surface: wl_surface.clone(),
                events: Arc::clone(&events),
                cursor_theme,
                cursor_surface,
            }));

            let kbd_events = Arc::clone(&events);

            s.quick_assign(move |seat, event, _| {
                if let wayland_client::protocol::wl_seat::Event::Capabilities { capabilities } =
                    event
                {
                    if capabilities.contains(Capability::Pointer) {
                        let pointer = seat.get_pointer();
                        let state_clone = Arc::clone(&ptr_state);
                        pointer.quick_assign(move |pointer, ptr_event, _| match ptr_event {
                            PointerEvent::Enter { serial, surface, surface_x, surface_y } => {
                                let mut st = state_clone.lock().unwrap();
                                // Wayland compositor seats broadcast motion events across the
                                // shared client connection. Comparing `wl_surface` proxies
                                // ensures hover states don't bleed between multiple open windows.
                                if surface.as_ref().equals(st.wl_surface.as_ref()) {
                                    st.pointer_in_window = true;
                                    st.serial = serial;
                                    st.x = surface_x;
                                    st.y = surface_y;
                                    let cursor_proxy = st
                                        .cursor_theme
                                        .as_mut()
                                        .and_then(|t| t.get_cursor("left_ptr"))
                                        .map(|c| c[0].clone());

                                    if let Some(cursor_buf) = cursor_proxy {
                                        st.cursor_surface.attach(Some(&cursor_buf), 0, 0);
                                        st.cursor_surface.commit();
                                        let (hx, hy) = cursor_buf.hotspot();
                                        pointer.set_cursor(
                                            serial,
                                            Some(&st.cursor_surface),
                                            hx as i32,
                                            hy as i32,
                                        );
                                    }
                                }
                            }
                            PointerEvent::Leave { surface, .. } => {
                                let mut st = state_clone.lock().unwrap();
                                if surface.as_ref().equals(st.wl_surface.as_ref()) {
                                    st.pointer_in_window = false;
                                    st.close_hovered.store(false, Ordering::SeqCst);
                                }
                            }
                            PointerEvent::Motion { surface_x, surface_y, .. } => {
                                let mut st = state_clone.lock().unwrap();
                                st.x = surface_x;
                                st.y = surface_y;
                                let csd_active_val = st.csd_active.load(Ordering::SeqCst);
                                let csd_offset = if csd_active_val { 32.0 } else { 0.0 };
                                if st.pointer_in_window && csd_active_val {
                                    let hovered =
                                        surface_x >= (st.width as f64 - 32.0) && surface_y < 32.0;
                                    st.close_hovered.store(hovered, Ordering::SeqCst);
                                }
                                if st.pointer_in_window && surface_y >= csd_offset {
                                    st.events.lock().unwrap().push(PlatformEvent::UserInput(
                                        RawUserInputEvent {
                                            display_id: DisplayId::new(0),
                                            x: surface_x,
                                            y: surface_y - csd_offset,
                                            event_type: RawInputEventType::MouseMove,
                                            pointer_id: Some(0),
                                        },
                                    ));
                                }
                            }
                            PointerEvent::Button { serial, button, state: btn_state, .. } => {
                                let st = state_clone.lock().unwrap();
                                if button == 272 {
                                    let csd_active_val = st.csd_active.load(Ordering::SeqCst);
                                    let csd_offset = if csd_active_val { 32.0 } else { 0.0 };
                                    if btn_state == ButtonState::Pressed {
                                        if csd_active_val && st.y < 32.0 {
                                            if st.x >= (st.width as f64 - 32.0) {
                                                st.events
                                                    .lock()
                                                    .unwrap()
                                                    .push(PlatformEvent::CloseRequested);
                                            } else if let Some(seat_obj) = &st.seat {
                                                st.xdg_toplevel._move(seat_obj, serial);
                                            }
                                        } else {
                                            st.events.lock().unwrap().push(
                                                PlatformEvent::UserInput(RawUserInputEvent {
                                                    display_id: DisplayId::new(0),
                                                    x: st.x,
                                                    y: st.y - csd_offset,
                                                    event_type: RawInputEventType::MouseDown,
                                                    pointer_id: Some(button as u64),
                                                }),
                                            );
                                        }
                                    } else if btn_state == ButtonState::Released
                                        && !(csd_active_val && st.y < 32.0)
                                    {
                                        st.events.lock().unwrap().push(PlatformEvent::UserInput(
                                            RawUserInputEvent {
                                                display_id: DisplayId::new(0),
                                                x: st.x,
                                                y: st.y - csd_offset,
                                                event_type: RawInputEventType::MouseUp,
                                                pointer_id: Some(button as u64),
                                            },
                                        ));
                                    }
                                }
                            }
                            _ => {}
                        });
                    }

                    if capabilities.contains(Capability::Keyboard) {
                        let keyboard = seat.get_keyboard();
                        let kbd_evs = Arc::clone(&kbd_events);
                        keyboard.quick_assign(move |_, kbd_event, _| {
                            if let KeyboardEvent::Key { key, state: key_state, .. } = kbd_event {
                                if let Some(code) = translate_wayland_keycode(key) {
                                    let action = if key_state == KeyState::Pressed {
                                        KeyAction::Press
                                    } else {
                                        KeyAction::Release
                                    };
                                    kbd_evs
                                        .lock()
                                        .unwrap()
                                        .push(PlatformEvent::Key(KeyEvent { code, action }));
                                }
                            }
                        });
                    }
                }
            });
        }

        wl_surface.commit();

        event_queue
            .sync_roundtrip(&mut (), |_, _, _| {})
            .map_err(|e| Error::Msg(format!("Wayland roundtrip failed: {:?}", e)))?;

        // 8. Commit Surface and Initialize EGL
        // A final roundtrip flushes all setup requests before creating the native EGL window
        // surface wrapper (`WlEglSurface`) used by Mesa EGL.
        let egl_surface = WlEglSurface::new(&wl_surface, width as i32, height as i32);

        Ok(WaylandWindowBackend {
            display,
            event_queue,
            wl_surface,
            xdg_surface,
            xdg_toplevel,
            decoration,
            egl_surface: Some(egl_surface),
            events,
            width,
            height,
            csd_active,
            csd_theme_is_dark,
            is_active,
            close_hovered,
            seat,
        })
    }

    fn poll_events(&mut self) -> Vec<PlatformEvent> {
        if let Some(guard) = self.event_queue.prepare_read() {
            let _ = guard.read_events();
        }
        let _ = self.event_queue.dispatch_pending(&mut (), |_, _, _| {});
        let _ = self.display.flush();
        let mut events = self.events.lock().unwrap();
        let res = events.clone();
        events.clear();
        res
    }

    fn resize(&mut self, width: u32, height: u32) {
        self.width = width;
        self.height = height;
        if let Some(surface) = &mut self.egl_surface {
            surface.resize(width as i32, height as i32, 0, 0);
        }
    }

    fn window_handle(&self) -> HarGlWindow {
        // SAFETY: self.egl_surface is an active, valid Wayland EGL window surface guaranteed by
        // the backend.
        unsafe {
            HarGlWindow::from_ptr(self.egl_surface.as_ref().unwrap().ptr() as *mut std::ffi::c_void)
        }
    }

    fn display_handle(&self) -> Option<HarGlDisplay> {
        // SAFETY: `self.display` is an active, valid Wayland display connection guaranteed by
        // the backend.
        Some(unsafe { HarGlDisplay::from_ptr(self.display.c_ptr() as *const std::ffi::c_void) })
    }

    fn backend_type(&self) -> DesktopBackend {
        DesktopBackend::Wayland
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

/// Explicit destruction of Wayland protocol proxies.
///
/// In `wayland-client` 0.29, dropping Rust proxy wrappers only deallocates local
/// memory handles but does not transmit XDG shell destruction requests across
/// the wire. Explicitly invoking `.destroy()` and `.flush()` is required to
/// instantly unmap and remove windows from the screen on close.
impl Drop for WaylandWindowBackend {
    fn drop(&mut self) {
        // Explicitly drop the EGL window surface first, to detach it from the wl_surface.
        self.egl_surface.take();

        // Destroy the XDG shell and Wayland surface proxies.
        if let Some(deco) = &self.decoration {
            deco.destroy();
        }
        self.xdg_toplevel.destroy();
        self.xdg_surface.destroy();
        self.wl_surface.destroy();

        // Flush all destroy messages to the compositor.
        let _ = self.display.flush();
        log::info!("Wayland window backend destroyed and socket flushed");
    }
}

impl WaylandWindowBackend {
    /// Returns whether Client-Side Decorations (CSD) are active for this window.
    pub fn is_csd_active(&self) -> bool {
        self.csd_active.load(Ordering::SeqCst)
    }

    /// Returns whether the active CSD theme is dark mode.
    pub fn csd_theme_is_dark(&self) -> bool {
        self.csd_theme_is_dark
    }

    /// Returns whether the window is currently focused/active.
    pub fn is_window_active(&self) -> bool {
        self.is_active.load(Ordering::SeqCst)
    }

    /// Returns whether the CSD close button is currently hovered.
    pub fn close_button_hovered(&self) -> bool {
        self.close_hovered.load(Ordering::SeqCst)
    }
}

fn translate_wayland_keycode(key: u32) -> Option<KeyCode> {
    match key {
        1 => Some(KeyCode::Escape),
        2 => Some(KeyCode::Key1),
        3 => Some(KeyCode::Key2),
        4 => Some(KeyCode::Key3),
        5 => Some(KeyCode::Key4),
        6 => Some(KeyCode::Key5),
        7 => Some(KeyCode::Key6),
        8 => Some(KeyCode::Key7),
        9 => Some(KeyCode::Key8),
        10 => Some(KeyCode::Key9),
        11 => Some(KeyCode::Key0),
        14 => Some(KeyCode::Backspace),
        15 => Some(KeyCode::Tab),
        16 => Some(KeyCode::Q),
        17 => Some(KeyCode::W),
        18 => Some(KeyCode::E),
        19 => Some(KeyCode::R),
        20 => Some(KeyCode::T),
        21 => Some(KeyCode::Y),
        22 => Some(KeyCode::U),
        23 => Some(KeyCode::I),
        24 => Some(KeyCode::O),
        25 => Some(KeyCode::P),
        28 => Some(KeyCode::Enter),
        29 => Some(KeyCode::LeftControl),
        30 => Some(KeyCode::A),
        31 => Some(KeyCode::S),
        32 => Some(KeyCode::D),
        33 => Some(KeyCode::F),
        34 => Some(KeyCode::G),
        35 => Some(KeyCode::H),
        36 => Some(KeyCode::J),
        37 => Some(KeyCode::K),
        38 => Some(KeyCode::L),
        42 => Some(KeyCode::LeftShift),
        44 => Some(KeyCode::Z),
        45 => Some(KeyCode::X),
        46 => Some(KeyCode::C),
        47 => Some(KeyCode::V),
        48 => Some(KeyCode::B),
        49 => Some(KeyCode::N),
        50 => Some(KeyCode::M),
        54 => Some(KeyCode::RightShift),
        56 => Some(KeyCode::LeftAlt),
        57 => Some(KeyCode::Space),
        58 => Some(KeyCode::CapsLock),
        59 => Some(KeyCode::F1),
        60 => Some(KeyCode::F2),
        61 => Some(KeyCode::F3),
        62 => Some(KeyCode::F4),
        63 => Some(KeyCode::F5),
        64 => Some(KeyCode::F6),
        65 => Some(KeyCode::F7),
        66 => Some(KeyCode::F8),
        67 => Some(KeyCode::F9),
        68 => Some(KeyCode::F10),
        102 => Some(KeyCode::Home),
        103 => Some(KeyCode::Up),
        104 => Some(KeyCode::PageUp),
        105 => Some(KeyCode::Left),
        106 => Some(KeyCode::Right),
        107 => Some(KeyCode::End),
        108 => Some(KeyCode::Down),
        109 => Some(KeyCode::PageDown),
        111 => Some(KeyCode::Delete),
        _ => Some(KeyCode::Other(key)),
    }
}
