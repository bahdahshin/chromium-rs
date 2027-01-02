// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/personal_context/core/network/personal_context_fetcher.{h,cc}`.
//!
//! The identity manager, the URL loader and the shared URL loader factory are
//! traits here, so the tests can use fakes. The real types are in
//! `services-network-s1` (`SharedURLLoaderFactory`), `services-network-s7`
//! (`SimpleURLLoader`) and `components-signin-s6` (`IdentityManager`, only
//! partly ported); this port does not call them yet. The variations header is
//! added by the factory in `create_simple_url_loader_with_variations_header`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use chromium_proto::components::personal_context::proto::context_memory_service as proto;
use chromium_proto::wire::Message;
use components_enterprise_s4::context_memory_features::get_string_name_for_context_memory_feature;
use components_lens_s1::context_memory_error::{ContextMemoryError, ExecutionError};
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use google_apis_gaia_s1::google_service_auth_error::{GoogleServiceAuthError, State};
use net_base_s2::net_error_list::{Error as NetError, OK as NET_OK};
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};
use url_parse_s1::{gurl, GURL};

/// `FetchContextResponseCallback`.
pub type FetchContextResponseCallback =
    Box<dyn FnOnce(Result<proto::FetchContextResponse, ContextMemoryError>)>;
/// `FetchPiiEntitiesResponseCallback`.
pub type FetchPiiEntitiesResponseCallback =
    Box<dyn FnOnce(Result<proto::FetchPiiEntitiesResponse, ContextMemoryError>)>;
/// `MutateContextResponseCallback`.
pub type MutateContextResponseCallback =
    Box<dyn FnOnce(Result<proto::MutateContextResponse, ContextMemoryError>)>;

const AUTHORIZATION_BEARER_PREFIX: &str = "Bearer ";
const FETCH_CONTEXT_METHOD: &str = ":fetchContext";
const FETCH_PII_ENTITIES_METHOD: &str = ":fetchPiiEntities";
const GOOGLE_API_TYPE_NAME: &str = "type.googleapis.com/";
const HTTP_POST_METHOD: &str = "POST";
const MUTATE_CONTEXT_METHOD: &str = ":mutateContext";
const REQUEST_CONTENT_TYPE: &str = "application/x-protobuf";
const SERVER_TIMEOUT_HEADER: &str = "X-Server-Timeout";
const HTTP_OK: i32 = 200;
const HTTP_INTERNAL_SERVER_ERROR: i32 = 500;

thread_local! {
    /// The histograms of this thread. `base::UmaHistogram*` is process-wide in
    /// C++; tests read the samples of their own thread.
    static HISTOGRAMS: Histograms = Histograms::default();
}

/// The histograms that this module records to.
pub fn histograms() -> Histograms {
    HISTOGRAMS.with(Histograms::clone)
}

/// `google::protobuf::MessageLite` of the request metadata: the type name is
/// the full proto name, and the bytes are the serialized message.
pub trait MessageLite {
    /// `GetTypeName()`.
    fn type_name(&self) -> &str;
    /// `SerializeToString()`.
    fn serialize_to_string(&self) -> Vec<u8>;
}

/// The identity manager calls of the fetcher.
pub trait IdentityManager {
    /// `HasPrimaryAccount(consent_level)`.
    fn has_primary_account(&self, consent_level: ConsentLevel) -> bool;
    /// `PrimaryAccountAccessTokenFetcher` in immediate mode. `callback` runs
    /// once, later, with the error and the token info.
    fn fetch_primary_account_access_token(
        &self,
        oauth_consumer_id: OAuthConsumerId,
        callback: Box<dyn FnOnce(GoogleServiceAuthError, AccessTokenInfo)>,
    );
}

/// `network::ResourceRequest` as far as the fetcher sets it: the URL, the
/// method, the headers, the headers that are exempt from CORS, and whether
/// credentials are omitted.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UrlLoaderRequest {
    pub url: GURL,
    pub method: String,
    /// `request.headers`. Names are compared without regard to ASCII case.
    pub headers: RequestHeaders,
    /// `request.cors_exempt_headers`.
    pub cors_exempt_headers: RequestHeaders,
    /// `credentials_mode == kOmit`.
    pub credentials_omit: bool,
}

