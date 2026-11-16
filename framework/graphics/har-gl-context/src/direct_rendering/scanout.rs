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

//! Hooks for code that puts planes of its own on the CRTC of a KMS context.

use crate::direct_rendering::drm_card::SharedGbmDevice;
use drm::control::atomic::AtomicModeReq;
use drm::control::crtc;
use drm::control::plane;
use drm::control::property;
use std::os::fd::OwnedFd;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::MutexGuard;

/// The plane that a KMS context shows its frames on.
#[derive(Clone)]
pub struct ScanoutPlane {
    /// The card's device, shared with the context. Lock it only after the listener's own
    /// lock, never the other way round.
    pub device: SharedGbmDevice,
    /// The CRTC that scans the plane out.
    pub crtc: crtc::Handle,
    /// The plane the context's frames go to.
    pub plane: plane::Handle,
    /// The CRTC's OUT_FENCE_PTR property, if it has one.
    pub out_fence_ptr: Option<property::Handle>,
    /// The size of the CRTC's mode in pixels.
    pub mode_size: (u16, u16),
    /// The zpos the context gave its plane: None when no z order was asked for, or when the
    /// plane has no zpos property. Nothing can be placed under the plane without one.
    pub zpos: Option<u32>,
}

/// Code that adds planes of its own to the CRTC of a KMS context, such as a client's buffer
/// shown on a plane under the frame (`set_scanout_listener`).
///
/// The first KMS context that sets its mode after the listener was set calls
/// `scanout_started` once.
/// From then on its `swap_buffers` calls `begin_commit` before every flip and commits the
/// listener's plane changes in the same atomic request: two NONBLOCK commits on one CRTC fail
/// with EBUSY, and a hole in the frame and the plane under it would change in different
/// frames.
///
/// Both run on the thread that renders. The listener's lock comes first, the device lock
/// second: the context takes the device lock for the commit while the `MergedCommit` holds
/// the listener's lock.
pub trait ScanoutListener: Send + Sync {
    /// The context set its mode: its frames go to `plane`. Called while the context is
    /// being created: calling `set_scanout_listener` from here deadlocks.
    fn scanout_started(&self, plane: &ScanoutPlane);

    /// Starts the listener's part of the next flip. The returned value holds the listener's
    /// lock until it is dropped, right after the commit.
    fn begin_commit(&self) -> Box<dyn MergedCommit + '_>;
}

/// The listener's part of one flip of a KMS context.
pub trait MergedCommit {
    /// Adds the listener's plane properties to the flip's request.
    fn add_to_request(&mut self, request: &mut AtomicModeReq);

    /// The flip was committed. `fence` signals when the flip is on screen: a copy of the
    /// CRTC's out fence, or of the retire fence where there is no out fence.
    fn committed(&mut self, fence: Option<OwnedFd>);

    /// The flip failed: none of its properties reached the hardware.
    fn failed(&mut self, error: &std::io::Error);
}

/// The listener for the next KMS context that comes up.
static NEXT_LISTENER: Mutex<Option<Arc<dyn ScanoutListener>>> = Mutex::new(None);

/// Locks `NEXT_LISTENER`. A poisoned lock still holds a whole value.
fn next_listener() -> MutexGuard<'static, Option<Arc<dyn ScanoutListener>>> {
    NEXT_LISTENER.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Hands `listener` to the next KMS context of the process that comes up: it learns the
/// plane of that context and joins its flips (see `ScanoutListener`). Set it before the
/// display it is for is added, for example before the looper is created. Replaces a listener
/// that no context took yet.
///
/// Process-wide, because the looper makes its context factory itself.
pub fn set_scanout_listener(listener: Arc<dyn ScanoutListener>) {
    *next_listener() = Some(listener);
}

/// Creates a KMS context with `create`, handing it the waiting listener, if any. The
/// listener stays for the next context unless the creation succeeds.
pub(crate) fn with_scanout_listener<T, E>(
    create: impl FnOnce(Option<Arc<dyn ScanoutListener>>) -> Result<T, E>,
) -> Result<T, E> {
    let mut next = next_listener();
    let result = create(next.clone());
    if result.is_ok() {
        next.take();
    }
    result
}

