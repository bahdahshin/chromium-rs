// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/message_center_ash.h` and `.cc`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;

/// Observes the quiet mode of the notifications.
pub trait MessageCenterAshObserver {
    /// Called when the quiet mode changes.
    fn on_quiet_mode_changed(&self, in_quiet_mode: bool);
}

/// Gives code in Chrome public access to the quiet mode. Chrome cannot depend
/// on the message center directly.
pub trait MessageCenterAsh {
    /// Sets the quiet mode, and tells the observers when it changes.
    fn set_quiet_mode(&self, in_quiet_mode: bool);

    /// Whether the quiet mode is on.
    fn is_quiet_mode(&self) -> bool;

    /// The observers. The implementation keeps the list as a member.
    fn observer_list(&self) -> &ObserverList<dyn MessageCenterAshObserver>;

    fn add_observer(&self, observer: &Rc<dyn MessageCenterAshObserver>) {
        self.observer_list().add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn MessageCenterAshObserver>) {
        self.observer_list().remove(observer);
    }

    /// Tells every observer that the quiet mode changed.
    fn notify_on_quiet_mode_changed(&self, in_quiet_mode: bool) {
        self.observer_list()
            .notify(|observer| observer.on_quiet_mode_changed(in_quiet_mode));
    }
}

thread_local! {
    static INSTANCE: RefCell<Option<Weak<dyn MessageCenterAsh>>> =
        const { RefCell::new(None) };
}

/// `MessageCenterAsh::Get()`: the instance owned by the shell, if any.
pub fn get() -> Option<Rc<dyn MessageCenterAsh>> {
    INSTANCE.with(|slot| slot.borrow().as_ref().and_then(Weak::upgrade))
}

/// `MessageCenterAsh::SetForTesting`: makes `message_center` the instance.
pub fn set_for_testing(message_center: &Rc<dyn MessageCenterAsh>) {
    register(message_center);
}

/// The C++ constructor: makes `instance` the one that `get()` returns. The C++
/// code does not check the slot, so this does not either.
pub fn register(instance: &Rc<dyn MessageCenterAsh>) {
    INSTANCE.with(|slot| *slot.borrow_mut() = Some(Rc::downgrade(instance)));
}

/// The C++ destructor: clears `get()`.
pub fn unregister() {
    INSTANCE.with(|slot| *slot.borrow_mut() = None);
}
