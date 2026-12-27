// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/url_request/url_request_context_getter.{h,cc}`: the base of
//! the objects that give out a `URLRequestContext` on the network thread.
//!
//! The C++ class is reference counted with a custom deleter that runs on the
//! network thread. Here the owner holds an `Rc` or `Arc` and the destructor
//! is `Drop`. The deleter's hop to the network thread is not ported, so the
//! owner must drop the last reference on the network thread.

use std::rc::Rc;

use chromium_base::observers::ObserverList;
use net_url_request_s1::url_request_context::URLRequestContext;

use crate::SingleThreadTaskRunner;

/// `net::URLRequestContextGetterObserver`. The header is not in any crate, so
/// only its method that the getter calls is here.
pub trait URLRequestContextGetterObserver {
    /// Called on the network thread, once, before the context is torn down.
    /// Observers must abort the requests that they own.
    fn on_context_shutting_down(&self);
}

/// `net::URLRequestContextGetter`. The owner implements it.
pub trait URLRequestContextGetter {
    /// `GetURLRequestContext()`. Must only be called on the network task
    /// runner. Once [`URLRequestContextGetterBase::notify_context_shutting_down`]
    /// has run, it must always return `None`. The context is not owned here.
    fn get_url_request_context(&self) -> Option<&URLRequestContext>;

    /// `GetNetworkTaskRunner()`: the thread on which the network IO happens,
    /// and on which the returned context may be used.
    fn get_network_task_runner(&self) -> Rc<dyn SingleThreadTaskRunner>;
}

/// The state that `URLRequestContextGetter` keeps: its observers.
#[derive(Default)]
pub struct URLRequestContextGetterBase {
    observer_list: ObserverList<dyn URLRequestContextGetterObserver>,
}

impl URLRequestContextGetterBase {
    /// `AddObserver`. Must only be called on the network thread.
    pub fn add_observer(
        &self,
        getter: &dyn URLRequestContextGetter,
        observer: &Rc<dyn URLRequestContextGetterObserver>,
    ) {
        debug_assert!(getter.get_network_task_runner().belongs_to_current_thread());
        self.observer_list.add(observer);
    }

    /// `RemoveObserver`. Must only be called on the network thread.
    pub fn remove_observer(
        &self,
        getter: &dyn URLRequestContextGetter,
        observer: &Rc<dyn URLRequestContextGetterObserver>,
    ) {
        debug_assert!(getter.get_network_task_runner().belongs_to_current_thread());
        self.observer_list.remove(observer);
    }

    /// `NotifyContextShuttingDown`. Must run once, before the context is torn
    /// down, on the network thread. The getter must already return `None`
    /// from `get_url_request_context`.
    pub fn notify_context_shutting_down(&self, getter: &dyn URLRequestContextGetter) {
        debug_assert!(getter.get_network_task_runner().belongs_to_current_thread());
        // Once shutdown starts, this must always return None.
        debug_assert!(getter.get_url_request_context().is_none());
        self.observer_list
            .notify(|observer| observer.on_context_shutting_down());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct Thread;
    impl SingleThreadTaskRunner for Thread {
        fn belongs_to_current_thread(&self) -> bool {
            true
        }
    }

    struct Getter;
    impl URLRequestContextGetter for Getter {
        fn get_url_request_context(&self) -> Option<&URLRequestContext> {
            None
        }
        fn get_network_task_runner(&self) -> Rc<dyn SingleThreadTaskRunner> {
            Rc::new(Thread)
        }
    }

    #[derive(Default)]
    struct Observer {
        notified: Cell<u32>,
    }
    impl URLRequestContextGetterObserver for Observer {
        fn on_context_shutting_down(&self) {
            self.notified.set(self.notified.get() + 1);
        }
    }

    #[test]
    fn notifies_observers_once_on_shutdown() {
        let base = URLRequestContextGetterBase::default();
        let getter = Getter;
        let observer = Rc::new(Observer::default());
        let observer_dyn: Rc<dyn URLRequestContextGetterObserver> = observer.clone();
        base.add_observer(&getter, &observer_dyn);
        base.notify_context_shutting_down(&getter);
        assert_eq!(observer.notified.get(), 1);

        base.remove_observer(&getter, &observer_dyn);
        base.notify_context_shutting_down(&getter);
        assert_eq!(observer.notified.get(), 1);
    }
}
