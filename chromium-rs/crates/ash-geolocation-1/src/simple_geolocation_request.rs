// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! One request to the geolocation web service, with retries and a timeout.
//!
//! Ports `simple_geolocation_request.h` and `simple_geolocation_request.cc`.
//! The HTTP call goes through [`HttpTransport`], and the timers run on a
//! [`TaskQueue`]. A request is shared through an `Rc`, and its callbacks hold
//! only weak references. So dropping the request cancels it, as in C++.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_base::value::{Dict, Value};

use crate::geoposition::{Geoposition, Status};
use crate::location_fetcher::{HttpResponse, HttpTransport, DEFAULT_GEOLOCATION_PROVIDER_URL};
use crate::location_provider::ResponseCallback;
use crate::metrics::histograms;
use crate::network_util::{CellTower, CellTowerVector, WifiAccessPoint, WifiAccessPointVector};
use crate::simple_geolocation_request_test_monitor::{
    current_test_monitor, set_test_monitor, SimpleGeolocationRequestTestMonitor,
};
use crate::url_util;

/// The body that is sent when there is no scan data.
const SIMPLE_GEOLOCATION_REQUEST_BODY: &str = r#"{"considerIp": "true"}"#;

/// Retry delay after a server error (a 5xx response, or no response).
const RETRY_SLEEP_ON_SERVER_ERROR: TimeDelta = TimeDelta::from_secs(5);

/// Retry delay after a response that could not be used.
const RETRY_SLEEP_ON_BAD_RESPONSE: TimeDelta = TimeDelta::from_secs(10);

/// Retry counts above this value are recorded as this value.
const MAX_RETRIES_VALUE_IN_HISTOGRAMS: u64 = 20;

const HTTP_OK: i32 = 200;
const HTTP_TOO_MANY_REQUESTS: i32 = 429;

const EVENT_HISTOGRAM: &str = "SimpleGeolocation.Request.Event";
const RESPONSE_CODE_HISTOGRAM: &str = "SimpleGeolocation.Request.ResponseCode";
const RESPONSE_SUCCESS_TIME_HISTOGRAM: &str = "SimpleGeolocation.Request.ResponseSuccessTime";
const RESPONSE_FAILURE_TIME_HISTOGRAM: &str = "SimpleGeolocation.Request.ResponseFailureTime";
const RESULT_HISTOGRAM: &str = "SimpleGeolocation.Request.Result";
const RETRIES_HISTOGRAM: &str = "SimpleGeolocation.Request.Retries";
const HAS_WIFI_HISTOGRAM: &str = "SimpleGeolocation.Request.HasWiFiAccessPoints";
const HAS_CELL_HISTOGRAM: &str = "SimpleGeolocation.Request.HasCellTowers";

/// Values of the `Event` histogram. The numbers must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    RequestStart = 0,
    // Value 1 (response success) is not recorded by the C++ either.
    ResponseNotOk = 2,
    ResponseEmpty = 3,
    ResponseMalformed = 4,
}

/// Values of the `Result` histogram. The numbers must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RequestResult {
    Success = 0,
    Failure = 1,
    ServerError = 2,
    Cancelled = 3,
}

fn record_event(event: Event) {
    histograms().record(EVENT_HISTOGRAM, event as i64);
}

fn record_response_code(code: i32) {
    histograms().record(RESPONSE_CODE_HISTOGRAM, i64::from(code));
}

fn record_response_time(elapsed: TimeDelta, success: bool) {
    let name = if success {
        RESPONSE_SUCCESS_TIME_HISTOGRAM
    } else {
        RESPONSE_FAILURE_TIME_HISTOGRAM
    };
    histograms().record(name, elapsed.in_millis());
}

fn record_result(result: RequestResult, retries: u64) {
    histograms().record(RESULT_HISTOGRAM, result as i64);
    let capped = retries.min(MAX_RETRIES_VALUE_IN_HISTOGRAMS);
    histograms().record(RETRIES_HISTOGRAM, capped as i64);
}

fn record_has_wifi_access_points(value: bool) {
    histograms().record(HAS_WIFI_HISTOGRAM, i64::from(value));
}

fn record_has_cell_towers(value: bool) {
    histograms().record(HAS_CELL_HISTOGRAM, i64::from(value));
}

