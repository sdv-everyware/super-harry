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

//! A basic evdev-based input handler implementation for the HAR User Input Platform Abstraction
//! Layer (PAL).

use evdev::{AbsoluteAxisCode, Device, EventSummary, InputEvent, KeyCode, SynchronizationCode};
use har_platform_api::looper::DisplayId;
use har_platform_api::user_input::{
    key_code, KeyAction, KeyEvent, RawInputEventType, RawUserInputEvent, UserInputEvent,
};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{atomic::AtomicBool, Arc, Mutex},
    thread,
    time::Duration,
};
use thiserror::Error;

/// An error that can occur when using the evdev service.
#[derive(Error, Debug)]
pub enum EvdevError {
    /// An error that occurs when reading a directory.
    #[error("Failed to read directory: {0}")]
    ReadDir(#[from] std::io::Error),
    /// An error that occurs when no input devices are found.
    #[error("No input devices found")]
    NoInputDevices,
}

/// A trait for processing evdev input events and converting them to UserInputEvents.
trait EvdevProcessor {
    fn process_event(&mut self, event: &InputEvent) -> Option<UserInputEvent>;
}

/// Maps one absolute axis from device units to display pixels.
///
/// Touch panels report positions in their own units (e.g. 0..32767 on a Weida/eGalax panel)
/// and only virtual devices such as Cuttlefish's touchscreen report pixels. Without a
/// framework there is no InputFlinger to do this, so the service does it when a display size
/// is given: `px = (value - min) / (max - min) * size`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct AxisMap {
    min: f64,
    range: f64,
    size: f64,
}

impl AxisMap {
    fn apply(&self, value: i32) -> f64 {
        (value as f64 - self.min) / self.range * self.size
    }
}

/// X/Y mapping of a device; `None` on an axis keeps the raw value (previous behaviour).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Scale {
    x: Option<AxisMap>,
    y: Option<AxisMap>,
}

impl Scale {
    /// Reads the axis ranges of `device` (EVIOCGABS). `size` is the display size in pixels.
    fn for_device(
        device: &Device,
        x_axis: AbsoluteAxisCode,
        y_axis: AbsoluteAxisCode,
        size: Option<(u32, u32)>,
    ) -> Self {
        let Some((width, height)) = size else { return Self::default() };
        let mut scale = Self::default();
        if let Ok(infos) = device.get_absinfo() {
            for (axis, info) in infos {
                let range = (info.maximum() - info.minimum()) as f64;
                if range <= 0.0 {
                    continue;
                }
                let map = |size: u32| AxisMap { min: info.minimum() as f64, range, size: size as f64 };
                if axis == x_axis {
                    scale.x = Some(map(width));
                } else if axis == y_axis {
                    scale.y = Some(map(height));
                }
            }
        }
        log::info!("Touch scale for {:?} to {:?}: {:?}", device.name(), size, scale);
        scale
    }

    fn x(&self, value: i32) -> f64 {
        self.x.map_or(value as f64, |m| m.apply(value))
    }

    fn y(&self, value: i32) -> f64 {
        self.y.map_or(value as f64, |m| m.apply(value))
    }
}

/// State handler for keyboard events.
#[derive(Default)]
struct KeyboardState;

impl EvdevProcessor for KeyboardState {
    fn process_event(&mut self, event: &InputEvent) -> Option<UserInputEvent> {
        if let EventSummary::Key(_, key_code, value) = event.destructure() {
            return evdev_to_har_keycode(key_code).and_then(|code| {
                let action = match value {
                    1 => KeyAction::Press,
                    0 => KeyAction::Release,
                    _ => return None, // Ignore key repeat (value 2)
                };
                Some(UserInputEvent::KeyEvent(KeyEvent { code, action }))
            });
        }
        None
    }
}

/// State handler for single-touch and mouse-like pointer events.
#[derive(Clone)]
struct PointerState {
    event_template: RawUserInputEvent,
    is_pressed: bool,
    scale: Scale,
}

impl PointerState {
    fn new(display_id: DisplayId) -> Self {
        Self {
            event_template: RawUserInputEvent {
                display_id,
                x: 0.0,
                y: 0.0,
                event_type: RawInputEventType::TouchMove,
                pointer_id: Some(0),
            },
            is_pressed: false,
            scale: Scale::default(),
        }
    }

    fn with_scale(display_id: DisplayId, scale: Scale) -> Self {
        Self { scale, ..Self::new(display_id) }
    }
}

impl EvdevProcessor for PointerState {
    fn process_event(&mut self, event: &InputEvent) -> Option<UserInputEvent> {
        log::trace!("[PointerState] Received event: {:?}", event.destructure());
        match event.destructure() {
            EventSummary::Key(_, KeyCode::BTN_TOUCH, 1)
            | EventSummary::Key(_, KeyCode::BTN_LEFT, 1) => {
                log::trace!("[PointerState] Touch/Click Press detected. is_pressed: true, event_type: TouchStart");
                self.is_pressed = true;
                self.event_template.event_type = RawInputEventType::TouchStart;
                None
            }
            EventSummary::Key(_, KeyCode::BTN_TOUCH, 0)
            | EventSummary::Key(_, KeyCode::BTN_LEFT, 0) => {
                log::trace!(
                    "[PointerState] Touch/Click Release detected. was_pressed: {}",
                    self.is_pressed
                );
                if self.is_pressed {
                    self.is_pressed = false;
                    let mut event_to_send = self.event_template.clone();
                    event_to_send.event_type = RawInputEventType::TouchEnd;
                    log::trace!("[PointerState] Sending TouchEnd event: {:?}", event_to_send);
                    return Some(UserInputEvent::RawUserInputEvent(event_to_send));
                }
                None
            }
            EventSummary::AbsoluteAxis(_, AbsoluteAxisCode::ABS_X, value) => {
                log::trace!("[PointerState] AbsoluteAxis X: {}. Storing in template.", value);
                self.event_template.x = self.scale.x(value);
                None
            }
            EventSummary::AbsoluteAxis(_, AbsoluteAxisCode::ABS_Y, value) => {
                log::trace!("[PointerState] AbsoluteAxis Y: {}. Storing in template.", value);
                self.event_template.y = self.scale.y(value);
                None
            }
            EventSummary::Synchronization(_, SynchronizationCode::SYN_REPORT, _) => {
                log::trace!("[PointerState] Sync Report. is_pressed: {}", self.is_pressed);
                if self.is_pressed {
                    let event_to_send = self.event_template.clone();
                    log::trace!(
                        "[PointerState] Sending event: {:?}. Next event_type will be TouchMove.",
                        event_to_send
                    );
                    self.event_template.event_type = RawInputEventType::TouchMove;
                    return Some(UserInputEvent::RawUserInputEvent(event_to_send));
                }
                None
            }
            _ => None,
        }
    }
}

