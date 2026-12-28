// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/actor_login/internal/actor_login_permission_service_impl.h`
//! and `.cc`.
//!
//! The service lists, grants and deletes the actor login permissions of the
//! primary profile with the Agentic permission service. The C++ class reaches
//! the signed-in account, the network and its task sequence directly. Here
//! these go through [`ActorLoginPermissionTransport`], which the caller
//! implements. The request bodies, the response parsing, the headers and the
//! order of the callbacks are the ones of the C++.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::time::Time;
use chromium_base::value::{Dict, JsonOptions, List, Value};
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_password_manager_s2::browser::actor_login::actor_login_permission_service::{
    ActorLoginPermissionService, DeletePermissionResult, FederatedOrigins, GrantPermissionResult,
    ListPermissionsResult,
};
use components_password_manager_s2::browser::actor_login::federated_permission::FederatedPermission;
use google_apis_common_s1::time_util::format_time_as_string;
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `kMaxRetries`: the number of retries of a request that fails with a 5xx
/// status (`SimpleURLLoader::RETRY_ON_5XX`).
pub const MAX_RETRIES: usize = 1;

/// `kActorLoginPermissionServiceUrlBase`.
pub const ACTOR_LOGIN_PERMISSION_SERVICE_URL_BASE: &str =
    "https://agenticpermission.pa.googleapis.com/v1/permissions:";

/// `kAgentTypeGeminiInChrome`.
pub const AGENT_TYPE_GEMINI_IN_CHROME: &str = "AGENT_TYPE_GEMINI_IN_CHROME";

/// The request that the C++ `Request` sends with a `SimpleURLLoader`: a POST
/// with a JSON body, without cookies, with the given headers. The transport
/// sends it and retries it up to [`MAX_RETRIES`] times on a 5xx status.
#[derive(Clone, Debug)]
pub struct PermissionHttpRequest {
    /// The URL that the request is sent to.
    pub url: GURL,
    /// `POST`.
    pub method: &'static str,
    /// `CredentialsMode::kOmit`: no cookies are sent.
    pub omit_credentials: bool,
    /// The headers: `Authorization`, `X-Developer-Key` and `Accept`.
    pub headers: Vec<(String, String)>,
    /// The body, attached with [`Self::content_type`].
    pub body: String,
    /// `application/json`.
    pub content_type: &'static str,
    /// The maximum number of retries.
    pub max_retries: usize,
}

impl PermissionHttpRequest {
    /// The `ResourceRequest` and `SimpleURLLoader` set-up of
    /// `Request::OnAccessTokenFetchComplete`.
    fn new(url: GURL, access_token: &str, developer_key: &str, body: String) -> Self {
        Self {
            url,
            method: "POST",
            omit_credentials: true,
            headers: vec![
                (
                    "Authorization".to_string(),
                    format!("Bearer {access_token}"),
                ),
                ("X-Developer-Key".to_string(), developer_key.to_string()),
                ("Accept".to_string(), "application/json".to_string()),
            ],
            body,
            content_type: "application/json",
            max_retries: MAX_RETRIES,
        }
    }
}

/// What the C++ class takes from its environment: the identity manager and the
/// `SharedURLLoaderFactory` of the profile, the task sequence and the clock.
///
/// The implementation must start the requests in the order that it gets them.
pub trait ActorLoginPermissionTransport {
    /// `base::Time::Now()`.
    fn now(&self) -> Time;

    /// `base::SequencedTaskRunner::PostTask` on the sequence of the service.
    fn post_task(&self, task: Box<dyn FnOnce()>);

    /// `signin::PrimaryAccountAccessTokenFetcher` in `Mode::kImmediate` with
    /// `ConsentLevel::kSignin`: calls back with the access token of the primary
    /// account, or with `Err(())` on any error.
    fn fetch_access_token(&self, callback: Box<dyn FnOnce(Result<String, ()>)>);

    /// `GaiaUrls::GetInstance()->oauth2_chrome_client_id()`: the value of the
    /// `X-Developer-Key` header.
    fn oauth2_chrome_client_id(&self) -> String;

    /// `SimpleURLLoader::DownloadToStringOfUnboundedSizeUntilCrashAndDie`:
    /// sends `request` and calls back with the response body. The callback gets
    /// `None` if there is a network error or an HTTP error status, after the
    /// retries of `request.max_retries`.
    fn download_to_string(
        &self,
        request: &PermissionHttpRequest,
        callback: Box<dyn FnOnce(Option<String>)>,
    );

    /// Cancels the requests that are in flight, as destroying the C++ `Request`
    /// destroys its token fetcher and its `SimpleURLLoader`. Their callbacks
    /// must not run afterwards.
    fn cancel_in_flight_requests(&self);
}

