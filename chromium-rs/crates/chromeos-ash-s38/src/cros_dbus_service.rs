// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/ash/components/dbus/services/cros_dbus_service.h` and `.cc`.

use std::rc::Rc;
use std::thread::{self, ThreadId};

use dbus_s1::object_path::ObjectPath;
use dbus_s2::bus::{Bus, OnOwnershipCallback, ServiceOwnershipOptions};
use dbus_s2::transport::{ExportedObject, Transport};

/// The part of `dbus::Bus` that the service uses. `dbus_s2::bus::Bus` implements it,
/// and so can a fake bus in tests.
pub trait CrosBus: Sized {
    /// `Bus::GetExportedObject`.
    fn exported_object(self: &Rc<Self>, object_path: &ObjectPath) -> Rc<dyn ExportedObject>;

    /// `Bus::RequestOwnership`. `on_ownership` is called with the service name and
    /// whether the ownership was granted.
    fn request_ownership(
        self: &Rc<Self>,
        service_name: &str,
        options: ServiceOwnershipOptions,
        on_ownership: OnOwnershipCallback,
    );
}

impl<T: Transport> CrosBus for Bus<T>
where
    T::Message: 'static,
{
    fn exported_object(self: &Rc<Self>, object_path: &ObjectPath) -> Rc<dyn ExportedObject> {
        Bus::get_exported_object(self, object_path)
    }

    fn request_ownership(
        self: &Rc<Self>,
        service_name: &str,
        options: ServiceOwnershipOptions,
        on_ownership: OnOwnershipCallback,
    ) {
        Bus::request_ownership(self, service_name, options, on_ownership);
    }
}

/// `CrosDBusService::ServiceProviderInterface`: a service provider that exports
/// D-Bus methods.
pub trait ServiceProviderInterface {
    /// Starts the service provider. `exported_object` is used to export D-Bus
    /// methods.
    fn start(&mut self, exported_object: Rc<dyn ExportedObject>);
}

pub type ServiceProviderList = Vec<Box<dyn ServiceProviderInterface>>;

/// The service that runs inside Chrome. It exports the D-Bus methods of its
/// service providers. Without a bus it does nothing, as the stub of the C++.
pub struct CrosDBusService<B: CrosBus> {
    implementation: Option<CrosDBusServiceImpl<B>>,
}

/// The implementation used in production and in tests.
struct CrosDBusServiceImpl<B: CrosBus> {
    service_started: bool,
    origin_thread_id: ThreadId,
    bus: Rc<B>,
    service_name: String,
    object_path: ObjectPath,
    exported_object: Option<Rc<dyn ExportedObject>>,
    /// Service providers that form CrosDBusService.
    service_providers: ServiceProviderList,
}

impl<B: CrosBus> CrosDBusServiceImpl<B> {
    fn new(
        bus: Rc<B>,
        service_name: &str,
        object_path: &ObjectPath,
        service_providers: ServiceProviderList,
    ) -> Self {
        debug_assert!(!service_name.is_empty());
        debug_assert!(object_path.is_valid());
        Self {
            service_started: false,
            origin_thread_id: thread::current().id(),
            bus,
            service_name: service_name.to_owned(),
            object_path: object_path.clone(),
            exported_object: None,
            service_providers,
        }
    }

    /// Starts the D-Bus service.
    fn start(&mut self) {
        // Make sure we're running on the origin thread (i.e. the UI thread in
        // production).
        debug_assert!(self.on_origin_thread());
        debug_assert!(!self.service_started);

        // Methods must be exported before RequestOwnership is called:
        // https://crbug.com/874978
        let exported_object = self.bus.exported_object(&self.object_path);
        for provider in &mut self.service_providers {
            provider.start(Rc::clone(&exported_object));
        }
        self.exported_object = Some(exported_object);

        // There are some situations, described in http://crbug.com/234382#c27,
        // where processes on Linux can wind up stuck in an uninterruptible state
        // for tens of seconds. If this happens when Chrome is trying to exit, this
        // unkillable process can wind up clinging to ownership of |service_name_|
        // while the system is trying to restart the browser. This leads to a fatal
        // situation if we don't allow the new browser instance to replace the old
        // as the owner of |service_name_| as seen in http://crbug.com/234382.
        // Hence, REQUIRE_PRIMARY_ALLOW_REPLACEMENT.
        self.bus.request_ownership(
            &self.service_name,
            ServiceOwnershipOptions::RequirePrimaryAllowReplacement,
            Box::new(on_ownership),
        );
        self.service_started = true;
    }

    /// Returns true if the current thread is on the origin thread.
    fn on_origin_thread(&self) -> bool {
        thread::current().id() == self.origin_thread_id
    }
}

/// `CrosDBusService::OnOwnership`: ownership of the service name is required.
fn on_ownership(service_name: &str, success: bool) {
    // LOG_IF(FATAL, !success).
    assert!(success, "Failed to own: {service_name}");
}

