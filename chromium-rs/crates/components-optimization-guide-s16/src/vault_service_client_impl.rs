// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/trusted_vault/vault_service_client_impl.{h,cc}`.
//!
//! `VaultServiceClientImpl` is the production `VaultServiceClient`, which
//! sends its requests through [`TrustedVaultRequest`].
//!
//! The C++ takes a `network::PendingSharedURLLoaderFactory` and creates the
//! `SharedURLLoaderFactory` from it on first use. No Rust type for the pending
//! factory exists in the workspace, so the constructor takes a closure that
//! returns the factory, and the closure runs at the same time as the C++
//! `SharedURLLoaderFactory::Create`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::time::TimeDelta;
use chromium_proto::components::trusted_vault::proto::recovery_key_store::{
    ListVaultsResponse, Vault,
};
use chromium_proto::wire::Message;
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_trusted_vault_s1::trusted_vault_access_token_fetcher::TrustedVaultAccessTokenFetcher;
use components_trusted_vault_s2::trusted_vault_connection::Request;
use components_trusted_vault_s3::trusted_vault_request::{
    CompletionCallback, HttpMethod, HttpStatus, RecordFetchStatusCallback, TrustedVaultRequest,
    UrlLoaderFactory,
};
use components_trusted_vault_s4::vault_service_client::{
    ListVaultsCallback, UpdateVaultCallback, VaultServiceClient,
};
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use net_base_s1::url_util::append_query_parameter;
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;

/// `TrustedVaultAccessTokenFetcher` as the requests take it.
type AccessTokenFetcher =
    Box<dyn TrustedVaultAccessTokenFetcher<AccessTokenInfo = AccessTokenInfo>>;

/// Creates the URL loader factory: the C++ `SharedURLLoaderFactory::Create`
/// of a `PendingSharedURLLoaderFactory`.
pub type CreateUrlLoaderFactory = Box<dyn FnOnce() -> Rc<dyn UrlLoaderFactory>>;

/// `ProcessUpdateVaultResponse`: passes the status on, and ignores the body.
fn process_update_vault_response(
    callback: UpdateVaultCallback,
    http_status: HttpStatus,
    _body: &[u8],
) {
    callback(http_status);
}

/// The request that `UpdateVault` returns. Dropping it cancels the request.
struct UpdateVaultRequest {
    _request: Rc<TrustedVaultRequest>,
}

impl Request for UpdateVaultRequest {}

/// The state of a paginated `listVaults` request, shared with the callbacks
/// of the HTTP requests. The callbacks hold a `Weak`, so dropping the
/// `ListVaultsRequest` drops the state, and then no callback runs.
struct ListVaultsState {
    account_id: CoreAccountId,
    url_loader_factory: Rc<dyn UrlLoaderFactory>,
    access_token_fetcher: AccessTokenFetcher,
    record_fetch_status_callback: Option<RecordFetchStatusCallback>,
    callback: Option<ListVaultsCallback>,
    vaults: Vec<Vault>,
    /// The HTTP request in progress. Replaced on each page.
    request: Option<Rc<TrustedVaultRequest>>,
}

/// `ListVaultsRequest`: a paginated request to the `listVaults` endpoint.
pub struct ListVaultsRequest {
    state: Rc<RefCell<ListVaultsState>>,
}

impl Request for ListVaultsRequest {}

/// `ListVaultsRequest::StartOrContinueRequest`.
fn start_or_continue_request(state: &Rc<RefCell<ListVaultsState>>, next_page_token: Option<&str>) {
    const LIST_VAULTS_URL: &str =
        "https://cryptauthvault.googleapis.com/v1/vaults?use_case=13&challenge_not_required=1";
    let request_url: GURL = gurl(LIST_VAULTS_URL);

    let request = {
        let guard = state.borrow();
        let url = match next_page_token {
            Some(token) => {
                append_query_parameter(&Url::default(), &request_url, "page_token", token)
            }
            None => request_url,
        };
        Rc::new(TrustedVaultRequest::new(
            guard.account_id.clone(),
            HttpMethod::Get,
            url,
            // For GET requests the serialized request proto is absent.
            None,
            // Zero: the request is not retried.
            TimeDelta::from_secs(0),
            Rc::clone(&guard.url_loader_factory),
            guard.access_token_fetcher.clone_fetcher(),
            guard.record_fetch_status_callback.clone(),
            /*retry_on_network_change=*/ true,
        ))
    };

    // The previous request is replaced. Its drop happens after the borrow ends.
    let previous = state.borrow_mut().request.replace(Rc::clone(&request));
    drop(previous);

    // The state is only weakly held by the callback: this object owns `request`,
    // and dropping `request` cancels the callbacks.
    let weak: Weak<RefCell<ListVaultsState>> = Rc::downgrade(state);
    let on_complete: CompletionCallback =
        Box::new(move |http_status: HttpStatus, body: Vec<u8>| {
            if let Some(state) = weak.upgrade() {
                process_list_vaults_response(&state, http_status, &body);
            }
        });
    request.fetch_access_token_and_send_request(on_complete);
}

