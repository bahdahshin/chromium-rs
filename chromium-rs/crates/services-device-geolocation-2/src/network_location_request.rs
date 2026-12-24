// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A network geolocation request (`network_location_request.h`,
//! `network_location_request.cc`).
//!
//! The request is built from Wi-Fi data, sent as JSON, and the response is
//! turned into a position or an error. The HTTP transfer itself is behind
//! [`LocationTransport`], which the caller supplies. The network service is
//! not ported.

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_base::value::{Dict, Value};

use crate::env::Env;
use crate::types::{
    validate_geoposition, AccessPointData, Geoposition, GeopositionError, GeopositionErrorCode,
    GeopositionResult, NetworkLocationResponse,
};
use crate::wifi_data::WifiData;

/// `net::OK`.
pub const NET_OK: i32 = 0;
/// `net::HTTP_OK`.
pub const HTTP_OK: i32 = 200;

/// The URL of the geolocation API, without a query.
const NETWORK_LOCATION_BASE_URL: &str = "https://www.googleapis.com/geolocation/v1/geolocate";
/// The largest response that is read, in bytes (1 MiB).
pub const MAX_RESPONSE_BYTES: usize = 1024 * 1024;

const LOCATION_KEY: &str = "location";
const LATITUDE_KEY: &str = "lat";
const LONGITUDE_KEY: &str = "lng";
const ACCURACY_KEY: &str = "accuracy";

// Keys for the request. Each is an ASCII string, as in the C++ code.
const AGE_KEY: &str = "age";
const CHANNEL_KEY: &str = "channel";
const MAC_ADDRESS_KEY: &str = "macAddress";
const SIGNAL_STRENGTH_KEY: &str = "signalStrength";
const SIGNAL_TO_NOISE_RATIO_KEY: &str = "signalToNoiseRatio";
const WIFI_ACCESS_POINTS_KEY: &str = "wifiAccessPoints";

const HIST_RESULT: &str = "Geolocation.NetworkLocationRequest.Result";
const HIST_RESPONSE_CODE: &str = "Geolocation.NetworkLocationRequest.ResponseCode";
const HIST_REQUEST_INTERVAL: &str = "Geolocation.NetworkLocationRequest.RequestInterval";
const HIST_SOURCE: &str = "Geolocation.NetworkLocationRequest.Source";
const HIST_ACCURACY: &str = "Geolocation.NetworkLocationRequest.Accuracy";

/// `NetworkLocationRequestResult`. The values are logged to UMA, so they must
/// not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetworkLocationRequestResult {
    Success = 0,
    Canceled = 1,
    NetworkError = 2,
    ResponseNotOk = 3,
    ResponseEmpty = 4,
    ResponseMalformed = 5,
    InvalidPosition = 6,
}

/// `NetworkLocationRequestSource`: the provider that started the request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetworkLocationRequestSource {
    NetworkLocationProvider = 0,
    PublicIpAddressGeolocator = 1,
    SystemLocationProvider = 2,
}

/// `LocationResponseResult`: the position, the request result, and the raw
/// response from the server.
#[derive(Clone, Debug, PartialEq)]
pub struct LocationResponseResult {
    /// Always set. C++ uses a nullable pointer, but every path sets it.
    pub position: GeopositionResult,
    pub result_code: NetworkLocationRequestResult,
    pub raw_response: Option<NetworkLocationResponse>,
}

/// Called with the result and the Wi-Fi data that was sent. The data lets the
/// caller build a position cache.
pub type LocationResponseCallback = Rc<dyn Fn(LocationResponseResult, &WifiData)>;

/// A POST request to send to the server.
#[derive(Clone, Debug, PartialEq)]
pub struct OutgoingRequest {
    pub url: String,
    pub body: String,
    pub content_type: &'static str,
    pub max_response_bytes: usize,
}

/// What the transport reports after a request.
#[derive(Clone, Debug, PartialEq)]
pub struct TransportResponse {
    /// `net::Error`. `NET_OK` when there was no network error.
    pub net_error: i32,
    /// `net::ErrorToShortString`, for example "ERR_FAILED".
    pub net_error_name: String,
    /// The HTTP status, or 0 when there was no response.
    pub response_code: i32,
    /// The URL that the response came from, after redirects.
    pub final_url: String,
    /// The body, or `None` when the body could not be read.
    pub body: Option<String>,
}

