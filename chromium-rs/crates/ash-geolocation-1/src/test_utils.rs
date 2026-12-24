// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Fakes and fixtures for the tests.
//!
//! Ports `test_utils.h` and `test_utils.cc`. The C++ file uses the network
//! test factory. Here [`FakeTransport`] plays that role: it answers from a
//! [`GeolocationApiInterceptor`], and it delivers each answer on the task
//! queue, so that the answer arrives later, as in C++.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_base::value::{Dict, Value};

use crate::geolocation_handler::GeolocationHandler;
use crate::geoposition::Geoposition;
use crate::location_fetcher::{HttpResponse, HttpTransport};
use crate::location_provider::ResponseCallback;
use crate::network_util::{CellTower, CellTowerVector, WifiAccessPoint, WifiAccessPointVector};
use crate::simple_geolocation_request::SimpleGeolocationRequest;
use crate::simple_geolocation_request_test_monitor::SimpleGeolocationRequestTestMonitor;

pub const TEST_GEOLOCATION_PROVIDER_URL: &str = "https://localhost/geolocation/v1/geolocate?";

pub const SIMPLE_RESPONSE_BODY: &str =
    "{\n  \"location\": {\n    \"lat\": 51.0,\n    \"lng\": -0.1\n  },\n  \"accuracy\": 1200.4\n}";

pub const IP_ONLY_REQUEST_BODY: &str = r#"{"considerIp": "true"}"#;

pub const ONE_WIFI_AP_REQUEST_BODY: &str = concat!(
    "{",
    "\"considerIp\":true,",
    "\"wifiAccessPoints\":[",
    "{",
    "\"channel\":1,",
    "\"macAddress\":\"01:00:00:00:00:00\",",
    "\"signalStrength\":10,",
    "\"signalToNoiseRatio\":0",
    "}",
    "]",
    "}",
);

pub const ONE_CELL_TOWER_REQUEST_BODY: &str = concat!(
    "{",
    "\"cellTowers\":[",
    "{",
    "\"cellId\":\"1\",",
    "\"locationAreaCode\":\"3\",",
    "\"mobileCountryCode\":\"100\",",
    "\"mobileNetworkCode\":\"101\"",
    "}",
    "],",
    "\"considerIp\":true",
    "}",
);

pub const CELL_TOWER_AND_WIFI_AP_REQUEST_BODY: &str = concat!(
    "{",
    "\"cellTowers\":[",
    "{",
    "\"cellId\":\"1\",",
    "\"locationAreaCode\":\"3\",",
    "\"mobileCountryCode\":\"100\",",
    "\"mobileNetworkCode\":\"101\"",
    "}",
    "],",
    "\"considerIp\":true,",
    "\"wifiAccessPoints\":[",
    "{",
    "\"channel\":1,",
    "\"macAddress\":\"01:00:00:00:00:00\",",
    "\"signalStrength\":10,",
    "\"signalToNoiseRatio\":0",
    "}",
    "]",
    "}",
);

pub const EXPECTED_POSITION: &str = "latitude=51.000000, longitude=-0.100000, accuracy=1200.400000, error_code=0, error_message='', status=1 (OK)";

/// The JSON that the service returns for `position`, for a registered query.
fn geoposition_to_api_response(position: &Geoposition) -> String {
    let mut location = Dict::new();
    location.insert("lat".to_owned(), Value::Double(position.latitude));
    location.insert("lng".to_owned(), Value::Double(position.longitude));
    let mut root = Dict::new();
    root.insert("location".to_owned(), Value::Dict(location));
    root.insert("accuracy".to_owned(), Value::Double(position.accuracy));
    Value::Dict(root).to_json()
}

/// The access point of the Wi-Fi fixtures.
pub fn test_wifi_ap() -> WifiAccessPoint {
    WifiAccessPoint {
        ssid: "ssid_0".to_owned(),
        mac_address: "01:00:00:00:00:00".to_owned(),
        timestamp: chromium_base::time::Time::default(),
        signal_strength: 10,
        signal_to_noise: 0,
        channel: 1,
    }
}

/// The cell tower of the cell fixtures.
pub fn test_cell_tower() -> CellTower {
    CellTower {
        mcc: "100".to_owned(),
        mnc: "101".to_owned(),
        lac: "3".to_owned(),
        ci: "1".to_owned(),
        timestamp: chromium_base::time::Time::default(),
    }
}

/// Answers the geolocation requests. The first `require_retries` requests
/// fail with a 500 and an empty body. After that, a registered query gets its
/// position, and every other query gets the configured response.
#[derive(Debug)]
pub struct GeolocationApiInterceptor {
    status_code: i32,
    response_body: String,
    require_retries: usize,
    attempts: usize,
    responses: BTreeMap<String, Geoposition>,
}

impl Default for GeolocationApiInterceptor {
    fn default() -> Self {
        Self {
            status_code: 200,
            response_body: SIMPLE_RESPONSE_BODY.to_owned(),
            require_retries: 0,
            attempts: 0,
            responses: BTreeMap::new(),
        }
    }
}

impl GeolocationApiInterceptor {
    pub fn configure(&mut self, status_code: i32, response_body: &str, require_retries: usize) {
        self.status_code = status_code;
        self.response_body = response_body.to_owned();
        self.require_retries = require_retries;
    }

    pub fn attempts(&self) -> usize {
        self.attempts
    }

    /// Returns `position` when a request has exactly this body.
    pub fn register_response_for_query(&mut self, query: String, position: Geoposition) {
        self.responses.insert(query, position);
    }

