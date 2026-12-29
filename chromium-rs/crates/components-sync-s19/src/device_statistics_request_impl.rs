// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/service/device_statistics_request_impl.h` and `.cc`.
//!
//! The request gets an access token, sends the device statistics as a gzipped
//! protocol buffer with a `POST`, and keeps the entities of the response.
//!
//! The identity manager, the network loader and gzip are not in any crate, so
//! they are traits here, with exactly the calls that the request makes. The
//! API key, which the C++ takes from `google_apis::GetAPIKey()`, is a parameter.
//! The callbacks hold a `Weak` to the request state, so a callback that comes
//! after the request is dropped does nothing.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_proto::components::sync::protocol::data_type_progress_marker::{
    DataTypeProgressMarker, GetUpdateTriggers,
};
use chromium_proto::components::sync::protocol::get_updates_caller_info::GetUpdatesCallerInfo;
use chromium_proto::components::sync::protocol::sync::{
    ChipBag, ClientStatus, ClientToServerMessage, ClientToServerMessage_Contents,
    ClientToServerResponse, GetUpdatesMessage,
};
use chromium_proto::components::sync::protocol::sync_entity::SyncEntity;
use chromium_proto::components::sync::protocol::sync_enums::SyncEnums_GetUpdatesOrigin;
use chromium_proto::wire::Message;
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_signin_s5::account_info::CoreAccountInfo;
use components_sync_base_2::data_type::{get_specifics_field_number_from_data_type, DataType};
use components_sync_s3::service::device_statistics_request::{
    DeviceStatisticsRequest, DeviceStatisticsRequestState,
};
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;
use net_http_s1::http_status_code::HttpStatusCode;
use url_s2::gurl::GURL;

thread_local! {
    static UMA_HISTOGRAMS: Histograms = Histograms::default();
}

/// The histograms that the request recorded on this thread.
pub fn uma_histograms() -> Histograms {
    UMA_HISTOGRAMS.with(|histograms| histograms.clone())
}

/// The fetcher of an access token (`signin::AccessTokenFetcher`). It is kept
/// alive until the fetch completes.
pub trait AccessTokenFetcherHandle {}

/// The calls of `signin::IdentityManager` that the request makes.
pub trait DeviceStatisticsIdentityManager {
    /// `HasAccountWithRefreshToken`.
    fn has_account_with_refresh_token(&self, account_id: &str) -> bool;
    /// `CreateAccessTokenFetcherForAccount` in immediate mode, with the consumer
    /// `kSyncDeviceStatisticsMetrics`. `done` gets the token, or the error.
    fn create_access_token_fetcher(
        &self,
        account_id: &str,
        done: Box<dyn FnOnce(Result<AccessTokenInfo, GoogleServiceAuthError>)>,
    ) -> Box<dyn AccessTokenFetcherHandle>;
    /// `RemoveAccessTokenFromCache`, with the same consumer.
    fn remove_access_token_from_cache(&self, account_id: &str, access_token: &str);
}

/// The request that is sent (`network::ResourceRequest`), as far as this
/// request sets it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UploadRequest {
    pub url: GURL,
    /// `"POST"`.
    pub method: &'static str,
    /// `net::LOAD_BYPASS_CACHE | net::LOAD_DISABLE_CACHE`.
    pub bypass_cache: bool,
    pub disable_cache: bool,
    pub credentials_mode:
        chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode,
    /// The headers in the order the request sets them.
    pub headers: Vec<(String, String)>,
}

/// The result of a download (`SimpleURLLoader`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadResult {
    /// `NetError()`, 0 for success.
    pub net_error: i32,
    /// The response code, or -1 if there is no response with headers.
    pub http_response_code: i32,
    /// The body, if there is one. The body is bytes, not text.
    pub body: Option<Vec<u8>>,
}

/// The load that is in flight. It is kept alive until the download completes.
pub trait LoaderHandle {}