/// A list of request headers. `set_header` replaces a header with the same
/// name, ignoring ASCII case.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RequestHeaders(Vec<(String, String)>);

impl RequestHeaders {
    /// `SetHeader`.
    pub fn set_header(&mut self, name: &str, value: &str) {
        match self
            .0
            .iter_mut()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
        {
            Some(entry) => entry.1 = value.to_owned(),
            None => self.0.push((name.to_owned(), value.to_owned())),
        }
    }
    /// `GetHeader`.
    pub fn get_header(&self, name: &str) -> Option<String> {
        self.0
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.clone())
    }
}

/// The result of a request that the URL loader has completed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LoadCompletion {
    /// `NetError()`.
    pub net_error: NetError,
    /// The HTTP response code, or `None` when the response has no headers.
    pub response_code: Option<i32>,
    /// The response body, or `None` when the body could not be read.
    pub body: Option<Vec<u8>>,
}

/// The body that is attached to an upload request, with its content type.
#[derive(Clone, Debug, PartialEq)]
pub struct Upload {
    pub data: Vec<u8>,
    pub content_type: String,
}

/// `network::SimpleURLLoader`: one request, with an optional upload and a
/// timeout. The factory starts it with `start_request`.
#[derive(Debug)]
pub struct SimpleUrlLoader {
    request: UrlLoaderRequest,
    upload: Option<Upload>,
    timeout: Option<TimeDelta>,
}

impl SimpleUrlLoader {
    /// Creates a loader for `request`, with no upload and no timeout.
    pub fn new(request: UrlLoaderRequest) -> Self {
        Self {
            request,
            upload: None,
            timeout: None,
        }
    }

    /// `SetTimeoutDuration`.
    pub fn set_timeout_duration(&mut self, timeout: TimeDelta) {
        self.timeout = Some(timeout);
    }

    /// `AttachStringForUpload`.
    pub fn attach_string_for_upload(&mut self, data: Vec<u8>, content_type: &str) {
        self.upload = Some(Upload {
            data,
            content_type: content_type.to_owned(),
        });
    }

    /// `DownloadToStringOfUnboundedSizeUntilCrashAndDie`: starts the request on
    /// `factory`. `on_complete` runs once, later.
    pub fn download_to_string_of_unbounded_size(
        &mut self,
        factory: &dyn SharedUrlLoaderFactory,
        on_complete: Box<dyn FnOnce(LoadCompletion)>,
    ) {
        factory.start_request(
            self.request.clone(),
            self.upload.take(),
            self.timeout,
            on_complete,
        );
    }
}

/// `network::SharedURLLoaderFactory`, with the variations header of
/// `CreateSimpleURLLoaderWithVariationsHeader` added by the implementation.
pub trait SharedUrlLoaderFactory {
    /// `CreateSimpleURLLoaderWithVariationsHeader` for a request that is not
    /// in incognito and is signed in, with `annotation`.
    fn create_simple_url_loader_with_variations_header(
        &self,
        request: UrlLoaderRequest,
        annotation: NetworkTrafficAnnotationTag,
    ) -> SimpleUrlLoader;
    /// Starts `request`. `on_complete` runs once, later.
    fn start_request(
        &self,
        request: UrlLoaderRequest,
        upload: Option<Upload>,
        timeout: Option<TimeDelta>,
        on_complete: Box<dyn FnOnce(LoadCompletion)>,
    );
}

/// The callback that the fetcher holds while a request is in flight. `None`
/// inside a variant means that the callback has already been run.
enum PendingCallback {
    Idle,
    FetchContext(Option<FetchContextResponseCallback>),
    FetchPiiEntities(Option<FetchPiiEntitiesResponseCallback>),
    MutateContext(Option<MutateContextResponseCallback>),
}

impl PendingCallback {
    /// Whether a request has been started on this fetcher. As in the C++
    /// `callback_` variant, the alternative stays set after its callback has
    /// run, so a later `Fetch` is still rejected with `kGenericFailure`.
    fn is_armed(&self) -> bool {
        !matches!(self, PendingCallback::Idle)
    }
}

