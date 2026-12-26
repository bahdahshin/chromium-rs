// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/x11_character_injector.h` and `.cc`.
//!
//! The injector queues Unicode code points and types each one with a key code
//! that is mapped to it on the X server. Key codes are reused in least recently
//! used order, and a key code may be remapped only after its mapping has been
//! unused for 200 ms.
//!
//! The C++ `base::OneShotTimer` is a task of the sequence's `TaskQueue` here:
//! the timer is kept as a [`TaskId`] and cancelled when the injector is dropped.
//! The injector is not `Send`, like the C++ `ThreadChecker` requires.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use remoting_host_s7::linux::x11_keyboard::X11Keyboard;

/// `kMappingExpireDuration` in the C++ file.
const MAPPING_EXPIRE_DURATION: TimeDelta = TimeDelta::from_millis(200);

/// `X11CharacterInjector::KeyInfo`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct KeyInfo {
    keycode: u32,
    /// Null when the key code has never been mapped.
    expire_at: TimeTicks,
}

/// `X11CharacterInjector::MapResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MapResult {
    success: bool,
    keycode: u32,
    modifiers: u32,
    /// If `success` is false and this is not zero, the caller may retry after
    /// this delay.
    retry_after: TimeDelta,
}

/// The state that the injection task and the injector share.
struct Shared<K: X11Keyboard> {
    keyboard: K,
    queue: TaskQueue,
    characters_queue: VecDeque<u32>,
    /// The pending injection task, or `None` when the C++ timer is not running.
    injection_timer: Option<TaskId>,
    /// Sorted by ascending expiration time.
    available_keycodes: Vec<KeyInfo>,
}

impl<K: X11Keyboard> Shared<K> {
    fn map_character(&mut self, now: TimeTicks, code_point: u32) -> MapResult {
        let mut result = MapResult {
            success: false,
            keycode: 0,
            modifiers: 0,
            retry_after: TimeDelta::ZERO,
        };
        if let Some((keycode, modifiers)) = self.keyboard.find_keycode(code_point) {
            result.keycode = keycode;
            result.modifiers = modifiers;
            if let Some(position) = self
                .available_keycodes
                .iter()
                .position(|info| info.keycode == keycode)
            {
                self.reset_key_info_expiration_time(now, position);
            }
            result.success = true;
            return result;
        }
        let Some(front) = self.available_keycodes.first().copied() else {
            return result;
        };
        if front.expire_at > now {
            result.retry_after = front.expire_at - now;
            return result;
        }
        if !self.keyboard.change_key_mapping(front.keycode, code_point) {
            return result;
        }
        result.success = true;
        result.keycode = front.keycode;
        // Modifiers can always be 0 since `code_point` is mapped to both upper
        // and lower case.
        self.reset_key_info_expiration_time(now, 0);
        self.keyboard.sync();
        result
    }

    /// Moves the key info at `position` to the back, with a new expiration time.
    fn reset_key_info_expiration_time(&mut self, now: TimeTicks, position: usize) {
        let mut info = self.available_keycodes.remove(position);
        info.expire_at = now + MAPPING_EXPIRE_DURATION;
        self.available_keycodes.push(info);
    }

    /// Types the queued characters. Returns the delay after which the rest must
    /// be retried, if any. Flushes the keyboard in every case.
    fn do_inject_queued(&mut self) -> Option<TimeDelta> {
        let queue = self.queue.clone();
        let mut retry = None;
        while let Some(&code_point) = self.characters_queue.front() {
            let result = self.map_character(queue.now_ticks(), code_point);
            if !result.success {
                if result.retry_after == TimeDelta::ZERO {
                    self.characters_queue.pop_front();
                    continue;
                }
                retry = Some(result.retry_after);
                break;
            }
            self.keyboard.press_key(result.keycode, result.modifiers);
            self.characters_queue.pop_front();
        }
        self.keyboard.flush();
        retry
    }
}