/// What the request does after a load has completed.
enum Next {
    /// Schedule another attempt.
    Retry { server_error: bool },
    /// Deliver the result to the callback.
    Reply {
        elapsed: TimeDelta,
        server_error: bool,
    },
}

/// The state of one request. The handle [`SimpleGeolocationRequest`] shares it.
struct Inner {
    transport: Rc<dyn HttpTransport>,
    queue: TaskQueue,
    service_url: String,
    api_key: Option<String>,
    /// Empty until [`SimpleGeolocationRequest::make_request`] is called, and
    /// again once the callback has run. That is how a request that is
    /// destroyed before it ends is recognized as cancelled.
    callback: Option<ResponseCallback>,
    /// The URL with its parameters.
    request_url: String,
    /// Identifies the load in flight. `None` when no load is in flight.
    loader_attempt: Option<u64>,
    /// The number of the last load that was started.
    last_attempt: u64,
    request_started_at: TimeTicks,
    retry_sleep_on_server_error: TimeDelta,
    retry_sleep_on_bad_response: TimeDelta,
    timeout: TimeDelta,
    retries: u64,
    /// Updated on each attempt.
    position: Geoposition,
    wifi_data: Option<WifiAccessPointVector>,
    cell_tower_data: Option<CellTowerVector>,
    /// The pending retry.
    request_scheduled: Option<TaskId>,
    /// Stops the request when the timeout passes.
    timeout_timer: Option<TaskId>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        // A request that is destroyed before its callback ran is cancelled.
        if self.callback.is_some() {
            let elapsed = self.queue.now_ticks() - self.request_started_at;
            record_response_time(elapsed, false);
            record_result(RequestResult::Cancelled, self.retries);
        }
        // Destroying a one-shot timer stops it, so cancel the pending tasks.
        let timers = [self.request_scheduled.take(), self.timeout_timer.take()];
        for id in timers.into_iter().flatten() {
            self.queue.cancel(id);
        }
    }
}

/// A handle to one geolocation request. Clones share the same request.
///
/// If the last handle is dropped before the callback runs, the request is
/// silently cancelled.
#[derive(Clone)]
pub struct SimpleGeolocationRequest {
    inner: Rc<RefCell<Inner>>,
}