/// `ActorLoginPermissionServiceImpl`.
pub struct ActorLoginPermissionServiceImpl {
    /// The identity manager, the URL loader factory and the task sequence.
    transport: Rc<dyn ActorLoginPermissionTransport>,
    /// False after [`KeyedService::shutdown`]: the C++ `identity_manager_` is
    /// then null.
    identity_manager_available: bool,
    /// `pending_requests_`: the ids of the requests that have not completed.
    /// A request that is not in this list when its transport call returns is
    /// dropped without a callback, as the C++ destroys it.
    pending_requests: Rc<RefCell<Vec<u64>>>,
    next_request_id: u64,
}

impl ActorLoginPermissionServiceImpl {
    /// `ActorLoginPermissionServiceImpl(identity_manager, url_loader_factory)`
    /// with a non-null identity manager.
    pub fn new(transport: Rc<dyn ActorLoginPermissionTransport>) -> Self {
        Self::with_identity_manager_available(transport, true)
    }

    /// `ActorLoginPermissionServiceImpl(nullptr, url_loader_factory)`: every
    /// request completes with an empty result, without a network request. The
    /// transport is still used to post these results.
    pub fn new_with_null_identity_manager(
        transport: Rc<dyn ActorLoginPermissionTransport>,
    ) -> Self {
        Self::with_identity_manager_available(transport, false)
    }

    fn with_identity_manager_available(
        transport: Rc<dyn ActorLoginPermissionTransport>,
        identity_manager_available: bool,
    ) -> Self {
        Self {
            transport,
            identity_manager_available,
            pending_requests: Rc::new(RefCell::new(Vec::new())),
            next_request_id: 0,
        }
    }

    /// `ActorLoginPermissionServiceImpl::StartRequest`: records the request as
    /// pending, then starts it. `Request::Start` and the two completion steps
    /// of the C++ `Request` are in [`start_request`].
    fn start_request(
        &mut self,
        url: GURL,
        post_data: String,
        completion: Box<dyn FnOnce(Option<String>)>,
    ) {
        let id = self.next_request_id;
        self.next_request_id = self.next_request_id.wrapping_add(1);
        self.pending_requests.borrow_mut().push(id);
        start_request(
            self.transport.clone(),
            self.pending_requests.clone(),
            id,
            url,
            post_data,
            completion,
        );
    }
}

/// `Request::Start`, `Request::OnAccessTokenFetchComplete` and
/// `Request::OnSimpleLoaderComplete`.
///
/// `completion` gets the response body, or `None` if the token fetch or the
/// request failed. It runs only if request `id` is still pending.
fn start_request(
    transport: Rc<dyn ActorLoginPermissionTransport>,
    pending: Rc<RefCell<Vec<u64>>>,
    id: u64,
    url: GURL,
    post_data: String,
    completion: Box<dyn FnOnce(Option<String>)>,
) {
    let token_transport = transport.clone();
    transport.fetch_access_token(Box::new(move |token| {
        if !is_pending(&pending, id) {
            return;
        }
        let Ok(token) = token else {
            complete_request(&pending, id, None, completion);
            return;
        };
        let request = PermissionHttpRequest::new(
            url,
            &token,
            &token_transport.oauth2_chrome_client_id(),
            post_data,
        );
        let body_pending = pending.clone();
        token_transport.download_to_string(
            &request,
            Box::new(move |body| complete_request(&body_pending, id, body, completion)),
        );
    }));
}

fn is_pending(pending: &RefCell<Vec<u64>>, id: u64) -> bool {
    pending.borrow().contains(&id)
}

/// `Request::OnSimpleLoaderComplete` followed by the `erase_if` of the
/// `On...RequestCompleted` callbacks: removes the request, then runs the
/// completion. A request that is not pending is dropped.
fn complete_request(
    pending: &RefCell<Vec<u64>>,
    id: u64,
    body: Option<String>,
    completion: Box<dyn FnOnce(Option<String>)>,
) {
    let was_pending = {
        let mut requests = pending.borrow_mut();
        match requests.iter().position(|&request| request == id) {
            Some(index) => {
                requests.remove(index);
                true
            }
            None => false,
        }
    };
    if was_pending {
        completion(body);
    }
}

/// `CreateAgentDict`.
fn create_agent_dict() -> Value {
    Value::Dict(dict_of([(
        "type",
        Value::from(AGENT_TYPE_GEMINI_IN_CHROME),
    )]))
}

