// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/timezone/timezone_request.{h,cc}`.
//!
//! `TimeZoneRequest` sends a geoposition to the timezone service and reads the
//! timezone from the JSON answer, retrying on errors until a timeout.
//!
//! The network is the caller's. The C++ uses `network::SimpleURLLoader` on a
//! `network::SharedURLLoaderFactory`; here that is the [`UrlLoaderFactory`]
//! trait, as in the other ports of Mojo loaders. The request has no traffic
//! annotation, since that is a Mojo value.

use std::cell::RefCell;
use std::rc::Rc;

use ash_geolocation_1::geoposition::Geoposition;
use chromium_base::escape::escape_query_param_value;
use chromium_base::metrics::Histograms;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_base::value::{JsonOptions, Value};
use net_base_s2::load_flags::{LOAD_BYPASS_CACHE, LOAD_DISABLE_CACHE};
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;

/// `kDefaultTimezoneProviderUrl`.
const DEFAULT_TIMEZONE_PROVIDER_URL: &str = "https://maps.googleapis.com/maps/api/timezone/json?";

/// `net::HTTP_OK`.
const HTTP_OK: i32 = 200;

const KEY_STRING: &str = "key";
// Language parameter is unsupported for now.
const LOCATION_STRING: &str = "location";
const SENSOR_STRING: &str = "sensor";
const TIMESTAMP_STRING: &str = "timestamp";

const DST_OFFSET_STRING: &str = "dstOffset";
const RAW_OFFSET_STRING: &str = "rawOffset";
const TIME_ZONE_ID_STRING: &str = "timeZoneId";
const TIME_ZONE_NAME_STRING: &str = "timeZoneName";
const STATUS_STRING: &str = "status";
const ERROR_MESSAGE_STRING: &str = "error_message";

/// Sleep between timezone request retry on HTTP error, in seconds.
const RESOLVE_TIME_ZONE_RETRY_SLEEP_ON_SERVER_ERROR_SECONDS: i64 = 5;

/// Sleep between timezone request retry on bad server response, in seconds.
const RESOLVE_TIME_ZONE_RETRY_SLEEP_BAD_RESPONSE_SECONDS: i64 = 10;

// The UMA histograms of this file, for the thread.
thread_local! {
    static HISTOGRAMS: Histograms = Histograms::default();
}

/// The histograms that this file records to. Clones share the samples.
pub fn histograms() -> Histograms {
    HISTOGRAMS.with(Clone::clone)
}

/// `TimeZoneRequestEvent`. The values are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
enum TimeZoneRequestEvent {
    RequestStart = 0,
    ResponseSuccess = 1,
    ResponseNotOk = 2,
    ResponseEmpty = 3,
    ResponseMalformed = 4,
}

/// `TIMEZONE_REQUEST_EVENT_COUNT`.
const TIMEZONE_REQUEST_EVENT_COUNT: i64 = 5;

/// `TimeZoneRequestResult`. The values are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
enum TimeZoneRequestResult {
    Success = 0,
    Failure = 1,
    ServerError = 2,
    Cancelled = 3,
}

/// `TIMEZONE_REQUEST_RESULT_COUNT`.
const TIMEZONE_REQUEST_RESULT_COUNT: i64 = 4;

/// `TimeZoneResponseData::Status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeZoneResponseStatus {
    Ok,
    InvalidRequest,
    OverQueryLimit,
    RequestDenied,
    UnknownError,
    ZeroResults,
    /// A local problem.
    RequestError,
}

/// The status strings of the server, and the value of each. `REQUEST_ERROR` is
/// local and has no string.
const STATUS_STRING_TO_ENUM: [(&str, TimeZoneResponseStatus); 6] = [
    ("OK", TimeZoneResponseStatus::Ok),
    ("INVALID_REQUEST", TimeZoneResponseStatus::InvalidRequest),
    ("OVER_QUERY_LIMIT", TimeZoneResponseStatus::OverQueryLimit),
    ("REQUEST_DENIED", TimeZoneResponseStatus::RequestDenied),
    ("UNKNOWN_ERROR", TimeZoneResponseStatus::UnknownError),
    ("ZERO_RESULTS", TimeZoneResponseStatus::ZeroResults),
];

/// `TimeZoneResponseData`.
#[derive(Clone, Debug, PartialEq)]
pub struct TimeZoneResponseData {
    pub dst_offset: f64,
    pub raw_offset: f64,
    pub time_zone_id: String,
    pub time_zone_name: String,
    pub error_message: String,
    pub status: TimeZoneResponseStatus,
}

impl Default for TimeZoneResponseData {
    /// `TimeZoneResponseData::TimeZoneResponseData()`.
    fn default() -> Self {
        Self {
            dst_offset: 0.0,
            raw_offset: 0.0,
            time_zone_id: String::new(),
            time_zone_name: String::new(),
            error_message: String::new(),
            status: TimeZoneResponseStatus::ZeroResults,
        }
    }
}

