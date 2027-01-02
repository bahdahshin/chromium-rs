// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webauthn/core/browser/cryptauth_cmtg_device_key_provider.{h,cc}`.
//!
//! `CryptauthCmtgDeviceKeyProvider` gets the device keys from the CryptAuth CMTG
//! wrapper key service. The C++ class gets an OAuth access token from
//! `signin::PrimaryAccountAccessTokenFetcher` and sends the request with
//! `network::SimpleURLLoader`. Neither is ported in a crate, so they are the
//! traits [`PrimaryAccountAccessTokenSource`] and [`CmtgHttpClient`]. Their
//! implementations call the real fetcher and loader, and run the callbacks on
//! the task queue of the caller.
//!
//! The logging (`FIDO_LOG`) and the network traffic annotation are not ported.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::command_line::CommandLine;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeTicks};
use chromium_base::value::{Dict, Value};
use net_base_s1::url_util::append_query_parameter;
use net_base_s2::net_error_list::{Error as NetError, OK as NET_OK};
use url_parse_s1::{gurl, Url, GURL};

use crate::cmtg_device_key_provider::{
    Callback, CmtgDeviceKeyProvider, Error, KeysResult, Operation, Request,
};

/// The production CryptAuth CMTG wrapper key service URL (`kCmtgServiceUrl`).
pub const CMTG_SERVICE_URL: &str = "https://cryptauthfidoenrollment.pa.googleapis.com";
/// The endpoint path that gets or creates the device's wrapper key
/// (`kCmtgGetOrCreatePath`).
pub const CMTG_GET_OR_CREATE_PATH: &str = "/v1/users/me/cmtgWrapperKeys:getOrCreate";
/// The endpoint path that fetches the wrapper keys of the trust group
/// (`kCmtgBatchGetPath`).
pub const CMTG_BATCH_GET_PATH: &str = "/v1/users/me/cmtgWrapperKeys:batchGet";

/// `CmtgDeviceKeysResult`: the values that are persisted to logs. Its numeric
/// values are never changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CmtgDeviceKeysResult {
    Success = 0,
    NetworkError = 1,
    ParseError = 2,
    AccessTokenError = 3,
}

impl CmtgDeviceKeysResult {
    /// `kMaxValue`: the largest value of the enum.
    pub const MAX_VALUE: CmtgDeviceKeysResult = CmtgDeviceKeysResult::AccessTokenError;
}

/// `kMaxResponseSize`: the largest response body that the loader accepts.
const MAX_RESPONSE_SIZE: usize = 64 * 1024;
/// `kWrapperKeySize`: the length of a wrapper key in bytes.
const WRAPPER_KEY_SIZE: usize = 32;
/// `kJsonContentType`.
const JSON_CONTENT_TYPE: &str = "application/json";
/// `kQueryParameterAlternateOutputKey`.
const QUERY_PARAMETER_ALTERNATE_OUTPUT_KEY: &str = "alt";
/// `kQueryParameterAlternateOutputJson`.
const QUERY_PARAMETER_ALTERNATE_OUTPUT_JSON: &str = "json";
/// `kCmtgUrlSwitch`: the command-line switch that overrides the service URL.
const CMTG_URL_SWITCH: &str = "webauthn-cmtg-url";
/// `kEmptyRequestBody`: the request messages are empty, so their JSON encoding
/// is hardcoded.
const EMPTY_REQUEST_BODY: &str = "{}";

/// `kCmtgWrapperKeyInfoField`: JSON field names of the response messages.
const CMTG_WRAPPER_KEY_INFO_FIELD: &str = "cmtgWrapperKeyInfo";
const CMTG_WRAPPER_KEYS_FIELD: &str = "cmtgWrapperKeys";
const KEY_MATERIAL_FIELD: &str = "keyMaterial";
const KEY_ALGORITHM_FIELD: &str = "keyAlgorithm";
const AES256_GCM_ALGORITHM: &str = "AES256_GCM";

const REQUEST_DURATION_HISTOGRAM: &str = "WebAuthentication.CmtgDeviceKeys.RequestDuration";
const RESULT_HISTOGRAM: &str = "WebAuthentication.CmtgDeviceKeys.Result";

/// Why the access token of the primary account could not be fetched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccessTokenFetchError;