/// Commits `request` with the listener's part merged in, and tells the listener the outcome.
///
/// `commit` does the commit, taking the device lock itself. `after_commit` runs after a
/// successful commit and returns the fence for the listener; its argument says whether there
/// is a listener to take one. The listener's lock is held from before the request is complete
/// until the listener has heard the outcome.
pub(crate) fn commit_merged(
    listener: Option<&dyn ScanoutListener>,
    mut request: AtomicModeReq,
    commit: impl FnOnce(AtomicModeReq) -> std::io::Result<()>,
    after_commit: impl FnOnce(bool) -> Option<OwnedFd>,
) -> std::io::Result<()> {
    let mut merged = listener.map(|listener| listener.begin_commit());
    if let Some(merged) = merged.as_mut() {
        merged.add_to_request(&mut request);
    }
    match commit(request) {
        Ok(()) => {
            let fence = after_commit(merged.is_some());
            if let Some(merged) = merged.as_mut() {
                merged.committed(fence);
            }
            Ok(())
        }
        Err(error) => {
            if let Some(merged) = merged.as_mut() {
                merged.failed(&error);
            }
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Records what a flip asked of it.
    #[derive(Default)]
    struct RecordingListener {
        events: Mutex<Vec<String>>,
    }

    impl RecordingListener {
        fn record(&self, event: &str) {
            self.events.lock().unwrap().push(event.to_string());
        }

        fn events(&self) -> Vec<String> {
            self.events.lock().unwrap().clone()
        }
    }

    struct RecordingCommit<'a>(&'a RecordingListener);

    impl MergedCommit for RecordingCommit<'_> {
        fn add_to_request(&mut self, _request: &mut AtomicModeReq) {
            self.0.record("add");
        }

        fn committed(&mut self, fence: Option<OwnedFd>) {
            self.0.record(if fence.is_some() { "committed with a fence" } else { "committed" });
        }

        fn failed(&mut self, _error: &std::io::Error) {
            self.0.record("failed");
        }
    }

    impl Drop for RecordingCommit<'_> {
        fn drop(&mut self) {
            self.0.record("unlocked");
        }
    }

    impl ScanoutListener for RecordingListener {
        fn scanout_started(&self, _plane: &ScanoutPlane) {
            self.record("started");
        }

        fn begin_commit(&self) -> Box<dyn MergedCommit + '_> {
            self.record("locked");
            Box::new(RecordingCommit(self))
        }
    }

    fn a_fence(wanted: bool) -> Option<OwnedFd> {
        assert!(wanted);
        Some(std::fs::File::open("/dev/null").unwrap().into())
    }

    #[test]
    fn the_listener_is_locked_across_the_commit_and_hears_the_fence() {
        let listener = RecordingListener::default();
        let commit = |_| {
            listener.record("commit");
            Ok(())
        };
        let result = commit_merged(Some(&listener), AtomicModeReq::new(), commit, a_fence);
        assert!(result.is_ok());
        assert_eq!(
            listener.events(),
            ["locked", "add", "commit", "committed with a fence", "unlocked"]
        );
    }

    #[test]
    fn the_listener_hears_a_failed_commit() {
        let listener = RecordingListener::default();
        let commit = |_| {
            listener.record("commit");
            Err(std::io::Error::from_raw_os_error(16))
        };
        let result =
            commit_merged(Some(&listener), AtomicModeReq::new(), commit, |_| unreachable!());
        assert_eq!(result.unwrap_err().raw_os_error(), Some(16));
        assert_eq!(listener.events(), ["locked", "add", "commit", "failed", "unlocked"]);
    }

    #[test]
    fn the_first_context_that_comes_up_takes_the_listener() {
        set_scanout_listener(Arc::new(RecordingListener::default()));
        let failed: Result<(), ()> = with_scanout_listener(|listener| {
            assert!(listener.is_some());
            Err(())
        });
        assert!(failed.is_err());
        let created: Result<(), ()> = with_scanout_listener(|listener| {
            assert!(listener.is_some(), "kept after a failed creation");
            Ok(())
        });
        assert!(created.is_ok());
        let next: Result<(), ()> = with_scanout_listener(|listener| {
            assert!(listener.is_none(), "taken by the first context");
            Ok(())
        });
        assert!(next.is_ok());
    }

    #[test]
    fn a_flip_without_a_listener_commits_alone() {
        let mut fences_taken = false;
        let result = commit_merged(
            None,
            AtomicModeReq::new(),
            |_| Ok(()),
            |wanted| {
                fences_taken = !wanted;
                None
            },
        );
        assert!(result.is_ok());
        assert!(fences_taken);
    }
}