/// `CreateFederatedPermissionFilter`. The C++ overload without a display name
/// is this function with an empty `display_name`.
fn create_federated_permission_filter(origins: &FederatedOrigins, display_name: &str) -> Dict {
    let mut federated_filter = Dict::new();
    if !origins.embedder_origin.opaque() {
        federated_filter.insert(
            "rpEmbedderOrigin".to_string(),
            Value::from(serialize_origin(&origins.embedder_origin)),
        );
    }
    if !origins.requester_origin.opaque() {
        federated_filter.insert(
            "rpRequesterOrigin".to_string(),
            Value::from(serialize_origin(&origins.requester_origin)),
        );
    }
    if !display_name.is_empty() {
        federated_filter.insert("chosenAccountEmail".to_string(), Value::from(display_name));
    }
    federated_filter.insert(
        "matchAffiliatedRequesterOrigins".to_string(),
        Value::from(true),
    );

    dict_of([
        (
            "federatedCredentialPermissionFilter",
            Value::Dict(federated_filter),
        ),
        ("agent", create_agent_dict()),
    ])
}

/// `CreateDeleteRequestBody`.
fn create_delete_request_body(embedder_origin: &Origin, display_name: &str) -> String {
    let filter = create_federated_permission_filter(
        &FederatedOrigins {
            embedder_origin: embedder_origin.clone(),
            requester_origin: Origin::default(),
        },
        display_name,
    );
    let request_dict = dict_of([("filter", Value::List(vec![Value::Dict(filter)]))]);
    Value::Dict(request_dict).to_json()
}

/// `CreateGrantRequestBody`.
///
/// # Panics
///
/// Panics if an origin is opaque or if the account ID or email is empty, as
/// the `CHECK`s of the C++ do.
fn create_grant_request_body(permission: &FederatedPermission) -> String {
    // All fields in `permission` are required to be meaningful except for
    // `affiliated_requester_origins`.
    assert!(!permission.idp_origin.opaque());
    assert!(!permission.rp_embedder_origin.opaque());
    assert!(!permission.rp_requester_origin.opaque());
    assert!(!permission.chosen_account_id.is_empty());
    assert!(!permission.chosen_account_email.is_empty());

    let federated_permission_dict = dict_of([
        (
            "idpOrigin",
            Value::from(serialize_origin(&permission.idp_origin)),
        ),
        (
            "rpEmbedderOrigin",
            Value::from(serialize_origin(&permission.rp_embedder_origin)),
        ),
        (
            "rpRequesterOrigin",
            Value::from(serialize_origin(&permission.rp_requester_origin)),
        ),
        (
            "chosenAccountId",
            Value::from(permission.chosen_account_id.as_str()),
        ),
        (
            "chosenAccountEmail",
            Value::from(permission.chosen_account_email.as_str()),
        ),
    ]);
    let request_dict = dict_of([
        (
            "federatedCredentialPermission",
            Value::Dict(federated_permission_dict),
        ),
        ("agent", create_agent_dict()),
    ]);
    Value::Dict(request_dict).to_json()
}

/// `CreateListRequestBody`. `now` is `base::Time::Now()`.
fn create_list_request_body(origins: &[FederatedOrigins], now: Time) -> String {
    let mut filters = List::new();
    if origins.is_empty() {
        // The API expects requests to only ask for permissions of a particular
        // agent.
        filters.push(Value::Dict(dict_of([("agent", create_agent_dict())])));
    } else {
        for origin in origins {
            filters.push(Value::Dict(create_federated_permission_filter(origin, "")));
        }
    }
    let request_dict = dict_of([
        ("filters", Value::List(filters)),
        ("minReadTimestamp", Value::from(format_time_as_string(now))),
    ]);
    Value::Dict(request_dict).to_json()
}

/// `ParseFederatedPermission`.
fn parse_federated_permission(dict: &Dict) -> FederatedPermission {
    let mut permission = FederatedPermission::default();

    if let Some(idp_origin) = dict.get("idpOrigin").and_then(Value::as_str) {
        permission.idp_origin = Origin::create(&Url::default(), &gurl(idp_origin));
    }

    if let Some(rp_embedder_origin) = dict.get("rpEmbedderOrigin").and_then(Value::as_str) {
        permission.rp_embedder_origin = Origin::create(&Url::default(), &gurl(rp_embedder_origin));
    }

    if let Some(rp_requester_origin) = dict.get("rpRequesterOrigin").and_then(Value::as_str) {
        permission.rp_requester_origin =
            Origin::create(&Url::default(), &gurl(rp_requester_origin));
    }

    if let Some(chosen_account_id) = dict.get("chosenAccountId").and_then(Value::as_str) {
        permission.chosen_account_id = chosen_account_id.to_string();
    }

    if let Some(chosen_account_email) = dict.get("chosenAccountEmail").and_then(Value::as_str) {
        permission.chosen_account_email = chosen_account_email.to_string();
    }

    if let Some(affiliated_requester_origins) = dict
        .get("affiliatedRequesterOrigins")
        .and_then(Value::as_list)
    {
        for value in affiliated_requester_origins {
            if let Some(origin) = value.as_str() {
                permission
                    .affiliated_requester_origins
                    .push(origin.to_string());
            }
        }
    }

    permission
}

