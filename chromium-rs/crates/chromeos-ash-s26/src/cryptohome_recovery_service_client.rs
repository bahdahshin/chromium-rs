// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/login/auth/recovery/cryptohome_recovery_service_client.{h,cc}`.
//!
//! The client fetches the epoch and sends the recovery request to the recovery
//! service through a `SimpleURLLoader`. A failed request is retried with an
//! exponential backoff, up to [`MAX_RETRIES`] times, when the failure can be
//! retried.
//!
//! The C++ takes the task runner and the command line from the current
//! process. Here the client takes them as arguments of [`CryptohomeRecoveryServiceClient::new`].
//! The callbacks are run on the queue that the client was made with.
//!
//! The C++ `WeakPtr` of each callback is a `Weak` pointer to the client state.
//! When the client is dropped, its loader is dropped with it, and a retry that
//! is still waiting does nothing, so the callback of that request is dropped
//! without being run.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromeos_ash_s2::recovery_types::{
    CryptohomeRecoveryEpochResponse, CryptohomeRecoveryResponse,
    CryptohomeRecoveryServerStatusCode, GaiaAccessToken,
};
use chromeos_ash_s7::service_constants::{
    get_recovery_service_epoch_url, get_recovery_service_mediate_url,
};
use chromium_base::command_line::CommandLine;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Time, TimeDelta};
use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use net_base_s2::load_flags::LOAD_DISABLE_CACHE;
use net_base_s2::net_error_list::OK as NET_OK;
use net_base_s3::backoff_entry::{BackoffEntry, Policy};
use net_http_s1::http_request_headers::{AUTHORIZATION, CONTENT_TYPE};
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, StringLiteralToHash,
};
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::SimpleURLLoader;

/// `kAuthorizationHeaderFormat`.
const AUTHORIZATION_HEADER_PREFIX: &str = "Bearer ";
/// `kProtobufContentType`.
const PROTOBUF_CONTENT_TYPE: &[u8] = b"application/x-protobuf";
/// `kWaitTimeout`: 10 seconds.
const WAIT_TIMEOUT_SECS: i64 = 10;
/// `kMaxRetries`.
pub const MAX_RETRIES: i32 = 5;

/// `kRetryBackoffPolicy`.
static RETRY_BACKOFF_POLICY: Policy = Policy {
    num_errors_to_ignore: 0,
    initial_delay_ms: 1000,
    multiply_factor: 2.0,
    jitter_factor: 0.2,
    maximum_backoff_ms: 10 * 1000,
    entry_lifetime_ms: -1,
    always_use_initial_delay: false,
};

/// `OnEpochResponseCallback`.
pub type OnEpochResponseCallback =
    Box<dyn FnOnce(Option<CryptohomeRecoveryEpochResponse>, CryptohomeRecoveryServerStatusCode)>;

/// `OnRecoveryResponseCallback`.
pub type OnRecoveryResponseCallback =
    Box<dyn FnOnce(Option<CryptohomeRecoveryResponse>, CryptohomeRecoveryServerStatusCode)>;

/// The response-header parsing that the C++ does with the browser's helpers
/// for dates and content types. This module only reads the status line, so
/// those helpers have nothing to do.
struct HeaderParseDeps;

impl ResponseHeadersDeps for HeaderParseDeps {
    fn time_from_utc_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }

    fn time_from_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }

    fn parse_content_type(
        &self,
        _value: &[u8],
        _mime_type: &mut Vec<u8>,
        _charset: &mut Vec<u8>,
        _had_charset: &mut bool,
    ) {
    }

    fn cache_control_immutable_enabled(&self) -> bool {
        false
    }

    fn record_enumeration(
        &self,
        _histogram: &str,
        _sample: HttpStatusCode,
        _boundary: HttpStatusCode,
    ) {
    }
}

/// `GetResourceRequest`: the request with the access token and the protobuf
/// content type.
fn get_resource_request(access_token: &GaiaAccessToken) -> Box<ResourceRequest> {
    let mut resource_request = Box::new(ResourceRequest::default());
    resource_request.load_flags = LOAD_DISABLE_CACHE;
    resource_request.credentials_mode = CredentialsMode::kOmit;
    let authorization = format!("{AUTHORIZATION_HEADER_PREFIX}{}", access_token.value());
    resource_request
        .headers
        .set_header(AUTHORIZATION, authorization.as_bytes());
    resource_request
        .headers
        .set_header(CONTENT_TYPE, PROTOBUF_CONTENT_TYPE);
    resource_request
}