/// The network, as the request uses it: `SimpleURLLoader::Create`,
/// `AttachStringForUpload("application/octet-stream")`,
/// `SetAllowHttpErrorResults(true)` and
/// `DownloadToStringOfUnboundedSizeUntilCrashAndDie`.
pub trait DeviceStatisticsNetwork {
    fn download_post(
        &self,
        request: UploadRequest,
        upload_body: Vec<u8>,
        done: Box<dyn FnOnce(DownloadResult)>,
    ) -> Box<dyn LoaderHandle>;
}

/// `compression::GzipCompress`.
pub trait GzipCompressor {
    fn gzip_compress(&self, input: &[u8]) -> Vec<u8>;
}

/// `DeviceStatisticsRequestImpl::Outcome`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
enum Outcome {
    Success = 0,
    NetworkError = 1,
    HttpError = 2,
    AuthError = 3,
    EmptyResponse = 4,
    InvalidResponse = 5,
}

/// The state of the request that the callbacks change.
struct Inner {
    account: CoreAccountInfo,
    identity_manager: Rc<dyn DeviceStatisticsIdentityManager>,
    network: Rc<dyn DeviceStatisticsNetwork>,
    gzip: Rc<dyn GzipCompressor>,
    api_key: String,
    url: GURL,
    user_agent: String,
    callback: Option<Box<dyn FnOnce()>>,
    access_token_fetcher: Option<Box<dyn AccessTokenFetcherHandle>>,
    simple_url_loader: Option<Box<dyn LoaderHandle>>,
    has_retried_authorization: bool,
    has_retried_on_network_error: bool,
}

type Shared = Rc<RefCell<Inner>>;

/// `DeviceStatisticsRequestImpl`.
pub struct DeviceStatisticsRequestImpl {
    inner: Shared,
    /// `state_`. It is shared with the callbacks, which change it.
    state: Rc<Cell<DeviceStatisticsRequestState>>,
    /// `results_`. It is set once, when a response has been read.
    results: Rc<OnceCell<Vec<SyncEntity>>>,
}

/// `UpdateStateAndNotify`.
fn update_state_and_notify(
    inner: &Shared,
    state: &Cell<DeviceStatisticsRequestState>,
    outcome: Outcome,
) {
    let callback = inner.borrow_mut().callback.take();
    // `CHECK(callback_)` in the C++: this is enforced in release builds too.
    let Some(callback) = callback else {
        panic!("UpdateStateAndNotify without a callback");
    };
    UMA_HISTOGRAMS.with(|histograms| {
        histograms.record("Sync.DeviceStatistics.RequestOutcome", outcome as i64)
    });
    state.set(if outcome == Outcome::Success {
        DeviceStatisticsRequestState::Complete
    } else {
        DeviceStatisticsRequestState::Failed
    });
    callback();
}

/// `DeviceStatisticsRequestImpl::Start`, with the callback that the start
/// keeps. `Start` can run again from a retry, with the same callback.
fn start(
    inner: &Shared,
    state: &Rc<Cell<DeviceStatisticsRequestState>>,
    results: &Rc<OnceCell<Vec<SyncEntity>>>,
    callback: Box<dyn FnOnce()>,
) {
    assert_eq!(state.get(), DeviceStatisticsRequestState::NotStarted);
    state.set(DeviceStatisticsRequestState::InProgress);
    let (identity_manager, account_id) = {
        let mut guard = inner.borrow_mut();
        guard.callback = Some(callback);
        (
            guard.identity_manager.clone(),
            guard.account.account_id.to_string(),
        )
    };
    let weak: Weak<RefCell<Inner>> = Rc::downgrade(inner);
    let weak_state = Rc::downgrade(state);
    let weak_results = Rc::downgrade(results);
    let fetcher = identity_manager.create_access_token_fetcher(
        &account_id,
        Box::new(move |result| {
            let (Some(inner), Some(state), Some(results)) =
                (weak.upgrade(), weak_state.upgrade(), weak_results.upgrade())
            else {
                return;
            };
            access_token_fetch_complete(&inner, &state, &results, result);
        }),
    );
    inner.borrow_mut().access_token_fetcher = Some(fetcher);
}