/// Gets the OAuth access token of the primary account, for the CMTG consumer
/// with consent level `kSignin`, in immediate mode.
pub trait PrimaryAccountAccessTokenSource {
    /// Starts the fetch. `on_done` runs later, never inside this call. Dropping
    /// the returned request cancels the fetch, and `on_done` does not run.
    fn fetch(
        &self,
        on_done: Box<dyn FnOnce(Result<String, AccessTokenFetchError>)>,
    ) -> Box<dyn Request>;
}

/// A POST request that the provider sends.
#[derive(Clone, Debug, PartialEq)]
pub struct CmtgHttpRequest {
    /// The URL, with the `alt=json` query parameter.
    pub url: GURL,
    /// The HTTP method. It is always `POST`.
    pub method: &'static str,
    /// The value of the `Authorization` header: `Bearer <token>`.
    pub authorization: String,
    /// The value of the `Content-Type` header of the body.
    pub content_type: &'static str,
    /// The body, which is the bytes of the JSON request.
    pub body: Vec<u8>,
    /// The largest response body that is accepted. A larger body is an error.
    pub max_response_size: usize,
    /// `credentials_mode` is `kOmit`: the request carries no cookies and no
    /// HTTP credentials. It is always `true`.
    pub omit_credentials: bool,
}

/// The outcome of a request, as `SimpleURLLoader` reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CmtgHttpResponse {
    /// `net::OK`, or the network error. A non-2xx HTTP status is an error here.
    pub net_error: NetError,
    /// The response body, if any. It is not text, so it is kept as bytes.
    pub body: Option<Vec<u8>>,
}

/// Sends the requests of the provider, as `SimpleURLLoader` does.
pub trait CmtgHttpClient {
    /// Starts the request. `on_done` runs later, never inside this call.
    /// Dropping the returned request cancels it, and `on_done` does not run.
    fn post(
        &self,
        request: CmtgHttpRequest,
        on_done: Box<dyn FnOnce(CmtgHttpResponse)>,
    ) -> Box<dyn Request>;
}

/// The collaborators that every request of one provider shares.
struct Deps {
    token_source: Rc<dyn PrimaryAccountAccessTokenSource>,
    http: Rc<dyn CmtgHttpClient>,
    histograms: Histograms,
    clock: Rc<dyn Clock>,
}

/// Default implementation of [`CmtgDeviceKeyProvider`] that vends device keys
/// from the CryptAuth CMTG wrapper key service.
///
/// The base URL is the `webauthn-cmtg-url` switch if it is a valid URL, and
/// [`CMTG_SERVICE_URL`] otherwise. The switch is read once, when the provider
/// is created.
pub struct CryptauthCmtgDeviceKeyProvider {
    base_url: GURL,
    deps: Rc<Deps>,
}

impl CryptauthCmtgDeviceKeyProvider {
    /// Creates the provider. `histograms` receives the UMA samples and `clock`
    /// measures the request duration.
    pub fn new(
        command_line: &CommandLine,
        token_source: Rc<dyn PrimaryAccountAccessTokenSource>,
        http: Rc<dyn CmtgHttpClient>,
        histograms: Histograms,
        clock: Rc<dyn Clock>,
    ) -> Self {
        Self {
            base_url: get_base_url(command_line),
            deps: Rc::new(Deps {
                token_source,
                http,
                histograms,
                clock,
            }),
        }
    }
}

/// `GetBaseUrl`: the switch URL when it is valid, the production URL otherwise.
fn get_base_url(command_line: &CommandLine) -> GURL {
    let switch_url = command_line.switch_value(CMTG_URL_SWITCH);
    if !switch_url.is_empty() {
        let url = gurl(switch_url);
        if url.is_valid() {
            return url;
        }
    }
    gurl(CMTG_SERVICE_URL)
}

/// `GetEndpointPath`.
fn get_endpoint_path(operation: Operation) -> &'static str {
    match operation {
        Operation::MakeCredential => CMTG_GET_OR_CREATE_PATH,
        Operation::GetAssertion => CMTG_BATCH_GET_PATH,
    }
}

/// `GetEndpointUrl`: the path resolved against the base URL, with `alt=json`.
fn get_endpoint_url(base_url: &GURL, operation: Operation) -> GURL {
    let deps = Url::default();
    let resolved = base_url.resolve(&deps, get_endpoint_path(operation).as_bytes());
    append_query_parameter(
        &deps,
        &resolved,
        QUERY_PARAMETER_ALTERNATE_OUTPUT_KEY,
        QUERY_PARAMETER_ALTERNATE_OUTPUT_JSON,
    )
}

