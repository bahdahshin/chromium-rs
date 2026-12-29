// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/remote_actor/remote_actor_credential_sharing_service_impl.h`
//! and `.cc`.
//!
//! The C++ class takes an `IdentityManager` and a `SharedURLLoaderFactory`.
//! Here the two clients take [`RemoteActorTransport`]s instead, which send the
//! requests with the access tokens. The C++ posted task (the callback of an
//! invalid request) runs on the [`TaskQueue`] of this service, and the
//! callbacks of the store client run when
//! [`RemoteActorCredentialSharingServiceImpl::run_until_idle`] is called.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::Clock;
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_password_manager_s10::remote_actor_credential_store_client::{
    get_endpoint_url_base, PasswordClientTagHasher, RemoteActorCredentialStoreClient,
};
use components_password_manager_s11::remote_actor_credential_permission_client::{
    PasswordPermission, RemoteActorCredentialPermissionClient,
};
use components_password_manager_s7::remote_actor_credential_sharing_service::{
    RemoteActorCredentialSharingService, ShareParameters, SharePasswordCallback,
};
use components_password_manager_s7::remote_actor_request_helper::RemoteActorTransport;
use components_sync_base_2::DataType;
use components_sync_s1::base::client_tag_hash::ClientTagHash;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;

/// The histogram of the reasons why a sharing failed.
pub const SHARING_FAILURE_REASON_HISTOGRAM: &str =
    "PasswordManager.RemoteActorCredentialSharing.SharingFailureReason";

/// `RemoteActorCredentialSharingFailureReason`. The values are persisted to
/// logs, so they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
pub enum RemoteActorCredentialSharingFailureReason {
    /// The parameters of the request are not valid.
    InvalidParameters = 0,
    /// The upload of the credential to Passbox failed.
    PassboxUploadFailed = 1,
    /// The permission grant in the Agentic Permission Service failed.
    PermissionGrantFailed = 2,
}

/// `kMaxValue`.
pub const MAX_VALUE: RemoteActorCredentialSharingFailureReason =
    RemoteActorCredentialSharingFailureReason::PermissionGrantFailed;

/// `LogSharingFailureReason`.
fn log_sharing_failure_reason(
    histograms: &Histograms,
    failure_reason: RemoteActorCredentialSharingFailureReason,
) {
    histograms.record(SHARING_FAILURE_REASON_HISTOGRAM, failure_reason as i64);
}

/// The client tag hash of a credential, from the obsolete primitives of the
/// embedder: `ClientTagHash::FromUnhashed(PASSWORDS, client_tag)`.
struct SharedTagHasher {
    primitives: Rc<dyn ObsoletePrimitives>,
}

impl PasswordClientTagHasher for SharedTagHasher {
    fn password_client_tag_hash(&self, client_tag: &str) -> Vec<u8> {
        ClientTagHash::from_unhashed(
            &*self.primitives,
            DataType::Passwords,
            client_tag.as_bytes(),
        )
        .value()
        .to_vec()
    }
}

/// Shares passwords with the remote actors, in two steps: it uploads the
/// credential to Passbox with a time to live, then it grants the agent the
/// permission to use it in the Agentic Permission Service.
pub struct RemoteActorCredentialSharingServiceImpl {
    histograms: Histograms,
    primitives: Rc<dyn ObsoletePrimitives>,
    /// Runs the callback of an invalid request, which is posted in C++.
    task_queue: TaskQueue,
    credential_store: RemoteActorCredentialStoreClient,
    /// Held weakly by the callbacks, so that a callback does not run once the
    /// service is gone.
    permission_client: Rc<RefCell<RemoteActorCredentialPermissionClient>>,
}

impl RemoteActorCredentialSharingServiceImpl {
    /// `RemoteActorCredentialSharingServiceImpl(identity_manager, url_loader_factory)`.
    /// The transports send the requests of the two clients. The permission
    /// client has no transport (`None`) where the C++ has a null identity
    /// manager. `passbox_endpoint_switch` is the value of the Passbox endpoint
    /// switch, read by [`get_endpoint_url_base`].
    pub fn new(
        store_transport: Box<dyn RemoteActorTransport>,
        permission_transport: Option<Box<dyn RemoteActorTransport>>,
        primitives: Rc<dyn ObsoletePrimitives>,
        clock: Rc<dyn Clock>,
        histograms: Histograms,
        passbox_endpoint_switch: Option<&str>,
    ) -> Self {
        let tag_hasher = Box::new(SharedTagHasher {
            primitives: primitives.clone(),
        });
        let credential_store = RemoteActorCredentialStoreClient::new(
            store_transport,
            tag_hasher,
            clock,
            histograms.clone(),
            get_endpoint_url_base(passbox_endpoint_switch),
        );
        Self {
            histograms,
            primitives,
            task_queue: TaskQueue::default(),
            credential_store,
            permission_client: Rc::new(RefCell::new(RemoteActorCredentialPermissionClient::new(
                permission_transport,
            ))),
        }
    }

