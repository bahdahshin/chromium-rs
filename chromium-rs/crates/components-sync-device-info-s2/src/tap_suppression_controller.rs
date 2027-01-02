// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/input/tap_suppression_controller.h` and `.cc`: suppresses the
//! tap that follows a GestureFlingCancel which stopped a fling.

use std::sync::OnceLock;
use std::time::Instant;

use chromium_base::time::{TimeDelta, TimeTicks};

/// `input::TapSuppressionController::Config`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    /// `enabled`: defaults to false, in which case no suppression is done.
    pub enabled: bool,
    /// `max_cancel_to_down_time`: the longest time allowed between a
    /// GestureFlingCancel and its tap down. Defaults to 180 ms.
    pub max_cancel_to_down_time: TimeDelta,
}

impl Default for Config {
    /// `Config::Config()`.
    fn default() -> Config {
        Config {
            enabled: false,
            max_cancel_to_down_time: TimeDelta::from_millis(180),
        }
    }
}

/// `TapSuppressionController::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Disabled,
    Nothing,
    LastCancelStoppedFling,
    /// The stashed TapDown event was dropped. LongTap, TwoFingerTap and
    /// TapCancel gesture events are suppressed until the next TapDown.
    SuppressingTaps,
}

/// `input::TapSuppressionController`.
pub struct TapSuppressionController {
    state: State,
    max_cancel_to_down_time: TimeDelta,
    fling_cancel_time: TimeTicks,
    now: Box<dyn Fn() -> TimeTicks>,
}

/// The time source of the C++ `Now()`: a monotonic clock that starts at zero
/// when the first controller reads it.
fn system_ticks_now() -> TimeTicks {
    static START: OnceLock<Instant> = OnceLock::new();
    let start = START.get_or_init(Instant::now);
    let micros = i64::try_from(start.elapsed().as_micros()).unwrap_or(i64::MAX);
    TimeTicks::from_origin(TimeDelta::from_micros(micros))
}

impl TapSuppressionController {
    /// `TapSuppressionController(const Config& config)`, with the system clock.
    pub fn new(config: Config) -> TapSuppressionController {
        TapSuppressionController::with_now(config, Box::new(system_ticks_now))
    }

    /// The constructor with the time source of `Now()` given by the caller.
    /// The C++ class overrides `Now()` in tests; here the closure does that.
    pub fn with_now(config: Config, now: Box<dyn Fn() -> TimeTicks>) -> TapSuppressionController {
        TapSuppressionController {
            state: if config.enabled {
                State::Nothing
            } else {
                State::Disabled
            },
            max_cancel_to_down_time: config.max_cancel_to_down_time,
            fling_cancel_time: TimeTicks::default(),
            now,
        }
    }

    /// `GestureFlingCancelStoppedFling()`: called whenever a GestureFlingCancel
    /// actually stopped a fling, so the following tap is suppressed.
    pub fn gesture_fling_cancel_stopped_fling(&mut self) {
        let event_time = (self.now)();
        match self.state {
            State::Disabled => {}
            State::SuppressingTaps | State::Nothing => {
                self.fling_cancel_time = event_time;
                self.state = State::LastCancelStoppedFling;
            }
            State::LastCancelStoppedFling => {}
        }
    }

    /// `ShouldSuppressTapDown()`: called for every tap down (touchpad or
    /// touchscreen). Returns true if the tap down is suppressed.
    pub fn should_suppress_tap_down(&mut self) -> bool {
        let event_time = (self.now)();
        match self.state {
            State::Disabled | State::Nothing => false,
            State::LastCancelStoppedFling => {
                if event_time - self.fling_cancel_time < self.max_cancel_to_down_time {
                    self.state = State::SuppressingTaps;
                    true
                } else {
                    self.state = State::Nothing;
                    false
                }
            }
            // Stop suppressing tap end events.
            State::SuppressingTaps => {
                self.state = State::Nothing;
                false
            }
        }
    }