/// `AccessTokenFetchComplete`.
fn access_token_fetch_complete(
    inner: &Shared,
    state: &Rc<Cell<DeviceStatisticsRequestState>>,
    results: &Rc<OnceCell<Vec<SyncEntity>>>,
    result: Result<AccessTokenInfo, GoogleServiceAuthError>,
) {
    inner.borrow_mut().access_token_fetcher = None;
    let access_token_info = match result {
        Ok(info) => info,
        Err(_) => {
            update_state_and_notify(inner, state, Outcome::AuthError);
            return;
        }
    };
    let request = build_upload_request(inner, &access_token_info);
    let body = build_upload_body(inner);
    let weak = Rc::downgrade(inner);
    let weak_state = Rc::downgrade(state);
    let weak_results = Rc::downgrade(results);
    let network = inner.borrow().network.clone();
    let loader = network.download_post(
        request,
        body,
        Box::new(move |download| {
            let (Some(inner), Some(state), Some(results)) =
                (weak.upgrade(), weak_state.upgrade(), weak_results.upgrade())
            else {
                return;
            };
            simple_loader_complete(&inner, &state, &results, &access_token_info, download);
        }),
    );
    inner.borrow_mut().simple_url_loader = Some(loader);
}

/// The request of `AccessTokenFetchComplete`: the headers and the URL.
fn build_upload_request(inner: &Shared, access_token_info: &AccessTokenInfo) -> UploadRequest {
    let guard = inner.borrow();
    UploadRequest {
        url: guard.url.clone(),
        method: "POST",
        bypass_cache: true,
        disable_cache: true,
        credentials_mode:
            google_apis_common_s1::credentials_mode::get_omit_credentials_mode_for_gaia_requests(),
        headers: vec![
            (
                "Authorization".to_string(),
                format!("Bearer {}", access_token_info.token),
            ),
            ("Content-Encoding".to_string(), "gzip".to_string()),
            ("User-Agent".to_string(), guard.user_agent.clone()),
        ],
    }
}

/// The body of `AccessTokenFetchComplete`: the gzipped `ClientToServerMessage`
/// that asks for the device statistics.
fn build_upload_body(inner: &Shared) -> Vec<u8> {
    let (account_email, api_key, gzip) = {
        let guard = inner.borrow();
        (
            guard.account.email.clone(),
            guard.api_key.clone(),
            guard.gzip.clone(),
        )
    };
    let progress = DataTypeProgressMarker {
        data_type_id: get_specifics_field_number_from_data_type(DataType::DeviceInfo),
        get_update_triggers: Some(GetUpdateTriggers {
            initial_sync_in_progress: Some(true),
            ..Default::default()
        }),
        ..Default::default()
    };
    let get_updates = GetUpdatesMessage {
        caller_info: Some(GetUpdatesCallerInfo {
            notifications_enabled: Some(false),
            ..Default::default()
        }),
        fetch_folders: Some(true),
        from_progress_marker: vec![progress],
        need_encryption_key: Some(false),
        get_updates_origin: Some(SyncEnums_GetUpdatesOrigin::DEVICE_STATISTICS_METRICS),
        ..Default::default()
    };
    let msg = ClientToServerMessage {
        protocol_version: Some(ClientToServerMessage::default().protocol_version()),
        bag_of_chips: Some(ChipBag::default()),
        client_status: Some(ClientStatus {
            is_sync_feature_enabled: Some(false),
            ..Default::default()
        }),
        api_key: Some(api_key),
        share: Some(account_email),
        message_contents: Some(ClientToServerMessage_Contents::GET_UPDATES),
        get_updates: Some(get_updates),
        ..Default::default()
    };
    gzip.gzip_compress(&msg.encode())
}

