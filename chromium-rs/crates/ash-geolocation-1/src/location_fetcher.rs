// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Fetches a location from the geolocation web service.
//!
//! Ports `location_fetcher.h` and `location_fetcher.cc`. The fetcher owns its
//! in-flight requests. A request that ends is removed from the list, and the
//! callbacks hold only weak references to the fetcher.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;

use crate::geolocation_handler::GeolocationHandler;
use crate::location_provider::ResponseCallback;
use crate::network_util::{CellTowerVector, WifiAccessPointVector};
use crate::simple_geolocation_request::SimpleGeolocationRequest;

/// The default service URL. It ends in `?`, so the query is appended to it.
pub const DEFAULT_GEOLOCATION_PROVIDER_URL: &str =
    "https://www.googleapis.com/geolocation/v1/geolocate?";

/// The result of one HTTP POST, as the geolocation request sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpResponse {
    /// The response body. `None` means no response was received.
    pub body: Option<String>,
    /// The HTTP status code. `-1` means that there were no response headers.
    pub response_code: i32,
    /// The URL that answered, after any redirects.
    pub final_url: String,
}

/// Sends the HTTP requests. The C++ uses the network service's URL loader
/// factory, which is outside this slice.
pub trait HttpTransport {
    /// Starts a POST of `body`, with the content type `application/json`, to
    /// `url`. `on_complete` runs once the response is known. It can run later,
    /// on the task queue of the caller.
    ///
    /// The request is not cancelled explicitly. A request that is no longer
    /// wanted just ignores the answer.
    fn post_json(&self, url: &str, body: &str, on_complete: Box<dyn FnOnce(HttpResponse)>);
}

/// Requests locations from the geolocation service.
pub struct LocationFetcher {
    transport: Rc<dyn HttpTransport>,
    queue: TaskQueue,
    /// The service URL, as given. The API key is added to the default URL.
    service_url: String,
    api_key: Option<String>,
    geolocation_handler: Rc<dyn GeolocationHandler>,
    /// Requests in progress, each with its id.
    requests: RefCell<Vec<(u64, SimpleGeolocationRequest)>>,
    next_request_id: Cell<u64>,
}

impl LocationFetcher {
    /// Creates a fetcher. `service_url` is the service address, and
    /// `api_key` is used when it is the default URL.
    ///
    /// The C++ also has a constructor that looks up the network handler when
    /// none is given. That lookup is not ported, so the caller always passes
    /// the handler.
    pub fn new(
        transport: Rc<dyn HttpTransport>,
        queue: TaskQueue,
        service_url: &str,
        api_key: Option<String>,
        geolocation_handler: Rc<dyn GeolocationHandler>,
    ) -> Rc<Self> {
        Rc::new(Self {
            transport,
            queue,
            service_url: service_url.to_owned(),
            api_key,
            geolocation_handler,
            requests: RefCell::new(Vec::new()),
            next_request_id: Cell::new(0),
        })
    }

    /// Reads the device's current Wi-Fi and cell tower scans.
    pub fn get_network_information(
        &self,
        wifi_vector: &mut WifiAccessPointVector,
        cell_vector: &mut CellTowerVector,
    ) {
        self.geolocation_handler
            .get_network_information(wifi_vector, cell_vector);
    }