    /// Runs the callbacks that are waiting: the store client's, then the tasks
    /// posted to this service. The C++ tests run the message loop the same way.
    pub fn run_until_idle(&mut self) {
        self.credential_store.run_posted_tasks();
        self.task_queue.run_until_idle();
    }
}

impl KeyedService for RemoteActorCredentialSharingServiceImpl {}

impl RemoteActorCredentialSharingService for RemoteActorCredentialSharingServiceImpl {
    fn share_password(&mut self, params: &ShareParameters, callback: SharePasswordCallback) {
        if params.task_id.is_empty()
            || params.web_origin.is_empty()
            || params.obfuscated_gaia_id.is_empty()
            || params.task_namespace_id.is_some_and(|id| id <= 0)
        {
            log_sharing_failure_reason(
                &self.histograms,
                RemoteActorCredentialSharingFailureReason::InvalidParameters,
            );
            self.task_queue.post(move || callback(false));
            return;
        }
        let permission_client = Rc::downgrade(&self.permission_client);
        let histograms = self.histograms.clone();
        let primitives = self.primitives.clone();
        let params_for_passbox = params.clone();
        self.credential_store.update_credential(
            &params.obfuscated_gaia_id,
            &params.web_origin,
            params.password_data.clone(),
            params.time_to_live,
            Box::new(move |success| {
                on_passbox_completed(
                    permission_client,
                    histograms,
                    primitives,
                    params_for_passbox,
                    callback,
                    success,
                )
            }),
        );
    }
}

/// `OnPassboxCompleted`: grants the permission once the upload succeeded.
fn on_passbox_completed(
    permission_client: Weak<RefCell<RemoteActorCredentialPermissionClient>>,
    histograms: Histograms,
    primitives: Rc<dyn ObsoletePrimitives>,
    params: ShareParameters,
    callback: SharePasswordCallback,
    success: bool,
) {
    let Some(permission_client) = permission_client.upgrade() else {
        return;
    };
    if !success {
        log_sharing_failure_reason(
            &histograms,
            RemoteActorCredentialSharingFailureReason::PassboxUploadFailed,
        );
        callback(false);
        return;
    }
    let permission = PasswordPermission {
        task_id: params.task_id.clone(),
        web_origin: params.web_origin.clone(),
        password_client_tag_hash: params.password_client_tag_hash(&*primitives),
        actor_oauth_client_id: params.actor_oauth_client_id.clone(),
        task_namespace_id: params.task_namespace_id,
    };
    permission_client.borrow_mut().grant_password_permission(
        &permission,
        Box::new(move |success| on_permission_grant_completed(&histograms, callback, success)),
    );
}