/// The `%f` of printf: six decimals, and `nan` or `inf` for the others.
fn format_f(value: f64) -> String {
    if value.is_nan() {
        "nan".to_string()
    } else if value.is_infinite() {
        if value > 0.0 { "inf" } else { "-inf" }.to_string()
    } else {
        format!("{value:.6}")
    }
}

impl TimeZoneResponseData {
    /// `TimeZoneResponseData::ToStringForDebug`.
    pub fn to_string_for_debug(&self) -> String {
        const STATUS2STRING: [&str; 7] = [
            "OK",
            "INVALID_REQUEST",
            "OVER_QUERY_LIMIT",
            "REQUEST_DENIED",
            "UNKNOWN_ERROR",
            "ZERO_RESULTS",
            "REQUEST_ERROR",
        ];
        let status = self.status as usize;
        let status_name = STATUS2STRING.get(status).copied().unwrap_or("unknown");
        format!(
            "dstOffset={}, rawOffset={}, timeZoneId='{}', timeZoneName='{}', \
             error_message='{}', status={} ({})",
            format_f(self.dst_offset),
            format_f(self.raw_offset),
            self.time_zone_id,
            self.time_zone_name,
            self.error_message,
            status,
            status_name
        )
    }
}

/// `DefaultTimezoneProviderURL()`.
pub fn default_timezone_provider_url() -> GURL {
    url_parse_s1::gurl(DEFAULT_TIMEZONE_PROVIDER_URL)
}

/// The request that a loader sends. It has no traffic annotation.
#[derive(Clone, Debug, PartialEq)]
pub struct UrlLoaderRequest {
    pub url: GURL,
    /// `load_flags`.
    pub load_flags: i32,
    /// `credentials_mode` is `kOmit` when true.
    pub omit_credentials: bool,
}

/// What a finished `SimpleURLLoader` reports.
#[derive(Clone, Debug, PartialEq)]
pub struct UrlLoadResult {
    /// The body. `None` when there was no response, as `std::optional` in
    /// `DownloadToStringOfUnboundedSizeUntilCrashAndDie`. The body may hold any
    /// bytes.
    pub body: Option<Vec<u8>>,
    /// `ResponseInfo()->headers->response_code()`, if there were headers.
    pub response_code: Option<i32>,
    /// `GetFinalURL()`.
    pub final_url: GURL,
}

/// A request in progress. Dropping it cancels the request.
pub trait UrlLoader {}

/// `network::SharedURLLoaderFactory`, for the one call that this port makes.
pub trait UrlLoaderFactory {
    /// `CreateURLLoader` followed by `DownloadToStringOfUnboundedSizeUntilCrashAndDie`.
    /// `on_complete` runs once, when the request has finished.
    fn download_to_string_of_unbounded_size(
        &self,
        request: UrlLoaderRequest,
        on_complete: Box<dyn FnOnce(UrlLoadResult)>,
    ) -> Box<dyn UrlLoader>;
}

/// `TimeZoneRequest::TimeZoneResponseCallback`. The second argument is true
/// when there was a server or network error.
pub type TimeZoneResponseCallback = Box<dyn FnOnce(Box<TimeZoneResponseData>, bool)>;

/// `TimeZoneRequestURL`: the request URL. `sensor` is whether the location was
/// found with a hardware sensor.
///
/// The API key is passed in, where the C++ reads `google_apis::GetAPIKey()`.
/// It is added only for the default provider, and only when it is not empty.
fn time_zone_request_url(
    url: &GURL,
    geoposition: &Geoposition,
    timestamp: Time,
    sensor: bool,
    api_key: &str,
) -> GURL {
    let mut query = url.get_query();
    query.extend_from_slice(
        format!(
            "{}={},{}",
            LOCATION_STRING,
            format_f(geoposition.latitude),
            format_f(geoposition.longitude)
        )
        .as_bytes(),
    );
    if url.spec() == default_timezone_provider_url().spec() && !api_key.is_empty() {
        query.push(b'&');
        query.extend_from_slice(KEY_STRING.as_bytes());
        query.push(b'=');
        query.extend_from_slice(escape_query_param_value(api_key.as_bytes(), true).as_bytes());
    }
    query.extend_from_slice(format!("&{}={}", TIMESTAMP_STRING, timestamp.to_time_t()).as_bytes());
    query.push(b'&');
    query.extend_from_slice(SENSOR_STRING.as_bytes());
    query.push(b'=');
    query.extend_from_slice(if sensor { b"true" } else { b"false" });

    let mut replacements = Replacements::<u8>::default();
    replacements.set_query_str(&query);
    url.replace_components(&url_parse_s1::Url::default(), &replacements)
}

/// `PrintTimeZoneError`. Sets the local error status and the message.
fn print_time_zone_error(server_url: &GURL, message: &str, timezone: &mut TimeZoneResponseData) {
    timezone.status = TimeZoneResponseStatus::RequestError;
    let origin_url = server_url.deprecated_get_origin_as_url(&url_parse_s1::Url::default());
    let origin = String::from_utf8_lossy(origin_url.spec());
    timezone.error_message = format!("TimeZone provider at '{origin}' : {message}.");
    // The C++ logs this as a warning.
}

