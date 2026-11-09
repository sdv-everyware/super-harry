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

use har_platform_api::camera::*;
use har_platform_api::error::Error;
use har_platform_api::looper::{create_resource_manager_client, LooperMessage};
use har_types::resources::ResourceToken;

use har_platform_tests::har_platform_impl::camera::CameraManager;

use env_logger;
use googletest::prelude::{assert_that, expect_that, is_true};
use once_cell::sync::Lazy;

use std::sync::{atomic::AtomicUsize, atomic::Ordering, mpsc, Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

struct CameraStreamListener {
    pub on_new_frame_arrived:
        Option<Arc<Mutex<dyn FnMut(ResourceToken, usize, usize, usize) + Send + Sync>>>,
    pub on_new_stream_event: Option<Arc<Mutex<dyn FnMut(CameraStreamEventDesc) + Send + Sync>>>,
    pub buffer: Arc<Mutex<Vec<u8>>>,
    pub device_handle: Arc<Mutex<dyn ICameraDevice + Send>>,
}

impl CameraStreamListener {
    pub fn get_buffer(&mut self) -> Arc<Mutex<Vec<u8>>> {
        // Return a copy of Arc pointer to a buffer.
        self.buffer.clone()
    }
}

impl ICameraStreamListener for CameraStreamListener {
    fn on_event(&mut self, event: CameraStreamEvent) -> Result<(), Error> {
        let frame_callback_wrapper = self.on_new_frame_arrived.clone();
        let event_callback_wrapper = self.on_new_stream_event.clone();
        match event {
            CameraStreamEvent::NewFrameBuffer(desc) => match frame_callback_wrapper {
                Some(cb_handle) => match cb_handle.lock() {
                    Ok(mut callback) => {
                        callback(desc.resource_token, desc.width, desc.height, desc.stride);

                        match self.device_handle.lock() {
                            Ok(mut handle) => {
                                handle.done_with_frame(desc.clone());
                                Ok(())
                            }
                            Err(e) => {
                                return Err(Error::Msg(format!(
                                    "Failed to lock a device handle, {:?}.",
                                    e
                                )));
                            }
                        }
                    }
                    Err(e) => {
                        return Err(Error::Msg(format!(
                            "Failed to lock a callback object, {:?}.",
                            e
                        )));
                    }
                },
                None => {
                    /* Nothing to do with an empty event. */
                    Ok(())
                }
            },
            CameraStreamEvent::StreamStarted(_) => Ok(()),
            CameraStreamEvent::StreamStopped(desc) => match event_callback_wrapper {
                Some(cb_handle) => match cb_handle.lock() {
                    Ok(mut callback) => {
                        callback(desc);
                        Ok(())
                    }
                    Err(e) => {
                        return Err(Error::Msg(format!(
                            "Failed to obtain an event callback method, {:?}",
                            e
                        )));
                    }
                },
                None => Ok(()),
            },
            CameraStreamEvent::StreamHang(_) => Ok(()),
        }
    }
}

fn init_logger() {
    let _ = env_logger::builder().is_test(true).try_init();
}

static FRAME_COUNT: AtomicUsize = AtomicUsize::new(0);
fn frame_counter_callback(_token: ResourceToken, _width: usize, height: usize, stride: usize) {
    FRAME_COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
}

static STREAM_STOPPED_COND: Lazy<Arc<(Mutex<bool>, Condvar)>> =
    Lazy::new(|| Arc::new((Mutex::new(false), Condvar::new())));
fn event_callback(_desc: CameraStreamEventDesc) {
    init_logger();

    log::debug!("Received a notification - stream has been stopped.");
    let (lock, cvar) = &**Lazy::force(&STREAM_STOPPED_COND);
    match lock.lock() {
        Ok(mut stopped) => {
            *stopped = true;
            cvar.notify_all();
        }
        Err(e) => {
            log::error!("Failed to access a boolean flag to manage a video stream, {:?}", e)
        }
    };
}

#[googletest::test]
fn open_and_close_cameras() {
    init_logger();

    let (tx, _rx) = mpsc::channel::<LooperMessage>();
    let resource_manager_client = create_resource_manager_client(tx);
    let mgr = CameraManager::new(resource_manager_client.clone());
    assert_that!(mgr.is_ok(), is_true());

    // Below line is expected to be successful always.
    let mut mgr = mgr.unwrap();

    let cameras = mgr.get_camera_list();
    if cameras.is_empty() {
        log::info!("Skip current test because no camera is enumerated.");
        return;
    }

    let mut mgr = match CameraManager::new(resource_manager_client) {
        Ok(handle) => handle,
        Err(e) => {
            assert!(false, "Failed to instantiate CameraManager object, {:?}.", e);
            return;
        }
    };

    let resource_token = ResourceToken::new(0, 0);
    for desc in cameras.iter() {
        let result = mgr.open(&desc.id, resource_token);
        expect_that!(result.is_ok(), is_true());
        if let Ok(_) = result {
            expect_that!(mgr.close(&desc.id).is_ok(), is_true());
        }
    }
}

#[googletest::test]
fn forward_frame_buffers() {
    init_logger();

    let (tx, _rx) = mpsc::channel::<LooperMessage>();
    let resource_manager_client = create_resource_manager_client(tx);
    let mgr = CameraManager::new(resource_manager_client.clone());
    assert_that!(mgr.is_ok(), is_true());

    // Below line is expected to be successful always.
    let mut mgr = mgr.unwrap();

    let cameras = mgr.get_camera_list();
    if cameras.is_empty() {
        log::info!("Skip current test because no camera is enumerated.");
        return;
    }

    let config = CameraStreamConfiguration {
        width: 640,
        height: 360,
        frame_rate: FrameRate::new(30, 1),
        format: CameraColorFormat::RGBA32,
    };

    let resource_token = ResourceToken::new(0, 0);
    for desc in cameras.iter() {
        let device = mgr.open(&desc.id, resource_token);
        expect_that!(device.is_ok(), is_true());
        if device.is_err() {
            log::error!("Failed to open a camera {}.", desc.id);
            continue;
        }
        let device = device.unwrap();

        let listener = Arc::new(Mutex::new(CameraStreamListener {
            on_new_frame_arrived: Some(Arc::new(Mutex::new(frame_counter_callback))),
            on_new_stream_event: Some(Arc::new(Mutex::new(event_callback))),
            buffer: Arc::new(Mutex::new(Vec::new())),
            device_handle: device.clone(),
        }));

        let result = match device.lock() {
            Ok(mut handle) => handle.start(&config, listener),
            Err(e) => Err(Error::Msg(format!("{:?}", e))),
        };
        expect_that!(result.is_ok(), is_true());
        if result.is_err() {
            log::error!("Failed to start a stream; skipping current device.");
            continue;
        }

        // Let a stream be running for a while.
        while FRAME_COUNT.load(Ordering::SeqCst) < 5 {
            thread::sleep(Duration::from_millis(500));
        }

        match device.lock() {
            Ok(mut handle) => {
                // Request stopping a stream.
                handle.stop();

                // Wait for a notification.
                let (lock, cvar) = &**Lazy::force(&STREAM_STOPPED_COND);
                let mut stopped = lock.lock().unwrap();
                while !*stopped {
                    stopped = cvar.wait(stopped).unwrap();
                }
            }
            Err(e) => {
                assert!(false, "Failed to obtain a device handle to stop a stream, {:?}.", e)
            }
        }

        // Reset a frame counter for another iteration.
        FRAME_COUNT.store(0 as usize, Ordering::SeqCst);
        thread::sleep(Duration::from_millis(100));
    }

    // Reset a condition.
    let (lock, _cvar) = &**Lazy::force(&STREAM_STOPPED_COND);
    match lock.lock() {
        Ok(mut stopped) => {
            *stopped = false;
        }
        Err(e) => assert!(false, "Failed to reset a condition variable, {:?}.", e),
    }
}
