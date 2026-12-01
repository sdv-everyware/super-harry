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

//! X11 protocol backend implementation for desktop window management.

use har_platform_api::error::Error;
use har_platform_api::graphics::{
    DesktopBackend, HarGlDisplay, HarGlWindow, PlatformEvent, WindowBackend,
};
use har_platform_api::looper::DisplayId;
use har_platform_api::user_input::key_code::KeyCode;
use har_platform_api::user_input::{KeyAction, KeyEvent, RawInputEventType, RawUserInputEvent};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::ConnectionExt as _;
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

/// Implementation of `WindowBackend` for direct X11 windows.
pub struct X11WindowBackend {
    /// The established X11 connection to the display server.
    conn: RustConnection,
    /// The unique native X11 window identifier (XID).
    win_id: u32,
    /// Current cached width of the window in pixels.
    width: u32,
    /// Current cached height of the window in pixels.
    height: u32,
    /// Cached atom for the `WM_DELETE_WINDOW` protocol to handle close requests cleanly.
    wm_delete_window: Atom,
}

impl WindowBackend for X11WindowBackend {
    fn new(width: u32, height: u32, title: &str) -> Result<Self, Error> {
        let (conn, screen_num) =
            x11rb::connect(None).map_err(|e| Error::Msg(format!("X11 connect failed: {:?}", e)))?;

        let setup = conn.setup();
        let screen = &setup.roots[screen_num];
        let win_id = conn
            .generate_id()
            .map_err(|e| Error::Msg(format!("X11 generate_id failed: {:?}", e)))?;

        let aux = CreateWindowAux::new().background_pixel(screen.white_pixel).event_mask(
            EventMask::EXPOSURE
                | EventMask::STRUCTURE_NOTIFY
                | EventMask::KEY_PRESS
                | EventMask::KEY_RELEASE
                | EventMask::BUTTON_PRESS
                | EventMask::BUTTON_RELEASE
                | EventMask::POINTER_MOTION,
        );

        // Create an input-output window attached to the root screen. The aux event mask
        // registers interest in window resizing, exposure, keyboard inputs, and pointer actions.
        conn.create_window(
            screen.root_depth,
            win_id,
            screen.root,
            0,
            0,
            width as u16,
            height as u16,
            0,
            WindowClass::INPUT_OUTPUT,
            screen.root_visual,
            &aux,
        )
        .map_err(|e| Error::Msg(format!("X11 create_window failed: {:?}", e)))?;

        // Set the standard WM_NAME property to define the visible title in the window manager.
        let title_bytes = title.as_bytes();
        conn.change_property8(
            PropMode::REPLACE,
            win_id,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            title_bytes,
        )
        .map_err(|e| Error::Msg(format!("X11 change_property8 WM_NAME failed: {:?}", e)))?;

        // X11 negotiates higher-level protocols via string atoms. We intern the standard
        // `WM_PROTOCOLS` and `WM_DELETE_WINDOW` atoms to ask the window manager to send a
        // graceful client message when the close button is clicked, rather than
        // force-killing us.
        let wm_protocols = conn
            .intern_atom(false, b"WM_PROTOCOLS")
            .map_err(|e| Error::Msg(format!("X11 intern_atom failed: {:?}", e)))?
            .reply()
            .map_err(|e| Error::Msg(format!("X11 intern_atom reply failed: {:?}", e)))?
            .atom;

        let wm_delete_window = conn
            .intern_atom(false, b"WM_DELETE_WINDOW")
            .map_err(|e| Error::Msg(format!("X11 intern_atom failed: {:?}", e)))?
            .reply()
            .map_err(|e| Error::Msg(format!("X11 intern_atom reply failed: {:?}", e)))?
            .atom;

        conn.change_property32(
            PropMode::REPLACE,
            win_id,
            wm_protocols,
            AtomEnum::ATOM,
            &[wm_delete_window],
        )
        .map_err(|e| Error::Msg(format!("X11 change_property32 failed: {:?}", e)))?;

        conn.map_window(win_id)
            .map_err(|e| Error::Msg(format!("X11 map_window failed: {:?}", e)))?;

        conn.flush().map_err(|e| Error::Msg(format!("X11 flush failed: {:?}", e)))?;

        Ok(X11WindowBackend { conn, win_id, width, height, wm_delete_window })
    }

