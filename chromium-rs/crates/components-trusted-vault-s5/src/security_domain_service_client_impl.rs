// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/trusted_vault/security_domain_service_client_impl.{h,cc}`.
//!
//! `SecurityDomainServiceClientImpl` is the production
//! [`SecurityDomainServiceClient`]. Each method builds one
//! [`TrustedVaultRequest`] and returns it as the request handle. Dropping the
//! handle cancels the request.
//!
//! The pending and shared `network::SharedURLLoaderFactory` are both
//! `Rc<dyn UrlLoaderFactory>` here. The C++ converts the pending factory on
//! first use, so that it binds to the sequence that makes the requests. The
//! Rust port keeps that order: the pending factory is moved into the shared
//! slot on first use.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use chromium_base::time::TimeDelta;
use chromium_proto::components::trusted_vault::proto::vault::{
    GetCurrentGaiaPasswordEncryptionKeyDataResponse, JoinSecurityDomainsErrorDetail,
    JoinSecurityDomainsRequest, JoinSecurityDomainsResponse, ListProductKeysResponse,
    ListSecurityDomainMembersResponse, RPCStatus, RotateSharedKeyRequest, RotateSharedKeyResponse,
    SecurityDomain, SecurityDomainMember, SecurityDomainMember_MemberType, StoreProductKeyRequest,
    StoreProductKeyResponse,
};
use chromium_proto::wire::Message;
use components_feed_s2::security_domain_service_client::{
    GetCurrentGaiaPasswordEncryptionKeyDataCallback, GetSecurityDomainCallback,
    GetSecurityDomainMemberCallback, JoinSecurityDomainsCallback, JoinSecurityDomainsResult,
    ListProductKeysCallback, ListSecurityDomainMembersCallback,
    ListSecurityDomainMembersPageCallback, RotateSharedKeyCallback, SecurityDomainServiceClient,
    StoreProductKeyCallback,
};
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_trusted_vault_s1::standalone_trusted_vault_server_constants::{
    get_download_gaia_password_public_key_url, get_get_security_domain_member_url,
    get_get_security_domain_url, get_join_security_domain_url, get_list_product_keys_url,
    get_list_security_domain_members_url, get_rotate_shared_key_url, get_store_product_key_url,
    JOIN_SECURITY_DOMAINS_ERROR_DETAIL_TYPE_URL,
};
use components_trusted_vault_s1::trusted_vault_access_token_fetcher::TrustedVaultAccessTokenFetcher;
use components_trusted_vault_s1::trusted_vault_server_constants::SecurityDomainId;
use components_trusted_vault_s2::trusted_vault_connection::Request as TrustedVaultRequestTrait;
use components_trusted_vault_s3::trusted_vault_request::{
    CompletionCallback, HttpMethod, HttpStatus, RecordFetchStatusCallback, TrustedVaultRequest,
    UrlLoaderFactory,
};
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use url_s2::gurl::GURL;

type AccessTokenFetcherBox =
    Box<dyn TrustedVaultAccessTokenFetcher<AccessTokenInfo = AccessTokenInfo>>;

/// `ProcessJoinSecurityDomainsResponse`. A conflict answer whose details carry
/// an already existing response is a success with `already_exists` set.
fn process_join_security_domains_response(
    callback: JoinSecurityDomainsCallback,
    http_status: HttpStatus,
    response_body: &[u8],
) {
    if http_status == HttpStatus::Conflict {
        if let Ok(rpc_status) = RPCStatus::decode(response_body) {
            for status_detail in &rpc_status.details {
                if status_detail.type_url != JOIN_SECURITY_DOMAINS_ERROR_DETAIL_TYPE_URL {
                    continue;
                }
                let error_detail =
                    match JoinSecurityDomainsErrorDetail::decode(&status_detail.value) {
                        Ok(error_detail) => error_detail,
                        Err(_) => break,
                    };
                let Some(response) = error_detail.already_exists_response else {
                    break;
                };
                callback(Ok(JoinSecurityDomainsResult {
                    response,
                    already_exists: true,
                }));
                return;
            }
        }
    }

    if http_status != HttpStatus::Success {
        callback(Err(http_status));
        return;
    }

    match JoinSecurityDomainsResponse::decode(response_body) {
        Ok(response) => callback(Ok(JoinSecurityDomainsResult {
            response,
            already_exists: false,
        })),
        Err(_) => callback(Err(HttpStatus::OtherError)),
    }
}

/// `ProcessProtoResponse<ResponseProto>`: turns the completion of a request into
/// a callback that gets the parsed response.
fn process_proto_response<R: Message>(
    callback: Box<dyn FnOnce(Result<R, HttpStatus>)>,
) -> CompletionCallback {
    Box::new(move |http_status, response_body| {
        if http_status != HttpStatus::Success {
            callback(Err(http_status));
            return;
        }
        match R::decode(&response_body) {
            Ok(response) => callback(Ok(response)),
            Err(_) => callback(Err(HttpStatus::OtherError)),
        }
    })
}

/// The state of a `ListSecurityDomainMembersRequest`, which is shared between
/// the handle and the callbacks of its pages.
struct ListSecurityDomainMembersState {
    security_domain: SecurityDomainId,
    trusted_vault_service_url: GURL,
    recovery_factor_filter: BTreeSet<SecurityDomainMember_MemberType>,
    force_strong_read: bool,
    max_retry_duration: TimeDelta,
    account_id: CoreAccountId,
    url_loader_factory: Rc<dyn UrlLoaderFactory>,
    access_token_fetcher: AccessTokenFetcherBox,
    record_fetch_status_callback: RecordFetchStatusCallback,
    page_callback: Option<ListSecurityDomainMembersPageCallback>,
    completion_callback: Option<ListSecurityDomainMembersCallback>,
    /// The request of the current page. Replaced for each page.
    request: Option<TrustedVaultRequest>,
}

/// `ListSecurityDomainMembersRequest`: fetches the pages of the members in a
/// loop. The first page starts when the request is created. Dropping the
/// request cancels the page in progress.
pub struct ListSecurityDomainMembersRequest {
    /// Owned here only: dropping the handle drops the state and so the
    /// request in progress.
    _state: Rc<RefCell<ListSecurityDomainMembersState>>,
}

impl ListSecurityDomainMembersRequest {
    /// `ListSecurityDomainMembersRequest::ListSecurityDomainMembersRequest`.
    #[allow(clippy::too_many_arguments)]
    fn new(
        security_domain: SecurityDomainId,
        trusted_vault_service_url: GURL,
        recovery_factor_filter: BTreeSet<SecurityDomainMember_MemberType>,
        force_strong_read: bool,
        max_retry_duration: TimeDelta,
        account_id: CoreAccountId,
        url_loader_factory: Rc<dyn UrlLoaderFactory>,
        access_token_fetcher: AccessTokenFetcherBox,
        record_fetch_status_callback: RecordFetchStatusCallback,
        page_callback: ListSecurityDomainMembersPageCallback,
        completion_callback: ListSecurityDomainMembersCallback,
    ) -> Self {
        let state = Rc::new(RefCell::new(ListSecurityDomainMembersState {
            security_domain,
            trusted_vault_service_url,
            recovery_factor_filter,
            force_strong_read,
            max_retry_duration,
            account_id,
            url_loader_factory,
            access_token_fetcher,
            record_fetch_status_callback,
            page_callback: Some(page_callback),
            completion_callback: Some(completion_callback),
            request: None,
        }));
        start_or_continue_request(&state, None);
        Self { _state: state }
    }
}

impl TrustedVaultRequestTrait for ListSecurityDomainMembersRequest {}

/// `ListSecurityDomainMembersRequest::StartOrContinueRequest`.
fn start_or_continue_request(
    state: &Rc<RefCell<ListSecurityDomainMembersState>>,
    next_page_token: Option<&str>,
) {
    let (request, weak) = {
        let s = state.borrow();
        let request = TrustedVaultRequest::new(
            s.account_id.clone(),
            HttpMethod::Get,
            get_list_security_domain_members_url(
                &s.trusted_vault_service_url,
                &BTreeSet::from([s.security_domain]),
                &s.recovery_factor_filter,
                next_page_token,
                s.force_strong_read,
            ),
            None,
            s.max_retry_duration,
            s.url_loader_factory.clone(),
            s.access_token_fetcher.clone_fetcher(),
            Some(s.record_fetch_status_callback.clone()),
            true,
        );
        (request, Rc::downgrade(state))
    };
    // Unretained in C++: this object owns `request_`, and when it is deleted the
    // URL loader is deleted, so the callback is canceled. The weak pointer
    // gives the same behaviour here.
    request.fetch_access_token_and_send_request(Box::new(move |http_status, response_body| {
        process_response(&weak, http_status, &response_body);
    }));
    // The old request is dropped after the borrow ends, as `request_ = ...` does.
    let old = state.borrow_mut().request.replace(request);
    drop(old);
}