/// `SimpleLoaderComplete`.
fn simple_loader_complete(
    inner: &Shared,
    state: &Rc<Cell<DeviceStatisticsRequestState>>,
    results: &Rc<OnceCell<Vec<SyncEntity>>>,
    access_token_info: &AccessTokenInfo,
    download: DownloadResult,
) {
    let net_error_code = download.net_error;
    assert!(net_error_code <= 0);
    let http_response_code = download.http_response_code;
    inner.borrow_mut().simple_url_loader = None;

    let retry_on_network_error = {
        let mut guard = inner.borrow_mut();
        if net_error_code != 0 && !guard.has_retried_on_network_error {
            guard.has_retried_on_network_error = true;
            true
        } else {
            false
        }
    };
    if retry_on_network_error {
        restart(inner, state, results);
        return;
    }
    let retry_on_authorization = {
        let mut guard = inner.borrow_mut();
        if http_response_code == HttpStatusCode::HTTP_UNAUTHORIZED.0
            && !guard.has_retried_authorization
        {
            guard.has_retried_authorization = true;
            true
        } else {
            false
        }
    };
    if retry_on_authorization {
        let identity_manager = inner.borrow().identity_manager.clone();
        let account_id = inner.borrow().account.account_id.to_string();
        identity_manager.remove_access_token_from_cache(&account_id, &access_token_info.token);
        restart(inner, state, results);
        return;
    }

    UMA_HISTOGRAMS.with(|histograms| {
        histograms.record(
            "Sync.DeviceStatistics.RequestUrlFetchResponse",
            if net_error_code != 0 {
                net_error_code as i64
            } else {
                http_response_code as i64
            },
        )
    });
    if net_error_code != 0 {
        update_state_and_notify(inner, state, Outcome::NetworkError);
        return;
    }
    if http_response_code != HttpStatusCode::HTTP_OK.0 {
        update_state_and_notify(inner, state, Outcome::HttpError);
        return;
    }
    let Some(body) = download.body else {
        update_state_and_notify(inner, state, Outcome::EmptyResponse);
        return;
    };
    let Ok(response) = ClientToServerResponse::decode(&body) else {
        update_state_and_notify(inner, state, Outcome::InvalidResponse);
        return;
    };
    let entries = response.get_updates().entries.clone();
    let _ = results.set(entries);
    update_state_and_notify(inner, state, Outcome::Success);
}

/// The retry of `SimpleLoaderComplete`: the state goes back to "not started"
/// and `Start` runs again with the same callback.
fn restart(
    inner: &Shared,
    state: &Rc<Cell<DeviceStatisticsRequestState>>,
    results: &Rc<OnceCell<Vec<SyncEntity>>>,
) {
    state.set(DeviceStatisticsRequestState::NotStarted);
    let callback = inner.borrow_mut().callback.take();
    // `Start(std::move(callback_))` with a null callback: `CHECK(callback)`
    // in the C++ `Start`, enforced in release builds too.
    let Some(callback) = callback else {
        panic!("restart without a callback");
    };
    start(inner, state, results, callback);
}

impl DeviceStatisticsRequestImpl {
    /// `DeviceStatisticsRequestImpl::DeviceStatisticsRequestImpl`.
    /// `api_key` is `google_apis::GetAPIKey()`.
    ///
    /// # Panics
    ///
    /// Panics if the identity manager has no refresh token for `account`, as
    /// the C++ `CHECK` does.
    pub fn new(
        identity_manager: Rc<dyn DeviceStatisticsIdentityManager>,
        network: Rc<dyn DeviceStatisticsNetwork>,
        gzip: Rc<dyn GzipCompressor>,
        user_agent: &str,
        account: CoreAccountInfo,
        url: GURL,
        api_key: String,
    ) -> Self {
        assert!(identity_manager.has_account_with_refresh_token(&account.account_id.to_string()));
        Self {
            inner: Rc::new(RefCell::new(Inner {
                account,
                identity_manager,
                network,
                gzip,
                api_key,
                url,
                user_agent: user_agent.to_string(),
                callback: None,
                access_token_fetcher: None,
                simple_url_loader: None,
                has_retried_authorization: false,
                has_retried_on_network_error: false,
            })),
            state: Rc::new(Cell::new(DeviceStatisticsRequestState::NotStarted)),
            results: Rc::new(OnceCell::new()),
        }
    }
}

impl DeviceStatisticsRequest for DeviceStatisticsRequestImpl {
    fn start(&mut self, callback: Box<dyn FnOnce()>) {
        start(&self.inner, &self.state, &self.results, callback);
    }

    fn get_state(&self) -> DeviceStatisticsRequestState {
        self.state.get()
    }