/// The traffic annotation of the epoch request.
fn epoch_annotation() -> MutableNetworkTrafficAnnotationTag {
    let tag = define_network_traffic_annotation(
        StringLiteralToHash::new("cryptohome_recovery_fetch_epoch"),
        r#"
        semantics {
          sender: "Auth session authenticator"
          description:
            "Retrieves the epoch beacon which is randomly generated by the "
            "Hardware Security Modules (HSMs). The beacon will be used in "
            "constructing and encrypting the recovery request, and ensures "
            "the request to be valid only for a short period of time."
          trigger:
            "Triggered when the user lost access to the Crytpohome due to "
            "password changes and needs to re-gain access to the Cryptohome."
          data:
            "The OAuth 2.0 access token of the account."
          destination: GOOGLE_OWNED_SERVICE
        }
        policy {
          cookies_allowed: NO
          setting:
            "Users could opt-out from Cryptohome recovery feature via 'Local "
            "data recovery' under 'Lock screen and sign-in' Settings,  which "
            "prevents generating this request."
          policy_exception_justification:
            "The feature is still under development and the relevent policy "
            "is not available yet."
        }
    "#,
    );
    MutableNetworkTrafficAnnotationTag {
        unique_id_hash_code: tag.unique_id_hash_code as u32,
    }
}

/// The traffic annotation of the recovery request.
fn recovery_annotation() -> MutableNetworkTrafficAnnotationTag {
    let tag = define_network_traffic_annotation(
        StringLiteralToHash::new("cryptohome_recovery_fetch_recovery_response"),
        r#"
        semantics {
          sender: "Auth session authenticator"
          description:
            "Retrieves the Cryptohome (per-user encrypted home directories) "
            "decryption secret from Hardware Security Modules (HSMs). The "
            "secret is used to recover user's access to the Cryptohome. All "
            "recovery attempts will be recorded in a Public Ledger (tamper "
            "resistent logging infrastructure)."
          trigger:
            "Triggered when the user lost access to the Crytpohome due to "
            "password changes and needs to re-gain access to the Cryptohome."
          data:
            "The data is encrypted using AEAD (Authenticated Encryption with "
            "Associated Data), and contains an AD (Authenticated Data) that "
            "is protected from modifications but visible in transit, and a "
            "CT (Ciphertext) that is private and only accessible by the HSMs."
            "The AD contains the user's Gaia ID, device ID (unique ID tied "
            "to the user's Cryptohome), board name and reauth proof token. "
            "The underlying plainext of the CT is the HSM's share of the "
            "secret, which the HSMs will use to perform the mediation "
            "operation and reconstitue the Cryptohome decryption secret. "
            "The request also requires OAuth 2.0 access token."
          destination: GOOGLE_OWNED_SERVICE
        }
        policy {
          cookies_allowed: NO
          setting:
            "Users could opt-out from Cryptohome recovery feature via 'Local "
            "data recovery' under 'Lock screen and sign-in' Settings,  which "
            "prevents generating this request."
          policy_exception_justification:
            "The feature is still under development and the relevent policy "
            "is not available yet."
        }
    "#,
    );
    MutableNetworkTrafficAnnotationTag {
        unique_id_hash_code: tag.unique_id_hash_code as u32,
    }
}

/// `GetStatusCode`: the status of a finished request.
fn get_status_code(net_error: i32, response_code: i32) -> CryptohomeRecoveryServerStatusCode {
    if net_error != NET_OK || response_code == -1 {
        return CryptohomeRecoveryServerStatusCode::NetworkError;
    }
    if response_code == HttpStatusCode::HTTP_OK.0 {
        CryptohomeRecoveryServerStatusCode::Success
    } else if response_code == HttpStatusCode::HTTP_UNAUTHORIZED.0 {
        CryptohomeRecoveryServerStatusCode::AuthError
    } else if (500..600).contains(&response_code) {
        CryptohomeRecoveryServerStatusCode::ServerError
    } else {
        CryptohomeRecoveryServerStatusCode::FatalError
    }
}

/// `shouldRetry`.
fn should_retry(status_code: CryptohomeRecoveryServerStatusCode) -> bool {
    status_code == CryptohomeRecoveryServerStatusCode::NetworkError
        || status_code == CryptohomeRecoveryServerStatusCode::ServerError
}

