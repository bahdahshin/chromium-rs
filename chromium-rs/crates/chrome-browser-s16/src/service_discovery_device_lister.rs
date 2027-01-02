// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/local_discovery/service_discovery_device_lister.{h,cc}`.
//!
//! The C++ `Delegate` pointer is kept as a [`Weak`], so that a delegate that is
//! gone is not called. The client is shared, since the watcher and the resolvers
//! are created from it and the callbacks also use it. The callbacks hold a
//! [`Weak`] to the lister's state, as the C++ callbacks hold a `WeakPtr`.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chrome_browser_s6::service_discovery_client::{
    RequestStatus, ServiceDescription, ServiceDiscoveryClient, ServiceResolver, ServiceWatcher,
    UpdateType, UpdatedCallback,
};

/// `ServiceDiscoveryDeviceLister::Delegate`: receives the list updates.
pub trait ServiceDiscoveryDeviceListerDelegate {
    fn on_device_changed(
        &self,
        service_type: &str,
        added: bool,
        service_description: &ServiceDescription,
    );
    /// Not guaranteed to be called after `on_device_changed`.
    fn on_device_removed(&self, service_type: &str, service_name: &str);
    fn on_device_cache_flushed(&self, service_type: &str);
    fn on_permission_rejected(&self);
}

/// A watcher that the lister calls. It is shared, so that the slot is not
/// borrowed while the watcher runs, and a callback may replace the slot.
type SharedWatcher = Rc<RefCell<Box<dyn ServiceWatcher>>>;

/// The state that the callbacks share with the lister.
struct Shared {
    delegate: Weak<dyn ServiceDiscoveryDeviceListerDelegate>,
    service_discovery_client: Rc<RefCell<dyn ServiceDiscoveryClient>>,
    service_type: String,
    service_watcher: RefCell<Option<SharedWatcher>>,
    resolvers: RefCell<BTreeMap<String, Box<dyn ServiceResolver>>>,
}

/// `ServiceDiscoveryDeviceLister` (the only implementation, `Create`).
pub struct ServiceDiscoveryDeviceLister {
    shared: Rc<Shared>,
}

impl ServiceDiscoveryDeviceLister {
    /// `Create`: lists the devices of type `service_type`. `delegate` receives
    /// the callbacks, and `service_discovery_client` is the source of the traffic.
    pub fn create(
        delegate: Weak<dyn ServiceDiscoveryDeviceListerDelegate>,
        service_discovery_client: Rc<RefCell<dyn ServiceDiscoveryClient>>,
        service_type: &str,
    ) -> Self {
        Self {
            shared: Rc::new(Shared {
                delegate,
                service_discovery_client,
                service_type: service_type.to_owned(),
                service_watcher: RefCell::new(None),
                resolvers: RefCell::new(BTreeMap::new()),
            }),
        }
    }

    /// `Start`.
    pub fn start(&self) {
        create_service_watcher(&self.shared);
    }

    /// `DiscoverNewDevices`.
    ///
    /// # Panics
    ///
    /// Panics if `start` has not been called.
    pub fn discover_new_devices(&self) {
        let watcher = self.shared.service_watcher.borrow().clone();
        let Some(watcher) = watcher else {
            panic!("discover_new_devices before start");
        };
        watcher.borrow_mut().discover_new_services();
    }

    /// `service_type`.
    pub fn service_type(&self) -> &str {
        &self.shared.service_type
    }
}

/// `CreateServiceWatcher`: creates the watcher, replacing any earlier one, and
/// starts it.
fn create_service_watcher(shared: &Rc<Shared>) {
    let weak = Rc::downgrade(shared);
    let callback: UpdatedCallback = Rc::new(move |update, service_name: &str| {
        if let Some(shared) = weak.upgrade() {
            on_service_updated(&shared, update, service_name);
        }
    });
    let watcher = shared
        .service_discovery_client
        .borrow_mut()
        .create_service_watcher(&shared.service_type, callback);
    let watcher: SharedWatcher = Rc::new(RefCell::new(watcher));
    // The new watcher replaces the earlier one, which is destroyed, before the
    // new one starts, as in the C++ assignment.
    let earlier = shared.service_watcher.replace(Some(Rc::clone(&watcher)));
    drop(earlier);
    // `start` may call back into the lister, which may replace the watcher. No
    // borrow of the slot is held, and the calls that follow go to the watcher
    // that is in the slot then, as the C++ member does.
    watcher.borrow_mut().start();
    let current = shared.service_watcher.borrow().clone();
    if let Some(current) = current {
        current.borrow_mut().set_actively_refresh_services(true);
    }
}

