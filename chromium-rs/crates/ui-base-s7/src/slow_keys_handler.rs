// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::SlowKeysHandler`: the Slow Keys accessibility feature. A key that is
//! held down for the delay is accepted; a key that is released before the
//! delay is discarded.
//!
//! The one-shot timers of the C++ class are tasks of a
//! `chromium_base::task::TaskQueue`, and a timer is stopped by cancelling its
//! task. The handler is shared through `Rc`, because a key change callback
//! can call the handler again.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{TimeDelta, TimeTicks};
use ui_events_s3::base_event_utils::event_time_for_now;

/// `kDefaultDelay` of slow_keys_handler.cc.
const DEFAULT_DELAY: TimeDelta = TimeDelta::from_millis(500);
/// `kMaxDelay` of slow_keys_handler.cc. Delays at or above it are ignored.
const MAX_DELAY: TimeDelta = TimeDelta::from_secs(10);

/// `SlowKeysHandler::OnKeyChangeCallback`: called with the new timestamp, which
/// is the input timestamp plus the time that passed since the key went down.
/// The callback may be null, as in C++: then nothing is called.
pub type OnKeyChangeCallback = Box<dyn FnOnce(TimeTicks)>;

/// `SlowKeysHandler::DelayMapKey`. The derived order compares the device
/// first, then the key, as the C++ `<=>` does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct DelayMapKey {
    device_id: i32,
    key: u32,
}

/// `ui::SlowKeysHandler`.
pub struct SlowKeysHandler {
    /// Queue that runs the delay timers.
    queue: TaskQueue,
    /// Weak reference to this handler, for the timers.
    self_weak: Weak<SlowKeysHandler>,
    enabled: Cell<bool>,
    delay: Cell<TimeDelta>,
    /// One timer for each key that is down or was down with a delay that has
    /// not been removed yet. Ordered by key, as the C++ flat map.
    delayed_keys_map: RefCell<BTreeMap<DelayMapKey, TaskId>>,
    /// Set while a key change callback runs, so that the key change it makes
    /// is dispatched.
    processing_delayed_key: Cell<bool>,
}

