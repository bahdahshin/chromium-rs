// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/browser/sync/safe_browsing_sync_observer_impl.{h,cc}`.
//!
//! The C++ class observes `syncer::SyncService` with a `ScopedObservation`. The
//! service is not ported as a class, so the calls that the class makes on it are
//! the trait [`SyncServiceObservable`]. The observation is the value that
//! [`SyncServiceObservable::observe`] returns: dropping it ends the observation,
//! as the destructor of the `ScopedObservation` does.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use components_safe_browsing_s1::safe_browsing_sync_observer::{
    Callback, SafeBrowsingSyncObserver,
};
use components_sync_s2::service::sync_service_observer::SyncServiceObserver;

/// The calls that the class makes on `syncer::SyncService`.
pub trait SyncServiceObservable {
    /// `GetUserSettings()->GetSelectedTypes().Has(UserSelectableType::kHistory)`.
    fn is_history_selected(&self) -> bool;

    /// `ScopedObservation::Observe(sync_service)`: the service calls `observer`
    /// on its state changes until the returned value is dropped. The service
    /// holds only a `Weak` reference, as the C++ service holds a raw pointer
    /// that the observer removes on destruction.
    fn observe(
        &self,
        observer: Weak<dyn SyncServiceObserver<SyncService = dyn SyncServiceObservable>>,
    ) -> Box<dyn Any>;
}

/// The state of the class, which the service reaches through a `Weak` reference.
struct Inner {
    /// `callback_`: the callback that runs when the history sync state changes.
    callback: RefCell<Option<Callback>>,
    /// `is_history_sync_enabled_`.
    is_history_sync_enabled: Cell<bool>,
    /// `sync_service_observer_`: the observation, or `None` once it was reset.
    observation: RefCell<Option<Box<dyn Any>>>,
}

impl SyncServiceObserver for Inner {
    type SyncService = dyn SyncServiceObservable;