    /// Starts a request to the service.
    ///
    /// The scans are sent only when their flag is set, and only when they are
    /// not empty. If the request does not end within `timeout`, the callback
    /// gets [`Status::Timeout`](crate::geoposition::Status::Timeout).
    pub fn request_geolocation(
        self: &Rc<Self>,
        timeout: TimeDelta,
        use_wifi_scan: bool,
        use_cellular_scan: bool,
        callback: ResponseCallback,
    ) {
        let mut cell_vector = CellTowerVector::new();
        let mut wifi_vector = WifiAccessPointVector::new();
        if use_wifi_scan || use_cellular_scan {
            self.get_network_information(&mut wifi_vector, &mut cell_vector);
        }

        // An empty scan is not sent.
        let wifi_data = (use_wifi_scan && !wifi_vector.is_empty()).then_some(wifi_vector);
        let cell_data = (use_cellular_scan && !cell_vector.is_empty()).then_some(cell_vector);

        let request = SimpleGeolocationRequest::new(
            self.transport.clone(),
            self.queue.clone(),
            &self.service_url,
            self.api_key.clone(),
            timeout,
            wifi_data,
            cell_data,
        );
        let id = self.next_request_id.get();
        self.next_request_id.set(id + 1);
        self.requests.borrow_mut().push((id, request.clone()));

        // The fetcher owns the requests. The callbacks hold a weak reference,
        // so a destroyed fetcher cancels them, as in C++.
        let weak = Rc::downgrade(self);
        request.make_request(Box::new(move |position, server_error, elapsed| {
            if let Some(fetcher) = weak.upgrade() {
                fetcher.on_geolocation_response(id, callback, position, server_error, elapsed);
            }
        }));
    }

    /// The requests in progress. For the tests.
    pub fn requests_for_testing(&self) -> Vec<SimpleGeolocationRequest> {
        self.requests
            .borrow()
            .iter()
            .map(|(_, request)| request.clone())
            .collect()
    }