/// State handler for multi-touch (MT) events.
#[derive(Clone)]
struct MultiTouchState {
    display_id: DisplayId,
    slots: HashMap<i32, RawUserInputEvent>,
    current_slot: i32,
    // Cache the last known coordinates to handle taps without movement.
    last_x: f64,
    last_y: f64,
    scale: Scale,
}

impl MultiTouchState {
    fn new(display_id: DisplayId) -> Self {
        Self {
            display_id,
            slots: HashMap::new(),
            current_slot: 0,
            last_x: 0.0,
            last_y: 0.0,
            scale: Scale::default(),
        }
    }

    fn with_scale(display_id: DisplayId, scale: Scale) -> Self {
        Self { scale, ..Self::new(display_id) }
    }
}

impl EvdevProcessor for MultiTouchState {
    fn process_event(&mut self, event: &InputEvent) -> Option<UserInputEvent> {
        log::trace!("[MultiTouchState] Received event: {:?}", event.destructure());
        match event.destructure() {
            EventSummary::AbsoluteAxis(_, AbsoluteAxisCode::ABS_MT_SLOT, value) => {
                log::trace!("[MultiTouchState] MT Slot: {}. Storing in state.", value);
                self.current_slot = value;
                None
            }
            EventSummary::AbsoluteAxis(_, AbsoluteAxisCode::ABS_MT_TRACKING_ID, value) => {
                log::trace!(
                    "[MultiTouchState] MT Tracking ID: {}. Current slot: {}",
                    value,
                    self.current_slot
                );
                if value == -1 {
                    if let Some(mut touch) = self.slots.remove(&self.current_slot) {
                        touch.event_type = RawInputEventType::TouchEnd;
                        log::trace!(
                            "[MultiTouchState] Sending TouchEnd event for slot {}: {:?}",
                            self.current_slot,
                            touch
                        );
                        return Some(UserInputEvent::RawUserInputEvent(touch));
                    }
                } else {
                    // Use the last known coordinates for the new touch. Evdev will only deliver
                    // move events. When no move was detected, the last coordinate is still valid.
                    let new_touch = RawUserInputEvent {
                        display_id: self.display_id,
                        x: self.last_x,
                        y: self.last_y,
                        event_type: RawInputEventType::TouchStart,
                        pointer_id: Some(value as u64),
                    };
                    log::trace!(
                        "[MultiTouchState] New touch detected for slot {}: {:?}",
                        self.current_slot,
                        new_touch
                    );
                    self.slots.insert(self.current_slot, new_touch);
                }
                None
            }
            EventSummary::AbsoluteAxis(_, AbsoluteAxisCode::ABS_MT_POSITION_X, value) => {
                let x_f64 = self.scale.x(value);
                self.last_x = x_f64; // Cache the new X coordinate.
                if let Some(touch) = self.slots.get_mut(&self.current_slot) {
                    log::trace!(
                        "[MultiTouchState] MT Position X: {} for slot {}",
                        value,
                        self.current_slot
                    );
                    touch.x = x_f64;
                }
                None
            }
            EventSummary::AbsoluteAxis(_, AbsoluteAxisCode::ABS_MT_POSITION_Y, value) => {
                let y_f64 = self.scale.y(value);
                self.last_y = y_f64; // Cache the new Y coordinate.
                if let Some(touch) = self.slots.get_mut(&self.current_slot) {
                    log::trace!(
                        "[MultiTouchState] MT Position Y: {} for slot {}",
                        value,
                        self.current_slot
                    );
                    touch.y = y_f64;
                }
                None
            }
            EventSummary::Synchronization(_, SynchronizationCode::SYN_REPORT, _) => {
                if let Some(touch) = self.slots.get_mut(&self.current_slot) {
                    let event_to_send = touch.clone();
                    log::trace!(
                        "[MultiTouchState] Sync Report for slot {}. Sending event: {:?}",
                        self.current_slot,
                        event_to_send
                    );
                    if touch.event_type == RawInputEventType::TouchStart {
                        log::trace!("[MultiTouchState] Changing event type from TouchStart to TouchMove for slot {}", self.current_slot);
                        touch.event_type = RawInputEventType::TouchMove;
                    }
                    return Some(UserInputEvent::RawUserInputEvent(event_to_send));
                }
                None
            }
            _ => None,
        }
    }
}

/// The directory of the evdev nodes.
const INPUT_DIR: &str = "/dev/input";
/// How often the hotplug watcher looks at its stop flag while no node appears.
const WATCH_POLL: Duration = Duration::from_millis(200);
/// A new node may not be openable at once (ueventd sets its owner and mode after creating it).
const OPEN_RETRIES: u32 = 10;
const OPEN_RETRY_WAIT: Duration = Duration::from_millis(50);
/// fetch_events on a device that is gone.
const ENODEV: i32 = 19;