    /// `OnStateChanged`.
    fn on_state_changed(&self, sync: &(dyn SyncServiceObservable + 'static)) {
        let is_history_sync_enabled = sync.is_history_selected();
        if is_history_sync_enabled == self.is_history_sync_enabled.get() {
            return;
        }
        self.is_history_sync_enabled.set(is_history_sync_enabled);
        // The borrow ends before the callback runs, since the callback may use
        // this object.
        let callback = self.callback.borrow().clone();
        if let Some(callback) = callback {
            callback();
        }
    }

    /// `OnSyncShutdown`: ends the observation.
    fn on_sync_shutdown(&self, _sync: &(dyn SyncServiceObservable + 'static)) {
        let observation = self.observation.borrow_mut().take();
        drop(observation);
    }
}

/// `SafeBrowsingSyncObserverImpl`: observes sync events and notifies the
/// observer.
pub struct SafeBrowsingSyncObserverImpl {
    inner: Rc<Inner>,
}

impl SafeBrowsingSyncObserverImpl {
    /// Creates the observer. `sync_service` can be absent, as in tests and in
    /// Incognito. Then the observer never runs its callback.
    pub fn new(sync_service: Option<&dyn SyncServiceObservable>) -> Self {
        let inner = Rc::new(Inner {
            callback: RefCell::new(None),
            is_history_sync_enabled: Cell::new(false),
            observation: RefCell::new(None),
        });
        if let Some(sync_service) = sync_service {
            let observer: Weak<dyn SyncServiceObserver<SyncService = dyn SyncServiceObservable>> =
                Rc::downgrade(&inner)
                    as Weak<dyn SyncServiceObserver<SyncService = dyn SyncServiceObservable>>;
            *inner.observation.borrow_mut() = Some(sync_service.observe(observer));
            inner
                .is_history_sync_enabled
                .set(sync_service.is_history_selected());
        }
        Self { inner }
    }

    /// `OnSyncShutdown` as the service calls it: ends the observation. The
    /// service calls the observer itself, so this is for tests of the class.
    pub fn on_sync_shutdown(&self, sync: &(dyn SyncServiceObservable + 'static)) {
        self.inner.on_sync_shutdown(sync);
    }

    /// `OnStateChanged` as the service calls it.
    pub fn on_state_changed(&self, sync: &(dyn SyncServiceObservable + 'static)) {
        self.inner.on_state_changed(sync);
    }
}

impl SafeBrowsingSyncObserver for SafeBrowsingSyncObserverImpl {
    /// `ObserveHistorySyncStateChanged`: replaces the callback.
    fn observe_history_sync_state_changed(&mut self, callback: Callback) {
        *self.inner.callback.borrow_mut() = Some(callback);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;

    /// The sync service of the tests. It is signed out at first. The service
    /// calls its observers on [`FakeSyncService::fire_state_changed`].
    struct FakeSyncService {
        signed_in: Cell<bool>,
        observers: ObserverRegistry,
    }

    /// The observers that the fake has.
    type ObserverRegistry =
        Rc<RefCell<Vec<Weak<dyn SyncServiceObserver<SyncService = dyn SyncServiceObservable>>>>>;

    /// The observation of the fake. Dropping it removes the observer from the
    /// service, as the `ScopedObservation` does.
    struct FakeObservation {
        observers: ObserverRegistry,
        observer: Weak<dyn SyncServiceObserver<SyncService = dyn SyncServiceObservable>>,
    }

    impl Drop for FakeObservation {
        fn drop(&mut self) {
            self.observers
                .borrow_mut()
                .retain(|observer| !observer.ptr_eq(&self.observer));
        }
    }

    impl FakeSyncService {
        fn new() -> Self {
            Self {
                signed_in: Cell::new(false),
                observers: Rc::new(RefCell::new(Vec::new())),
            }
        }

        fn set_signed_in(&self, signed_in: bool) {
            self.signed_in.set(signed_in);
        }

        /// `FireStateChanged`: calls every live observer.
        fn fire_state_changed(&self) {
            let observers: Vec<_> = self.observers.borrow().clone();
            for observer in observers {
                if let Some(observer) = observer.upgrade() {
                    observer.on_state_changed(self);
                }
            }
        }
    }

    impl SyncServiceObservable for FakeSyncService {
        fn is_history_selected(&self) -> bool {
            self.signed_in.get()
        }

        fn observe(
            &self,
            observer: Weak<dyn SyncServiceObserver<SyncService = dyn SyncServiceObservable>>,
        ) -> Box<dyn Any> {
            self.observers.borrow_mut().push(observer.clone());
            Box::new(FakeObservation {
                observers: Rc::clone(&self.observers),
                observer,
            })
        }
    }

    /// The fixture of the C++ test: `SignIn` and `SignOut` set the state and
    /// fire the change.
    fn sign_in(service: &FakeSyncService) {
        service.set_signed_in(true);
        service.fire_state_changed();
    }

    fn sign_out(service: &FakeSyncService) {
        service.set_signed_in(false);
        service.fire_state_changed();
    }

    #[test]
    fn observe_sync_state() {
        let service = FakeSyncService::new();
        let mut observer = SafeBrowsingSyncObserverImpl::new(Some(&service));
        let invoke_count = Rc::new(Cell::new(0));
        let count = Rc::clone(&invoke_count);
        observer.observe_history_sync_state_changed(Rc::new(move || {
            count.set(count.get() + 1);
        }));

        sign_in(&service);
        assert_eq!(invoke_count.get(), 1);
        sign_out(&service);
        assert_eq!(invoke_count.get(), 2);
        sign_out(&service);
        // Not invoked since the state didn't change.
        assert_eq!(invoke_count.get(), 2);
    }

    #[test]
    fn null_sync_service() {
        let service = FakeSyncService::new();
        let mut observer = SafeBrowsingSyncObserverImpl::new(None);
        let invoke_count = Rc::new(Cell::new(0));
        let count = Rc::clone(&invoke_count);
        observer.observe_history_sync_state_changed(Rc::new(move || {
            count.set(count.get() + 1);
        }));
        // The observer does not observe the service, so the change is not seen.
        sign_in(&service);
        assert_eq!(invoke_count.get(), 0);
    }

    #[test]
    fn null_callback() {
        let service = FakeSyncService::new();
        let _observer = SafeBrowsingSyncObserverImpl::new(Some(&service));
        sign_in(&service);
    }

    #[test]
    fn shutdown_ends_observation() {
        let service = FakeSyncService::new();
        let mut observer = SafeBrowsingSyncObserverImpl::new(Some(&service));
        let invoke_count = Rc::new(Cell::new(0));
        let count = Rc::clone(&invoke_count);
        observer.observe_history_sync_state_changed(Rc::new(move || {
            count.set(count.get() + 1);
        }));
        observer.on_sync_shutdown(&service);
        sign_in(&service);
        assert_eq!(invoke_count.get(), 0);
    }
}