/// `ParseServerResponse`. Returns true if parsing was successful. Sets
/// `timezone` to the parsed timezone if a valid one was received, and otherwise
/// leaves it unchanged, as far as the C++ does.
fn parse_server_response(
    server_url: &GURL,
    response_body: &[u8],
    timezone: &mut TimeZoneResponseData,
) -> bool {
    if response_body.is_empty() {
        print_time_zone_error(server_url, "Server returned empty response", timezone);
        record_uma_event(TimeZoneRequestEvent::ResponseEmpty);
        return false;
    }

    // The JSON reader accepts the Chromium extensions (comments, newlines in
    // strings and `\x` escapes), and rejects bytes
    // that are not UTF-8. `chromium_base` gives no error text, so the message
    // below is not the parser's own.
    let parsed = std::str::from_utf8(response_body)
        .ok()
        .and_then(|text| Value::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS));
    let Some(parsed) = parsed else {
        print_time_zone_error(server_url, "JSONReader failed: parse error", timezone);
        record_uma_event(TimeZoneRequestEvent::ResponseMalformed);
        return false;
    };

    let Some(response_object) = parsed.as_dict() else {
        let type_number = value_type_number(&parsed);
        print_time_zone_error(
            server_url,
            &format!("Unexpected response type : {type_number}"),
            timezone,
        );
        record_uma_event(TimeZoneRequestEvent::ResponseMalformed);
        return false;
    };

    let Some(status) = response_object.get(STATUS_STRING).and_then(Value::as_str) else {
        print_time_zone_error(server_url, "Missing status attribute.", timezone);
        record_uma_event(TimeZoneRequestEvent::ResponseMalformed);
        return false;
    };

    let mut found = false;
    for (string, value) in STATUS_STRING_TO_ENUM {
        if status != string {
            continue;
        }
        timezone.status = value;
        found = true;
        break;
    }

    if !found {
        print_time_zone_error(
            server_url,
            &format!("Bad status attribute value: '{status}'"),
            timezone,
        );
        record_uma_event(TimeZoneRequestEvent::ResponseMalformed);
        return false;
    }

    let status_ok = timezone.status == TimeZoneResponseStatus::Ok;

    // `FindDouble` also accepts whole numbers, which `as_double` does.
    if let Some(dst_offset) = find_double(response_object, DST_OFFSET_STRING) {
        timezone.dst_offset = dst_offset;
    } else if status_ok {
        print_time_zone_error(server_url, "Missing dstOffset attribute.", timezone);
        record_uma_event(TimeZoneRequestEvent::ResponseMalformed);
        return false;
    }

    if let Some(raw_offset) = find_double(response_object, RAW_OFFSET_STRING) {
        timezone.raw_offset = raw_offset;
    } else if status_ok {
        print_time_zone_error(server_url, "Missing rawOffset attribute.", timezone);
        record_uma_event(TimeZoneRequestEvent::ResponseMalformed);
        return false;
    }

    if let Some(time_zone_id) = find_string(response_object, TIME_ZONE_ID_STRING) {
        timezone.time_zone_id = time_zone_id.to_string();
    } else if status_ok {
        print_time_zone_error(server_url, "Missing timeZoneId attribute.", timezone);
        record_uma_event(TimeZoneRequestEvent::ResponseMalformed);
        return false;
    }

    if let Some(time_zone_name) = find_string(response_object, TIME_ZONE_NAME_STRING) {
        timezone.time_zone_name = time_zone_name.to_string();
    } else if status_ok {
        print_time_zone_error(server_url, "Missing timeZoneName attribute.", timezone);
        record_uma_event(TimeZoneRequestEvent::ResponseMalformed);
        return false;
    }

    // "error_message" field is optional. Ignore result.
    if let Some(error_message) = find_string(response_object, ERROR_MESSAGE_STRING) {
        timezone.error_message = error_message.to_string();
    }

    true
}

/// `base::Value::FindDouble`: a double, or a whole number, under `key`.
fn find_double(dict: &chromium_base::value::Dict, key: &str) -> Option<f64> {
    dict.get(key).and_then(Value::as_double)
}

/// `base::Value::FindString`: a string under `key`.
fn find_string<'a>(dict: &'a chromium_base::value::Dict, key: &str) -> Option<&'a str> {
    dict.get(key).and_then(Value::as_str)
}

/// The number of `base::Value::Type`, for the message about a wrong type.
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

/// `GetTimeZoneFromResponse`. Attempts to read the timezone from the response.
/// Detects and indicates the various failure cases.
fn get_time_zone_from_response(
    http_success: bool,
    status_code: i32,
    response_body: &[u8],
    server_url: &GURL,
) -> Box<TimeZoneResponseData> {
    let mut timezone = Box::new(TimeZoneResponseData::default());

    // HttpPost can fail for a number of reasons. Most likely this is because
    // we're offline, or there was no response.
    if !http_success {
        print_time_zone_error(server_url, "No response received", &mut timezone);
        record_uma_event(TimeZoneRequestEvent::ResponseEmpty);
        return timezone;
    }
    if status_code != HTTP_OK {
        let message = format!("Returned error code {status_code}");
        print_time_zone_error(server_url, &message, &mut timezone);
        record_uma_event(TimeZoneRequestEvent::ResponseNotOk);
        return timezone;
    }

    if !parse_server_response(server_url, response_body, &mut timezone) {
        return timezone;
    }

    record_uma_event(TimeZoneRequestEvent::ResponseSuccess);
    timezone
}