/// The state of a client. The callbacks of the loaders hold a weak pointer to it.
struct ClientState {
    queue: TaskQueue,
    command_line: CommandLine,
    url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
    /// `simple_url_loader_`: the loader of the request in progress.
    simple_url_loader: Option<Rc<SimpleURLLoader>>,
    epoch_retry_backoff: BackoffEntry<'static>,
    recovery_retry_backoff: BackoffEntry<'static>,
}

/// `CryptohomeRecoveryServiceClient`: fetches the epoch and sends the recovery
/// request to the recovery service.
pub struct CryptohomeRecoveryServiceClient {
    state: Rc<RefCell<ClientState>>,
}

impl CryptohomeRecoveryServiceClient {
    /// `CryptohomeRecoveryServiceClient(factory)`. `queue` runs the requests and
    /// the retries; `command_line` gives the service URLs.
    pub fn new(
        queue: TaskQueue,
        command_line: CommandLine,
        factory: Rc<dyn SharedURLLoaderFactory>,
    ) -> Self {
        CryptohomeRecoveryServiceClient {
            state: Rc::new(RefCell::new(ClientState {
                queue,
                command_line,
                url_loader_factory: factory,
                simple_url_loader: None,
                epoch_retry_backoff: BackoffEntry::new(&RETRY_BACKOFF_POLICY),
                recovery_retry_backoff: BackoffEntry::new(&RETRY_BACKOFF_POLICY),
            })),
        }
    }

    /// `FetchEpoch`: fetches the epoch, and retries on a network or server error.
    pub fn fetch_epoch(&self, access_token: &GaiaAccessToken, callback: OnEpochResponseCallback) {
        fetch_epoch(&self.state, access_token.clone(), callback);
    }

    /// `FetchRecoveryResponse`: sends `request`, the serialized protobuf, and
    /// retries on a network or server error. The request is sent as the bytes
    /// given, since the C++ request is a binary `std::string`.
    pub fn fetch_recovery_response(
        &self,
        request: &[u8],
        access_token: &GaiaAccessToken,
        callback: OnRecoveryResponseCallback,
    ) {
        fetch_recovery_response(
            &self.state,
            request.to_vec(),
            access_token.clone(),
            callback,
        );
    }
}

/// The loader's callback of the epoch request, which holds a weak pointer to
/// the state.
fn make_loader(
    state: &Rc<RefCell<ClientState>>,
    resource_request: Box<ResourceRequest>,
    annotation: MutableNetworkTrafficAnnotationTag,
) -> Rc<SimpleURLLoader> {
    let queue = state.borrow().queue.clone();
    let loader = Rc::new(SimpleURLLoader::create(queue, resource_request, annotation));
    loader.set_allow_http_error_results(true);
    loader.set_timeout_duration(TimeDelta::from_secs(WAIT_TIMEOUT_SECS));
    loader
}

/// `FetchEpoch(access_token, callback)`, also used by the retry.
fn fetch_epoch(
    state: &Rc<RefCell<ClientState>>,
    access_token: GaiaAccessToken,
    callback: OnEpochResponseCallback,
) {
    let mut resource_request = get_resource_request(&access_token);
    let (loader, factory) = {
        let s = state.borrow();
        resource_request.url = get_recovery_service_epoch_url(&s.command_line);
        resource_request.method = b"GET".to_vec();
        (
            make_loader(state, resource_request, epoch_annotation()),
            Rc::clone(&s.url_loader_factory),
        )
    };
    state.borrow_mut().simple_url_loader = Some(Rc::clone(&loader));

    let weak = Rc::downgrade(state);
    loader.download_to_string(
        Some(factory as Rc<dyn URLLoaderFactory>),
        Box::new(move |body| on_fetch_epoch_complete(&weak, access_token, callback, body)),
        SimpleURLLoader::K_MAX_BOUNDED_STRING_DOWNLOAD_SIZE,
    );
}

/// `FetchRecoveryResponse(request, access_token, callback)`, also used by the
/// retry.
fn fetch_recovery_response(
    state: &Rc<RefCell<ClientState>>,
    request: Vec<u8>,
    access_token: GaiaAccessToken,
    callback: OnRecoveryResponseCallback,
) {
    let mut resource_request = get_resource_request(&access_token);
    let (loader, factory) = {
        let s = state.borrow();
        resource_request.url = get_recovery_service_mediate_url(&s.command_line);
        resource_request.method = b"POST".to_vec();
        (
            make_loader(state, resource_request, recovery_annotation()),
            Rc::clone(&s.url_loader_factory),
        )
    };
    loader.attach_string_for_upload(request.clone(), Some(PROTOBUF_CONTENT_TYPE));
    state.borrow_mut().simple_url_loader = Some(Rc::clone(&loader));

    let weak = Rc::downgrade(state);
    loader.download_to_string(
        Some(factory as Rc<dyn URLLoaderFactory>),
        Box::new(move |body| {
            on_fetch_recovery_response_complete(&weak, request, access_token, callback, body)
        }),
        SimpleURLLoader::K_MAX_BOUNDED_STRING_DOWNLOAD_SIZE,
    );
}