/// `ListSecurityDomainMembersRequest::ProcessResponse`.
fn process_response(
    weak: &Weak<RefCell<ListSecurityDomainMembersState>>,
    http_status: HttpStatus,
    response_body: &[u8],
) {
    let Some(state) = weak.upgrade() else {
        return;
    };
    if http_status != HttpStatus::Success {
        let completion = state.borrow_mut().completion_callback.take();
        drop(state);
        if let Some(completion) = completion {
            completion(http_status);
        }
        return;
    }

    let response = match ListSecurityDomainMembersResponse::decode(response_body) {
        Ok(response) => response,
        Err(_) => {
            let completion = state.borrow_mut().completion_callback.take();
            drop(state);
            if let Some(completion) = completion {
                completion(HttpStatus::OtherError);
            }
            return;
        }
    };

    // The page callback runs without the borrow. The callback may drop the
    // request, which the weak pointer shows.
    let page_callback = state.borrow_mut().page_callback.take();
    drop(state);
    let Some(mut page_callback) = page_callback else {
        return;
    };
    let keep_going = page_callback(&response);
    let Some(state) = weak.upgrade() else {
        return;
    };
    state.borrow_mut().page_callback = Some(page_callback);
    if !keep_going {
        return;
    }

    if !response.next_page_token.is_empty() {
        start_or_continue_request(&state, Some(&response.next_page_token));
        return;
    }

    let completion = state.borrow_mut().completion_callback.take();
    drop(state);
    if let Some(completion) = completion {
        completion(HttpStatus::Success);
    }
}

/// Production implementation of [`SecurityDomainServiceClient`].
pub struct SecurityDomainServiceClientImpl {
    pending_url_loader_factory: Option<Rc<dyn UrlLoaderFactory>>,
    access_token_fetcher: AccessTokenFetcherBox,
    /// Instantiated upon first need from `pending_url_loader_factory`.
    url_loader_factory: Option<Rc<dyn UrlLoaderFactory>>,
    trusted_vault_service_url: GURL,
}

impl SecurityDomainServiceClientImpl {
    /// `SecurityDomainServiceClientImpl::SecurityDomainServiceClientImpl`.
    ///
    /// # Panics
    ///
    /// Panics if `pending_url_loader_factory` is `None`, as the CHECK in the C++
    /// does. `trusted_vault_service_url` must be valid (a DCHECK).
    pub fn new(
        trusted_vault_service_url: GURL,
        pending_url_loader_factory: Option<Rc<dyn UrlLoaderFactory>>,
        access_token_fetcher: AccessTokenFetcherBox,
    ) -> Self {
        debug_assert!(trusted_vault_service_url.is_valid());
        assert!(
            pending_url_loader_factory.is_some(),
            "CHECK(pending_url_loader_factory_)"
        );
        Self {
            pending_url_loader_factory,
            access_token_fetcher,
            url_loader_factory: None,
            trusted_vault_service_url,
        }
    }

    /// `GetOrCreateURLLoaderFactory`.
    fn get_or_create_url_loader_factory(&mut self) -> Rc<dyn UrlLoaderFactory> {
        if self.url_loader_factory.is_none() {
            self.url_loader_factory = self.pending_url_loader_factory.take();
        }
        match &self.url_loader_factory {
            Some(factory) => factory.clone(),
            None => panic!("CHECK(pending_url_loader_factory_)"),
        }
    }
}

impl SecurityDomainServiceClient for SecurityDomainServiceClientImpl {
    fn join_security_domains(
        &mut self,
        account_id: &CoreAccountId,
        security_domain: SecurityDomainId,
        request: &JoinSecurityDomainsRequest,
        max_retry_duration: TimeDelta,
        record_fetch_status_callback: RecordFetchStatusCallback,
        callback: JoinSecurityDomainsCallback,
    ) -> Box<dyn TrustedVaultRequestTrait> {
        assert!(max_retry_duration >= TimeDelta::ZERO);
        let http_request = TrustedVaultRequest::new(
            account_id.clone(),
            HttpMethod::Post,
            get_join_security_domain_url(&self.trusted_vault_service_url, security_domain),
            Some(request.encode()),
            max_retry_duration,
            self.get_or_create_url_loader_factory(),
            self.access_token_fetcher.clone_fetcher(),
            Some(record_fetch_status_callback),
            false,
        );
        http_request.fetch_access_token_and_send_request(Box::new(
            move |http_status, response_body| {
                process_join_security_domains_response(callback, http_status, &response_body);
            },
        ));
        Box::new(http_request)
    }

    fn get_security_domain_member(
        &mut self,
        account_id: &CoreAccountId,
        public_key_bytes: &[u8],
        record_fetch_status_callback: RecordFetchStatusCallback,
        callback: GetSecurityDomainMemberCallback,
    ) -> Box<dyn TrustedVaultRequestTrait> {
        let http_request = TrustedVaultRequest::new(
            account_id.clone(),
            HttpMethod::Get,
            get_get_security_domain_member_url(&self.trusted_vault_service_url, public_key_bytes),
            None,
            TimeDelta::ZERO,
            self.get_or_create_url_loader_factory(),
            self.access_token_fetcher.clone_fetcher(),
            Some(record_fetch_status_callback),
            true,
        );
        http_request.fetch_access_token_and_send_request(process_proto_response::<
            SecurityDomainMember,
        >(callback));
        Box::new(http_request)
    }

    fn get_security_domain(
        &mut self,
        account_id: &CoreAccountId,
        security_domain: SecurityDomainId,
        record_fetch_status_callback: RecordFetchStatusCallback,
        callback: GetSecurityDomainCallback,
    ) -> Box<dyn TrustedVaultRequestTrait> {
        let http_request = TrustedVaultRequest::new(
            account_id.clone(),
            HttpMethod::Get,
            get_get_security_domain_url(&self.trusted_vault_service_url, security_domain),
            None,
            TimeDelta::ZERO,
            self.get_or_create_url_loader_factory(),
            self.access_token_fetcher.clone_fetcher(),
            Some(record_fetch_status_callback),
            true,
        );
        http_request.fetch_access_token_and_send_request(process_proto_response::<SecurityDomain>(
            callback,
        ));
        Box::new(http_request)
    }

    fn list_security_domain_members(
        &mut self,
        account_id: &CoreAccountId,
        security_domain: SecurityDomainId,
        recovery_factor_filter: BTreeSet<SecurityDomainMember_MemberType>,
        force_strong_read: bool,
        max_retry_duration: TimeDelta,
        record_fetch_status_callback: RecordFetchStatusCallback,
        page_callback: ListSecurityDomainMembersPageCallback,
        completion_callback: ListSecurityDomainMembersCallback,
    ) -> Box<dyn TrustedVaultRequestTrait> {
        assert!(max_retry_duration >= TimeDelta::ZERO);
        let factory = self.get_or_create_url_loader_factory();
        Box::new(ListSecurityDomainMembersRequest::new(
            security_domain,
            self.trusted_vault_service_url.clone(),
            recovery_factor_filter,
            force_strong_read,
            max_retry_duration,
            account_id.clone(),
            factory,
            self.access_token_fetcher.clone_fetcher(),
            record_fetch_status_callback,
            page_callback,
            completion_callback,
        ))
    }

    fn get_current_gaia_password_encryption_key_data(
        &mut self,
        account_id: &CoreAccountId,
        record_fetch_status_callback: RecordFetchStatusCallback,
        callback: GetCurrentGaiaPasswordEncryptionKeyDataCallback,
    ) -> Box<dyn TrustedVaultRequestTrait> {
        let http_request = TrustedVaultRequest::new(
            account_id.clone(),
            HttpMethod::Get,
            get_download_gaia_password_public_key_url(&self.trusted_vault_service_url),
            None,
            TimeDelta::ZERO,
            self.get_or_create_url_loader_factory(),
            self.access_token_fetcher.clone_fetcher(),
            Some(record_fetch_status_callback),
            true,
        );
        http_request.fetch_access_token_and_send_request(process_proto_response::<
            GetCurrentGaiaPasswordEncryptionKeyDataResponse,
        >(callback));
        Box::new(http_request)
    }

    fn rotate_shared_key(
        &mut self,
        account_id: &CoreAccountId,
        security_domain: SecurityDomainId,
        request: &RotateSharedKeyRequest,
        max_retry_duration: TimeDelta,
        record_fetch_status_callback: RecordFetchStatusCallback,
        callback: RotateSharedKeyCallback,
    ) -> Box<dyn TrustedVaultRequestTrait> {
        assert!(max_retry_duration >= TimeDelta::ZERO);
        let http_request = TrustedVaultRequest::new(
            account_id.clone(),
            HttpMethod::Post,
            get_rotate_shared_key_url(&self.trusted_vault_service_url, security_domain),
            Some(request.encode()),
            max_retry_duration,
            self.get_or_create_url_loader_factory(),
            self.access_token_fetcher.clone_fetcher(),
            Some(record_fetch_status_callback),
            false,
        );
        http_request.fetch_access_token_and_send_request(process_proto_response::<
            RotateSharedKeyResponse,
        >(callback));
        Box::new(http_request)
    }