impl SlowKeysHandler {
    /// `SlowKeysHandler()`: disabled, with the default delay of 500 ms. The
    /// timers run on `queue`.
    pub fn new(queue: TaskQueue) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            queue,
            self_weak: weak.clone(),
            enabled: Cell::new(false),
            delay: Cell::new(DEFAULT_DELAY),
            delayed_keys_map: RefCell::new(BTreeMap::new()),
            processing_delayed_key: Cell::new(false),
        })
    }

    /// `UpdateKeyStateAndShouldDispatch(key, down, timestamp, device_id,
    /// callback)`. Called on every key state change. Returns true when the
    /// caller should dispatch the key event now, and false when the event is
    /// discarded. `callback` runs when the delay has passed and the key is
    /// still down.
    pub fn update_key_state_and_should_dispatch(
        &self,
        key: u32,
        down: bool,
        timestamp: TimeTicks,
        device_id: i32,
        callback: Option<OnKeyChangeCallback>,
    ) -> bool {
        if !self.enabled.get() {
            return true;
        }

        let delay_key = DelayMapKey { device_id, key };
        let old_timer = self.delayed_keys_map.borrow().get(&delay_key).copied();
        let had_timer = old_timer.is_some();
        let pending = old_timer.is_some_and(|id| self.queue.is_pending(id));

        if !down {
            // Stopping the timer drops it, as in C++. The borrow has ended.
            let removed = self.delayed_keys_map.borrow_mut().remove(&delay_key);
            if let Some(id) = removed {
                self.queue.cancel(id);
            }
        }

        if !had_timer && down {
            let weak = self.self_weak.clone();
            let system_timestamp = event_time_for_now();
            let id = self.queue.post_delayed(self.delay.get(), move || {
                if let Some(handler) = weak.upgrade() {
                    handler.on_delay_reached(timestamp, system_timestamp, callback);
                }
            });
            self.delayed_keys_map.borrow_mut().insert(delay_key, id);
            return false;
        }
        if pending && !self.processing_delayed_key.get() {
            return false;
        }
        true
    }

    /// `IsEnabled()`.
    pub fn is_enabled(&self) -> bool {
        self.enabled.get()
    }

    /// `SetEnabled(enabled)`. Disabling clears the pending delayed keys.
    pub fn set_enabled(&self, enabled: bool) {
        if !enabled {
            self.clear();
        }
        self.enabled.set(enabled);
    }

    /// `GetDelay()`.
    pub fn get_delay(&self) -> TimeDelta {
        self.delay.get()
    }

    /// `SetDelay(delay)`. A changed delay clears the pending delayed keys. A
    /// delay that is not positive or is not below ten seconds is ignored.
    pub fn set_delay(&self, delay: TimeDelta) {
        if delay != self.delay.get() {
            self.clear();
        }
        if delay > TimeDelta::ZERO && delay < MAX_DELAY {
            self.delay.set(delay);
        }
    }

    /// `Clear()`: stops all pending delayed keys.
    fn clear(&self) {
        // The timers are taken out before they are cancelled, so that no
        // borrow is held while a task is dropped.
        let timers = std::mem::take(&mut *self.delayed_keys_map.borrow_mut());
        for id in timers.into_values() {
            self.queue.cancel(id);
        }
    }

    /// `OnDelayReached(input_timestamp, system_timestamp, callback)`: runs
    /// the callback with the input time moved forward by the time that passed.
    fn on_delay_reached(
        &self,
        input_timestamp: TimeTicks,
        system_timestamp: TimeTicks,
        callback: Option<OnKeyChangeCallback>,
    ) {
        let Some(callback) = callback else {
            return;
        };

        let delta = event_time_for_now() - system_timestamp;
        let new_timestamp = input_timestamp + delta;

        // The callback may call `update_key_state_and_should_dispatch` again,
        // and `processing_delayed_key` tells that call to dispatch the key.
        // No borrow is held while the callback runs.
        self.processing_delayed_key.set(true);
        callback(new_timestamp);
        self.processing_delayed_key.set(false);
    }
}