/// A callback taken out of the fetcher so that it can run without a borrow.
enum TakenCallback {
    FetchContext(FetchContextResponseCallback),
    FetchPiiEntities(FetchPiiEntitiesResponseCallback),
    MutateContext(MutateContextResponseCallback),
}

struct FetcherState {
    callback: PendingCallback,
    active_url_loader: Option<SimpleUrlLoader>,
    identity_manager: Option<Rc<dyn IdentityManager>>,
    url_loader_factory: Rc<dyn SharedUrlLoaderFactory>,
    memory_service_url: GURL,
    feature: proto::ContextMemoryFeature,
}

/// `PersonalContextFetcher`: issues one network request at a time to the
/// Context Memory Service. Dropping it cancels the request in flight, which
/// runs its callback with `kCancelled`.
pub struct PersonalContextFetcher {
    state: Rc<RefCell<FetcherState>>,
}

impl PersonalContextFetcher {
    /// Creates a fetcher for `feature`. `identity_manager` may be `None`, in
    /// which case every request fails with `kPermissionDenied`.
    pub fn new(
        feature: proto::ContextMemoryFeature,
        identity_manager: Option<Rc<dyn IdentityManager>>,
        url_loader_factory: Rc<dyn SharedUrlLoaderFactory>,
        memory_service_url: GURL,
    ) -> Self {
        Self {
            state: Rc::new(RefCell::new(FetcherState {
                callback: PendingCallback::Idle,
                active_url_loader: None,
                identity_manager,
                url_loader_factory,
                memory_service_url,
                feature,
            })),
        }
    }

    /// `FetchContext`: starts a context fetch with `request_metadata`.
    pub fn fetch_context(
        &self,
        request_metadata: &dyn MessageLite,
        timeout: Option<TimeDelta>,
        callback: FetchContextResponseCallback,
    ) {
        let feature = self.state.borrow().feature;
        let request = to_fetch_context_request(feature, request_metadata);
        self.fetch(
            request.encode(),
            FETCH_CONTEXT_METHOD,
            timeout,
            PendingCallback::FetchContext(Some(callback)),
        );
    }

    /// `FetchPiiEntities`.
    pub fn fetch_pii_entities(
        &self,
        request: &proto::FetchPiiEntitiesRequest,
        timeout: Option<TimeDelta>,
        callback: FetchPiiEntitiesResponseCallback,
    ) {
        self.fetch(
            request.encode(),
            FETCH_PII_ENTITIES_METHOD,
            timeout,
            PendingCallback::FetchPiiEntities(Some(callback)),
        );
    }

    /// `MutateContext`.
    pub fn mutate_context(
        &self,
        request_metadata: &dyn MessageLite,
        timeout: Option<TimeDelta>,
        callback: MutateContextResponseCallback,
    ) {
        let feature = self.state.borrow().feature;
        let request = to_mutate_context_request(feature, request_metadata);
        self.fetch(
            request.encode(),
            MUTATE_CONTEXT_METHOD,
            timeout,
            PendingCallback::MutateContext(Some(callback)),
        );
    }

    /// `Fetch`: the template of the three public methods.
    fn fetch(
        &self,
        serialized_request: Vec<u8>,
        rpc_method: &str,
        timeout: Option<TimeDelta>,
        callback: PendingCallback,
    ) {
        // Only one fetch request can be in progress at a time. The rejected
        // callback runs at once, without a histogram sample.
        let rejected = {
            let mut state = self.state.borrow_mut();
            if state.callback.is_armed() {
                Some(callback)
            } else {
                state.callback = callback;
                None
            }
        };
        if let Some(rejected) = rejected {
            run_rejected(
                rejected,
                ContextMemoryError::from_execution_error(ExecutionError::GenericFailure),
            );
            return;
        }

        let endpoint = {
            let state = self.state.borrow();
            let mut spec = state.memory_service_url.spec().to_vec();
            spec.extend_from_slice(rpc_method.as_bytes());
            gurl(&String::from_utf8_lossy(&spec))
        };
        let identity_manager = self.state.borrow().identity_manager.clone();
        handle_token_request_flow(
            identity_manager,
            OAuthConsumerId::ContextMemoryService,
            Box::new({
                let weak = Rc::downgrade(&self.state);
                move |access_token: String| {
                    if let Some(state) = weak.upgrade() {
                        on_access_token_received(
                            &state,
                            endpoint,
                            serialized_request,
                            timeout,
                            &access_token,
                        );
                    }
                }
            }),
        );
    }
}

