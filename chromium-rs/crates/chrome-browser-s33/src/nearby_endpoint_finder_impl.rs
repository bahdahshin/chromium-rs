// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/secure_channel/nearby_endpoint_finder_impl.{h,cc}`.
//!
//! The finder starts Nearby Connections discovery, injects a Bluetooth endpoint
//! that carries the EID of the device, and reports the endpoint when it is
//! discovered. The Nearby Connections service is taken as [`NearbyConnections`].
//!
//! The service reports back through callbacks. Each one holds a `Weak` to the
//! finder, so the finder is not kept alive by its own requests. The listener of
//! the discovery is a small target that holds a `Weak` too, as the Mojo receiver
//! of the C++ class is bound to the class itself.
//!
//! The C++ keeps the finder in a `std::unique_ptr`. Here a finder is an
//! `Rc<RefCell<...>>`, since the callbacks must reach it, and
//! [`NearbyEndpointFinderImpl::create`] returns that `Rc`.

use std::cell::RefCell;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::rc::{Rc, Weak};

use chrome_browser_s23::nearby_endpoint_finder::{NearbyEndpointFinder, NearbyEndpointFinderState};
use chromeos_ash_s41::util_histogram_util::{
    record_inject_endpoint_result, record_start_discovery_result, record_stop_discovery_result,
};
use chromium_base::metrics::Histograms;
use chromium_base::strings::base64_encode;
use chromium_mojom::chromeos::ash::services::nearby::public::mojom::nearby_connections_types::{
    DiscoveredEndpointInfo, DiscoveryOptions, MediumSelection, Status, Strategy,
};

/// `mojom::kServiceId` of `nearby_connector.mojom`.
pub const SERVICE_ID: &str = "secure_channel";
/// `kEndpointIdLength`.
const ENDPOINT_ID_LENGTH: usize = 4;
/// `kEndpointInfoLength`.
const ENDPOINT_INFO_LENGTH: usize = 4;

/// The `::nearby::connections::mojom::NearbyConnections` service, as this file
/// uses it. Each call reports its status through the callback.
pub trait NearbyConnections {
    /// `StartDiscovery`.
    fn start_discovery(
        &self,
        service_id: &str,
        options: DiscoveryOptions,
        listener: Rc<dyn EndpointDiscoveryListener>,
        on_result: Box<dyn FnOnce(Status)>,
    );
    /// `StopDiscovery`.
    fn stop_discovery(&self, service_id: &str, on_result: Box<dyn FnOnce(Status)>);
    /// `InjectBluetoothEndpoint`.
    fn inject_bluetooth_endpoint(
        &self,
        service_id: &str,
        endpoint_id: &str,
        endpoint_info: &[u8],
        remote_bluetooth_address: &[u8],
        on_result: Box<dyn FnOnce(Status)>,
    );
}

/// `EndpointDiscoveryListener`: what the service reports about endpoints.
pub trait EndpointDiscoveryListener {
    fn on_endpoint_found(&self, endpoint_id: &str, info: DiscoveredEndpointInfo);
    fn on_endpoint_lost(&self, endpoint_id: &str);
}

/// Creates the finders. A test can replace the factory for the process, which
/// is a thread-local here, since the factory is not `Send`.
pub trait EndpointFinderFactory {
    fn create_instance(
        &self,
        nearby_connections: Rc<dyn NearbyConnections>,
        histograms: Histograms,
    ) -> Rc<RefCell<dyn NearbyEndpointFinder>>;
}

thread_local! {
    /// `g_test_factory`.
    static TEST_FACTORY: RefCell<Option<Rc<dyn EndpointFinderFactory>>> = const { RefCell::new(None) };
}

/// `NearbyEndpointFinderImpl::Factory::SetFactoryForTesting`. `None` restores
/// the default.
pub fn set_factory_for_testing(test_factory: Option<Rc<dyn EndpointFinderFactory>>) {
    TEST_FACTORY.with(|factory| *factory.borrow_mut() = test_factory);
}

