// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/url_request/url_request_context_getter.{h,cc}`: the base of
//! the objects that give out a `URLRequestContext` on the network thread.
//!
//! The C++ class is reference counted with a custom deleter that runs on the
//! network thread: `OnDestruct` deletes the object there, or posts the delete
//! with `DeleteSoon`. [`on_destruct`] is that deleter, and [`NetworkThreadDrop`]
//! runs it from `Drop`, so the owner's drop hops to the network thread.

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

/// `URLRequestContextGetter::OnDestruct()`: drops `getter` on the network
/// thread. When the caller is on that thread, the drop runs now. Otherwise the
/// drop is posted with `delete_soon`. If the runner gives the task back, the
/// getter is leaked, as the C++ leaks the object and logs a warning.
pub fn on_destruct<G: Send + 'static>(getter: G, network_task_runner: &dyn SingleThreadTaskRunner) {
    if network_task_runner.belongs_to_current_thread() {
        drop(getter);
        return;
    }
    let task: Box<dyn FnOnce() + Send> = Box::new(move || drop(getter));
    if let Err(task) = network_task_runner.delete_soon(task) {
        // Leak the getter. Some getters can only be deleted on their own thread.
        std::mem::forget(task);
    }
}

/// Owns a getter and runs [`on_destruct`] when it is dropped, so that the
/// owner's drop hops to the network thread.
pub struct NetworkThreadDrop<G: Send + 'static> {
    getter: Option<G>,
    network_task_runner: Rc<dyn SingleThreadTaskRunner>,
}

impl<G: Send + 'static> NetworkThreadDrop<G> {
    /// Owns `getter`, whose drop must run on `network_task_runner`.
    pub fn new(getter: G, network_task_runner: Rc<dyn SingleThreadTaskRunner>) -> Self {
        Self {
            getter: Some(getter),
            network_task_runner,
        }
    }

    /// The getter.
    pub fn get(&self) -> Option<&G> {
        self.getter.as_ref()
    }
}

impl<G: Send + 'static> Drop for NetworkThreadDrop<G> {
    fn drop(&mut self) {
        if let Some(getter) = self.getter.take() {
            on_destruct(getter, self.network_task_runner.as_ref());
        }
    }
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

    /// A getter that counts its drops.
    struct Probe(std::sync::Arc<std::sync::atomic::AtomicUsize>);
    impl Drop for Probe {
        fn drop(&mut self) {
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    }

    /// A runner that is on another thread: it gives tasks back.
    struct OtherThread;
    impl SingleThreadTaskRunner for OtherThread {
        fn belongs_to_current_thread(&self) -> bool {
            false
        }
    }

    #[test]
    fn on_destruct_runs_now_on_the_network_thread() {
        let count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        on_destruct(Probe(count.clone()), &Thread);
        assert_eq!(count.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    #[test]
    fn on_destruct_leaks_the_getter_when_the_thread_is_gone() {
        let count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        on_destruct(Probe(count.clone()), &OtherThread);
        // The runner refused the task, so the getter is not dropped.
        assert_eq!(count.load(std::sync::atomic::Ordering::SeqCst), 0);
    }

    #[test]
    fn network_thread_drop_drops_on_the_network_thread() {
        let count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        {
            let owner = NetworkThreadDrop::new(Probe(count.clone()), Rc::new(Thread));
            assert!(owner.get().is_some());
        }
        assert_eq!(count.load(std::sync::atomic::Ordering::SeqCst), 1);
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