    /// `ShouldSuppressTapEnd()`: called for every tap ending event. Returns
    /// true if the tap event is suppressed.
    pub fn should_suppress_tap_end(&mut self) -> bool {
        match self.state {
            State::Disabled | State::Nothing => false,
            State::LastCancelStoppedFling | State::SuppressingTaps => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Action {
        None,
        TapDownForwarded,
        TapDownSuppressed,
        TapUpSuppressed,
        TapUpForwarded,
    }

    /// The C++ `MockTapSuppressionController`: it records what each event did,
    /// and its clock moves only when the test says so.
    struct Mock {
        controller: TapSuppressionController,
        time: Rc<Cell<TimeTicks>>,
        last_action: Action,
    }

    impl Mock {
        fn new(config: Config) -> Mock {
            let time = Rc::new(Cell::new(TimeTicks::default()));
            let clock = Rc::clone(&time);
            Mock {
                controller: TapSuppressionController::with_now(
                    config,
                    Box::new(move || clock.get()),
                ),
                time,
                last_action: Action::None,
            }
        }

        fn notify_gesture_fling_cancel_stopped_fling(&mut self) {
            self.last_action = Action::None;
            self.controller.gesture_fling_cancel_stopped_fling();
        }

        fn send_tap_down(&mut self) {
            self.last_action = if self.controller.should_suppress_tap_down() {
                Action::TapDownSuppressed
            } else {
                Action::TapDownForwarded
            };
        }

        fn send_tap_up(&mut self) {
            self.last_action = if self.controller.should_suppress_tap_end() {
                Action::TapUpSuppressed
            } else {
                Action::TapUpForwarded
            };
        }

        fn advance_time(&mut self, delta: TimeDelta) {
            self.last_action = Action::None;
            self.time.set(self.time.get() + delta);
        }

        fn state(&self) -> State {
            self.controller.state
        }
    }

    fn enabled_config() -> Config {
        Config {
            enabled: true,
            max_cancel_to_down_time: TimeDelta::from_millis(10),
        }
    }

    #[test]
    fn default_config() {
        let config = Config::default();
        assert!(!config.enabled);
        assert_eq!(config.max_cancel_to_down_time, TimeDelta::from_millis(180));
    }

    #[test]
    fn gfc_ack_before_tap_fast() {
        let mut m = Mock::new(enabled_config());
        m.notify_gesture_fling_cancel_stopped_fling();
        assert_eq!(m.last_action, Action::None);
        assert_eq!(m.state(), State::LastCancelStoppedFling);

        // This TapDown should be suppressed.
        m.send_tap_down();
        assert_eq!(m.last_action, Action::TapDownSuppressed);
        assert_eq!(m.state(), State::SuppressingTaps);

        // This TapUp should be suppressed.
        m.send_tap_up();
        assert_eq!(m.last_action, Action::TapUpSuppressed);
        assert_eq!(m.state(), State::SuppressingTaps);
    }

    #[test]
    fn gfc_ack_before_tap_insufficiently_late_tap_down() {
        let mut m = Mock::new(enabled_config());
        m.notify_gesture_fling_cancel_stopped_fling();
        assert_eq!(m.last_action, Action::None);
        assert_eq!(m.state(), State::LastCancelStoppedFling);

        // 7 ms is less than the allowed 10 ms, so the TapDown still belongs
        // to the GestureFlingCancel.
        m.advance_time(TimeDelta::from_millis(7));
        assert_eq!(m.last_action, Action::None);
        assert_eq!(m.state(), State::LastCancelStoppedFling);

        m.send_tap_down();
        assert_eq!(m.last_action, Action::TapDownSuppressed);
        assert_eq!(m.state(), State::SuppressingTaps);

        m.send_tap_up();
        assert_eq!(m.last_action, Action::TapUpSuppressed);
        assert_eq!(m.state(), State::SuppressingTaps);
    }

    #[test]
    fn gfc_ack_before_tap_sufficiently_late_tap_down() {
        let mut m = Mock::new(enabled_config());
        m.notify_gesture_fling_cancel_stopped_fling();
        assert_eq!(m.last_action, Action::None);
        assert_eq!(m.state(), State::LastCancelStoppedFling);

        // 13 ms is more than the allowed 10 ms, so the TapDown is not
        // associated with the GestureFlingCancel.
        m.advance_time(TimeDelta::from_millis(13));
        assert_eq!(m.last_action, Action::None);
        assert_eq!(m.state(), State::LastCancelStoppedFling);

        m.send_tap_down();
        assert_eq!(m.last_action, Action::TapDownForwarded);
        assert_eq!(m.state(), State::Nothing);

        m.send_tap_up();
        assert_eq!(m.last_action, Action::TapUpForwarded);
        assert_eq!(m.state(), State::Nothing);
    }

    #[test]
    fn no_suppression_if_disabled() {
        let mut m = Mock::new(Config {
            enabled: false,
            max_cancel_to_down_time: TimeDelta::from_millis(10),
        });
        m.notify_gesture_fling_cancel_stopped_fling();
        assert_eq!(m.last_action, Action::None);
        assert_eq!(m.state(), State::Disabled);

        m.send_tap_down();
        assert_eq!(m.last_action, Action::TapDownForwarded);
        assert_eq!(m.state(), State::Disabled);

        m.send_tap_up();
        assert_eq!(m.last_action, Action::TapUpForwarded);
        assert_eq!(m.state(), State::Disabled);
    }

    #[test]
    fn second_fling_cancel_restarts_tap_suppression() {
        let mut m = Mock::new(enabled_config());

        // The first fling cancel stops an active fling.
        m.notify_gesture_fling_cancel_stopped_fling();
        assert_eq!(m.last_action, Action::None);
        assert_eq!(m.state(), State::LastCancelStoppedFling);

        // The first TapDown is suppressed and starts SUPPRESSING_TAPS.
        m.send_tap_down();
        assert_eq!(m.last_action, Action::TapDownSuppressed);
        assert_eq!(m.state(), State::SuppressingTaps);

        // A second fling cancel arrives while taps are suppressed.
        m.notify_gesture_fling_cancel_stopped_fling();
        assert_eq!(m.last_action, Action::None);
        assert_eq!(m.state(), State::LastCancelStoppedFling);

        // The TapDown after the second fling cancel is suppressed again.
        m.send_tap_down();
        assert_eq!(m.last_action, Action::TapDownSuppressed);
        assert_eq!(m.state(), State::SuppressingTaps);

        m.send_tap_up();
        assert_eq!(m.last_action, Action::TapUpSuppressed);
        assert_eq!(m.state(), State::SuppressingTaps);
    }

    #[test]
    fn suppressing_taps_drops_out_on_a_second_tap_down() {
        let mut m = Mock::new(enabled_config());
        m.notify_gesture_fling_cancel_stopped_fling();
        m.send_tap_down();
        assert_eq!(m.state(), State::SuppressingTaps);

        // The next tap down ends the suppression without being suppressed.
        m.send_tap_down();
        assert_eq!(m.last_action, Action::TapDownForwarded);
        assert_eq!(m.state(), State::Nothing);
    }
}