    fn poll_events(&mut self) -> Vec<PlatformEvent> {
        let mut events = Vec::new();
        while let Ok(Some(event)) = self.conn.poll_for_event() {
            match event {
                x11rb::protocol::Event::ClientMessage(msg) => {
                    if msg.format == 32 && msg.data.as_data32()[0] == self.wm_delete_window {
                        events.push(PlatformEvent::CloseRequested);
                    }
                }
                x11rb::protocol::Event::ConfigureNotify(cfg) => {
                    let new_w = cfg.width as u32;
                    let new_h = cfg.height as u32;
                    if new_w != self.width || new_h != self.height {
                        self.width = new_w;
                        self.height = new_h;
                        events.push(PlatformEvent::Resized { width: new_w, height: new_h });
                    }
                }
                x11rb::protocol::Event::ButtonPress(bp) => {
                    events.push(PlatformEvent::UserInput(RawUserInputEvent {
                        display_id: DisplayId::new(0),
                        x: bp.event_x as f64,
                        y: bp.event_y as f64,
                        event_type: RawInputEventType::MouseDown,
                        pointer_id: Some(bp.detail as u64),
                    }));
                }
                x11rb::protocol::Event::ButtonRelease(br) => {
                    events.push(PlatformEvent::UserInput(RawUserInputEvent {
                        display_id: DisplayId::new(0),
                        x: br.event_x as f64,
                        y: br.event_y as f64,
                        event_type: RawInputEventType::MouseUp,
                        pointer_id: Some(br.detail as u64),
                    }));
                }
                x11rb::protocol::Event::MotionNotify(mn) => {
                    events.push(PlatformEvent::UserInput(RawUserInputEvent {
                        display_id: DisplayId::new(0),
                        x: mn.event_x as f64,
                        y: mn.event_y as f64,
                        event_type: RawInputEventType::MouseMove,
                        pointer_id: Some(0),
                    }));
                }
                x11rb::protocol::Event::KeyPress(kp) => {
                    if let Some(code) = translate_x11_keycode(kp.detail) {
                        events
                            .push(PlatformEvent::Key(KeyEvent { code, action: KeyAction::Press }));
                    }
                }
                x11rb::protocol::Event::KeyRelease(kr) => {
                    if let Some(code) = translate_x11_keycode(kr.detail) {
                        events.push(PlatformEvent::Key(KeyEvent {
                            code,
                            action: KeyAction::Release,
                        }));
                    }
                }
                _ => {}
            }
        }
        events
    }

    fn resize(&mut self, width: u32, height: u32) {
        self.width = width;
        self.height = height;
        let values = ConfigureWindowAux::new().width(width).height(height);
        let _ = self.conn.configure_window(self.win_id, &values);
        let _ = self.conn.flush();
    }

    fn window_handle(&self) -> HarGlWindow {
        // SAFETY: self.win_id is a live, valid X11 window identifier guaranteed by x11rb
        // connection.
        unsafe { HarGlWindow::from_ptr(self.win_id as *mut std::ffi::c_void) }
    }

    fn display_handle(&self) -> Option<HarGlDisplay> {
        // x11rb connects over pure Rust Unix domain sockets without allocating a legacy C Display*
        // struct. Returning None tells Mesa EGL to open its own C-ABI connection to :0 via
        // DEFAULT_DISPLAY.
        None
    }

    fn backend_type(&self) -> DesktopBackend {
        DesktopBackend::X11
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

/// Translates a raw X11 keycode into a platform-agnostic `KeyCode`.
///
/// Standard X11 display servers map physical keys such that the X11 keycode
/// corresponds exactly to the Linux evdev keycode plus 8. This function subtracts
/// the offset to derive the evdev code and maps standard keys, falling back
/// robustly to `KeyCode::Other` for any unlisted variants.
fn translate_x11_keycode(detail: u8) -> Option<KeyCode> {
    let evdev = detail.saturating_sub(8);
    match evdev {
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
        _ => Some(KeyCode::Other(evdev as u32)),
    }
}