/// `ListVaultsRequest::ProcessResponse`.
fn process_list_vaults_response(
    state: &Rc<RefCell<ListVaultsState>>,
    http_status: HttpStatus,
    body: &[u8],
) {
    if http_status != HttpStatus::Success {
        finish_list_vaults(state, Err(http_status));
        return;
    }
    let Ok(response) = ListVaultsResponse::decode(body) else {
        finish_list_vaults(state, Err(HttpStatus::OtherError));
        return;
    };
    let next_page_token = response.next_page_token.clone();
    state.borrow_mut().vaults.extend(response.vaults);
    if !next_page_token.is_empty() {
        start_or_continue_request(state, Some(&next_page_token));
        return;
    }
    let vaults = std::mem::take(&mut state.borrow_mut().vaults);
    finish_list_vaults(state, Ok(vaults));
}

/// Runs the callback once, after the state is no longer borrowed.
fn finish_list_vaults(
    state: &Rc<RefCell<ListVaultsState>>,
    result: Result<Vec<Vault>, HttpStatus>,
) {
    let callback = state.borrow_mut().callback.take();
    if let Some(callback) = callback {
        callback(result);
    }
}

impl ListVaultsRequest {
    /// `ListVaultsRequest(account_id, url_loader_factory, access_token_fetcher,
    /// record_fetch_status_callback, callback)`. Starts the first page.
    pub fn new(
        account_id: CoreAccountId,
        url_loader_factory: Rc<dyn UrlLoaderFactory>,
        access_token_fetcher: AccessTokenFetcher,
        record_fetch_status_callback: Option<RecordFetchStatusCallback>,
        callback: ListVaultsCallback,
    ) -> Self {
        let state = Rc::new(RefCell::new(ListVaultsState {
            account_id,
            url_loader_factory,
            access_token_fetcher,
            record_fetch_status_callback,
            callback: Some(callback),
            vaults: Vec::new(),
            request: None,
        }));
        start_or_continue_request(&state, None);
        Self { state }
    }
}

impl Drop for ListVaultsRequest {
    fn drop(&mut self) {
        // The HTTP request is cancelled by dropping the state, which owns it.
        // Taking it out first keeps the drop out of any borrow.
        let request = self.state.borrow_mut().request.take();
        drop(request);
    }
}

/// `VaultServiceClientImpl`: the production `VaultServiceClient`.
pub struct VaultServiceClientImpl {
    create_url_loader_factory: Option<CreateUrlLoaderFactory>,
    access_token_fetcher: AccessTokenFetcher,
    url_loader_factory: Option<Rc<dyn UrlLoaderFactory>>,
}

impl VaultServiceClientImpl {
    /// `VaultServiceClientImpl(pending_url_loader_factory, access_token_fetcher)`.
    /// The factory is created on first use.
    pub fn new(
        create_url_loader_factory: CreateUrlLoaderFactory,
        access_token_fetcher: AccessTokenFetcher,
    ) -> Self {
        Self {
            create_url_loader_factory: Some(create_url_loader_factory),
            access_token_fetcher,
            url_loader_factory: None,
        }
    }