    /// Runs the client callback, then removes the request. The callback runs
    /// with no borrow held, because it may start another request.
    fn on_geolocation_response(
        &self,
        id: u64,
        callback: ResponseCallback,
        position: &crate::geoposition::Geoposition,
        server_error: bool,
        elapsed: TimeDelta,
    ) {
        callback(position, server_error, elapsed);

        let mut requests = self.requests.borrow_mut();
        if let Some(index) = requests
            .iter()
            .position(|(request_id, _)| *request_id == id)
        {
            // The order of the requests does not matter, so swap_remove is enough.
            requests.swap_remove(index);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geoposition::Status;
    use crate::simple_geolocation_request_test_monitor::set_test_monitor;
    use crate::test_utils::{
        run_until_done, test_cell_tower, test_wifi_ap, FakeNetworkDelegate, FakeTransport,
        GeolocationApiInterceptor, Receiver, RequestTestMonitor,
        CELL_TOWER_AND_WIFI_AP_REQUEST_BODY, EXPECTED_POSITION, IP_ONLY_REQUEST_BODY,
        ONE_CELL_TOWER_REQUEST_BODY, ONE_WIFI_AP_REQUEST_BODY, SIMPLE_RESPONSE_BODY,
        TEST_GEOLOCATION_PROVIDER_URL,
    };

    const REQUEST_TIMEOUT: TimeDelta = TimeDelta::from_secs(1);
    const RETRY_DELAY: TimeDelta = TimeDelta::from_millis(10);

    struct Fixture {
        queue: TaskQueue,
        interceptor: Rc<RefCell<GeolocationApiInterceptor>>,
        network: Rc<FakeNetworkDelegate>,
        fetcher: Rc<LocationFetcher>,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let interceptor = Rc::new(RefCell::new(GeolocationApiInterceptor::default()));
            let transport = Rc::new(FakeTransport::new(interceptor.clone(), queue.clone()));
            let network = Rc::new(FakeNetworkDelegate::default());
            let fetcher = LocationFetcher::new(
                transport,
                queue.clone(),
                TEST_GEOLOCATION_PROVIDER_URL,
                None,
                network.clone(),
            );
            Self {
                queue,
                interceptor,
                network,
                fetcher,
            }
        }

        fn attempts(&self) -> usize {
            self.interceptor.borrow().attempts()
        }

        fn request(&self, timeout: TimeDelta, use_wifi: bool, use_cell: bool) -> Receiver {
            let receiver = Receiver::default();
            self.fetcher
                .request_geolocation(timeout, use_wifi, use_cell, receiver.callback());
            receiver
        }

        /// Sets the retry delays of the only request in progress.
        fn set_request_retry_interval(&self, interval: TimeDelta) {
            let requests = self.fetcher.requests_for_testing();
            assert_eq!(1, requests.len());
            for request in requests {
                request.set_retry_sleep_on_server_error_for_testing(interval);
                request.set_retry_sleep_on_bad_response_for_testing(interval);
            }
        }
    }

    #[test]
    fn response_ok() {
        let fixture = Fixture::new();
        let receiver = fixture.request(REQUEST_TIMEOUT, false, false);
        run_until_done(&fixture.queue, &receiver);
        assert_eq!(EXPECTED_POSITION, receiver.position().to_display_string());
        assert!(!receiver.server_error());
        assert_eq!(1, fixture.attempts());
    }

    #[test]
    fn response_ok_with_retries() {
        let fixture = Fixture::new();
        fixture
            .interceptor
            .borrow_mut()
            .configure(200, SIMPLE_RESPONSE_BODY, 3);
        let receiver = fixture.request(REQUEST_TIMEOUT, false, false);
        fixture.set_request_retry_interval(RETRY_DELAY);
        run_until_done(&fixture.queue, &receiver);
        assert_eq!(EXPECTED_POSITION, receiver.position().to_display_string());
        assert!(!receiver.server_error());
        assert_eq!(4, fixture.attempts());
    }

    #[test]
    fn response_with_error_too_many_requests_is_not_retried() {
        let fixture = Fixture::new();
        fixture
            .interceptor
            .borrow_mut()
            .configure(429, SIMPLE_RESPONSE_BODY, 0);
        let receiver = fixture.request(REQUEST_TIMEOUT, false, false);
        fixture.set_request_retry_interval(RETRY_DELAY);
        run_until_done(&fixture.queue, &receiver);
        // The position is not populated, and the request was not retried.
        let position = receiver.position();
        assert!(!position.valid());
        assert_eq!(Status::ServerError, position.status);
        assert_eq!(1, fixture.attempts());
    }

    #[test]
    fn invalid_response() {
        let fixture = Fixture::new();
        fixture
            .interceptor
            .borrow_mut()
            .configure(200, "invalid JSON string", 0);
        let timeout = TimeDelta::from_secs(1);
        let retry_interval = TimeDelta::from_millis(300);
        let receiver = fixture.request(timeout, false, false);
        fixture.set_request_retry_interval(retry_interval);
        run_until_done(&fixture.queue, &receiver);

        let text = receiver.position().to_display_string();
        assert!(text.contains(
            "latitude=200.000000, longitude=200.000000, accuracy=-1.000000, \
             error_code=0, error_message='SystemLocationProvider at \
             'https://localhost/' : JSONReader failed:"
        ));
        assert!(text.contains("status=4 (TIMEOUT)"));
        assert!(receiver.server_error());

        // The number of retries is within 1 of timeout / retry_interval.
        let expected_retries = (timeout.in_millis() / retry_interval.in_millis()) as usize;
        assert!(fixture.attempts().abs_diff(expected_retries) <= 1);
    }

    #[test]
    fn only_intended_network_signals_are_used() {
        for use_wifi_scan in [false, true] {
            for use_cellular_scan in [false, true] {
                let monitor = Rc::new(RequestTestMonitor::default());
                set_test_monitor(Some(monitor.clone()));
                let fixture = Fixture::new();
                fixture.network.add_wifi_ap(test_wifi_ap());
                fixture.network.add_cell_tower(test_cell_tower());

                let receiver = fixture.request(REQUEST_TIMEOUT, use_wifi_scan, use_cellular_scan);
                run_until_done(&fixture.queue, &receiver);

                // In all cases a successful response is received.
                assert!(!receiver.server_error());
                assert_eq!(1, fixture.attempts());
                assert_eq!(EXPECTED_POSITION, receiver.position().to_display_string());

                // The request body has the signals that were asked for.
                let expected_body = match (use_wifi_scan, use_cellular_scan) {
                    (true, true) => CELL_TOWER_AND_WIFI_AP_REQUEST_BODY,
                    (true, false) => ONE_WIFI_AP_REQUEST_BODY,
                    (false, true) => ONE_CELL_TOWER_REQUEST_BODY,
                    (false, false) => IP_ONLY_REQUEST_BODY,
                };
                assert_eq!(expected_body, monitor.last_request_body());
                set_test_monitor(None);
            }
        }
    }
}
