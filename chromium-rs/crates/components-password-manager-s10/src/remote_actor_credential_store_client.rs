// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/remote_actor/remote_actor_credential_store_client.{h,cc}`.
//!
//! The client uploads and deletes credentials in Passbox through
//! `RemoteActorRequest`. The identity manager and the URL loader of the C++
//! class are the [`RemoteActorTransport`] of `components-password-manager-s7`.
//! The client hashes the password client tag with [`PasswordClientTagHasher`],
//! because `ClientTagHash::FromUnhashed()` needs SHA-1, and it takes the time
//! and the histograms as traits or values.
//!
//! The C++ `PostTask()` calls are queued: [`RemoteActorCredentialStoreClient::run_posted_tasks`]
//! runs them, as the sequence does in C++. The sequence checks are not ported.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::escape::escape_all_except_unreserved;
use chromium_base::metrics::Histograms;
use chromium_base::strings::base64_encode;
use chromium_base::time::{Clock, TimeDelta};
use chromium_base::value::{Dict, Value};
use chromium_proto::components::password_manager::core::browser::remote_actor::protos::remote_actor_list_affiliated_passwords_result::RemoteActorListAffiliatedPasswordsResult_RemoteActorAffiliatedPassword;
use chromium_proto::components::sync::protocol::password_specifics::PasswordSpecificsData;
use chromium_proto::wire::Message;
use components_password_manager_s7::password_proto_utils::get_client_tag;
use components_password_manager_s7::remote_actor_request_helper::{
    CompletionCallback, RemoteActorRequest, RemoteActorTransport,
};
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use google_apis_common_s1::time_util::format_time_as_string;
use url_parse_s1::gurl;

/// `kPassboxEndpointUrlBase`.
pub const PASSBOX_ENDPOINT_URL_BASE: &str = "https://passbox-pa.googleapis.com/";

/// `RemoteActorCredentialStoreClient::GetEndpointUrlBase()`. `switch_value` is
/// the value of the `--passbox-endpoint` switch, if it is set.
pub fn get_endpoint_url_base(switch_value: Option<&str>) -> String {
    match switch_value {
        Some(value) => value.to_string(),
        None => PASSBOX_ENDPOINT_URL_BASE.to_string(),
    }
}

/// `ClientTagHash::FromUnhashed(syncer::DataType::PASSWORDS, client_tag).value()`.
/// The hash function is supplied by the caller, because it needs SHA-1.
pub trait PasswordClientTagHasher {
    /// Returns the bytes of the client tag hash of `client_tag`.
    fn password_client_tag_hash(&self, client_tag: &str) -> Vec<u8>;
}

/// A task that the C++ class posts to its sequence.
enum PostedTask {
    /// `DeleteRequest(request)`: forgets the request with this id.
    DeleteRequest(u64),
    /// `std::move(callback).Run(false)`, posted when the proto is not complete.
    Callback(Box<dyn FnOnce()>),
}

/// The completion of a request. It records the latency of the request and
/// runs the user callback, like `metrics_util::TimeCallback`.
fn time_callback(
    clock: Rc<dyn Clock>,
    histograms: Histograms,
    histogram: &'static str,
    callback: Box<dyn FnOnce(bool)>,
) -> Box<dyn FnOnce(bool)> {
    let start = clock.now();
    Box::new(move |success: bool| {
        histograms.record(histogram, (clock.now() - start).in_millis());
        callback(success);
    })
}

/// `RemoteActorCredentialStoreClient`.
pub struct RemoteActorCredentialStoreClient {
    transport: Box<dyn RemoteActorTransport>,
    tag_hasher: Box<dyn PasswordClientTagHasher>,
    clock: Rc<dyn Clock>,
    histograms: Histograms,
    endpoint_url_base: String,
    next_request_id: u64,
    // `pending_requests_`: the requests that are not yet deleted.
    pending_requests: Vec<(u64, RemoteActorRequest)>,
    // The tasks that are posted to the sequence, in order.
    posted_tasks: Rc<RefCell<VecDeque<PostedTask>>>,
}

impl RemoteActorCredentialStoreClient {
    /// `RemoteActorCredentialStoreClient()`. `endpoint_url_base` is the result
    /// of [`get_endpoint_url_base`].
    pub fn new(
        transport: Box<dyn RemoteActorTransport>,
        tag_hasher: Box<dyn PasswordClientTagHasher>,
        clock: Rc<dyn Clock>,
        histograms: Histograms,
        endpoint_url_base: String,
    ) -> Self {
        Self {
            transport,
            tag_hasher,
            clock,
            histograms,
            endpoint_url_base,
            next_request_id: 0,
            pending_requests: Vec::new(),
            posted_tasks: Rc::new(RefCell::new(VecDeque::new())),
        }
    }