/// `RecordUmaEvent`. Too many requests (more than 1) mean there is a problem in
/// the implementation.
fn record_uma_event(event: TimeZoneRequestEvent) {
    histograms().record("TimeZone.TimeZoneRequest.Event", event as i64);
    debug_assert!((event as i64) < TIMEZONE_REQUEST_EVENT_COUNT);
}

/// `RecordUmaResponseCode`.
fn record_uma_response_code(code: i32) {
    histograms().record("TimeZone.TimeZoneRequest.ResponseCode", i64::from(code));
}

/// `RecordUmaResponseTime`. Slow timezone resolve leads to bad user experience.
fn record_uma_response_time(elapsed: TimeDelta, success: bool) {
    let name = if success {
        "TimeZone.TimeZoneRequest.ResponseSuccessTime"
    } else {
        "TimeZone.TimeZoneRequest.ResponseFailureTime"
    };
    histograms().record(name, elapsed.in_millis());
}

/// `RecordUmaResult`.
fn record_uma_result(result: TimeZoneRequestResult, retries: u32) {
    histograms().record("TimeZone.TimeZoneRequest.Result", result as i64);
    debug_assert!((result as i64) < TIMEZONE_REQUEST_RESULT_COUNT);
    histograms().record("TimeZone.TimeZoneRequest.Retries", i64::from(retries));
}

/// The state of a request. Timers and loader callbacks hold a `Weak` to it.
struct State {
    queue: TaskQueue,
    api_key: String,
    shared_url_loader_factory: Rc<dyn UrlLoaderFactory>,
    service_url: GURL,
    geoposition: Geoposition,
    timestamp: Time,
    callback: Option<TimeZoneResponseCallback>,
    request_url: GURL,
    url_loader: Option<Box<dyn UrlLoader>>,
    /// When the request was actually started.
    request_started_at: TimeTicks,
    /// Absolute time, when it is passed no more retry requests are allowed.
    retry_timeout_abs: TimeTicks,
    /// The pending retry, the `OneShotTimer`.
    timezone_request_scheduled: Option<TaskId>,
    retry_sleep_on_server_error: TimeDelta,
    retry_sleep_on_bad_response: TimeDelta,
    /// Number of retry attempts.
    retries: u32,
}

/// `TimeZoneRequest`. Takes a geolocation and sends it to a server to get the
/// local timezone. The request is owned by the caller, usually a
/// `TimeZoneProvider`. Dropping it before the callback runs cancels the request
/// silently.
pub struct TimeZoneRequest {
    state: Rc<RefCell<State>>,
}

impl TimeZoneRequest {
    /// `retry_timeout` is how long to retry on error. Zero is a single request.
    ///
    /// `api_key` is `google_apis::GetAPIKey()`, which the C++ reads when the
    /// request is made. `queue` is the sequence of the request, for its clock
    /// and its timers.
    pub fn new(
        queue: TaskQueue,
        api_key: String,
        factory: Rc<dyn UrlLoaderFactory>,
        service_url: GURL,
        geoposition: Geoposition,
        timestamp: Time,
        retry_timeout: TimeDelta,
    ) -> Self {
        let retry_timeout_abs = queue.now_ticks() + retry_timeout;
        Self {
            state: Rc::new(RefCell::new(State {
                queue,
                api_key,
                shared_url_loader_factory: factory,
                service_url,
                geoposition,
                timestamp,
                callback: None,
                request_url: GURL::default(),
                url_loader: None,
                request_started_at: TimeTicks::default(),
                retry_timeout_abs,
                timezone_request_scheduled: None,
                retry_sleep_on_server_error: TimeDelta::from_secs(
                    RESOLVE_TIME_ZONE_RETRY_SLEEP_ON_SERVER_ERROR_SECONDS,
                ),
                retry_sleep_on_bad_response: TimeDelta::from_secs(
                    RESOLVE_TIME_ZONE_RETRY_SLEEP_BAD_RESPONSE_SECONDS,
                ),
                retries: 0,
            })),
        }
    }

    /// `MakeRequest`. Starts the request.
    pub fn make_request(&self, callback: TimeZoneResponseCallback) {
        // `TimeZoneRequestURL(service_url_, geoposition_, timestamp_, false)`.
        let request_url = {
            let state = self.state.borrow();
            time_zone_request_url(
                &state.service_url,
                &state.geoposition,
                state.timestamp,
                false,
                &state.api_key,
            )
        };
        {
            let mut state = self.state.borrow_mut();
            state.callback = Some(callback);
            state.request_url = request_url;
        }
        start_request(&self.state);
    }