impl SimpleGeolocationRequest {
    /// Creates a request that is not started yet.
    ///
    /// `service_url` is the server address. `timeout` is the longest time that
    /// the request may take, with its retries. The scan lists are sent when
    /// they are `Some`. `api_key` is appended to the default service URL when
    /// it is not empty.
    pub fn new(
        transport: Rc<dyn HttpTransport>,
        queue: TaskQueue,
        service_url: &str,
        api_key: Option<String>,
        timeout: TimeDelta,
        wifi_data: Option<WifiAccessPointVector>,
        cell_tower_data: Option<CellTowerVector>,
    ) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                transport,
                queue,
                service_url: service_url.to_owned(),
                api_key,
                callback: None,
                request_url: String::new(),
                loader_attempt: None,
                last_attempt: 0,
                request_started_at: TimeTicks::default(),
                retry_sleep_on_server_error: RETRY_SLEEP_ON_SERVER_ERROR,
                retry_sleep_on_bad_response: RETRY_SLEEP_ON_BAD_RESPONSE,
                timeout,
                retries: 0,
                position: Geoposition::default(),
                wifi_data,
                cell_tower_data,
                request_scheduled: None,
                timeout_timer: None,
            })),
        }
    }

    /// Sets the global monitor of this thread. `None` removes it.
    pub fn set_test_monitor(monitor: Option<Rc<dyn SimpleGeolocationRequestTestMonitor>>) {
        set_test_monitor(monitor);
    }

    /// Starts the request. `callback` receives the result, unless the request
    /// is destroyed first.
    pub fn make_request(&self, callback: ResponseCallback) {
        {
            let mut state = self.inner.borrow_mut();
            state.callback = Some(callback);
            let url = geolocation_request_url(&state.service_url, state.api_key.as_deref());
            state.request_url = url;
        }
        let timeout = self.inner.borrow().timeout;
        let timer = self.schedule(timeout, SimpleGeolocationRequest::on_timeout);
        {
            let mut state = self.inner.borrow_mut();
            state.timeout_timer = Some(timer);
            state.request_started_at = state.queue.now_ticks();
        }
        self.start_request();
    }

    /// Sets the delay before a retry after a server error.
    pub fn set_retry_sleep_on_server_error_for_testing(&self, value: TimeDelta) {
        self.inner.borrow_mut().retry_sleep_on_server_error = value;
    }

    /// Sets the delay before a retry after a response that could not be used.
    pub fn set_retry_sleep_on_bad_response_for_testing(&self, value: TimeDelta) {
        self.inner.borrow_mut().retry_sleep_on_bad_response = value;
    }

    /// The request body that would be sent now.
    pub fn format_request_body_for_testing(&self) -> String {
        let now = self.now();
        format_request_body(&self.inner.borrow(), now)
    }

    /// The URL with its parameters. Empty until the request is started.
    pub fn service_url_for_testing(&self) -> String {
        self.inner.borrow().request_url.clone()
    }

    fn queue(&self) -> TaskQueue {
        self.inner.borrow().queue.clone()
    }

    fn now(&self) -> Time {
        self.queue().now()
    }

    /// Posts `action` to run on this request after `delay`. The action does
    /// nothing if the request has been destroyed by then.
    fn schedule(&self, delay: TimeDelta, action: fn(&SimpleGeolocationRequest)) -> TaskId {
        let queue = self.queue();
        let weak: Weak<RefCell<Inner>> = Rc::downgrade(&self.inner);
        queue.post_delayed(delay, move || {
            if let Some(inner) = weak.upgrade() {
                action(&SimpleGeolocationRequest { inner });
            }
        })
    }

    fn start_request(&self) {
        record_event(Event::RequestStart);
        self.inner.borrow_mut().retries += 1;

        let now = self.now();
        let body = format_request_body(&self.inner.borrow(), now);
        let (url, attempt, transport) = {
            let mut state = self.inner.borrow_mut();
            state.last_attempt += 1;
            state.loader_attempt = Some(state.last_attempt);
            (
                state.request_url.clone(),
                state.last_attempt,
                state.transport.clone(),
            )
        };

        // The monitor runs before the load starts, as in C++. The borrows are
        // released first, because the monitor reads the request back.
        if let Some(monitor) = current_test_monitor() {
            monitor.on_start(self);
        }

        let weak: Weak<RefCell<Inner>> = Rc::downgrade(&self.inner);
        transport.post_json(
            &url,
            &body,
            Box::new(move |response| {
                if let Some(inner) = weak.upgrade() {
                    SimpleGeolocationRequest { inner }.on_load_complete(attempt, response);
                }
            }),
        );
    }

    fn on_load_complete(&self, attempt: u64, response: HttpResponse) {
        let next = {
            let mut state = self.inner.borrow_mut();
            // A load that was cancelled, or replaced, is ignored.
            if state.loader_attempt != Some(attempt) {
                return;
            }
            state.loader_attempt = None;

            let is_success = response.body.is_some();
            let response_code = response.response_code;
            record_response_code(response_code);
            let now = state.queue.now();
            let body = response.body.unwrap_or_default();
            let parse_success = get_geolocation_from_response(
                is_success,
                response_code,
                &body,
                &response.final_url,
                &mut state.position,
                now,
            );
            // A response without a body and a 2xx code, or no response at all,
            // counts as a server error. So does any 5xx code.
            let server_error = (!is_success && (response_code == -1 || response_code / 100 == 2))
                || (500..600).contains(&response_code);
            let success = parse_success && state.position.valid();

            // Retry on error, except when the request was rate limited. The
            // caller handles that case.
            if !success && response_code != HTTP_TOO_MANY_REQUESTS {
                Next::Retry { server_error }
            } else {
                let elapsed = state.queue.now_ticks() - state.request_started_at;
                record_response_time(elapsed, success);
                record_result(RequestResult::Success, state.retries);
                Next::Reply {
                    elapsed,
                    server_error,
                }
            }
        };
        match next {
            Next::Retry { server_error } => self.retry(server_error),
            Next::Reply {
                elapsed,
                server_error,
            } => self.reply_and_destroy_self(elapsed, server_error),
        }
    }

    fn retry(&self, server_error: bool) {
        let delay = {
            let state = self.inner.borrow();
            if server_error {
                state.retry_sleep_on_server_error
            } else {
                state.retry_sleep_on_bad_response
            }
        };
        let id = self.schedule(delay, SimpleGeolocationRequest::start_request);
        let previous = self.inner.borrow_mut().request_scheduled.replace(id);
        if let Some(previous) = previous {
            self.queue().cancel(previous);
        }
    }

    /// Stops the timers, then runs the callback with the current position.
    /// The callback may destroy this request, so no borrow is held while it
    /// runs.
    fn reply_and_destroy_self(&self, elapsed: TimeDelta, server_error: bool) {
        let (callback, position, timers, queue) = {
            let mut state = self.inner.borrow_mut();
            state.loader_attempt = None;
            let callback = state.callback.take();
            let timers = [state.timeout_timer.take(), state.request_scheduled.take()];
            (
                callback,
                state.position.clone(),
                timers,
                state.queue.clone(),
            )
        };
        for id in timers.into_iter().flatten() {
            queue.cancel(id);
        }
        if let Some(callback) = callback {
            callback(&position, server_error, elapsed);
        }
    }

    fn on_timeout(&self) {
        let elapsed = {
            let mut state = self.inner.borrow_mut();
            let result = if state.position.status == Status::ServerError {
                RequestResult::ServerError
            } else {
                RequestResult::Failure
            };
            record_result(result, state.retries);
            state.position.status = Status::Timeout;
            state.queue.now_ticks() - state.request_started_at
        };
        // The timeout counts as a server error.
        self.reply_and_destroy_self(elapsed, true);
    }
}

