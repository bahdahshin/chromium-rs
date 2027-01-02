// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/arc/input_overlay/touch_id_manager.{h,cc}`.

use std::cell::RefCell;

/// The number of touch IDs. The C++ `kMaxTouchIDs`.
const MAX_TOUCH_IDS: i32 = 32;

thread_local! {
    /// The C++ `GetInstance()` singleton (a `NoDestructor`). Each thread has its
    /// own, so the state is not shared between threads.
    static INSTANCE: RefCell<TouchIdManager> = RefCell::new(TouchIdManager::new());
}

/// Hands out touch IDs from the bits of one integer.
#[derive(Debug)]
pub struct TouchIdManager {
    /// Touch ID bits. If the bit is set, the touch ID is used. Touch IDs are
    /// set from the right bit.
    touch_ids: i32,
}

impl TouchIdManager {
    /// The C++ private constructor. It is used by `with_instance`; tests may call
    /// it for a manager of their own.
    pub fn new() -> Self {
        Self { touch_ids: 0 }
    }

    /// `GetInstance()`: runs `f` with the manager of this thread.
    pub fn with_instance<R>(f: impl FnOnce(&mut TouchIdManager) -> R) -> R {
        INSTANCE.with(|manager| f(&mut manager.borrow_mut()))
    }

    /// `ObtainTouchID()`: returns the minimum non-negative integer that is not
    /// used, and marks it as used.
    ///
    /// # Panics
    ///
    /// Panics if all 32 touch IDs are in use, as the C++ `CHECK` does.
    pub fn obtain_touch_id(&mut self) -> i32 {
        // In this use case, it shouldn't happen that all bits are set.
        assert!(self.touch_ids != -1, "CHECK(touch_ids_ != ~0)");
        let first_unset_pos = (!self.touch_ids).trailing_zeros() as i32;
        self.touch_ids |= 1 << first_unset_pos;
        first_unset_pos
    }

    /// `ReleaseTouchID(touch_id)`: marks the touch ID as not used.
    ///
    /// # Panics
    ///
    /// Panics unless `touch_id` is in `0..32`, as the C++ `CHECK` does.
    pub fn release_touch_id(&mut self, touch_id: i32) {
        assert!(
            (0..MAX_TOUCH_IDS).contains(&touch_id),
            "CHECK(touch_id >= 0 && touch_id < kMaxTouchIDs)"
        );
        self.touch_ids &= !(1 << touch_id);
    }
}

impl Default for TouchIdManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_touch_id_used(manager: &TouchIdManager, touch_id: i32) -> bool {
        if touch_id == 0 && manager.touch_ids == 1 {
            return true;
        }
        manager.touch_ids & (1 << touch_id) != 0
    }

    #[test]
    fn test_id_manage() {
        let mut manager = TouchIdManager::new();
        assert!(!is_touch_id_used(&manager, 0));
        let mut id = manager.obtain_touch_id();
        assert_eq!(0, id);
        assert!(is_touch_id_used(&manager, id));
        assert!(!is_touch_id_used(&manager, 1));

        id = manager.obtain_touch_id();
        assert_eq!(1, id);
        assert!(is_touch_id_used(&manager, id));

        manager.release_touch_id(0);
        assert!(!is_touch_id_used(&manager, 0));

        id = manager.obtain_touch_id();
        assert_eq!(0, id);
        assert!(is_touch_id_used(&manager, id));

        id = manager.obtain_touch_id();
        assert_eq!(2, id);
        assert!(is_touch_id_used(&manager, id));

        id = manager.obtain_touch_id();
        assert_eq!(3, id);
        assert!(is_touch_id_used(&manager, id));

        id = manager.obtain_touch_id();
        assert_eq!(4, id);
        assert!(is_touch_id_used(&manager, id));

        assert_eq!(31, manager.touch_ids);

        manager.release_touch_id(1);
        assert!(!is_touch_id_used(&manager, 1));
        manager.release_touch_id(0);
        assert!(!is_touch_id_used(&manager, 0));
        manager.release_touch_id(2);
        assert!(!is_touch_id_used(&manager, 2));
        manager.release_touch_id(3);
        assert!(!is_touch_id_used(&manager, 3));
        manager.release_touch_id(4);
        assert!(!is_touch_id_used(&manager, 4));
        assert_eq!(0, manager.touch_ids);
    }

    #[test]
    fn obtain_uses_the_lowest_free_bit() {
        let mut manager = TouchIdManager {
            touch_ids: 0b1_1011,
        };
        assert_eq!(2, manager.obtain_touch_id());
        let mut manager = TouchIdManager {
            touch_ids: 0b1111_1111_1111_1111_1111_1111_1111_1110u32 as i32,
        };
        assert_eq!(0, manager.obtain_touch_id());
        assert_eq!(-1, manager.touch_ids);
    }

    #[test]
    #[should_panic]
    fn obtain_panics_when_all_ids_are_used() {
        let mut manager = TouchIdManager { touch_ids: -1 };
        manager.obtain_touch_id();
    }

    #[test]
    #[should_panic]
    fn release_rejects_out_of_range_id() {
        let mut manager = TouchIdManager::new();
        manager.release_touch_id(32);
    }

    #[test]
    fn with_instance_shares_state_within_a_thread() {
        let first = TouchIdManager::with_instance(|m| m.obtain_touch_id());
        let second = TouchIdManager::with_instance(|m| m.obtain_touch_id());
        assert_eq!((0, 1), (first, second));
        TouchIdManager::with_instance(|m| m.release_touch_id(0));
        TouchIdManager::with_instance(|m| m.release_touch_id(1));
    }
}