/// `ParseFederatedPermissionsList`.
fn parse_federated_permissions_list(response: &Dict) -> Vec<FederatedPermission> {
    let mut parsed_permissions = Vec::new();
    let Some(permissions_list) = response.get("permissions").and_then(Value::as_list) else {
        return Vec::new();
    };

    for permission_value in permissions_list {
        let Some(permission_dict) = permission_value.as_dict() else {
            continue;
        };
        if let Some(federated_permission_dict) = permission_dict
            .get("federatedCredentialPermission")
            .and_then(Value::as_dict)
        {
            parsed_permissions.push(parse_federated_permission(federated_permission_dict));
        }
    }
    parsed_permissions
}

/// `ActorLoginPermissionServiceImpl::OnListRequestCompleted`: parses the
/// response of a list request. A missing or invalid body gives no permissions.
fn on_list_request_completed(response_body: Option<String>) -> Vec<FederatedPermission> {
    let Some(response_body) = response_body else {
        return Vec::new();
    };
    let Some(Value::Dict(response)) =
        Value::from_json_with(&response_body, JsonOptions::CHROMIUM_EXTENSIONS)
    else {
        return Vec::new();
    };
    parse_federated_permissions_list(&response)
}

/// `Request::success()` as seen by `OnGenericRequestCompleted`: a request
/// succeeded if its body arrived, which needs a token and a network success.
fn generic_request_succeeded(response_body: &Option<String>) -> bool {
    response_body.is_some()
}

/// The origin as the string of the JSON: `Origin::Serialize`. The serialization
/// of a tuple origin is ASCII, so the conversion does not change it.
fn serialize_origin(origin: &Origin) -> String {
    String::from_utf8_lossy(&origin.serialize()).into_owned()
}

/// `base::DictValue().Set(...)` for a list of entries.
fn dict_of<const N: usize>(entries: [(&str, Value); N]) -> Dict {
    entries
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect()
}

impl ActorLoginPermissionServiceImpl {
    /// `ActorLoginPermissionServiceImpl::ListPermissions(origins, callback)`.
    fn list_permissions_for(
        &mut self,
        origins: &[FederatedOrigins],
        callback: ListPermissionsResult,
    ) {
        if !self.identity_manager_available {
            self.transport
                .post_task(Box::new(move || callback(Vec::new())));
            return;
        }

        let url = gurl(&format!("{ACTOR_LOGIN_PERMISSION_SERVICE_URL_BASE}list"));
        let post_data = create_list_request_body(origins, self.transport.now());

        self.start_request(
            url,
            post_data,
            Box::new(move |response_body| callback(on_list_request_completed(response_body))),
        );
    }
}

impl KeyedService for ActorLoginPermissionServiceImpl {
    /// `ActorLoginPermissionServiceImpl::Shutdown`: drops the pending requests,
    /// so that their callbacks do not run, and forgets the identity manager.
    fn shutdown(&mut self) {
        self.pending_requests.borrow_mut().clear();
        self.transport.cancel_in_flight_requests();
        self.identity_manager_available = false;
    }
}

impl ActorLoginPermissionService for ActorLoginPermissionServiceImpl {
    fn list_permissions(&mut self, origins: &[FederatedOrigins], callback: ListPermissionsResult) {
        self.list_permissions_for(origins, callback);
    }

    fn list_permissions_for_embedder_origin(
        &mut self,
        embedder_origin: &Origin,
        callback: ListPermissionsResult,
    ) {
        self.list_permissions_for(
            &[FederatedOrigins {
                embedder_origin: embedder_origin.clone(),
                requester_origin: Origin::default(),
            }],
            callback,
        );
    }

    fn list_all_permissions(&mut self, callback: ListPermissionsResult) {
        self.list_permissions_for(&[], callback);
    }

    fn delete_permission(
        &mut self,
        embedder_origin: &Origin,
        display_name: &str,
        callback: DeletePermissionResult,
    ) {
        if embedder_origin.opaque() {
            callback(false);
            return;
        }

        if !self.identity_manager_available {
            self.transport.post_task(Box::new(move || callback(false)));
            return;
        }

        let url = gurl(&format!("{ACTOR_LOGIN_PERMISSION_SERVICE_URL_BASE}delete"));
        let post_data = create_delete_request_body(embedder_origin, display_name);

        self.start_request(
            url,
            post_data,
            Box::new(move |response_body| {
                callback(generic_request_succeeded(&response_body));
            }),
        );
    }

