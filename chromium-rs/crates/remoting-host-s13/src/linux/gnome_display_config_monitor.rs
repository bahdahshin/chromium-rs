// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/gnome_display_config_monitor.{h,cc}`.
//!
//! The monitor keeps the latest display config from GNOME. It asks the
//! [`GnomeDisplayConfigDBusClient`] for the config at start, and again when
//! `MonitorsChanged` is signalled. Callbacks are notified when the config
//! changes.
//!
//! The C++ class is bound to one sequence and is not reference counted. Here
//! the callbacks keep a `Weak` pointer to the monitor state. The C++
//! `DCHECK_CALLED_ON_VALID_SEQUENCE` checks are not ported: the monitor is
//! used on the thread of its task queue.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use remoting_host_s5::linux::gnome_display_config::GnomeDisplayConfig;

use super::gnome_display_config_dbus_client::{
    RepeatingClosure, Subscription as ClientSubscription, WeakGnomeDisplayConfigDBusClient,
};

/// The callback that gets the config (`GnomeDisplayConfigMonitor::Callback`).
pub type Callback = Rc<dyn Fn(&GnomeDisplayConfig)>;

/// A callback that is waiting for the current config. The token is the
/// subscription's, so that a callback whose subscription was dropped does not
/// run.
struct PendingCallback {
    token: Weak<()>,
    callback: Callback,
}

/// A callback that is registered by `add_callback`.
struct Registration {
    id: u64,
    callback: Callback,
}

/// The list of callbacks (`callbacks_`).
#[derive(Default)]
struct CallbackList {
    next_id: u64,
    registrations: Vec<Registration>,
}

/// The state of the monitor that the callbacks share.
struct MonitorState {
    /// `current_config_`: `None` until a config is received.
    current_config: Option<GnomeDisplayConfig>,
    /// `display_config_client_`.
    display_config_client: WeakGnomeDisplayConfigDBusClient,
    /// `monitors_changed_subscription_`.
    monitors_changed_subscription: Option<ClientSubscription>,
    /// `callbacks_`.
    callbacks: Rc<RefCell<CallbackList>>,
    /// `callbacks_pending_current_config_`.
    callbacks_pending_current_config: VecDeque<PendingCallback>,
    /// The queue on which the pending callbacks are called.
    task_queue: TaskQueue,
    weak_self: Weak<RefCell<MonitorState>>,
}

/// `GnomeDisplayConfigMonitor`.
pub struct GnomeDisplayConfigMonitor {
    state: Rc<RefCell<MonitorState>>,
}

/// A weak pointer to a monitor.
#[derive(Clone)]
pub struct WeakGnomeDisplayConfigMonitor {
    state: Weak<RefCell<MonitorState>>,
}

impl WeakGnomeDisplayConfigMonitor {
    /// Returns the monitor if it still exists.
    pub fn upgrade(&self) -> Option<GnomeDisplayConfigMonitor> {
        self.state
            .upgrade()
            .map(|state| GnomeDisplayConfigMonitor { state })
    }
}

/// `GnomeDisplayConfigMonitor::Subscription`. Dropping it removes the callback,
/// so that it is not called any more.
pub struct Subscription {
    id: u64,
    /// Kept alive by the subscription. The pending callbacks hold a `Weak` to it.
    _token: Rc<()>,
    callbacks: Weak<RefCell<CallbackList>>,
}

impl Drop for Subscription {
    fn drop(&mut self) {
        if let Some(callbacks) = self.callbacks.upgrade() {
            let removed = {
                let mut list = callbacks.borrow_mut();
                let id = self.id;
                let mut removed = Vec::new();
                list.registrations.retain_mut(|registration| {
                    if registration.id == id {
                        removed.push(Rc::clone(&registration.callback));
                        false
                    } else {
                        true
                    }
                });
                removed
            };
            // The removed callbacks are dropped here, after the borrow ends.
            drop(removed);
        }
    }
}