/// Runs when the transport has the response. Called at most once.
pub type TransportCompletion = Box<dyn FnOnce(TransportResponse)>;

/// Keeps one request in flight. Dropping it cancels the request, as resetting
/// the `SimpleURLLoader` does in C++.
pub type TransferGuard = Box<dyn Any>;

/// Sends the requests. The transport must not call the completion before
/// [`LocationTransport::post`] returns. The completion is called from a later
/// task, as a real network request would.
pub trait LocationTransport {
    fn post(&self, request: OutgoingRequest, done: TransportCompletion) -> TransferGuard;
}

/// Takes Wi-Fi data and sends it to a server to get a position fix. It
/// formats the request and interprets the response.
///
/// Methods take `&self`, since a response can arrive while the caller holds
/// the request. The state lives behind a shared cell.
#[derive(Clone)]
pub struct NetworkLocationRequest {
    state: Rc<RefCell<State>>,
    transport: Rc<dyn LocationTransport>,
    api_key: String,
}

struct State {
    env: Env,
    callback: LocationResponseCallback,
    /// Increases on every new request. A completion with an old value is
    /// ignored, so a replaced request cannot report a result.
    generation: u64,
    /// The request in flight, if any.
    transfer: Option<TransferGuard>,
    wifi_data: WifiData,
    /// The JSON that was sent. It is read back for the diagnostics.
    request_data: Dict,
    wifi_timestamp: Time,
}

impl NetworkLocationRequest {
    pub fn new(
        env: &Env,
        transport: Rc<dyn LocationTransport>,
        api_key: &str,
        callback: LocationResponseCallback,
    ) -> Self {
        Self {
            state: Rc::new(RefCell::new(State {
                env: env.clone(),
                callback,
                generation: 0,
                transfer: None,
                wifi_data: WifiData::default(),
                request_data: Dict::new(),
                wifi_timestamp: Time::default(),
            })),
            transport,
            api_key: api_key.to_owned(),
        }
    }

    /// Whether a request is in flight.
    pub fn is_request_pending(&self) -> bool {
        self.state.borrow().transfer.is_some()
    }

    /// Makes a new request with this Wi-Fi data. A request in flight is
    /// cancelled. The Wi-Fi data and the timestamp come back with the result.
    pub fn make_request(
        &self,
        wifi_data: &WifiData,
        wifi_timestamp: Time,
        source: NetworkLocationRequestSource,
    ) {
        let (generation, url, body, histograms) = {
            let mut state = self.state.borrow_mut();
            let histograms = state.env.histograms.clone();
            if state.transfer.is_some() {
                histograms.record(HIST_RESULT, NetworkLocationRequestResult::Canceled as i64);
                // Dropping the guard cancels the request in flight.
                state.transfer = None;
            }
            state.generation += 1;
            state.wifi_data = wifi_data.clone();
            if !state.wifi_timestamp.is_null() {
                let interval = wifi_timestamp - state.wifi_timestamp;
                histograms.record(HIST_REQUEST_INTERVAL, interval.in_minutes());
            }
            state.wifi_timestamp = wifi_timestamp;
            let now = state.env.tasks.now();
            state.request_data = form_upload_data(wifi_data, wifi_timestamp, now);
            let body = Value::Dict(state.request_data.clone()).to_json();
            (
                state.generation,
                form_request_url(&self.api_key),
                body,
                histograms,
            )
        };
        let request = OutgoingRequest {
            url,
            body,
            content_type: "application/json",
            max_response_bytes: MAX_RESPONSE_BYTES,
        };
        let weak = Rc::downgrade(&self.state);
        let done: TransportCompletion = Box::new(move |response| {
            if let Some(state) = weak.upgrade() {
                on_request_complete(&state, generation, response);
            }
        });
        let guard = self.transport.post(request, done);
        self.state.borrow_mut().transfer = Some(guard);
        histograms.record(HIST_SOURCE, source as i64);
    }

