// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/notifications/notification_blocker.{h,cc}`.
//!
//! `message_center::Notification` is in no crate of this tree, so the blocker
//! is generic over the notification type, given by
//! [`NotificationBlocker::Notification`].

use std::rc::Rc;

use chromium_base::observers::ObserverList;

/// `NotificationBlocker::Observer`: told when the blocking state changes.
pub trait NotificationBlockerObserver {
    /// Called when the blocking state of the blocker has changed.
    fn on_blocking_state_changed(&self);
}

/// The observer list that every blocker holds. It is the `observers_` member
/// of `NotificationBlocker`.
#[derive(Default)]
pub struct NotificationBlockerBase {
    observers: ObserverList<dyn NotificationBlockerObserver>,
}

impl NotificationBlockerBase {
    /// `AddObserver`. Adding an observer again has no effect.
    pub fn add_observer(&self, observer: &Rc<dyn NotificationBlockerObserver>) {
        self.observers.add(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn NotificationBlockerObserver>) {
        self.observers.remove(observer);
    }

    /// `NotifyBlockingStateChanged`: calls `OnBlockingStateChanged` on each
    /// observer, in the order they were added.
    pub fn notify_blocking_state_changed(&self) {
        self.observers
            .notify(|observer| observer.on_blocking_state_changed());
    }
}

/// `NotificationBlocker`: decides whether a notification is blocked right now.
pub trait NotificationBlocker {
    /// The notification type, `message_center::Notification`.
    type Notification: ?Sized;

    /// The observer list of this blocker.
    fn base(&self) -> &NotificationBlockerBase;

    /// Returns true if this blocker wants to block `notification` right now.
    fn should_block_notification(&mut self, notification: &Self::Notification) -> bool;

    /// Called when `notification` got blocked because this blocker is active.
    /// `replaced` is true if the notification replaces a previously blocked one.
    fn on_blocked_notification(&mut self, _notification: &Self::Notification, _replaced: bool) {}

    /// Called when a previously blocked `notification` got closed.
    fn on_closed_notification(&mut self, _notification: &Self::Notification) {}

    /// `AddObserver`.
    fn add_observer(&self, observer: &Rc<dyn NotificationBlockerObserver>) {
        self.base().add_observer(observer);
    }

    /// `RemoveObserver`.
    fn remove_observer(&self, observer: &Rc<dyn NotificationBlockerObserver>) {
        self.base().remove_observer(observer);
    }

    /// `NotifyBlockingStateChanged`. Implementations call this whenever their
    /// blocking state changes.
    fn notify_blocking_state_changed(&self) {
        self.base().notify_blocking_state_changed();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    struct CountingObserver {
        calls: Cell<u32>,
    }

    impl NotificationBlockerObserver for CountingObserver {
        fn on_blocking_state_changed(&self) {
            self.calls.set(self.calls.get() + 1);
        }
    }

    struct Blocker {
        base: NotificationBlockerBase,
        block: bool,
    }

    impl NotificationBlocker for Blocker {
        type Notification = str;

        fn base(&self) -> &NotificationBlockerBase {
            &self.base
        }

        fn should_block_notification(&mut self, _notification: &str) -> bool {
            self.block
        }
    }

    #[test]
    fn notify_calls_each_observer_once_and_after_remove_none() {
        let blocker = Blocker {
            base: NotificationBlockerBase::default(),
            block: true,
        };
        let first = Rc::new(CountingObserver {
            calls: Cell::new(0),
        });
        let second = Rc::new(CountingObserver {
            calls: Cell::new(0),
        });
        let first_dyn: Rc<dyn NotificationBlockerObserver> = first.clone();
        let second_dyn: Rc<dyn NotificationBlockerObserver> = second.clone();
        blocker.add_observer(&first_dyn);
        blocker.add_observer(&second_dyn);
        blocker.add_observer(&first_dyn);
        blocker.notify_blocking_state_changed();
        assert_eq!(first.calls.get(), 1);
        assert_eq!(second.calls.get(), 1);

        blocker.remove_observer(&first_dyn);
        blocker.notify_blocking_state_changed();
        assert_eq!(first.calls.get(), 1);
        assert_eq!(second.calls.get(), 2);
    }

    #[test]
    fn should_block_uses_the_blocker() {
        let mut blocker = Blocker {
            base: NotificationBlockerBase::default(),
            block: false,
        };
        assert!(!blocker.should_block_notification("notification"));
        blocker.block = true;
        assert!(blocker.should_block_notification("notification"));
    }
}
