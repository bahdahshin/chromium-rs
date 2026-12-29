// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/remote_actor/remote_actor_credential_permission_client.{h,cc}`.
//!
//! The client asks the Agentic Permission Service (APS) to grant an agent
//! access to the saved passwords of a web origin.
//!
//! The C++ class sends the request through `IdentityManager` and
//! `SharedURLLoaderFactory`. Those are the [`RemoteActorTransport`] of
//! `remote_actor_request_helper`, which the embedder gives to the client.
//!
//! Differences from the C++:
//! - The client owns its transport. A `None` transport is the null identity
//!   manager of the C++: the request fails.
//! - The C++ posts the failure of an invalid permission to the task runner. Here
//!   the callback runs before `grant_password_permission` returns.
//! - The request is kept in `pending_requests` only while `start` runs, since
//!   the transport answers inside `start`. C++ deletes it in a later task.
//!   `RemoteActorRequest*` is a request id here, because a Rust reference
//!   cannot be kept into the vector.
//! - The command line of the process is read from the arguments of the
//!   process when the client is made. [`set_command_line`] replaces it, which
//!   tests use in place of `base::CommandLine::ForCurrentProcess()`.

use std::collections::BTreeMap;

use crate::remote_actor_config::{get_remote_actor_config, RemoteActorNameId, RemoteActorStrings};
use chromium_base::command_line::CommandLine;
use chromium_base::value::{Dict, Value};
use components_password_manager_s3::remote_actor_credential_sharing_policy::RemoteActorType;
use components_password_manager_s3::remote_actor_switches::K_AGENT_PERMISSION_SERVICE_ENDPOINT;
use components_password_manager_s5::password_manager_metrics_util::time_callback;
use components_password_manager_s7::remote_actor_request_helper::{
    CompletionCallback, RemoteActorRequest, RemoteActorTransport,
};
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use url_parse_s1::{gurl, Url};
use url_s3::origin::Origin;

/// `kAgenticPermissionServiceUrlBase`.
const AGENTIC_PERMISSION_SERVICE_URL_BASE: &str = "https://agenticpermission.pa.googleapis.com/";

/// The histogram of the latency of the permission request.
const PERMISSION_SERVICE_LATENCY_HISTOGRAM: &str =
    "PasswordManager.RemoteActorCredentialSharing.PermissionService.Latency";

/// `RemoteActorCredentialPermissionClient::PasswordPermission`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PasswordPermission {
    /// The ID of the task.
    pub task_id: String,
    /// The web origin of the target site.
    pub web_origin: String,
    /// The hash of the password client tag. It is not sent yet: the permission
    /// covers all affiliated passwords.
    pub password_client_tag_hash: String,
    /// Optional override for the actor's OAuth client ID. If empty, falls back
    /// to the default Gemini OAuth client ID of the remote actor config.
    pub actor_oauth_client_id: String,
    /// Optional override for the task ID namespace. Must be positive if set.
    /// If `None`, falls back to the default Gemini task namespace ID.
    pub task_namespace_id: Option<i32>,
}

/// `RemoteActorCredentialPermissionClient::GrantPasswordPermissionCallback`.
pub type GrantPasswordPermissionCallback = Box<dyn FnOnce(bool)>;

/// The `RemoteActorRequest*` of the C++ code: an ID of a request in
/// `pending_requests`.
pub type RequestId = u64;

/// Names are not needed for the permission request: the default config is
/// read for its OAuth client ID and task namespace ID only.
struct NoStrings;

impl RemoteActorStrings for NoStrings {
    fn get_string_utf16(&self, _id: RemoteActorNameId) -> Vec<u16> {
        Vec::new()
    }
}

/// `RemoteActorCredentialPermissionClient`.
pub struct RemoteActorCredentialPermissionClient {
    transport: Option<Box<dyn RemoteActorTransport>>,
    command_line: CommandLine,
    pending_requests: Vec<(RequestId, RemoteActorRequest)>,
    next_request_id: RequestId,
}

impl RemoteActorCredentialPermissionClient {
    /// `RemoteActorCredentialPermissionClient(identity_manager, url_loader_factory)`.
    /// `transport` is `None` where the C++ has a null identity manager.
    pub fn new(transport: Option<Box<dyn RemoteActorTransport>>) -> Self {
        Self {
            transport,
            command_line: CommandLine::from_argv(
                std::env::args()
                    .collect::<Vec<_>>()
                    .iter()
                    .map(String::as_str),
            ),
            pending_requests: Vec::new(),
            next_request_id: 0,
        }
    }

