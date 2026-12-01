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

//! The calls of Android's Power HAL that a looper makes, written out by hand.
//!
//! The build generates a Rust library from the HAL's interface (`android.hardware.power`),
//! and the interface's build file does not allow that library in an APEX. A looper may ship
//! in one. It makes three calls, so they are written here, against version 7 of the
//! interface. The interface is frozen: a later version adds methods and fields at the end
//! and leaves these as they are.
//!
//! This file is also the root of a test crate of its own (see Android.bp). That crate is in
//! no APEX and links the generated library, and its tests make the calls below to a HAL
//! built from that library. So nothing here names another module of the library.

// `declare_binder_interface!` expands to paths that start with `alloc`.
extern crate alloc;

use binder::binder_impl::{
    Binder, BorrowedParcel, IBinderInternal, Stability, TransactionCode, FIRST_CALL_TRANSACTION,
    FLAG_ONEWAY, FLAG_PRIVATE_LOCAL,
};
use binder::{declare_binder_interface, Interface, Parcelable, Status, StatusCode, Strong};

/// `Boost.INTERACTION`: the user touches the device.
pub const BOOST_INTERACTION: i32 = 0;

/// `IPower.setBoost`. A method's number is its place in the interface, counted from 0.
const SET_BOOST: TransactionCode = FIRST_CALL_TRANSACTION + 2;
/// `IPower.createHintSession`.
const CREATE_HINT_SESSION: TransactionCode = FIRST_CALL_TRANSACTION + 4;
/// `IPowerHintSession.reportActualWorkDuration`.
const REPORT_ACTUAL_WORK_DURATION: TransactionCode = FIRST_CALL_TRANSACTION + 1;

/// `IPower`, as far as a looper calls it.
pub trait IPower: Interface {
    /// `setBoost`: asks for the boost `boost` for `duration_ms`, 0 for a time that is not
    /// known. A one-way call.
    fn set_boost(&self, boost: i32, duration_ms: i32) -> binder::Result<()>;

    /// `createHintSession`: makes the session of the threads `thread_ids` of the process
    /// `tgid` of the user `uid`, whose work has `duration_nanos`.
    fn create_hint_session(
        &self,
        tgid: i32,
        uid: i32,
        thread_ids: &[i32],
        duration_nanos: i64,
    ) -> binder::Result<Strong<dyn IPowerHintSession>>;
}

/// `IPowerHintSession`, as far as a looper calls it.
pub trait IPowerHintSession: Interface {
    /// `reportActualWorkDuration`: tells how long the work took. A one-way call.
    fn report_actual_work_duration(&self, durations: &[WorkDuration]) -> binder::Result<()>;
}

declare_binder_interface! {
    IPower["android.hardware.power.IPower"] {
        native: BnPower(power_not_served),
        proxy: BpPower,
        stability: Stability::Vintf,
    }
}

declare_binder_interface! {
    IPowerHintSession["android.hardware.power.IPowerHintSession"] {
        native: BnPowerHintSession(session_not_served),
        proxy: BpPowerHintSession,
        stability: Stability::Vintf,
    }
}

/// `WorkDuration`: the time some work took. What a looper does not measure (the start of the
/// work, the shares of the CPU and the GPU, the time the frame was meant for) is written as
/// 0, the interface's default.
pub struct WorkDuration {
    /// When the time was measured, in the clock that runs since boot.
    pub time_stamp_nanos: i64,
    /// How long the work took.
    pub duration_nanos: i64,
}

impl Parcelable for WorkDuration {
    fn write_to_parcel(&self, parcel: &mut BorrowedParcel) -> Result<(), StatusCode> {
        parcel.sized_write(|fields| {
            fields.write(&self.time_stamp_nanos)?;
            fields.write(&self.duration_nanos)?;
            // workPeriodStartTimestampNanos, cpuDurationNanos, gpuDurationNanos,
            // intendedPresentTimestampNanos
            for _ in 0..4 {
                fields.write(&0i64)?;
            }
            Ok(())
        })
    }

