// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/message_center/public/cpp/notification_delegate.h` and `.cc`.
//!
//! `base::RefCountedThreadSafe` becomes `Rc`, since the delegates are used on
//! one thread. `base::WeakPtr` becomes `Weak`. `base::RepeatingCallback`
//! becomes a shared `Fn`, so a callback can be run again, and a callback that
//! is set again while it runs does not change the one that is running.
//! Reply text is `u16` units, as `std::u16string` holds them.

#[cfg(test)]
use std::cell::Cell;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// The object that receives notification events, such as a `WeakPtr` target.
/// The methods do nothing by default.
pub trait NotificationObserver {
    /// Called when the notification is closed. `by_user` is true if the user
    /// closed it, and false for a timeout or a script.
    fn close(&mut self, _by_user: bool) {}

    /// Called when the notification is clicked. `button_index` is set if a
    /// button was clicked, and `reply` if the button had an input field.
    fn click(&mut self, _button_index: Option<i32>, _reply: Option<Vec<u16>>) {}

    /// Called when the settings button of a notification is clicked.
    fn settings_click(&mut self) {}

    /// Called when the user tries to disable the notification.
    fn disable_notification(&mut self) {}

    /// Called when the expand state of the notification changes.
    fn expand_state_changed(&mut self, _expanded: bool) {}

    /// Called when the snooze button is clicked.
    fn snooze_button_clicked(&mut self) {}
}

/// A shared notification delegate. The methods do nothing by default.
pub trait NotificationDelegate {
    /// Called when the notification is closed.
    fn close(&self, _by_user: bool) {}

    /// Called when the notification is clicked.
    fn click(&self, _button_index: Option<i32>, _reply: Option<Vec<u16>>) {}

    /// Called when the settings button is clicked.
    fn settings_click(&self) {}

    /// Called when the user tries to disable the notification.
    fn disable_notification(&self) {}

    /// Called when the expand state changes.
    fn expand_state_changed(&self, _expanded: bool) {}

    /// Called when the snooze button is clicked.
    fn snooze_button_clicked(&self) {}

    /// Returns the delegate that a copy of the notification uses: this one.
    fn get_delegate_for_parent_copy(self: Rc<Self>) -> Rc<Self> {
        self
    }
}

/// `ThunkNotificationDelegate`: passes the events on to an observer, if the
/// observer still exists.
pub struct ThunkNotificationDelegate {
    impl_: Weak<RefCell<dyn NotificationObserver>>,
}

impl ThunkNotificationDelegate {
    pub fn new(impl_: Weak<RefCell<dyn NotificationObserver>>) -> Self {
        Self { impl_ }
    }
}

impl NotificationDelegate for ThunkNotificationDelegate {
    fn close(&self, by_user: bool) {
        if let Some(observer) = self.impl_.upgrade() {
            observer.borrow_mut().close(by_user);
        }
    }

    fn click(&self, button_index: Option<i32>, reply: Option<Vec<u16>>) {
        if let Some(observer) = self.impl_.upgrade() {
            observer.borrow_mut().click(button_index, reply);
        }
    }

    fn settings_click(&self) {
        if let Some(observer) = self.impl_.upgrade() {
            observer.borrow_mut().settings_click();
        }
    }

    fn disable_notification(&self) {
        if let Some(observer) = self.impl_.upgrade() {
            observer.borrow_mut().disable_notification();
        }
    }

    // ExpandStateChanged and SnoozeButtonClicked are not forwarded, as in C++.
}

/// The callback of `HandleNotificationClickDelegate`. The argument is the
/// index of the button that was clicked, or `None` for the body.
pub type ButtonClickCallback = Rc<dyn Fn(Option<i32>)>;

/// `HandleNotificationClickDelegate`: runs a callback when the notification is
/// clicked.
#[derive(Default)]
pub struct HandleNotificationClickDelegate {
    callback: RefCell<Option<ButtonClickCallback>>,
}

impl HandleNotificationClickDelegate {
    /// Creates a delegate that handles clicks on a button or on the body. A
    /// `None` callback leaves the delegate without one.
    pub fn new(callback: Option<ButtonClickCallback>) -> Self {
        Self {
            callback: RefCell::new(callback),
        }
    }

    /// Creates a delegate that only handles clicks on the body of the
    /// notification. A `None` closure leaves the delegate without a callback.
    ///
    /// The callback panics if a button was clicked, as the C++ `CHECK` does.
    pub fn with_closure(closure: Option<Rc<dyn Fn()>>) -> Self {
        let delegate = Self::default();
        delegate.set_closure(closure);
        delegate
    }