    /// Replaces the command line that the endpoint switch is read from.
    pub fn set_command_line(&mut self, command_line: CommandLine) {
        self.command_line = command_line;
    }

    /// Grants permission to the remote actor agent to access the credential
    /// identified by `password_client_tag_hash` for `web_origin`. `callback`
    /// gets whether the permission was granted.
    pub fn grant_password_permission(
        &mut self,
        permission: &PasswordPermission,
        callback: GrantPasswordPermissionCallback,
    ) {
        let mut oauth_client_id = permission.actor_oauth_client_id.clone();
        let mut task_namespace_id = permission.task_namespace_id;
        if oauth_client_id.is_empty() || task_namespace_id.is_none() {
            let default_config = get_remote_actor_config(RemoteActorType::Gemini, &NoStrings);
            if oauth_client_id.is_empty() {
                oauth_client_id = default_config.oauth_client_id;
            }
            if task_namespace_id.is_none() {
                task_namespace_id = Some(default_config.task_namespace_id);
            }
        }
        let origin = Origin::create(&Url::default(), &gurl(&permission.web_origin));
        let namespace_id = match task_namespace_id {
            Some(id) if id > 0 => id,
            _ => {
                callback(false);
                return;
            }
        };
        if permission.task_id.is_empty() || oauth_client_id.is_empty() || origin.opaque() {
            callback(false);
            return;
        }

        let url = gurl(&format!(
            "{}v1/permissions:update?allow_missing=true",
            self.endpoint_url_base()
        ));
        let post_data =
            create_grant_password_request_body(permission, &oauth_client_id, namespace_id);

        let recorded_callback = time_callback(PERMISSION_SERVICE_LATENCY_HISTOGRAM, callback);
        let completion: CompletionCallback =
            Box::new(move |_request: &RemoteActorRequest, success: bool| {
                recorded_callback(success)
            });
        let request = RemoteActorRequest::new(
            url,
            "POST",
            &post_data,
            OAuthConsumerId::ActorLoginPermissionService,
            completion,
        );
        let request_id = self.next_request_id;
        self.next_request_id += 1;
        self.start_request(request_id, request);
    }

    /// Adds `request` to the pending requests, and starts it.
    pub fn start_request(&mut self, request_id: RequestId, request: RemoteActorRequest) {
        self.pending_requests.push((request_id, request));
        let index = self.pending_requests.len() - 1;
        let mut transport = self.transport.take();
        if let Some((_, pending)) = self.pending_requests.get_mut(index) {
            match transport.as_deref_mut() {
                Some(transport) => pending.start(Some(transport)),
                None => pending.start(None),
            }
        }
        self.transport = transport;
        // The transport answers inside `start`, so the request is complete here.
        self.delete_request(request_id);
    }

    /// Runs `callback` with `success` after the request `request_id` completed,
    /// and removes that request.
    pub fn on_request_completed(
        &mut self,
        callback: Box<dyn FnOnce(bool)>,
        request_id: RequestId,
        success: bool,
    ) {
        self.delete_request(request_id);
        callback(success);
    }

    /// Removes the pending request `request_id`, if it is there.
    pub fn delete_request(&mut self, request_id: RequestId) {
        self.pending_requests.retain(|(id, _)| *id != request_id);
    }

    /// The number of requests that are pending.
    pub fn pending_request_count(&self) -> usize {
        self.pending_requests.len()
    }

    /// `GetEndpointUrlBase()`: the value of the endpoint switch if it is
    /// given. A value that is not ASCII is an empty value, as in C++.
    fn endpoint_url_base(&self) -> String {
        if self
            .command_line
            .has_switch(K_AGENT_PERMISSION_SERVICE_ENDPOINT)
        {
            let value = self
                .command_line
                .switch_value(K_AGENT_PERMISSION_SERVICE_ENDPOINT);
            return if value.is_ascii() {
                value.to_owned()
            } else {
                String::new()
            };
        }
        AGENTIC_PERMISSION_SERVICE_URL_BASE.to_owned()
    }
}

