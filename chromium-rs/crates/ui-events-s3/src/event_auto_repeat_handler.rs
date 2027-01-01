// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/events/ozone/keyboard/event_auto_repeat_handler.h` and `.cc`: generates
//! the repeated key events of a key that is held down.
//!
//! The C++ posts its timers to the current task runner and cancels them with
//! weak pointers. This port posts them to a [`TaskQueue`]. A timer holds a weak
//! handle to the state, so dropping the handler stops the timers.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::{TimeDelta, TimeTicks};
use ui_events_s1::event_constants::EF_NONE;

use crate::base_event_utils::event_time_for_now;

const REPEAT_DELAY_MS: i64 = 500;
const REPEAT_INTERVAL_MS: i64 = 50;
const INVALID_KEY: u32 = 0;

/// `EventAutoRepeatHandler::Delegate`: the client of the handler.
pub trait Delegate {
    /// Gives the client a chance to flush its input queue, which cancels the
    /// auto repeat keys that may be spurious. Calls `closure` when done.
    fn flush_input(&self, closure: Box<dyn FnOnce()>);

    /// Dispatches a key event.
    #[allow(clippy::too_many_arguments)]
    fn dispatch_key(
        &self,
        key: u32,
        scan_code: u32,
        down: bool,
        repeat: bool,
        timestamp: TimeTicks,
        device_id: i32,
        flags: i32,
    );
}

/// Rebases the repeat timestamps to a base timestamp. A repeat gets the base
/// plus the time since the repeat started. See crbug.com/1499068.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct RebaseTimestamp {
    base_timestamp: TimeTicks,
    start_timestamp: TimeTicks,
}

#[derive(Debug)]
struct State {
    auto_repeat_enabled: bool,
    repeat_key: u32,
    repeat_scan_code: u32,
    repeat_sequence: u32,
    repeat_device_id: i32,
    repeat_delay: TimeDelta,
    repeat_interval: TimeDelta,
    rebase_timestamp: RebaseTimestamp,
}

struct Shared {
    state: RefCell<State>,
    delegate: Rc<dyn Delegate>,
    queue: TaskQueue,
}

/// `ui::EventAutoRepeatHandler`.
pub struct EventAutoRepeatHandler {
    shared: Rc<Shared>,
}

impl EventAutoRepeatHandler {
    /// `EventAutoRepeatHandler(Delegate* delegate)`. The timers run on `queue`.
    pub fn new(delegate: Rc<dyn Delegate>, queue: TaskQueue) -> Self {
        Self {
            shared: Rc::new(Shared {
                state: RefCell::new(State {
                    auto_repeat_enabled: true,
                    repeat_key: INVALID_KEY,
                    repeat_scan_code: 0,
                    repeat_sequence: 0,
                    repeat_device_id: 0,
                    repeat_delay: TimeDelta::from_millis(REPEAT_DELAY_MS),
                    repeat_interval: TimeDelta::from_millis(REPEAT_INTERVAL_MS),
                    rebase_timestamp: RebaseTimestamp::default(),
                }),
                delegate,
                queue,
            }),
        }
    }

    /// `UpdateKeyRepeat()`: starts repeating a key that went down, and stops
    /// repeating on release or when auto repeat is off.
    pub fn update_key_repeat(
        &self,
        key: u32,
        scan_code: u32,
        down: bool,
        suppress_auto_repeat: bool,
        device_id: i32,
        base_timestamp: TimeTicks,
    ) {
        let (enabled, repeat_key) = {
            let state = self.shared.state.borrow();
            (state.auto_repeat_enabled, state.repeat_key)
        };
        if !enabled || suppress_auto_repeat {
            stop_key_repeat(&self.shared);
        } else if key != repeat_key && down {
            start_key_repeat(&self.shared, key, scan_code, device_id, base_timestamp);
        } else if key == repeat_key && !down {
            stop_key_repeat(&self.shared);
        }
    }

    /// `StopKeyRepeat()`.
    pub fn stop_key_repeat(&self) {
        stop_key_repeat(&self.shared);
    }

    /// `IsAutoRepeatEnabled()`.
    pub fn is_auto_repeat_enabled(&self) -> bool {
        self.shared.state.borrow().auto_repeat_enabled
    }

    /// `SetAutoRepeatEnabled()`.
    pub fn set_auto_repeat_enabled(&self, enabled: bool) {
        self.shared.state.borrow_mut().auto_repeat_enabled = enabled;
    }

    /// `SetAutoRepeatRate()`: the delay before the first repeat, and the
    /// interval between the repeats.
    pub fn set_auto_repeat_rate(&self, delay: TimeDelta, interval: TimeDelta) {
        let mut state = self.shared.state.borrow_mut();
        state.repeat_delay = delay;
        state.repeat_interval = interval;
    }

    /// `GetAutoRepeatRate()`: returns the delay and the interval.
    pub fn get_auto_repeat_rate(&self) -> (TimeDelta, TimeDelta) {
        let state = self.shared.state.borrow();
        (state.repeat_delay, state.repeat_interval)
    }
}

/// `StartKeyRepeat()`.
fn start_key_repeat(
    shared: &Rc<Shared>,
    key: u32,
    scan_code: u32,
    device_id: i32,
    base_timestamp: TimeTicks,
) {
    let delay = {
        let mut state = shared.state.borrow_mut();
        state.repeat_key = key;
        state.repeat_scan_code = scan_code;
        state.repeat_device_id = device_id;
        state.rebase_timestamp = RebaseTimestamp {
            base_timestamp,
            start_timestamp: event_time_for_now(),
        };
        state.repeat_sequence = state.repeat_sequence.wrapping_add(1);
        state.repeat_delay
    };
    schedule_key_repeat(shared, delay);
}

