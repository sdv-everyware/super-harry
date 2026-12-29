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

    match sdv_log::init_logger(tag) {
        Ok(()) => liblog_level::follow(tag),
        Err(err) => eprintln!("Error during logger initialization: {err:?}"),
    }
    #[cfg(not(soong))]
    redirect_panic_to_logger();
}

/// The most detailed level that `is_loggable` lets pass.
#[cfg(any(test, all(soong, target_os = "android")))]
fn most_detailed(is_loggable: impl Fn(log::Level) -> bool) -> LevelFilter {
    log::Level::iter()
        .filter(|level| is_loggable(*level))
        .last()
        .map_or(LevelFilter::Off, |level| level.to_level_filter())
}

/// Keeps the level of the `log` crate at the one of liblog, which the `log.tag` properties set.
///
/// The SDV logger passes every record down to liblog, and liblog drops what is below the level of
/// the tag. The text of the record is made before that: with the default level the reducer and
/// the renderers wrote whole display lists and customizations into strings with every frame, for
/// nothing.
#[cfg(all(soong, target_os = "android"))]
mod liblog_level {
    use super::most_detailed;
    use android_log_sys::{__android_log_is_loggable, LogPriority};
    use log::Level;
    use std::ffi::{c_int, CStr, CString};
    use std::time::Duration;

    /// How long a change of a property waits at most: `setprop log.tag.<tag> V` works on a
    /// running app.
    const PERIOD: Duration = Duration::from_secs(1);

    /// Sets the level now and follows liblog's from then on.
    pub fn follow(tag: &str) {
        let Ok(tag) = CString::new(tag) else {
            return;
        };
        update(&tag);
        let follower =
            std::thread::Builder::new().name("har-log-level".to_string()).spawn(move || loop {
                std::thread::sleep(PERIOD);
                update(&tag);
            });
        if let Err(e) = follower {
            // Without the follower nothing may be held back that a property could ask for later.
            log::set_max_level(log::LevelFilter::Trace);
            log::warn!("The log level is not followed: {e}");
        }
    }

    fn update(tag: &CStr) {
        let level = most_detailed(|level| is_loggable(tag, level));
        if level != log::max_level() {
            log::set_max_level(level);
        }
    }

    fn is_loggable(tag: &CStr, level: Level) -> bool {
        let priority = match level {
            Level::Error => LogPriority::ERROR,
            Level::Warn => LogPriority::WARN,
            Level::Info => LogPriority::INFO,
            Level::Debug => LogPriority::DEBUG,
            Level::Trace => LogPriority::VERBOSE,
        };
        // SAFETY: `tag` is a string with a NUL at its end, and liblog does not keep it. The
        // default is the one that liblog takes when it writes a record.
        unsafe {
            __android_log_is_loggable(
                priority as c_int,
                tag.as_ptr(),
                LogPriority::VERBOSE as c_int,
            ) != 0
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use log::Level;

    #[test]
    fn the_level_is_the_most_detailed_one_that_is_loggable() {
        assert_eq!(most_detailed(|_| false), LevelFilter::Off);
        assert_eq!(most_detailed(|level| level <= Level::Error), LevelFilter::Error);
        assert_eq!(most_detailed(|level| level <= Level::Info), LevelFilter::Info);
        assert_eq!(most_detailed(|_| true), LevelFilter::Trace);
    }

    /// The text of a record below the level of the tag is not made.
    #[cfg(all(soong, target_os = "android"))]
    #[test]
    fn a_record_that_liblog_would_drop_is_not_formatted() {
        use std::sync::atomic::{AtomicBool, Ordering};

        struct Seen<'a>(&'a AtomicBool);
        impl std::fmt::Display for Seen<'_> {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                self.0.store(true, Ordering::Relaxed);
                write!(f, "a record of the test")
            }
        }

        extern "C" {
            fn __android_log_set_minimum_priority(priority: std::ffi::c_int) -> std::ffi::c_int;
        }
        // SAFETY: liblog sets a number of its own. It is the level of this process where no
        // `log.tag` property is set.
        unsafe {
            __android_log_set_minimum_priority(android_log_sys::LogPriority::INFO as _);
        }

        init_logger("har-log-test");
        for level in Level::iter() {
            let formatted = AtomicBool::new(false);
            log::log!(level, "{}", Seen(&formatted));
            assert_eq!(formatted.load(Ordering::Relaxed), level <= Level::Info, "{level}");
        }
    }
}
