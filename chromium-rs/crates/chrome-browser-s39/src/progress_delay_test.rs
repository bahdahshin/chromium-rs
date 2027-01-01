// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `progress_delay.rs`, ported from `progress_delay_unittest.cc`.
//! The task environment uses the mock time of the [`TaskQueue`].

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;

use crate::progress_delay::ProgressDelay;

#[test]
fn progress_steps() {
    let queue = TaskQueue::default();
    let current_progress = Rc::new(Cell::new(0.0));
    let completed = Rc::new(Cell::new(false));

    let delay = ProgressDelay::new(TimeDelta::from_secs(1), 10, queue.clone(), false);
    delay.start({
        let current_progress = Rc::clone(&current_progress);
        let completed = Rc::clone(&completed);
        move |progress: Option<f64>| match progress {
            Some(progress) => current_progress.set(progress),
            None => completed.set(true),
        }
    });

    // Initially no movement.
    assert_eq!(0.0, current_progress.get());
    assert!(!completed.get());

    // Advance time to take a step.
    queue.fast_forward_by(TimeDelta::from_millis(100));
    assert!((0.1 - current_progress.get()).abs() <= f64::EPSILON * 4.0);
    assert!(!completed.get());

    // Advance to complete.
    queue.fast_forward_by(TimeDelta::from_millis(900));
    assert!((1.0 - current_progress.get()).abs() <= f64::EPSILON * 4.0);
    assert!(completed.get());
}

/// The test type switch gives a zero delay: both calls happen at once.
#[test]
fn test_type_has_no_delay() {
    let queue = TaskQueue::default();
    let calls = Rc::new(RefCell::new(Vec::new()));
    let delay = ProgressDelay::new(TimeDelta::from_secs(1), 10, queue.clone(), true);
    delay.start({
        let calls = Rc::clone(&calls);
        move |progress: Option<f64>| calls.borrow_mut().push(progress)
    });
    assert_eq!(*calls.borrow(), vec![Some(1.0), None]);
    assert_eq!(queue.pending_count(), 0);
}

/// Destroying the delay stops its timer, so no more steps are reported.
#[test]
fn destroying_the_delay_stops_the_timer() {
    let queue = TaskQueue::default();
    let steps = Rc::new(Cell::new(0));
    let delay = ProgressDelay::new(TimeDelta::from_secs(1), 10, queue.clone(), false);
    delay.start({
        let steps = Rc::clone(&steps);
        move |_: Option<f64>| steps.set(steps.get() + 1)
    });
    queue.fast_forward_by(TimeDelta::from_millis(250));
    assert_eq!(steps.get(), 2);
    drop(delay);
    queue.fast_forward_by(TimeDelta::from_secs(2));
    assert_eq!(steps.get(), 2);
}