/// Creates, starts, and returns a new instance owning `service_name` and
/// exporting `service_providers`'s methods on `object_path`. If `system_bus` is
/// `None`, a stub that does nothing is returned.
pub fn create<B: CrosBus>(
    system_bus: Option<&Rc<B>>,
    service_name: &str,
    object_path: &ObjectPath,
    service_providers: ServiceProviderList,
) -> CrosDBusService<B> {
    match system_bus {
        None => CrosDBusService {
            implementation: None,
        },
        Some(bus) => create_real_impl(bus, service_name, object_path, service_providers),
    }
}

/// Creates a `ServiceProviderList` containing a single provider.
pub fn create_service_provider_list(
    provider: Box<dyn ServiceProviderInterface>,
) -> ServiceProviderList {
    vec![provider]
}

/// Creates, starts, and returns a real implementation that uses `bus`. Called by
/// [`create`], and directly by tests that need a non-stub implementation.
pub fn create_real_impl<B: CrosBus>(
    bus: &Rc<B>,
    service_name: &str,
    object_path: &ObjectPath,
    service_providers: ServiceProviderList,
) -> CrosDBusService<B> {
    let mut service =
        CrosDBusServiceImpl::new(Rc::clone(bus), service_name, object_path, service_providers);
    service.start();
    CrosDBusService {
        implementation: Some(service),
    }
}

impl<B: CrosBus> CrosDBusService<B> {
    /// Whether this is the started real implementation, and not the stub.
    pub fn is_started(&self) -> bool {
        self.implementation
            .as_ref()
            .is_some_and(|service| service.service_started && service.exported_object.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Records the calls that the service makes on the bus.
    #[derive(Default)]
    struct FakeBus {
        calls: RefCell<Vec<String>>,
        last_exported: RefCell<Option<Rc<dyn ExportedObject>>>,
        ownership: RefCell<Option<OnOwnershipCallback>>,
    }

    struct FakeExportedObject;

    impl ExportedObject for FakeExportedObject {
        fn unregister(&self) {}
    }

    impl CrosBus for FakeBus {
        fn exported_object(self: &Rc<Self>, object_path: &ObjectPath) -> Rc<dyn ExportedObject> {
            self.calls
                .borrow_mut()
                .push(format!("exported_object:{}", object_path.value()));
            let exported: Rc<dyn ExportedObject> = Rc::new(FakeExportedObject);
            *self.last_exported.borrow_mut() = Some(Rc::clone(&exported));
            exported
        }

        fn request_ownership(
            self: &Rc<Self>,
            service_name: &str,
            options: ServiceOwnershipOptions,
            on_ownership: OnOwnershipCallback,
        ) {
            self.calls.borrow_mut().push(format!(
                "request_ownership:{service_name}:{}",
                options.flags()
            ));
            *self.ownership.borrow_mut() = Some(on_ownership);
        }
    }

    /// Records whether it was started, and with which exported object.
    struct MockProxyResolutionService {
        started_with: Rc<RefCell<Vec<Rc<dyn ExportedObject>>>>,
        bus_calls: Rc<FakeBus>,
    }

    impl ServiceProviderInterface for MockProxyResolutionService {
        fn start(&mut self, exported_object: Rc<dyn ExportedObject>) {
            // Start must come after the export and before the ownership request.
            assert_eq!(
                self.bus_calls.calls.borrow().as_slice(),
                ["exported_object:/org/example/TestService"]
            );
            self.started_with.borrow_mut().push(exported_object);
        }
    }

    #[test]
    fn start_exports_then_starts_providers_then_requests_ownership() {
        let bus = Rc::new(FakeBus::default());
        let started_with = Rc::new(RefCell::new(Vec::new()));
        let provider = MockProxyResolutionService {
            started_with: Rc::clone(&started_with),
            bus_calls: Rc::clone(&bus),
        };
        let providers = create_service_provider_list(Box::new(provider));

        let service = create_real_impl(
            &bus,
            "org.example.TestService",
            &ObjectPath::new("/org/example/TestService"),
            providers,
        );

        assert!(service.is_started());
        assert_eq!(
            bus.calls.borrow().as_slice(),
            [
                "exported_object:/org/example/TestService".to_owned(),
                format!(
                    "request_ownership:org.example.TestService:{}",
                    ServiceOwnershipOptions::RequirePrimaryAllowReplacement.flags()
                ),
            ]
        );
        let last = bus.last_exported.borrow().clone().expect("object exported");
        let started = started_with.borrow();
        assert_eq!(started.len(), 1);
        assert!(Rc::ptr_eq(&started[0], &last));
    }

    #[test]
    fn stub_does_nothing_without_a_bus() {
        let service: CrosDBusService<FakeBus> = create(
            None,
            "org.example.TestService",
            &ObjectPath::new("/org/example/TestService"),
            Vec::new(),
        );
        assert!(!service.is_started());
    }

    #[test]
    #[should_panic(expected = "Failed to own: org.example.TestService")]
    fn losing_ownership_is_fatal() {
        let bus = Rc::new(FakeBus::default());
        let _service = create_real_impl(
            &bus,
            "org.example.TestService",
            &ObjectPath::new("/org/example/TestService"),
            Vec::new(),
        );
        let callback = bus
            .ownership
            .borrow_mut()
            .take()
            .expect("ownership requested");
        callback("org.example.TestService", false);
    }
}