    /// `set_retry_sleep_on_server_error_for_testing`.
    pub fn set_retry_sleep_on_server_error_for_testing(&self, value: TimeDelta) {
        self.state.borrow_mut().retry_sleep_on_server_error = value;
    }

    /// `set_retry_sleep_on_bad_response_for_testing`.
    pub fn set_retry_sleep_on_bad_response_for_testing(&self, value: TimeDelta) {
        self.state.borrow_mut().retry_sleep_on_bad_response = value;
    }
}

impl Drop for TimeZoneRequest {
    /// `~TimeZoneRequest`. If the callback has not run, the request is
    /// cancelled, and its timer stops.
    fn drop(&mut self) {
        let (cancelled, elapsed, retries, timer, queue) = {
            let state = self.state.borrow();
            (
                state.callback.is_some(),
                state.queue.now_ticks() - state.request_started_at,
                state.retries,
                state.timezone_request_scheduled,
                state.queue.clone(),
            )
        };
        if let Some(timer) = timer {
            queue.cancel(timer);
        }
        if cancelled {
            record_uma_response_time(elapsed, false);
            record_uma_result(TimeZoneRequestResult::Cancelled, retries);
        }
    }
}

/// `StartRequest`. Starts a new attempt, and the loader that makes it.
fn start_request(state: &Rc<RefCell<State>>) {
    let (request, factory) = {
        let mut s = state.borrow_mut();
        record_uma_event(TimeZoneRequestEvent::RequestStart);
        s.request_started_at = s.queue.now_ticks();
        s.retries += 1;
        let request = UrlLoaderRequest {
            url: s.request_url.clone(),
            load_flags: LOAD_BYPASS_CACHE | LOAD_DISABLE_CACHE,
            omit_credentials: true,
        };
        (request, s.shared_url_loader_factory.clone())
    };

    // The loader is owned by the request, so the callback holds a `Weak`.
    let weak = Rc::downgrade(state);
    let loader = factory.download_to_string_of_unbounded_size(
        request,
        Box::new(move |result| {
            if let Some(state) = weak.upgrade() {
                on_simple_loader_complete(&state, result);
            }
        }),
    );
    // The previous loader, if any, is dropped after the borrow ends, since
    // dropping a loader can run code.
    let previous = state.borrow_mut().url_loader.replace(loader);
    drop(previous);
}

/// `Retry`. Schedules the next attempt, after a delay that doubles each time.
fn retry(state: &Rc<RefCell<State>>, server_error: bool) {
    let (delay, queue, previous_timer) = {
        let mut s = state.borrow_mut();
        let delay = if server_error {
            s.retry_sleep_on_server_error
        } else {
            s.retry_sleep_on_bad_response
        };
        s.retry_sleep_on_server_error = s.retry_sleep_on_server_error.mul(2);
        s.retry_sleep_on_bad_response = s.retry_sleep_on_bad_response.mul(2);
        (delay, s.queue.clone(), s.timezone_request_scheduled.take())
    };
    // Starting a running timer stops the old one.
    if let Some(previous) = previous_timer {
        queue.cancel(previous);
    }
    let weak = Rc::downgrade(state);
    let timer = queue.post_delayed(delay, move || {
        if let Some(state) = weak.upgrade() {
            // The timer has fired, so there is nothing to cancel.
            state.borrow_mut().timezone_request_scheduled = None;
            start_request(&state);
        }
    });
    state.borrow_mut().timezone_request_scheduled = Some(timer);
}