    /// `UpdateCredential()`: uploads `password_data` to Passbox, with a time to
    /// live of `ttl`. `callback` gets whether the upload succeeded.
    pub fn update_credential(
        &mut self,
        obfuscated_gaia_id: &str,
        web_origin: &str,
        password_data: PasswordSpecificsData,
        ttl: TimeDelta,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        let client_tag = get_client_tag(&password_data);
        let password_client_tag_hash = self.tag_hasher.password_client_tag_hash(&client_tag);

        // Only the username and the password are needed by the remote actor.
        let proto = RemoteActorListAffiliatedPasswordsResult_RemoteActorAffiliatedPassword {
            password_data: Some(password_data),
            ..Default::default()
        };
        if !proto.is_initialized() {
            let callback: Box<dyn FnOnce()> = Box::new(move || callback(false));
            self.posted_tasks
                .borrow_mut()
                .push_back(PostedTask::Callback(callback));
            return;
        }
        let serialized_proto = proto.encode();

        let base64_payload = base64_encode(&serialized_proto);

        let resource_name =
            self.resource_name(obfuscated_gaia_id, web_origin, &password_client_tag_hash);
        let url = self.credential_url(&resource_name);

        let deletion_time = self.clock.now() + ttl;
        let mut credential_data_dict = Dict::new();
        credential_data_dict.insert("data".to_string(), Value::String(base64_payload));
        let mut state_dict = Dict::new();
        state_dict.insert(
            "scheduledDeletionTime".to_string(),
            Value::String(format_time_as_string(deletion_time)),
        );
        let mut credential_dict = Dict::new();
        credential_dict.insert("name".to_string(), Value::String(resource_name));
        credential_dict.insert(
            "credentialData".to_string(),
            Value::Dict(credential_data_dict),
        );
        credential_dict.insert("state".to_string(), Value::Dict(state_dict));
        let post_data = Value::Dict(credential_dict).to_json();

        let id = self.allocate_request_id();
        let completion = self.completion(
            id,
            time_callback(
                self.clock.clone(),
                self.histograms.clone(),
                "PasswordManager.RemoteActorCredentialSharing.PassboxUpdate.Latency",
                callback,
            ),
        );
        let request = RemoteActorRequest::new(
            url,
            "PATCH",
            &post_data,
            OAuthConsumerId::RemoteActorLoginCredentialsService,
            completion,
        );
        self.start_request(id, request);
    }

    /// `DeleteCredential()`: deletes the credential of `password_client_tag_hash`
    /// from Passbox. `callback` gets whether the deletion succeeded.
    pub fn delete_credential(
        &mut self,
        obfuscated_gaia_id: &str,
        web_origin: &str,
        password_client_tag_hash: &str,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        let resource_name = self.resource_name(
            obfuscated_gaia_id,
            web_origin,
            password_client_tag_hash.as_bytes(),
        );
        let url = self.credential_url(&resource_name);

        let id = self.allocate_request_id();
        let completion = self.completion(
            id,
            time_callback(
                self.clock.clone(),
                self.histograms.clone(),
                "PasswordManager.RemoteActorCredentialSharing.PassboxDelete.Latency",
                callback,
            ),
        );
        let request = RemoteActorRequest::new(
            url,
            "DELETE",
            "",
            OAuthConsumerId::RemoteActorLoginCredentialsService,
            completion,
        );
        self.start_request(id, request);
    }

    /// Runs the tasks that were posted to the sequence, in order.
    pub fn run_posted_tasks(&mut self) {
        loop {
            let task = self.posted_tasks.borrow_mut().pop_front();
            match task {
                None => break,
                Some(PostedTask::DeleteRequest(id)) => {
                    self.pending_requests
                        .retain(|(request_id, _)| *request_id != id);
                }
                Some(PostedTask::Callback(callback)) => callback(),
            }
        }
    }

    /// The number of requests that are not yet deleted.
    pub fn pending_request_count(&self) -> usize {
        self.pending_requests.len()
    }

    /// The resource name of a credential: `internalservices/...`.
    fn resource_name(
        &self,
        obfuscated_gaia_id: &str,
        web_origin: &str,
        password_client_tag_hash: &[u8],
    ) -> String {
        let escaped_origin = escape_all_except_unreserved(web_origin.as_bytes());
        let escaped_client_tag_hash = escape_all_except_unreserved(password_client_tag_hash);
        format!(
            "internalservices/AGENTIC_CREDENTIAL_MANAGER/owneridnamespaces/\
             GOOGLE_USER_ID/ownerids/{obfuscated_gaia_id}/externalservices/\
             {escaped_origin}/credentials/{escaped_client_tag_hash}"
        )
    }