/// `OnPermissionGrantCompleted`.
fn on_permission_grant_completed(
    histograms: &Histograms,
    callback: SharePasswordCallback,
    success: bool,
) {
    if !success {
        log_sharing_failure_reason(
            histograms,
            RemoteActorCredentialSharingFailureReason::PermissionGrantFailed,
        );
    }
    callback(success);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use chromium_base::time::TestClock;
    use chromium_base::value::Value;
    use chromium_proto::components::sync::protocol::password_specifics::PasswordSpecificsData;
    use components_password_manager_s7::remote_actor_request_helper::{
        HttpRequest, LoaderResponse,
    };
    use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
    use crypto_s1::primitives::{HashState, HmacState};
    use crypto_s1::reference::{digest, Alg};
    use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;
    use std::sync::mpsc;

    /// The URL as text. The URLs of the tests are ASCII.
    fn spec_str(url: &url_s2::gurl::GURL) -> &str {
        std::str::from_utf8(url.spec()).expect("the URL is ASCII")
    }

    const GAIA_ID: &str = "12345";
    const WEB_ORIGIN: &str = "https://nike.com";

    /// The real SHA-1, for the client tag hashes.
    struct ReferencePrimitives;

    struct ReferenceSha1 {
        data: Vec<u8>,
    }

    impl HashState for ReferenceSha1 {
        fn update(&mut self, data: &[u8]) {
            self.data.extend_from_slice(data);
        }
        fn finish(&mut self) -> Vec<u8> {
            digest(Alg::Sha1, &self.data)
        }
        fn digest_size(&self) -> usize {
            20
        }
        fn clone_state(&self) -> Box<dyn HashState> {
            Box::new(ReferenceSha1 {
                data: self.data.clone(),
            })
        }
    }

    impl ObsoletePrimitives for ReferencePrimitives {
        fn sha1_start(&self) -> Box<dyn HashState> {
            Box::new(ReferenceSha1 { data: Vec::new() })
        }
        fn md5_start(&self) -> Box<dyn HashState> {
            panic!("MD5 is not used by these tests")
        }
        fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
            panic!("HMAC is not used by these tests")
        }
    }

    /// The statuses of the two requests, and the requests that were sent.
    /// `None` is a network error.
    #[derive(Default)]
    struct FakeTransportState {
        sent: RefCell<Vec<HttpRequest>>,
        /// The status of the Passbox `PATCH` request.
        passbox_status: Cell<Option<i32>>,
        /// The status of the Agentic Permission Service `POST` request.
        aps_status: Cell<Option<i32>>,
    }

    /// A transport that answers at once.
    #[derive(Clone)]
    struct FakeTransport(Rc<FakeTransportState>);

    impl RemoteActorTransport for FakeTransport {
        fn fetch_access_token(
            &mut self,
            _consumer_id: OAuthConsumerId,
        ) -> (GoogleServiceAuthError, String) {
            (GoogleServiceAuthError::default(), "token".to_string())
        }

        fn oauth2_chrome_client_id(&self) -> String {
            "client-id".to_string()
        }

        fn send(
            &mut self,
            request: &HttpRequest,
            _max_retries: u32,
            _retry_on_5xx: bool,
        ) -> LoaderResponse {
            self.0.sent.borrow_mut().push(request.clone());
            let status = if request.method == "PATCH" {
                self.0.passbox_status.get()
            } else {
                self.0.aps_status.get()
            };
            LoaderResponse {
                net_error: if status.is_some() { 0 } else { -1 },
                response_code: status,
            }
        }
    }

    /// A fixture with the service, the transports and the metrics.
    struct Fixture {
        state: Rc<FakeTransportState>,
        histograms: Histograms,
        service: RemoteActorCredentialSharingServiceImpl,
    }

    impl Fixture {
        fn new() -> Self {
            let state = Rc::new(FakeTransportState::default());
            state.passbox_status.set(Some(200));
            state.aps_status.set(Some(200));
            let histograms = Histograms::default();
            let service = RemoteActorCredentialSharingServiceImpl::new(
                Box::new(FakeTransport(state.clone())),
                Some(Box::new(FakeTransport(state.clone()))),
                Rc::new(ReferencePrimitives),
                Rc::new(TestClock::default()),
                histograms.clone(),
                None,
            );
            Self {
                state,
                histograms,
                service,
            }
        }
    }

    /// `ShareParameters` of the tests: the password data of `alice` at
    /// `WEB_ORIGIN`, with the task `task_id_123`.
    fn params() -> ShareParameters {
        ShareParameters {
            obfuscated_gaia_id: GAIA_ID.to_string(),
            web_origin: WEB_ORIGIN.to_string(),
            password_data: PasswordSpecificsData {
                signon_realm: Some(WEB_ORIGIN.to_string()),
                origin: Some(WEB_ORIGIN.to_string()),
                username_value: Some("alice".to_string()),
                password_value: Some("password".to_string()),
                ..Default::default()
            },
            time_to_live: chromium_base::time::TimeDelta::from_minutes(10),
            task_id: "task_id_123".to_string(),
            ..Default::default()
        }
    }

    /// `ShareParameters` of the failure tests: like [`params`], but without the
    /// origin and the password, as in the C++ tests.
    fn params_without_origin_or_password() -> ShareParameters {
        let mut params = params();
        params.password_data.origin = None;
        params.password_data.password_value = None;
        params
    }

    /// Shares `params`, and returns the result of the callback once it runs.
    fn share(fixture: &mut Fixture, params: &ShareParameters) -> Option<bool> {
        let (sender, receiver) = mpsc::channel();
        fixture.service.share_password(
            params,
            Box::new(move |success| {
                let _ = sender.send(success);
            }),
        );
        fixture.service.run_until_idle();
        receiver.try_recv().ok()
    }

    #[test]
    fn share_password_success() {
        let mut fixture = Fixture::new();
        let result = share(&mut fixture, &params());
        assert_eq!(result, Some(true));
        let sent = fixture.state.sent.borrow();
        assert_eq!(sent.len(), 2);
        // The Passbox update.
        assert_eq!(sent[0].method, "PATCH");
        assert!(spec_str(&sent[0].url).starts_with("https://passbox-pa.googleapis.com/v1/internalservices/AGENTIC_CREDENTIAL_MANAGER/owneridnamespaces/GOOGLE_USER_ID/ownerids/12345/externalservices/https%3A%2F%2Fnike.com/credentials/"));
        assert!(spec_str(&sent[0].url).ends_with("?allow_missing=true"));
        // The APS grant.
        assert_eq!(sent[1].method, "POST");
        assert_eq!(
            spec_str(&sent[1].url),
            "https://agenticpermission.pa.googleapis.com/v1/permissions:update?allow_missing=true"
        );
        assert_eq!(
            fixture.histograms.total(SHARING_FAILURE_REASON_HISTOGRAM),
            0
        );
    }

    #[test]
    fn share_password_forwards_agent_parameters_to_aps() {
        let mut fixture = Fixture::new();
        let mut params = params();
        params.task_id = "glic_task_456".to_string();
        params.actor_oauth_client_id = "test_agent_client_id".to_string();
        params.task_namespace_id = Some(41);
        assert_eq!(share(&mut fixture, &params), Some(true));
        let sent = fixture.state.sent.borrow();
        let upload = sent[1].upload.as_ref().expect("an upload body");
        let body = Value::from_json(&upload.data).expect("the body is JSON");
        let body = body.to_json();
        assert!(body.contains("\"agentOauthClientId\":\"test_agent_client_id\""));
        assert!(body.contains("\"namespaceId\":41"));
        assert!(body.contains("\"id\":\"glic_task_456\""));
    }

    #[test]
    fn share_password_passbox_failure() {
        let mut fixture = Fixture::new();
        fixture.state.passbox_status.set(Some(400));
        assert_eq!(
            share(&mut fixture, &params_without_origin_or_password()),
            Some(false)
        );
        assert_eq!(fixture.state.sent.borrow().len(), 1);
        assert_eq!(
            fixture.histograms.samples(SHARING_FAILURE_REASON_HISTOGRAM),
            vec![RemoteActorCredentialSharingFailureReason::PassboxUploadFailed as i64]
        );
    }

    #[test]
    fn share_password_aps_failure() {
        let mut fixture = Fixture::new();
        fixture.state.aps_status.set(Some(400));
        assert_eq!(
            share(&mut fixture, &params_without_origin_or_password()),
            Some(false)
        );
        assert_eq!(fixture.state.sent.borrow().len(), 2);
        assert_eq!(
            fixture.histograms.samples(SHARING_FAILURE_REASON_HISTOGRAM),
            vec![RemoteActorCredentialSharingFailureReason::PermissionGrantFailed as i64]
        );
    }

    #[test]
    fn share_password_without_primary_account_calls_back_with_false() {
        let mut fixture = Fixture::new();
        // The transport has no account, so the request fails at once.
        fixture.state.passbox_status.set(None);
        assert_eq!(
            share(&mut fixture, &params_without_origin_or_password()),
            Some(false)
        );
        assert_eq!(
            fixture.histograms.samples(SHARING_FAILURE_REASON_HISTOGRAM),
            vec![RemoteActorCredentialSharingFailureReason::PassboxUploadFailed as i64]
        );
    }

    #[test]
    fn share_password_invalid_params() {
        let cases: [(&str, &str, &str, &str, Option<i32>); 5] = [
            ("EmptyTaskId", GAIA_ID, WEB_ORIGIN, "", None),
            ("EmptyWebOrigin", GAIA_ID, "", "task_id_123", None),
            ("EmptyGaiaId", "", WEB_ORIGIN, "task_id_123", None),
            (
                "ZeroTaskNamespaceId",
                GAIA_ID,
                WEB_ORIGIN,
                "task_id_123",
                Some(0),
            ),
            (
                "NegativeTaskNamespaceId",
                GAIA_ID,
                WEB_ORIGIN,
                "task_id_123",
                Some(-5),
            ),
        ];
        for (name, gaia_id, web_origin, task_id, namespace_id) in cases {
            let mut fixture = Fixture::new();
            let mut params = params_without_origin_or_password();
            params.obfuscated_gaia_id = gaia_id.to_string();
            params.web_origin = web_origin.to_string();
            params.task_id = task_id.to_string();
            params.task_namespace_id = namespace_id;
            assert_eq!(share(&mut fixture, &params), Some(false), "{name}");
            assert!(fixture.state.sent.borrow().is_empty(), "{name}");
            assert_eq!(
                fixture.histograms.samples(SHARING_FAILURE_REASON_HISTOGRAM),
                vec![RemoteActorCredentialSharingFailureReason::InvalidParameters as i64],
                "{name}"
            );
        }
    }
}
