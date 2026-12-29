// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/system_dns_config_change_notifier.h` and
//! `net/dns/system_dns_config_change_notifier.cc`.
//!
//! [`SystemDnsConfigChangeNotifier`] runs a [`DnsConfigService`] on its own
//! queue, and passes each new config to the observers. An observer gets the
//! notifications as tasks of the queue it was added from.
//!
//! The C++ notifier has a lock and can be used from any sequence. Here the
//! notifier, its service and the queues are all used from one thread, so the
//! lock and the thread-safe posting are not needed. The C++ `Core` is held
//! with `Rc` in place of `OnTaskRunnerDeleter`: the core is freed when its last
//! handle is dropped, on the same thread.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use net_dns_s2::dns_config::DnsConfig;

use crate::dns_config_service::DnsConfigService;

/// `SystemDnsConfigChangeNotifier::Observer`. The C++ method is pure virtual,
/// and it runs on the sequence where the observer was added. The observer keeps
/// its own state, so the method takes `&self`.
pub trait Observer {
    /// `OnSystemDnsConfigChanged(config)`: called when a config is loaded,
    /// including the first one. Only called when `config` changes.
    fn on_system_dns_config_changed(&self, config: &DnsConfig);
}

/// `SystemDnsConfigChangeNotifier::Core::WrappedObserver`: an observer with the
/// queue it was added from. The notifications are posted to that queue.
struct WrappedObserver {
    queue: TaskQueue,
    observer: Rc<dyn Observer>,
}

impl WrappedObserver {
    /// `OnNotifyThreadsafe(config)`: posts `OnNotify` to the observer's queue.
    /// The task holds a weak handle, so it does nothing once the observer is
    /// removed.
    fn on_notify_threadsafe(self: &Rc<Self>, config: &DnsConfig) {
        let weak: Weak<WrappedObserver> = Rc::downgrade(self);
        let config = config.clone();
        let _ = self.queue.post(move || {
            if let Some(wrapped) = weak.upgrade() {
                wrapped.on_notify(&config);
            }
        });
    }

    /// `OnNotify(config)`: calls the observer. It runs on the observer's queue.
    fn on_notify(&self, config: &DnsConfig) {
        self.observer.on_system_dns_config_changed(config);
    }
}

/// `SystemDnsConfigChangeNotifier::Core`: the state of the notifier, which lives
/// on the notifier's queue.
struct Core {
    /// The queue of the service (`task_runner_`).
    queue: &'static TaskQueue,
    /// `config_`: the last config that was read. `None` before the first read.
    config: RefCell<Option<DnsConfig>>,
    /// `wrapped_observers_`, in the order they were added.
    observers: RefCell<Vec<Rc<WrappedObserver>>>,
    /// `dns_config_service_`: set by `SetAndStartDnsConfigService`.
    service: RefCell<Option<DnsConfigService>>,
}

impl Core {
    /// `Core(task_runner, dns_config_service)`. The service starts on the queue,
    /// as a posted task.
    fn new(queue: &'static TaskQueue, service: DnsConfigService) -> Rc<Self> {
        Rc::new_cyclic(|weak: &Weak<Core>| {
            let weak = weak.clone();
            let _ = queue.post(move || {
                if let Some(core) = weak.upgrade() {
                    core.set_and_start_dns_config_service(service);
                }
            });
            Core {
                queue,
                config: RefCell::new(None),
                observers: RefCell::new(Vec::new()),
                service: RefCell::new(None),
            }
        })
    }

    /// `AddObserver(observer)`. The observer gets the current config first, if
    /// there is one.
    fn add_observer(&self, queue: &TaskQueue, observer: Rc<dyn Observer>) {
        let wrapped = Rc::new(WrappedObserver {
            queue: queue.clone(),
            observer,
        });
        let current = self.config.borrow().clone();
        if let Some(config) = current {
            wrapped.on_notify_threadsafe(&config);
        }
        debug_assert!(!self
            .observers
            .borrow()
            .iter()
            .any(|w| Rc::ptr_eq(&w.observer, &wrapped.observer)));
        self.observers.borrow_mut().push(wrapped);
    }

