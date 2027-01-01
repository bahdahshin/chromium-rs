// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/experiences/arc/arc_platform_support.{h,cc}`.
//!
//! The C++ keeps one global pointer to the live `ArcPlatformSupport`. Here the
//! pointer is per thread (`thread_local!`), because the UI objects that use it
//! live on one thread. The registration is a guard: it is released on drop,
//! like the C++ destructor clears the pointer.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// Platform support for ARC (the DLC requirement check).
pub trait ArcPlatformSupport {
    /// Returns true if the ARCVM image should be installed from DLC at run
    /// time: the device is managed and `DeviceFlexArcPreloadEnabled` is on.
    fn is_dlc_enabled(&self) -> bool;

    /// Checks the DLC requirement from the device state and the policies.
    fn check_dlc_requirement(&mut self);
}

thread_local! {
    static INSTANCE: RefCell<Option<Weak<RefCell<dyn ArcPlatformSupport>>>> =
        const { RefCell::new(None) };
}

/// Makes one `ArcPlatformSupport` the instance returned by [`get`]. Dropping
/// the guard clears it.
///
/// # Panics
///
/// Panics if another instance is already registered on this thread, as the
/// C++ `CHECK(!g_arc_platform_support)` does.
#[must_use]
pub struct ArcPlatformSupportGuard {
    support: Weak<RefCell<dyn ArcPlatformSupport>>,
}

impl ArcPlatformSupportGuard {
    /// Registers `support` as the platform support of this thread.
    pub fn register(support: &Rc<RefCell<dyn ArcPlatformSupport>>) -> Self {
        INSTANCE.with(|instance| {
            let mut instance = instance.borrow_mut();
            let already_set = instance.as_ref().is_some_and(|w| w.strong_count() > 0);
            assert!(!already_set, "ArcPlatformSupport is already registered");
            *instance = Some(Rc::downgrade(support));
        });
        Self {
            support: Rc::downgrade(support),
        }
    }
}

impl Drop for ArcPlatformSupportGuard {
    fn drop(&mut self) {
        INSTANCE.with(|instance| {
            let mut instance = instance.borrow_mut();
            let is_this = instance
                .as_ref()
                .is_some_and(|current| Weak::ptr_eq(current, &self.support));
            // The C++ destructor CHECKs that the registered instance is this one.
            assert!(
                is_this,
                "ArcPlatformSupport guard is not the registered instance"
            );
            *instance = None;
        });
    }
}

/// Returns the registered platform support of this thread, if any.
pub fn get() -> Option<Rc<RefCell<dyn ArcPlatformSupport>>> {
    INSTANCE.with(|instance| instance.borrow().as_ref().and_then(Weak::upgrade))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake {
        dlc_enabled: bool,
        checks: u32,
    }

    impl ArcPlatformSupport for Fake {
        fn is_dlc_enabled(&self) -> bool {
            self.dlc_enabled
        }

        fn check_dlc_requirement(&mut self) {
            self.checks += 1;
        }
    }

    #[test]
    fn get_returns_none_without_registration() {
        assert!(get().is_none());
    }

    #[test]
    fn registered_instance_is_returned_until_guard_drops() {
        let fake: Rc<RefCell<dyn ArcPlatformSupport>> = Rc::new(RefCell::new(Fake {
            dlc_enabled: true,
            checks: 0,
        }));
        {
            let _guard = ArcPlatformSupportGuard::register(&fake);
            let support = get().expect("registered");
            assert!(support.borrow().is_dlc_enabled());
            support.borrow_mut().check_dlc_requirement();
        }
        assert!(get().is_none());
    }

    #[test]
    #[should_panic(expected = "already registered")]
    fn second_registration_panics() {
        let first: Rc<RefCell<dyn ArcPlatformSupport>> = Rc::new(RefCell::new(Fake {
            dlc_enabled: false,
            checks: 0,
        }));
        let second: Rc<RefCell<dyn ArcPlatformSupport>> = Rc::new(RefCell::new(Fake {
            dlc_enabled: false,
            checks: 0,
        }));
        let _first_guard = ArcPlatformSupportGuard::register(&first);
        let _second_guard = ArcPlatformSupportGuard::register(&second);
    }
}