/// `OnSimpleLoaderComplete`.
fn on_simple_loader_complete(state: &Rc<RefCell<State>>, result: UrlLoadResult) {
    let is_success = result.body.is_some();
    let response_code = result.response_code.unwrap_or(-1);
    record_uma_response_code(response_code);

    let body = result.body.unwrap_or_default();
    let timezone = get_time_zone_from_response(is_success, response_code, &body, &result.final_url);
    let server_error = !is_success || (500..600).contains(&response_code);

    // The loader is finished. It is dropped after the borrow ends.
    let finished_loader = state.borrow_mut().url_loader.take();

    let (now, retry_timeout, request_started_at, retries) = {
        let s = state.borrow();
        let now = s.queue.now_ticks();
        (
            now,
            now >= s.retry_timeout_abs,
            s.request_started_at,
            s.retries,
        )
    };

    let success = timezone.status == TimeZoneResponseStatus::Ok;
    if !success && !retry_timeout {
        drop(finished_loader);
        retry(state, server_error);
        return;
    }
    record_uma_response_time(now - request_started_at, success);

    let result = if server_error {
        TimeZoneRequestResult::ServerError
    } else if success {
        TimeZoneRequestResult::Success
    } else {
        TimeZoneRequestResult::Failure
    };
    record_uma_result(result, retries);

    // The callback is taken out first. Empty means the request is complete.
    let callback = state.borrow_mut().callback.take();
    drop(finished_loader);
    if let Some(callback) = callback {
        // The callback usually destroys the request. Nothing is used after it.
        callback(timezone, server_error);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A factory that keeps the requests and the completions, so that a test
    /// finishes each request itself.
    /// A completion of a fake request.
    type Completion = Box<dyn FnOnce(UrlLoadResult)>;

    #[derive(Default)]
    struct FakeFactory {
        requests: RefCell<Vec<UrlLoaderRequest>>,
        completions: RefCell<Vec<Completion>>,
    }

    struct FakeLoader;

    impl UrlLoader for FakeLoader {}

    impl UrlLoaderFactory for FakeFactory {
        fn download_to_string_of_unbounded_size(
            &self,
            request: UrlLoaderRequest,
            on_complete: Box<dyn FnOnce(UrlLoadResult)>,
        ) -> Box<dyn UrlLoader> {
            self.requests.borrow_mut().push(request);
            self.completions.borrow_mut().push(on_complete);
            Box::new(FakeLoader)
        }
    }

    fn origin_url() -> GURL {
        url_parse_s1::gurl("https://maps.googleapis.com/")
    }

    const OK_BODY: &str = r#"{"status":"OK","dstOffset":3600,"rawOffset":-18000,"timeZoneId":"America/New_York","timeZoneName":"Eastern Daylight Time"}"#;

    fn parse(body: &str, data: &mut TimeZoneResponseData) -> bool {
        parse_server_response(&origin_url(), body.as_bytes(), data)
    }

    #[test]
    fn default_response_data_is_zero_results() {
        let data = TimeZoneResponseData::default();
        assert_eq!(data.status, TimeZoneResponseStatus::ZeroResults);
        assert_eq!(
            data.to_string_for_debug(),
            "dstOffset=0.000000, rawOffset=0.000000, timeZoneId='', timeZoneName='', \
             error_message='', status=5 (ZERO_RESULTS)"
        );
    }

    #[test]
    fn valid_response_fills_the_timezone() {
        let mut data = TimeZoneResponseData::default();
        assert!(parse(OK_BODY, &mut data));
        assert_eq!(data.status, TimeZoneResponseStatus::Ok);
        assert_eq!(data.dst_offset, 3600.0);
        assert_eq!(data.raw_offset, -18000.0);
        assert_eq!(data.time_zone_id, "America/New_York");
        assert_eq!(data.time_zone_name, "Eastern Daylight Time");
        assert_eq!(data.error_message, "");
    }

    #[test]
    fn comments_are_accepted() {
        let mut data = TimeZoneResponseData::default();
        let body = "{ // comment\n \"status\": \"ZERO_RESULTS\" }";
        assert!(parse(body, &mut data));
        assert_eq!(data.status, TimeZoneResponseStatus::ZeroResults);
    }

    #[test]
    fn empty_body_is_an_error() {
        let mut data = TimeZoneResponseData::default();
        assert!(!parse("", &mut data));
        assert_eq!(data.status, TimeZoneResponseStatus::RequestError);
        assert!(data
            .error_message
            .ends_with("Server returned empty response."));
    }

    #[test]
    fn a_non_object_is_an_error() {
        let mut data = TimeZoneResponseData::default();
        assert!(!parse("[1]", &mut data));
        assert_eq!(data.status, TimeZoneResponseStatus::RequestError);
        assert!(data
            .error_message
            .ends_with("Unexpected response type : 7."));
    }

    #[test]
    fn an_unknown_status_is_an_error() {
        let mut data = TimeZoneResponseData::default();
        assert!(!parse(r#"{"status":"FOO"}"#, &mut data));
        assert!(data
            .error_message
            .ends_with("Bad status attribute value: 'FOO'."));
    }

    #[test]
    fn a_missing_offset_is_an_error_only_when_the_status_is_ok() {
        let mut data = TimeZoneResponseData::default();
        assert!(!parse(r#"{"status":"OK"}"#, &mut data));
        // The message gets its own period, as in the C++, so it ends in two.
        assert!(data
            .error_message
            .ends_with("Missing dstOffset attribute.."));

        let mut data = TimeZoneResponseData::default();
        assert!(parse(r#"{"status":"ZERO_RESULTS"}"#, &mut data));
        assert_eq!(data.status, TimeZoneResponseStatus::ZeroResults);
    }

    #[test]
    fn the_error_message_is_read_when_present() {
        let mut data = TimeZoneResponseData::default();
        assert!(parse(
            r#"{"status":"REQUEST_DENIED","error_message":"no key"}"#,
            &mut data
        ));
        assert_eq!(data.status, TimeZoneResponseStatus::RequestDenied);
        assert_eq!(data.error_message, "no key");
    }

    #[test]
    fn a_missing_response_and_an_http_error_are_reported() {
        let mut data = get_time_zone_from_response(false, -1, b"", &origin_url());
        assert_eq!(data.status, TimeZoneResponseStatus::RequestError);
        assert!(data.error_message.ends_with("No response received."));

        data = get_time_zone_from_response(true, 503, OK_BODY.as_bytes(), &origin_url());
        assert_eq!(data.status, TimeZoneResponseStatus::RequestError);
        assert!(data.error_message.ends_with("Returned error code 503."));
    }

    #[test]
    fn the_default_url_gets_the_key_and_the_timestamp() {
        let location = Geoposition {
            latitude: 1.5,
            longitude: -2.25,
            ..Geoposition::default()
        };
        let url = time_zone_request_url(
            &default_timezone_provider_url(),
            &location,
            Time::from_time_t(86400),
            false,
            "abc",
        );
        assert_eq!(
            String::from_utf8_lossy(url.spec()),
            "https://maps.googleapis.com/maps/api/timezone/json?\
             location=1.500000,-2.250000&key=abc&timestamp=86400&sensor=false"
        );
    }

    /// The callback's arguments, once it has run.
    type Outcome = Rc<RefCell<Option<(Box<TimeZoneResponseData>, bool)>>>;

    #[test]
    fn a_request_finishes_with_the_parsed_timezone() {
        let queue = TaskQueue::default();
        let factory = Rc::new(FakeFactory::default());
        let request = TimeZoneRequest::new(
            queue,
            "abc".to_string(),
            factory.clone(),
            default_timezone_provider_url(),
            Geoposition::default(),
            Time::from_time_t(0),
            TimeDelta::from_secs(0),
        );
        let result: Outcome = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&result);
        request.make_request(Box::new(move |data, server_error| {
            *sink.borrow_mut() = Some((data, server_error));
        }));

        let sent = factory.requests.borrow();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].load_flags, LOAD_BYPASS_CACHE | LOAD_DISABLE_CACHE);
        assert!(sent[0].omit_credentials);
        drop(sent);

        let completion = factory.completions.borrow_mut().remove(0);
        completion(UrlLoadResult {
            body: Some(OK_BODY.as_bytes().to_vec()),
            response_code: Some(200),
            final_url: default_timezone_provider_url(),
        });

        let (data, server_error) = result.borrow_mut().take().expect("callback ran");
        assert!(!server_error);
        assert_eq!(data.status, TimeZoneResponseStatus::Ok);
        assert_eq!(data.time_zone_id, "America/New_York");
    }

    #[test]
    fn a_server_error_without_retry_time_is_reported_as_one() {
        let queue = TaskQueue::default();
        let factory = Rc::new(FakeFactory::default());
        let request = TimeZoneRequest::new(
            queue,
            String::new(),
            factory.clone(),
            default_timezone_provider_url(),
            Geoposition::default(),
            Time::from_time_t(0),
            TimeDelta::from_secs(0),
        );
        let result: Outcome = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&result);
        request.make_request(Box::new(move |data, server_error| {
            *sink.borrow_mut() = Some((data, server_error));
        }));

        let completion = factory.completions.borrow_mut().remove(0);
        completion(UrlLoadResult {
            body: Some(Vec::new()),
            response_code: Some(500),
            final_url: default_timezone_provider_url(),
        });

        let (data, server_error) = result.borrow_mut().take().expect("callback ran");
        assert!(server_error);
        assert_eq!(data.status, TimeZoneResponseStatus::RequestError);
        assert!(data.error_message.ends_with("Returned error code 500."));
    }

    /// The URL of the timezone tests, which is not the default provider.
    const TEST_PROVIDER_URL: &str = "https://localhost/maps/api/timezone/json?";

    /// The URL that the request of the timezone tests sends.
    const SIMPLE_REQUEST_URL: &str = "https://localhost/maps/api/timezone/json?location=39.603481,-119.682251&timestamp=1451161200&sensor=false";

    const SIMPLE_RESPONSE_BODY: &str = "{\n    \"dstOffset\" : 0.0,\n    \"rawOffset\" : -28800.0,\n    \"status\" : \"OK\",\n    \"timeZoneId\" : \"America/Los_Angeles\",\n    \"timeZoneName\" : \"Pacific Standard Time\"\n}";

    /// The request of the timezone tests. The retry sleeps are 200 ms, as in the
    /// C++ test.
    fn timezone_test_request(
        queue: &TaskQueue,
        factory: &Rc<FakeFactory>,
        timeout_secs: i64,
    ) -> TimeZoneRequest {
        let request = TimeZoneRequest::new(
            queue.clone(),
            String::new(),
            factory.clone(),
            url_parse_s1::gurl(TEST_PROVIDER_URL),
            Geoposition {
                latitude: 39.6034810,
                longitude: -119.6822510,
                accuracy: 1.0,
                ..Geoposition::default()
            },
            Time::from_time_t(1451161200),
            TimeDelta::from_secs(timeout_secs),
        );
        request.set_retry_sleep_on_server_error_for_testing(TimeDelta::from_millis(200));
        request.set_retry_sleep_on_bad_response_for_testing(TimeDelta::from_millis(200));
        request
    }

    /// Runs the queue, and answers each request with `respond(attempt)`, where
    /// `attempt` counts from 1, until `done` is true. Time moves in steps of one
    /// millisecond, so that each timer runs at its due time.
    fn serve(
        queue: &TaskQueue,
        factory: &FakeFactory,
        respond: impl Fn(usize) -> UrlLoadResult,
        done: impl Fn() -> bool,
    ) {
        let mut attempt = 0;
        for _ in 0..100_000 {
            queue.run_until_idle();
            // The batch is taken out first: an answer can start the next request.
            let batch: Vec<Completion> = factory.completions.borrow_mut().drain(..).collect();
            for completion in batch {
                attempt += 1;
                completion(respond(attempt));
            }
            if done() {
                return;
            }
            queue.fast_forward_by(TimeDelta::from_millis(1));
        }
        panic!("the timezone request did not finish");
    }

    /// `TimeZoneTest.ResponseOK`.
    #[test]
    fn response_ok() {
        let queue = TaskQueue::default();
        let factory = Rc::new(FakeFactory::default());
        let request = timezone_test_request(&queue, &factory, 1);
        let result: Outcome = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&result);
        request.make_request(Box::new(move |data, server_error| {
            *sink.borrow_mut() = Some((data, server_error));
        }));

        serve(
            &queue,
            &factory,
            |_| UrlLoadResult {
                body: Some(SIMPLE_RESPONSE_BODY.as_bytes().to_vec()),
                response_code: Some(200),
                final_url: url_parse_s1::gurl(TEST_PROVIDER_URL),
            },
            || result.borrow().is_some(),
        );

        let sent = factory.requests.borrow();
        assert_eq!(
            String::from_utf8_lossy(sent[0].url.spec()),
            SIMPLE_REQUEST_URL
        );
        assert_eq!(sent.len(), 1);
        drop(sent);
        let (data, server_error) = result.borrow_mut().take().expect("callback ran");
        assert_eq!(
            data.to_string_for_debug(),
            "dstOffset=0.000000, rawOffset=-28800.000000, timeZoneId='America/Los_Angeles', \
             timeZoneName='Pacific Standard Time', error_message='', status=0 (OK)"
        );
        assert!(!server_error);
    }

    /// `TimeZoneTest.ResponseOKWithRetries`: three server errors, then success.
    #[test]
    fn response_ok_with_retries() {
        let queue = TaskQueue::default();
        let factory = Rc::new(FakeFactory::default());
        let request = timezone_test_request(&queue, &factory, 1);
        let result: Outcome = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&result);
        let start = queue.now_ticks();
        request.make_request(Box::new(move |data, server_error| {
            *sink.borrow_mut() = Some((data, server_error));
        }));

        serve(
            &queue,
            &factory,
            |attempt| {
                if attempt <= 3 {
                    // The C++ fake fails the load with status 500, so there is no
                    // body. That is a server error, and the request retries.
                    UrlLoadResult {
                        body: None,
                        response_code: None,
                        final_url: url_parse_s1::gurl(TEST_PROVIDER_URL),
                    }
                } else {
                    UrlLoadResult {
                        body: Some(SIMPLE_RESPONSE_BODY.as_bytes().to_vec()),
                        response_code: Some(200),
                        final_url: url_parse_s1::gurl(TEST_PROVIDER_URL),
                    }
                }
            },
            || result.borrow().is_some(),
        );

        let (data, server_error) = result.borrow_mut().take().expect("callback ran");
        assert_eq!(
            data.to_string_for_debug(),
            "dstOffset=0.000000, rawOffset=-28800.000000, timeZoneId='America/Los_Angeles', \
             timeZoneName='Pacific Standard Time', error_message='', status=0 (OK)"
        );
        assert!(!server_error);
        assert_eq!(factory.requests.borrow().len(), 4);
        // Retry intervals: 200 ms, 400 ms, 800 ms.
        assert_eq!((queue.now_ticks() - start).in_millis(), 1400);
    }

    /// `TimeZoneTest.InvalidResponse`: the body is not JSON, so the request
    /// retries until the timeout.
    #[test]
    fn invalid_response() {
        let queue = TaskQueue::default();
        let factory = Rc::new(FakeFactory::default());
        let request = timezone_test_request(&queue, &factory, 1);
        let result: Outcome = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&result);
        let start = queue.now_ticks();
        request.make_request(Box::new(move |data, server_error| {
            *sink.borrow_mut() = Some((data, server_error));
        }));

        serve(
            &queue,
            &factory,
            |_| UrlLoadResult {
                body: Some(b"invalid JSON string".to_vec()),
                response_code: Some(200),
                final_url: url_parse_s1::gurl(TEST_PROVIDER_URL),
            },
            || result.borrow().is_some(),
        );

        let (data, server_error) = result.borrow_mut().take().expect("callback ran");
        let text = data.to_string_for_debug();
        assert!(text.contains(
            "dstOffset=0.000000, rawOffset=0.000000, timeZoneId='', timeZoneName='', \
             error_message='TimeZone provider at 'https://localhost/' : JSONReader failed:"
        ));
        assert!(text.contains("status=6 (REQUEST_ERROR)"));
        assert!(!server_error);
        // Initial request at 0 ms, then retries at 200 ms, 600 ms and 1400 ms,
        // which is past the 1 s timeout.
        assert_eq!(factory.requests.borrow().len(), 4);
        assert_eq!((queue.now_ticks() - start).in_millis(), 1400);
    }
}