/// Decodes the standard base64 alphabet. The length must be a multiple of four,
/// and `=` may only pad the end. The spare bits of the last digit are not
/// checked, so that key material that has them is accepted.
fn decode_base64(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(4) {
        return None;
    }
    let body = text
        .strip_suffix("==")
        .or_else(|| text.strip_suffix('='))
        .unwrap_or(text);
    let mut out = Vec::new();
    let mut word: u32 = 0;
    let mut bits = 0u32;
    for byte in body.bytes() {
        let digit = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        word = (word << 6) | u32::from(digit);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from((word >> bits) & 0xff).ok()?);
        }
    }
    Some(out)
}

/// Parses the JSON encoding of a `CmtgWrapperKeyInfo` message and returns the
/// raw key material. `None` if the key is malformed or uses an unsupported
/// algorithm.
fn parse_wrapper_key_info(key_info: &Dict) -> Option<Vec<u8>> {
    let algorithm = key_info.get(KEY_ALGORITHM_FIELD).and_then(Value::as_str);
    if algorithm != Some(AES256_GCM_ALGORITHM) {
        return None;
    }
    let key_material = key_info.get(KEY_MATERIAL_FIELD).and_then(Value::as_str)?;
    let key = decode_base64(key_material)?;
    if key.len() != WRAPPER_KEY_SIZE {
        return None;
    }
    Some(key)
}

/// Parses the JSON encoding of a `GetOrCreateCmtgWrapperKeyResponse` message.
fn parse_get_or_create_response(response: &Dict) -> KeysResult {
    let key_info = response
        .get(CMTG_WRAPPER_KEY_INFO_FIELD)
        .and_then(Value::as_dict)
        .ok_or(Error::ParseError)?;
    let key = parse_wrapper_key_info(key_info).ok_or(Error::ParseError)?;
    Ok(vec![key])
}

/// Parses the JSON encoding of a `GetCmtgWrapperKeysResponse` message. Invalid
/// keys are skipped, so that one bad key does not prevent using the others. A
/// missing key list is an empty one.
fn parse_get_keys_response(response: &Dict) -> KeysResult {
    let mut keys = Vec::new();
    let Some(key_list) = response
        .get(CMTG_WRAPPER_KEYS_FIELD)
        .and_then(Value::as_list)
    else {
        return Ok(keys);
    };
    for entry in key_list {
        let Some(key_info) = entry.as_dict() else {
            continue;
        };
        if let Some(key) = parse_wrapper_key_info(key_info) {
            keys.push(key);
        }
    }
    Ok(keys)
}

/// `ToMetricResult`.
fn to_metric_result(result: &KeysResult) -> CmtgDeviceKeysResult {
    match result {
        Ok(_) => CmtgDeviceKeysResult::Success,
        Err(Error::NetworkError) => CmtgDeviceKeysResult::NetworkError,
        Err(Error::ParseError) => CmtgDeviceKeysResult::ParseError,
        Err(Error::AccessTokenError) => CmtgDeviceKeysResult::AccessTokenError,
    }
}

/// Parses the body as a JSON dictionary. Text that is not UTF-8, and any other
/// JSON value, are `None`.
fn parse_json_dict(body: &[u8]) -> Option<Dict> {
    let text = std::str::from_utf8(body).ok()?;
    match Value::from_json(text)? {
        Value::Dict(dict) => Some(dict),
        _ => None,
    }
}

/// `RequestImpl`: the state of one request. The operations that are in
/// progress are held as handles, and dropping a handle cancels its operation.
struct RequestState {
    deps: Rc<Deps>,
    operation: Operation,
    base_url: GURL,
    start_time: TimeTicks,
    callback: Option<Callback>,
    token_request: Option<Box<dyn Request>>,
    http_request: Option<Box<dyn Request>>,
}

/// The request that [`CryptauthCmtgDeviceKeyProvider::get_device_keys`]
/// returns. Dropping it cancels the request.
struct CryptauthRequest {
    _state: Rc<RefCell<RequestState>>,
}

impl Request for CryptauthRequest {}

