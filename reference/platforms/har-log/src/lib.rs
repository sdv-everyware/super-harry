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

//! Implements a cross-platform, cross-build-system logger implementation crate.

use log::LevelFilter;

/// Default log level
#[allow(dead_code)]
const LOG_LEVEL: LevelFilter = LevelFilter::Debug;

// For Soong builds on Android targets. Uses SDV tracing libs.
#[cfg(all(soong, target_os = "android"))]
/// Initializes the logger with default options.
pub fn init_logger(tag: &'static str) {
    if let Err(err) = sdv_tracing::try_init_tracing() {
        eprintln!("Failed to init tracing: {err}");
    }

    sdv_log::init_logger(tag)
        .unwrap_or_else(|err| eprintln!("Error during logger initialization: {err:?}"));
    #[cfg(not(soong))]
    redirect_panic_to_logger();
}

// For non-Soong builds for android targets.
#[cfg(all(not(soong), target_os = "android"))]
/// Initializes the logger with default options.
pub fn init_logger(tag: &'static str) {
    android_logger::init_once(
        android_logger::Config::default().with_max_level(LOG_LEVEL).with_tag(tag),
    );
    redirect_panic_to_logger();
}

// Do not initialize logger for non-android targets
#[cfg(not(target_os = "android"))]
/// Initializes the logger with default options.
/// The log tag is unused in this implementation.
pub fn init_logger(_tag: &'static str) {
    // Initialize logger
    let filter_or = match LOG_LEVEL {
        LevelFilter::Off => "off",
        LevelFilter::Error => "error",
        LevelFilter::Warn => "warn",
        LevelFilter::Info => "info",
        LevelFilter::Debug => "debug",
        LevelFilter::Trace => "trace",
    };

    let env = env_logger::Env::default()
        .filter_or("HAR_LOG_LEVEL", filter_or)
        .write_style_or("HAR_LOG_STYLE", "always");

    if let Err(e) = env_logger::try_init_from_env(env) {
        eprintln!("Failed to initialize env_logger: {}", e);
    }

    #[cfg(all(not(soong), not(target_os = "android")))]
    init_linux_perfetto_tracing();

    #[cfg(not(soong))]
    redirect_panic_to_logger();
}

#[cfg(all(not(soong), not(target_os = "android")))]
// Tracing for linux is only initialized if enabled through env var HAR_LOG_LEVEL.
// To enable tracing: Set env var HAR_LOG_LEVEL="tracing=trace"
// Example: HAR_LOG_LEVEL="debug,tracing=trace,harry_app_core::test_log=off"
// This impl uses rust crate tracing_perfetto, which is not available in Android/Soong
fn init_linux_perfetto_tracing() {
    use chrono::Local;
    use log::log_enabled;
    use log::Level;
    use tracing_subscriber::prelude::*;

    // Return early if trace logging is not enabled to avoid unnecessary setup.
    if !log_enabled!(target:"tracing", Level::Trace) {
        return;
    }

    // Initialize tracing
    let now = Local::now();
    let output_dir = std::path::Path::new("/tmp");
    let timestamp = now.format("%Y%m%d_%H%M%S");
    let filename = format!("har_{}.pftrace", timestamp);

    let writer = std::fs::File::create(output_dir.join(filename)).unwrap();
    let perfetto_layer = tracing_perfetto::PerfettoLayer::new(writer);

    let fmt_layer = tracing_subscriber::fmt::layer()
        .with_thread_ids(true)
        .with_thread_names(true)
        .with_ansi(false)
        .with_writer(std::io::stderr);

    let filter_layer = tracing_subscriber::EnvFilter::builder()
        .with_default_directive(
            tracing_subscriber::filter::LevelFilter::from_level(tracing::Level::INFO).into(),
        )
        .from_env_lossy();

    if tracing_subscriber::registry()
        .with(filter_layer)
        .with(fmt_layer)
        .with(perfetto_layer)
        .try_init()
        .is_err()
    {
        eprintln!("Failed to initialize tracing_subscriber");
    }
}

#[cfg(not(soong))]
fn redirect_panic_to_logger() {
    log_panics::Config::new()
        .backtrace_mode(log_panics::BacktraceMode::Resolved)
        .install_panic_hook();
}