/// Adds the API key to the default service URL. Other URLs are not changed.
fn geolocation_request_url(url: &str, api_key: Option<&str>) -> String {
    let key = match api_key {
        Some(key) if url == DEFAULT_GEOLOCATION_PROVIDER_URL && !key.is_empty() => key,
        _ => return url.to_owned(),
    };
    let mut query = url_util::get_query(url).to_owned();
    if !query.is_empty() {
        query.push('&');
    }
    query.push_str("key=");
    query.push_str(&url_util::escape_query_param_value(key, true));
    url_util::with_query(url, &query)
}

/// Builds the request body from the scan lists.
fn format_request_body(state: &Inner, now: Time) -> String {
    if state.wifi_data.is_none() {
        record_has_wifi_access_points(false);
    }
    if state.cell_tower_data.is_none() {
        record_has_cell_towers(false);
    }
    if state.wifi_data.is_none() && state.cell_tower_data.is_none() {
        return SIMPLE_GEOLOCATION_REQUEST_BODY.to_owned();
    }

    let mut request = Dict::new();
    request.insert("considerIp".to_owned(), Value::Bool(true));
    if let Some(access_points) = &state.wifi_data {
        let list = access_points
            .iter()
            .map(|access_point| Value::Dict(access_point_dictionary(access_point, now)))
            .collect();
        request.insert("wifiAccessPoints".to_owned(), Value::List(list));
    }
    if let Some(cell_towers) = &state.cell_tower_data {
        let list = cell_towers
            .iter()
            .map(|cell_tower| Value::Dict(cell_tower_dictionary(cell_tower, now)))
            .collect();
        request.insert("cellTowers".to_owned(), Value::List(list));
    }

    // The C++ falls back to the simple body when the JSON writer fails. This
    // port's writer cannot fail on these values, so that branch is not here.
    let result = Value::Dict(request).to_json();

    if let Some(access_points) = &state.wifi_data {
        record_has_wifi_access_points(!access_points.is_empty());
    }
    if let Some(cell_towers) = &state.cell_tower_data {
        record_has_cell_towers(!cell_towers.is_empty());
    }
    result
}