    /// `RemoveObserver(observer)`. The observer is removed at once, so no more
    /// notifications are posted to it.
    ///
    /// # Panics
    ///
    /// Panics, as the C++ `CHECK` does, if `observer` was not added.
    fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        let removed = {
            let mut observers = self.observers.borrow_mut();
            let position = observers
                .iter()
                .position(|w| Rc::ptr_eq(&w.observer, observer));
            let Some(position) = position else {
                panic!("RemoveObserver of an observer that was not added");
            };
            observers.remove(position)
        };
        // Dropped after the borrow ends.
        drop(removed);
    }

    /// `RefreshConfig()`: posts a refresh of the service to the queue.
    fn refresh_config(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        let _ = self.queue.post(move || {
            if let Some(core) = weak.upgrade() {
                core.trigger_refresh_config();
            }
        });
    }

    /// `SetDnsConfigServiceForTesting(service, done_cb)`. It replaces the
    /// service, then refreshes it. `done_cb` runs on `reply_queue` after the
    /// refresh.
    fn set_dns_config_service_for_testing(
        self: &Rc<Self>,
        service: DnsConfigService,
        done: Option<(TaskQueue, Box<dyn FnOnce()>)>,
    ) {
        let weak = Rc::downgrade(self);
        let _ = self.queue.post(move || {
            if let Some(core) = weak.upgrade() {
                core.set_and_start_dns_config_service(service);
            }
        });
        if let Some((reply_queue, done)) = done {
            let weak = Rc::downgrade(self);
            let _ = self.queue.post(move || {
                if let Some(core) = weak.upgrade() {
                    core.trigger_refresh_config();
                }
                // `PostTaskAndReply`: the reply runs on the caller's queue.
                let _ = reply_queue.post(done);
            });
        }
    }

    /// `SetAndStartDnsConfigService(service)`: keeps the service, and starts
    /// watching its config. Each change comes to `on_config_changed`.
    fn set_and_start_dns_config_service(self: &Rc<Self>, service: DnsConfigService) {
        *self.service.borrow_mut() = Some(service.clone());
        let weak = Rc::downgrade(self);
        service.watch_config(Rc::new(move |config: &DnsConfig| {
            if let Some(core) = weak.upgrade() {
                core.on_config_changed(config);
            }
        }));
    }

    /// `OnConfigChanged(config)`: if the config changed, every observer is
    /// notified.
    fn on_config_changed(&self, config: &DnsConfig) {
        {
            let mut current = self.config.borrow_mut();
            if current.as_ref() == Some(config) {
                return;
            }
            *current = Some(config.clone());
        }
        let observers: Vec<Rc<WrappedObserver>> = self.observers.borrow().clone();
        for wrapped in observers {
            wrapped.on_notify_threadsafe(config);
        }
    }

    /// `TriggerRefreshConfig()`: refreshes the service on its queue.
    fn trigger_refresh_config(&self) {
        let service = self.service.borrow().clone();
        if let Some(service) = service {
            service.refresh_config();
        }
    }
}

/// `net::SystemDnsConfigChangeNotifier`: notifies observers of the system DNS
/// config.
///
/// Without a service, the notifier does nothing, as in C++ when the platform has
/// no system DNS config. `AddObserver`, `RemoveObserver` and `RefreshConfig`
/// then have no effect.
pub struct SystemDnsConfigChangeNotifier {
    core: Option<Rc<Core>>,
}

impl SystemDnsConfigChangeNotifier {
    /// `SystemDnsConfigChangeNotifier(task_runner, dns_config_service)`. The
    /// service runs on `queue`. `None` is a platform without system DNS config.
    pub fn new(queue: &'static TaskQueue, dns_config_service: Option<DnsConfigService>) -> Self {
        Self {
            core: dns_config_service.map(|service| Core::new(queue, service)),
        }
    }

    /// `AddObserver(observer)`. The observer gets its notifications on `queue`,
    /// which must be the queue of the caller (the C++ current sequence).
    pub fn add_observer(&self, queue: &TaskQueue, observer: Rc<dyn Observer>) {
        if let Some(core) = &self.core {
            core.add_observer(queue, observer);
        }
    }

    /// `RemoveObserver(observer)`.
    ///
    /// # Panics
    ///
    /// Panics if `observer` was not added.
    pub fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        if let Some(core) = &self.core {
            core.remove_observer(observer);
        }
    }

    /// `RefreshConfig()`: refreshes the config and notifies the observers.
    pub fn refresh_config(&self) {
        if let Some(core) = &self.core {
            core.refresh_config();
        }
    }

    /// `SetDnsConfigServiceForTesting(service, done_cb)`. `done` runs on
    /// `reply_queue` after the service has been refreshed. The core must exist.
    pub fn set_dns_config_service_for_testing(
        &self,
        dns_config_service: DnsConfigService,
        done: Option<(TaskQueue, Box<dyn FnOnce()>)>,
    ) {
        debug_assert!(self.core.is_some());
        if let Some(core) = &self.core {
            core.set_dns_config_service_for_testing(dns_config_service, done);
        }
    }
}
