/*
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

//! Android's Power HAL as the device a looper tells of its work (`PowerHints`).
//!
//! The HAL learns which threads draw the frames from a hint session, as it does from the
//! renderer and the compositor of Android's framework. A boost is a one-way call that does
//! not say who asks, so a HAL can give it only to threads it was told of before.

use android_hardware_power::aidl::android::hardware::power::{
    Boost::Boost, IPower::IPower, IPowerHintSession::IPowerHintSession, WorkDuration::WorkDuration,
};
use binder::Strong;
use har_platform_api::power::PowerHints;
use std::os::unix::fs::MetadataExt;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

const SERVICE: &str = "android.hardware.power.IPower/default";

/// A HAL that is not there is looked for again after this time. It may start after the
/// looper, and every look is a call to the service manager.
const LOOK_AGAIN_AFTER: Duration = Duration::from_secs(5);

/// The time a frame has, which the session is made with: the looper presents at 60 Hz.
const FRAME_NANOS: i64 = 16_666_666;

/// The HAL with the session of this process. The session is kept for as long as the HAL is:
/// the HAL ends it when it is dropped.
type Connection = (Strong<dyn IPower>, Strong<dyn IPowerHintSession>);

/// The Power HAL of the device, connected to when it is first needed.
#[derive(Default)]
pub struct PowerHal {
    power: Option<Connection>,
    /// A connection that is being made on a thread of its own.
    connecting: Option<Receiver<Option<Connection>>>,
    looked: Option<Instant>,
}

/// Returns the ids of the threads of this process.
fn own_threads() -> Vec<i32> {
    let Ok(tasks) = std::fs::read_dir("/proc/self/task") else {
        return Vec::new();
    };
    tasks.flatten().filter_map(|task| task.file_name().to_str()?.parse().ok()).collect()
}

/// Finds the HAL, makes the session of this process for `threads` and asks for the boost
/// that the caller is waiting to ask for.
fn connect(threads: Vec<i32>) -> Option<Connection> {
    // Not waited for: the HAL may not be there at all.
    let power: Strong<dyn IPower> = binder::check_interface(SERVICE)
        .inspect_err(|error| log::info!("No Power HAL ({SERVICE}): {error:?}"))
        .ok()?;
    let process = std::process::id() as i32;
    let user = std::fs::metadata("/proc/self").map_or(0, |process| process.uid()) as i32;
    let session = power
        .r#createHintSession(process, user, &threads, FRAME_NANOS)
        .inspect_err(|error| log::warn!("Power HAL: no session: {error:?}"))
        .ok()?;
    boost(&power).ok()?;
    Some((power, session))
}

/// Asks for a boost. A one-way call: it does not wait for the HAL. How long the interaction
/// lasts is not known here, which is what 0 says.
fn boost(power: &Strong<dyn IPower>) -> binder::Result<()> {
    power.r#setBoost(Boost::INTERACTION, 0).inspect_err(|error| log::warn!("Power HAL: {error:?}"))
}

impl PowerHal {
    /// Starts to connect, with the threads this process has now: by the first input the
    /// threads that draw are running. Making a session waits for the HAL's answer, and a
    /// looper must not stand still for a HAL that does not answer, so it is done on a thread
    /// of its own.
    fn start_connecting(&mut self) {
        self.looked = Some(Instant::now());
        let threads = own_threads();
        let (connected, connecting) = mpsc::channel();
        let spawned = std::thread::Builder::new().name("power-hal".to_string()).spawn(move || {
            // The looper may be gone by now: nobody is left to tell then.
            let _ = connected.send(connect(threads));
        });
        match spawned {
            Ok(_) => self.connecting = Some(connecting),
            Err(error) => log::warn!("Power HAL: no thread to connect on: {error}"),
        }
    }
}

/// Returns the time since boot in nanoseconds, the clock the HAL's time stamps are in.
fn since_boot_nanos() -> i64 {
    let mut now = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: `now` is a timespec that the call fills.
    unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut now) };
    // The fields are 64 bits wide on a 64 bit target and narrower on a 32 bit one.
    #[allow(clippy::unnecessary_cast)]
    let nanos = now.tv_sec as i64 * 1_000_000_000 + now.tv_nsec as i64;
    nanos
}

impl PowerHints for PowerHal {
    /// Reports the frame to the session, once there is one: a one-way call. A touch makes
    /// the connection, so a looper that was never touched reports nothing.
    fn frame(&mut self, took: Duration) {
        let Some((_, session)) = &self.power else {
            return;
        };
        let duration = WorkDuration {
            r#timeStampNanos: since_boot_nanos(),
            r#durationNanos: i64::try_from(took.as_nanos()).unwrap_or(i64::MAX),
            ..WorkDuration::default()
        };
        if let Err(error) = session.r#reportActualWorkDuration(&[duration]) {
            log::warn!("Power HAL: {error:?}");
            self.power = None;
        }
    }

    fn interaction(&mut self) {
        if let Some(connecting) = &self.connecting {
            match connecting.try_recv() {
                Ok(connection) => (self.power, self.connecting) = (connection, None),
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => self.connecting = None,
            }
        }
        match &self.power {
            Some((power, _)) => {
                if boost(power).is_err() {
                    self.power = None;
                }
            }
            // The thread that connects asks for this boost when it is connected.
            None if self.looked.is_none_or(|looked| looked.elapsed() >= LOOK_AGAIN_AFTER) => {
                self.start_connecting()
            }
            None => {}
        }
    }
}