    fn get_results(&self) -> &[SyncEntity] {
        self.results.get().map_or(&[], Vec::as_slice)
    }
}

#[cfg(test)]
mod tests {
    //! Ports of `device_statistics_request_impl_unittest.cc`. The identity
    //! manager, the network and gzip are fakes. The fakes do not answer by
    //! themselves: a test gives each token and each download when it is due, as
    //! the C++ identity test environment and the test URL loader do.

    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use std::rc::Rc;

    use chromium_base::time::Time;
    use chromium_proto::components::sync::protocol::device_info_specifics::DeviceInfoSpecifics;
    use chromium_proto::components::sync::protocol::entity_specifics::{
        EntitySpecifics, EntitySpecifics_SpecificsVariantOneof,
    };
    use chromium_proto::components::sync::protocol::sync::{
        ClientToServerResponse, GetUpdatesResponse,
    };
    use chromium_proto::components::sync::protocol::sync_entity::SyncEntity;
    use chromium_proto::wire::Message;
    use components_signin_s1::access_token_info::AccessTokenInfo;
    use components_signin_s5::account_info::CoreAccountInfo;
    use components_sync_s3::service::device_statistics_request::{
        DeviceStatisticsRequest, DeviceStatisticsRequestState,
    };
    use google_apis_gaia_s1::core_account_id::CoreAccountId;
    use google_apis_gaia_s1::gaia_id::GaiaId;
    use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;
    use net_base_s2::net_error_list::ERR_FAILED;

    use super::{
        AccessTokenFetcherHandle, DeviceStatisticsIdentityManager, DeviceStatisticsNetwork,
        DeviceStatisticsRequestImpl, DownloadResult, GzipCompressor, LoaderHandle, UploadRequest,
    };

    /// `kTestEmail`.
    const TEST_EMAIL: &str = "test@gmail.com";
    /// `kTestUrl`.
    const TEST_URL: &str = "https://test.com";
    /// `API key` of the request. The C++ test takes it from the build.
    const API_KEY: &str = "api_key";

    /// The callback of an access token request.
    type TokenCallback = Box<dyn FnOnce(Result<AccessTokenInfo, GoogleServiceAuthError>)>;

    /// The fetcher of an access token. It has no state.
    struct FakeFetcher;

    impl AccessTokenFetcherHandle for FakeFetcher {}

    /// The identity manager of the test environment. Each access token request
    /// waits until the test answers it.
    #[derive(Default)]
    struct FakeIdentity {
        /// The token requests that are waiting for an answer, oldest first.
        pending_token_requests: RefCell<VecDeque<TokenCallback>>,
        /// The `(account, token)` of each `RemoveAccessTokenFromCache`.
        removed_from_cache: RefCell<Vec<(String, String)>>,
    }

    impl FakeIdentity {
        /// `WaitForAccessTokenRequestIfNecessaryAndRespondWithTokenForScopes`.
        fn respond_with_token(&self, token: &str) {
            let done = self
                .pending_token_requests
                .borrow_mut()
                .pop_front()
                .expect("an access token request is waiting");
            done(Ok(AccessTokenInfo::new(
                token.to_string(),
                Time::MAX,
                "id_token".to_string(),
            )));
        }

        /// `WaitForAccessTokenRequestIfNecessaryAndRespondWithError`.
        fn respond_with_error(&self, error: GoogleServiceAuthError) {
            let done = self
                .pending_token_requests
                .borrow_mut()
                .pop_front()
                .expect("an access token request is waiting");
            done(Err(error));
        }

        fn pending_token_request_count(&self) -> usize {
            self.pending_token_requests.borrow().len()
        }
    }

    impl DeviceStatisticsIdentityManager for FakeIdentity {
        fn has_account_with_refresh_token(&self, account_id: &str) -> bool {
            account_id == test_account().account_id.to_string()
        }

        fn create_access_token_fetcher(
            &self,
            _account_id: &str,
            done: TokenCallback,
        ) -> Box<dyn AccessTokenFetcherHandle> {
            self.pending_token_requests.borrow_mut().push_back(done);
            Box::new(FakeFetcher)
        }