/// Schedules a task to run `DoInject` after `delay`, if no such task is
/// scheduled already.
fn schedule<K: X11Keyboard + 'static>(this: &Rc<RefCell<Shared<K>>>, delay: TimeDelta) {
    let mut shared = this.borrow_mut();
    if shared.injection_timer.is_some() {
        return;
    }
    let weak: Weak<RefCell<Shared<K>>> = Rc::downgrade(this);
    let id = shared.queue.post_delayed(delay, move || {
        if let Some(this) = weak.upgrade() {
            // The C++ timer is no longer running while `DoInject` runs.
            this.borrow_mut().injection_timer = None;
            do_inject(&this);
        }
    });
    shared.injection_timer = Some(id);
}

fn do_inject<K: X11Keyboard + 'static>(this: &Rc<RefCell<Shared<K>>>) {
    let retry = this.borrow_mut().do_inject_queued();
    if let Some(delay) = retry {
        schedule(this, delay);
    }
}

/// Injects Unicode characters into the X server by typing key codes that are
/// mapped to them.
pub struct X11CharacterInjector<K: X11Keyboard + 'static> {
    shared: Rc<RefCell<Shared<K>>>,
}

impl<K: X11Keyboard + 'static> X11CharacterInjector<K> {
    /// `keyboard` is owned by the injector. `queue` runs the injection task and
    /// gives the time; the C++ code uses the current sequence for both.
    pub fn new(mut keyboard: K, queue: TaskQueue) -> Self {
        let available_keycodes = keyboard
            .get_unused_keycodes()
            .into_iter()
            .map(|keycode| KeyInfo {
                keycode,
                expire_at: TimeTicks::default(),
            })
            .collect();
        Self {
            shared: Rc::new(RefCell::new(Shared {
                keyboard,
                queue,
                characters_queue: VecDeque::new(),
                injection_timer: None,
                available_keycodes,
            })),
        }
    }

    /// Queues `code_point` to be typed.
    pub fn inject(&mut self, code_point: u32) {
        self.shared
            .borrow_mut()
            .characters_queue
            .push_back(code_point);
        schedule(&self.shared, TimeDelta::ZERO);
    }
}