    // The trait asks for it. Nothing here reads a `WorkDuration`.
    fn read_from_parcel(&mut self, parcel: &BorrowedParcel) -> Result<(), StatusCode> {
        parcel.sized_read(|fields| {
            if fields.has_more_data() {
                self.time_stamp_nanos = fields.read()?;
            }
            if fields.has_more_data() {
                self.duration_nanos = fields.read()?;
            }
            Ok(())
        })
    }
}

binder::impl_serialize_for_parcelable!(WorkDuration);

impl IPower for BpPower {
    fn set_boost(&self, boost: i32, duration_ms: i32) -> binder::Result<()> {
        let mut data = self.binder.prepare_transact()?;
        data.write(&boost)?;
        data.write(&duration_ms)?;
        self.binder.submit_transact(SET_BOOST, data, FLAG_ONEWAY | FLAG_PRIVATE_LOCAL)?;
        Ok(())
    }

    fn create_hint_session(
        &self,
        tgid: i32,
        uid: i32,
        thread_ids: &[i32],
        duration_nanos: i64,
    ) -> binder::Result<Strong<dyn IPowerHintSession>> {
        let mut data = self.binder.prepare_transact()?;
        data.write(&tgid)?;
        data.write(&uid)?;
        data.write(thread_ids)?;
        data.write(&duration_nanos)?;
        let reply = self.binder.submit_transact(CREATE_HINT_SESSION, data, FLAG_PRIVATE_LOCAL)?;
        // How the call went, then the session.
        let status: Status = reply.read()?;
        if !status.is_ok() {
            return Err(status);
        }
        Ok(reply.read()?)
    }
}

impl IPowerHintSession for BpPowerHintSession {
    fn report_actual_work_duration(&self, durations: &[WorkDuration]) -> binder::Result<()> {
        let mut data = self.binder.prepare_transact()?;
        data.write(durations)?;
        self.binder.submit_transact(
            REPORT_ACTUAL_WORK_DURATION,
            data,
            FLAG_ONEWAY | FLAG_PRIVATE_LOCAL,
        )?;
        Ok(())
    }
}

// The binder crate declares an interface with both of its ends. This file is the calling end
// only, so the serving end that the declaration asks for answers no call.

fn power_not_served(
    _service: &dyn IPower,
    _code: TransactionCode,
    _data: &BorrowedParcel<'_>,
    _reply: &mut BorrowedParcel<'_>,
) -> Result<(), StatusCode> {
    Err(StatusCode::UNKNOWN_TRANSACTION)
}

fn session_not_served(
    _service: &dyn IPowerHintSession,
    _code: TransactionCode,
    _data: &BorrowedParcel<'_>,
    _reply: &mut BorrowedParcel<'_>,
) -> Result<(), StatusCode> {
    Err(StatusCode::UNKNOWN_TRANSACTION)
}

impl IPower for Binder<BnPower> {
    fn set_boost(&self, boost: i32, duration_ms: i32) -> binder::Result<()> {
        self.0.set_boost(boost, duration_ms)
    }

    fn create_hint_session(
        &self,
        tgid: i32,
        uid: i32,
        thread_ids: &[i32],
        duration_nanos: i64,
    ) -> binder::Result<Strong<dyn IPowerHintSession>> {
        self.0.create_hint_session(tgid, uid, thread_ids, duration_nanos)
    }
}