    /// Replaces the callback with one that handles clicks on a button or on
    /// the body.
    pub fn set_callback(&self, callback: Option<ButtonClickCallback>) {
        *self.callback.borrow_mut() = callback;
    }

    /// Replaces the callback with one that only handles clicks on the body.
    /// A `None` closure keeps the current callback, as in C++.
    ///
    /// # Panics
    ///
    /// The new callback panics if a button was clicked, as the C++ `CHECK`
    /// does.
    pub fn set_closure(&self, closure: Option<Rc<dyn Fn()>>) {
        let Some(closure) = closure else {
            return;
        };
        let callback: ButtonClickCallback = Rc::new(move |button_index: Option<i32>| {
            assert!(
                button_index.is_none(),
                "a button was clicked on a body-only delegate"
            );
            closure();
        });
        self.set_callback(Some(callback));
    }
}

impl NotificationDelegate for HandleNotificationClickDelegate {
    fn click(&self, button_index: Option<i32>, _reply: Option<Vec<u16>>) {
        // Clone the callback before it runs, so that it may set another one.
        let callback = self.callback.borrow().clone();
        if let Some(callback) = callback {
            callback(button_index);
        }
    }
}

/// Counts the events that a delegate receives, for tests. Not part of the C++.
#[cfg(test)]
fn counter() -> (Rc<Cell<i32>>, Rc<Cell<i32>>) {
    (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn click_delegate_runs_the_body_callback() {
        let (count, _) = counter();
        let counted = Rc::clone(&count);
        let delegate = Rc::new(HandleNotificationClickDelegate::with_closure(Some(
            Rc::new(move || counted.set(counted.get() + 1)),
        )));
        delegate.click(None, None);
        assert_eq!(count.get(), 1);
    }

    #[test]
    fn null_click_delegate_runs_nothing() {
        let (count, _) = counter();
        let delegate = HandleNotificationClickDelegate::with_closure(None);
        delegate.click(None, None);
        assert_eq!(count.get(), 0);
    }

    #[test]
    fn button_click_delegate_reports_the_button() {
        let clicks: Rc<RefCell<Vec<Option<i32>>>> = Rc::new(RefCell::new(Vec::new()));
        let recorded = Rc::clone(&clicks);
        let delegate = HandleNotificationClickDelegate::new(Some(Rc::new(move |button| {
            recorded.borrow_mut().push(button);
        })));
        delegate.click(None, None);
        delegate.click(Some(3), None);
        assert_eq!(*clicks.borrow(), vec![None, Some(3)]);
    }

    #[test]
    #[should_panic]
    fn body_only_delegate_panics_on_a_button_click() {
        let delegate = HandleNotificationClickDelegate::with_closure(Some(Rc::new(|| {})));
        delegate.click(Some(1), None);
    }

    #[test]
    fn null_closure_keeps_the_current_callback() {
        let (count, _) = counter();
        let counted = Rc::clone(&count);
        let delegate = HandleNotificationClickDelegate::with_closure(Some(Rc::new(move || {
            counted.set(counted.get() + 1)
        })));
        delegate.set_closure(None);
        delegate.click(None, None);
        assert_eq!(count.get(), 1);
    }

    #[test]
    fn thunk_forwards_to_a_live_observer_only() {
        struct Observer {
            closed: Rc<Cell<Option<bool>>>,
        }
        impl NotificationObserver for Observer {
            fn close(&mut self, by_user: bool) {
                self.closed.set(Some(by_user));
            }
        }
        let closed = Rc::new(Cell::new(None));
        let observer: Rc<RefCell<dyn NotificationObserver>> = Rc::new(RefCell::new(Observer {
            closed: Rc::clone(&closed),
        }));
        let thunk = ThunkNotificationDelegate::new(Rc::downgrade(&observer));
        thunk.close(true);
        assert_eq!(closed.get(), Some(true));
        drop(observer);
        thunk.close(false);
        assert_eq!(closed.get(), Some(true));
    }

    #[test]
    fn parent_copy_is_the_same_delegate() {
        let delegate: Rc<HandleNotificationClickDelegate> =
            Rc::new(HandleNotificationClickDelegate::default());
        let copy = Rc::clone(&delegate).get_delegate_for_parent_copy();
        assert!(Rc::ptr_eq(&delegate, &copy));
    }
}
