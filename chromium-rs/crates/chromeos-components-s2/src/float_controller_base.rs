// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ui/frame/multitask_menu/float_controller_base.h` and
//! `.cc`.
//!
//! `aura::Window` is not in the source tree, so a window is passed as
//! `&dyn Any`. The C++ singleton is per thread here, and holds a `Weak`.

use std::any::Any;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// `chromeos::FloatStartLocation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FloatStartLocation {
    BottomRight,
    BottomLeft,
}

/// `chromeos::FloatControllerBase`: the pure virtual methods.
pub trait FloatControllerBase {
    /// Floats `window`.
    fn set_float(&self, window: &dyn Any, float_start_location: FloatStartLocation);
    /// Unfloats `window`.
    fn unset_float(&self, window: &dyn Any);
}

thread_local! {
    /// `g_instance` of the C++ file.
    static INSTANCE: RefCell<Option<Weak<dyn FloatControllerBase>>> = const { RefCell::new(None) };
}

/// `FloatControllerBase::Get()`.
pub fn get() -> Option<Rc<dyn FloatControllerBase>> {
    INSTANCE.with(|instance| instance.borrow().as_ref().and_then(Weak::upgrade))
}

/// Makes a controller the instance that [`get`] returns, as the C++
/// constructor does. Dropping the guard ends it, as the C++ destructor does.
pub struct FloatControllerBaseRegistration {
    controller: Weak<dyn FloatControllerBase>,
}

impl FloatControllerBaseRegistration {
    pub fn new(controller: &Rc<dyn FloatControllerBase>) -> Self {
        INSTANCE.with(|instance| {
            debug_assert!(
                instance.borrow().is_none(),
                "a controller is already registered"
            );
            *instance.borrow_mut() = Some(Rc::downgrade(controller));
        });
        Self {
            controller: Rc::downgrade(controller),
        }
    }
}

impl Drop for FloatControllerBaseRegistration {
    fn drop(&mut self) {
        INSTANCE.with(|instance| {
            let is_this = instance
                .borrow()
                .as_ref()
                .is_some_and(|current| std::rc::Weak::ptr_eq(current, &self.controller));
            debug_assert!(is_this, "the registered controller is not this one");
            *instance.borrow_mut() = None;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[derive(Default)]
    struct FakeFloat {
        floated: Cell<u32>,
        unfloated: Cell<u32>,
    }

    impl FloatControllerBase for FakeFloat {
        fn set_float(&self, _window: &dyn Any, _location: FloatStartLocation) {
            self.floated.set(self.floated.get() + 1);
        }
        fn unset_float(&self, _window: &dyn Any) {
            self.unfloated.set(self.unfloated.get() + 1);
        }
    }

    #[test]
    fn registration_makes_the_controller_current() {
        assert!(get().is_none());
        let fake = Rc::new(FakeFloat::default());
        let controller: Rc<dyn FloatControllerBase> = fake.clone();
        {
            let _registration = FloatControllerBaseRegistration::new(&controller);
            let window: Rc<dyn Any> = Rc::new(0_u8);
            if let Some(current) = get() {
                current.set_float(window.as_ref(), FloatStartLocation::BottomLeft);
                current.unset_float(window.as_ref());
            }
        }
        assert!(get().is_none());
        assert_eq!(fake.floated.get(), 1);
        assert_eq!(fake.unfloated.get(), 1);
    }
}