fn access_point_dictionary(access_point: &WifiAccessPoint, now: Time) -> Dict {
    let mut dict = Dict::new();
    dict.insert(
        "macAddress".to_owned(),
        Value::String(access_point.mac_address.clone()),
    );
    dict.insert(
        "signalStrength".to_owned(),
        Value::Int(access_point.signal_strength),
    );
    if !access_point.timestamp.is_null() {
        let age = (now - access_point.timestamp).in_millis();
        dict.insert("age".to_owned(), Value::String(age.to_string()));
    }
    dict.insert("channel".to_owned(), Value::Int(access_point.channel));
    dict.insert(
        "signalToNoiseRatio".to_owned(),
        Value::Int(access_point.signal_to_noise),
    );
    dict
}

fn cell_tower_dictionary(cell_tower: &CellTower, now: Time) -> Dict {
    let mut dict = Dict::new();
    dict.insert("cellId".to_owned(), Value::String(cell_tower.ci.clone()));
    dict.insert(
        "locationAreaCode".to_owned(),
        Value::String(cell_tower.lac.clone()),
    );
    dict.insert(
        "mobileCountryCode".to_owned(),
        Value::String(cell_tower.mcc.clone()),
    );
    dict.insert(
        "mobileNetworkCode".to_owned(),
        Value::String(cell_tower.mnc.clone()),
    );
    if !cell_tower.timestamp.is_null() {
        let age = (now - cell_tower.timestamp).in_millis();
        dict.insert("age".to_owned(), Value::String(age.to_string()));
    }
    dict
}

/// Sets the status to a server error and the message to say where it came
/// from. The origin is taken from the URL that answered.
fn print_geolocation_error(server_url: &str, message: &str, position: &mut Geoposition) {
    position.status = Status::ServerError;
    position.error_message = format!(
        "SystemLocationProvider at '{}' : {}.",
        url_util::origin_spec(server_url),
        message
    );
}

/// The number of the value's type, as `base::Value::Type`.
fn value_type_number(value: &Value) -> u32 {
    match value {
        Value::Null => 0,
        Value::Bool(_) => 1,
        Value::Int(_) => 2,
        Value::Double(_) => 3,
        Value::String(_) => 4,
        Value::Dict(_) => 6,
        Value::List(_) => 7,
    }
}

/// Removes `//` and `/* */` comments outside of strings, as the JSON reader
/// with Chromium extensions does. Each comment becomes one space, and the
/// newline that ends a `//` comment is kept. An unterminated `/*` is kept as
/// it is, so that the JSON parser rejects it.
fn strip_json_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    let mut escaped = false;
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        match c {
            '"' => {
                in_string = true;
                out.push(c);
            }
            '/' if chars.peek() == Some(&'/') => {
                while let Some(&next) = chars.peek() {
                    if next == '\n' {
                        break;
                    }
                    chars.next();
                }
                out.push(' ');
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut closed = false;
                while let Some(next) = chars.next() {
                    if next == '*' && chars.peek() == Some(&'/') {
                        chars.next();
                        closed = true;
                        break;
                    }
                }
                if closed {
                    out.push(' ');
                } else {
                    out.push_str("/*");
                }
            }
            _ => out.push(c),
        }
    }
    out
}

