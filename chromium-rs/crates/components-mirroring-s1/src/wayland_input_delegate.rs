// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/exo/wayland/wayland_input_delegate.{h,cc}`.
//!
//! The observers are held weakly, as the C++ `ObserverList<...>::Unchecked`
//! holds raw pointers that the observers remove themselves from.

use std::rc::Rc;

use chromium_base::observers::ObserverList;
use chromium_base::time::TimeTicks;

/// The observer of a [`WaylandInputDelegate`]. The C++ `Observer` is nested in
/// the class.
pub trait Observer {
    /// Called from the destructor of the delegate, before it is gone.
    fn on_delegate_destroying(&self, delegate: &WaylandInputDelegate);

    /// Called by [`WaylandInputDelegate::send_timestamp`].
    fn on_send_timestamp(&self, time_stamp: TimeTicks);
}

/// The base class of the Wayland input delegates.
pub struct WaylandInputDelegate {
    observers: ObserverList<dyn Observer>,
}

impl WaylandInputDelegate {
    /// The C++ constructor is protected: the derived classes construct it.
    pub fn new() -> Self {
        Self {
            observers: ObserverList::default(),
        }
    }

    /// `AddObserver`. Adding an observer again has no effect.
    pub fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.add(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.remove(observer);
    }

    /// `SendTimestamp`: calls `OnSendTimestamp` of each observer.
    pub fn send_timestamp(&self, time_stamp: TimeTicks) {
        self.observers
            .notify(|observer| observer.on_send_timestamp(time_stamp));
    }
}

impl Default for WaylandInputDelegate {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for WaylandInputDelegate {
    /// The C++ destructor calls `OnDelegateDestroying` of each observer.
    fn drop(&mut self) {
        let this: &WaylandInputDelegate = self;
        this.observers
            .notify(|observer| observer.on_delegate_destroying(this));
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    #[derive(Default)]
    struct FakeObserver {
        timestamps: RefCell<Vec<TimeTicks>>,
        destroying: Cell<u32>,
    }

    impl Observer for FakeObserver {
        fn on_delegate_destroying(&self, _delegate: &WaylandInputDelegate) {
            self.destroying.set(self.destroying.get() + 1);
        }

        fn on_send_timestamp(&self, time_stamp: TimeTicks) {
            self.timestamps.borrow_mut().push(time_stamp);
        }
    }

    #[test]
    fn send_timestamp_reaches_each_observer_once() {
        let delegate = WaylandInputDelegate::new();
        let first = Rc::new(FakeObserver::default());
        let second = Rc::new(FakeObserver::default());
        let first_dyn: Rc<dyn Observer> = first.clone();
        let second_dyn: Rc<dyn Observer> = second.clone();
        delegate.add_observer(&first_dyn);
        delegate.add_observer(&second_dyn);
        // Adding again has no effect.
        delegate.add_observer(&first_dyn);

        let time = TimeTicks::default();
        delegate.send_timestamp(time);
        assert_eq!(*first.timestamps.borrow(), vec![time]);
        assert_eq!(*second.timestamps.borrow(), vec![time]);

        delegate.remove_observer(&first_dyn);
        delegate.send_timestamp(time);
        assert_eq!(first.timestamps.borrow().len(), 1);
        assert_eq!(second.timestamps.borrow().len(), 2);
    }

    #[test]
    fn drop_notifies_each_remaining_observer() {
        let observer = Rc::new(FakeObserver::default());
        let observer_dyn: Rc<dyn Observer> = observer.clone();
        {
            let delegate = WaylandInputDelegate::new();
            delegate.add_observer(&observer_dyn);
        }
        assert_eq!(observer.destroying.get(), 1);
    }
}