/// `StopKeyRepeat()`.
fn stop_key_repeat(shared: &Rc<Shared>) {
    let mut state = shared.state.borrow_mut();
    state.repeat_key = INVALID_KEY;
    state.repeat_scan_code = 0;
    state.rebase_timestamp = RebaseTimestamp::default();
    state.repeat_sequence = state.repeat_sequence.wrapping_add(1);
}

/// `ScheduleKeyRepeat()`: posts a timeout for the current sequence.
fn schedule_key_repeat(shared: &Rc<Shared>, delay: TimeDelta) {
    let sequence = shared.state.borrow().repeat_sequence;
    let weak: Weak<Shared> = Rc::downgrade(shared);
    shared.queue.post_delayed(delay, move || {
        if let Some(shared) = weak.upgrade() {
            on_repeat_timeout(&shared, sequence);
        }
    });
}

/// `OnRepeatTimeout()`: asks the delegate to flush its input, and then commits.
fn on_repeat_timeout(shared: &Rc<Shared>, sequence: u32) {
    if shared.state.borrow().repeat_sequence != sequence {
        return;
    }
    let weak: Weak<Shared> = Rc::downgrade(shared);
    let commit = Box::new(move || {
        if let Some(shared) = weak.upgrade() {
            on_repeat_commit(&shared, sequence);
        }
    });
    shared.delegate.flush_input(commit);
}

/// `OnRepeatCommit()`: dispatches the repeated key and schedules the next one.
fn on_repeat_commit(shared: &Rc<Shared>, sequence: u32) {
    let (key, scan_code, device_id, timestamp) = {
        let state = shared.state.borrow();
        if state.repeat_sequence != sequence {
            return;
        }
        let delta = event_time_for_now() - state.rebase_timestamp.start_timestamp;
        (
            state.repeat_key,
            state.repeat_scan_code,
            state.repeat_device_id,
            state.rebase_timestamp.base_timestamp + delta,
        )
    };

    shared
        .delegate
        .dispatch_key(key, scan_code, true, true, timestamp, device_id, EF_NONE);

    // `ScheduleKeyRepeat(repeat_interval_)` runs after the dispatch in C++, so a
    // rate that the delegate set during the dispatch is the one used.
    let interval = shared.state.borrow().repeat_interval;
    schedule_key_repeat(shared, interval);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// key, scan code, down, repeat, device id.
    type KeyEvent = (u32, u32, bool, bool, i32);

    #[derive(Default)]
    struct Recorder {
        flushes: Cell<u32>,
        keys: RefCell<Vec<KeyEvent>>,
        pending_flush: RefCell<Option<Box<dyn FnOnce()>>>,
    }

    impl Delegate for Recorder {
        fn flush_input(&self, closure: Box<dyn FnOnce()>) {
            self.flushes.set(self.flushes.get() + 1);
            *self.pending_flush.borrow_mut() = Some(closure);
        }

        fn dispatch_key(
            &self,
            key: u32,
            scan_code: u32,
            down: bool,
            repeat: bool,
            _timestamp: TimeTicks,
            device_id: i32,
            flags: i32,
        ) {
            assert_eq!(flags, EF_NONE);
            self.keys
                .borrow_mut()
                .push((key, scan_code, down, repeat, device_id));
        }
    }

    #[test]
    fn repeats_after_the_delay_until_release() {
        let recorder = Rc::new(Recorder::default());
        let queue = TaskQueue::default();
        let handler = EventAutoRepeatHandler::new(recorder.clone(), queue.clone());
        handler.set_auto_repeat_rate(TimeDelta::from_millis(10), TimeDelta::from_millis(5));
        handler.update_key_repeat(30, 4, true, false, 9, TimeTicks::default());

        queue.fast_forward_by(TimeDelta::from_millis(10));
        assert_eq!(recorder.flushes.get(), 1);
        let commit = recorder.pending_flush.borrow_mut().take();
        if let Some(commit) = commit {
            commit();
        }
        assert_eq!(*recorder.keys.borrow(), vec![(30, 4, true, true, 9)]);

        handler.update_key_repeat(30, 4, false, false, 9, TimeTicks::default());
        queue.fast_forward_by(TimeDelta::from_millis(100));
        assert_eq!(recorder.flushes.get(), 1);
    }

    #[test]
    fn disabled_auto_repeat_never_starts() {
        let recorder = Rc::new(Recorder::default());
        let queue = TaskQueue::default();
        let handler = EventAutoRepeatHandler::new(recorder.clone(), queue.clone());
        handler.set_auto_repeat_enabled(false);
        assert!(!handler.is_auto_repeat_enabled());
        handler.update_key_repeat(30, 4, true, false, 9, TimeTicks::default());
        queue.fast_forward_by(TimeDelta::from_secs(5));
        assert_eq!(recorder.flushes.get(), 0);
    }

    #[test]
    fn rate_defaults_and_setters() {
        let recorder = Rc::new(Recorder::default());
        let handler = EventAutoRepeatHandler::new(recorder, TaskQueue::default());
        assert_eq!(
            handler.get_auto_repeat_rate(),
            (
                TimeDelta::from_millis(REPEAT_DELAY_MS),
                TimeDelta::from_millis(REPEAT_INTERVAL_MS)
            )
        );
    }
}