/// `OnServiceUpdated`.
fn on_service_updated(shared: &Rc<Shared>, update: UpdateType, service_name: &str) {
    if update == UpdateType::PermissionRejected {
        let cleared = std::mem::take(&mut *shared.resolvers.borrow_mut());
        drop(cleared);
        if let Some(delegate) = shared.delegate.upgrade() {
            delegate.on_permission_rejected();
        }
        return;
    }
    if update == UpdateType::Invalidated {
        let cleared = std::mem::take(&mut *shared.resolvers.borrow_mut());
        drop(cleared);
        create_service_watcher(shared);
        if let Some(delegate) = shared.delegate.upgrade() {
            delegate.on_device_cache_flushed(&shared.service_type);
        }
        return;
    }
    if update == UpdateType::Removed {
        if let Some(delegate) = shared.delegate.upgrade() {
            delegate.on_device_removed(&shared.service_type, service_name);
        }
        return;
    }
    // If there is already a resolver working on this service, do not add one.
    if shared.resolvers.borrow().contains_key(service_name) {
        return;
    }
    let added = update == UpdateType::Added;
    let weak = Rc::downgrade(shared);
    let name = service_name.to_owned();
    let resolver = shared
        .service_discovery_client
        .borrow_mut()
        .create_service_resolver(
            service_name,
            Box::new(move |status, service_description: &ServiceDescription| {
                if let Some(shared) = weak.upgrade() {
                    on_resolve_complete(&shared, added, &name, status, service_description);
                }
            }),
        );
    let mut resolver = resolver;
    resolver.start_resolving();
    let displaced = shared
        .resolvers
        .borrow_mut()
        .insert(service_name.to_owned(), resolver);
    drop(displaced);
}