/// `CreateGrantPasswordRequestBody`: the JSON body of the permission request.
fn create_grant_password_request_body(
    permission: &PasswordPermission,
    oauth_client_id: &str,
    task_namespace_id: i32,
) -> String {
    let mut agent_dict = Dict::new();
    agent_dict.insert(
        "type".to_owned(),
        Value::String("AGENT_TYPE_PERSONAL_ASSISTANT".to_owned()),
    );
    agent_dict.insert(
        "agentOauthClientId".to_owned(),
        Value::String(oauth_client_id.to_owned()),
    );

    let mut task_id_dict = Dict::new();
    task_id_dict.insert("namespaceId".to_owned(), Value::Int(task_namespace_id));
    task_id_dict.insert("id".to_owned(), Value::String(permission.task_id.clone()));

    let mut task_constraint_dict = Dict::new();
    task_constraint_dict.insert("taskId".to_owned(), Value::Dict(task_id_dict));

    let mut delegation_context_dict = Dict::new();
    delegation_context_dict.insert(
        "taskConstraint".to_owned(),
        Value::Dict(task_constraint_dict),
    );

    // The permission covers all affiliated passwords of the origin. The
    // password client tag hash is not sent.
    let mut saved_password_access_dict = Dict::new();
    saved_password_access_dict.insert(
        "webOrigin".to_owned(),
        Value::String(permission.web_origin.clone()),
    );
    saved_password_access_dict.insert("allAffiliatedPasswords".to_owned(), Value::Bool(true));

    let saved_password_access_list = vec![Value::Dict(saved_password_access_dict)];

    let mut saved_passwords_dict = Dict::new();
    saved_passwords_dict.insert(
        "savedPasswordAccess".to_owned(),
        Value::List(saved_password_access_list),
    );

    let mut request_dict: BTreeMap<String, Value> = BTreeMap::new();
    request_dict.insert("agent".to_owned(), Value::Dict(agent_dict));
    request_dict.insert(
        "delegationContext".to_owned(),
        Value::Dict(delegation_context_dict),
    );
    request_dict.insert(
        "savedPasswords".to_owned(),
        Value::Dict(saved_passwords_dict),
    );

    Value::Dict(request_dict).to_json()
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use chromium_base::feature::FeatureList;
    use components_password_manager_s3::remote_actor_features::{
        set_feature_list, REMOTE_ACTOR_CREDENTIAL_SHARING,
    };
    use components_password_manager_s5::password_manager_metrics_util::histograms;
    use components_password_manager_s7::remote_actor_request_helper::{
        HttpRequest, LoaderResponse, HTTP_OK, NET_OK,
    };
    use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;

    use super::*;

    /// What the fake transport was asked, and what it answers.
    #[derive(Default)]
    struct FakeState {
        token_error: Option<GoogleServiceAuthError>,
        token: String,
        response: Option<LoaderResponse>,
        token_fetches: Vec<OAuthConsumerId>,
        sent: Vec<(HttpRequest, u32, bool)>,
    }

    /// A transport that answers from `FakeState`.
    struct FakeTransport {
        state: Rc<RefCell<FakeState>>,
    }

    impl RemoteActorTransport for FakeTransport {
        fn fetch_access_token(
            &mut self,
            consumer_id: OAuthConsumerId,
        ) -> (GoogleServiceAuthError, String) {
            let mut state = self.state.borrow_mut();
            state.token_fetches.push(consumer_id);
            match &state.token_error {
                Some(error) => (error.clone(), String::new()),
                None => (
                    GoogleServiceAuthError::auth_error_none(),
                    state.token.clone(),
                ),
            }
        }

        fn oauth2_chrome_client_id(&self) -> String {
            "chrome-client-id".to_owned()
        }

        fn send(
            &mut self,
            request: &HttpRequest,
            max_retries: u32,
            retry_on_5xx: bool,
        ) -> LoaderResponse {
            let mut state = self.state.borrow_mut();
            state
                .sent
                .push((request.clone(), max_retries, retry_on_5xx));
            state.response.unwrap_or(LoaderResponse {
                net_error: NET_OK,
                response_code: Some(HTTP_OK),
            })
        }
    }

    /// The fixture of the C++ test: a client with a fake transport that
    /// answers with the token "token".
    fn make_client(state: Rc<RefCell<FakeState>>) -> RemoteActorCredentialPermissionClient {
        RemoteActorCredentialPermissionClient::new(Some(Box::new(FakeTransport { state })))
    }

    fn new_state(token_error: Option<GoogleServiceAuthError>) -> Rc<RefCell<FakeState>> {
        Rc::new(RefCell::new(FakeState {
            token_error,
            token: "token".to_owned(),
            response: None,
            ..FakeState::default()
        }))
    }

    fn permission() -> PasswordPermission {
        PasswordPermission {
            task_id: "test_task_id".to_owned(),
            web_origin: "https://nike.com".to_owned(),
            password_client_tag_hash: "tag_hash".to_owned(),
            ..PasswordPermission::default()
        }
    }

    /// Runs `grant_password_permission` and returns the result of the callback
    /// (`None` if the callback did not run).
    fn grant(
        client: &mut RemoteActorCredentialPermissionClient,
        permission: &PasswordPermission,
    ) -> Rc<Cell<Option<bool>>> {
        let result = Rc::new(Cell::new(None));
        let sink = Rc::clone(&result);
        client.grant_password_permission(
            permission,
            Box::new(move |success| sink.set(Some(success))),
        );
        result
    }

    fn set_feature_with_config_json(config_json: &str) {
        let mut list = FeatureList::default();
        list.set_enabled(&REMOTE_ACTOR_CREDENTIAL_SHARING, true);
        list.set_param(
            &REMOTE_ACTOR_CREDENTIAL_SHARING,
            "gemini_config_json",
            config_json,
        );
        set_feature_list(list);
    }

    fn body_of(request: &HttpRequest) -> Dict {
        let upload = request.upload.as_ref().expect("an upload body");
        let value = Value::from_json(&upload.data).expect("the body is JSON");
        value.as_dict().expect("the body is a dictionary").clone()
    }

    fn dict_at<'a>(dict: &'a Dict, key: &str) -> &'a Dict {
        dict.get(key)
            .and_then(Value::as_dict)
            .expect("a dictionary")
    }

    #[test]
    fn grant_password_permission_success() {
        set_feature_list(FeatureList::default());
        let state = new_state(None);
        let mut client = make_client(Rc::clone(&state));

        let result = grant(&mut client, &permission());

        assert_eq!(result.get(), Some(true));
        let state = state.borrow();
        assert_eq!(state.sent.len(), 1);
        let (request, max_retries, retry_on_5xx) = &state.sent[0];
        assert_eq!(request.method, "POST");
        assert_eq!(
            request.url.spec(),
            "https://agenticpermission.pa.googleapis.com/v1/permissions:update?allow_missing=true"
                .as_bytes()
        );
        assert_eq!((*max_retries, *retry_on_5xx), (1, true));

        let body = body_of(request);
        let agent = dict_at(&body, "agent");
        assert_eq!(
            agent.get("type"),
            Some(&Value::String("AGENT_TYPE_PERSONAL_ASSISTANT".into()))
        );
        assert_eq!(
            agent.get("agentOauthClientId"),
            Some(&Value::String(
                "320695880279-gnq6the97ga85scn208u5jctnk82qelk.apps.googleusercontent.com".into()
            ))
        );

        let task_id = dict_at(
            dict_at(dict_at(&body, "delegationContext"), "taskConstraint"),
            "taskId",
        );
        assert_eq!(task_id.get("namespaceId"), Some(&Value::Int(30)));
        assert_eq!(
            task_id.get("id"),
            Some(&Value::String("test_task_id".into()))
        );

        let saved = dict_at(&body, "savedPasswords");
        let access = saved
            .get("savedPasswordAccess")
            .and_then(Value::as_list)
            .expect("a list");
        assert_eq!(access.len(), 1);
        let access = access[0].as_dict().expect("a dictionary");
        assert_eq!(
            access.get("webOrigin"),
            Some(&Value::String("https://nike.com".into()))
        );
        assert_eq!(
            access.get("allAffiliatedPasswords"),
            Some(&Value::Bool(true))
        );

        assert_eq!(histograms().total(PERMISSION_SERVICE_LATENCY_HISTOGRAM), 1);
        assert_eq!(
            state.token_fetches,
            vec![OAuthConsumerId::ActorLoginPermissionService]
        );
    }

    #[test]
    fn grant_password_permission_with_gemini_config_json_overrides() {
        set_feature_with_config_json(
            r#"{
          "oauth_client_id": "custom_gemini_oauth_client_id",
          "task_namespace_id": 99
        }"#,
        );
        let state = new_state(None);
        let mut client = make_client(Rc::clone(&state));

        let result = grant(&mut client, &permission());

        assert_eq!(result.get(), Some(true));
        let state = state.borrow();
        let body = body_of(&state.sent[0].0);
        assert_eq!(
            dict_at(&body, "agent").get("agentOauthClientId"),
            Some(&Value::String("custom_gemini_oauth_client_id".into()))
        );
        assert_eq!(
            dict_at(
                dict_at(dict_at(&body, "delegationContext"), "taskConstraint"),
                "taskId"
            )
            .get("namespaceId"),
            Some(&Value::Int(99))
        );
        set_feature_list(FeatureList::default());
    }

    #[test]
    fn grant_password_permission_with_switch_override() {
        set_feature_list(FeatureList::default());
        let state = new_state(None);
        let mut client = make_client(Rc::clone(&state));
        client.set_command_line(CommandLine::from_argv([
            "chrome",
            "--agent-permission-service-endpoint=https://custom-aps.com/",
        ]));

        let result = grant(&mut client, &permission());

        assert_eq!(result.get(), Some(true));
        let state = state.borrow();
        assert_eq!(state.sent.len(), 1);
        assert_eq!(state.sent[0].0.method, "POST");
        assert_eq!(
            state.sent[0].0.url.spec(),
            "https://custom-aps.com/v1/permissions:update?allow_missing=true".as_bytes()
        );
    }

    #[test]
    fn grant_password_permission_access_token_fetch_failure() {
        set_feature_list(FeatureList::default());
        let state = new_state(Some(GoogleServiceAuthError::from_service_unavailable("")));
        let mut client = make_client(Rc::clone(&state));

        let result = grant(&mut client, &permission());

        assert_eq!(result.get(), Some(false));
        assert!(state.borrow().sent.is_empty());
    }

    #[test]
    fn grant_password_permission_http_error() {
        set_feature_list(FeatureList::default());
        let state = new_state(None);
        state.borrow_mut().response = Some(LoaderResponse {
            net_error: NET_OK,
            response_code: Some(400),
        });
        let mut client = make_client(Rc::clone(&state));

        let result = grant(&mut client, &permission());

        assert_eq!(result.get(), Some(false));
        assert_eq!(state.borrow().sent.len(), 1);
    }

    #[test]
    fn grant_password_permission_opaque_web_origin() {
        set_feature_list(FeatureList::default());
        let state = new_state(None);
        let mut client = make_client(Rc::clone(&state));
        let mut opaque = permission();
        opaque.web_origin = String::new();

        let result = grant(&mut client, &opaque);

        assert_eq!(result.get(), Some(false));
        assert!(state.borrow().sent.is_empty());
    }

    #[test]
    fn grant_password_permission_empty_task_id() {
        set_feature_list(FeatureList::default());
        let state = new_state(None);
        let mut client = make_client(Rc::clone(&state));
        let mut empty_task = permission();
        empty_task.task_id = String::new();

        let result = grant(&mut client, &empty_task);

        assert_eq!(result.get(), Some(false));
        assert!(state.borrow().sent.is_empty());
    }

    #[test]
    fn grant_password_permission_with_explicit_agent_params() {
        set_feature_list(FeatureList::default());
        let state = new_state(None);
        let mut client = make_client(Rc::clone(&state));
        let mut explicit = permission();
        explicit.task_id = "glic_task_id".to_owned();
        explicit.actor_oauth_client_id = "test_agent_client_id".to_owned();
        explicit.task_namespace_id = Some(41);

        let result = grant(&mut client, &explicit);

        assert_eq!(result.get(), Some(true));
        let state = state.borrow();
        let body = body_of(&state.sent[0].0);
        assert_eq!(
            dict_at(&body, "agent").get("agentOauthClientId"),
            Some(&Value::String("test_agent_client_id".into()))
        );
        let task_id = dict_at(
            dict_at(dict_at(&body, "delegationContext"), "taskConstraint"),
            "taskId",
        );
        assert_eq!(task_id.get("namespaceId"), Some(&Value::Int(41)));
        assert_eq!(
            task_id.get("id"),
            Some(&Value::String("glic_task_id".into()))
        );
    }

    #[test]
    fn grant_password_permission_non_positive_task_namespace_id() {
        set_feature_list(FeatureList::default());
        let state = new_state(None);
        let mut client = make_client(Rc::clone(&state));
        let mut zero_namespace = permission();
        zero_namespace.task_namespace_id = Some(0);

        let result = grant(&mut client, &zero_namespace);

        assert_eq!(result.get(), Some(false));
        assert!(state.borrow().sent.is_empty());
    }

    #[test]
    fn null_transport_fails_the_request() {
        set_feature_list(FeatureList::default());
        let mut client = RemoteActorCredentialPermissionClient::new(None);

        let result = grant(&mut client, &permission());

        assert_eq!(result.get(), Some(false));
        assert_eq!(client.pending_request_count(), 0);
    }
}