/// `NearbyEndpointFinderImpl::Factory::Create`.
pub fn create(
    nearby_connections: Rc<dyn NearbyConnections>,
    histograms: Histograms,
) -> Rc<RefCell<dyn NearbyEndpointFinder>> {
    let test_factory = TEST_FACTORY.with(|factory| factory.borrow().clone());
    match test_factory {
        Some(factory) => factory.create_instance(nearby_connections, histograms),
        None => NearbyEndpointFinderImpl::create(nearby_connections, histograms),
    }
}

/// `n` random bytes. The standard library seeds each `RandomState` from the
/// operating system.
fn random_bytes(n: usize) -> Vec<u8> {
    let state = RandomState::new();
    let mut bytes = Vec::with_capacity(n + 8);
    let mut counter = 0_usize;
    while bytes.len() < n {
        let mut hasher = state.build_hasher();
        hasher.write_usize(counter);
        bytes.extend_from_slice(&hasher.finish().to_le_bytes());
        counter += 1;
    }
    bytes.truncate(n);
    bytes
}

/// `GenerateEndpointId`: the first characters of the Base64 of random bytes.
fn generate_endpoint_id() -> String {
    let raw_endpoint_info = random_bytes(ENDPOINT_ID_LENGTH);
    base64_encode(&raw_endpoint_info)
        .chars()
        .take(ENDPOINT_ID_LENGTH)
        .collect()
}

/// `GenerateEndpointInfo`: version 1 and the two first bytes of the EID. Random
/// bytes if the EID is shorter than two bytes.
fn generate_endpoint_info(eid: &[u8]) -> Vec<u8> {
    match eid {
        [first, second, ..] => vec![1, *first, *second],
        _ => random_bytes(ENDPOINT_INFO_LENGTH),
    }
}

/// `OnStopDiscoveryDestructorResult`.
fn on_stop_discovery_destructor_result(histograms: &Histograms, status: Status) {
    record_stop_discovery_result(histograms, status);
    // The C++ logs a warning for a failure here. The log is not ported.
}

/// The endpoint finder that uses Nearby Connections.
pub struct NearbyEndpointFinderImpl {
    base: NearbyEndpointFinderState,
    nearby_connections: Rc<dyn NearbyConnections>,
    histograms: Histograms,
    is_discovery_active: bool,
    endpoint_id: String,
    endpoint_info: Vec<u8>,
    weak_self: Weak<RefCell<Self>>,
}

/// The target of the discovery listener. It holds a `Weak` to the finder.
struct ListenerTarget {
    finder: Weak<RefCell<NearbyEndpointFinderImpl>>,
}

impl EndpointDiscoveryListener for ListenerTarget {
    fn on_endpoint_found(&self, endpoint_id: &str, info: DiscoveredEndpointInfo) {
        if let Some(finder) = self.finder.upgrade() {
            NearbyEndpointFinderImpl::on_endpoint_found(&finder, endpoint_id, info);
        }
    }

    fn on_endpoint_lost(&self, _endpoint_id: &str) {}
}

impl NearbyEndpointFinderImpl {
    /// Creates a finder. It is not started until `find_endpoint` is called.
    pub fn create(
        nearby_connections: Rc<dyn NearbyConnections>,
        histograms: Histograms,
    ) -> Rc<RefCell<dyn NearbyEndpointFinder>> {
        Self::new(nearby_connections, histograms)
    }

    /// The constructor. The endpoint id is random.
    fn new(
        nearby_connections: Rc<dyn NearbyConnections>,
        histograms: Histograms,
    ) -> Rc<RefCell<Self>> {
        Rc::new_cyclic(|weak| {
            RefCell::new(Self {
                base: NearbyEndpointFinderState::default(),
                nearby_connections,
                histograms,
                is_discovery_active: false,
                endpoint_id: generate_endpoint_id(),
                endpoint_info: Vec::new(),
                weak_self: weak.clone(),
            })
        })
    }