/// A service that handles evdev input events.
///
/// Without explicit device paths it also watches /dev/input (inotify): a keyboard, touch or
/// pointer device that appears later (a USB touch controller enumerated after the app started,
/// a device plugged in again) gets its own thread, and the thread of a device that is gone
/// ends.
pub struct EvdevService {
    stop: Arc<AtomicBool>,
    handles: Arc<Mutex<Vec<thread::JoinHandle<()>>>>,
}

impl EvdevService {
    /// Creates a new evdev service.
    ///
    /// # Arguments
    ///
    /// * `display_id` - The ID of the display to handle events for.
    /// * `callback` - A callback to call when an event is received.
    pub fn new<F>(
        display_id: DisplayId,
        devices_paths: Option<Vec<impl AsRef<Path>>>,
        callback: F,
    ) -> Result<Self, EvdevError>
    where
        F: Fn(UserInputEvent) + Send + Sync + 'static,
    {
        Self::start(display_id, devices_paths, None, callback)
    }

    /// Like [`EvdevService::new`], but maps absolute touch/pointer positions from device
    /// units to `display_size` pixels (width, height) using each device's axis ranges.
    pub fn new_scaled<F>(
        display_id: DisplayId,
        devices_paths: Option<Vec<impl AsRef<Path>>>,
        display_size: (u32, u32),
        callback: F,
    ) -> Result<Self, EvdevError>
    where
        F: Fn(UserInputEvent) + Send + Sync + 'static,
    {
        Self::start(display_id, devices_paths, Some(display_size), callback)
    }

    /// Explicit paths: those devices, as before. No paths: the devices in /dev/input now (none
    /// is not an error) and the ones that appear later.
    fn start<F>(
        display_id: DisplayId,
        devices_paths: Option<Vec<impl AsRef<Path>>>,
        display_size: Option<(u32, u32)>,
        callback: F,
    ) -> Result<Self, EvdevError>
    where
        F: Fn(UserInputEvent) + Send + Sync + 'static,
    {
        if devices_paths.is_some() {
            let devices = find_input_devices(devices_paths)?;
            return Self::with_devices_scaled(display_id, devices, display_size, callback);
        }
        Self::start_watching(
            display_id,
            display_size,
            callback,
            watch_for_new_devices,
            input_device_paths,
        )
    }