    /// The access points in the request that was sent, read back from the
    /// JSON.
    pub fn request_data_for_diagnostics(&self) -> Vec<AccessPointData> {
        let state = self.state.borrow();
        request_to_access_points(&state.request_data, state.wifi_timestamp)
    }
}

/// Handles the transport's completion for the request with this generation.
fn on_request_complete(state: &RefCell<State>, generation: u64, response: TransportResponse) {
    let (callback, wifi_data, histograms, wifi_timestamp) = {
        let mut state = state.borrow_mut();
        if state.generation != generation || state.transfer.is_none() {
            return;
        }
        // The request is no longer pending. Dropping the guard releases the
        // transfer, as `url_loader_.reset()` does.
        state.transfer = None;
        (
            state.callback.clone(),
            state.wifi_data.clone(),
            state.env.histograms.clone(),
            state.wifi_timestamp,
        )
    };
    histograms.record(HIST_RESPONSE_CODE, i64::from(response.response_code));
    let result = interpret_response(&response, wifi_timestamp, &histograms);
    histograms.record(HIST_RESULT, result.result_code as i64);
    callback(result, &wifi_data);
}

/// Turns the transport's response into a result, with the error messages
/// that the C++ code returns.
fn interpret_response(
    response: &TransportResponse,
    wifi_timestamp: Time,
    histograms: &Histograms,
) -> LocationResponseResult {
    let server_url = response.final_url.as_str();
    if response.net_error != NET_OK {
        // HTTP can fail for many reasons. Most likely the device is offline,
        // or there was no response.
        return LocationResponseResult {
            position: create_geoposition_error_result(
                server_url,
                "Network error. Check DevTools console for more information.",
                &response.net_error_name,
            ),
            result_code: NetworkLocationRequestResult::NetworkError,
            raw_response: None,
        };
    }
    if response.response_code != HTTP_OK {
        return LocationResponseResult {
            position: create_geoposition_error_result(
                server_url,
                "Failed to query location from network service. Check the DevTools console for more information.",
                &format!("Returned error code {}", response.response_code),
            ),
            result_code: NetworkLocationRequestResult::ResponseNotOk,
            raw_response: None,
        };
    }
    let Some(body) = &response.body else {
        return LocationResponseResult {
            position: create_geoposition_error_result(
                server_url,
                "Network request response body is empty.",
                "",
            ),
            result_code: NetworkLocationRequestResult::ResponseEmpty,
            raw_response: None,
        };
    };
    // A body that is not a JSON dictionary is malformed.
    let parsed = match Value::from_json(body) {
        Some(Value::Dict(dict)) => Some(create_result_from_response(
            &dict,
            wifi_timestamp,
            server_url,
            histograms,
        )),
        _ => None,
    };
    match parsed {
        Some(result) => result,
        None => LocationResponseResult {
            position: create_geoposition_error_result(server_url, "Response was malformed", ""),
            result_code: NetworkLocationRequestResult::ResponseMalformed,
            raw_response: None,
        },
    }
}

/// The URL for a request. A non-empty API key is added as a `key` query
/// parameter.
pub fn form_request_url(api_key: &str) -> String {
    if api_key.is_empty() {
        return NETWORK_LOCATION_BASE_URL.to_owned();
    }
    format!(
        "{NETWORK_LOCATION_BASE_URL}?key={}",
        escape_query_param_value(api_key)
    )
}