impl GnomeDisplayConfigMonitor {
    /// The constructor. It subscribes to `MonitorsChanged` and asks for the
    /// config, as the C++ `Start()` does. `task_queue` is the queue of the
    /// caller, where the pending callbacks run.
    pub fn new(
        display_config_client: WeakGnomeDisplayConfigDBusClient,
        task_queue: TaskQueue,
    ) -> Self {
        let state = Rc::new(RefCell::new(MonitorState {
            current_config: None,
            display_config_client,
            monitors_changed_subscription: None,
            callbacks: Rc::new(RefCell::new(CallbackList::default())),
            callbacks_pending_current_config: VecDeque::new(),
            task_queue,
            weak_self: Weak::new(),
        }));
        state.borrow_mut().weak_self = Rc::downgrade(&state);
        start(&state);
        Self { state }
    }

    /// `AddCallback`. `callback` is called when the config changes. If
    /// `call_with_current_config` is true and a config exists, `callback` is
    /// called with it by a task on the monitor's queue. The returned
    /// subscription removes the callback when dropped.
    pub fn add_callback(&self, callback: Callback, call_with_current_config: bool) -> Subscription {
        let token = Rc::new(());
        let (id, callbacks) = {
            let state = self.state.borrow();
            let mut list = state.callbacks.borrow_mut();
            let id = list.next_id;
            list.next_id += 1;
            list.registrations.push(Registration {
                id,
                callback: Rc::clone(&callback),
            });
            (id, Rc::downgrade(&state.callbacks))
        };
        let subscription = Subscription {
            id,
            _token: Rc::clone(&token),
            callbacks,
        };
        let schedule_call = {
            let mut state = self.state.borrow_mut();
            if call_with_current_config && state.current_config.is_some() {
                let schedule_call = state.callbacks_pending_current_config.is_empty();
                state
                    .callbacks_pending_current_config
                    .push_back(PendingCallback {
                        token: Rc::downgrade(&token),
                        callback,
                    });
                schedule_call
            } else {
                false
            }
        };
        if schedule_call {
            let (queue, weak) = {
                let state = self.state.borrow();
                (state.task_queue.clone(), state.weak_self.clone())
            };
            queue.post(move || {
                if let Some(state) = weak.upgrade() {
                    run_pending_callbacks(&state);
                }
            });
        }
        subscription
    }

    /// `current_config()`: the latest config, or `None` if none was received.
    /// The C++ returns a reference. This port returns a copy.
    pub fn current_config(&self) -> Option<GnomeDisplayConfig> {
        self.state.borrow().current_config.clone()
    }

    /// `GetWeakPtr`.
    pub fn get_weak_ptr(&self) -> WeakGnomeDisplayConfigMonitor {
        WeakGnomeDisplayConfigMonitor {
            state: Rc::downgrade(&self.state),
        }
    }
}

/// `Start`: subscribes to `MonitorsChanged` and queries the config.
fn start(state: &Rc<RefCell<MonitorState>>) {
    let client = state.borrow().display_config_client.upgrade();
    if let Some(client) = client {
        let weak = Rc::downgrade(state);
        let on_changed: RepeatingClosure = Rc::new(move || {
            if let Some(state) = weak.upgrade() {
                query_display_config(&state);
            }
        });
        let subscription = client.subscribe_monitors_changed(on_changed);
        state.borrow_mut().monitors_changed_subscription = Some(subscription);
    }
    query_display_config(state);
}

/// `QueryDisplayConfig`: asks the client for the config.
fn query_display_config(state: &Rc<RefCell<MonitorState>>) {
    let client = state.borrow().display_config_client.upgrade();
    if let Some(client) = client {
        let weak = Rc::downgrade(state);
        client.get_monitors_config(Box::new(move |config| {
            if let Some(state) = weak.upgrade() {
                on_gnome_display_config_received(&state, config);
            }
        }));
    }
}

