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

//! Touch input of a zone client: what the master's `wl_seat` sends for this zone.
//!
//! The GL context is created inside the looper, out of the app's reach, so the touches
//! travel through one process-wide channel: the app calls [`subscribe`] (before or after
//! the context exists) and feeds what arrives into harry like its evdev input. A zone
//! client opens no input device of its own; the master owns the panel.

use std::ffi::c_void;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Mutex;

use har_wayland_client_bindgen as hwc;

/// Phase of a touch point, as `wl_touch` reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZoneTouchPhase {
    /// The finger touched the zone.
    Down,
    /// The finger moved (it may be outside the zone by now; the sequence stays here).
    Motion,
    /// The finger left the panel.
    Up,
    /// The master took the touch back (the sequence is over without an up).
    Cancel,
}

/// One touch point in the zone's own pixels: (0, 0) is the top left of the zone, which is
/// the top left of this client's display.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ZoneTouch {
    /// What happened to the finger.
    pub phase: ZoneTouchPhase,
    /// The finger, stable from down to up.
    pub id: i32,
    /// Horizontal position in zone pixels.
    pub x: f64,
    /// Vertical position in zone pixels.
    pub y: f64,
}

static SINK: Mutex<Option<Sender<ZoneTouch>>> = Mutex::new(None);

/// The touches the master sends to this process's zone, from now on. A later call
/// replaces the earlier receiver (its channel closes).
pub fn subscribe() -> Receiver<ZoneTouch> {
    let (tx, rx) = channel();
    *SINK.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx);
    rx
}

/// `hwc_touch_cb`: runs on the shim's input thread.
pub(super) unsafe extern "C" fn on_touch(_user: *mut c_void, phase: u32, id: i32, x: f64, y: f64) {
    let phase = match phase {
        hwc::HWC_TOUCH_DOWN => ZoneTouchPhase::Down,
        hwc::HWC_TOUCH_MOTION => ZoneTouchPhase::Motion,
        hwc::HWC_TOUCH_UP => ZoneTouchPhase::Up,
        _ => ZoneTouchPhase::Cancel,
    };
    let sink = SINK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(tx) = sink.as_ref() {
        // Nobody listening (receiver dropped): the touch is dropped too.
        let _ = tx.send(ZoneTouch { phase, id, x, y });
    }
}