/// Takes the loader of the finished request, and reads its net error and
/// response code. The loader is dropped here, as the C++ resets it.
fn finish_request(state: &Rc<RefCell<ClientState>>) -> Option<(i32, i32)> {
    let loader = state.borrow_mut().simple_url_loader.take()?;
    let net_error = loader.net_error();
    let response_code = loader.with_response_info(|head| {
        head.and_then(|head| head.headers.as_ref())
            .map_or(-1, |raw| {
                HttpResponseHeaders::new(&HeaderParseDeps, &raw.headers).response_code()
            })
    });
    drop(loader);
    Some((net_error, response_code))
}

/// `OnFetchEpochComplete`.
fn on_fetch_epoch_complete(
    weak: &Weak<RefCell<ClientState>>,
    access_token: GaiaAccessToken,
    callback: OnEpochResponseCallback,
    response_body: Option<Vec<u8>>,
) {
    let Some(state) = weak.upgrade() else {
        return;
    };
    let Some((net_error, response_code)) = finish_request(&state) else {
        return;
    };
    let status_code = get_status_code(net_error, response_code);
    if status_code == CryptohomeRecoveryServerStatusCode::Success {
        state
            .borrow_mut()
            .epoch_retry_backoff
            .inform_of_request(true);
        match response_body {
            Some(body) => callback(
                Some(CryptohomeRecoveryEpochResponse::new(body)),
                status_code,
            ),
            // The C++ reads the body without a check. The port reports a
            // network error instead, since there is no body to give.
            None => callback(None, CryptohomeRecoveryServerStatusCode::NetworkError),
        }
        return;
    }

    let (failure_count, retry_delay) = {
        let mut s = state.borrow_mut();
        s.epoch_retry_backoff.inform_of_request(false);
        (
            s.epoch_retry_backoff.failure_count(),
            s.epoch_retry_backoff.get_time_until_release(),
        )
    };
    if !should_retry(status_code) || failure_count >= MAX_RETRIES {
        state.borrow_mut().epoch_retry_backoff.reset();
        callback(None, status_code);
    } else {
        let weak = Rc::downgrade(&state);
        let queue = state.borrow().queue.clone();
        queue.post_delayed(retry_delay, move || {
            if let Some(state) = weak.upgrade() {
                fetch_epoch(&state, access_token, callback);
            }
        });
    }
}

/// `OnFetchRecoveryResponseComplete`.
fn on_fetch_recovery_response_complete(
    weak: &Weak<RefCell<ClientState>>,
    request_data: Vec<u8>,
    access_token: GaiaAccessToken,
    callback: OnRecoveryResponseCallback,
    response_body: Option<Vec<u8>>,
) {
    let Some(state) = weak.upgrade() else {
        return;
    };
    let Some((net_error, response_code)) = finish_request(&state) else {
        return;
    };
    let status_code = get_status_code(net_error, response_code);
    if status_code == CryptohomeRecoveryServerStatusCode::Success {
        state
            .borrow_mut()
            .recovery_retry_backoff
            .inform_of_request(true);
        match response_body {
            Some(body) => callback(Some(CryptohomeRecoveryResponse::new(body)), status_code),
            // See `on_fetch_epoch_complete`.
            None => callback(None, CryptohomeRecoveryServerStatusCode::NetworkError),
        }
        return;
    }

    let (failure_count, retry_delay) = {
        let mut s = state.borrow_mut();
        s.recovery_retry_backoff.inform_of_request(false);
        (
            s.recovery_retry_backoff.failure_count(),
            s.recovery_retry_backoff.get_time_until_release(),
        )
    };
    if !should_retry(status_code) || failure_count >= MAX_RETRIES {
        state.borrow_mut().recovery_retry_backoff.reset();
        callback(None, status_code);
    } else {
        let weak = Rc::downgrade(&state);
        let queue = state.borrow().queue.clone();
        queue.post_delayed(retry_delay, move || {
            if let Some(state) = weak.upgrade() {
                fetch_recovery_response(&state, request_data, access_token, callback);
            }
        });
    }
}