impl Drop for PersonalContextFetcher {
    fn drop(&mut self) {
        run_error_callback(
            &self.state,
            ContextMemoryError::from_execution_error(ExecutionError::Cancelled),
        );
    }
}

/// `BuildAnyMetadata`.
fn build_any_metadata(request_metadata: &dyn MessageLite) -> proto::Any {
    proto::Any {
        type_url: format!("{GOOGLE_API_TYPE_NAME}{}", request_metadata.type_name()),
        value: request_metadata.serialize_to_string(),
        unknown_fields: Vec::new(),
    }
}

/// `ToFetchContextRequest`.
fn to_fetch_context_request(
    feature: proto::ContextMemoryFeature,
    request_metadata: &dyn MessageLite,
) -> proto::FetchContextRequest {
    proto::FetchContextRequest {
        feature,
        request_metadata: Some(build_any_metadata(request_metadata)),
        unknown_fields: Vec::new(),
    }
}

/// `ToMutateContextRequest`.
fn to_mutate_context_request(
    feature: proto::ContextMemoryFeature,
    request_metadata: &dyn MessageLite,
) -> proto::MutateContextRequest {
    proto::MutateContextRequest {
        feature,
        request_metadata: Some(build_any_metadata(request_metadata)),
        unknown_fields: Vec::new(),
    }
}

/// `GetNetworkTrafficAnnotation`. Only the ambient autofill feature has an
/// annotation here. The other features and the unspecified value get the
/// missing annotation. The C++ code calls `NOTREACHED()` for the unspecified
/// feature and for unknown values; this port returns the missing annotation for
/// them, so that no input can end the process.
pub fn get_network_traffic_annotation(
    feature: proto::ContextMemoryFeature,
) -> NetworkTrafficAnnotationTag {
    match feature {
        proto::ContextMemoryFeature::CONTEXT_MEMORY_FEATURE_AMBIENT_AUTOFILL => {
            define_network_traffic_annotation(
                StringLiteralToHash::new("ambient_autofill_request"),
                AMBIENT_AUTOFILL_TRAFFIC_ANNOTATION,
            )
        }
        _ => net_log_s1::missing_traffic_annotation!(),
    }
}

/// The `proto` text of the ambient autofill annotation, as in the C++ source.
/// The annotation keeps only its unique id, so this text is not parsed.
const AMBIENT_AUTOFILL_TRAFFIC_ANNOTATION: &str = r#"
          semantics {
            sender: "Ambient Autofill"
            description:
              "Fetches ambient autofill suggestions from the Context Memory "
              "Service. This is used to provide autofill suggestions (such as "
              "passports, driver's licenses, flight reservations, etc.) based "
              "on the user's personal context and the current webpage's domain."
            trigger:
              "User interacts with a form field that supports ambient autofill."
            destination: GOOGLE_OWNED_SERVICE
            api_service_name: "contextmemoryservice.pa.googleapis.com"
            data:
              "The domain of the current webpage and the requested entity "
              "types."
            user_data {
              type: ACCESS_TOKEN
              type: SENSITIVE_URL
            }
            last_reviewed: "2026-05-26"
            internal {
              contacts {
                email: "1p-integrations-autofill@google.com"
              }
            }
          }
          policy {
            cookies_allowed: NO
            setting:
              "Users can enable or disable Autofill AI in Chrome settings "
              "under 'Autofill Settings' -> 'Enhanced Autofill'."
            chrome_policy {
              AutofillAddressEnabled {
                  policy_options {mode: MANDATORY}
                  AutofillAddressEnabled: false
              }
            }
          }
        "#;

/// The name of the histogram for `kind` and `feature`.
fn error_status_histogram_name(kind: &str, feature: proto::ContextMemoryFeature) -> String {
    format!(
        "PersonalContext.{kind}.ErrorStatus.{}",
        get_string_name_for_context_memory_feature(feature)
    )
}