        fn remove_access_token_from_cache(&self, account_id: &str, access_token: &str) {
            self.removed_from_cache
                .borrow_mut()
                .push((account_id.to_string(), access_token.to_string()));
        }
    }

    /// The loader of a download. It has no state.
    struct FakeLoader;

    impl LoaderHandle for FakeLoader {}

    /// The callback of a download.
    type DownloadCallback = Box<dyn FnOnce(DownloadResult)>;

    /// The network of the test. Each request waits until the test answers it,
    /// and the answers go to the requests in order.
    #[derive(Default)]
    struct FakeNetwork {
        /// The requests that are waiting for an answer, oldest first.
        pending_downloads: RefCell<VecDeque<DownloadCallback>>,
        /// The requests that were sent, with their upload bodies.
        sent: RefCell<Vec<(UploadRequest, Vec<u8>)>>,
    }

    impl FakeNetwork {
        /// Answers the oldest request that waits, as `TestURLLoaderFactory`
        /// does with its response.
        fn respond(&self, download: DownloadResult) {
            let done = self
                .pending_downloads
                .borrow_mut()
                .pop_front()
                .expect("a download is waiting");
            done(download);
        }
    }

    impl DeviceStatisticsNetwork for FakeNetwork {
        fn download_post(
            &self,
            request: UploadRequest,
            upload_body: Vec<u8>,
            done: DownloadCallback,
        ) -> Box<dyn LoaderHandle> {
            self.sent.borrow_mut().push((request, upload_body));
            self.pending_downloads.borrow_mut().push_back(done);
            Box::new(FakeLoader)
        }
    }

    /// The gzip of the test. The tests do not read the upload body, so the
    /// fake returns the bytes unchanged.
    struct FakeGzip;

    impl GzipCompressor for FakeGzip {
        fn gzip_compress(&self, input: &[u8]) -> Vec<u8> {
            input.to_vec()
        }
    }

    /// `identity_test_env_.MakeAccountAvailable(kTestEmail)`.
    fn test_account() -> CoreAccountInfo {
        CoreAccountInfo {
            account_id: CoreAccountId::from_email(TEST_EMAIL),
            gaia: GaiaId::new("test_gaia_id".to_string()),
            email: TEST_EMAIL.to_string(),
            is_under_advanced_protection: false,
        }
    }

    /// `SetOkResponse(client_name)`: the body of a response with one device
    /// info entity.
    fn ok_download(client_name: &str) -> DownloadResult {
        let entity = SyncEntity {
            specifics: Some(EntitySpecifics {
                specifics_variant: Some(EntitySpecifics_SpecificsVariantOneof::DeviceInfo(
                    DeviceInfoSpecifics {
                        client_name: Some(client_name.to_string()),
                        ..Default::default()
                    },
                )),
                ..Default::default()
            }),
            ..Default::default()
        };
        let response = ClientToServerResponse {
            get_updates: Some(GetUpdatesResponse {
                entries: vec![entity],
                ..Default::default()
            }),
            ..Default::default()
        };
        DownloadResult {
            net_error: 0,
            http_response_code: 200,
            body: Some(response.encode()),
        }
    }

    /// `SetUnauthorizedResponse()`: HTTP 401 with an empty body.
    fn unauthorized_download() -> DownloadResult {
        DownloadResult {
            net_error: 0,
            http_response_code: 401,
            body: Some(Vec::new()),
        }
    }

    /// `SetNetworkErrorResponse()`: `net::ERR_FAILED` with no response head.
    fn network_error_download() -> DownloadResult {
        DownloadResult {
            net_error: ERR_FAILED,
            http_response_code: -1,
            body: None,
        }
    }

    /// The identity, the network and the request of one test.
    struct Fixture {
        identity: Rc<FakeIdentity>,
        network: Rc<FakeNetwork>,
        request: DeviceStatisticsRequestImpl,
        done: Rc<Cell<bool>>,
    }

    impl Fixture {
        fn new() -> Self {
            let identity = Rc::new(FakeIdentity::default());
            let network = Rc::new(FakeNetwork::default());
            let request = DeviceStatisticsRequestImpl::new(
                identity.clone(),
                network.clone(),
                Rc::new(FakeGzip),
                "user_agent",
                test_account(),
                url_parse_s1::gurl(TEST_URL),
                API_KEY.to_string(),
            );
            Self {
                identity,
                network,
                request,
                done: Rc::new(Cell::new(false)),
            }
        }

