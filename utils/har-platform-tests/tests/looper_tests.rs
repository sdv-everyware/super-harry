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

use std::collections::HashMap;
use std::sync::mpsc::channel;
use std::thread;
use std::time;

use har_platform_api::error::Error;
use har_platform_api::graphics::Renderer;
use har_platform_api::looper::Looper;
use har_platform_api::looper::LooperMessage;
use har_platform_api::looper::LooperOptions;
use har_platform_api::looper::RendererHelper;
use har_platform_api::test_support::PlatformTestSupport;

use har_platform_tests::har_platform_impl::test_support::TestSupport;
use har_platform_tests::helpers::draw_test_pattern;
use har_platform_tests::helpers::instantiate_looper;

/// # Test: looper_instantiation
///
/// # Desc: A Platform looper should instantiate without error.
///
#[cfg(any(not(target_os = "linux"), feature = "headless"))]
#[test]
fn looper_instantiation() {
    // Client code must provide a resource loader to instantiate a looper.
    struct RendererHelperImpl {}
    impl RendererHelper for RendererHelperImpl {
        fn initialize_renderer(&self, _renderer: &mut dyn Renderer) -> Result<(), Error> {
            Ok(())
        }
    }

    // Instantiate looper on primary (0th) display
    let display_config = &TestSupport::config().unwrap().displays[0];
    assert!(instantiate_looper(
        RendererHelperImpl {},
        &display_config.display_id,
        display_config.width,
        display_config.height
    )
    .is_ok());

    // window buildup and teardown can be slow, so I'm waiting here as a precaution.
    thread::sleep(time::Duration::from_secs(2));
}

/// # Test: looper initialization_error
///
/// # Desc: A Platform looper should correctly fail initialization if the Helper returns an error.
///
#[cfg(any(not(target_os = "linux"), feature = "headless"))]
#[test]
fn looper_initialization_error() {
    struct RendererHelperError {}
    impl RendererHelper for RendererHelperError {
        fn initialize_renderer(&self, _renderer: &mut dyn Renderer) -> Result<(), Error> {
            Err(Error::Msg(
                "The looper failed initialization due to a helper (asset load) error.".into(),
            ))
        }
    }

    // Instantiate looper on primary (0th) display
    let display_config = &&TestSupport::config().unwrap().displays[0];
    assert!(instantiate_looper(
        RendererHelperError {},
        &display_config.display_id,
        display_config.width,
        display_config.height
    )
    .is_err());

    // window buildup and teardown can be slow, so we wait some so that windows are visible in dev setups.
    thread::sleep(time::Duration::from_secs(1));
}

/// # Test: looper multidisplay_add_display
///
/// # Desc: Platform implementations should support adding additional displays in client code.
///
#[cfg(any(not(target_os = "linux"), feature = "headless"))]
#[test]
fn looper_multidisplay_add_display() {
    struct RendererHelperImpl {}
    impl RendererHelper for RendererHelperImpl {
        fn initialize_renderer(&self, _renderer: &mut dyn Renderer) -> Result<(), Error> {
            Ok(())
        }
    }

    let primary_display_config = &TestSupport::config().unwrap().displays[0];
    let looper = instantiate_looper(
        RendererHelperImpl {},
        &primary_display_config.display_id,
        primary_display_config.width,
        primary_display_config.height,
    );
    assert!(looper.is_ok());
    let mut looper = looper.unwrap();

    // Let's make our and the window's life easy.
    thread::sleep(time::Duration::from_secs(1));

    // Add another display (the 2nd display in the config array.)
    let secondary_display_config = &TestSupport::config().unwrap().displays[1];
    let secondary_display_options = LooperOptions {
        display_id: Some(secondary_display_config.display_id),
        display_params: HashMap::new(),
        root_node_id: String::from("#Stage"),
        width: secondary_display_config.width,
        height: secondary_display_config.height,
        dpi: 160.0,
        take_screenshots: false,
        driverui_health_node_id: String::new(),
    };
    assert!(looper.add_display(secondary_display_options).is_ok());

    // Keep the window up for a moment before allowing teardown and cleanup.
    thread::sleep(time::Duration::from_secs(2));
}