    /// `OnEndpointFound`. Only an endpoint with this finder's endpoint id and
    /// endpoint info stops the discovery. A missing info never matches.
    fn on_endpoint_found(
        this: &Rc<RefCell<Self>>,
        endpoint_id: &str,
        info: DiscoveredEndpointInfo,
    ) {
        let (nearby, weak, matches) = {
            let finder = this.borrow();
            let matches =
                finder.endpoint_id == endpoint_id && finder.endpoint_info == info.endpoint_info;
            (
                Rc::clone(&finder.nearby_connections),
                finder.weak_self.clone(),
                matches,
            )
        };
        if !matches {
            return;
        }
        nearby.stop_discovery(
            SERVICE_ID,
            Box::new(move |status| {
                if let Some(finder) = weak.upgrade() {
                    finder
                        .borrow_mut()
                        .on_stop_discovery_result(Some(info), status);
                }
            }),
        );
    }

    /// `OnStartDiscoveryResult`.
    fn on_start_discovery_result(&mut self, status: Status) {
        record_start_discovery_result(&self.histograms, status);
        if status != Status::kSuccess {
            self.is_discovery_active = false;
            self.notify_endpoint_discovery_failure(status);
            return;
        }
        let weak = self.weak_self.clone();
        let nearby = Rc::clone(&self.nearby_connections);
        nearby.inject_bluetooth_endpoint(
            SERVICE_ID,
            &self.endpoint_id,
            &self.endpoint_info,
            self.base.remote_device_bluetooth_address(),
            Box::new(move |status| {
                if let Some(finder) = weak.upgrade() {
                    finder
                        .borrow_mut()
                        .on_inject_bluetooth_endpoint_result(status);
                }
            }),
        );
    }

    /// `OnInjectBluetoothEndpointResult`.
    fn on_inject_bluetooth_endpoint_result(&mut self, status: Status) {
        record_inject_endpoint_result(&self.histograms, status);
        if status != Status::kSuccess {
            self.notify_endpoint_discovery_failure(status);
        }
    }

    /// `OnStopDiscoveryResult`. Reports the endpoint that was found, or the
    /// failure.
    fn on_stop_discovery_result(&mut self, info: Option<DiscoveredEndpointInfo>, status: Status) {
        record_stop_discovery_result(&self.histograms, status);
        self.is_discovery_active = false;
        if status != Status::kSuccess {
            self.notify_endpoint_discovery_failure(status);
            return;
        }
        let endpoint_id = self.endpoint_id.clone();
        self.notify_endpoint_found(&endpoint_id, info);
    }
}

impl NearbyEndpointFinder for NearbyEndpointFinderImpl {
    fn state(&self) -> &NearbyEndpointFinderState {
        &self.base
    }

    fn state_mut(&mut self) -> &mut NearbyEndpointFinderState {
        &mut self.base
    }

    /// `PerformFindEndpoint`: starts the Bluetooth discovery of the endpoint.
    fn perform_find_endpoint(&mut self) {
        self.is_discovery_active = true;
        self.endpoint_info = generate_endpoint_info(self.base.eid());
        let options = DiscoveryOptions {
            strategy: Strategy::kP2pPointToPoint,
            allowed_mediums: MediumSelection {
                bluetooth: true,
                ble: false,
                web_rtc: false,
                wifi_lan: false,
                wifi_direct: false,
            },
            fast_advertisement_service_uuid: None,
            is_out_of_band_connection: true,
        };
        let listener = Rc::new(ListenerTarget {
            finder: self.weak_self.clone(),
        });
        let weak = self.weak_self.clone();
        let nearby = Rc::clone(&self.nearby_connections);
        nearby.start_discovery(
            SERVICE_ID,
            options,
            listener,
            Box::new(move |status| {
                if let Some(finder) = weak.upgrade() {
                    finder.borrow_mut().on_start_discovery_result(status);
                }
            }),
        );
    }
}