/// `OnGnomeDisplayConfigReceived`: stores the config and notifies the
/// callbacks. The pending callbacks for the old config are dropped.
fn on_gnome_display_config_received(state: &Rc<RefCell<MonitorState>>, config: GnomeDisplayConfig) {
    let (list, dropped) = {
        let mut s = state.borrow_mut();
        s.current_config = Some(config.clone());
        let dropped = std::mem::take(&mut s.callbacks_pending_current_config);
        (Rc::clone(&s.callbacks), dropped)
    };
    drop(dropped);
    // As `callbacks_.Notify()` does: a callback removed during the loop is not
    // called, and a callback added during it is called. Ids only grow, and the
    // list keeps the order of the ids, so the next callback is the first one
    // with a larger id than the last one called.
    let mut last: Option<u64> = None;
    loop {
        let next = list
            .borrow()
            .registrations
            .iter()
            .find(|registration| last.is_none_or(|last| registration.id > last))
            .map(|registration| (registration.id, Rc::clone(&registration.callback)));
        let Some((id, callback)) = next else {
            break;
        };
        last = Some(id);
        callback(&config);
    }
}

/// `CallWithCurrentConfig`: runs the pending callbacks with the current config.
/// A callback added while this runs is run too.
fn run_pending_callbacks(state: &Rc<RefCell<MonitorState>>) {
    loop {
        let next = {
            let mut s = state.borrow_mut();
            let Some(config) = s.current_config.clone() else {
                return;
            };
            s.callbacks_pending_current_config
                .pop_front()
                .map(|pending| (pending, config))
        };
        let Some((pending, config)) = next else {
            return;
        };
        if pending.token.upgrade().is_some() {
            (pending.callback)(&config);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monitor_without_client_has_no_config() {
        let client =
            super::super::gnome_display_config_dbus_client::GnomeDisplayConfigDBusClient::new();
        let weak = client.get_weak_ptr();
        drop(client);
        let monitor = GnomeDisplayConfigMonitor::new(weak, TaskQueue::default());
        assert!(monitor.current_config().is_none());
    }

    #[test]
    fn dropped_subscription_is_removed() {
        let client =
            super::super::gnome_display_config_dbus_client::GnomeDisplayConfigDBusClient::new();
        let monitor = GnomeDisplayConfigMonitor::new(client.get_weak_ptr(), TaskQueue::default());
        let subscription = monitor.add_callback(Rc::new(|_| {}), false);
        assert_eq!(
            monitor
                .state
                .borrow()
                .callbacks
                .borrow()
                .registrations
                .len(),
            1
        );
        drop(subscription);
        assert!(monitor
            .state
            .borrow()
            .callbacks
            .borrow()
            .registrations
            .is_empty());
    }

    #[test]
    fn notify_skips_removed_callbacks_and_calls_added_ones() {
        let client =
            super::super::gnome_display_config_dbus_client::GnomeDisplayConfigDBusClient::new();
        let monitor = GnomeDisplayConfigMonitor::new(client.get_weak_ptr(), TaskQueue::default());
        let calls = Rc::new(RefCell::new(Vec::<&'static str>::new()));
        let slot_b: Rc<RefCell<Option<Subscription>>> = Rc::new(RefCell::new(None));
        let slot_c: Rc<RefCell<Option<Subscription>>> = Rc::new(RefCell::new(None));
        let weak = Rc::downgrade(&monitor.state);

        // The first callback drops the second one, and adds a third one.
        let sub_a = {
            let calls = Rc::clone(&calls);
            let slot_b = Rc::clone(&slot_b);
            let slot_c = Rc::clone(&slot_c);
            monitor.add_callback(
                Rc::new(move |_| {
                    calls.borrow_mut().push("a");
                    slot_b.borrow_mut().take();
                    if let Some(state) = weak.upgrade() {
                        let other = GnomeDisplayConfigMonitor { state };
                        let calls = Rc::clone(&calls);
                        let c = other
                            .add_callback(Rc::new(move |_| calls.borrow_mut().push("c")), false);
                        *slot_c.borrow_mut() = Some(c);
                    }
                }),
                false,
            )
        };
        let sub_b = {
            let calls = Rc::clone(&calls);
            monitor.add_callback(Rc::new(move |_| calls.borrow_mut().push("b")), false)
        };
        *slot_b.borrow_mut() = Some(sub_b);

        on_gnome_display_config_received(&monitor.state, GnomeDisplayConfig::default());

        assert_eq!(*calls.borrow(), vec!["a", "c"]);
        drop(sub_a);
    }
}