        /// `request.Start(future.GetCallback())`.
        fn start(&mut self) {
            let done = self.done.clone();
            self.request.start(Box::new(move || done.set(true)));
        }

        /// The state of the request, checked with the results that it has.
        fn assert_complete_with_client(&self, client_name: &str) {
            assert!(self.done.get());
            assert_eq!(
                self.request.get_state(),
                DeviceStatisticsRequestState::Complete
            );
            let results = self.request.get_results();
            assert_eq!(results.len(), 1);
            assert_eq!(
                results[0].specifics().device_info().client_name(),
                client_name
            );
        }
    }

    #[test]
    fn should_succeed() {
        let mut fixture = Fixture::new();
        fixture.start();
        assert_eq!(
            fixture.request.get_state(),
            DeviceStatisticsRequestState::InProgress
        );

        fixture.identity.respond_with_token("token");
        fixture.network.respond(ok_download("test_client"));

        fixture.assert_complete_with_client("test_client");
    }

    #[test]
    fn should_handle_auth_error() {
        let mut fixture = Fixture::new();
        fixture.start();

        fixture
            .identity
            .respond_with_error(GoogleServiceAuthError::from_service_unavailable(""));

        assert!(fixture.done.get());
        assert_eq!(
            fixture.request.get_state(),
            DeviceStatisticsRequestState::Failed
        );
    }

    #[test]
    fn should_retry_on_network_error() {
        let mut fixture = Fixture::new();
        fixture.start();

        // The first response is a network error.
        fixture.identity.respond_with_token("token");
        fixture.network.respond(network_error_download());

        // The request retries, which asks for an access token again.
        assert_eq!(fixture.identity.pending_token_request_count(), 1);
        fixture.identity.respond_with_token("token");
        fixture.network.respond(ok_download("test_client"));

        fixture.assert_complete_with_client("test_client");
    }

    #[test]
    fn should_retry_only_once_on_network_error() {
        let mut fixture = Fixture::new();
        fixture.start();

        fixture.identity.respond_with_token("token");
        fixture.network.respond(network_error_download());

        // The request retries exactly once.
        assert_eq!(fixture.identity.pending_token_request_count(), 1);
        fixture.identity.respond_with_token("token");
        fixture.network.respond(network_error_download());

        assert!(fixture.done.get());
        assert_eq!(
            fixture.request.get_state(),
            DeviceStatisticsRequestState::Failed
        );
        assert_eq!(fixture.identity.pending_token_request_count(), 0);
    }

    #[test]
    fn should_retry_on_unauthorized() {
        let mut fixture = Fixture::new();
        fixture.start();

        // The first response is "unauthorized".
        fixture.identity.respond_with_token("token");
        fixture.network.respond(unauthorized_download());

        // The access token is removed from the cache, and a new one is asked
        // for.
        assert_eq!(
            *fixture.identity.removed_from_cache.borrow(),
            vec![(test_account().account_id.to_string(), "token".to_string())]
        );
        assert_eq!(fixture.identity.pending_token_request_count(), 1);
        fixture.identity.respond_with_token("token2");
        fixture.network.respond(ok_download("test_client"));

        fixture.assert_complete_with_client("test_client");
    }

    #[test]
    fn should_retry_only_once_on_unauthorized() {
        let mut fixture = Fixture::new();
        fixture.start();

        fixture.identity.respond_with_token("token");
        fixture.network.respond(unauthorized_download());

        // The request retries with a new access token exactly once.
        assert_eq!(fixture.identity.pending_token_request_count(), 1);
        fixture.identity.respond_with_token("token2");
        fixture.network.respond(unauthorized_download());

        assert!(fixture.done.get());
        assert_eq!(
            fixture.request.get_state(),
            DeviceStatisticsRequestState::Failed
        );
        assert_eq!(fixture.identity.removed_from_cache.borrow().len(), 1);
    }
}