    /// The URL of a credential, with `allow_missing=true`.
    fn credential_url(&self, resource_name: &str) -> url_s2::gurl::GURL {
        gurl(&format!(
            "{}v1/{}?allow_missing=true",
            self.endpoint_url_base, resource_name
        ))
    }

    fn allocate_request_id(&mut self) -> u64 {
        let id = self.next_request_id;
        self.next_request_id += 1;
        id
    }

    /// `OnRequestCompleted()`: posts the deletion of the request, then runs the
    /// callback with the result.
    fn completion(&self, id: u64, callback: Box<dyn FnOnce(bool)>) -> CompletionCallback {
        let posted_tasks = self.posted_tasks.clone();
        Box::new(move |_request: &RemoteActorRequest, success: bool| {
            posted_tasks
                .borrow_mut()
                .push_back(PostedTask::DeleteRequest(id));
            callback(success);
        })
    }

    /// `StartRequest()`: keeps the request, and starts it.
    fn start_request(&mut self, id: u64, mut request: RemoteActorRequest) {
        request.start(Some(self.transport.as_mut()));
        self.pending_requests.push((id, request));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    use chromium_base::strings::base64_decode_forgiving;
    use chromium_base::time::TestClock;
    use chromium_proto::components::sync::protocol::password_specifics::PasswordSpecificsData as Psd;
    use components_password_manager_s7::remote_actor_request_helper::{
        HttpRequest, LoaderResponse,
    };
    use components_sync_base_2::DataType;
    use components_sync_s1::base::client_tag_hash::ClientTagHash;
    use crypto_obsolete_s1::primitives::ObsoletePrimitives;
    use crypto_s1::primitives::{HashState, HmacState};
    use crypto_s1::reference::{digest, Alg};
    use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;

    const TEST_GAIA_ID: &str = "12345";
    const TEST_WEB_ORIGIN: &str = "https://nike.com";
    const TEST_USERNAME: &str = "alice";
    const TEST_PASSWORD: &str = "password";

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

    /// `ClientTagHash::FromUnhashed(syncer::DataType::PASSWORDS, client_tag).value()`.
    struct SyncTagHasher;

    impl PasswordClientTagHasher for SyncTagHasher {
        fn password_client_tag_hash(&self, client_tag: &str) -> Vec<u8> {
            ClientTagHash::from_unhashed(
                &ReferencePrimitives,
                DataType::Passwords,
                client_tag.as_bytes(),
            )
            .value()
            .to_vec()
        }
    }

    /// A transport that answers at once, and records the requests it sends.
    #[derive(Default)]
    struct FakeTransportState {
        sent: RefCell<Vec<HttpRequest>>,
        status: Cell<i32>,
    }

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
            LoaderResponse {
                net_error: 0,
                response_code: Some(self.0.status.get()),
            }
        }
    }

    struct Fixture {
        transport: Rc<FakeTransportState>,
        histograms: Histograms,
        store: RemoteActorCredentialStoreClient,
    }

    impl Fixture {
        fn new(endpoint_switch: Option<&str>) -> Self {
            let transport = Rc::new(FakeTransportState::default());
            transport.status.set(200);
            let clock = TestClock::default();
            let histograms = Histograms::default();
            let store = RemoteActorCredentialStoreClient::new(
                Box::new(FakeTransport(transport.clone())),
                Box::new(SyncTagHasher),
                Rc::new(clock.clone()),
                histograms.clone(),
                get_endpoint_url_base(endpoint_switch),
            );
            Self {
                transport,
                histograms,
                store,
            }
        }

        fn sent(&self) -> Vec<HttpRequest> {
            self.transport.sent.borrow().clone()
        }
    }

    fn make_password_data() -> PasswordSpecificsData {
        Psd {
            signon_realm: Some(TEST_WEB_ORIGIN.to_string()),
            origin: Some(TEST_WEB_ORIGIN.to_string()),
            username_value: Some(TEST_USERNAME.to_string()),
            password_value: Some(TEST_PASSWORD.to_string()),
            ..Default::default()
        }
    }

    /// The escaped hash that the client uses for `password_data`.
    fn expected_escaped_tag_hash(password_data: &PasswordSpecificsData) -> String {
        let client_tag = get_client_tag(password_data);
        let hash = SyncTagHasher.password_client_tag_hash(&client_tag);
        escape_all_except_unreserved(&hash)
    }

    fn json_body(request: &HttpRequest) -> Value {
        let upload = request.upload.as_ref().expect("an upload body");
        Value::from_json(&upload.data).expect("JSON body")
    }

    #[test]
    fn update_credential_success() {
        let mut fixture = Fixture::new(None);
        let password_data = make_password_data();
        let escaped_tag_hash = expected_escaped_tag_hash(&password_data);
        let result = Rc::new(Cell::new(None));
        let result_sink = result.clone();

        fixture.store.update_credential(
            TEST_GAIA_ID,
            TEST_WEB_ORIGIN,
            password_data,
            TimeDelta::from_minutes(10),
            Box::new(move |success| result_sink.set(Some(success))),
        );

        let sent = fixture.sent();
        assert_eq!(sent.len(), 1);
        let request = &sent[0];
        assert_eq!(request.method, "PATCH");
        assert_eq!(
            request.url.spec(),
            format!(
                "https://passbox-pa.googleapis.com/v1/internalservices/\
                 AGENTIC_CREDENTIAL_MANAGER/owneridnamespaces/GOOGLE_USER_ID/\
                 ownerids/12345/externalservices/https%3A%2F%2Fnike.com/\
                 credentials/{escaped_tag_hash}?allow_missing=true"
            )
            .as_bytes()
        );

        let body = json_body(request);
        let name = body
            .find_path("name")
            .and_then(Value::as_str)
            .expect("name");
        assert_eq!(
            name,
            format!(
                "internalservices/AGENTIC_CREDENTIAL_MANAGER/owneridnamespaces/\
                 GOOGLE_USER_ID/ownerids/12345/externalservices/\
                 https%3A%2F%2Fnike.com/credentials/{escaped_tag_hash}"
            )
        );
        let base64_payload = body
            .find_path("credentialData.data")
            .and_then(Value::as_str)
            .expect("data");
        let serialized_proto = base64_decode_forgiving(base64_payload).expect("base64");
        let proto = RemoteActorListAffiliatedPasswordsResult_RemoteActorAffiliatedPassword::decode(
            &serialized_proto,
        )
        .expect("proto");
        let decoded = proto.password_data.expect("password data");
        assert_eq!(decoded.signon_realm.as_deref(), Some(TEST_WEB_ORIGIN));
        assert_eq!(decoded.origin.as_deref(), Some(TEST_WEB_ORIGIN));
        assert_eq!(decoded.username_value.as_deref(), Some(TEST_USERNAME));
        assert_eq!(decoded.password_value.as_deref(), Some(TEST_PASSWORD));

        // The 200 response of the Passbox service succeeds.
        fixture.store.run_posted_tasks();
        assert_eq!(result.get(), Some(true));
        assert_eq!(fixture.store.pending_request_count(), 0);
        assert_eq!(
            fixture
                .histograms
                .total("PasswordManager.RemoteActorCredentialSharing.PassboxUpdate.Latency"),
            1
        );
    }

    #[test]
    fn update_credential_with_switch_override() {
        let mut fixture = Fixture::new(Some("https://custom-passbox.com/"));
        let password_data = make_password_data();
        let escaped_tag_hash = expected_escaped_tag_hash(&password_data);
        let result = Rc::new(Cell::new(None));
        let result_sink = result.clone();

        fixture.store.update_credential(
            TEST_GAIA_ID,
            TEST_WEB_ORIGIN,
            password_data,
            TimeDelta::from_minutes(10),
            Box::new(move |success| result_sink.set(Some(success))),
        );

        let sent = fixture.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].method, "PATCH");
        assert_eq!(
            sent[0].url.spec(),
            format!(
                "https://custom-passbox.com/v1/internalservices/\
                 AGENTIC_CREDENTIAL_MANAGER/owneridnamespaces/GOOGLE_USER_ID/\
                 ownerids/12345/externalservices/https%3A%2F%2Fnike.com/\
                 credentials/{escaped_tag_hash}?allow_missing=true"
            )
            .as_bytes()
        );

        fixture.store.run_posted_tasks();
        assert_eq!(result.get(), Some(true));
    }

    #[test]
    fn delete_credential_success() {
        let mut fixture = Fixture::new(None);
        let result = Rc::new(Cell::new(None));
        let result_sink = result.clone();
        fixture.transport.status.set(200);

        fixture.store.delete_credential(
            TEST_GAIA_ID,
            TEST_WEB_ORIGIN,
            "test_tag_hash",
            Box::new(move |success| result_sink.set(Some(success))),
        );

        let sent = fixture.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].method, "DELETE");
        assert_eq!(
            sent[0].url.spec(),
            b"https://passbox-pa.googleapis.com/v1/internalservices/\
              AGENTIC_CREDENTIAL_MANAGER/owneridnamespaces/GOOGLE_USER_ID/\
              ownerids/12345/externalservices/https%3A%2F%2Fnike.com/\
              credentials/test_tag_hash?allow_missing=true"
        );

        fixture.store.run_posted_tasks();
        assert_eq!(result.get(), Some(true));
        assert_eq!(
            fixture
                .histograms
                .total("PasswordManager.RemoteActorCredentialSharing.PassboxDelete.Latency"),
            1
        );
    }
}