/// Reads a server response into `position`. Returns true when the response
/// has a valid shape. An error object makes the status a server error, and the
/// result false.
fn parse_server_response(
    server_url: &str,
    response_body: &str,
    position: &mut Geoposition,
    now: Time,
) -> bool {
    if response_body.is_empty() {
        print_geolocation_error(server_url, "Server returned empty response", position);
        record_event(Event::ResponseEmpty);
        return false;
    }

    let Some(response_value) = Value::from_json(&strip_json_comments(response_body)) else {
        print_geolocation_error(server_url, "JSONReader failed: Invalid JSON", position);
        record_event(Event::ResponseMalformed);
        return false;
    };
    let Value::Dict(response_dict) = &response_value else {
        print_geolocation_error(
            server_url,
            &format!(
                "Unexpected response type : {}",
                value_type_number(&response_value)
            ),
            position,
        );
        record_event(Event::ResponseMalformed);
        return false;
    };

    let error_object = match response_dict.get("error") {
        Some(Value::Dict(dict)) => Some(dict),
        _ => None,
    };
    let location_object = match response_dict.get("location") {
        Some(Value::Dict(dict)) => Some(dict),
        _ => None,
    };

    position.timestamp = now;

    if let Some(error_object) = error_object {
        position.error_message = match error_object.get("message") {
            Some(Value::String(message)) => message.clone(),
            _ => "Server returned error without message.".to_owned(),
        };
        // The code keeps its old value when it is missing.
        if let Some(Value::Int(code)) = error_object.get("code") {
            position.error_code = *code;
        }
    } else {
        position.error_message.clear();
    }

    if let Some(location_object) = location_object {
        let Some(latitude) = location_object.get("lat").and_then(Value::as_double) else {
            print_geolocation_error(server_url, "Missing 'lat' attribute.", position);
            record_event(Event::ResponseMalformed);
            return false;
        };
        position.latitude = latitude;

        let Some(longitude) = location_object.get("lng").and_then(Value::as_double) else {
            print_geolocation_error(server_url, "Missing 'lon' attribute.", position);
            record_event(Event::ResponseMalformed);
            return false;
        };
        position.longitude = longitude;

        let Some(accuracy) = response_dict.get("accuracy").and_then(Value::as_double) else {
            print_geolocation_error(server_url, "Missing 'accuracy' attribute.", position);
            record_event(Event::ResponseMalformed);
            return false;
        };
        position.accuracy = accuracy;
    }

    if error_object.is_some() {
        position.status = Status::ServerError;
        return false;
    }
    // An empty response is status OK, but it is not valid.
    position.status = Status::Ok;
    true
}

/// Reads the result of one HTTP call into `position`.
fn get_geolocation_from_response(
    http_success: bool,
    status_code: i32,
    response_body: &str,
    server_url: &str,
    position: &mut Geoposition,
    now: Time,
) -> bool {
    // The call can fail for many reasons. Most likely the device is offline,
    // or there was no response.
    if !http_success {
        print_geolocation_error(server_url, "No response received", position);
        record_event(Event::ResponseEmpty);
        return false;
    }
    if status_code != HTTP_OK {
        let message = format!("Returned error code {status_code}");
        print_geolocation_error(server_url, &message, position);
        record_event(Event::ResponseNotOk);
        return false;
    }
    parse_server_response(server_url, response_body, position, now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comments_are_removed_outside_strings() {
        assert_eq!(
            "{\"a\": \"//not/*a comment*/\"  , \"b\": 1 }",
            strip_json_comments("{\"a\": \"//not/*a comment*/\" /* gone */, \"b\": 1 }")
        );
        assert_eq!("{ }  \n{}", strip_json_comments("{ } // c\n{}"));
        assert_eq!("{\"a\\\"//\": 1}", strip_json_comments("{\"a\\\"//\": 1}"));
        assert_eq!("1 /*", strip_json_comments("1 /*"));
    }

    #[test]
    fn origin_in_errors_has_trailing_slash() {
        let mut position = Geoposition::default();
        print_geolocation_error("https://localhost/geo?x", "boom", &mut position);
        assert_eq!(
            "SystemLocationProvider at 'https://localhost/' : boom.",
            position.error_message
        );
        assert_eq!(Status::ServerError, position.status);
    }

    #[test]
    fn type_numbers_match_base_value_types() {
        assert_eq!(0, value_type_number(&Value::Null));
        assert_eq!(1, value_type_number(&Value::Bool(true)));
        assert_eq!(2, value_type_number(&Value::Int(1)));
        assert_eq!(3, value_type_number(&Value::Double(1.5)));
        assert_eq!(4, value_type_number(&Value::String(String::new())));
        assert_eq!(6, value_type_number(&Value::Dict(Dict::new())));
        assert_eq!(7, value_type_number(&Value::List(Vec::new())));
    }

    #[test]
    fn api_key_is_added_only_to_default_url() {
        assert_eq!(
            "https://localhost/x",
            geolocation_request_url("https://localhost/x", Some("k/1"))
        );
        assert_eq!(
            format!("{DEFAULT_GEOLOCATION_PROVIDER_URL}key=k%2F1"),
            geolocation_request_url(DEFAULT_GEOLOCATION_PROVIDER_URL, Some("k/1"))
        );
        assert_eq!(
            DEFAULT_GEOLOCATION_PROVIDER_URL,
            geolocation_request_url(DEFAULT_GEOLOCATION_PROVIDER_URL, Some(""))
        );
    }
}