impl Drop for SlowKeysHandler {
    /// Stops the pending timers, as the C++ destructor destroys them.
    fn drop(&mut self) {
        self.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ui_events_s3::base_event_utils::set_event_tick_clock_for_testing;

    /// `KEY_A` of linux/input-event-codes.h.
    const KEY_A: u32 = 30;
    /// `KEY_B` of linux/input-event-codes.h.
    const KEY_B: u32 = 48;
    /// `KEY_LEFTCTRL` of linux/input-event-codes.h.
    const KEY_LEFTCTRL: u32 = 29;

    /// `kTestSlowKeysDelay`.
    const TEST_SLOW_KEYS_DELAY: TimeDelta = TimeDelta::from_millis(1000);
    /// `kTestDeviceId`.
    const TEST_DEVICE_ID: i32 = 0;

    /// What the key change callbacks have recorded.
    #[derive(Default)]
    struct Recorder {
        call_args: RefCell<Vec<TimeTicks>>,
        should_dispatch_return_values: RefCell<Vec<bool>>,
    }

    /// `SlowKeysHandlerTest`: the handler runs on a mock-time queue, and the
    /// event clock is that queue.
    struct Fixture {
        queue: TaskQueue,
        handler: Rc<SlowKeysHandler>,
        recorder: Rc<Recorder>,
    }

    impl Fixture {
        /// `SetUp()`.
        fn new() -> Self {
            let queue = TaskQueue::default();
            set_event_tick_clock_for_testing(Some(Rc::new(queue.clone())));
            let handler = SlowKeysHandler::new(queue.clone());
            handler.set_enabled(true);
            handler.set_delay(TEST_SLOW_KEYS_DELAY);
            Self {
                queue,
                handler,
                recorder: Rc::new(Recorder::default()),
            }
        }

        /// `FastForwardByDelayMultiplier(multiplier)`. The multiplication is in
        /// float, as `base::TimeDelta * float` is in C++.
        fn fast_forward_by_delay_multiplier(&self, multiplier: f32) {
            let delta = (TEST_SLOW_KEYS_DELAY.in_micros() as f32 * multiplier) as i64;
            self.queue.fast_forward_by(TimeDelta::from_micros(delta));
        }

        fn fast_forward_within_delay(&self) {
            self.fast_forward_by_delay_multiplier(0.1);
        }

        fn fast_forward_past_delay(&self) {
            self.fast_forward_by_delay_multiplier(1.5);
        }

        /// `UpdateKeyStateAndShouldDispatch(key, down, device_id, timestamp)`
        /// of the fixture.
        fn update(&self, key: u32, down: bool, device_id: i32, timestamp: TimeTicks) -> bool {
            update_key(
                &self.handler,
                &self.recorder,
                key,
                down,
                device_id,
                timestamp,
            )
        }

        fn call_args(&self) -> Vec<TimeTicks> {
            self.recorder.call_args.borrow().clone()
        }

        fn should_dispatch_return_values(&self) -> Vec<bool> {
            self.recorder.should_dispatch_return_values.borrow().clone()
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            set_event_tick_clock_for_testing(None);
        }
    }

    /// `UpdateKeyStateAndShouldDispatch` of the fixture: the callback records
    /// its timestamp and then makes the same key change again.
    fn update_key(
        handler: &Rc<SlowKeysHandler>,
        recorder: &Rc<Recorder>,
        key: u32,
        down: bool,
        device_id: i32,
        timestamp: TimeTicks,
    ) -> bool {
        let callback = make_on_key_change_callback(handler, recorder, key, down, device_id);
        handler.update_key_state_and_should_dispatch(
            key,
            down,
            timestamp,
            device_id,
            Some(callback),
        )
    }

    /// `MakeOnKeyChangeCallback(key, down, device_id)`.
    fn make_on_key_change_callback(
        handler: &Rc<SlowKeysHandler>,
        recorder: &Rc<Recorder>,
        key: u32,
        down: bool,
        device_id: i32,
    ) -> OnKeyChangeCallback {
        let handler = Rc::downgrade(handler);
        let recorder = Rc::clone(recorder);
        Box::new(move |timestamp| {
            recorder.call_args.borrow_mut().push(timestamp);
            let Some(handler) = handler.upgrade() else {
                return;
            };
            // The value is computed before it is recorded, since the nested
            // call may record values too.
            let dispatch = update_key(&handler, &recorder, key, down, device_id, timestamp);
            recorder
                .should_dispatch_return_values
                .borrow_mut()
                .push(dispatch);
        })
    }

    #[test]
    fn set_enabled_test() {
        let f = Fixture::new();
        f.handler.set_enabled(true);
        assert!(f.handler.is_enabled());
        f.handler.set_enabled(false);
        assert!(!f.handler.is_enabled());
    }

    #[test]
    fn set_delay_test() {
        let f = Fixture::new();
        let delay = TimeDelta::from_millis(456);
        f.handler.set_delay(delay);
        assert_eq!(f.handler.get_delay(), delay);
    }

    #[test]
    fn set_negative_delay() {
        let f = Fixture::new();
        assert_eq!(f.handler.get_delay(), TEST_SLOW_KEYS_DELAY);
        f.handler.set_delay(TimeDelta::from_millis(-345));
        assert_eq!(f.handler.get_delay(), TEST_SLOW_KEYS_DELAY);
    }

    #[test]
    fn set_large_delay() {
        let f = Fixture::new();
        assert_eq!(f.handler.get_delay(), TEST_SLOW_KEYS_DELAY);
        f.handler.set_delay(TimeDelta::from_minutes(10));
        assert_eq!(f.handler.get_delay(), TEST_SLOW_KEYS_DELAY);
    }

    #[test]
    fn always_dispatch_when_disabled() {
        let f = Fixture::new();
        f.handler.set_enabled(false);
        assert!(f.update(KEY_A, true, TEST_DEVICE_ID, event_time_for_now()));
        assert_eq!(f.call_args().len(), 0);
        f.fast_forward_past_delay();
        assert_eq!(f.call_args().len(), 0);
    }

    #[test]
    fn key_released_before_delay_discarded() {
        let f = Fixture::new();
        assert!(!f.update(KEY_A, true, TEST_DEVICE_ID, event_time_for_now()));
        assert_eq!(f.call_args().len(), 0);
        f.fast_forward_within_delay();
        assert_eq!(f.call_args().len(), 0);
        assert!(!f.update(KEY_A, false, TEST_DEVICE_ID, event_time_for_now()));
        assert_eq!(f.call_args().len(), 0);
        f.fast_forward_past_delay();
        assert_eq!(f.call_args().len(), 0);
    }

    #[test]
    fn key_held_past_delay_accepted() {
        let f = Fixture::new();
        let original_timestamp = event_time_for_now();
        assert!(!f.update(KEY_A, true, TEST_DEVICE_ID, original_timestamp));
        assert_eq!(f.call_args().len(), 0);
        f.fast_forward_past_delay();
        assert_eq!(
            f.call_args(),
            vec![original_timestamp + TEST_SLOW_KEYS_DELAY]
        );
        assert_eq!(f.should_dispatch_return_values(), vec![true]);
        assert!(f.update(KEY_A, false, TEST_DEVICE_ID, event_time_for_now()));
        assert_eq!(f.call_args().len(), 1);
        f.fast_forward_past_delay();
        assert_eq!(f.call_args().len(), 1);
    }

    #[test]
    fn modifier_key() {
        let f = Fixture::new();
        let original_timestamp = event_time_for_now();
        assert!(!f.update(KEY_LEFTCTRL, true, TEST_DEVICE_ID, original_timestamp));
        assert_eq!(f.call_args().len(), 0);
        f.fast_forward_past_delay();
        assert_eq!(
            f.call_args(),
            vec![original_timestamp + TEST_SLOW_KEYS_DELAY]
        );
        assert_eq!(f.should_dispatch_return_values(), vec![true]);
        assert!(f.update(KEY_LEFTCTRL, false, TEST_DEVICE_ID, event_time_for_now()));
        assert_eq!(f.call_args().len(), 1);
        f.fast_forward_past_delay();
        assert_eq!(f.call_args().len(), 1);
    }

    #[test]
    fn different_keys_have_independent_delays() {
        let f = Fixture::new();

        // t = 0.0, KEY_A delay ends at 1.0.
        let key_a_down_timestamp = event_time_for_now();
        assert!(!f.update(KEY_A, true, TEST_DEVICE_ID, key_a_down_timestamp));
        assert_eq!(f.call_args().len(), 0);

        // t = 0.7, KEY_B delay ends at 1.7.
        f.fast_forward_by_delay_multiplier(0.7);
        let key_b_down_timestamp = event_time_for_now();
        assert!(!f.update(KEY_B, true, TEST_DEVICE_ID, key_b_down_timestamp));
        assert_eq!(f.call_args().len(), 0);

        // t = 1.3.
        f.fast_forward_by_delay_multiplier(0.6);
        assert_eq!(
            f.call_args(),
            vec![key_a_down_timestamp + TEST_SLOW_KEYS_DELAY]
        );
        assert_eq!(f.should_dispatch_return_values(), vec![true]);

        // t = 1.8.
        f.fast_forward_by_delay_multiplier(0.5);
        assert_eq!(
            f.call_args(),
            vec![
                key_a_down_timestamp + TEST_SLOW_KEYS_DELAY,
                key_b_down_timestamp + TEST_SLOW_KEYS_DELAY
            ]
        );
        assert_eq!(f.should_dispatch_return_values(), vec![true, true]);

        // Key ups get dispatched without any additional key change calls.
        f.fast_forward_past_delay();
        assert!(f.update(KEY_A, false, TEST_DEVICE_ID, event_time_for_now()));
        assert_eq!(f.call_args().len(), 2);
        assert!(f.update(KEY_B, false, TEST_DEVICE_ID, event_time_for_now()));
        assert_eq!(f.call_args().len(), 2);
        f.fast_forward_past_delay();
        assert_eq!(f.call_args().len(), 2);
    }

    #[test]
    fn different_devices_have_independent_delays() {
        let f = Fixture::new();
        let device_id_1 = 1;
        let device_id_2 = 2;

        // t = 0.0, device 1 delay ends at 1.0.
        let device_1_down_timestamp = event_time_for_now();
        assert!(!f.update(KEY_A, true, device_id_1, device_1_down_timestamp));
        assert_eq!(f.call_args().len(), 0);

        // t = 0.7, device 2 delay ends at 1.7.
        f.fast_forward_by_delay_multiplier(0.7);
        let device_2_down_timestamp = event_time_for_now();
        assert!(!f.update(KEY_A, true, device_id_2, device_2_down_timestamp));
        assert_eq!(f.call_args().len(), 0);

        // t = 1.3.
        f.fast_forward_by_delay_multiplier(0.6);
        assert_eq!(
            f.call_args(),
            vec![device_1_down_timestamp + TEST_SLOW_KEYS_DELAY]
        );
        assert_eq!(f.should_dispatch_return_values(), vec![true]);

        // t = 1.8.
        f.fast_forward_by_delay_multiplier(0.5);
        assert_eq!(
            f.call_args(),
            vec![
                device_1_down_timestamp + TEST_SLOW_KEYS_DELAY,
                device_2_down_timestamp + TEST_SLOW_KEYS_DELAY
            ]
        );
        assert_eq!(f.should_dispatch_return_values(), vec![true, true]);

        // Key ups get dispatched without any additional key change calls.
        f.fast_forward_past_delay();
        assert!(f.update(KEY_A, false, device_id_1, event_time_for_now()));
        assert_eq!(f.call_args().len(), 2);
        assert!(f.update(KEY_A, false, device_id_2, event_time_for_now()));
        assert_eq!(f.call_args().len(), 2);
        f.fast_forward_past_delay();
        assert_eq!(f.call_args().len(), 2);
    }

    #[test]
    fn extra_key_presses_before_delay_discarded() {
        let f = Fixture::new();
        let original_timestamp = event_time_for_now();
        assert!(!f.update(KEY_A, true, TEST_DEVICE_ID, original_timestamp));
        assert_eq!(f.call_args().len(), 0);

        // Extra key press.
        f.fast_forward_within_delay();
        assert!(!f.update(KEY_A, true, TEST_DEVICE_ID, event_time_for_now()));
        assert_eq!(f.call_args().len(), 0);

        f.fast_forward_past_delay();
        assert_eq!(
            f.call_args(),
            vec![original_timestamp + TEST_SLOW_KEYS_DELAY]
        );
        assert_eq!(f.should_dispatch_return_values(), vec![true]);

        f.fast_forward_past_delay();
        assert_eq!(f.call_args().len(), 1);
    }

    /// This can happen when slow keys is enabled while a key is held down, and
    /// then released.
    #[test]
    fn key_up_without_key_down() {
        let f = Fixture::new();
        let original_timestamp = event_time_for_now();
        assert!(f.update(KEY_A, false, TEST_DEVICE_ID, original_timestamp));
        assert_eq!(f.call_args().len(), 0);
        f.fast_forward_past_delay();
        assert_eq!(f.call_args().len(), 0);
    }

    #[test]
    fn delayed_keys_cleared_when_disabling() {
        let f = Fixture::new();
        assert!(!f.update(KEY_A, true, TEST_DEVICE_ID, event_time_for_now()));
        assert_eq!(f.call_args().len(), 0);
        f.handler.set_enabled(false);
        f.fast_forward_past_delay();
        assert_eq!(f.call_args().len(), 0);
    }

    #[test]
    fn delayed_keys_cleared_when_changing_delay() {
        let f = Fixture::new();
        assert!(!f.update(KEY_A, true, TEST_DEVICE_ID, event_time_for_now()));
        assert_eq!(f.call_args().len(), 0);
        f.handler
            .set_delay(f.handler.get_delay() + TimeDelta::from_millis(10));
        f.fast_forward_past_delay();
        assert_eq!(f.call_args().len(), 0);
    }
}