impl Drop for NearbyEndpointFinderImpl {
    /// Stops the discovery if it is still active.
    fn drop(&mut self) {
        if self.is_discovery_active {
            let histograms = self.histograms.clone();
            self.nearby_connections.stop_discovery(
                SERVICE_ID,
                Box::new(move |status| on_stop_discovery_destructor_result(&histograms, status)),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use super::*;

    /// A callback that a service runs later, with its status.
    type StatusCallback = RefCell<Option<Box<dyn FnOnce(Status)>>>;
    /// What the test keeps from a finder, for the checks after it is dropped.
    type Outcome = (
        Rc<FakeNearby>,
        Rc<RefCell<Option<String>>>,
        Rc<RefCell<Option<Status>>>,
    );

    /// Stands in for the `MockNearbyConnections` of the C++ test. Each call
    /// keeps its callback, so that the test runs it later, outside of any
    /// borrow of the finder, as the Mojo service does.
    #[derive(Default)]
    struct FakeNearby {
        listener: RefCell<Option<Rc<dyn EndpointDiscoveryListener>>>,
        start_callback: StatusCallback,
        inject_callback: StatusCallback,
        stop_callback: StatusCallback,
        /// The endpoint id and endpoint info of the last injection.
        injected: RefCell<Option<(String, Vec<u8>)>>,
        stop_calls: Cell<u32>,
    }

    impl NearbyConnections for FakeNearby {
        fn start_discovery(
            &self,
            service_id: &str,
            _options: DiscoveryOptions,
            listener: Rc<dyn EndpointDiscoveryListener>,
            on_result: Box<dyn FnOnce(Status)>,
        ) {
            assert_eq!(SERVICE_ID, service_id);
            *self.listener.borrow_mut() = Some(listener);
            *self.start_callback.borrow_mut() = Some(on_result);
        }

        fn stop_discovery(&self, service_id: &str, on_result: Box<dyn FnOnce(Status)>) {
            assert_eq!(SERVICE_ID, service_id);
            self.stop_calls.set(self.stop_calls.get() + 1);
            *self.stop_callback.borrow_mut() = Some(on_result);
        }

        fn inject_bluetooth_endpoint(
            &self,
            service_id: &str,
            endpoint_id: &str,
            endpoint_info: &[u8],
            remote_bluetooth_address: &[u8],
            on_result: Box<dyn FnOnce(Status)>,
        ) {
            assert_eq!(SERVICE_ID, service_id);
            assert_eq!(&[0, 1, 2, 3, 4, 5], remote_bluetooth_address);
            *self.injected.borrow_mut() = Some((endpoint_id.to_owned(), endpoint_info.to_vec()));
            *self.inject_callback.borrow_mut() = Some(on_result);
        }
    }

    /// The test fixture of the C++ `NearbyEndpointFinderImplTest`.
    struct Harness {
        nearby: Rc<FakeNearby>,
        finder: Rc<RefCell<dyn NearbyEndpointFinder>>,
        found: Rc<RefCell<Option<String>>>,
        failed: Rc<RefCell<Option<Status>>>,
    }

    impl Harness {
        /// `SetUp` and `FindEndpoint`.
        fn find_endpoint() -> Self {
            let nearby = Rc::new(FakeNearby::default());
            let finder = NearbyEndpointFinderImpl::create(nearby.clone(), Histograms::default());
            let found = Rc::new(RefCell::new(None));
            let failed = Rc::new(RefCell::new(None));
            let found_in = Rc::clone(&found);
            let failed_in = Rc::clone(&failed);
            finder.borrow_mut().find_endpoint(
                vec![0, 1, 2, 3, 4, 5],
                vec![0, 1],
                Box::new(
                    move |endpoint_id: &str, _info: Option<DiscoveredEndpointInfo>| {
                        *found_in.borrow_mut() = Some(endpoint_id.to_owned());
                    },
                ),
                Box::new(move |status: Status| {
                    *failed_in.borrow_mut() = Some(status);
                }),
            );
            Self {
                nearby,
                finder,
                found,
                failed,
            }
        }

        /// `InvokeStartDiscoveryCallback(success)`.
        fn invoke_start_discovery_callback(&self, status: Status) {
            let callback = self.nearby.start_callback.borrow_mut().take();
            let Some(callback) = callback else {
                panic!("StartDiscovery was not called");
            };
            callback(status);
        }

        /// `InvokeInjectEndpointCallback(success)`.
        fn invoke_inject_endpoint_callback(&self, status: Status) {
            let callback = self.nearby.inject_callback.borrow_mut().take();
            let Some(callback) = callback else {
                panic!("InjectBluetoothEndpoint was not called");
            };
            callback(status);
        }

        /// `InvokeOnEndpointFound`: the service reports the injected endpoint.
        fn invoke_on_endpoint_found(&self) {
            let listener = self.nearby.listener.borrow().clone();
            let Some(listener) = listener else {
                panic!("the listener was not given");
            };
            let injected = self.nearby.injected.borrow().clone();
            let Some((endpoint_id, endpoint_info)) = injected else {
                panic!("no endpoint was injected");
            };
            listener.on_endpoint_found(
                &endpoint_id,
                DiscoveredEndpointInfo {
                    endpoint_info,
                    service_id: SERVICE_ID.to_owned(),
                },
            );
        }

        /// `InvokeStopDiscoveryCallback(success)`.
        fn invoke_stop_discovery_callback(&self, status: Status) {
            let callback = self.nearby.stop_callback.borrow_mut().take();
            let Some(callback) = callback else {
                panic!("StopDiscovery was not called");
            };
            callback(status);
        }

        /// `DeleteFinder`: drops the finder, and checks the number of stops.
        fn delete_finder(self, expected_stop_calls: u32) -> Outcome {
            let Harness {
                nearby,
                finder,
                found,
                failed,
            } = self;
            drop(finder);
            assert_eq!(expected_stop_calls, nearby.stop_calls.get());
            (nearby, found, failed)
        }
    }

    #[test]
    fn success() {
        let harness = Harness::find_endpoint();
        harness.invoke_start_discovery_callback(Status::kSuccess);
        let injected_id = harness
            .nearby
            .injected
            .borrow()
            .as_ref()
            .map(|(id, _)| id.clone())
            .expect("an endpoint was injected");
        harness.invoke_inject_endpoint_callback(Status::kSuccess);
        harness.invoke_on_endpoint_found();
        harness.invoke_stop_discovery_callback(Status::kSuccess);
        let (_nearby, found, failed) = harness.delete_finder(1);
        assert_eq!(Some(injected_id), found.borrow().clone());
        assert!(failed.borrow().is_none());
    }

    #[test]
    fn fail_starting_discovery() {
        let harness = Harness::find_endpoint();
        harness.invoke_start_discovery_callback(Status::kError);
        let (nearby, found, failed) = harness.delete_finder(0);
        assert!(nearby.injected.borrow().is_none());
        assert!(found.borrow().is_none());
        assert_eq!(Some(Status::kError), *failed.borrow());
    }

    #[test]
    fn fail_stopping_discovery() {
        let harness = Harness::find_endpoint();
        harness.invoke_start_discovery_callback(Status::kSuccess);
        harness.invoke_inject_endpoint_callback(Status::kSuccess);
        harness.invoke_on_endpoint_found();
        harness.invoke_stop_discovery_callback(Status::kError);
        // The discovery is no longer active, so the destructor does not stop it.
        let (_nearby, found, failed) = harness.delete_finder(1);
        assert!(found.borrow().is_none());
        assert_eq!(Some(Status::kError), *failed.borrow());
    }
}