    fn list_product_keys(
        &mut self,
        account_id: &CoreAccountId,
        product_name: Option<&str>,
        max_retry_duration: TimeDelta,
        record_fetch_status_callback: RecordFetchStatusCallback,
        callback: ListProductKeysCallback,
    ) -> Box<dyn TrustedVaultRequestTrait> {
        assert!(product_name.is_none_or(|name| !name.is_empty()));
        assert!(max_retry_duration >= TimeDelta::ZERO);
        let http_request = TrustedVaultRequest::new(
            account_id.clone(),
            HttpMethod::Get,
            get_list_product_keys_url(&self.trusted_vault_service_url, product_name),
            None,
            max_retry_duration,
            self.get_or_create_url_loader_factory(),
            self.access_token_fetcher.clone_fetcher(),
            Some(record_fetch_status_callback),
            true,
        );
        http_request.fetch_access_token_and_send_request(process_proto_response::<
            ListProductKeysResponse,
        >(callback));
        Box::new(http_request)
    }

    fn store_product_key(
        &mut self,
        account_id: &CoreAccountId,
        request: &StoreProductKeyRequest,
        record_fetch_status_callback: RecordFetchStatusCallback,
        callback: StoreProductKeyCallback,
    ) -> Box<dyn TrustedVaultRequestTrait> {
        let http_request = TrustedVaultRequest::new(
            account_id.clone(),
            HttpMethod::Post,
            get_store_product_key_url(&self.trusted_vault_service_url),
            Some(request.encode()),
            TimeDelta::ZERO,
            self.get_or_create_url_loader_factory(),
            self.access_token_fetcher.clone_fetcher(),
            Some(record_fetch_status_callback),
            false,
        );
        http_request.fetch_access_token_and_send_request(process_proto_response::<
            StoreProductKeyResponse,
        >(callback));
        Box::new(http_request)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeSet;
    use std::rc::Rc;

    use chromium_base::task::TaskQueue;
    use chromium_base::time::Time;
    use chromium_proto::components::trusted_vault::proto::vault::{
        GaiaPasswordEncryptionKeyData, Proto3Any, SecurityDomainDetails,
        SecurityDomainDetails_SyncDetails, WrappedProductKey, WrappedProductKeysByProductName,
    };
    use components_feed_s2::security_domain_service_client::Request as ClientRequest;
    use components_trusted_vault_s1::standalone_trusted_vault_server_constants::{
        get_full_download_gaia_password_public_key_url_for_testing,
        get_full_get_security_domain_member_url_for_testing,
        get_full_get_security_domain_url_for_testing,
        get_full_join_security_domains_url_for_testing, get_full_list_product_keys_url_for_testing,
        get_full_list_security_domain_members_url_for_testing,
        get_full_rotate_shared_key_url_for_testing, get_full_store_product_key_url_for_testing,
        get_security_domain_path,
    };
    use components_trusted_vault_s1::trusted_vault_access_token_fetcher::{
        FetchingError, TokenCallback,
    };
    use components_trusted_vault_s1::trusted_vault_server_constants::ALL_SECURITY_DOMAIN_ID_VALUES;
    use components_trusted_vault_s3::trusted_vault_request::{
        current_default_task_queue, UrlLoadResult, UrlLoader, UrlLoaderRequest,
    };
    use net_base_s2::net_error_list::{ERR_FAILED, ERR_NETWORK_CHANGED, OK};
    use url_parse_s1::gurl;

    use super::*;

    const ACCESS_TOKEN: &str = "access_token";
    const TEST_URL: &str = "https://test.com/test/";
    const TEST_PUBLIC_KEY_BYTES: &[u8] = &[1, 2, 3, 4];
    const HTTP_OK: i32 = 200;
    const HTTP_BAD_REQUEST: i32 = 400;
    const HTTP_NOT_FOUND: i32 = 404;
    const HTTP_CONFLICT: i32 = 409;
    const HTTP_INTERNAL_SERVER_ERROR: i32 = 500;

    /// `FakeTrustedVaultAccessTokenFetcher`: answers on the task queue, so the
    /// answer is never synchronous.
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
            let result = self.result.clone();
            current_default_task_queue().post(move || callback(result));
        }

