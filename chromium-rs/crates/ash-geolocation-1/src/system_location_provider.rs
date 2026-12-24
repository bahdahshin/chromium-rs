// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The entry point for system services that need the device location.
//!
//! Ports `system_location_provider.h` and `system_location_provider.cc`.
//!
//! The C++ class is a process-wide singleton. Here the caller creates the
//! instance and passes it around, so there is no global state.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};

use crate::location_provider::{LocationProvider, ResponseCallback};
use crate::metrics::histograms;

/// Whether the system services may use the location.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeolocationAccessLevel {
    /// Allowed for the user and for the system.
    Allowed,
    /// Allowed only for the system services.
    OnlyAllowedForSystem,
    /// Not allowed.
    Disallowed,
}

/// Receives a change of the system permission.
pub trait GeolocationPermissionObserver {
    /// Called when the permission for the system services changes.
    fn on_geolocation_permission_changed(&self, enabled: bool);
}

/// Identifies the caller of a request. The numbers are stored in the logs, so
/// they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ClientId {
    GeolocationController = 0,
    WizardController = 1,
    TimezoneResolver = 2,
    ForTesting = 3,
    QueryGeolocationCommand = 4,
}

/// The longest interval that gets its own bucket, in hours.
const MAX_REQUEST_INTERVAL_HISTOGRAM_HOURS: i64 = 24;

const CLIENT_ID_HISTOGRAM: &str = "SimpleGeolocation.Provider.ClientId";

/// The name of the interval histogram of one client. `ForTesting` has none.
fn client_id_interval_histogram(client_id: ClientId) -> Option<&'static str> {
    match client_id {
        ClientId::GeolocationController => {
            Some("SimpleGeolocation.Provider.GeolocationControllerRequestInterval")
        }
        ClientId::WizardController => {
            Some("SimpleGeolocation.Provider.WizardControllerRequestInterval")
        }
        ClientId::TimezoneResolver => {
            Some("SimpleGeolocation.Provider.TimezoneResolverRequestInterval")
        }
        ClientId::QueryGeolocationCommand => {
            Some("SimpleGeolocation.Provider.QueryGeolocationCommandRequestInterval")
        }
        ClientId::ForTesting => None,
    }
}

/// The access level, the observers, and the request bookkeeping.
pub struct SystemLocationProvider {
    location_provider: Box<dyn LocationProvider>,
    queue: TaskQueue,
    /// The source of truth for the access level. It is updated when the
    /// policies or the prefs change.
    geolocation_access_level: Cell<GeolocationAccessLevel>,
    observers: RefCell<Vec<Rc<dyn GeolocationPermissionObserver>>>,
    /// The last request time of each client, for the interval metrics.
    last_request_times: RefCell<BTreeMap<ClientId, TimeTicks>>,
}

impl SystemLocationProvider {
    /// Creates the provider. `queue` gives the current time for the metrics.
    pub fn new(location_provider: Box<dyn LocationProvider>, queue: TaskQueue) -> Self {
        Self {
            location_provider,
            queue,
            geolocation_access_level: Cell::new(GeolocationAccessLevel::Allowed),
            observers: RefCell::new(Vec::new()),
            last_request_times: RefCell::new(BTreeMap::new()),
        }
    }

    pub fn geolocation_access_level(&self) -> GeolocationAccessLevel {
        self.geolocation_access_level.get()
    }

    /// Sets the access level. Observers are told only when the answer for the
    /// system services changes.
    pub fn set_geolocation_access_level(&self, geolocation_access_level: GeolocationAccessLevel) {
        let was_allowed = self.is_geolocation_usage_allowed_for_system();
        self.geolocation_access_level.set(geolocation_access_level);
        if was_allowed != self.is_geolocation_usage_allowed_for_system() {
            self.notify_observers();
        }
    }

    /// True when the access level allows the system services to use the
    /// location.
    pub fn is_geolocation_usage_allowed_for_system(&self) -> bool {
        match self.geolocation_access_level.get() {
            GeolocationAccessLevel::Allowed | GeolocationAccessLevel::OnlyAllowedForSystem => true,
            GeolocationAccessLevel::Disallowed => false,
        }
    }