/// Records the error of a request of `kind` in its histogram.
fn record_error_status(kind: &str, feature: proto::ContextMemoryFeature, error: ExecutionError) {
    histograms().record(&error_status_histogram_name(kind, feature), error as i64);
}

/// Runs a rejected callback with `error`. Only the typed callbacks are
/// possible here.
fn run_rejected(callback: PendingCallback, error: ContextMemoryError) {
    match callback {
        PendingCallback::Idle => {}
        PendingCallback::FetchContext(Some(callback)) => callback(Err(error)),
        PendingCallback::FetchPiiEntities(Some(callback)) => callback(Err(error)),
        PendingCallback::MutateContext(Some(callback)) => callback(Err(error)),
        PendingCallback::FetchContext(None)
        | PendingCallback::FetchPiiEntities(None)
        | PendingCallback::MutateContext(None) => {}
    }
}

/// `RunErrorCallback`. The callback is taken out of the state before it runs,
/// so that it may call back into the fetcher.
fn run_error_callback(state: &RefCell<FetcherState>, error: ContextMemoryError) {
    let (taken, feature) = {
        let mut state = state.borrow_mut();
        let feature = state.feature;
        let taken = match &mut state.callback {
            PendingCallback::Idle => None,
            PendingCallback::FetchContext(callback) => {
                callback.take().map(TakenCallback::FetchContext)
            }
            PendingCallback::FetchPiiEntities(callback) => {
                callback.take().map(TakenCallback::FetchPiiEntities)
            }
            PendingCallback::MutateContext(callback) => {
                callback.take().map(TakenCallback::MutateContext)
            }
        };
        (taken, feature)
    };
    match taken {
        None => {}
        Some(TakenCallback::FetchContext(callback)) => {
            record_error_status("FetchContext", feature, error.error());
            callback(Err(error));
        }
        Some(TakenCallback::FetchPiiEntities(callback)) => {
            record_error_status("FetchPiiEntities", feature, error.error());
            callback(Err(error));
        }
        Some(TakenCallback::MutateContext(callback)) => {
            record_error_status("MutateContext", feature, error.error());
            callback(Err(error));
        }
    }
}

/// `HandleTokenRequestFlow`: `on_token` runs with the access token, or with
/// an empty string when there is none.
fn handle_token_request_flow(
    identity_manager: Option<Rc<dyn IdentityManager>>,
    oauth_consumer_id: OAuthConsumerId,
    on_token: Box<dyn FnOnce(String)>,
) {
    let identity_manager = match identity_manager {
        Some(identity_manager) if identity_manager.has_primary_account(ConsentLevel::Signin) => {
            identity_manager
        }
        _ => {
            on_token(String::new());
            return;
        }
    };
    identity_manager.fetch_primary_account_access_token(
        oauth_consumer_id,
        Box::new(
            move |error: GoogleServiceAuthError, info: AccessTokenInfo| {
                // `OnAccessTokenRequestCompleted`: an error gives an empty token.
                if error.state() != State::None {
                    on_token(String::new());
                } else {
                    on_token(info.token);
                }
            },
        ),
    );
}

/// `OnAccessTokenReceived`: sends the request with the bearer token.
fn on_access_token_received(
    state: &Rc<RefCell<FetcherState>>,
    endpoint_url: GURL,
    serialized_request: Vec<u8>,
    timeout: Option<TimeDelta>,
    access_token: &str,
) {
    if access_token.is_empty() {
        run_error_callback(
            state,
            ContextMemoryError::from_execution_error(ExecutionError::PermissionDenied),
        );
        return;
    }
    let positive_timeout = timeout.filter(|timeout| timeout.in_micros() > 0);
    let mut request = UrlLoaderRequest {
        url: endpoint_url,
        method: HTTP_POST_METHOD.to_owned(),
        credentials_omit: true,
        ..Default::default()
    };
    request.headers.set_header(
        "Authorization",
        &format!("{AUTHORIZATION_BEARER_PREFIX}{access_token}"),
    );
    if let Some(timeout) = positive_timeout {
        request
            .headers
            .set_header(SERVER_TIMEOUT_HEADER, &timeout.in_secs().to_string());
    }
    let (factory, feature) = {
        let state = state.borrow();
        (state.url_loader_factory.clone(), state.feature)
    };
    let mut loader = factory.create_simple_url_loader_with_variations_header(
        request,
        get_network_traffic_annotation(feature),
    );
    if let Some(timeout) = positive_timeout {
        loader.set_timeout_duration(timeout);
    }
    loader.attach_string_for_upload(serialized_request, REQUEST_CONTENT_TYPE);
    let weak: Weak<RefCell<FetcherState>> = Rc::downgrade(state);
    loader.download_to_string_of_unbounded_size(
        factory.as_ref(),
        Box::new(move |completion: LoadCompletion| {
            if let Some(state) = weak.upgrade() {
                on_url_load_complete(&state, completion);
            }
        }),
    );
    state.borrow_mut().active_url_loader = Some(loader);
}