/// `OnResolveComplete`.
fn on_resolve_complete(
    shared: &Rc<Shared>,
    added: bool,
    service_name: &str,
    status: RequestStatus,
    service_description: &ServiceDescription,
) {
    if status == RequestStatus::Success {
        if let Some(delegate) = shared.delegate.upgrade() {
            delegate.on_device_changed(&shared.service_type, added, service_description);
        }
    }
    // A failed resolution is not retried, as in C++.
    let removed = shared.resolvers.borrow_mut().remove(service_name);
    drop(removed);
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrome_browser_s6::service_discovery_client::ServiceDescription as Description;
    use chrome_browser_s6::service_discovery_client::{
        IpAddressCallback, LocalDomainResolver, ResolveCompleteCallback,
    };
    use chromium_base::time::Time;
    use net_base_s1::ip_address::IPAddress;
    use net_base_s2::address_family::AddressFamily;

    const SERVICE_TYPE: &str = "mock_service_type";

    /// Holds the watcher callback and the last resolver, so that a test can
    /// simulate updates.
    #[derive(Default)]
    struct FakeState {
        watcher_callback: Option<UpdatedCallback>,
        resolver_callback: Option<ResolveCompleteCallback>,
        created_watchers: usize,
        /// The next watcher reports an invalidation from inside `start`.
        invalidate_on_start: bool,
    }

    struct FakeWatcher {
        callback: UpdatedCallback,
        state: Rc<RefCell<FakeState>>,
    }

    impl ServiceWatcher for FakeWatcher {
        fn start(&mut self) {
            let invalidate =
                std::mem::replace(&mut self.state.borrow_mut().invalidate_on_start, false);
            if invalidate {
                (self.callback)(UpdateType::Invalidated, "");
            }
        }
        fn discover_new_services(&mut self) {}
        fn set_actively_refresh_services(&mut self, _actively_refresh_services: bool) {}
        fn get_service_type(&self) -> String {
            SERVICE_TYPE.to_owned()
        }
    }

    struct FakeResolver;

    impl ServiceResolver for FakeResolver {
        fn start_resolving(&mut self) {}
        fn get_name(&self) -> String {
            String::new()
        }
    }

    struct FakeLocalDomainResolver;

    impl LocalDomainResolver for FakeLocalDomainResolver {
        fn start(&mut self) {}
    }

    struct FakeClient {
        state: Rc<RefCell<FakeState>>,
    }

    impl ServiceDiscoveryClient for FakeClient {
        fn create_service_watcher(
            &mut self,
            _service_type: &str,
            callback: UpdatedCallback,
        ) -> Box<dyn ServiceWatcher> {
            let mut state = self.state.borrow_mut();
            state.watcher_callback = Some(callback.clone());
            state.created_watchers += 1;
            Box::new(FakeWatcher {
                callback,
                state: Rc::clone(&self.state),
            })
        }

        fn create_service_resolver(
            &mut self,
            _service_name: &str,
            callback: ResolveCompleteCallback,
        ) -> Box<dyn ServiceResolver> {
            // The resolver is stored in the test state, so that it can complete.
            self.state.borrow_mut().resolver_callback = Some(callback);
            Box::new(FakeResolver)
        }

        fn create_local_domain_resolver(
            &mut self,
            _domain: &str,
            _address_family: AddressFamily,
            _callback: IpAddressCallback,
        ) -> Box<dyn LocalDomainResolver> {
            Box::new(FakeLocalDomainResolver)
        }
    }

    #[derive(Debug, PartialEq, Eq)]
    enum Call {
        Changed(String, bool, String),
        Removed(String, String),
        Flushed(String),
        PermissionRejected,
    }

    #[derive(Default)]
    struct RecordingDelegate {
        calls: RefCell<Vec<Call>>,
    }

    impl ServiceDiscoveryDeviceListerDelegate for RecordingDelegate {
        fn on_device_changed(
            &self,
            service_type: &str,
            added: bool,
            service_description: &ServiceDescription,
        ) {
            self.calls.borrow_mut().push(Call::Changed(
                service_type.to_owned(),
                added,
                service_description.service_name.clone(),
            ));
        }
        fn on_device_removed(&self, service_type: &str, service_name: &str) {
            self.calls.borrow_mut().push(Call::Removed(
                service_type.to_owned(),
                service_name.to_owned(),
            ));
        }
        fn on_device_cache_flushed(&self, service_type: &str) {
            self.calls
                .borrow_mut()
                .push(Call::Flushed(service_type.to_owned()));
        }
        fn on_permission_rejected(&self) {
            self.calls.borrow_mut().push(Call::PermissionRejected);
        }
    }

    fn fixture() -> (
        Rc<RecordingDelegate>,
        Rc<RefCell<FakeState>>,
        ServiceDiscoveryDeviceLister,
    ) {
        fixture_with(FakeState::default())
    }

    fn fixture_with(
        initial: FakeState,
    ) -> (
        Rc<RecordingDelegate>,
        Rc<RefCell<FakeState>>,
        ServiceDiscoveryDeviceLister,
    ) {
        let delegate = Rc::new(RecordingDelegate::default());
        let state = Rc::new(RefCell::new(initial));
        let client: Rc<RefCell<dyn ServiceDiscoveryClient>> = Rc::new(RefCell::new(FakeClient {
            state: Rc::clone(&state),
        }));
        let delegate_dyn: Rc<dyn ServiceDiscoveryDeviceListerDelegate> = delegate.clone();
        let lister = ServiceDiscoveryDeviceLister::create(
            Rc::downgrade(&delegate_dyn),
            client,
            SERVICE_TYPE,
        );
        lister.start();
        (delegate, state, lister)
    }

    fn update(state: &Rc<RefCell<FakeState>>, update: UpdateType, name: &str) {
        let callback = state.borrow().watcher_callback.clone();
        if let Some(callback) = callback {
            callback(update, name);
        }
    }

    fn complete_resolve(state: &Rc<RefCell<FakeState>>, service_name: &str) {
        let callback = state.borrow_mut().resolver_callback.take();
        if let Some(callback) = callback {
            let description = Description {
                service_name: service_name.to_owned(),
                address: Default::default(),
                metadata: Vec::new(),
                ip_address: IPAddress::default(),
                last_seen: Time::default(),
            };
            callback(RequestStatus::Success, &description);
        }
    }

    #[test]
    fn on_services_updated() {
        let (delegate, state, _lister) = fixture();
        let service_name = "name";

        update(&state, UpdateType::Removed, service_name);
        assert_eq!(
            delegate.calls.borrow().last(),
            Some(&Call::Removed(
                SERVICE_TYPE.to_owned(),
                service_name.to_owned()
            ))
        );

        update(&state, UpdateType::Invalidated, "");
        assert_eq!(
            delegate.calls.borrow().last(),
            Some(&Call::Flushed(SERVICE_TYPE.to_owned()))
        );
        assert_eq!(state.borrow().created_watchers, 2);

        update(&state, UpdateType::PermissionRejected, service_name);
        assert_eq!(
            delegate.calls.borrow().last(),
            Some(&Call::PermissionRejected)
        );

        update(&state, UpdateType::Added, service_name);
        complete_resolve(&state, service_name);
        assert_eq!(
            delegate.calls.borrow().last(),
            Some(&Call::Changed(
                SERVICE_TYPE.to_owned(),
                true,
                service_name.to_owned()
            ))
        );
        assert_eq!(delegate.calls.borrow().len(), 4);
    }

    #[test]
    fn a_watcher_that_reports_while_starting_is_replaced() {
        let (delegate, state, _lister) = fixture_with(FakeState {
            invalidate_on_start: true,
            ..FakeState::default()
        });
        // The first watcher reports from `start`, and the lister replaces it with
        // a second one, which does not report.
        assert_eq!(state.borrow().created_watchers, 2);
        assert_eq!(
            delegate.calls.borrow().as_slice(),
            [Call::Flushed(SERVICE_TYPE.to_owned())]
        );
    }
}