/// Escapes a query parameter value. Letters, digits and `-._~` are kept, and
/// a space becomes `+`. Other bytes become `%XX`. This is the RFC 3986
/// unreserved set. Chromium's `EscapeQueryParamValue` may keep a few more
/// characters.
fn escape_query_param_value(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(char::from(byte));
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// The request body. The age is the time between the scan and now, in
/// milliseconds. It is left out if the time is in the future or too far
/// away.
fn form_upload_data(wifi_data: &WifiData, wifi_timestamp: Time, now: Time) -> Dict {
    // Invalid, so that the integer is not added.
    let mut age = i32::MIN;
    if !wifi_timestamp.is_null() {
        // Convert the absolute timestamp into a relative age.
        let delta_ms = (now - wifi_timestamp).in_millis();
        if delta_ms >= 0 && delta_ms < i64::from(i32::MAX) {
            age = i32::try_from(delta_ms).unwrap_or(i32::MIN);
        }
    }
    let mut request = Dict::new();
    add_wifi_data(wifi_data, age, &mut request);
    request
}

/// Adds the access points to the request, sorted by signal strength, strongest
/// first. Ties keep their MAC address order. Access points with no MAC
/// address are left out.
fn add_wifi_data(wifi_data: &WifiData, age_milliseconds: i32, request: &mut Dict) {
    if wifi_data.is_empty() {
        return;
    }
    let mut by_signal: Vec<&AccessPointData> = wifi_data.access_points().collect();
    // A stable sort keeps the MAC order for equal strengths, as the multiset does.
    by_signal.sort_by_key(|b| std::cmp::Reverse(b.radio_signal_strength));
    let mut list = Vec::new();
    for ap in by_signal {
        if ap.mac_address.is_empty() {
            continue;
        }
        let mut dict = Dict::new();
        dict.insert(
            MAC_ADDRESS_KEY.to_owned(),
            Value::from(ap.mac_address.as_str()),
        );
        add_integer(SIGNAL_STRENGTH_KEY, ap.radio_signal_strength, &mut dict);
        add_integer(AGE_KEY, age_milliseconds, &mut dict);
        add_integer(CHANNEL_KEY, ap.channel, &mut dict);
        add_integer(SIGNAL_TO_NOISE_RATIO_KEY, ap.signal_to_noise, &mut dict);
        list.push(Value::Dict(dict));
    }
    if !list.is_empty() {
        request.insert(WIFI_ACCESS_POINTS_KEY.to_owned(), Value::List(list));
    }
}

/// Adds an integer, unless it is the invalid marker `i32::MIN`.
fn add_integer(key: &str, value: i32, dict: &mut Dict) {
    if value != i32::MIN {
        dict.insert(key.to_owned(), Value::from(value));
    }
}

/// Reads the access points back from the request dictionary, for the
/// diagnostics. Missing optional fields keep their invalid defaults.
fn request_to_access_points(request: &Dict, wifi_timestamp: Time) -> Vec<AccessPointData> {
    let Some(Value::List(list)) = request.get(WIFI_ACCESS_POINTS_KEY) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for value in list {
        let Value::Dict(ap) = value else {
            continue;
        };
        // The MAC address is required. The data is built by this module, so
        // an entry without one is skipped.
        let Some(mac) = ap.get(MAC_ADDRESS_KEY).and_then(Value::as_str) else {
            continue;
        };
        let mut access_point = AccessPointData {
            mac_address: mac.to_owned(),
            ..AccessPointData::default()
        };
        if let Some(age) = ap.get(AGE_KEY).and_then(Value::as_int) {
            access_point.timestamp = Some(wifi_timestamp - TimeDelta::from_millis(i64::from(age)));
        }
        if let Some(strength) = ap.get(SIGNAL_STRENGTH_KEY).and_then(Value::as_int) {
            access_point.radio_signal_strength = strength;
        }
        if let Some(channel) = ap.get(CHANNEL_KEY).and_then(Value::as_int) {
            access_point.channel = channel;
        }
        if let Some(snr) = ap.get(SIGNAL_TO_NOISE_RATIO_KEY).and_then(Value::as_int) {
            access_point.signal_to_noise = snr;
        }
        out.push(access_point);
    }
    out
}

/// `CreateGeopositionErrorResult`. The technical message includes the origin
/// of the server, when there is one.
fn create_geoposition_error_result(
    server_url: &str,
    error_message: &str,
    error_technical: &str,
) -> GeopositionResult {
    let mut error_technical_text = String::new();
    if !error_technical.is_empty() {
        error_technical_text.push_str("Network location provider at '");
        error_technical_text.push_str(&origin_spec(server_url));
        error_technical_text.push_str("' : ");
        error_technical_text.push_str(error_technical);
        error_technical_text.push('.');
    }
    GeopositionResult::Error(GeopositionError {
        error_code: GeopositionErrorCode::PositionUnavailable,
        error_message: error_message.to_owned(),
        error_technical: error_technical_text,
    })
}

/// The origin of a URL in the form `scheme://host[:port]/`. Default ports are
/// left out. This is the `GURL::DeprecatedGetOriginAsURL().spec()` value for
/// the `http` and `https` URLs that the geolocation API uses.
fn origin_spec(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return String::new();
    };
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = rest.get(..authority_end).unwrap_or("");
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => {
            (host, Some(port))
        }
        _ => (authority, None),
    };
    let default_port = match scheme {
        "https" => Some("443"),
        "http" => Some("80"),
        _ => None,
    };
    let port_part = match port {
        Some(port) if Some(port) != default_port => format!(":{port}"),
        _ => String::new(),
    };
    format!("{scheme}://{host}{port_part}/")
}