impl IPowerHintSession for Binder<BnPowerHintSession> {
    fn report_actual_work_duration(&self, durations: &[WorkDuration]) -> binder::Result<()> {
        self.0.report_actual_work_duration(durations)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use android_hardware_power::aidl::android::hardware::power as generated;
    use binder::binder_impl::Parcel;
    use binder::{BinderFeatures, ExceptionCode};
    use generated::Boost::Boost;
    use generated::ChannelConfig::ChannelConfig;
    use generated::CompositionData::CompositionData;
    use generated::CompositionUpdate::CompositionUpdate;
    use generated::CpuHeadroomParams::CpuHeadroomParams;
    use generated::CpuHeadroomResult::CpuHeadroomResult;
    use generated::GpuHeadroomParams::GpuHeadroomParams;
    use generated::GpuHeadroomResult::GpuHeadroomResult;
    use generated::Mode::Mode;
    use generated::SessionConfig::SessionConfig;
    use generated::SessionHint::SessionHint;
    use generated::SessionMode::SessionMode;
    use generated::SessionTag::SessionTag;
    use generated::SupportInfo::SupportInfo;
    use std::sync::{Arc, Mutex};

    /// What a HAL made of the generated library was called with, as text.
    type Calls = Arc<Mutex<Vec<String>>>;

    fn not_called<T>() -> binder::Result<T> {
        Err(StatusCode::UNKNOWN_TRANSACTION.into())
    }

    /// A HAL made of the generated library: its calls are decoded by the generated code.
    struct Hal {
        calls: Calls,
        /// Whether it has sessions. A HAL without them answers with an exception.
        sessions: bool,
    }

    impl Interface for Hal {}

    impl generated::IPower::IPower for Hal {
        fn setBoost(&self, boost: Boost, duration_ms: i32) -> binder::Result<()> {
            self.calls.lock().unwrap().push(format!("setBoost {boost:?} {duration_ms}"));
            Ok(())
        }
        fn createHintSession(
            &self,
            tgid: i32,
            uid: i32,
            thread_ids: &[i32],
            duration_nanos: i64,
        ) -> binder::Result<Strong<dyn generated::IPowerHintSession::IPowerHintSession>> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("createHintSession {tgid} {uid} {thread_ids:?} {duration_nanos}"));
            if !self.sessions {
                return Err(Status::new_exception(ExceptionCode::UNSUPPORTED_OPERATION, None));
            }
            Ok(generated::IPowerHintSession::BnPowerHintSession::new_binder(
                Session { calls: self.calls.clone() },
                BinderFeatures::default(),
            ))
        }
        fn setMode(&self, _: Mode, _: bool) -> binder::Result<()> {
            not_called()
        }
        fn isModeSupported(&self, _: Mode) -> binder::Result<bool> {
            not_called()
        }
        fn isBoostSupported(&self, _: Boost) -> binder::Result<bool> {
            not_called()
        }
        fn getHintSessionPreferredRate(&self) -> binder::Result<i64> {
            not_called()
        }
        fn createHintSessionWithConfig(
            &self,
            _: i32,
            _: i32,
            _: &[i32],
            _: i64,
            _: SessionTag,
            _: &mut SessionConfig,
        ) -> binder::Result<Strong<dyn generated::IPowerHintSession::IPowerHintSession>> {
            not_called()
        }
        fn getSessionChannel(&self, _: i32, _: i32) -> binder::Result<ChannelConfig> {
            not_called()
        }
        fn closeSessionChannel(&self, _: i32, _: i32) -> binder::Result<()> {
            not_called()
        }
        fn getSupportInfo(&self) -> binder::Result<SupportInfo> {
            not_called()
        }
        fn getCpuHeadroom(&self, _: &CpuHeadroomParams) -> binder::Result<CpuHeadroomResult> {
            not_called()
        }
        fn getGpuHeadroom(&self, _: &GpuHeadroomParams) -> binder::Result<GpuHeadroomResult> {
            not_called()
        }
        fn sendCompositionData(&self, _: &[CompositionData]) -> binder::Result<()> {
            not_called()
        }
        fn sendCompositionUpdate(&self, _: &CompositionUpdate) -> binder::Result<()> {
            not_called()
        }
    }

    /// A session of `Hal`.
    struct Session {
        calls: Calls,
    }

    impl Interface for Session {}

    impl generated::IPowerHintSession::IPowerHintSession for Session {
        fn reportActualWorkDuration(
            &self,
            durations: &[generated::WorkDuration::WorkDuration],
        ) -> binder::Result<()> {
            self.calls.lock().unwrap().push(format!("reportActualWorkDuration {durations:?}"));
            Ok(())
        }
        fn updateTargetWorkDuration(&self, _: i64) -> binder::Result<()> {
            not_called()
        }
        fn pause(&self) -> binder::Result<()> {
            not_called()
        }
        fn resume(&self) -> binder::Result<()> {
            not_called()
        }
        fn close(&self) -> binder::Result<()> {
            not_called()
        }
        fn sendHint(&self, _: SessionHint) -> binder::Result<()> {
            not_called()
        }
        fn setThreads(&self, _: &[i32]) -> binder::Result<()> {
            not_called()
        }
        fn setMode(&self, _: SessionMode, _: bool) -> binder::Result<()> {
            not_called()
        }
        fn getSessionConfig(&self) -> binder::Result<SessionConfig> {
            not_called()
        }
    }

    /// Returns a HAL of the generated library, reached through the calls of this file, and
    /// what it was called with. The HAL is an object of the generated library's class, so
    /// binder treats it as it treats a HAL in another process: every call is written, its
    /// interface's name is checked, and the generated code reads it.
    fn hal(sessions: bool) -> (Strong<dyn IPower>, Calls) {
        let calls = Calls::default();
        let hal = generated::IPower::BnPower::new_binder(
            Hal { calls: calls.clone(), sessions },
            BinderFeatures::default(),
        );
        (hal.as_binder().into_interface().unwrap(), calls)
    }

    /// Returns `parcel` as the 32 bit words it is made of.
    fn words(parcel: &Parcel) -> Vec<i32> {
        // SAFETY: 0 is the start of the parcel.
        unsafe { parcel.set_data_position(0) }.unwrap();
        (0..parcel.get_data_size() / 4).map(|_| parcel.read().unwrap()).collect()
    }

    #[test]
    fn the_generated_library_reads_a_boost() {
        assert_eq!(BOOST_INTERACTION, Boost::INTERACTION.0);
        let (power, calls) = hal(true);

        power.set_boost(BOOST_INTERACTION, 7).unwrap();

        assert_eq!(*calls.lock().unwrap(), [format!("setBoost {:?} 7", Boost::INTERACTION)]);
    }

    #[test]
    fn the_generated_library_reads_a_session_and_the_time_reported_to_it() {
        let (power, calls) = hal(true);

        let session = power.create_hint_session(11, 22, &[33, 44], 55).unwrap();
        let took = WorkDuration { time_stamp_nanos: 66, duration_nanos: 77 };
        session.report_actual_work_duration(&[took]).unwrap();

        let expected = generated::WorkDuration::WorkDuration {
            timeStampNanos: 66,
            durationNanos: 77,
            ..Default::default()
        };
        assert_eq!(
            *calls.lock().unwrap(),
            [
                "createHintSession 11 22 [33, 44] 55".to_string(),
                format!("reportActualWorkDuration [{expected:?}]"),
            ]
        );
    }

    #[test]
    fn a_work_duration_is_written_as_the_generated_library_writes_it() {
        let mut written = Parcel::new();
        written.write(&[WorkDuration { time_stamp_nanos: 66, duration_nanos: 77 }][..]).unwrap();
        let mut generated = Parcel::new();
        let took = generated::WorkDuration::WorkDuration {
            timeStampNanos: 66,
            durationNanos: 77,
            ..Default::default()
        };
        generated.write(&[took][..]).unwrap();

        assert_eq!(words(&written), words(&generated));
    }

    #[test]
    fn a_hal_without_sessions_is_an_error_and_not_a_session() {
        let (power, _) = hal(false);

        let error = power.create_hint_session(11, 22, &[33], 55).err().unwrap();

        assert_eq!(error.exception_code(), ExceptionCode::UNSUPPORTED_OPERATION);
    }

    /// A session of the Power HAL of the device the test runs on, over binder: the names of
    /// both interfaces, and the call that makes the session with its answer. The two other
    /// calls are one-way: that the HAL took them shows only in its log.
    #[test]
    #[ignore = "needs a Power HAL that has sessions, and the right to call it"]
    fn the_power_hal_of_the_device_makes_a_session() {
        use std::os::unix::fs::MetadataExt;
        let power: Strong<dyn IPower> =
            binder::check_interface("android.hardware.power.IPower/default").unwrap();
        let process = std::process::id() as i32;
        let user = std::fs::metadata("/proc/self").unwrap().uid() as i32;

        power.set_boost(BOOST_INTERACTION, 0).unwrap();
        let session = power.create_hint_session(process, user, &[process], 16_666_666).unwrap();
        let took = WorkDuration { time_stamp_nanos: 1, duration_nanos: 2 };
        session.report_actual_work_duration(&[took]).unwrap();
    }
}