/// # Test: looper multidisplay_conflicting_display_ids
///
/// # Desc: If two displays are created with the same DisplayID, an error should result.
///
#[cfg(any(not(target_os = "linux"), feature = "headless"))]
#[test]
fn looper_multidisplay_conflicting_display_ids() {
    struct RendererHelperImpl {}
    impl RendererHelper for RendererHelperImpl {
        fn initialize_renderer(&self, _renderer: &mut dyn Renderer) -> Result<(), Error> {
            Ok(())
        }
    }

    let primary_display_config = &TestSupport::config().unwrap().displays[0];
    let looper = instantiate_looper(
        RendererHelperImpl {},
        &primary_display_config.display_id,
        primary_display_config.width,
        primary_display_config.height,
    );
    assert!(looper.is_ok());
    let mut looper = looper.unwrap();

    // Let's make our and the window's life easy.
    thread::sleep(time::Duration::from_secs(1));

    // Add another display but with the same configuration (display ID collision).
    let secondary_display_config = &TestSupport::config().unwrap().displays[0];
    let secondary_display_options = LooperOptions {
        display_id: Some(secondary_display_config.display_id),
        display_params: HashMap::new(),
        root_node_id: String::from("#Stage"),
        width: secondary_display_config.width,
        height: secondary_display_config.height,
        dpi: 160.0,
        take_screenshots: false,
        driverui_health_node_id: String::new(),
    };
    assert!(looper.add_display(secondary_display_options).is_err());

    thread::sleep(time::Duration::from_secs(2));
}

/// # Test: looper run_loop
///
/// # Desc: The looper `start()` method should block, processing events..
///
#[cfg(any(not(target_os = "linux"), feature = "headless"))]
#[test]
fn run_loop() {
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
    let looper = looper.unwrap();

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

    // This call will block until the above thread exits and the `looper_tx` goes out of scope.
    let result = looper.start(looper_rx);
    assert!(result.is_ok());

    println!("Looper exited without error.");
}

/// # Test: looper run_loop_render
///
/// # Desc: Run the looper and send render commands for N frames.
/// Verify the window exists and we are rendering pixels to the screen.
///
#[cfg(any(not(target_os = "linux"), feature = "headless"))]
#[test]
fn run_loop_render() {
    use har_platform_api::looper::ViewDescriptor;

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
    let looper = looper.unwrap();

    let (looper_tx, looper_rx) = channel();

    let _ = thread::spawn(move || {
        // Move in the looper_tx so that it will go out of scope when this thread dies.
        let _looper_tx = looper_tx.to_owned();

        // Wait 4 seconds and then tell the looper to exit
        for isecond in 0..4 {
            // Wait for the window to come up.
            thread::sleep(time::Duration::from_secs(1));
            println!("Looper running second {} of 4", isecond);

            let mmap = har_platform_api::looper::MmappedBump::new(1024 * 1024);
            let token = har_platform_api::looper::RenderToken::new(mmap);

            let view_descriptors = token.with_view_descriptors(|bump| {
                let display_list = draw_test_pattern(
                    bump,
                    0.0,
                    0.0,
                    display_config.width as f32,
                    display_config.height as f32,
                    isecond,
                );
                let mut views = bump.alloc_vec(1).unwrap();
                views
                    .push(ViewDescriptor::new(display_config.display_id, display_list, None))
                    .unwrap();
                views
            });

            looper_tx
                .send(LooperMessage::DisplayList(view_descriptors))
                .expect("Could not send displaylist to window.");

            // TODO: I'm making things easy here, but we really should only wait minimum frame rate latency before screenshotting.
            thread::sleep(time::Duration::from_secs(1));

            // Generate a test artifact screenshot
            assert!(TestSupport::screenshot(
                &display_config.display_id,
                &format!("run_loop_render_frame_{}", isecond)
            )
            .is_ok());
        }
        println!("Looper tx channel going out of scope. This will cause the looper to exit.");
    });

    // This call will block until the above thread exits and the `looper_tx` goes out of scope.
    let result = looper.start(looper_rx);
    assert!(result.is_ok());

    println!("Looper exited without error.");
}