/// `CreateResultFromResponse`. The timestamp of the fix is the timestamp of
/// the Wi-Fi scan that produced it.
fn create_result_from_response(
    response_body: &Dict,
    wifi_timestamp: Time,
    server_url: &str,
    histograms: &Histograms,
) -> LocationResponseResult {
    let position = create_geoposition(response_body, wifi_timestamp, histograms);
    let response = response_to_network_location_response(response_body);
    let Some(position) = position else {
        // The response could not be parsed.
        return LocationResponseResult {
            position: create_geoposition_error_result(server_url, "Response was malformed", ""),
            result_code: NetworkLocationRequestResult::ResponseMalformed,
            raw_response: response,
        };
    };
    // The response was parsed, but it may not be a valid position fix.
    if !validate_geoposition(&position) {
        return LocationResponseResult {
            position: create_geoposition_error_result(
                server_url,
                "Did not provide a good position fix",
                "",
            ),
            result_code: NetworkLocationRequestResult::InvalidPosition,
            raw_response: response,
        };
    }
    LocationResponseResult {
        position: GeopositionResult::Position(position),
        result_code: NetworkLocationRequestResult::Success,
        raw_response: response,
    }
}

/// `CreateGeoposition`. `None` means the response could not be used. A
/// response with no fix gives a default position, which is not valid.
fn create_geoposition(
    response_body: &Dict,
    wifi_timestamp: Time,
    histograms: &Histograms,
) -> Option<Geoposition> {
    if response_body.is_empty() {
        // The response was empty.
        return None;
    }
    // A response with no location is a response with no fix, so it gives a
    // default position. That position is not valid, which is checked later.
    let Some(location_value) = response_body.get(LOCATION_KEY) else {
        return Some(Geoposition::default());
    };
    let location = match location_value {
        Value::Dict(location) => location,
        // The server returns `"location": null` when it has no fix.
        Value::Null => return Some(Geoposition::default()),
        // Any other type of location is an error.
        _ => return None,
    };
    // The latitude and longitude are always required.
    let (Some(latitude), Some(longitude)) = (
        location.get(LATITUDE_KEY).and_then(Value::as_double),
        location.get(LONGITUDE_KEY).and_then(Value::as_double),
    ) else {
        return None;
    };
    let mut position = Geoposition {
        latitude,
        longitude,
        timestamp: wifi_timestamp,
        ..Geoposition::default()
    };
    // The accuracy is optional.
    if let Some(accuracy) = response_body.get(ACCURACY_KEY).and_then(Value::as_double) {
        position.accuracy = accuracy;
        // The C++ histogram takes an int, so the value is truncated towards
        // zero, as `static_cast<int>` does.
        histograms.record(HIST_ACCURACY, accuracy.trunc() as i64);
    }
    Some(position)
}

fn response_to_network_location_response(response_body: &Dict) -> Option<NetworkLocationResponse> {
    let Value::Dict(location) = response_body.get(LOCATION_KEY)? else {
        return None;
    };
    let latitude = location.get(LATITUDE_KEY).and_then(Value::as_double);
    let longitude = location.get(LONGITUDE_KEY).and_then(Value::as_double);
    match (latitude, longitude) {
        (Some(latitude), Some(longitude)) => Some(NetworkLocationResponse {
            latitude,
            longitude,
            accuracy: response_body.get(ACCURACY_KEY).and_then(Value::as_double),
        }),
        _ => None,
    }
}