    fn grant_permission(
        &mut self,
        permission: &FederatedPermission,
        callback: GrantPermissionResult,
    ) {
        if !self.identity_manager_available {
            self.transport.post_task(Box::new(move || callback(false)));
            return;
        }

        // allow_missing means that if the permission does not exist, it will be
        // created. This effectively means that the request becomes a "Grant or
        // update" request.
        let url = gurl(&format!(
            "{ACTOR_LOGIN_PERMISSION_SERVICE_URL_BASE}update?allow_missing=true"
        ));
        let post_data = create_grant_request_body(permission);

        self.start_request(
            url,
            post_data,
            Box::new(move |response_body| {
                callback(generic_request_succeeded(&response_body));
            }),
        );
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use super::*;

    const TEST_LIST_URL: &str = "https://agenticpermission.pa.googleapis.com/v1/permissions:list";
    const TEST_DELETE_URL: &str =
        "https://agenticpermission.pa.googleapis.com/v1/permissions:delete";
    const TEST_UPDATE_URL: &str =
        "https://agenticpermission.pa.googleapis.com/v1/permissions:update?allow_missing=true";

    /// A fixed `Time::Now()`, so that the expected JSON can be built.
    fn now() -> Time {
        Time::from_time_t(1_700_000_000)
    }

    fn origin(url: &str) -> Origin {
        Origin::create(&Url::default(), &gurl(url))
    }

    fn create_valid_permission() -> FederatedPermission {
        FederatedPermission {
            idp_origin: origin("https://idp.com"),
            rp_embedder_origin: origin("https://embedder.com"),
            rp_requester_origin: origin("https://requester.com"),
            chosen_account_id: "account123".to_string(),
            chosen_account_email: "user@idp.com".to_string(),
            affiliated_requester_origins: Vec::new(),
        }
    }

    /// The expected body, with the `minReadTimestamp` of `now()`.
    fn with_timestamp(json: &str) -> Value {
        let timestamp = format_time_as_string(now());
        let json = json.replace("TIMESTAMP", &timestamp);
        Value::from_json(&json).expect("valid expected JSON")
    }

    fn parse(json: &str) -> Value {
        Value::from_json(json).expect("valid JSON")
    }

    type TokenCallback = Box<dyn FnOnce(Result<String, ()>)>;
    type BodyCallback = Box<dyn FnOnce(Option<String>)>;

    /// A fake transport. Token requests and downloads wait until the test
    /// answers them. Posted tasks wait until the test runs them.
    struct FakeTransport {
        token_requests: RefCell<Vec<TokenCallback>>,
        downloads: RefCell<Vec<(PermissionHttpRequest, BodyCallback)>>,
        posted_tasks: RefCell<Vec<Box<dyn FnOnce()>>>,
        cancel_count: Cell<usize>,
    }

    impl FakeTransport {
        fn new() -> Self {
            Self {
                token_requests: RefCell::new(Vec::new()),
                downloads: RefCell::new(Vec::new()),
                posted_tasks: RefCell::new(Vec::new()),
                cancel_count: Cell::new(0),
            }
        }

        /// `WaitForAccessTokenRequestIfNecessaryAndRespondWithToken`: answers
        /// the oldest token request.
        fn issue_access_token(&self) {
            let callback = self.token_requests.borrow_mut().remove(0);
            callback(Ok("access_token".to_string()));
        }

        fn pending_download_count(&self) -> usize {
            self.downloads.borrow().len()
        }

        fn download_request(&self, index: usize) -> PermissionHttpRequest {
            self.downloads.borrow()[index].0.clone()
        }

        /// `SimulateResponseForPendingRequest` and `AddResponse`: answers the
        /// download at `index`. An HTTP error status is a `None` body.
        fn respond(&self, index: usize, status: u16, body: &str) {
            let (_, callback) = self.downloads.borrow_mut().remove(index);
            callback((status < 400).then(|| body.to_string()));
        }

        fn run_posted_tasks(&self) {
            let tasks: Vec<_> = self.posted_tasks.borrow_mut().drain(..).collect();
            for task in tasks {
                task();
            }
        }
    }

    impl ActorLoginPermissionTransport for FakeTransport {
        fn now(&self) -> Time {
            now()
        }

        fn post_task(&self, task: Box<dyn FnOnce()>) {
            self.posted_tasks.borrow_mut().push(task);
        }

        fn fetch_access_token(&self, callback: Box<dyn FnOnce(Result<String, ()>)>) {
            self.token_requests.borrow_mut().push(callback);
        }

        fn oauth2_chrome_client_id(&self) -> String {
            "developer_key".to_string()
        }

        fn download_to_string(
            &self,
            request: &PermissionHttpRequest,
            callback: Box<dyn FnOnce(Option<String>)>,
        ) {
            self.downloads
                .borrow_mut()
                .push((request.clone(), callback));
        }

        fn cancel_in_flight_requests(&self) {
            self.cancel_count.set(self.cancel_count.get() + 1);
            let token_requests = std::mem::take(&mut *self.token_requests.borrow_mut());
            let downloads = std::mem::take(&mut *self.downloads.borrow_mut());
            drop(token_requests);
            drop(downloads);
        }
    }

    /// A `base::test::TestFuture`: the callback stores the value.
    #[allow(clippy::type_complexity)]
    fn future<T: 'static>() -> (Rc<RefCell<Option<T>>>, Box<dyn FnOnce(T)>) {
        let cell = Rc::new(RefCell::new(None));
        let sink = cell.clone();
        (
            cell,
            Box::new(move |value| *sink.borrow_mut() = Some(value)),
        )
    }