impl CmtgDeviceKeyProvider for CryptauthCmtgDeviceKeyProvider {
    fn get_device_keys(&self, operation: Operation, callback: Callback) -> Box<dyn Request> {
        let state = Rc::new(RefCell::new(RequestState {
            deps: Rc::clone(&self.deps),
            operation,
            base_url: self.base_url.clone(),
            start_time: self.deps.clock.now_ticks(),
            callback: Some(callback),
            token_request: None,
            http_request: None,
        }));
        start(&state);
        Box::new(CryptauthRequest { _state: state })
    }
}

/// `RequestImpl::Start`.
fn start(state: &Rc<RefCell<RequestState>>) {
    let deps = Rc::clone(&state.borrow().deps);
    let weak = Rc::downgrade(state);
    let token_request = deps.token_source.fetch(Box::new(move |result| {
        if let Some(state) = weak.upgrade() {
            on_access_token_fetched(&state, result);
        }
    }));
    state.borrow_mut().token_request = Some(token_request);
}

/// `RequestImpl::OnAccessTokenFetched`.
fn on_access_token_fetched(
    state: &Rc<RefCell<RequestState>>,
    result: Result<String, AccessTokenFetchError>,
) {
    let finished_fetch = state.borrow_mut().token_request.take();
    drop(finished_fetch);
    let token = match result {
        Ok(token) => token,
        Err(AccessTokenFetchError) => {
            finish(state, Err(Error::AccessTokenError));
            return;
        }
    };

    let (deps, request) = {
        let state = state.borrow();
        let request = CmtgHttpRequest {
            url: get_endpoint_url(&state.base_url, state.operation),
            method: "POST",
            authorization: format!("Bearer {token}"),
            content_type: JSON_CONTENT_TYPE,
            body: EMPTY_REQUEST_BODY.as_bytes().to_vec(),
            max_response_size: MAX_RESPONSE_SIZE,
            omit_credentials: true,
        };
        (Rc::clone(&state.deps), request)
    };
    let weak = Rc::downgrade(state);
    let http_request = deps.http.post(
        request,
        Box::new(move |response| {
            if let Some(state) = weak.upgrade() {
                on_response_received(&state, response);
            }
        }),
    );
    state.borrow_mut().http_request = Some(http_request);
}

/// `RequestImpl::OnResponseReceived`.
fn on_response_received(state: &Rc<RefCell<RequestState>>, response: CmtgHttpResponse) {
    let finished_request = state.borrow_mut().http_request.take();
    drop(finished_request);
    if response.net_error != NET_OK {
        finish(state, Err(Error::NetworkError));
        return;
    }
    let Some(dict) = response.body.as_deref().and_then(parse_json_dict) else {
        finish(state, Err(Error::ParseError));
        return;
    };
    let operation = state.borrow().operation;
    let result = match operation {
        Operation::MakeCredential => parse_get_or_create_response(&dict),
        Operation::GetAssertion => parse_get_keys_response(&dict),
    };
    finish(state, result);
}

