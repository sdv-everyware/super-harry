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

// Allow unused imports for non-headless linux builds.
// This is in lieu of adding a `cfg` tag in front of EVERY line.
#![cfg_attr(all(target_os = "linux", not(feature = "headless")), allow(unused_imports))]

use std::sync::mpsc::channel;
use std::thread;
use std::time;

use har_platform_api::error::Error;
use har_platform_api::graphics::Renderer;
use har_platform_api::looper::HandleEventStatus;
use har_platform_api::looper::Looper;
use har_platform_api::looper::RendererHelper;
use har_platform_api::looper::UiEventListener;
use har_platform_api::test_support::PlatformTestSupport;
use har_platform_api::user_input::UserInputEvent;

use har_platform_tests::har_platform_impl::test_support::TestSupport;
use har_platform_tests::helpers::instantiate_looper;

/// # Test: set_ui_event_listener_test
///
/// # Desc: Set a user input listener on a looper without error.
///
#[cfg(any(not(target_os = "linux"), feature = "headless"))]
#[test]
fn set_ui_event_listener_test() {
    struct RendererHelperImpl {}
    impl RendererHelper for RendererHelperImpl {
        fn initialize_renderer(&self, _renderer: &mut dyn Renderer) -> Result<(), Error> {
            Ok(())
        }
    }

    // Instantiate looper on primary (0th) display
    let display_config = &TestSupport::config().unwrap().displays[0];
    let looper = instantiate_looper(
        RendererHelperImpl {},
        &display_config.display_id,
        display_config.width,
        display_config.height,
    );
    assert!(looper.is_ok());
    let mut looper = looper.unwrap();

    struct UiEventListenerImpl {}
    impl UiEventListener for UiEventListenerImpl {
        fn handle_event(&mut self, event: UserInputEvent) -> HandleEventStatus {
            println!("User input event arrived: {:?}", event);
            HandleEventStatus::Consumed
        }
    }

    // window buildup and teardown can be slow, so I'm waiting here as a precaution.
    thread::sleep(time::Duration::from_secs(1));
    assert!(looper.set_ui_event_listener(UiEventListenerImpl {}).is_ok());

    // Keep the window up for a moment so we can see it.
    thread::sleep(time::Duration::from_secs(2));
}

/// # Test: get_ui_events
///
/// # Desc: Receive (test infrastructure generated) ui events from an assigned listener.
///
#[cfg(any(not(target_os = "linux"), feature = "headless"))]
#[test]
fn get_ui_events() {
    struct RendererHelperImpl {}
    impl RendererHelper for RendererHelperImpl {
        fn initialize_renderer(&self, _renderer: &mut dyn Renderer) -> Result<(), Error> {
            Ok(())
        }
    }

    // Instantiate looper on primary (0th) display
    let display_config = &TestSupport::config().unwrap().displays[0];
    let looper = instantiate_looper(
        RendererHelperImpl {},
        &display_config.display_id,
        display_config.width,
        display_config.height,
    );
    assert!(looper.is_ok());
    let mut looper = looper.unwrap();
    thread::sleep(time::Duration::from_secs(1));

    struct UiEventListenerImpl {}
    impl UiEventListener for UiEventListenerImpl {
        fn handle_event(&mut self, event: UserInputEvent) -> HandleEventStatus {
            println!("User input event arrived: {:?}", event);
            HandleEventStatus::Consumed
        }
    }

    // Add a user input listener without failure.
    looper
        .set_ui_event_listener(UiEventListenerImpl {})
        .expect("Failed to set UI event listener on looper.");

    // Run the looper
    let (looper_tx, looper_rx) = channel();
    let _ = thread::spawn(move || {
        // Move in the looper_tx so that it will go out of scope when this thread dies.
        let _looper_tx = looper_tx.to_owned();

        // Wait 4 seconds and then tell the looper to exit
        for isecond in 0..4 {
            thread::sleep(time::Duration::from_secs(1));
            println!("Looper running second {} of 4", isecond);
        }
        println!("Looper tx channel going out of scope. This will cause the looper to exit.");
    });

    // This call will block until the above thread completes. In this time some generated UI events should arrive.
    let result = looper.start(looper_rx);
    assert!(result.is_ok());

    // Keep the window up for a moment so we can see it.
    thread::sleep(time::Duration::from_secs(2));
}
