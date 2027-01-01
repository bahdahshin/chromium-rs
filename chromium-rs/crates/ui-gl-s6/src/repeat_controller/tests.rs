// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/views/repeat_controller_unittest.cc`. The mock time of the C++
//! task environment is the [`TaskQueue`] of this file.

use std::cell::Cell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;

use super::*;

/// Short wait that must be below both the initial and the repeating wait.
const SHORT_WAIT: TimeDelta = TimeDelta::from_millis(10);

struct Fixture {
    task_environment: TaskQueue,
    times_called: Rc<Cell<i32>>,
    repeat_controller: RepeatController,
}

impl Fixture {
    fn new() -> Self {
        // Ensures that the callback hasn't fired at initialization.
        let task_environment = TaskQueue::default();
        let times_called = Rc::new(Cell::new(0));
        let counter = times_called.clone();
        let repeat_controller = RepeatController::new(
            move || counter.set(counter.get() + 1),
            task_environment.clone(),
        );
        assert_eq!(0, times_called.get());
        Self {
            task_environment,
            times_called,
            repeat_controller,
        }
    }

    fn times_called(&self) -> i32 {
        self.times_called.get()
    }

    fn advance_time(&self, time_delta: TimeDelta) {
        self.task_environment.fast_forward_by(time_delta);
    }
}

// The C++ test has static_asserts that SHORT_WAIT is below both waits.
const _: () =
    assert!(SHORT_WAIT.in_micros() < RepeatController::get_initial_wait_for_testing().in_micros());
const _: () = assert!(
    SHORT_WAIT.in_micros() < RepeatController::get_repeating_wait_for_testing().in_micros()
);

#[test]
fn start_stop() {
    let fixture = Fixture::new();
    fixture.repeat_controller.start();
    fixture.repeat_controller.stop();
    assert_eq!(0, fixture.times_called());
}

#[test]
fn start_short_wait() {
    let fixture = Fixture::new();
    fixture.repeat_controller.start();
    fixture.advance_time(RepeatController::get_initial_wait_for_testing() - SHORT_WAIT);
    assert_eq!(0, fixture.times_called());
    fixture.repeat_controller.stop();
}

#[test]
fn start_initial_wait() {
    let fixture = Fixture::new();
    fixture.repeat_controller.start();
    fixture.advance_time(
        RepeatController::get_initial_wait_for_testing()
            + RepeatController::get_repeating_wait_for_testing()
            - SHORT_WAIT,
    );
    assert_eq!(1, fixture.times_called());
    fixture.repeat_controller.stop();
}

#[test]
fn start_longer_wait() {
    const EXPECTED_CALLBACKS: i32 = 34;
    let fixture = Fixture::new();
    fixture.repeat_controller.start();
    fixture.advance_time(
        RepeatController::get_initial_wait_for_testing()
            + TimeDelta::from_micros(
                RepeatController::get_repeating_wait_for_testing().in_micros()
                    * i64::from(EXPECTED_CALLBACKS - 1),
            )
            + SHORT_WAIT,
    );
    assert_eq!(EXPECTED_CALLBACKS, fixture.times_called());
    fixture.repeat_controller.stop();
}

#[test]
fn no_callbacks_after_stop() {
    const EXPECTED_CALLBACKS: i32 = 34;
    let fixture = Fixture::new();
    fixture.repeat_controller.start();
    fixture.advance_time(
        RepeatController::get_initial_wait_for_testing()
            + TimeDelta::from_micros(
                RepeatController::get_repeating_wait_for_testing().in_micros()
                    * i64::from(EXPECTED_CALLBACKS - 1),
            )
            + SHORT_WAIT,
    );
    fixture.repeat_controller.stop();
    fixture.advance_time(
        RepeatController::get_initial_wait_for_testing()
            + RepeatController::get_repeating_wait_for_testing(),
    );
    assert_eq!(EXPECTED_CALLBACKS, fixture.times_called());
}

/// Not in the C++ tests: the timer is pending between `start` and the first
/// callback, and it is not after `stop` or after the controller is dropped.
#[test]
fn timer_is_running_until_stopped() {
    let fixture = Fixture::new();
    assert!(!fixture.repeat_controller.timer_is_running_for_testing());
    fixture.repeat_controller.start();
    assert!(fixture.repeat_controller.timer_is_running_for_testing());
    fixture.repeat_controller.stop();
    assert!(!fixture.repeat_controller.timer_is_running_for_testing());
}