/// `OnURLLoadComplete`.
fn on_url_load_complete(state: &Rc<RefCell<FetcherState>>, completion: LoadCompletion) {
    // The C++ code resets the loader before it runs any callback.
    let loader = state.borrow_mut().active_url_loader.take();
    drop(loader);

    let response_code = completion.response_code.unwrap_or(-1);
    if completion.net_error != NET_OK || response_code != HTTP_OK {
        let code = if response_code > 0 {
            response_code
        } else {
            HTTP_INTERNAL_SERVER_ERROR
        };
        run_error_callback(state, ContextMemoryError::from_http_status_code(code));
        return;
    }

    let armed = state.borrow().callback.is_armed();
    if !armed {
        return;
    }
    let body = completion.body;
    let kind = {
        let state = state.borrow();
        match &state.callback {
            PendingCallback::Idle => return,
            PendingCallback::FetchContext(_) => 0,
            PendingCallback::FetchPiiEntities(_) => 1,
            PendingCallback::MutateContext(_) => 2,
        }
    };
    match kind {
        0 => match parse_body::<proto::FetchContextResponse>(body.as_deref()) {
            Ok(response) => {
                let callback = take_context_callback(state);
                if let Some(callback) = callback {
                    callback(Ok(response));
                }
            }
            Err(()) => run_error_callback(
                state,
                ContextMemoryError::from_execution_error(ExecutionError::GenericFailure),
            ),
        },
        1 => match parse_body::<proto::FetchPiiEntitiesResponse>(body.as_deref()) {
            Ok(response) => {
                let callback = take_pii_callback(state);
                if let Some(callback) = callback {
                    callback(Ok(response));
                }
            }
            Err(()) => run_error_callback(
                state,
                ContextMemoryError::from_execution_error(ExecutionError::GenericFailure),
            ),
        },
        _ => match parse_body::<proto::MutateContextResponse>(body.as_deref()) {
            Ok(response) => {
                let callback = take_mutate_callback(state);
                if let Some(callback) = callback {
                    callback(Ok(response));
                }
            }
            Err(()) => run_error_callback(
                state,
                ContextMemoryError::from_execution_error(ExecutionError::ResponseParseError),
            ),
        },
    }
}

/// Parses a response body. A missing body is a parse error, and so is a body
/// that the message does not accept.
fn parse_body<T: Message>(body: Option<&[u8]>) -> Result<T, ()> {
    match body {
        Some(body) => T::decode(body).map_err(|_| ()),
        None => Err(()),
    }
}

fn take_context_callback(
    state: &Rc<RefCell<FetcherState>>,
) -> Option<FetchContextResponseCallback> {
    match &mut state.borrow_mut().callback {
        PendingCallback::FetchContext(callback) => callback.take(),
        _ => None,
    }
}

fn take_pii_callback(
    state: &Rc<RefCell<FetcherState>>,
) -> Option<FetchPiiEntitiesResponseCallback> {
    match &mut state.borrow_mut().callback {
        PendingCallback::FetchPiiEntities(callback) => callback.take(),
        _ => None,
    }
}

fn take_mutate_callback(
    state: &Rc<RefCell<FetcherState>>,
) -> Option<MutateContextResponseCallback> {
    match &mut state.borrow_mut().callback {
        PendingCallback::MutateContext(callback) => callback.take(),
        _ => None,
    }
}
