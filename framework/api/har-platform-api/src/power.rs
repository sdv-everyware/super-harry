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

//! What a looper tells the device of its work.
//!
//! A governor that follows the load keeps the CPU frequency low while nothing changes on the
//! screen, so the first frames after a touch are computed slowly and come late. Android's
//! framework tells the device of user activity and of the time its frames take, through the
//! Power HAL. A looper that reads the input and draws the frames itself has to do the same:
//! the platform decides how the device is told (`PowerHints`), the looper says when
//! (`PowerAdvisor`).

use std::time::{Duration, Instant};

/// The least time between two requests for a boost. A finger that moves gives an event with
/// every sample of the touch panel, and one request covers many of them.
const REQUEST_EVERY: Duration = Duration::from_millis(100);

/// The device's side of the hints of a looper.
pub trait PowerHints {
    /// Tells the device that the user interacts and that frames are about to be drawn.
    fn interaction(&mut self);

    /// Tells the device how long the looper worked on a frame, without the time the frame
    /// waited for the display, so that the device can give the frames the speed they need
    /// and no more.
    fn frame(&mut self, took: Duration);
}

/// Hints that reach no device, for a platform that has no way to tell it.
#[derive(Default)]
pub struct NoPowerHints;

impl PowerHints for NoPowerHints {
    fn interaction(&mut self) {}

    fn frame(&mut self, _took: Duration) {}
}

/// Tells the device of the work of a looper: of user input at once for the first event, and
/// then not with every event of a touch that goes on, and of every frame.
pub struct PowerAdvisor {
    hints: Box<dyn PowerHints>,
    last_request: Option<Instant>,
}

impl PowerAdvisor {
    /// Creates an advisor that tells the device through `hints`.
    pub fn new(hints: Box<dyn PowerHints>) -> Self {
        Self { hints, last_request: None }
    }

    /// Takes one input event that is dispatched at `now`.
    pub fn on_input(&mut self, now: Instant) {
        let due = self
            .last_request
            .is_none_or(|last| now.saturating_duration_since(last) >= REQUEST_EVERY);
        if due {
            self.last_request = Some(now);
            self.hints.interaction();
        }
    }

    /// Takes the time the looper worked on one frame.
    pub fn on_frame(&mut self, took: Duration) {
        self.hints.frame(took);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// What the device was told.
    #[derive(Default)]
    struct Told {
        interactions: u32,
        frames: Vec<Duration>,
    }

    struct Recorded(Rc<RefCell<Told>>);

    impl PowerHints for Recorded {
        fn interaction(&mut self) {
            self.0.borrow_mut().interactions += 1;
        }

        fn frame(&mut self, took: Duration) {
            self.0.borrow_mut().frames.push(took);
        }
    }

    #[test]
    fn test_the_device_is_told_of_input_at_once_and_not_with_every_event() {
        let told = Rc::new(RefCell::new(Told::default()));
        let mut advisor = PowerAdvisor::new(Box::new(Recorded(told.clone())));
        let requests = || told.borrow().interactions;
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        assert_eq!(requests(), 0, "no input yet");

        // the first event of a touch
        advisor.on_input(at(0));
        assert_eq!(requests(), 1);
        // the events of a finger that moves
        for ms in [8, 16, 24, 99] {
            advisor.on_input(at(ms));
        }
        assert_eq!(requests(), 1);
        // the touch goes on: told again, counted from the last request
        advisor.on_input(at(100));
        assert_eq!(requests(), 2);
        advisor.on_input(at(199));
        assert_eq!(requests(), 2);
        advisor.on_input(at(200));
        assert_eq!(requests(), 3);
        // a touch after a pause
        advisor.on_input(at(5000));
        assert_eq!(requests(), 4);
        // an event with a time before the last request asks for nothing
        advisor.on_input(at(4000));
        assert_eq!(requests(), 4);
        assert!(told.borrow().frames.is_empty(), "input is no frame");
    }

    #[test]
    fn test_the_device_is_told_of_every_frame() {
        let told = Rc::new(RefCell::new(Told::default()));
        let mut advisor = PowerAdvisor::new(Box::new(Recorded(told.clone())));
        let frames = [3, 17, 9].map(Duration::from_millis);
        for took in frames {
            advisor.on_frame(took);
        }
        assert_eq!(told.borrow().frames, frames);
        assert_eq!(told.borrow().interactions, 0, "a frame is no input");
    }

    #[test]
    fn test_hints_without_a_device_take_every_request() {
        let mut advisor = PowerAdvisor::new(Box::new(NoPowerHints));
        advisor.on_input(Instant::now());
        advisor.on_frame(Duration::from_millis(5));
    }
}