        fn clone_fetcher(
            &self,
        ) -> Box<dyn TrustedVaultAccessTokenFetcher<AccessTokenInfo = AccessTokenInfo>> {
            Box::new(self.clone())
        }
    }

    struct PendingRequest {
        id: u64,
        request: UrlLoaderRequest,
        on_complete: Box<dyn FnOnce(UrlLoadResult)>,
        network_change_retries_left: u32,
    }

    #[derive(Default)]
    struct FakeNetworkState {
        next_id: u64,
        total_requests: usize,
        pending: Vec<PendingRequest>,
    }

    /// Stands in for `network::TestURLLoaderFactory`: it records the requests
    /// and answers them when the test says so.
    #[derive(Clone, Default)]
    struct FakeUrlLoaderFactory {
        state: Rc<RefCell<FakeNetworkState>>,
    }

    struct FakeUrlLoader {
        id: u64,
        state: Rc<RefCell<FakeNetworkState>>,
    }

    impl UrlLoader for FakeUrlLoader {}

    impl Drop for FakeUrlLoader {
        /// A cancelled loader removes its request, as a cancelled
        /// `SimpleURLLoader` does.
        fn drop(&mut self) {
            let removed = {
                let mut state = self.state.borrow_mut();
                let index = state.pending.iter().position(|p| p.id == self.id);
                index.map(|index| state.pending.remove(index))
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
            let network_change_retries_left = if request.retry_on_network_change {
                3
            } else {
                0
            };
            let id = {
                let mut state = self.state.borrow_mut();
                state.next_id += 1;
                state.total_requests += 1;
                let id = state.next_id;
                state.pending.push(PendingRequest {
                    id,
                    request,
                    on_complete,
                    network_change_retries_left,
                });
                id
            };
            Box::new(FakeUrlLoader {
                id,
                state: self.state.clone(),
            })
        }
    }

    impl FakeUrlLoaderFactory {
        fn num_pending(&self) -> usize {
            self.state.borrow().pending.len()
        }

        fn total_requests(&self) -> usize {
            self.state.borrow().total_requests
        }

        fn pending_requests(&self) -> Vec<UrlLoaderRequest> {
            self.state
                .borrow()
                .pending
                .iter()
                .map(|pending| pending.request.clone())
                .collect()
        }

        /// `SimulateResponseForPendingRequest`: answers the pending request for
        /// `url`. Returns false if there is none.
        fn respond(&self, url: &GURL, net_error: i32, http_code: i32, body: &[u8]) -> bool {
            let found = {
                let mut state = self.state.borrow_mut();
                let Some(index) = state
                    .pending
                    .iter()
                    .position(|p| p.request.url.spec() == url.spec())
                else {
                    return false;
                };
                // The loader retries on ERR_NETWORK_CHANGED while it has retries left.
                if net_error == ERR_NETWORK_CHANGED
                    && state.pending[index].network_change_retries_left > 0
                {
                    state.pending[index].network_change_retries_left -= 1;
                    return true;
                }
                state.pending.remove(index)
            };
            // With a network error there is no response, so no code and no body.
            let (response_code, response_body) = if net_error == OK {
                (http_code, Some(body.to_vec()))
            } else {
                (0, None)
            };
            (found.on_complete)(UrlLoadResult {
                response_code,
                net_error,
                body: response_body,
            });
            true
        }
    }

    fn make_client(
        factory: &FakeUrlLoaderFactory,
        result: Result<AccessTokenInfo, FetchingError>,
    ) -> SecurityDomainServiceClientImpl {
        SecurityDomainServiceClientImpl::new(
            gurl(TEST_URL),
            Some(Rc::new(factory.clone()) as Rc<dyn UrlLoaderFactory>),
            Box::new(FakeAccessTokenFetcher { result }),
        )
    }

    /// The fixture of `SecurityDomainServiceClientImplTest`.
    struct Harness {
        queue: &'static TaskQueue,
        factory: FakeUrlLoaderFactory,
        client: SecurityDomainServiceClientImpl,
        test_url: GURL,
    }

    impl Harness {
        fn new() -> Self {
            Self::with_access_token_result(Ok(AccessTokenInfo::new(
                ACCESS_TOKEN.to_string(),
                Time::default(),
                String::new(),
            )))
        }

        fn with_access_token_result(result: Result<AccessTokenInfo, FetchingError>) -> Self {
            let factory = FakeUrlLoaderFactory::default();
            let client = make_client(&factory, result);
            Self {
                queue: current_default_task_queue(),
                factory,
                client,
                test_url: gurl(TEST_URL),
            }
        }

        /// Runs the tasks that are due. Stands in for `WaitForRequest`.
        fn run(&self) {
            self.queue.run_until_idle();
        }

        /// `FastForwardBy` of the mock clock.
        fn fast_forward(&self, delta: TimeDelta) {
            self.queue.fast_forward_by(delta);
        }

        /// `GetPendingHTTPRequest`: waits for exactly one pending request.
        fn wait_for_pending_request(&self) -> UrlLoaderRequest {
            self.run();
            let mut pending = self.factory.pending_requests();
            assert_eq!(pending.len(), 1, "one pending request");
            pending.remove(0)
        }

        /// `ExpectPendingRequest`: checks the method, the token and the URL.
        fn expect_pending_request(&self, method: &str, url: &GURL) -> UrlLoaderRequest {
            let request = self.wait_for_pending_request();
            assert_eq!(request.method, method);
            assert_eq!(
                authorization(&request),
                Some(format!("Bearer {ACCESS_TOKEN}"))
            );
            assert!(request.url.spec() == url.spec(), "unexpected URL");
            request
        }

        /// `RespondToRequest`.
        fn respond(&self, url: &GURL, http_code: i32, body: &[u8]) -> bool {
            self.run();
            self.factory.respond(url, OK, http_code, body)
        }

        /// `SimulateNetworkError`.
        fn simulate_network_error(&self, url: &GURL, net_error: i32) -> bool {
            self.run();
            self.factory.respond(url, net_error, 0, &[])
        }

        /// `RespondToListMembers` for one domain.
        fn respond_to_list_members(
            &self,
            domain: SecurityDomainId,
            filter: &BTreeSet<SecurityDomainMember_MemberType>,
            force_strong_read: bool,
            next_page_token: Option<&str>,
            http_code: i32,
            body: &[u8],
        ) -> bool {
            let url = list_members_url(
                &self.test_url,
                domain,
                filter,
                next_page_token,
                force_strong_read,
            );
            self.respond(&url, http_code, body)
        }

        /// `future.Get()`: runs the due tasks, then takes the value.
        fn get<T: 'static>(&self, slot: &Slot<T>) -> T {
            self.run();
            slot.take()
        }
    }

    fn authorization(request: &UrlLoaderRequest) -> Option<String> {
        request
            .headers
            .iter()
            .find(|(name, _)| *name == "Authorization")
            .map(|(_, value)| value.clone())
    }

    fn upload_data(request: &UrlLoaderRequest) -> Vec<u8> {
        request
            .upload
            .as_ref()
            .map(|(body, _)| body.clone())
            .unwrap_or_default()
    }

    fn list_members_url(
        test_url: &GURL,
        domain: SecurityDomainId,
        filter: &BTreeSet<SecurityDomainMember_MemberType>,
        next_page_token: Option<&str>,
        force_strong_read: bool,
    ) -> GURL {
        get_full_list_security_domain_members_url_for_testing(
            test_url,
            &BTreeSet::from([domain]),
            filter,
            next_page_token,
            force_strong_read,
        )
    }

    /// A `base::test::TestFuture`: the callback stores its value.
    struct Slot<T>(Rc<RefCell<Option<T>>>);

    impl<T: 'static> Slot<T> {
        fn new() -> Self {
            Self(Rc::new(RefCell::new(None)))
        }

        fn callback(&self) -> Box<dyn FnOnce(T)> {
            let slot = self.0.clone();
            Box::new(move |value| *slot.borrow_mut() = Some(value))
        }

        fn is_ready(&self) -> bool {
            self.0.borrow().is_some()
        }

        /// Takes the value. The callback must have run.
        fn take(&self) -> T {
            self.0.borrow_mut().take().expect("the callback ran")
        }
    }

    /// The `(http_status, net_error)` pairs that `record_fetch_status_callback`
    /// got.
    type Recorded = Rc<RefCell<Vec<(i32, i32)>>>;

    fn recorder() -> (RecordFetchStatusCallback, Recorded) {
        let calls: Recorded = Rc::new(RefCell::new(Vec::new()));
        let recorded = calls.clone();
        let callback: RecordFetchStatusCallback = Rc::new(move |http_status, net_error| {
            recorded.borrow_mut().push((http_status, net_error));
        });
        (callback, calls)
    }

    fn noop_recorder() -> RecordFetchStatusCallback {
        Rc::new(|_, _| {})
    }

    fn account() -> CoreAccountId {
        CoreAccountId::from_string("")
    }

    fn accept_all_pages() -> ListSecurityDomainMembersPageCallback {
        Box::new(|_: &ListSecurityDomainMembersResponse| true)
    }

    fn join_response(domain: SecurityDomainId, current_epoch: i32) -> JoinSecurityDomainsResponse {
        JoinSecurityDomainsResponse {
            security_domain: Some(SecurityDomain {
                name: get_security_domain_path(domain),
                current_epoch,
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    fn member_page(names: &[&str], next_page_token: &str) -> ListSecurityDomainMembersResponse {
        ListSecurityDomainMembersResponse {
            security_domain_members: names
                .iter()
                .map(|name| SecurityDomainMember {
                    name: name.to_string(),
                    ..Default::default()
                })
                .collect(),
            next_page_token: next_page_token.to_string(),
            ..Default::default()
        }
    }

    fn physical_device_filter() -> BTreeSet<SecurityDomainMember_MemberType> {
        BTreeSet::from([SecurityDomainMember_MemberType::MEMBER_TYPE_PHYSICAL_DEVICE])
    }

    #[test]
    fn join_security_domains_success() {
        for &domain in ALL_SECURITY_DOMAIN_ID_VALUES {
            let mut h = Harness::new();
            let join_url = get_full_join_security_domains_url_for_testing(&h.test_url, domain);
            let request_proto = JoinSecurityDomainsRequest {
                security_domain: Some(SecurityDomain {
                    name: get_security_domain_path(domain),
                    ..Default::default()
                }),
                security_domain_member: Some(SecurityDomainMember {
                    member_type: SecurityDomainMember_MemberType::MEMBER_TYPE_PHYSICAL_DEVICE,
                    ..Default::default()
                }),
                ..Default::default()
            };
            let (record, recorded) = recorder();
            let result = Slot::new();
            let _request = h.client.join_security_domains(
                &account(),
                domain,
                &request_proto,
                TimeDelta::ZERO,
                record,
                result.callback(),
            );

            let pending = h.expect_pending_request("POST", &join_url);
            let deserialized =
                JoinSecurityDomainsRequest::decode(&upload_data(&pending)).expect("parses");
            assert_eq!(
                deserialized.security_domain.map(|d| d.name),
                Some(get_security_domain_path(domain))
            );
            assert_eq!(
                deserialized.security_domain_member.map(|m| m.member_type),
                Some(SecurityDomainMember_MemberType::MEMBER_TYPE_PHYSICAL_DEVICE)
            );

            assert!(h.respond(&join_url, HTTP_OK, &join_response(domain, 42).encode()));
            let value = h.get(&result).expect("join succeeds");
            assert!(!value.already_exists);
            assert_eq!(
                value.response.security_domain.map(|d| d.current_epoch),
                Some(42)
            );
            assert_eq!(*recorded.borrow(), vec![(HTTP_OK, OK)]);
        }
    }

    #[test]
    fn join_security_domains_conflict_unpack() {
        for &domain in ALL_SECURITY_DOMAIN_ID_VALUES {
            let mut h = Harness::new();
            let join_url = get_full_join_security_domains_url_for_testing(&h.test_url, domain);

            // An unrelated Proto3Any detail preceding a valid
            // JoinSecurityDomainsErrorDetail is skipped.
            let error_detail = JoinSecurityDomainsErrorDetail {
                already_exists_response: Some(join_response(domain, 100)),
                ..Default::default()
            };
            let status_proto = RPCStatus {
                details: vec![
                    Proto3Any {
                        type_url: "type.googleapis.com/unrelated.Type".to_string(),
                        value: b"ignored".to_vec(),
                        ..Default::default()
                    },
                    Proto3Any {
                        type_url: JOIN_SECURITY_DOMAINS_ERROR_DETAIL_TYPE_URL.to_string(),
                        value: error_detail.encode(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            };

            let result = Slot::new();
            let _request = h.client.join_security_domains(
                &account(),
                domain,
                &JoinSecurityDomainsRequest::default(),
                TimeDelta::ZERO,
                noop_recorder(),
                result.callback(),
            );
            assert!(h.respond(&join_url, HTTP_CONFLICT, &status_proto.encode()));

            let value = h.get(&result).expect("conflict with details succeeds");
            assert!(value.already_exists);
            assert_eq!(
                value.response.security_domain.map(|d| d.current_epoch),
                Some(100)
            );
        }
    }

    #[test]
    fn join_security_domains_conflict_edge_cases() {
        for &domain in ALL_SECURITY_DOMAIN_ID_VALUES {
            let mut h = Harness::new();
            let join_url = get_full_join_security_domains_url_for_testing(&h.test_url, domain);

            // Empty HTTP 409 body, unparsable RPCStatus, and matching type_url
            // with unparsable detail or missing `already_exists_response` all
            // return `Conflict`.
            let bad_detail_status = RPCStatus {
                details: vec![Proto3Any {
                    type_url: JOIN_SECURITY_DOMAINS_ERROR_DETAIL_TYPE_URL.to_string(),
                    value: b"not_a_valid_detail_proto".to_vec(),
                    ..Default::default()
                }],
                ..Default::default()
            };
            let empty_detail_status = RPCStatus {
                details: vec![Proto3Any {
                    type_url: JOIN_SECURITY_DOMAINS_ERROR_DETAIL_TYPE_URL.to_string(),
                    value: JoinSecurityDomainsErrorDetail::default().encode(),
                    ..Default::default()
                }],
                ..Default::default()
            };
            let conflict_cases: [(&str, Vec<u8>); 4] = [
                ("empty_body", Vec::new()),
                ("invalid_rpc_status", b"not_a_valid_rpc_status".to_vec()),
                ("invalid_detail_proto", bad_detail_status.encode()),
                ("empty_detail_proto", empty_detail_status.encode()),
            ];

            for (label, body) in conflict_cases {
                let result = Slot::new();
                let _request = h.client.join_security_domains(
                    &account(),
                    domain,
                    &JoinSecurityDomainsRequest::default(),
                    TimeDelta::ZERO,
                    noop_recorder(),
                    result.callback(),
                );
                assert!(h.respond(&join_url, HTTP_CONFLICT, &body), "{label}");
                assert_eq!(h.get(&result).err(), Some(HttpStatus::Conflict), "{label}");
            }
        }
    }

    #[test]
    fn join_security_domains_errors() {
        for &domain in ALL_SECURITY_DOMAIN_ID_VALUES {
            let mut h = Harness::new();
            let join_url = get_full_join_security_domains_url_for_testing(&h.test_url, domain);

            let cases: [(i32, &[u8], HttpStatus); 4] = [
                (HTTP_OK, b"corrupted_proto", HttpStatus::OtherError),
                (HTTP_INTERNAL_SERVER_ERROR, b"", HttpStatus::OtherError),
                (HTTP_NOT_FOUND, b"", HttpStatus::NotFound),
                (HTTP_BAD_REQUEST, b"", HttpStatus::BadRequest),
            ];
            for (http_code, body, expected_status) in cases {
                let result = Slot::new();
                let _request = h.client.join_security_domains(
                    &account(),
                    domain,
                    &JoinSecurityDomainsRequest::default(),
                    TimeDelta::ZERO,
                    noop_recorder(),
                    result.callback(),
                );
                assert!(h.respond(&join_url, http_code, body));
                assert_eq!(h.get(&result).err(), Some(expected_status), "{http_code}");
            }
        }
    }

    #[test]
    fn join_security_domains_retries() {
        for &domain in ALL_SECURITY_DOMAIN_ID_VALUES {
            let mut h = Harness::new();
            let join_url = get_full_join_security_domains_url_for_testing(&h.test_url, domain);

            // Transient network errors retry within `max_retry_duration` and
            // invoke `record_fetch_status_callback` for each attempt.
            let (record, recorded) = recorder();
            let retry_result = Slot::new();
            let _request = h.client.join_security_domains(
                &account(),
                domain,
                &JoinSecurityDomainsRequest::default(),
                TimeDelta::from_minutes(1),
                record,
                retry_result.callback(),
            );
            assert!(h.simulate_network_error(&join_url, ERR_FAILED));
            assert!(!retry_result.is_ready());

            h.fast_forward(TimeDelta::from_secs(15));
            assert!(h.respond(&join_url, HTTP_OK, &join_response(domain, 7).encode()));
            let value = h.get(&retry_result).expect("retry succeeds");
            assert_eq!(
                value.response.security_domain.map(|d| d.current_epoch),
                Some(7)
            );
            assert_eq!(*recorded.borrow(), vec![(0, ERR_FAILED), (HTTP_OK, OK)]);

            // `max_retry_duration = 0` disables retries, so transient network
            // errors (including `ERR_NETWORK_CHANGED`) fail immediately.
            for net_error in [ERR_FAILED, ERR_NETWORK_CHANGED] {
                let no_retry_result = Slot::new();
                let _request = h.client.join_security_domains(
                    &account(),
                    domain,
                    &JoinSecurityDomainsRequest::default(),
                    TimeDelta::ZERO,
                    noop_recorder(),
                    no_retry_result.callback(),
                );
                assert!(h.simulate_network_error(&join_url, net_error));
                assert_eq!(
                    h.get(&no_retry_result).err(),
                    Some(HttpStatus::NetworkError)
                );
                assert_eq!(h.factory.num_pending(), 0);
            }
        }
    }

    #[test]
    fn join_security_domains_access_token_error() {
        let cases = [
            (
                FetchingError::PersistentAuthError,
                HttpStatus::PersistentAccessTokenFetchError,
            ),
            (
                FetchingError::TransientAuthError,
                HttpStatus::TransientAccessTokenFetchError,
            ),
            (
                FetchingError::NotPrimaryAccount,
                HttpStatus::PrimaryAccountChangeAccessTokenFetchError,
            ),
        ];
        for &domain in ALL_SECURITY_DOMAIN_ID_VALUES {
            for (fetching_error, expected_status) in cases {
                let mut h = Harness::with_access_token_result(Err(fetching_error));
                let result = Slot::new();
                let _request = h.client.join_security_domains(
                    &account(),
                    domain,
                    &JoinSecurityDomainsRequest::default(),
                    TimeDelta::ZERO,
                    noop_recorder(),
                    result.callback(),
                );
                assert_eq!(h.get(&result).err(), Some(expected_status));
                assert_eq!(h.factory.total_requests(), 0);
            }
        }
    }

    #[test]
    fn join_security_domains_cancellation() {
        for &domain in ALL_SECURITY_DOMAIN_ID_VALUES {
            let mut h = Harness::new();
            let result = Slot::new();
            let request = h.client.join_security_domains(
                &account(),
                domain,
                &JoinSecurityDomainsRequest::default(),
                TimeDelta::ZERO,
                noop_recorder(),
                result.callback(),
            );
            h.wait_for_pending_request();

            drop(request);
            assert_eq!(h.factory.num_pending(), 0);
            h.run();
            assert!(!result.is_ready());
        }
    }

    #[test]
    fn get_security_domain_member_success() {
        for _domain in ALL_SECURITY_DOMAIN_ID_VALUES {
            let mut h = Harness::new();
            let member_url = get_full_get_security_domain_member_url_for_testing(
                &h.test_url,
                TEST_PUBLIC_KEY_BYTES,
            );
            let (record, recorded) = recorder();
            let result = Slot::new();
            let _request = h.client.get_security_domain_member(
                &account(),
                TEST_PUBLIC_KEY_BYTES,
                record,
                result.callback(),
            );
            h.expect_pending_request("GET", &member_url);

            let expected_member = SecurityDomainMember {
                name: "users/me/members/test_member".to_string(),
                ..Default::default()
            };
            assert!(h.respond(&member_url, HTTP_OK, &expected_member.encode()));
            let value = h.get(&result).expect("member");
            assert_eq!(value.name, "users/me/members/test_member");
            assert_eq!(*recorded.borrow(), vec![(HTTP_OK, OK)]);
        }
    }

    #[test]
    fn get_security_domain_member_errors() {
        for _domain in ALL_SECURITY_DOMAIN_ID_VALUES {
            let mut h = Harness::new();
            let member_url = get_full_get_security_domain_member_url_for_testing(
                &h.test_url,
                TEST_PUBLIC_KEY_BYTES,
            );

            // Corrupted proto, HTTP error, and non-retried network error.
            let corrupt_result = Slot::new();
            let _request = h.client.get_security_domain_member(
                &account(),
                TEST_PUBLIC_KEY_BYTES,
                noop_recorder(),
                corrupt_result.callback(),
            );
            assert!(h.respond(&member_url, HTTP_OK, b"corrupted_proto"));
            assert_eq!(h.get(&corrupt_result).err(), Some(HttpStatus::OtherError));

            let not_found_result = Slot::new();
            let _request = h.client.get_security_domain_member(
                &account(),
                TEST_PUBLIC_KEY_BYTES,
                noop_recorder(),
                not_found_result.callback(),
            );
            assert!(h.respond(&member_url, HTTP_NOT_FOUND, &[]));
            assert_eq!(h.get(&not_found_result).err(), Some(HttpStatus::NotFound));

            let net_error_result = Slot::new();
            let _request = h.client.get_security_domain_member(
                &account(),
                TEST_PUBLIC_KEY_BYTES,
                noop_recorder(),
                net_error_result.callback(),
            );
            assert!(h.simulate_network_error(&member_url, ERR_FAILED));
            assert_eq!(
                h.get(&net_error_result).err(),
                Some(HttpStatus::NetworkError)
            );
        }
    }

    #[test]
    fn get_security_domain_success() {
        for &domain in ALL_SECURITY_DOMAIN_ID_VALUES {
            let mut h = Harness::new();
            let domain_url = get_full_get_security_domain_url_for_testing(&h.test_url, domain);
            let domain_proto = SecurityDomain {
                name: get_security_domain_path(domain),
                security_domain_details: Some(SecurityDomainDetails {
                    sync_details: Some(SecurityDomainDetails_SyncDetails {
                        degraded_recoverability: true,
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let (record, recorded) = recorder();
            let result = Slot::new();
            let _request =
                h.client
                    .get_security_domain(&account(), domain, record, result.callback());
            h.expect_pending_request("GET", &domain_url);

            assert!(h.respond(&domain_url, HTTP_OK, &domain_proto.encode()));
            let value = h.get(&result).expect("domain");
            assert_eq!(
                value
                    .security_domain_details
                    .and_then(|details| details.sync_details)
                    .map(|sync| sync.degraded_recoverability),
                Some(true)
            );
            assert_eq!(*recorded.borrow(), vec![(HTTP_OK, OK)]);
        }
    }

    #[test]
    fn get_security_domain_errors() {
        for &domain in ALL_SECURITY_DOMAIN_ID_VALUES {
            let mut h = Harness::new();
            let domain_url = get_full_get_security_domain_url_for_testing(&h.test_url, domain);

            let result = Slot::new();
            let _request = h.client.get_security_domain(
                &account(),
                domain,
                noop_recorder(),
                result.callback(),
            );
            assert!(h.respond(&domain_url, HTTP_INTERNAL_SERVER_ERROR, &[]));
            assert_eq!(h.get(&result).err(), Some(HttpStatus::OtherError));
        }
    }

    #[test]
    fn list_security_domain_members_pagination_and_filter() {
        for &domain in ALL_SECURITY_DOMAIN_ID_VALUES {
            let mut h = Harness::new();
            let filter = physical_device_filter();
            let (record, recorded) = recorder();
            let received: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
            let received_in_page = received.clone();
            let page_callback: ListSecurityDomainMembersPageCallback =
                Box::new(move |page: &ListSecurityDomainMembersResponse| {
                    for member in &page.security_domain_members {
                        received_in_page.borrow_mut().push(member.name.clone());
                    }
                    true
                });
            let completion = Slot::new();
            let _request = h.client.list_security_domain_members(
                &account(),
                domain,
                filter.clone(),
                false,
                TimeDelta::ZERO,
                record,
                page_callback,
                completion.callback(),
            );
            h.expect_pending_request(
                "GET",
                &list_members_url(&h.test_url, domain, &filter, None, false),
            );

            // Page 1 with next_page_token = "page_2".
            let page_1 = member_page(&["member_1"], "page_2");
            assert!(h.respond_to_list_members(
                domain,
                &filter,
                false,
                None,
                HTTP_OK,
                &page_1.encode()
            ));
            assert!(!completion.is_ready());
            assert_eq!(received.borrow().len(), 1);

            // Page 2 (final page).
            let page_2 = member_page(&["member_2"], "");
            assert!(h.respond_to_list_members(
                domain,
                &filter,
                false,
                Some("page_2"),
                HTTP_OK,
                &page_2.encode()
            ));

            assert_eq!(h.get(&completion), HttpStatus::Success);
            assert_eq!(*received.borrow(), vec!["member_1", "member_2"]);
            assert_eq!(*recorded.borrow(), vec![(HTTP_OK, OK), (HTTP_OK, OK)]);
        }
    }

    #[test]
    fn list_security_domain_members_force_strong_read_and_retry() {
        for &domain in ALL_SECURITY_DOMAIN_ID_VALUES {
            let mut h = Harness::new();
            let strong_read_url =
                list_members_url(&h.test_url, domain, &BTreeSet::new(), None, true);
            let page = member_page(&["member_1"], "");

            // A transient network error retries when `max_retry_duration` is
            // non-zero, and keeps the strong-read query parameter.
            let retry_result = Slot::new();
            let _request = h.client.list_security_domain_members(
                &account(),
                domain,
                BTreeSet::new(),
                true,
                TimeDelta::from_minutes(1),
                noop_recorder(),
                accept_all_pages(),
                retry_result.callback(),
            );
            assert!(h.simulate_network_error(&strong_read_url, ERR_FAILED));
            assert!(!retry_result.is_ready());

            h.fast_forward(TimeDelta::from_secs(15));
            assert!(h.respond(&strong_read_url, HTTP_OK, &page.encode()));
            assert_eq!(h.get(&retry_result), HttpStatus::Success);

            // `max_retry_duration = 0` fails immediately without retrying.
            let no_retry_result = Slot::new();
            let _request = h.client.list_security_domain_members(
                &account(),
                domain,
                BTreeSet::new(),
                true,
                TimeDelta::ZERO,
                noop_recorder(),
                accept_all_pages(),
                no_retry_result.callback(),
            );
            assert!(h.simulate_network_error(&strong_read_url, ERR_FAILED));
            assert_eq!(h.get(&no_retry_result), HttpStatus::NetworkError);
        }
    }

    #[test]
    fn list_security_domain_members_early_abort_from_page_callback() {
        for &domain in ALL_SECURITY_DOMAIN_ID_VALUES {
            let mut h = Harness::new();
            let completion = Slot::new();
            let page_1 = member_page(&["member_1"], "page_2");

            // Returning false stops pagination without sending page 2 or
            // calling the completion callback.
            let page_calls = Rc::new(Cell::new(0));
            let page_calls_in_page = page_calls.clone();
            let page_callback: ListSecurityDomainMembersPageCallback =
                Box::new(move |_: &ListSecurityDomainMembersResponse| {
                    page_calls_in_page.set(page_calls_in_page.get() + 1);
                    false
                });
            let _request = h.client.list_security_domain_members(
                &account(),
                domain,
                BTreeSet::new(),
                true,
                TimeDelta::ZERO,
                noop_recorder(),
                page_callback,
                completion.callback(),
            );
            assert!(h.respond_to_list_members(
                domain,
                &BTreeSet::new(),
                true,
                None,
                HTTP_OK,
                &page_1.encode()
            ));
            assert_eq!(h.factory.num_pending(), 0);
            assert_eq!(page_calls.get(), 1);
            assert!(!completion.is_ready());

            // Destroying the request synchronously inside the page callback
            // stops safely.
            let holder: Rc<RefCell<Option<Box<dyn ClientRequest>>>> = Rc::new(RefCell::new(None));
            let holder_in_page = holder.clone();
            let destroying_callback: ListSecurityDomainMembersPageCallback =
                Box::new(move |_: &ListSecurityDomainMembersResponse| {
                    let released = holder_in_page.borrow_mut().take();
                    drop(released);
                    true
                });
            let request = h.client.list_security_domain_members(
                &account(),
                domain,
                BTreeSet::new(),
                true,
                TimeDelta::ZERO,
                noop_recorder(),
                destroying_callback,
                completion.callback(),
            );
            *holder.borrow_mut() = Some(request);
            assert!(h.respond_to_list_members(
                domain,
                &BTreeSet::new(),
                true,
                None,
                HTTP_OK,
                &page_1.encode()
            ));
            assert!(holder.borrow().is_none());
            assert_eq!(h.factory.num_pending(), 0);
            assert!(!completion.is_ready());
        }
    }

    #[test]
    fn list_security_domain_members_cancel_mid_pagination() {
        for &domain in ALL_SECURITY_DOMAIN_ID_VALUES {
            let mut h = Harness::new();
            let completion = Slot::new();
            let request = h.client.list_security_domain_members(
                &account(),
                domain,
                BTreeSet::new(),
                false,
                TimeDelta::ZERO,
                noop_recorder(),
                accept_all_pages(),
                completion.callback(),
            );

            let page_1 = member_page(&["member_1"], "page_2");
            assert!(h.respond_to_list_members(
                domain,
                &BTreeSet::new(),
                false,
                None,
                HTTP_OK,
                &page_1.encode()
            ));
            h.wait_for_pending_request();

            drop(request);
            assert_eq!(h.factory.num_pending(), 0);
            h.run();
            assert!(!completion.is_ready());
        }
    }

    #[test]
    fn list_security_domain_members_errors() {
        for &domain in ALL_SECURITY_DOMAIN_ID_VALUES {
            let mut h = Harness::new();

            // First-page HTTP error.
            let error_result = Slot::new();
            let _request = h.client.list_security_domain_members(
                &account(),
                domain,
                BTreeSet::new(),
                false,
                TimeDelta::ZERO,
                noop_recorder(),
                accept_all_pages(),
                error_result.callback(),
            );
            assert!(h.respond_to_list_members(
                domain,
                &BTreeSet::new(),
                false,
                None,
                HTTP_INTERNAL_SERVER_ERROR,
                &[]
            ));
            assert_eq!(h.get(&error_result), HttpStatus::OtherError);

            // Second-page HTTP failure during pagination.
            let page_2_error_result = Slot::new();
            let _request = h.client.list_security_domain_members(
                &account(),
                domain,
                BTreeSet::new(),
                false,
                TimeDelta::ZERO,
                noop_recorder(),
                accept_all_pages(),
                page_2_error_result.callback(),
            );
            let page_1 = member_page(&["member_1"], "page_2");
            assert!(h.respond_to_list_members(
                domain,
                &BTreeSet::new(),
                false,
                None,
                HTTP_OK,
                &page_1.encode()
            ));
            assert!(!page_2_error_result.is_ready());
            assert!(h.respond_to_list_members(
                domain,
                &BTreeSet::new(),
                false,
                Some("page_2"),
                HTTP_INTERNAL_SERVER_ERROR,
                &[]
            ));
            assert_eq!(h.get(&page_2_error_result), HttpStatus::OtherError);

            // Invalid protobuf response.
            let parse_error_result = Slot::new();
            let _request = h.client.list_security_domain_members(
                &account(),
                domain,
                BTreeSet::new(),
                false,
                TimeDelta::ZERO,
                noop_recorder(),
                accept_all_pages(),
                parse_error_result.callback(),
            );
            assert!(h.respond_to_list_members(
                domain,
                &BTreeSet::new(),
                false,
                None,
                HTTP_OK,
                b"not a valid protobuf"
            ));
            assert_eq!(h.get(&parse_error_result), HttpStatus::OtherError);
        }
    }

    #[test]
    fn get_current_gaia_password_encryption_key_data_success() {
        for _domain in ALL_SECURITY_DOMAIN_ID_VALUES {
            let mut h = Harness::new();
            let key_data_url =
                get_full_download_gaia_password_public_key_url_for_testing(&h.test_url);
            let response = GetCurrentGaiaPasswordEncryptionKeyDataResponse {
                current_gaia_password_encryption_key_data: Some(GaiaPasswordEncryptionKeyData {
                    public_key: b"test_public_key_bytes".to_vec(),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let (record, recorded) = recorder();
            let result = Slot::new();
            let _request = h.client.get_current_gaia_password_encryption_key_data(
                &account(),
                record,
                result.callback(),
            );
            h.expect_pending_request("GET", &key_data_url);

            assert!(h.respond(&key_data_url, HTTP_OK, &response.encode()));
            let value = h.get(&result).expect("key data");
            assert_eq!(
                value
                    .current_gaia_password_encryption_key_data
                    .map(|data| data.public_key),
                Some(b"test_public_key_bytes".to_vec())
            );
            assert_eq!(*recorded.borrow(), vec![(HTTP_OK, OK)]);
        }
    }

    #[test]
    fn get_current_gaia_password_encryption_key_data_errors() {
        for _domain in ALL_SECURITY_DOMAIN_ID_VALUES {
            let mut h = Harness::new();
            let key_data_url =
                get_full_download_gaia_password_public_key_url_for_testing(&h.test_url);
            let result = Slot::new();
            let _request = h.client.get_current_gaia_password_encryption_key_data(
                &account(),
                noop_recorder(),
                result.callback(),
            );
            assert!(h.respond(&key_data_url, HTTP_INTERNAL_SERVER_ERROR, &[]));
            assert_eq!(h.get(&result).err(), Some(HttpStatus::OtherError));
        }
    }

    #[test]
    fn rotate_shared_key_success() {
        for &domain in ALL_SECURITY_DOMAIN_ID_VALUES {
            let mut h = Harness::new();
            let rotate_url = get_full_rotate_shared_key_url_for_testing(&h.test_url, domain);
            let request_proto = RotateSharedKeyRequest {
                security_domain: "test_security_domain".to_string(),
                ..Default::default()
            };
            let response_proto = RotateSharedKeyResponse {
                new_epoch: 123,
                ..Default::default()
            };
            let (record, recorded) = recorder();
            let result = Slot::new();
            let _request = h.client.rotate_shared_key(
                &account(),
                domain,
                &request_proto,
                TimeDelta::ZERO,
                record,
                result.callback(),
            );
            let pending = h.expect_pending_request("POST", &rotate_url);
            let deserialized =
                RotateSharedKeyRequest::decode(&upload_data(&pending)).expect("parses");
            assert_eq!(deserialized.security_domain, "test_security_domain");

            assert!(h.respond(&rotate_url, HTTP_OK, &response_proto.encode()));
            assert_eq!(h.get(&result).expect("rotated").new_epoch, 123);
            assert_eq!(*recorded.borrow(), vec![(HTTP_OK, OK)]);
        }
    }

    #[test]
    fn rotate_shared_key_retries() {
        for &domain in ALL_SECURITY_DOMAIN_ID_VALUES {
            let mut h = Harness::new();
            let rotate_url = get_full_rotate_shared_key_url_for_testing(&h.test_url, domain);
            let request_proto = RotateSharedKeyRequest {
                security_domain: "test_security_domain".to_string(),
                ..Default::default()
            };
            let response_proto = RotateSharedKeyResponse {
                new_epoch: 123,
                ..Default::default()
            };

            // Transient network errors retry within `max_retry_duration`.
            let result = Slot::new();
            let _request = h.client.rotate_shared_key(
                &account(),
                domain,
                &request_proto,
                TimeDelta::from_minutes(1),
                noop_recorder(),
                result.callback(),
            );
            assert!(h.simulate_network_error(&rotate_url, ERR_FAILED));
            assert!(!result.is_ready());
            h.fast_forward(TimeDelta::from_secs(15));
            assert!(h.respond(&rotate_url, HTTP_OK, &response_proto.encode()));
            assert_eq!(h.get(&result).expect("rotated").new_epoch, 123);
        }
    }

    #[test]
    fn rotate_shared_key_errors() {
        for &domain in ALL_SECURITY_DOMAIN_ID_VALUES {
            let mut h = Harness::new();
            let rotate_url = get_full_rotate_shared_key_url_for_testing(&h.test_url, domain);
            let request_proto = RotateSharedKeyRequest {
                security_domain: "test_security_domain".to_string(),
                ..Default::default()
            };

            // HTTP conflict error and corrupted proto response.
            let conflict_result = Slot::new();
            let _request = h.client.rotate_shared_key(
                &account(),
                domain,
                &request_proto,
                TimeDelta::ZERO,
                noop_recorder(),
                conflict_result.callback(),
            );
            assert!(h.respond(&rotate_url, HTTP_CONFLICT, &[]));
            assert_eq!(h.get(&conflict_result).err(), Some(HttpStatus::Conflict));

            let corrupt_result = Slot::new();
            let _request = h.client.rotate_shared_key(
                &account(),
                domain,
                &request_proto,
                TimeDelta::ZERO,
                noop_recorder(),
                corrupt_result.callback(),
            );
            assert!(h.respond(&rotate_url, HTTP_OK, b"corrupted_proto_bytes"));
            assert_eq!(h.get(&corrupt_result).err(), Some(HttpStatus::OtherError));

            // `ERR_NETWORK_CHANGED` does not trigger automatic retries when
            // `max_retry_duration = 0`.
            let network_change_result = Slot::new();
            let _request = h.client.rotate_shared_key(
                &account(),
                domain,
                &request_proto,
                TimeDelta::ZERO,
                noop_recorder(),
                network_change_result.callback(),
            );
            assert!(h.simulate_network_error(&rotate_url, ERR_NETWORK_CHANGED));
            assert_eq!(
                h.get(&network_change_result).err(),
                Some(HttpStatus::NetworkError)
            );
            assert_eq!(h.factory.num_pending(), 0);
        }
    }

    #[test]
    fn list_product_keys() {
        for _domain in ALL_SECURITY_DOMAIN_ID_VALUES {
            let mut h = Harness::new();
            let product_name = "test_product";
            let filtered_url =
                get_full_list_product_keys_url_for_testing(&h.test_url, Some(product_name));

            let response_proto = ListProductKeysResponse {
                wrapped_product_keys: vec![WrappedProductKeysByProductName {
                    product_name: product_name.to_string(),
                    wrapped_product_keys: vec![WrappedProductKey {
                        wrapped_product_key_material: b"wrapped_key_bytes".to_vec(),
                        shared_key_epoch: 5,
                        product_key_epoch: 12,
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            };
            let (record, recorded) = recorder();
            let result = Slot::new();
            let _request = h.client.list_product_keys(
                &account(),
                Some(product_name),
                TimeDelta::ZERO,
                record,
                result.callback(),
            );
            h.expect_pending_request("GET", &filtered_url);
            assert!(h.respond(&filtered_url, HTTP_OK, &response_proto.encode()));
            let value = h.get(&result).expect("product keys");
            assert_eq!(value.wrapped_product_keys.len(), 1);
            let by_product = &value.wrapped_product_keys[0];
            assert_eq!(by_product.product_name, product_name);
            assert_eq!(by_product.wrapped_product_keys.len(), 1);
            let key = &by_product.wrapped_product_keys[0];
            assert_eq!(key.wrapped_product_key_material, b"wrapped_key_bytes");
            assert_eq!(key.shared_key_epoch, 5);
            assert_eq!(key.product_key_epoch, 12);
            assert_eq!(*recorded.borrow(), vec![(HTTP_OK, OK)]);

            // An unfiltered request omits `key_filter.product_name`.
            let unfiltered_url = get_full_list_product_keys_url_for_testing(&h.test_url, None);
            let unfiltered_result = Slot::new();
            let _request = h.client.list_product_keys(
                &account(),
                None,
                TimeDelta::ZERO,
                noop_recorder(),
                unfiltered_result.callback(),
            );
            h.expect_pending_request("GET", &unfiltered_url);
            assert!(h.respond(
                &unfiltered_url,
                HTTP_OK,
                &ListProductKeysResponse::default().encode()
            ));
            assert!(h
                .get(&unfiltered_result)
                .expect("product keys")
                .wrapped_product_keys
                .is_empty());
        }
    }

    #[test]
    fn list_product_keys_errors() {
        for _domain in ALL_SECURITY_DOMAIN_ID_VALUES {
            let mut h = Harness::new();
            let product_name = "test_product";
            let list_url =
                get_full_list_product_keys_url_for_testing(&h.test_url, Some(product_name));

            let cases: [(i32, &[u8], HttpStatus); 4] = [
                (HTTP_OK, b"corrupted_proto_bytes", HttpStatus::OtherError),
                (HTTP_BAD_REQUEST, b"", HttpStatus::BadRequest),
                (HTTP_NOT_FOUND, b"", HttpStatus::NotFound),
                (HTTP_INTERNAL_SERVER_ERROR, b"", HttpStatus::OtherError),
            ];
            for (http_code, body, expected_status) in cases {
                let result = Slot::new();
                let _request = h.client.list_product_keys(
                    &account(),
                    Some(product_name),
                    TimeDelta::ZERO,
                    noop_recorder(),
                    result.callback(),
                );
                assert!(h.respond(&list_url, http_code, body));
                assert_eq!(h.get(&result).err(), Some(expected_status), "{http_code}");
            }

            // Destroying the request cancels it without running the callback.
            let cancelled_result = Slot::new();
            let request = h.client.list_product_keys(
                &account(),
                Some(product_name),
                TimeDelta::ZERO,
                noop_recorder(),
                cancelled_result.callback(),
            );
            h.wait_for_pending_request();
            drop(request);
            assert_eq!(h.factory.num_pending(), 0);
            h.run();
            assert!(!cancelled_result.is_ready());
        }
    }

    #[test]
    fn list_product_keys_retries() {
        for _domain in ALL_SECURITY_DOMAIN_ID_VALUES {
            let mut h = Harness::new();
            let product_name = "test_product";
            let list_url =
                get_full_list_product_keys_url_for_testing(&h.test_url, Some(product_name));

            // Transient network errors retry within `max_retry_duration`.
            let (record, recorded) = recorder();
            let retry_result = Slot::new();
            let _request = h.client.list_product_keys(
                &account(),
                Some(product_name),
                TimeDelta::from_minutes(1),
                record,
                retry_result.callback(),
            );
            assert!(h.simulate_network_error(&list_url, ERR_FAILED));
            assert!(!retry_result.is_ready());

            h.fast_forward(TimeDelta::from_secs(15));
            assert!(h.respond(
                &list_url,
                HTTP_OK,
                &ListProductKeysResponse::default().encode()
            ));
            assert!(h.get(&retry_result).is_ok());
            assert_eq!(*recorded.borrow(), vec![(0, ERR_FAILED), (HTTP_OK, OK)]);

            // `max_retry_duration = 0` disables retries.
            let no_retry_result = Slot::new();
            let _request = h.client.list_product_keys(
                &account(),
                Some(product_name),
                TimeDelta::ZERO,
                noop_recorder(),
                no_retry_result.callback(),
            );
            assert!(h.simulate_network_error(&list_url, ERR_FAILED));
            assert_eq!(
                h.get(&no_retry_result).err(),
                Some(HttpStatus::NetworkError)
            );
        }
    }

    #[test]
    fn store_product_key_success() {
        for _domain in ALL_SECURITY_DOMAIN_ID_VALUES {
            let mut h = Harness::new();
            let store_url = get_full_store_product_key_url_for_testing(&h.test_url);
            let request_proto = StoreProductKeyRequest {
                product_name: "test_product".to_string(),
                wrapped_product_key_material: b"wrapped_key_bytes".to_vec(),
                shared_key_epoch: 5,
                ..Default::default()
            };
            let response_proto = StoreProductKeyResponse {
                new_product_key_epoch: 42,
                ..Default::default()
            };
            let (record, recorded) = recorder();
            let result = Slot::new();
            let _request =
                h.client
                    .store_product_key(&account(), &request_proto, record, result.callback());
            let pending = h.expect_pending_request("POST", &store_url);
            let deserialized =
                StoreProductKeyRequest::decode(&upload_data(&pending)).expect("parses");
            assert_eq!(deserialized.product_name, "test_product");
            assert_eq!(
                deserialized.wrapped_product_key_material,
                b"wrapped_key_bytes"
            );
            assert_eq!(deserialized.shared_key_epoch, 5);

            assert!(h.respond(&store_url, HTTP_OK, &response_proto.encode()));
            assert_eq!(h.get(&result).expect("stored").new_product_key_epoch, 42);
            assert_eq!(*recorded.borrow(), vec![(HTTP_OK, OK)]);
        }
    }

    #[test]
    fn store_product_key_errors() {
        for _domain in ALL_SECURITY_DOMAIN_ID_VALUES {
            let mut h = Harness::new();
            let store_url = get_full_store_product_key_url_for_testing(&h.test_url);
            let request_proto = StoreProductKeyRequest {
                product_name: "test_product".to_string(),
                wrapped_product_key_material: b"wrapped_key_bytes".to_vec(),
                shared_key_epoch: 5,
                ..Default::default()
            };

            // HTTP 400, HTTP 500, a corrupted proto, and a non-retried network
            // error.
            let bad_request_result = Slot::new();
            let _request = h.client.store_product_key(
                &account(),
                &request_proto,
                noop_recorder(),
                bad_request_result.callback(),
            );
            assert!(h.respond(&store_url, HTTP_BAD_REQUEST, &[]));
            assert_eq!(
                h.get(&bad_request_result).err(),
                Some(HttpStatus::BadRequest)
            );

            let server_error_result = Slot::new();
            let _request = h.client.store_product_key(
                &account(),
                &request_proto,
                noop_recorder(),
                server_error_result.callback(),
            );
            assert!(h.respond(&store_url, HTTP_INTERNAL_SERVER_ERROR, &[]));
            assert_eq!(
                h.get(&server_error_result).err(),
                Some(HttpStatus::OtherError)
            );

            let corrupt_result = Slot::new();
            let _request = h.client.store_product_key(
                &account(),
                &request_proto,
                noop_recorder(),
                corrupt_result.callback(),
            );
            assert!(h.respond(&store_url, HTTP_OK, b"corrupted_proto_bytes"));
            assert_eq!(h.get(&corrupt_result).err(), Some(HttpStatus::OtherError));

            // Transient network errors (including `ERR_NETWORK_CHANGED`) fail
            // immediately, because `StoreProductKey` is not idempotent.
            for net_error in [ERR_FAILED, ERR_NETWORK_CHANGED] {
                let no_retry_result = Slot::new();
                let _request = h.client.store_product_key(
                    &account(),
                    &request_proto,
                    noop_recorder(),
                    no_retry_result.callback(),
                );
                assert!(h.simulate_network_error(&store_url, net_error));
                assert_eq!(
                    h.get(&no_retry_result).err(),
                    Some(HttpStatus::NetworkError)
                );
                assert_eq!(h.factory.num_pending(), 0);
            }

            // Destroying the request cancels it without running the callback.
            let cancelled_result = Slot::new();
            let request = h.client.store_product_key(
                &account(),
                &request_proto,
                noop_recorder(),
                cancelled_result.callback(),
            );
            h.wait_for_pending_request();
            drop(request);
            assert_eq!(h.factory.num_pending(), 0);
            h.run();
            assert!(!cancelled_result.is_ready());
        }
    }
}