    /// Adds an observer. Returns false, and does nothing, if the observer is
    /// already there. The C++ checks this with a CHECK.
    pub fn add_observer(&self, observer: Rc<dyn GeolocationPermissionObserver>) -> bool {
        let mut observers = self.observers.borrow_mut();
        if observers.iter().any(|known| Rc::ptr_eq(known, &observer)) {
            return false;
        }
        observers.push(observer);
        true
    }

    /// Removes an observer. Returns false, and does nothing, if the observer
    /// is not there. The C++ checks this with a CHECK.
    pub fn remove_observer(&self, observer: &Rc<dyn GeolocationPermissionObserver>) -> bool {
        let mut observers = self.observers.borrow_mut();
        match observers
            .iter()
            .position(|known| Rc::ptr_eq(known, observer))
        {
            Some(index) => {
                observers.remove(index);
                true
            }
            None => false,
        }
    }

    /// Asks for the device location. The request is dropped, and the callback
    /// never runs, when the access level does not allow the system services.
    ///
    /// `timeout`, the scan flags and the callback have the same meaning as in
    /// [`LocationProvider::request_location`].
    pub fn request_geolocation(
        &self,
        timeout: TimeDelta,
        use_wifi_scan: bool,
        use_cellular_scan: bool,
        callback: ResponseCallback,
        client_id: ClientId,
    ) {
        self.record_client_id_uma(client_id);

        if !self.is_geolocation_usage_allowed_for_system() {
            return;
        }

        self.location_provider.request_location(
            timeout,
            use_wifi_scan,
            use_cellular_scan,
            callback,
        );
    }

    /// The location provider in use. For the tests.
    pub fn location_provider_for_testing(&self) -> &dyn LocationProvider {
        self.location_provider.as_ref()
    }

    /// Tells every observer the current permission. The list is copied first,
    /// so an observer can add or remove observers while it is notified.
    fn notify_observers(&self) {
        let observers = self.observers.borrow().clone();
        let enabled = self.is_geolocation_usage_allowed_for_system();
        for observer in observers {
            observer.on_geolocation_permission_changed(enabled);
        }
    }