    struct Fixture {
        transport: Rc<FakeTransport>,
        service: ActorLoginPermissionServiceImpl,
    }

    fn fixture() -> Fixture {
        let transport = Rc::new(FakeTransport::new());
        let service = ActorLoginPermissionServiceImpl::new(transport.clone());
        Fixture { transport, service }
    }

    fn header<'a>(request: &'a PermissionHttpRequest, name: &str) -> Option<&'a str> {
        request
            .headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    fn assert_list_request(request: &PermissionHttpRequest) {
        assert_eq!(request.url.spec(), TEST_LIST_URL.as_bytes());
        assert_eq!(request.method, "POST");
        assert!(request.omit_credentials);
        assert_eq!(
            header(request, "Authorization"),
            Some("Bearer access_token")
        );
    }

    #[test]
    fn list_all_permissions_sends_correct_request() {
        let mut f = fixture();
        let (_, callback) = future();
        f.service.list_all_permissions(callback);
        f.transport.issue_access_token();

        assert_eq!(f.transport.pending_download_count(), 1);
        let request = f.transport.download_request(0);
        assert_list_request(&request);
        assert_eq!(
            Value::from_json(&request.body),
            Some(with_timestamp(
                r#"{
                  "filters": [{"agent": {"type": "AGENT_TYPE_GEMINI_IN_CHROME"}}],
                  "minReadTimestamp": "TIMESTAMP"
                }"#
            ))
        );
    }

    #[test]
    fn list_all_permissions_returns_empty() {
        let mut f = fixture();
        let (result, callback) = future();
        f.service.list_all_permissions(callback);
        f.transport.issue_access_token();

        f.transport.respond(0, 200, "{}");

        assert!(result.borrow().as_ref().is_some_and(|v| v.is_empty()));
    }

    #[test]
    fn list_permissions_single_origin_sends_correct_request() {
        let mut f = fixture();
        let (_, callback) = future();
        f.service
            .list_permissions_for_embedder_origin(&origin("https://embedder.com"), callback);
        f.transport.issue_access_token();

        assert_eq!(f.transport.pending_download_count(), 1);
        let request = f.transport.download_request(0);
        assert_list_request(&request);
        assert_eq!(
            Value::from_json(&request.body),
            Some(with_timestamp(
                r#"{
                  "filters": [{
                    "agent": {"type": "AGENT_TYPE_GEMINI_IN_CHROME"},
                    "federatedCredentialPermissionFilter": {
                      "matchAffiliatedRequesterOrigins": true,
                      "rpEmbedderOrigin": "https://embedder.com"
                    }
                  }],
                  "minReadTimestamp": "TIMESTAMP"
                }"#
            ))
        );
    }

    #[test]
    fn list_permissions_sends_correct_request() {
        let mut f = fixture();
        let (_, callback) = future();
        let origins = vec![
            FederatedOrigins {
                embedder_origin: origin("https://embedder1.com"),
                requester_origin: origin("https://requester1.com"),
            },
            FederatedOrigins {
                embedder_origin: origin("https://embedder2.com"),
                requester_origin: origin("https://requester2.com"),
            },
        ];
        f.service.list_permissions(&origins, callback);
        f.transport.issue_access_token();

        assert_eq!(f.transport.pending_download_count(), 1);
        let request = f.transport.download_request(0);
        assert_list_request(&request);
        assert_eq!(
            Value::from_json(&request.body),
            Some(with_timestamp(
                r#"{
                  "filters": [
                    {
                      "agent": {"type": "AGENT_TYPE_GEMINI_IN_CHROME"},
                      "federatedCredentialPermissionFilter": {
                        "matchAffiliatedRequesterOrigins": true,
                        "rpEmbedderOrigin": "https://embedder1.com",
                        "rpRequesterOrigin": "https://requester1.com"
                      }
                    },
                    {
                      "agent": {"type": "AGENT_TYPE_GEMINI_IN_CHROME"},
                      "federatedCredentialPermissionFilter": {
                        "matchAffiliatedRequesterOrigins": true,
                        "rpEmbedderOrigin": "https://embedder2.com",
                        "rpRequesterOrigin": "https://requester2.com"
                      }
                    }
                  ],
                  "minReadTimestamp": "TIMESTAMP"
                }"#
            ))
        );
    }

    #[test]
    fn list_all_permissions_returns_permissions() {
        let mut f = fixture();
        let (result, callback) = future();
        f.service.list_all_permissions(callback);
        f.transport.issue_access_token();

        f.transport.respond(
            0,
            200,
            r#"{
              "permissions": [
                {
                  "federatedCredentialPermission": {
                    "idpOrigin": "https://idp.com",
                    "rpEmbedderOrigin": "https://embedder.com",
                    "rpRequesterOrigin": "https://requester.com",
                    "chosenAccountId": "account123",
                    "chosenAccountEmail": "user@idp.com",
                    "affiliatedRequesterOrigins": [
                      "https://aff1.com",
                      "https://aff2.com"
                    ]
                  }
                },
                {
                  "federatedCredentialPermission": {
                    "idpOrigin": "https://idp2.com"
                  }
                },
                {
                  "otherType": {}
                }
              ]
            }"#,
        );

        let permissions = result.take().expect("the result is ready");
        assert_eq!(permissions.len(), 2);
        assert_eq!(permissions[0].idp_origin, origin("https://idp.com"));
        assert_eq!(
            permissions[0].rp_embedder_origin,
            origin("https://embedder.com")
        );
        assert_eq!(
            permissions[0].rp_requester_origin,
            origin("https://requester.com")
        );
        assert_eq!(permissions[0].chosen_account_id, "account123");
        assert_eq!(permissions[0].chosen_account_email, "user@idp.com");
        assert_eq!(
            permissions[0].affiliated_requester_origins,
            vec![
                "https://aff1.com".to_string(),
                "https://aff2.com".to_string()
            ]
        );
        assert_eq!(permissions[1].idp_origin, origin("https://idp2.com"));
        assert!(permissions[1].rp_embedder_origin.opaque());
    }

    #[test]
    fn list_all_permissions_handles_network_error() {
        let mut f = fixture();
        let (result, callback) = future();
        f.service.list_all_permissions(callback);
        f.transport.issue_access_token();

        f.transport.respond(0, 500, "");

        assert!(result.borrow().as_ref().is_some_and(|v| v.is_empty()));
    }

    #[test]
    fn list_all_permissions_handles_invalid_json() {
        let mut f = fixture();
        let (result, callback) = future();
        f.service.list_all_permissions(callback);
        f.transport.issue_access_token();

        f.transport.respond(0, 200, "{ invalid json");

        assert!(result.borrow().as_ref().is_some_and(|v| v.is_empty()));
    }

    #[test]
    fn list_all_permissions_handles_multiple_requests() {
        let mut f = fixture();
        let (result1, callback1) = future();
        let (result2, callback2) = future();
        f.service.list_all_permissions(callback1);
        f.service.list_all_permissions(callback2);
        f.transport.issue_access_token();
        f.transport.issue_access_token();
        assert_eq!(f.transport.pending_download_count(), 2);

        f.transport.respond(
            0,
            200,
            r#"{"permissions": [{"federatedCredentialPermission": {"idpOrigin": "https://idp1.com"}}]}"#,
        );
        f.transport.respond(
            0,
            200,
            r#"{"permissions": [
              {"federatedCredentialPermission": {"idpOrigin": "https://idp2.com"}},
              {"federatedCredentialPermission": {"idpOrigin": "https://idp3.com"}}
            ]}"#,
        );

        let permissions1 = result1.take().expect("the first result is ready");
        assert_eq!(permissions1.len(), 1);
        assert_eq!(permissions1[0].idp_origin, origin("https://idp1.com"));
        let permissions2 = result2.take().expect("the second result is ready");
        assert_eq!(permissions2.len(), 2);
        assert_eq!(permissions2[0].idp_origin, origin("https://idp2.com"));
        assert_eq!(permissions2[1].idp_origin, origin("https://idp3.com"));
    }

    #[test]
    fn delete_permission_with_display_name_sends_correct_request() {
        let mut f = fixture();
        let (_, callback) = future();
        f.service
            .delete_permission(&origin("https://embedder.com"), "user@idp.com", callback);
        f.transport.issue_access_token();

        assert_eq!(f.transport.pending_download_count(), 1);
        let request = f.transport.download_request(0);
        assert_eq!(request.url.spec(), TEST_DELETE_URL.as_bytes());
        assert_eq!(request.method, "POST");
        assert!(request.omit_credentials);
        assert_eq!(
            Value::from_json(&request.body),
            Some(parse(
                r#"{
                  "filter": [{
                    "agent": {"type": "AGENT_TYPE_GEMINI_IN_CHROME"},
                    "federatedCredentialPermissionFilter": {
                      "matchAffiliatedRequesterOrigins": true,
                      "rpEmbedderOrigin": "https://embedder.com",
                      "chosenAccountEmail": "user@idp.com"
                    }
                  }]
                }"#
            ))
        );
    }

    #[test]
    fn delete_permission_returns_true_on_success() {
        let mut f = fixture();
        let (result, callback) = future();
        f.service
            .delete_permission(&origin("https://embedder.com"), "username", callback);
        f.transport.issue_access_token();

        f.transport.respond(0, 200, "{}");

        assert_eq!(result.take(), Some(true));
    }

    #[test]
    fn delete_permission_returns_false_on_error() {
        let mut f = fixture();
        let (result, callback) = future();
        f.service
            .delete_permission(&origin("https://embedder.com"), "username", callback);
        f.transport.issue_access_token();

        f.transport.respond(0, 500, "");

        assert_eq!(result.take(), Some(false));
    }

    #[test]
    fn grant_permission_sends_correct_request() {
        let mut f = fixture();
        let (_, callback) = future();
        f.service
            .grant_permission(&create_valid_permission(), callback);
        f.transport.issue_access_token();

        assert_eq!(f.transport.pending_download_count(), 1);
        let request = f.transport.download_request(0);
        assert_eq!(request.url.spec(), TEST_UPDATE_URL.as_bytes());
        assert_eq!(request.method, "POST");
        assert!(request.omit_credentials);
        assert_eq!(
            Value::from_json(&request.body),
            Some(parse(
                r#"{
                  "federatedCredentialPermission": {
                    "chosenAccountId": "account123",
                    "idpOrigin": "https://idp.com",
                    "rpEmbedderOrigin": "https://embedder.com",
                    "rpRequesterOrigin": "https://requester.com",
                    "chosenAccountEmail": "user@idp.com"
                  },
                  "agent": {"type": "AGENT_TYPE_GEMINI_IN_CHROME"}
                }"#
            ))
        );
    }

    #[test]
    fn grant_permission_returns_true_on_success() {
        let mut f = fixture();
        let (result, callback) = future();
        f.service
            .grant_permission(&create_valid_permission(), callback);
        f.transport.issue_access_token();

        f.transport.respond(0, 200, "{}");

        assert_eq!(result.take(), Some(true));
    }

    #[test]
    fn grant_permission_returns_false_on_error() {
        let mut f = fixture();
        let (result, callback) = future();
        f.service
            .grant_permission(&create_valid_permission(), callback);
        f.transport.issue_access_token();

        f.transport.respond(0, 500, "");

        assert_eq!(result.take(), Some(false));
    }

    #[test]
    fn destroy_service_with_pending_list_permissions_and_null_identity_manager() {
        let transport = Rc::new(FakeTransport::new());
        let mut service =
            ActorLoginPermissionServiceImpl::new_with_null_identity_manager(transport.clone());
        let (result, callback) = future();
        service.list_all_permissions(callback);
        drop(service);

        transport.run_posted_tasks();

        assert!(result.borrow().as_ref().is_some_and(|v| v.is_empty()));
        assert_eq!(transport.pending_download_count(), 0);
    }

    #[test]
    fn destroy_service_with_pending_delete_permission_and_null_identity_manager() {
        let transport = Rc::new(FakeTransport::new());
        let mut service =
            ActorLoginPermissionServiceImpl::new_with_null_identity_manager(transport.clone());
        let (result, callback) = future();
        service.delete_permission(&origin("https://embedder.com"), "username", callback);
        drop(service);

        transport.run_posted_tasks();

        assert_eq!(result.take(), Some(false));
    }

    #[test]
    fn destroy_service_with_pending_grant_permission_and_null_identity_manager() {
        let transport = Rc::new(FakeTransport::new());
        let mut service =
            ActorLoginPermissionServiceImpl::new_with_null_identity_manager(transport.clone());
        let (result, callback) = future();
        service.grant_permission(&create_valid_permission(), callback);
        drop(service);

        transport.run_posted_tasks();

        assert_eq!(result.take(), Some(false));
    }

    #[test]
    fn shutdown_cancels_in_flight_request_and_drops_identity_manager() {
        let mut f = fixture();
        let (in_flight, callback) = future();
        f.service.list_all_permissions(callback);
        f.transport.issue_access_token();
        assert_eq!(f.transport.pending_download_count(), 1);

        f.service.shutdown();
        assert_eq!(f.transport.pending_download_count(), 0);
        assert!(in_flight.borrow().is_none());

        // Requests started after `shutdown()` complete with empty results,
        // without a network request.
        let (post_shutdown, callback) = future();
        f.service.list_all_permissions(callback);
        f.transport.run_posted_tasks();
        assert!(post_shutdown
            .borrow()
            .as_ref()
            .is_some_and(|v| v.is_empty()));
        assert_eq!(f.transport.pending_download_count(), 0);
        assert!(in_flight.borrow().is_none());
    }
}