    /// `GetOrCreateURLLoaderFactory`.
    ///
    /// # Panics
    ///
    /// Panics if the factory was taken before and not created, which the C++
    /// `CHECK(pending_url_loader_factory_)` also rejects.
    fn get_or_create_url_loader_factory(&mut self) -> Rc<dyn UrlLoaderFactory> {
        if let Some(factory) = &self.url_loader_factory {
            return Rc::clone(factory);
        }
        let create = self
            .create_url_loader_factory
            .take()
            .expect("CHECK(pending_url_loader_factory_) failed");
        let factory = create();
        self.url_loader_factory = Some(Rc::clone(&factory));
        factory
    }
}

impl VaultServiceClient for VaultServiceClientImpl {
    /// `UpdateVault`: PATCH to `/v1/vaults/0`, with the serialized vault.
    fn update_vault(
        &mut self,
        account_id: &CoreAccountId,
        vault: &Vault,
        record_fetch_status_callback: Option<RecordFetchStatusCallback>,
        callback: UpdateVaultCallback,
    ) -> Box<dyn Request> {
        // The "/0" suffix is required but ignored.
        let url: GURL = gurl("https://cryptauthvault.googleapis.com/v1/vaults/0");
        let factory = self.get_or_create_url_loader_factory();
        let request = Rc::new(TrustedVaultRequest::new(
            account_id.clone(),
            HttpMethod::Patch,
            url,
            Some(vault.encode()),
            // Zero: the request is not retried.
            TimeDelta::from_secs(0),
            factory,
            self.access_token_fetcher.clone_fetcher(),
            record_fetch_status_callback,
            /*retry_on_network_change=*/ false,
        ));
        let on_complete: CompletionCallback =
            Box::new(move |http_status: HttpStatus, body: Vec<u8>| {
                process_update_vault_response(callback, http_status, &body);
            });
        request.fetch_access_token_and_send_request(on_complete);
        Box::new(UpdateVaultRequest { _request: request })
    }