/// `RequestImpl::Finish`: records the UMA samples, then runs the callback once.
fn finish(state: &Rc<RefCell<RequestState>>, result: KeysResult) {
    let (callback, deps, start_time, pending_http) = {
        let mut state = state.borrow_mut();
        (
            state.callback.take(),
            Rc::clone(&state.deps),
            state.start_time,
            state.http_request.take(),
        )
    };
    drop(pending_http);
    let elapsed = deps.clock.now_ticks() - start_time;
    deps.histograms
        .record(REQUEST_DURATION_HISTOGRAM, elapsed.in_millis());
    deps.histograms
        .record(RESULT_HISTOGRAM, to_metric_result(&result) as i64);
    if let Some(callback) = callback {
        callback(result);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::{Rc, Weak};

    use chromium_base::command_line::CommandLine;
    use chromium_base::metrics::Histograms;
    use chromium_base::time::TestClock;
    use net_base_s2::net_error_list::{ERR_FAILED, ERR_HTTP_RESPONSE_CODE_FAILURE, OK};
    use url_parse_s1::gurl;

    use super::*;

    /// Entries that wait for a response. Dropping the handle of an entry removes
    /// it from the list, which cancels it.
    struct PendingList<T> {
        next_id: u64,
        entries: Vec<(u64, T)>,
    }

    struct PendingHandle<T> {
        id: u64,
        list: Weak<RefCell<PendingList<T>>>,
    }

    impl<T> Request for PendingHandle<T> {}

    impl<T> Drop for PendingHandle<T> {
        fn drop(&mut self) {
            let Some(list) = self.list.upgrade() else {
                return;
            };
            let removed = {
                let mut list = list.borrow_mut();
                let position = list.entries.iter().position(|(id, _)| *id == self.id);
                position.map(|position| list.entries.remove(position))
            };
            drop(removed);
        }
    }

    impl<T: 'static> PendingList<T> {
        fn new() -> Rc<RefCell<Self>> {
            Rc::new(RefCell::new(Self {
                next_id: 0,
                entries: Vec::new(),
            }))
        }

        fn push(list: &Rc<RefCell<Self>>, value: T) -> Box<dyn Request> {
            let id = {
                let mut this = list.borrow_mut();
                this.next_id += 1;
                let id = this.next_id;
                this.entries.push((id, value));
                id
            };
            Box::new(PendingHandle {
                id,
                list: Rc::downgrade(list),
            })
        }

        fn len(list: &Rc<RefCell<Self>>) -> usize {
            list.borrow().entries.len()
        }

        /// Removes the first entry for which `matches` holds, and returns it.
        fn take_first(list: &Rc<RefCell<Self>>, matches: impl Fn(&T) -> bool) -> Option<T> {
            let mut this = list.borrow_mut();
            let position = this.entries.iter().position(|(_, value)| matches(value))?;
            Some(this.entries.remove(position).1)
        }
    }

    type TokenCallback = Box<dyn FnOnce(Result<String, AccessTokenFetchError>)>;
    type HttpCallback = Box<dyn FnOnce(CmtgHttpResponse)>;

    /// Stands in for the access token fetcher of the primary account.
    struct FakeTokenSource {
        pending: Rc<RefCell<PendingList<TokenCallback>>>,
    }

    impl PrimaryAccountAccessTokenSource for FakeTokenSource {
        fn fetch(&self, on_done: TokenCallback) -> Box<dyn Request> {
            PendingList::push(&self.pending, on_done)
        }
    }

    /// Stands in for the URL loader. Responses come from the test, as with
    /// `TestURLLoaderFactory`.
    struct FakeHttp {
        pending: Rc<RefCell<PendingList<(CmtgHttpRequest, HttpCallback)>>>,
    }

    impl CmtgHttpClient for FakeHttp {
        fn post(&self, request: CmtgHttpRequest, on_done: HttpCallback) -> Box<dyn Request> {
            PendingList::push(&self.pending, (request, on_done))
        }
    }

    const GET_OR_CREATE_URL: &str = "https://cryptauthfidoenrollment.pa.googleapis.com/v1/users/me/cmtgWrapperKeys:getOrCreate?alt=json";
    const BATCH_GET_URL: &str = "https://cryptauthfidoenrollment.pa.googleapis.com/v1/users/me/cmtgWrapperKeys:batchGet?alt=json";

    const KEY_MATERIAL: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
    const OTHER_KEY_MATERIAL: &str = "BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB=";

    const GET_OR_CREATE_RESPONSE: &str = r#"{
  "cmtgWrapperKeyInfo": {
    "keyMaterial": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
    "keyAlgorithm": "AES256_GCM",
    "createTime": "2026-10-02T16:03:33.021202Z"
  }
}"#;

    type KeysSlot = Rc<RefCell<Option<KeysResult>>>;

    /// The callback of a request, which stores its result.
    fn keys_callback(slot: &KeysSlot) -> Callback {
        let slot = Rc::clone(slot);
        Box::new(move |result| {
            *slot.borrow_mut() = Some(result);
        })
    }

    fn key_bytes(material: &str) -> Vec<u8> {
        decode_base64(material).unwrap_or_default()
    }

    struct Fixture {
        token_source: Rc<RefCell<PendingList<TokenCallback>>>,
        http: Rc<RefCell<PendingList<(CmtgHttpRequest, HttpCallback)>>>,
        histograms: Histograms,
        provider: CryptauthCmtgDeviceKeyProvider,
    }

    impl Fixture {
        fn new() -> Self {
            Self::with_command_line(CommandLine::from_argv(["chrome"]))
        }

        fn with_command_line(command_line: CommandLine) -> Self {
            let token_source = PendingList::new();
            let http = PendingList::new();
            let histograms = Histograms::default();
            let provider = CryptauthCmtgDeviceKeyProvider::new(
                &command_line,
                Rc::new(FakeTokenSource {
                    pending: Rc::clone(&token_source),
                }),
                Rc::new(FakeHttp {
                    pending: Rc::clone(&http),
                }),
                histograms.clone(),
                Rc::new(TestClock::default()),
            );
            Self {
                token_source,
                http,
                histograms,
                provider,
            }
        }

        /// Answers the OAuth token request with `test_access_token`.
        fn respond_with_token(&self, result: Result<String, AccessTokenFetchError>) {
            if let Some(on_done) = PendingList::take_first(&self.token_source, |_| true) {
                on_done(result);
            }
        }

        /// Answers the pending request for `url`. A status outside 2xx fails
        /// with `ERR_HTTP_RESPONSE_CODE_FAILURE`, as `SimpleURLLoader` does.
        fn respond_to_http(&self, url: &str, body: &str, status: u16) {
            let matches = |(request, _): &(CmtgHttpRequest, HttpCallback)| request.url == gurl(url);
            if let Some((_, on_done)) = PendingList::take_first(&self.http, matches) {
                let net_error = if (200..300).contains(&status) {
                    OK
                } else {
                    ERR_HTTP_RESPONSE_CODE_FAILURE
                };
                on_done(CmtgHttpResponse {
                    net_error,
                    body: Some(body.as_bytes().to_vec()),
                });
            }
        }

        /// Starts a request and answers the token request. Returns the pending
        /// HTTP request.
        fn start_request(&self, operation: Operation, slot: &KeysSlot) -> Box<dyn Request> {
            let request = self
                .provider
                .get_device_keys(operation, keys_callback(slot));
            self.respond_with_token(Ok("test_access_token".to_string()));
            assert_eq!(PendingList::len(&self.http), 1);
            request
        }

        fn pending_request(&self) -> CmtgHttpRequest {
            self.http
                .borrow()
                .entries
                .first()
                .map(|(_, (request, _))| request.clone())
                .unwrap_or_else(|| panic!("no pending request"))
        }

        fn make_credential_with_response(&self, response: &str) -> KeysResult {
            let slot = KeysSlot::default();
            let _request = self.start_request(Operation::MakeCredential, &slot);
            self.respond_to_http(GET_OR_CREATE_URL, response, 200);
            take_result(&slot)
        }

        fn get_assertion_with_response(&self, response: &str) -> KeysResult {
            let slot = KeysSlot::default();
            let _request = self.start_request(Operation::GetAssertion, &slot);
            self.respond_to_http(BATCH_GET_URL, response, 200);
            take_result(&slot)
        }
    }

    fn take_result(slot: &KeysSlot) -> KeysResult {
        slot.borrow_mut()
            .take()
            .unwrap_or_else(|| panic!("the callback did not run"))
    }

    #[test]
    fn make_credential_success() {
        let fixture = Fixture::new();
        let slot = KeysSlot::default();

        let request = fixture.start_request(Operation::MakeCredential, &slot);
        let resource_request = fixture.pending_request();
        assert_eq!(resource_request.url, gurl(GET_OR_CREATE_URL));
        assert_eq!(resource_request.method, "POST");
        assert_eq!(resource_request.authorization, "Bearer test_access_token");
        assert_eq!(resource_request.content_type, "application/json");
        assert_eq!(resource_request.body, b"{}".to_vec());
        assert_eq!(resource_request.max_response_size, 64 * 1024);
        assert!(resource_request.omit_credentials);

        fixture.respond_to_http(GET_OR_CREATE_URL, GET_OR_CREATE_RESPONSE, 200);
        let keys = take_result(&slot);
        assert_eq!(keys, Ok(vec![key_bytes(KEY_MATERIAL)]));
        assert_eq!(
            fixture.histograms.samples(RESULT_HISTOGRAM),
            vec![CmtgDeviceKeysResult::Success as i64]
        );
        assert_eq!(fixture.histograms.total(REQUEST_DURATION_HISTOGRAM), 1);
        drop(request);
    }

    #[test]
    fn make_credential_invalid_responses() {
        let invalid_responses = [
            // Not JSON.
            "not json",
            // Not a dictionary.
            "[]",
            // Missing key info.
            "{}",
            // Key info is not a dictionary.
            r#"{"cmtgWrapperKeyInfo": "foo"}"#,
            // Missing key material.
            r#"{"cmtgWrapperKeyInfo": {"keyAlgorithm": "AES256_GCM"}}"#,
            // Invalid base64.
            r#"{"cmtgWrapperKeyInfo": {"keyMaterial": "!!!",
                                       "keyAlgorithm": "AES256_GCM"}}"#,
            // Key is too short.
            r#"{"cmtgWrapperKeyInfo": {"keyMaterial": "AAAA",
                                       "keyAlgorithm": "AES256_GCM"}}"#,
            // Missing algorithm.
            r#"{"cmtgWrapperKeyInfo": {
                "keyMaterial": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="}}"#,
            // Unsupported algorithm.
            r#"{"cmtgWrapperKeyInfo": {
                "keyMaterial": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
                "keyAlgorithm": "KEY_ALGORITHM_UNSPECIFIED"}}"#,
        ];
        for response in invalid_responses {
            // A new fixture for each response, so that the samples are its own.
            let fixture = Fixture::new();
            let result = fixture.make_credential_with_response(response);
            assert_eq!(result, Err(Error::ParseError), "{response}");
            assert_eq!(
                fixture.histograms.samples(RESULT_HISTOGRAM),
                vec![CmtgDeviceKeysResult::ParseError as i64],
                "{response}"
            );
        }
    }

    #[test]
    fn get_assertion_success() {
        let fixture = Fixture::new();
        let slot = KeysSlot::default();

        let request = fixture.start_request(Operation::GetAssertion, &slot);
        let resource_request = fixture.pending_request();
        assert_eq!(resource_request.url, gurl(BATCH_GET_URL));
        assert_eq!(resource_request.method, "POST");
        assert_eq!(resource_request.authorization, "Bearer test_access_token");
        assert_eq!(resource_request.content_type, "application/json");
        assert_eq!(resource_request.body, b"{}".to_vec());
        assert!(resource_request.omit_credentials);

        fixture.respond_to_http(
            BATCH_GET_URL,
            r#"{
    "cmtgWrapperKeys": [
      {
        "keyMaterial": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
        "keyAlgorithm": "AES256_GCM",
        "createTime": "2026-10-02T16:03:33.021202Z"
      },
      {
        "keyMaterial": "BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB=",
        "keyAlgorithm": "AES256_GCM",
        "createTime": "2026-10-02T16:03:33.021202Z"
      }
    ]
  }"#,
            200,
        );
        let keys = take_result(&slot);
        assert_eq!(
            keys,
            Ok(vec![key_bytes(KEY_MATERIAL), key_bytes(OTHER_KEY_MATERIAL)])
        );
        assert_eq!(
            fixture.histograms.samples(RESULT_HISTOGRAM),
            vec![CmtgDeviceKeysResult::Success as i64]
        );
        drop(request);
    }

    #[test]
    fn get_assertion_skips_invalid_keys() {
        let fixture = Fixture::new();
        let result = fixture.get_assertion_with_response(
            r#"{
    "cmtgWrapperKeys": [
      "not a dict",
      {"keyMaterial": "AAAA", "keyAlgorithm": "AES256_GCM"},
      {"keyMaterial": "!!!", "keyAlgorithm": "AES256_GCM"},
      {"keyAlgorithm": "AES256_GCM"},
      {"keyMaterial": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="},
      {
        "keyMaterial": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
        "keyAlgorithm": "KEY_ALGORITHM_UNSPECIFIED"
      },
      {
        "keyMaterial": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
        "keyAlgorithm": "AES256_GCM"
      }
    ]
  }"#,
        );
        assert_eq!(result, Ok(vec![key_bytes(KEY_MATERIAL)]));
    }

    #[test]
    fn get_assertion_no_keys() {
        for response in ["{}", r#"{"cmtgWrapperKeys": []}"#] {
            let fixture = Fixture::new();
            let result = fixture.get_assertion_with_response(response);
            assert_eq!(result, Ok(Vec::new()), "{response}");
        }
    }

    #[test]
    fn get_assertion_invalid_responses() {
        for response in ["not json", "[]"] {
            let fixture = Fixture::new();
            let result = fixture.get_assertion_with_response(response);
            assert_eq!(result, Err(Error::ParseError), "{response}");
        }
    }

    #[test]
    fn access_token_failure() {
        let fixture = Fixture::new();
        let slot = KeysSlot::default();

        let request = fixture
            .provider
            .get_device_keys(Operation::MakeCredential, keys_callback(&slot));
        fixture.respond_with_token(Err(AccessTokenFetchError));

        assert_eq!(take_result(&slot), Err(Error::AccessTokenError));
        assert_eq!(PendingList::len(&fixture.http), 0);
        assert_eq!(
            fixture.histograms.samples(RESULT_HISTOGRAM),
            vec![CmtgDeviceKeysResult::AccessTokenError as i64]
        );
        drop(request);
    }

    #[test]
    fn http_error() {
        let fixture = Fixture::new();
        let slot = KeysSlot::default();

        let request = fixture.start_request(Operation::MakeCredential, &slot);
        fixture.respond_to_http(GET_OR_CREATE_URL, GET_OR_CREATE_RESPONSE, 500);

        assert_eq!(take_result(&slot), Err(Error::NetworkError));
        assert_eq!(
            fixture.histograms.samples(RESULT_HISTOGRAM),
            vec![CmtgDeviceKeysResult::NetworkError as i64]
        );
        drop(request);
    }

    #[test]
    fn network_failure_before_response() {
        let fixture = Fixture::new();
        let slot = KeysSlot::default();

        let request = fixture.start_request(Operation::GetAssertion, &slot);
        let on_done = PendingList::take_first(&fixture.http, |_| true);
        if let Some((_, on_done)) = on_done {
            on_done(CmtgHttpResponse {
                net_error: ERR_FAILED,
                body: None,
            });
        }

        assert_eq!(take_result(&slot), Err(Error::NetworkError));
        drop(request);
    }

    #[test]
    fn cancels_when_request_destroyed() {
        let fixture = Fixture::new();
        let called = Rc::new(Cell::new(false));
        let flag = Rc::clone(&called);
        let request = fixture.provider.get_device_keys(
            Operation::MakeCredential,
            Box::new(move |_| {
                flag.set(true);
            }),
        );
        // Destroy the request before the token arrives.
        drop(request);

        assert_eq!(PendingList::len(&fixture.token_source), 0);
        fixture.respond_with_token(Ok("test_access_token".to_string()));
        assert!(!called.get());
        assert_eq!(PendingList::len(&fixture.http), 0);
        assert_eq!(
            fixture.histograms.samples(RESULT_HISTOGRAM),
            Vec::<i64>::new()
        );
        assert_eq!(fixture.histograms.total(REQUEST_DURATION_HISTOGRAM), 0);
    }

    #[test]
    fn cancels_the_http_request_when_destroyed() {
        let fixture = Fixture::new();
        let called = Rc::new(Cell::new(false));
        let flag = Rc::clone(&called);
        let request = fixture.provider.get_device_keys(
            Operation::MakeCredential,
            Box::new(move |_| {
                flag.set(true);
            }),
        );
        fixture.respond_with_token(Ok("test_access_token".to_string()));
        assert_eq!(PendingList::len(&fixture.http), 1);
        drop(request);

        assert_eq!(PendingList::len(&fixture.http), 0);
        assert!(!called.get());
        assert_eq!(fixture.histograms.total(REQUEST_DURATION_HISTOGRAM), 0);
    }

    #[test]
    fn base_url_uses_a_valid_switch() {
        let fixture = Fixture::with_command_line(CommandLine::from_argv([
            "chrome",
            "--webauthn-cmtg-url=https://example.test:8443/base/",
        ]));
        let slot = KeysSlot::default();
        let request = fixture.start_request(Operation::GetAssertion, &slot);
        assert_eq!(
            fixture.pending_request().url,
            gurl("https://example.test:8443/v1/users/me/cmtgWrapperKeys:batchGet?alt=json")
        );
        drop(request);
    }

    #[test]
    fn base_url_ignores_an_invalid_switch() {
        let fixture = Fixture::with_command_line(CommandLine::from_argv([
            "chrome",
            "--webauthn-cmtg-url=not a url",
        ]));
        let slot = KeysSlot::default();
        let request = fixture.start_request(Operation::MakeCredential, &slot);
        assert_eq!(fixture.pending_request().url, gurl(GET_OR_CREATE_URL));
        drop(request);
    }
}