    /// Answers one request. `upload` is the request body.
    pub fn intercept(&mut self, url: &str, upload: &str) -> HttpResponse {
        self.attempts += 1;
        if self.attempts <= self.require_retries {
            return HttpResponse {
                body: Some(String::new()),
                response_code: 500,
                final_url: url.to_owned(),
            };
        }
        let (body, response_code) = match self.responses.get(upload) {
            Some(position) => (geoposition_to_api_response(position), 200),
            None => (self.response_body.clone(), self.status_code),
        };
        HttpResponse {
            body: Some(body),
            response_code,
            final_url: url.to_owned(),
        }
    }
}

/// An [`HttpTransport`] that answers from an interceptor. Each answer is
/// posted to the task queue, so it arrives after the caller returns.
pub struct FakeTransport {
    interceptor: Rc<RefCell<GeolocationApiInterceptor>>,
    queue: TaskQueue,
}

impl FakeTransport {
    pub fn new(interceptor: Rc<RefCell<GeolocationApiInterceptor>>, queue: TaskQueue) -> Self {
        Self { interceptor, queue }
    }
}

impl HttpTransport for FakeTransport {
    fn post_json(&self, url: &str, body: &str, on_complete: Box<dyn FnOnce(HttpResponse)>) {
        let response = self.interceptor.borrow_mut().intercept(url, body);
        self.queue.post(move || on_complete(response));
    }
}

/// Keeps the result of one callback, for the tests to read.
#[derive(Clone, Default)]
pub struct Receiver {
    result: Rc<RefCell<Option<(Geoposition, bool, TimeDelta)>>>,
}

impl Receiver {
    /// A callback that stores its result here.
    pub fn callback(&self) -> ResponseCallback {
        let result = self.result.clone();
        Box::new(move |position, server_error, elapsed| {
            *result.borrow_mut() = Some((position.clone(), server_error, elapsed));
        })
    }

    pub fn is_done(&self) -> bool {
        self.result.borrow().is_some()
    }

    /// The stored result. Empty values before the callback has run.
    pub fn position(&self) -> Geoposition {
        self.result
            .borrow()
            .as_ref()
            .map(|(position, _, _)| position.clone())
            .unwrap_or_default()
    }

    pub fn server_error(&self) -> bool {
        self.result
            .borrow()
            .as_ref()
            .is_some_and(|(_, server_error, _)| *server_error)
    }
}

/// Runs the queue until the receiver has a result.
///
/// Tasks that are due now run first, without moving the time. Then time moves
/// 1 ms at a time, so that retries and timeouts happen in order.
pub fn run_until_done(queue: &TaskQueue, receiver: &Receiver) {
    for _ in 0..100_000 {
        queue.run_until_idle();
        if receiver.is_done() {
            return;
        }
        if queue.pending_count() == 0 {
            break;
        }
        queue.fast_forward_by(TimeDelta::from_millis(1));
    }
    assert!(receiver.is_done(), "the request did not finish");
}

/// The Wi-Fi and cell tower scans of the device, for the tests.
#[derive(Default)]
pub struct FakeNetworkDelegate {
    wifi_aps: RefCell<WifiAccessPointVector>,
    cell_towers: RefCell<CellTowerVector>,
}

impl FakeNetworkDelegate {
    pub fn add_wifi_ap(&self, wifi_ap: WifiAccessPoint) {
        self.wifi_aps.borrow_mut().push(wifi_ap);
    }

    /// Removes every copy of the access point. Returns true if there was one.
    pub fn remove_wifi_ap(&self, wifi_ap: &WifiAccessPoint) -> bool {
        let mut aps = self.wifi_aps.borrow_mut();
        let before = aps.len();
        aps.retain(|ap| ap != wifi_ap);
        aps.len() != before
    }

    pub fn add_cell_tower(&self, cell_tower: CellTower) {
        self.cell_towers.borrow_mut().push(cell_tower);
    }

    /// Removes every copy of the cell tower. Returns true if there was one.
    pub fn remove_cell_tower(&self, cell_tower: &CellTower) -> bool {
        let mut towers = self.cell_towers.borrow_mut();
        let before = towers.len();
        towers.retain(|tower| tower != cell_tower);
        towers.len() != before
    }
}

impl GeolocationHandler for FakeNetworkDelegate {
    fn get_network_information(
        &self,
        wifi_access_points: &mut WifiAccessPointVector,
        cell_towers: &mut CellTowerVector,
    ) {
        *wifi_access_points = self.wifi_aps.borrow().clone();
        *cell_towers = self.cell_towers.borrow().clone();
    }
}

/// Records the body and URL of each request as it starts.
#[derive(Default)]
pub struct RequestTestMonitor {
    last_request_body: RefCell<String>,
    last_request_url: RefCell<String>,
    requests_count: Cell<usize>,
}

impl RequestTestMonitor {
    pub fn last_request_body(&self) -> String {
        self.last_request_body.borrow().clone()
    }

    pub fn last_request_url(&self) -> String {
        self.last_request_url.borrow().clone()
    }

    pub fn requests_count(&self) -> usize {
        self.requests_count.get()
    }
}

impl SimpleGeolocationRequestTestMonitor for RequestTestMonitor {
    fn on_start(&self, request: &SimpleGeolocationRequest) {
        *self.last_request_body.borrow_mut() = request.format_request_body_for_testing();
        *self.last_request_url.borrow_mut() = request.service_url_for_testing();
        self.requests_count.set(self.requests_count.get() + 1);
    }
}