    /// Records the request count per client, and the time between two requests
    /// of the same client, in whole hours. Requests from tests are skipped.
    fn record_client_id_uma(&self, client_id: ClientId) {
        if client_id == ClientId::ForTesting {
            return;
        }

        histograms().record(CLIENT_ID_HISTOGRAM, client_id as i64);
        let now = self.queue.now_ticks();
        let previous = self.last_request_times.borrow().get(&client_id).copied();
        if let (Some(previous), Some(name)) = (previous, client_id_interval_histogram(client_id)) {
            // An exact-linear histogram: a sample above the maximum goes into the
            // overflow bucket, and a negative sample into the underflow bucket.
            let hours = (now - previous)
                .in_hours()
                .clamp(0, MAX_REQUEST_INTERVAL_HISTOGRAM_HOURS);
            histograms().record(name, hours);
        }
        self.last_request_times.borrow_mut().insert(client_id, now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geoposition::Geoposition;
    use crate::live_location_provider::LiveLocationProvider;
    use crate::location_fetcher::LocationFetcher;
    use crate::simple_geolocation_request_test_monitor::set_test_monitor;
    use crate::test_utils::{
        run_until_done, FakeNetworkDelegate, FakeTransport, GeolocationApiInterceptor, Receiver,
        RequestTestMonitor, TEST_GEOLOCATION_PROVIDER_URL,
    };

    /// Builds a provider over a fake transport and returns its parts.
    fn make_provider(
        queue: &TaskQueue,
        url: &str,
        api_key: Option<String>,
    ) -> (
        SystemLocationProvider,
        Rc<RefCell<GeolocationApiInterceptor>>,
    ) {
        let interceptor = Rc::new(RefCell::new(GeolocationApiInterceptor::default()));
        let transport = Rc::new(FakeTransport::new(interceptor.clone(), queue.clone()));
        let network = Rc::new(FakeNetworkDelegate::default());
        let fetcher = LocationFetcher::new(transport, queue.clone(), url, api_key, network);
        let provider = SystemLocationProvider::new(
            Box::new(LiveLocationProvider::new(fetcher)),
            queue.clone(),
        );
        (provider, interceptor)
    }

    #[test]
    fn permission_denied_drops_requests() {
        let queue = TaskQueue::default();
        let monitor = Rc::new(RequestTestMonitor::default());
        set_test_monitor(Some(monitor.clone()));
        let (provider, interceptor) = make_provider(&queue, TEST_GEOLOCATION_PROVIDER_URL, None);
        provider.set_geolocation_access_level(GeolocationAccessLevel::Disallowed);

        // Every type of request is dropped, so nothing is sent.
        for send_wifi in [false, true] {
            for send_cell in [false, true] {
                let receiver = Receiver::default();
                provider.request_geolocation(
                    TimeDelta::from_secs(1),
                    send_wifi,
                    send_cell,
                    receiver.callback(),
                    ClientId::ForTesting,
                );
                queue.run_until_idle();
                assert!(!receiver.is_done());
                assert_eq!(0, monitor.requests_count());
                assert_eq!("", monitor.last_request_body());
                assert_eq!(0, interceptor.borrow().attempts());
            }
        }
        set_test_monitor(None);
    }

    #[test]
    fn api_key_is_sent_in_the_url() {
        let queue = TaskQueue::default();
        let monitor = Rc::new(RequestTestMonitor::default());
        set_test_monitor(Some(monitor.clone()));
        // The key cache of the C++ is not ported. The key is given directly.
        let key = "bogus_cros_system_geo_api_key";
        let (provider, interceptor) = make_provider(
            &queue,
            crate::location_fetcher::DEFAULT_GEOLOCATION_PROVIDER_URL,
            Some(key.to_owned()),
        );
        provider.set_geolocation_access_level(GeolocationAccessLevel::Allowed);

        let receiver = Receiver::default();
        provider.request_geolocation(
            TimeDelta::from_secs(1),
            false,
            false,
            receiver.callback(),
            ClientId::ForTesting,
        );
        run_until_done(&queue, &receiver);

        let url = monitor.last_request_url();
        let query = crate::url_util::get_query(&url);
        assert!(query.contains(key));
        assert!(!query.contains("bogus_api_key"));
        assert_eq!(1, interceptor.borrow().attempts());
        set_test_monitor(None);
    }

    #[derive(Default)]
    struct Recorder {
        seen: RefCell<Vec<bool>>,
    }

    impl GeolocationPermissionObserver for Recorder {
        fn on_geolocation_permission_changed(&self, enabled: bool) {
            self.seen.borrow_mut().push(enabled);
        }
    }

    #[test]
    fn observers_hear_only_real_changes() {
        let queue = TaskQueue::default();
        let (provider, _) = make_provider(&queue, TEST_GEOLOCATION_PROVIDER_URL, None);
        let recorder = Rc::new(Recorder::default());
        let observer: Rc<dyn GeolocationPermissionObserver> = recorder.clone();
        assert!(provider.add_observer(observer.clone()));
        assert!(!provider.add_observer(observer.clone()));

        // Allowed to only-for-system does not change the answer, so no call.
        provider.set_geolocation_access_level(GeolocationAccessLevel::OnlyAllowedForSystem);
        provider.set_geolocation_access_level(GeolocationAccessLevel::Disallowed);
        provider.set_geolocation_access_level(GeolocationAccessLevel::Allowed);
        assert_eq!(vec![false, true], *recorder.seen.borrow());

        assert!(provider.remove_observer(&observer));
        assert!(!provider.remove_observer(&observer));
        provider.set_geolocation_access_level(GeolocationAccessLevel::Disallowed);
        assert_eq!(vec![false, true], *recorder.seen.borrow());
    }

    #[test]
    fn request_intervals_are_recorded() {
        let queue = TaskQueue::default();
        let (provider, _) = make_provider(&queue, TEST_GEOLOCATION_PROVIDER_URL, None);
        provider.set_geolocation_access_level(GeolocationAccessLevel::Disallowed);
        // Access is denied, but the metrics are still recorded.
        provider.request_geolocation(
            TimeDelta::from_secs(1),
            false,
            false,
            Box::new(|_: &Geoposition, _, _| {}),
            ClientId::WizardController,
        );
        queue.fast_forward_by(TimeDelta::from_hours(3));
        provider.request_geolocation(
            TimeDelta::from_secs(1),
            false,
            false,
            Box::new(|_: &Geoposition, _, _| {}),
            ClientId::WizardController,
        );
        let name = "SimpleGeolocation.Provider.WizardControllerRequestInterval";
        assert_eq!(vec![3], histograms().samples(name));
        assert_eq!(2, histograms().total(CLIENT_ID_HISTOGRAM));
    }
}