    /// `ListVaults`: a paginated GET of the vaults of `account_id`.
    fn list_vaults(
        &mut self,
        account_id: &CoreAccountId,
        record_fetch_status_callback: Option<RecordFetchStatusCallback>,
        callback: ListVaultsCallback,
    ) -> Box<dyn Request> {
        let factory = self.get_or_create_url_loader_factory();
        Box::new(ListVaultsRequest::new(
            account_id.clone(),
            factory,
            self.access_token_fetcher.clone_fetcher(),
            record_fetch_status_callback,
            callback,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::Time;
    use chromium_proto::components::trusted_vault::proto::recovery_key_store::{
        ApplicationKey, ChromeOsMetadata, VaultParameters, Vault_PlatformMetadataOneof,
    };
    use chromium_proto::wire::Message;
    use components_trusted_vault_s1::trusted_vault_access_token_fetcher::{
        FetchingError, TokenCallback,
    };
    use components_trusted_vault_s3::trusted_vault_request::{
        UrlLoadResult, UrlLoader, UrlLoaderRequest,
    };
    use std::cell::Cell;

    const NET_OK: i32 = 0;
    const NET_FAILED: i32 = -2;
    const NET_NETWORK_CHANGED: i32 = -21;
    const HTTP_OK: i32 = 200;
    const HTTP_BAD_REQUEST: i32 = 400;
    const HTTP_INTERNAL_SERVER_ERROR: i32 = 500;

    const UPDATE_VAULT_URL: &str = "https://cryptauthvault.googleapis.com/v1/vaults/0?alt=proto";
    const LIST_VAULTS_URL: &str = "https://cryptauthvault.googleapis.com/v1/vaults";
    const BACKEND_PUBLIC_KEY_1: &[u8] = b"backend-public-key-1";
    const VAULT_HANDLE_1: &[u8] = b"vault-handle-1";
    const BACKEND_PUBLIC_KEY_2: &[u8] = b"backend-public-key-2";
    const VAULT_HANDLE_2: &[u8] = b"vault-handle-2";

    /// A request that the fake loader has not answered yet.
    struct PendingRequest {
        id: u64,
        request: UrlLoaderRequest,
        on_complete: Box<dyn FnOnce(UrlLoadResult)>,
    }

    #[derive(Default)]
    struct FakeLoaderState {
        next_id: Cell<u64>,
        total_requests: Cell<usize>,
        pending: RefCell<Vec<PendingRequest>>,
    }

    /// Stands in for `network::TestURLLoaderFactory`: it keeps the requests
    /// until a test answers them. A loader that is dropped removes its request.
    #[derive(Default)]
    struct FakeUrlLoaderFactory {
        state: Rc<FakeLoaderState>,
    }

    struct FakeUrlLoader {
        id: u64,
        state: Weak<FakeLoaderState>,
    }

    impl UrlLoader for FakeUrlLoader {}

    impl Drop for FakeUrlLoader {
        fn drop(&mut self) {
            let Some(state) = self.state.upgrade() else {
                return;
            };
            let removed = {
                let mut pending = state.pending.borrow_mut();
                pending
                    .iter()
                    .position(|p| p.id == self.id)
                    .map(|index| pending.remove(index))
            };
            drop(removed);
        }
    }

    impl UrlLoaderFactory for FakeUrlLoaderFactory {
        fn download_to_string_of_unbounded_size(
            &self,
            request: UrlLoaderRequest,
            on_complete: Box<dyn FnOnce(UrlLoadResult)>,
        ) -> Box<dyn UrlLoader> {
            let id = self.state.next_id.get() + 1;
            self.state.next_id.set(id);
            self.state
                .total_requests
                .set(self.state.total_requests.get() + 1);
            self.state.pending.borrow_mut().push(PendingRequest {
                id,
                request,
                on_complete,
            });
            Box::new(FakeUrlLoader {
                id,
                state: Rc::downgrade(&self.state),
            })
        }
    }

    impl FakeUrlLoaderFactory {
        /// `SimulateResponseForPendingRequest` with a URL prefix. Returns false
        /// if no pending request has the prefix. The request is answered after
        /// it has been removed, so the answer may start new requests.
        fn simulate(&self, url_prefix: &str, result: UrlLoadResult) -> bool {
            let found = {
                let mut pending = self.state.pending.borrow_mut();
                pending
                    .iter()
                    .position(|p| p.request.url.spec().starts_with(url_prefix.as_bytes()))
                    .map(|index| pending.remove(index))
            };
            let Some(found) = found else {
                return false;
            };
            (found.on_complete)(result);
            true
        }

        fn ok(&self, url_prefix: &str, body: &[u8]) -> bool {
            self.simulate(
                url_prefix,
                UrlLoadResult {
                    response_code: HTTP_OK,
                    net_error: NET_OK,
                    body: Some(body.to_vec()),
                },
            )
        }

        fn http_error(&self, url_prefix: &str, response_code: i32) -> bool {
            self.simulate(
                url_prefix,
                UrlLoadResult {
                    response_code,
                    net_error: NET_OK,
                    body: Some(Vec::new()),
                },
            )
        }

        fn network_error(&self, url_prefix: &str, net_error: i32) -> bool {
            self.simulate(
                url_prefix,
                UrlLoadResult {
                    response_code: 0,
                    net_error,
                    body: None,
                },
            )
        }

        fn pending_count(&self) -> usize {
            self.state.pending.borrow().len()
        }

        fn total_requests(&self) -> usize {
            self.state.total_requests.get()
        }

        /// The first pending request, if there is exactly one.
        fn single_pending_url(&self) -> Option<(String, String, Vec<u8>)> {
            let pending = self.state.pending.borrow();
            if pending.len() != 1 {
                return None;
            }
            let request = &pending[0].request;
            Some((
                String::from_utf8_lossy(request.url.spec()).into_owned(),
                request.method.to_owned(),
                request
                    .upload
                    .as_ref()
                    .map(|(body, _)| body.clone())
                    .unwrap_or_default(),
            ))
        }
    }

    /// Stands in for `FakeTrustedVaultAccessTokenFetcher`. It answers at once.
    #[derive(Clone)]
    struct FakeAccessTokenFetcher {
        result: Result<AccessTokenInfo, FetchingError>,
    }

    impl TrustedVaultAccessTokenFetcher for FakeAccessTokenFetcher {
        type AccessTokenInfo = AccessTokenInfo;

        fn fetch_access_token(
            &mut self,
            _account_id: &CoreAccountId,
            callback: TokenCallback<AccessTokenInfo>,
        ) {
            callback(self.result.clone());
        }

        fn clone_fetcher(
            &self,
        ) -> Box<dyn TrustedVaultAccessTokenFetcher<AccessTokenInfo = AccessTokenInfo>> {
            Box::new(self.clone())
        }
    }

    fn token_info() -> AccessTokenInfo {
        AccessTokenInfo::new("test access token".to_owned(), Time::MAX, String::new())
    }

    /// The result of a future: the value that the callback received.
    type Slot<T> = Rc<RefCell<Option<T>>>;

    fn list_callback(slot: &Slot<Result<Vec<Vault>, HttpStatus>>) -> ListVaultsCallback {
        let slot = Rc::clone(slot);
        Box::new(move |result| {
            *slot.borrow_mut() = Some(result);
        })
    }

    fn update_callback(slot: &Slot<HttpStatus>) -> UpdateVaultCallback {
        let slot = Rc::clone(slot);
        Box::new(move |status| {
            *slot.borrow_mut() = Some(status);
        })
    }

    struct Fixture {
        loader: Rc<FakeUrlLoaderFactory>,
        client: VaultServiceClientImpl,
    }

    impl Fixture {
        fn new() -> Self {
            Self::with_token(Ok(token_info()))
        }

        fn with_token(token: Result<AccessTokenInfo, FetchingError>) -> Self {
            let loader = Rc::new(FakeUrlLoaderFactory::default());
            let factory: Rc<dyn UrlLoaderFactory> = Rc::clone(&loader) as Rc<dyn UrlLoaderFactory>;
            let client = VaultServiceClientImpl::new(
                Box::new(move || factory),
                Box::new(FakeAccessTokenFetcher { result: token }),
            );
            Self { loader, client }
        }
    }

    fn make_vault() -> Vault {
        Vault {
            application_keys: vec![ApplicationKey {
                key_name: "security_domain_member_key_encrypted_locally".to_owned(),
                ..ApplicationKey::default()
            }],
            platform_metadata: Some(Vault_PlatformMetadataOneof::ChromeOsMetadata(
                ChromeOsMetadata {
                    device_id: b"test device id".to_vec(),
                    ..ChromeOsMetadata::default()
                },
            )),
            ..Vault::default()
        }
    }

    fn vault_with(public_key: &[u8], handle: &[u8]) -> Vault {
        Vault {
            vault_parameters: Some(VaultParameters {
                backend_public_key: public_key.to_vec(),
                vault_handle: handle.to_vec(),
                ..VaultParameters::default()
            }),
            ..Vault::default()
        }
    }

    fn list_response(vaults: Vec<Vault>, next_page_token: &str) -> Vec<u8> {
        ListVaultsResponse {
            vaults,
            next_page_token: next_page_token.to_owned(),
            ..ListVaultsResponse::default()
        }
        .encode()
    }

    #[test]
    fn should_update_vault_and_handle_success() {
        let mut fixture = Fixture::new();
        let request_proto = make_vault();
        let slot: Slot<HttpStatus> = Rc::default();
        let recorded = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&recorded);
        let record: RecordFetchStatusCallback = Rc::new(move |code, net| {
            sink.borrow_mut().push((code, net));
        });

        let _request = fixture.client.update_vault(
            &CoreAccountId::default(),
            &request_proto,
            Some(record),
            update_callback(&slot),
        );

        let (url, method, body) = fixture.loader.single_pending_url().expect("one request");
        assert_eq!(method, "PATCH");
        assert_eq!(url, UPDATE_VAULT_URL);
        assert_eq!(Vault::decode(&body).expect("decodes"), request_proto);

        assert!(fixture.loader.ok(UPDATE_VAULT_URL, &[]));
        assert_eq!(*slot.borrow(), Some(HttpStatus::Success));
        assert_eq!(*recorded.borrow(), vec![(HTTP_OK, NET_OK)]);
    }

    #[test]
    fn should_handle_update_vault_errors() {
        // HTTP error.
        {
            let mut fixture = Fixture::new();
            let slot: Slot<HttpStatus> = Rc::default();
            let _request = fixture.client.update_vault(
                &CoreAccountId::default(),
                &make_vault(),
                None,
                update_callback(&slot),
            );
            assert!(fixture
                .loader
                .http_error(UPDATE_VAULT_URL, HTTP_BAD_REQUEST));
            assert_eq!(*slot.borrow(), Some(HttpStatus::BadRequest));
        }
        // Network errors, including a network change, which is not retried for updates.
        for net_error in [NET_FAILED, NET_NETWORK_CHANGED] {
            let mut fixture = Fixture::new();
            let slot: Slot<HttpStatus> = Rc::default();
            let _request = fixture.client.update_vault(
                &CoreAccountId::default(),
                &make_vault(),
                None,
                update_callback(&slot),
            );
            assert!(fixture.loader.network_error(UPDATE_VAULT_URL, net_error));
            assert_eq!(*slot.borrow(), Some(HttpStatus::NetworkError));
            assert_eq!(fixture.loader.pending_count(), 0);
        }
        // Access token fetch error.
        {
            let mut fixture = Fixture::with_token(Err(FetchingError::PersistentAuthError));
            let initial_requests = fixture.loader.total_requests();
            let slot: Slot<HttpStatus> = Rc::default();
            let _request = fixture.client.update_vault(
                &CoreAccountId::default(),
                &make_vault(),
                None,
                update_callback(&slot),
            );
            assert_eq!(
                *slot.borrow(),
                Some(HttpStatus::PersistentAccessTokenFetchError)
            );
            assert_eq!(fixture.loader.total_requests(), initial_requests);
        }
    }

    #[test]
    fn should_list_vaults() {
        let mut fixture = Fixture::new();
        let slot: Slot<Result<Vec<Vault>, HttpStatus>> = Rc::default();
        let _request =
            fixture
                .client
                .list_vaults(&CoreAccountId::default(), None, list_callback(&slot));
        let (url, method, _) = fixture.loader.single_pending_url().expect("one request");
        assert_eq!(method, "GET");
        assert_eq!(
            url,
            "https://cryptauthvault.googleapis.com/v1/vaults?use_case=13&challenge_not_required=1&alt=proto"
        );

        let body = list_response(vec![vault_with(BACKEND_PUBLIC_KEY_1, VAULT_HANDLE_1)], "");
        assert!(fixture.loader.ok(LIST_VAULTS_URL, &body));

        let result = slot.borrow_mut().take().expect("finished");
        let vaults = result.expect("listed");
        assert_eq!(vaults.len(), 1);
        let parameters = vaults[0].vault_parameters.as_ref().expect("parameters");
        assert_eq!(parameters.backend_public_key, BACKEND_PUBLIC_KEY_1);
        assert_eq!(parameters.vault_handle, VAULT_HANDLE_1);
    }

    #[test]
    fn should_list_vaults_with_pagination() {
        let mut fixture = Fixture::new();
        let recorded = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&recorded);
        let record: RecordFetchStatusCallback = Rc::new(move |code, net| {
            sink.borrow_mut().push((code, net));
        });
        let slot: Slot<Result<Vec<Vault>, HttpStatus>> = Rc::default();
        let _request = fixture.client.list_vaults(
            &CoreAccountId::default(),
            Some(record),
            list_callback(&slot),
        );

        let body = list_response(
            vec![vault_with(BACKEND_PUBLIC_KEY_1, VAULT_HANDLE_1)],
            "next-page-token",
        );
        let (url, _, _) = fixture.loader.single_pending_url().expect("first page");
        assert_eq!(
            url,
            "https://cryptauthvault.googleapis.com/v1/vaults?use_case=13&challenge_not_required=1&alt=proto"
        );
        assert!(fixture.loader.ok(LIST_VAULTS_URL, &body));
        assert!(slot.borrow().is_none());

        let body = list_response(vec![vault_with(BACKEND_PUBLIC_KEY_2, VAULT_HANDLE_2)], "");
        let (url, _, _) = fixture.loader.single_pending_url().expect("second page");
        assert_eq!(
            url,
            "https://cryptauthvault.googleapis.com/v1/vaults?use_case=13&challenge_not_required=1&page_token=next-page-token&alt=proto"
        );
        assert!(fixture.loader.ok(LIST_VAULTS_URL, &body));

        assert_eq!(
            *recorded.borrow(),
            vec![(HTTP_OK, NET_OK), (HTTP_OK, NET_OK)]
        );
        let vaults = slot.borrow_mut().take().expect("finished").expect("listed");
        assert_eq!(vaults.len(), 2);
        let first = vaults[0].vault_parameters.as_ref().expect("parameters");
        assert_eq!(first.backend_public_key, BACKEND_PUBLIC_KEY_1);
        assert_eq!(first.vault_handle, VAULT_HANDLE_1);
        let second = vaults[1].vault_parameters.as_ref().expect("parameters");
        assert_eq!(second.backend_public_key, BACKEND_PUBLIC_KEY_2);
        assert_eq!(second.vault_handle, VAULT_HANDLE_2);
    }

    #[test]
    fn should_handle_list_vaults_errors() {
        // First-page HTTP error.
        {
            let mut fixture = Fixture::new();
            let slot: Slot<Result<Vec<Vault>, HttpStatus>> = Rc::default();
            let _request =
                fixture
                    .client
                    .list_vaults(&CoreAccountId::default(), None, list_callback(&slot));
            assert!(fixture.loader.http_error(LIST_VAULTS_URL, HTTP_BAD_REQUEST));
            assert_eq!(slot.borrow_mut().take(), Some(Err(HttpStatus::BadRequest)));
        }
        // Network error.
        {
            let mut fixture = Fixture::new();
            let slot: Slot<Result<Vec<Vault>, HttpStatus>> = Rc::default();
            let _request =
                fixture
                    .client
                    .list_vaults(&CoreAccountId::default(), None, list_callback(&slot));
            assert!(fixture.loader.network_error(LIST_VAULTS_URL, NET_FAILED));
            assert_eq!(
                slot.borrow_mut().take(),
                Some(Err(HttpStatus::NetworkError))
            );
        }
        // Corrupted protobuf response.
        {
            let mut fixture = Fixture::new();
            let slot: Slot<Result<Vec<Vault>, HttpStatus>> = Rc::default();
            let _request =
                fixture
                    .client
                    .list_vaults(&CoreAccountId::default(), None, list_callback(&slot));
            assert!(fixture.loader.ok(LIST_VAULTS_URL, b"This is not a proto"));
            assert_eq!(slot.borrow_mut().take(), Some(Err(HttpStatus::OtherError)));
        }
        // Second-page failure mid-pagination.
        {
            let mut fixture = Fixture::new();
            let slot: Slot<Result<Vec<Vault>, HttpStatus>> = Rc::default();
            let _request =
                fixture
                    .client
                    .list_vaults(&CoreAccountId::default(), None, list_callback(&slot));
            let page_1 = list_response(
                vec![vault_with(BACKEND_PUBLIC_KEY_1, b"")],
                "next-page-token",
            );
            assert!(fixture.loader.ok(LIST_VAULTS_URL, &page_1));
            assert!(slot.borrow().is_none());
            assert!(fixture
                .loader
                .http_error(LIST_VAULTS_URL, HTTP_INTERNAL_SERVER_ERROR));
            assert_eq!(slot.borrow_mut().take(), Some(Err(HttpStatus::OtherError)));
        }
        // Access token fetch error.
        {
            let mut fixture = Fixture::with_token(Err(FetchingError::PersistentAuthError));
            let initial_requests = fixture.loader.total_requests();
            let slot: Slot<Result<Vec<Vault>, HttpStatus>> = Rc::default();
            let _request =
                fixture
                    .client
                    .list_vaults(&CoreAccountId::default(), None, list_callback(&slot));
            assert_eq!(
                slot.borrow_mut().take(),
                Some(Err(HttpStatus::PersistentAccessTokenFetchError))
            );
            assert_eq!(fixture.loader.total_requests(), initial_requests);
        }
    }

    #[test]
    fn should_cancel_list_vaults_mid_pagination() {
        let mut fixture = Fixture::new();
        let calls = Rc::new(Cell::new(0));
        let counter = Rc::clone(&calls);
        let callback: ListVaultsCallback = Box::new(move |_| counter.set(counter.get() + 1));
        let request = fixture
            .client
            .list_vaults(&CoreAccountId::default(), None, callback);
        let page_1 = list_response(
            vec![vault_with(BACKEND_PUBLIC_KEY_1, b"")],
            "next-page-token",
        );
        assert!(fixture.loader.ok(LIST_VAULTS_URL, &page_1));
        assert_eq!(fixture.loader.pending_count(), 1);
        drop(request);
        assert_eq!(fixture.loader.pending_count(), 0);
        assert_eq!(calls.get(), 0);
    }
}