    /// The devices in /dev/input now and the ones that appear later. `watch` sets the watch
    /// up and `present` lists the nodes that are there now: parameters, so that a test can
    /// refuse the watch.
    fn start_watching<F>(
        display_id: DisplayId,
        display_size: Option<(u32, u32)>,
        callback: F,
        watch: impl FnOnce() -> Result<(inotify::Inotify, bool), EvdevError>,
        present: impl Fn() -> Result<Vec<PathBuf>, EvdevError>,
    ) -> Result<Self, EvdevError>
    where
        F: Fn(UserInputEvent) + Send + Sync + 'static,
    {
        log::info!("Starting evdev service for display {} (with hotplug)", display_id);
        let callback = Arc::new(callback);
        let service = Self { stop: Arc::new(AtomicBool::new(false)), handles: Arc::default() };
        let opened: Arc<Mutex<HashSet<PathBuf>>> = Arc::default();
        // The watch first, then the scan: a node created in between is seen by the watch, and
        // `opened` keeps it from being opened twice. Early in the boot /dev/input does not exist
        // yet (ueventd creates it with the first input device): then /dev is watched until it
        // appears.
        let (mut inotify, mut input_watched) = match watch() {
            Ok(watch) => watch,
            Err(e) => {
                // The system may refuse the watch: a policy can let the process read
                // /dev/input and not watch it. The devices that are there now still work; one
                // that appears later is not seen.
                log::warn!("Cannot watch {INPUT_DIR} for new devices ({e}); using the ones there now");
                for path in present()? {
                    open_and_spawn(&service, &opened, path, display_id, display_size, &callback);
                }
                return Ok(service);
            }
        };
        if input_watched {
            for path in present()? {
                open_and_spawn(&service, &opened, path, display_id, display_size, &callback);
            }
        }
        let watcher = {
            let service = Self { stop: service.stop.clone(), handles: service.handles.clone() };
            let opened = opened.clone();
            thread::spawn(move || {
                let mut buffer = [0u8; 4096];
                while !service.stop.load(std::sync::atomic::Ordering::Relaxed) {
                    match inotify.read_events(&mut buffer) {
                        Ok(events) => {
                            let names: Vec<_> = events.filter_map(|e| e.name.map(|n| n.to_owned())).collect();
                            if !input_watched && names.iter().any(|n| n == "input") {
                                // the directory is there: watch it, then take what it holds
                                match watch_input_dir(&mut inotify) {
                                    Ok(true) => {
                                        input_watched = true;
                                        for path in input_device_paths().unwrap_or_default() {
                                            open_and_spawn(&service, &opened, path, display_id, display_size, &callback);
                                        }
                                    }
                                    Ok(false) => {}
                                    Err(e) => log::error!("Watching {INPUT_DIR} failed: {e:?}"),
                                }
                            }
                            for name in names {
                                if input_watched && name.to_str().is_some_and(|n| n.starts_with("event")) {
                                    let path = Path::new(INPUT_DIR).join(name);
                                    open_and_spawn(&service, &opened, path, display_id, display_size, &callback);
                                }
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => thread::sleep(WATCH_POLL),
                        Err(e) => {
                            log::error!("Watching {INPUT_DIR} failed: {e:?}; no further hotplug");
                            break;
                        }
                    }
                }
            })
        };
        service.handles.lock().expect("evdev handles").push(watcher);
        Ok(service)
    }

    /// Creates a new evdev service with a list of devices.
    /// This is the core logic where the fixes are implemented.
    pub fn with_devices<F>(
        display_id: DisplayId,
        devices: Vec<Device>,
        callback: F,
    ) -> Result<Self, EvdevError>
    where
        F: Fn(UserInputEvent) + Send + Sync + 'static,
    {
        Self::with_devices_scaled(display_id, devices, None, callback)
    }

    /// [`EvdevService::with_devices`] with an optional display size for position scaling;
    /// `None` passes device units through unchanged.
    pub fn with_devices_scaled<F>(
        display_id: DisplayId,
        devices: Vec<Device>,
        display_size: Option<(u32, u32)>,
        callback: F,
    ) -> Result<Self, EvdevError>
    where
        F: Fn(UserInputEvent) + Send + Sync + 'static,
    {
        log::info!("Starting evdev service for display {}", display_id);
        let callback = Arc::new(callback);
        let stop = Arc::new(AtomicBool::new(false));
        let handles: Vec<_> = devices
            .into_iter()
            .map(|device| spawn_device(device, None, None, display_id, display_size, callback.clone(), stop.clone()))
            .collect();
        Ok(Self { stop, handles: Arc::new(Mutex::new(handles)) })
    }

    /// Stops the evdev service.
    pub fn stop(self) -> Vec<thread::JoinHandle<()>> {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        std::mem::take(&mut *self.handles.lock().expect("evdev handles"))
    }
}

/// Opens `path` (a few tries: the node may be fresh) and, for a keyboard, touch or pointer
/// device not open yet, starts its thread.
fn open_and_spawn<F>(
    service: &EvdevService,
    opened: &Arc<Mutex<HashSet<PathBuf>>>,
    path: PathBuf,
    display_id: DisplayId,
    display_size: Option<(u32, u32)>,
    callback: &Arc<F>,
) where
    F: Fn(UserInputEvent) + Send + Sync + 'static,
{
    if opened.lock().expect("evdev paths").contains(&path) {
        return;
    }
    let mut device = None;
    for _ in 0..OPEN_RETRIES {
        match Device::open(&path) {
            Ok(d) => {
                device = Some(d);
                break;
            }
            Err(_) => thread::sleep(OPEN_RETRY_WAIT),
        }
    }
    let Some(device) = device else {
        log::warn!("Cannot open {}", path.display());
        return;
    };
    if !(is_keyboard(&device) || is_touch(&device) || is_multitouch(&device)) {
        return;
    }
    if !opened.lock().expect("evdev paths").insert(path.clone()) {
        return;
    }
    log::info!("Input device {} ({:?})", path.display(), device.name());
    let handle = spawn_device(
        device,
        Some(path),
        Some(opened.clone()),
        display_id,
        display_size,
        callback.clone(),
        service.stop.clone(),
    );
    service.handles.lock().expect("evdev handles").push(handle);
}

/// The thread of one device: its own state processor, events to the callback until the service
/// stops or the device is gone (its path then leaves `opened`, so it opens again when back).
fn spawn_device<F>(
    mut device: Device,
    path: Option<PathBuf>,
    opened: Option<Arc<Mutex<HashSet<PathBuf>>>>,
    display_id: DisplayId,
    display_size: Option<(u32, u32)>,
    callback: Arc<F>,
    stop: Arc<AtomicBool>,
) -> thread::JoinHandle<()>
where
    F: Fn(UserInputEvent) + Send + Sync + 'static,
{
    thread::spawn(move || {
        // Each thread gets its OWN state processor. No shared mutex.
        let mut processor: Box<dyn EvdevProcessor + Send> = if is_multitouch(&device) {
            log::info!("Spawning thread for multi-touch device: {:?}", device);
            let scale = Scale::for_device(
                &device,
                AbsoluteAxisCode::ABS_MT_POSITION_X,
                AbsoluteAxisCode::ABS_MT_POSITION_Y,
                display_size,
            );
            Box::new(MultiTouchState::with_scale(display_id, scale))
        } else if is_keyboard(&device) {
            log::info!("Spawning thread for keyboard device: {:?}", device);
            Box::new(KeyboardState)
        } else {
            log::info!("Spawning thread for pointer device: {:?}", device);
            let scale = Scale::for_device(&device, AbsoluteAxisCode::ABS_X, AbsoluteAxisCode::ABS_Y, display_size);
            Box::new(PointerState::with_scale(display_id, scale))
        };

        while !stop.load(std::sync::atomic::Ordering::Relaxed) {
            // Fetching events is a blocking call, so this loop is efficient.
            let fetched = match device.fetch_events() {
                Ok(events) => {
                    for event in events {
                        if let Some(user_input_event) = processor.process_event(&event) {
                            callback(user_input_event);
                        }
                    }
                    Ok(())
                }
                Err(err) => Err(err),
            };
            match fetched {
                Ok(()) => {}
                Err(err) if err.raw_os_error() == Some(ENODEV) => {
                    log::info!("Input device gone: {:?}", path);
                    break;
                }
                Err(err) => {
                    log::error!("Failed to fetch events from device {:?}: {:?}", device, err);
                }
            }
        }
        if let (Some(path), Some(opened)) = (path, opened) {
            opened.lock().expect("evdev paths").remove(&path);
        }
    })
}

/// Sets up the watch for new input nodes: on /dev/input, or on /dev while /dev/input does not
/// exist yet. The flag says whether /dev/input is watched.
fn watch_for_new_devices() -> Result<(inotify::Inotify, bool), EvdevError> {
    let mut inotify = inotify::Inotify::init()?;
    let input_watched = watch_input_dir(&mut inotify)?;
    if !input_watched {
        log::info!("{INPUT_DIR} does not exist yet; waiting for it");
        inotify.watches().add("/dev", inotify::WatchMask::CREATE)?;
    }
    Ok((inotify, input_watched))
}

/// Watches /dev/input for new nodes; false when it does not exist yet.
fn watch_input_dir(inotify: &mut inotify::Inotify) -> Result<bool, EvdevError> {
    match inotify.watches().add(INPUT_DIR, inotify::WatchMask::CREATE | inotify::WatchMask::ATTRIB) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

/// The evdev nodes in /dev/input.
fn input_device_paths() -> Result<Vec<PathBuf>, EvdevError> {
    let mut paths = Vec::new();
    for entry in fs::read_dir(INPUT_DIR)? {
        let path = entry?.path();
        if path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("event")) {
            paths.push(path);
        }
    }
    Ok(paths)
}

/// Finds all input devices in the system.
pub fn find_input_devices(
    devices_paths: Option<Vec<impl AsRef<Path>>>,
) -> Result<Vec<Device>, EvdevError> {
    let mut devices = Vec::new();
    if let Some(devices_paths) = devices_paths {
        for device_path in devices_paths {
            if let Ok(device) = Device::open(&device_path) {
                devices.push(device);
            }
        }
    } else {
        for entry in fs::read_dir("/dev/input")? {
            let entry = entry?;
            let path = entry.path();
            if path.to_str().unwrap_or("").starts_with("/dev/input/event") {
                if let Ok(device) = Device::open(&path) {
                    if is_keyboard(&device) || is_touch(&device) || is_multitouch(&device) {
                        devices.push(device);
                    }
                }
            }
        }
    }
    if devices.is_empty() {
        Err(EvdevError::NoInputDevices)
    } else {
        Ok(devices)
    }
}

/// Returns true if the device is a keyboard.
fn is_keyboard(device: &Device) -> bool {
    device.supported_keys().is_some_and(|keys| {
        // A slightly more robust check for a keyboard
        keys.contains(KeyCode::KEY_ENTER) && keys.contains(KeyCode::KEY_A)
    })
}

/// Returns true if the device is a single-touch device or mouse.
fn is_touch(device: &Device) -> bool {
    device
        .supported_keys()
        .is_some_and(|keys| keys.contains(KeyCode::BTN_TOUCH) || keys.contains(KeyCode::BTN_LEFT))
}

/// Returns true if the device is a multi-touch device.
fn is_multitouch(device: &Device) -> bool {
    device.supported_absolute_axes().is_some_and(|axes| {
        axes.contains(AbsoluteAxisCode::ABS_MT_SLOT)
            && axes.contains(AbsoluteAxisCode::ABS_MT_TRACKING_ID)
    })
}

fn evdev_to_har_keycode(evdev_keycode: KeyCode) -> Option<key_code::KeyCode> {
    match evdev_keycode {
        KeyCode::KEY_1 => Some(key_code::KeyCode::Key1),
        KeyCode::KEY_2 => Some(key_code::KeyCode::Key2),
        KeyCode::KEY_3 => Some(key_code::KeyCode::Key3),
        KeyCode::KEY_4 => Some(key_code::KeyCode::Key4),
        KeyCode::KEY_5 => Some(key_code::KeyCode::Key5),
        KeyCode::KEY_6 => Some(key_code::KeyCode::Key6),
        KeyCode::KEY_7 => Some(key_code::KeyCode::Key7),
        KeyCode::KEY_8 => Some(key_code::KeyCode::Key8),
        KeyCode::KEY_9 => Some(key_code::KeyCode::Key9),
        KeyCode::KEY_0 => Some(key_code::KeyCode::Key0),
        KeyCode::KEY_A => Some(key_code::KeyCode::A),
        KeyCode::KEY_B => Some(key_code::KeyCode::B),
        KeyCode::KEY_C => Some(key_code::KeyCode::C),
        KeyCode::KEY_D => Some(key_code::KeyCode::D),
        KeyCode::KEY_E => Some(key_code::KeyCode::E),
        KeyCode::KEY_F => Some(key_code::KeyCode::F),
        KeyCode::KEY_G => Some(key_code::KeyCode::G),
        KeyCode::KEY_H => Some(key_code::KeyCode::H),
        KeyCode::KEY_I => Some(key_code::KeyCode::I),
        KeyCode::KEY_J => Some(key_code::KeyCode::J),
        KeyCode::KEY_K => Some(key_code::KeyCode::K),
        KeyCode::KEY_L => Some(key_code::KeyCode::L),
        KeyCode::KEY_M => Some(key_code::KeyCode::M),
        KeyCode::KEY_N => Some(key_code::KeyCode::N),
        KeyCode::KEY_O => Some(key_code::KeyCode::O),
        KeyCode::KEY_P => Some(key_code::KeyCode::P),
        KeyCode::KEY_Q => Some(key_code::KeyCode::Q),
        KeyCode::KEY_R => Some(key_code::KeyCode::R),
        KeyCode::KEY_S => Some(key_code::KeyCode::S),
        KeyCode::KEY_T => Some(key_code::KeyCode::T),
        KeyCode::KEY_U => Some(key_code::KeyCode::U),
        KeyCode::KEY_V => Some(key_code::KeyCode::V),
        KeyCode::KEY_W => Some(key_code::KeyCode::W),
        KeyCode::KEY_X => Some(key_code::KeyCode::X),
        KeyCode::KEY_Y => Some(key_code::KeyCode::Y),
        KeyCode::KEY_Z => Some(key_code::KeyCode::Z),
        KeyCode::KEY_ESC => Some(key_code::KeyCode::Escape),
        KeyCode::KEY_F1 => Some(key_code::KeyCode::F1),
        KeyCode::KEY_F2 => Some(key_code::KeyCode::F2),
        KeyCode::KEY_F3 => Some(key_code::KeyCode::F3),
        KeyCode::KEY_F4 => Some(key_code::KeyCode::F4),
        KeyCode::KEY_F5 => Some(key_code::KeyCode::F5),
        KeyCode::KEY_F6 => Some(key_code::KeyCode::F6),
        KeyCode::KEY_F7 => Some(key_code::KeyCode::F7),
        KeyCode::KEY_F8 => Some(key_code::KeyCode::F8),
        KeyCode::KEY_F9 => Some(key_code::KeyCode::F9),
        KeyCode::KEY_F10 => Some(key_code::KeyCode::F10),
        KeyCode::KEY_F11 => Some(key_code::KeyCode::F11),
        KeyCode::KEY_F12 => Some(key_code::KeyCode::F12),
        KeyCode::KEY_INSERT => Some(key_code::KeyCode::Insert),
        KeyCode::KEY_HOME => Some(key_code::KeyCode::Home),
        KeyCode::KEY_DELETE => Some(key_code::KeyCode::Delete),
        KeyCode::KEY_END => Some(key_code::KeyCode::End),
        KeyCode::KEY_PAGEDOWN => Some(key_code::KeyCode::PageDown),
        KeyCode::KEY_PAGEUP => Some(key_code::KeyCode::PageUp),
        KeyCode::KEY_LEFT => Some(key_code::KeyCode::Left),
        KeyCode::KEY_UP => Some(key_code::KeyCode::Up),
        KeyCode::KEY_RIGHT => Some(key_code::KeyCode::Right),
        KeyCode::KEY_DOWN => Some(key_code::KeyCode::Down),
        KeyCode::KEY_BACKSPACE => Some(key_code::KeyCode::Backspace),
        KeyCode::KEY_ENTER => Some(key_code::KeyCode::Enter),
        KeyCode::KEY_SPACE => Some(key_code::KeyCode::Space),
        KeyCode::KEY_KP0 => Some(key_code::KeyCode::Numpad0),
        KeyCode::KEY_KP1 => Some(key_code::KeyCode::Numpad1),
        KeyCode::KEY_KP2 => Some(key_code::KeyCode::Numpad2),
        KeyCode::KEY_KP3 => Some(key_code::KeyCode::Numpad3),
        KeyCode::KEY_KP4 => Some(key_code::KeyCode::Numpad4),
        KeyCode::KEY_KP5 => Some(key_code::KeyCode::Numpad5),
        KeyCode::KEY_KP6 => Some(key_code::KeyCode::Numpad6),
        KeyCode::KEY_KP7 => Some(key_code::KeyCode::Numpad7),
        KeyCode::KEY_KP8 => Some(key_code::KeyCode::Numpad8),
        KeyCode::KEY_KP9 => Some(key_code::KeyCode::Numpad9),
        KeyCode::KEY_KPPLUS => Some(key_code::KeyCode::NumpadAdd),
        KeyCode::KEY_KPSLASH => Some(key_code::KeyCode::NumpadDivide),
        KeyCode::KEY_KPDOT => Some(key_code::KeyCode::NumpadDecimal),
        KeyCode::KEY_KPENTER => Some(key_code::KeyCode::NumpadEnter),
        KeyCode::KEY_KPASTERISK => Some(key_code::KeyCode::NumpadMultiply),
        KeyCode::KEY_KPMINUS => Some(key_code::KeyCode::NumpadSubtract),
        KeyCode::KEY_LEFTALT => Some(key_code::KeyCode::LeftAlt),
        KeyCode::KEY_LEFTCTRL => Some(key_code::KeyCode::LeftControl),
        KeyCode::KEY_LEFTSHIFT => Some(key_code::KeyCode::LeftShift),
        KeyCode::KEY_LEFTMETA => Some(key_code::KeyCode::LeftSuper),
        KeyCode::KEY_RIGHTALT => Some(key_code::KeyCode::RightAlt),
        KeyCode::KEY_RIGHTCTRL => Some(key_code::KeyCode::RightControl),
        KeyCode::KEY_RIGHTSHIFT => Some(key_code::KeyCode::RightShift),
        KeyCode::KEY_RIGHTMETA => Some(key_code::KeyCode::RightSuper),
        KeyCode::KEY_TAB => Some(key_code::KeyCode::Tab),
        KeyCode::KEY_PAUSE => Some(key_code::KeyCode::Pause),
        KeyCode::KEY_CAPSLOCK => Some(key_code::KeyCode::CapsLock),
        KeyCode::KEY_SCROLLLOCK => Some(key_code::KeyCode::ScrollLock),
        KeyCode::KEY_NUMLOCK => Some(key_code::KeyCode::NumLock),
        KeyCode::KEY_SYSRQ => Some(key_code::KeyCode::PrintScreen),
        KeyCode::KEY_COMPOSE => Some(key_code::KeyCode::Menu),
        _ => Some(key_code::KeyCode::Other(evdev_keycode.0 as u32)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use evdev::{EventType, InputEvent, KeyCode, SynchronizationCode};

    fn create_key_event(key_code: KeyCode, value: i32) -> InputEvent {
        InputEvent::new(EventType::KEY.0, key_code.0, value)
    }

    fn create_abs_event(axis_code: AbsoluteAxisCode, value: i32) -> InputEvent {
        InputEvent::new(EventType::ABSOLUTE.0, axis_code.0, value)
    }

    fn create_syn_report() -> InputEvent {
        InputEvent::new(EventType::SYNCHRONIZATION.0, SynchronizationCode::SYN_REPORT.0, 0)
    }

    #[test]
    fn test_keyboard_press() {
        let mut processor = KeyboardState;
        let event = create_key_event(KeyCode::KEY_A, 1);
        let result = processor.process_event(&event);
        assert!(matches!(
            result,
            Some(UserInputEvent::KeyEvent(KeyEvent { code: _, action: KeyAction::Press }))
        ));
    }

    #[test]
    fn test_keyboard_release() {
        let mut processor = KeyboardState;
        let event = create_key_event(KeyCode::KEY_A, 0);
        let result = processor.process_event(&event);
        assert!(matches!(
            result,
            Some(UserInputEvent::KeyEvent(KeyEvent { code: _, action: KeyAction::Release }))
        ));
    }

    #[test]
    fn test_keyboard_repeat_ignored() {
        let mut processor = KeyboardState;
        let event = create_key_event(KeyCode::KEY_A, 2);
        let result = processor.process_event(&event);
        assert!(result.is_none());
    }

    #[test]
    fn test_pointer_simple_click() {
        let mut processor = PointerState::new(DisplayId::new(1));

        // Press
        let press_event = create_key_event(KeyCode::BTN_TOUCH, 1);
        assert!(processor.process_event(&press_event).is_none());
        assert!(processor.is_pressed);
        assert_eq!(processor.event_template.event_type, RawInputEventType::TouchStart);

        // Sync (generates TouchStart event)
        let sync_event = create_syn_report();
        let result = processor.process_event(&sync_event);
        assert!(matches!(
            result,
            Some(UserInputEvent::RawUserInputEvent(RawUserInputEvent {
                event_type: RawInputEventType::TouchStart,
                ..
            }))
        ));
        // State should now be TouchMove for subsequent events
        assert_eq!(processor.event_template.event_type, RawInputEventType::TouchMove);

        // Release
        let release_event = create_key_event(KeyCode::BTN_TOUCH, 0);
        let result = processor.process_event(&release_event);
        assert!(!processor.is_pressed);
        assert!(matches!(
            result,
            Some(UserInputEvent::RawUserInputEvent(RawUserInputEvent {
                event_type: RawInputEventType::TouchEnd,
                ..
            }))
        ));
    }

    #[test]
    fn test_pointer_move() {
        let mut processor = PointerState::new(DisplayId::new(1));

        // Press
        processor.process_event(&create_key_event(KeyCode::BTN_TOUCH, 1));
        // Sync (start)
        let start_result = processor.process_event(&create_syn_report());
        if let Some(UserInputEvent::RawUserInputEvent(event)) = start_result {
            assert_eq!(event.event_type, RawInputEventType::TouchStart);
        } else {
            panic!("Expected TouchStart event");
        }

        // Move
        let move_x_event = create_abs_event(AbsoluteAxisCode::ABS_X, 100);
        assert!(processor.process_event(&move_x_event).is_none());
        assert_eq!(processor.event_template.x, 100.0);

        let move_y_event = create_abs_event(AbsoluteAxisCode::ABS_Y, 200);
        assert!(processor.process_event(&move_y_event).is_none());
        assert_eq!(processor.event_template.y, 200.0);

        // Sync (move)
        let move_result = processor.process_event(&create_syn_report());
        match move_result {
            Some(UserInputEvent::RawUserInputEvent(e)) => {
                assert_eq!(e.event_type, RawInputEventType::TouchMove);
                assert_eq!(e.x, 100.0);
                assert_eq!(e.y, 200.0);
            }
            _ => panic!("Expected RawUserInputEvent"),
        }
    }

    #[test]
    fn test_pointer_release_without_press_is_ignored() {
        let mut processor = PointerState::new(DisplayId::new(1));
        let release_event = create_key_event(KeyCode::BTN_TOUCH, 0);
        assert!(processor.process_event(&release_event).is_none());
    }

    #[test]
    fn test_multitouch_single_tap() {
        let mut processor = MultiTouchState::new(DisplayId::new(1));

        // Finger down
        processor.process_event(&create_abs_event(AbsoluteAxisCode::ABS_MT_SLOT, 0));
        processor.process_event(&create_abs_event(AbsoluteAxisCode::ABS_MT_TRACKING_ID, 123));
        processor.process_event(&create_abs_event(AbsoluteAxisCode::ABS_MT_POSITION_X, 100));
        processor.process_event(&create_abs_event(AbsoluteAxisCode::ABS_MT_POSITION_Y, 200));

        // Sync (start)
        let result = processor.process_event(&create_syn_report());
        match result {
            Some(UserInputEvent::RawUserInputEvent(event)) => {
                assert_eq!(event.event_type, RawInputEventType::TouchStart);
                assert_eq!(event.x, 100.0);
                assert_eq!(event.y, 200.0);
                assert_eq!(event.pointer_id, Some(123));
            }
            _ => panic!("Expected TouchStart event"),
        }

        // Finger up
        let end_event =
            processor.process_event(&create_abs_event(AbsoluteAxisCode::ABS_MT_TRACKING_ID, -1));
        match end_event {
            Some(UserInputEvent::RawUserInputEvent(event)) => {
                assert_eq!(event.event_type, RawInputEventType::TouchEnd);
                assert_eq!(event.pointer_id, Some(123));
            }
            _ => panic!("Expected TouchEnd event"),
        }

        // Subsequent sync should do nothing for this slot
        assert!(processor.process_event(&create_syn_report()).is_none());
    }

    #[test]
    fn test_multitouch_scaled_to_display() {
        // A panel reporting 0..32767 on both axes, shown on a 1920x1080 display.
        let map = |size| AxisMap { min: 0.0, range: 32767.0, size };
        let scale = Scale { x: Some(map(1920.0)), y: Some(map(1080.0)) };
        let mut processor = MultiTouchState::with_scale(DisplayId::new(1), scale);

        processor.process_event(&create_abs_event(AbsoluteAxisCode::ABS_MT_SLOT, 0));
        processor.process_event(&create_abs_event(AbsoluteAxisCode::ABS_MT_TRACKING_ID, 7));
        processor.process_event(&create_abs_event(AbsoluteAxisCode::ABS_MT_POSITION_X, 32767));
        processor.process_event(&create_abs_event(AbsoluteAxisCode::ABS_MT_POSITION_Y, 16384));

        match processor.process_event(&create_syn_report()) {
            Some(UserInputEvent::RawUserInputEvent(event)) => {
                assert_eq!(event.event_type, RawInputEventType::TouchStart);
                assert_eq!(event.x, 1920.0);
                assert!((event.y - 540.0).abs() < 0.1);
            }
            _ => panic!("Expected TouchStart event"),
        }
    }

    #[test]
    fn test_multitouch_tap_without_move_uses_last_coords() {
        let mut processor = MultiTouchState::new(DisplayId::new(1));

        // First tap
        processor.process_event(&create_abs_event(AbsoluteAxisCode::ABS_MT_SLOT, 0));
        processor.process_event(&create_abs_event(AbsoluteAxisCode::ABS_MT_TRACKING_ID, 10));
        processor.process_event(&create_abs_event(AbsoluteAxisCode::ABS_MT_POSITION_X, 300));
        processor.process_event(&create_abs_event(AbsoluteAxisCode::ABS_MT_POSITION_Y, 400));
        let result1 = processor.process_event(&create_syn_report()); // TouchStart
        assert!(result1.is_some());
        let result2 =
            processor.process_event(&create_abs_event(AbsoluteAxisCode::ABS_MT_TRACKING_ID, -1)); // TouchEnd
        assert!(result2.is_some());

        // Second tap (no move events)
        processor.process_event(&create_abs_event(AbsoluteAxisCode::ABS_MT_SLOT, 0));
        processor.process_event(&create_abs_event(AbsoluteAxisCode::ABS_MT_TRACKING_ID, 11));
        let result3 = processor.process_event(&create_syn_report()); // TouchStart

        if let Some(UserInputEvent::RawUserInputEvent(event)) = result3 {
            assert_eq!(event.event_type, RawInputEventType::TouchStart);
            assert_eq!(event.x, 300.0, "Second tap should use last X coordinate");
            assert_eq!(event.y, 400.0, "Second tap should use last Y coordinate");
            assert_eq!(event.pointer_id, Some(11));
        } else {
            panic!("Expected TouchStart event for second tap");
        }
    }

    #[test]
    fn test_multitouch_two_fingers() {
        let mut processor = MultiTouchState::new(DisplayId::new(1));

        // Finger 1 down
        processor.process_event(&create_abs_event(AbsoluteAxisCode::ABS_MT_SLOT, 0));
        processor.process_event(&create_abs_event(AbsoluteAxisCode::ABS_MT_TRACKING_ID, 20));
        processor.process_event(&create_abs_event(AbsoluteAxisCode::ABS_MT_POSITION_X, 10));
        processor.process_event(&create_abs_event(AbsoluteAxisCode::ABS_MT_POSITION_Y, 20));
        let r1 = processor.process_event(&create_syn_report());
        match r1 {
            Some(UserInputEvent::RawUserInputEvent(e)) => {
                assert_eq!(e.pointer_id, Some(20));
                assert_eq!(e.event_type, RawInputEventType::TouchStart);
            }
            _ => panic!("Expected RawUserInputEvent"),
        }

        // Finger 2 down
        processor.process_event(&create_abs_event(AbsoluteAxisCode::ABS_MT_SLOT, 1));
        processor.process_event(&create_abs_event(AbsoluteAxisCode::ABS_MT_TRACKING_ID, 21));
        processor.process_event(&create_abs_event(AbsoluteAxisCode::ABS_MT_POSITION_X, 80));
        processor.process_event(&create_abs_event(AbsoluteAxisCode::ABS_MT_POSITION_Y, 90));
        let r2 = processor.process_event(&create_syn_report());
        match r2 {
            Some(UserInputEvent::RawUserInputEvent(e)) => {
                assert_eq!(e.pointer_id, Some(21));
                assert_eq!(e.x, 80.0);
                assert_eq!(e.event_type, RawInputEventType::TouchStart);
            }
            _ => panic!("Expected RawUserInputEvent"),
        }

        // Move finger 1
        processor.process_event(&create_abs_event(AbsoluteAxisCode::ABS_MT_SLOT, 0));
        processor.process_event(&create_abs_event(AbsoluteAxisCode::ABS_MT_POSITION_X, 15));
        let r3 = processor.process_event(&create_syn_report());
        match r3 {
            Some(UserInputEvent::RawUserInputEvent(e)) => {
                assert_eq!(e.pointer_id, Some(20));
                assert_eq!(e.x, 15.0);
                assert_eq!(e.event_type, RawInputEventType::TouchMove);
            }
            _ => panic!("Expected RawUserInputEvent"),
        }

        // Finger 2 up
        processor.process_event(&create_abs_event(AbsoluteAxisCode::ABS_MT_SLOT, 1));
        let r4 =
            processor.process_event(&create_abs_event(AbsoluteAxisCode::ABS_MT_TRACKING_ID, -1));
        match r4 {
            Some(UserInputEvent::RawUserInputEvent(e)) => {
                assert_eq!(e.pointer_id, Some(21));
                assert_eq!(e.event_type, RawInputEventType::TouchEnd);
            }
            _ => panic!("Expected RawUserInputEvent"),
        }

        // Finger 1 up
        processor.process_event(&create_abs_event(AbsoluteAxisCode::ABS_MT_SLOT, 0));
        let r5 =
            processor.process_event(&create_abs_event(AbsoluteAxisCode::ABS_MT_TRACKING_ID, -1));
        match r5 {
            Some(UserInputEvent::RawUserInputEvent(e)) => {
                assert_eq!(e.pointer_id, Some(20));
                assert_eq!(e.event_type, RawInputEventType::TouchEnd);
            }
            _ => panic!("Expected RawUserInputEvent"),
        }
    }

    #[test]
    fn test_a_refused_watch_leaves_the_devices_that_are_there() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        // What a policy does that lets the process read /dev/input and not watch it.
        let refused = || {
            Err(EvdevError::ReadDir(std::io::Error::from(std::io::ErrorKind::PermissionDenied)))
        };
        let scans = Arc::new(AtomicUsize::new(0));
        let counted = scans.clone();
        let present = move || {
            counted.fetch_add(1, Ordering::SeqCst);
            Ok(Vec::new())
        };

        let service =
            EvdevService::start_watching(DisplayId::new(1), None, |_event| {}, refused, present);

        assert!(service.is_ok(), "a watch the system refuses must not leave the display without input");
        assert_eq!(scans.load(Ordering::SeqCst), 1, "the devices there at the start are looked for");
        for handle in service.unwrap().stop() {
            let _ = handle.join();
        }
    }
}
