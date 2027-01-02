// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/lifetime/termination_notification.{h,cc}`.
//!
//! The C++ keeps the callback list and the "already notified" flag in
//! process-wide statics. Callbacks are `FnOnce` boxes, which are not `Send`, so
//! the Rust state is per thread (`thread_local!`). The browser runs this on its
//! UI thread, and each test thread starts with an empty list.

use std::cell::{Cell, RefCell};

type OnceClosure = Box<dyn FnOnce()>;

/// The registered callbacks, in registration order, each with its id. A
/// callback that has run or been removed while `iterating` is set is left as
/// `None` until the iteration ends, so that the indices of the iteration stay
/// valid. This follows `base::CallbackListBase`.
#[derive(Default)]
struct OnceClosureList {
    next_id: u64,
    iterating: bool,
    entries: Vec<(u64, Option<OnceClosure>)>,
}

thread_local! {
    static APP_TERMINATING_CALLBACKS: RefCell<OnceClosureList> =
        RefCell::new(OnceClosureList::default());
    static NOTIFIED: Cell<bool> = const { Cell::new(false) };
}

/// `base::CallbackListSubscription`: the callback stays registered while this
/// value lives. Dropping it removes the callback if it has not run yet.
#[must_use = "dropping the subscription unregisters the callback"]
pub struct CallbackListSubscription {
    id: u64,
}

impl Drop for CallbackListSubscription {
    fn drop(&mut self) {
        let id = self.id;
        // The callback is taken out and dropped after the borrow is released,
        // because dropping a callback can run code that uses this list.
        let removed = APP_TERMINATING_CALLBACKS
            .try_with(|list| {
                let mut list = list.try_borrow_mut().ok()?;
                let position = list
                    .entries
                    .iter()
                    .position(|(entry_id, _)| *entry_id == id)?;
                if list.iterating {
                    list.entries[position].1.take()
                } else {
                    list.entries.remove(position).1
                }
            })
            .ok()
            .flatten();
        drop(removed);
    }
}

/// `AddAppTerminatingCallback`: registers `app_terminating_callback` to run
/// when `notify_app_terminating` is called. The callback is removed when the
/// returned subscription is dropped.
pub fn add_app_terminating_callback(
    app_terminating_callback: impl FnOnce() + 'static,
) -> CallbackListSubscription {
    APP_TERMINATING_CALLBACKS.with(|list| {
        let mut list = list.borrow_mut();
        list.next_id += 1;
        let id = list.next_id;
        list.entries
            .push((id, Some(Box::new(app_terminating_callback))));
        CallbackListSubscription { id }
    })
}

/// `NotifyAppTerminating`: runs the registered callbacks once, in registration
/// order. Later calls do nothing.
///
/// A callback that is removed by dropping its subscription before it runs is
/// skipped. A callback added during the notification runs too, as in
/// `base::OnceClosureList`.
pub fn notify_app_terminating() {
    if NOTIFIED.with(|notified| notified.replace(true)) {
        return;
    }
    APP_TERMINATING_CALLBACKS.with(|list| list.borrow_mut().iterating = true);
    let mut index = 0;
    loop {
        // The borrow ends before the callback runs.
        let next = APP_TERMINATING_CALLBACKS.with(|list| {
            let mut list = list.borrow_mut();
            let entry = list.entries.get_mut(index)?;
            Some(entry.1.take())
        });
        match next {
            None => break,
            Some(None) => {}
            Some(Some(callback)) => callback(),
        }
        index += 1;
    }
    let dropped = APP_TERMINATING_CALLBACKS.with(|list| {
        let mut list = list.borrow_mut();
        list.iterating = false;
        let entries = std::mem::take(&mut list.entries);
        let (live, done): (Vec<_>, Vec<_>) = entries.into_iter().partition(|(_, cb)| cb.is_some());
        list.entries = live;
        done
    });
    drop(dropped);
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    type Log = Rc<RefCell<Vec<&'static str>>>;

    fn recorder() -> (Log, Log) {
        let log: Log = Rc::new(RefCell::new(Vec::new()));
        (Rc::clone(&log), log)
    }

    #[test]
    fn callbacks_run_once_in_order() {
        let (log, check) = recorder();
        let log_a = Rc::clone(&log);
        let _first = add_app_terminating_callback(move || log_a.borrow_mut().push("first"));
        let log_b = Rc::clone(&log);
        let _second = add_app_terminating_callback(move || log_b.borrow_mut().push("second"));
        assert!(check.borrow().is_empty());

        notify_app_terminating();
        assert_eq!(*check.borrow(), ["first", "second"]);

        // The second notification does nothing.
        notify_app_terminating();
        assert_eq!(*check.borrow(), ["first", "second"]);
    }

    #[test]
    fn dropped_subscription_does_not_run() {
        let (log, check) = recorder();
        let log_a = Rc::clone(&log);
        let subscription = add_app_terminating_callback(move || log_a.borrow_mut().push("dropped"));
        let log_b = Rc::clone(&log);
        let _kept = add_app_terminating_callback(move || log_b.borrow_mut().push("kept"));
        drop(subscription);

        notify_app_terminating();
        assert_eq!(*check.borrow(), ["kept"]);
    }

    #[test]
    fn dropping_subscription_after_notify_is_harmless() {
        let (log, check) = recorder();
        let log_a = Rc::clone(&log);
        let subscription = add_app_terminating_callback(move || log_a.borrow_mut().push("ran"));
        notify_app_terminating();
        drop(subscription);
        assert_eq!(*check.borrow(), ["ran"]);
    }

    #[test]
    fn notify_without_callbacks_sets_flag() {
        notify_app_terminating();
        // A callback added after the notification is never run.
        let (log, check) = recorder();
        let log_a = Rc::clone(&log);
        let _late = add_app_terminating_callback(move || log_a.borrow_mut().push("late"));
        notify_app_terminating();
        assert!(check.borrow().is_empty());
    }

    #[test]
    fn callback_may_drop_another_subscription() {
        let (log, check) = recorder();
        let slot: Rc<RefCell<Option<CallbackListSubscription>>> = Rc::new(RefCell::new(None));
        let log_a = Rc::clone(&log);
        let slot_a = Rc::clone(&slot);
        let _first = add_app_terminating_callback(move || {
            log_a.borrow_mut().push("first");
            // Dropping a subscription from inside a callback must not panic.
            slot_a.borrow_mut().take();
        });
        let log_b = Rc::clone(&log);
        let second = add_app_terminating_callback(move || log_b.borrow_mut().push("second"));
        *slot.borrow_mut() = Some(second);

        notify_app_terminating();
        assert_eq!(*check.borrow(), ["first"]);
    }
}