impl<K: X11Keyboard + 'static> Drop for X11CharacterInjector<K> {
    fn drop(&mut self) {
        let mut shared = self.shared.borrow_mut();
        // Clear all used key mappings.
        let used: Vec<u32> = shared
            .available_keycodes
            .iter()
            .filter(|info| !info.expire_at.is_null())
            .map(|info| info.keycode)
            .collect();
        for keycode in used {
            shared.keyboard.change_key_mapping(keycode, 0);
        }
        shared.keyboard.sync();
        if let Some(id) = shared.injection_timer.take() {
            shared.queue.cancel(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, VecDeque};

    use chromium_base::time::{Clock, TimeDelta, TimeTicks};

    use super::*;

    /// `kKeycodeReuseDuration` in the C++ unit test.
    const KEYCODE_REUSE_DURATION: TimeDelta = TimeDelta::from_millis(100);

    #[derive(Clone, Copy, Default)]
    struct MappingInfo {
        code_point: u32,
        reusable_at: TimeTicks,
    }

    /// The state of `FakeX11Keyboard`, shared with the test that checks it.
    struct FakeState {
        /// Sorted by key code. The C++ uses an unordered map, so its order of
        /// `GetUnusedKeycodes` is unspecified.
        keycode_mapping: BTreeMap<u32, MappingInfo>,
        expected_code_point_sequence: VecDeque<u32>,
        clock: TaskQueue,
    }

    /// `FakeX11Keyboard`: a simulated keyboard that checks the sequence of
    /// typed characters and that a mapping is not changed too early.
    struct FakeX11Keyboard {
        state: Rc<RefCell<FakeState>>,
    }

    impl X11Keyboard for FakeX11Keyboard {
        fn get_unused_keycodes(&mut self) -> Vec<u32> {
            self.state
                .borrow()
                .keycode_mapping
                .iter()
                .filter(|(_, info)| info.code_point == 0)
                .map(|(keycode, _)| *keycode)
                .collect()
        }

        fn press_key(&mut self, keycode: u32, _modifiers: u32) {
            let mut state = self.state.borrow_mut();
            let expected = state
                .expected_code_point_sequence
                .pop_front()
                .expect("a key was pressed without an expectation");
            let now = state.clock.now_ticks();
            let info = state
                .keycode_mapping
                .get_mut(&keycode)
                .expect("the key code is not known");
            assert_eq!(info.code_point, expected);
            info.reusable_at = now + KEYCODE_REUSE_DURATION;
        }

        fn find_keycode(&mut self, code_point: u32) -> Option<(u32, u32)> {
            self.state
                .borrow()
                .keycode_mapping
                .iter()
                .find(|(_, info)| info.code_point == code_point)
                .map(|(keycode, _)| (*keycode, 0))
        }

        fn change_key_mapping(&mut self, keycode: u32, code_point: u32) -> bool {
            let mut state = self.state.borrow_mut();
            let now = state.clock.now_ticks();
            let info = state.keycode_mapping.entry(keycode).or_default();
            info.code_point = code_point;
            if code_point != 0 {
                assert!(
                    info.reusable_at <= now,
                    "Attempted to reuse a keycode in less than {KEYCODE_REUSE_DURATION:?}"
                );
                info.reusable_at = now + KEYCODE_REUSE_DURATION;
            } else {
                info.reusable_at = TimeTicks::default();
            }
            true
        }

        fn flush(&mut self) {}

        fn sync(&mut self) {}
    }

    struct Fixture {
        queue: TaskQueue,
        fake: Rc<RefCell<FakeState>>,
        injector: Option<X11CharacterInjector<FakeX11Keyboard>>,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let keycodes = [55, 54, 53, 52, 51];
            let fake = Rc::new(RefCell::new(FakeState {
                keycode_mapping: keycodes
                    .iter()
                    .map(|keycode| (*keycode, MappingInfo::default()))
                    .collect(),
                expected_code_point_sequence: VecDeque::new(),
                clock: queue.clone(),
            }));
            let injector = X11CharacterInjector::new(
                FakeX11Keyboard {
                    state: fake.clone(),
                },
                queue.clone(),
            );
            Self {
                queue,
                fake,
                injector: Some(injector),
            }
        }

        /// Injects the characters, verifies that they are typed in order, and
        /// runs the task queue until all of them are typed.
        fn inject_and_run(&mut self, code_points: &[u32]) {
            let injector = self.injector.as_mut().expect("the injector is alive");
            for &code_point in code_points {
                injector.inject(code_point);
            }
            self.fake
                .borrow_mut()
                .expected_code_point_sequence
                .extend(code_points.iter().copied());
            for _ in 0..100_000 {
                self.queue.run_until_idle();
                if self.fake.borrow().expected_code_point_sequence.is_empty() {
                    return;
                }
                self.queue.fast_forward_by(TimeDelta::from_millis(1));
            }
            panic!("the characters were not typed");
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            // Destroying the injector clears its mappings. The fake keyboard
            // then checks that nothing is left.
            self.injector = None;
            let state = self.fake.borrow();
            assert!(state.expected_code_point_sequence.is_empty());
            for info in state.keycode_mapping.values() {
                assert_eq!(info.code_point, 0);
            }
        }
    }

    #[test]
    fn test_no_mapping_no_expectation() {
        let _fixture = Fixture::new();
    }

    #[test]
    fn test_type_one_character() {
        let mut fixture = Fixture::new();
        fixture.inject_and_run(&[123]);
    }

    #[test]
    fn test_map_characters_until_full() {
        let mut fixture = Fixture::new();
        fixture.inject_and_run(&[1, 2, 3, 4, 5]);
    }

    #[test]
    fn test_map_one_character_when_full() {
        let mut fixture = Fixture::new();
        fixture.inject_and_run(&[1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn test_reuse_mapped_character_once() {
        let mut fixture = Fixture::new();
        fixture.inject_and_run(&[1, 2, 3, 4, 5]);
        fixture.inject_and_run(&[1, 6]);
    }

    #[test]
    fn test_reuse_all_mapped_characters_in_changed_order() {
        let mut fixture = Fixture::new();
        fixture.inject_and_run(&[1, 2, 3, 4, 5]);
        fixture.inject_and_run(&[2, 4, 5, 1, 3]);
        fixture.inject_and_run(&[31, 32, 33, 34, 35]);
    }
}
