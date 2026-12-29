// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/multiple_request_payments_network_interface_base.{h,cc}`.
//!
//! [`MultipleRequestPaymentsNetworkInterfaceBase`] runs several Payments
//! requests at once. Each request is a [`RequestOperation`], which has its own
//! access token fetcher, URL loader and retry flag. An operation reports its
//! result to its request and then removes itself from the interface.
//!
//! The C++ `RequestOperation` holds a `raw_ref` to the interface. Here the
//! interface state is `Rc<RefCell<Inner>>` and an operation holds a `Weak` to
//! it. The operations are `Rc<RequestOperation>`, and the callbacks hold a
//! `Weak` to the operation.
//!
//! The access token fetch of each operation is tagged with the owner of that
//! operation (see `payments_network_common`), so that
//! [`MultipleRequestPaymentsNetworkInterfaceBase::access_token_fetch_finished`]
//! can route a result to the operation that asked for it.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::time::TimeDelta;
use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use components_autofill_s10::payments_service_url::is_payments_production_enabled;
use components_autofill_s11::payments_autofill_client::PaymentsRpcResult;
use components_autofill_s11::payments_request::PaymentsRequest;
use components_signin_s1::access_token_info::AccessTokenInfo;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;
use net_base_s2::load_flags::LOAD_DISABLE_CACHE;
use net_base_s2::net_error_list::ERR_TIMED_OUT;
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::SimpleURLLoader;
use url_s2::gurl::GURL;

use crate::payments_access_token_fetcher::{
    FetchId, PaymentsAccessTokenFetcher, PaymentsIdentityManager,
};
use crate::payments_network_common::{
    annotation_tag, fetch_local_id, fetch_owner, get_request_url, new_request_id_string,
    response_code_of, rpc_result_for_ok_response, OwnerTaggedIdentity, PaymentsNetworkDeps,
    HTTP_OK, HTTP_REQUEST_TIMEOUT, HTTP_UNAUTHORIZED,
};

/// The text of `policy` and `semantics` of the `payments_autofill` annotation.
const TRAFFIC_ANNOTATION_TEXT: &str = r#"
        semantics {
          sender: "Payments"
          description:
            "This service communicates with Google Payments servers to "
            "save/retrieve the user's payment methods (e.g., credit cards, "
            "IBANs) as well as facilitate payments for Pix QR codes."
          trigger:
            "Requests are triggered by a user action, such as selecting a "
            "masked server card from Chromium's credit card autofill dropdown, "
            "submitting a form which has credit card information, or accepting "
            "the prompt to save a credit card to Payments servers."
          data:
            "In case of save, a protocol buffer containing relevant address, "
            "credit card and nickname information which should be saved in "
            "Google Payments servers, along with user credentials. In case of "
            "load, a protocol buffer containing the id of the credit card to "
            "unmask, an encrypted cvc value, an optional updated card "
            "expiration date, and user credentials. For virtual card numbers, "
            "the merchant domain and last 4 digits of cards are extracted from "
            "the web page. For virtual card verification, OTP and 3CSC etc "
            "are collected from the user and sent to Google Payments servers. "
            "For Pix, the QR code detected from the web page is sent to Google "
            "Payments servers. User agent is sent to Google Payments servers "
            "to determine the platform and return the corresponding response."
          destination: GOOGLE_OWNED_SERVICE
          legacy_api_url: "https://payments.google.com/"
          internal {
            contacts: {
                email: "payments-autofill-team@google.com"
            }
          }
          user_data {
            type: USER_CONTENT
            type: CREDIT_CARD_DATA
            type: SENSITIVE_URL
            type: PROFILE_DATA
            type: WEB_CONTENT
            type: GAIA_ID
          }
          last_reviewed: "2025-02-24"
        }
        policy {
          cookies_allowed: NO
          setting:
            "Users can enable or disable this feature in Chromium settings by "
            "toggling 'Credit cards and addresses using Google Payments', "
            "under 'Advanced sync settings...'. This feature is enabled by "
            "default."
          chrome_policy {
            AutoFillEnabled {
              policy_options {mode: MANDATORY}
              AutoFillEnabled: false
            }
          }
        }"#;

/// `RequestId`: the id of one operation, a random version 4 UUID in lower case.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RequestId(String);

impl RequestId {
    /// Makes an id from its text.
    pub fn new(id: String) -> Self {
        Self(id)
    }

    /// The text of the id.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The state of the interface. Operations reach it through a `Weak`.
struct Inner {
    /// The dependencies, which the constructor takes.
    deps: PaymentsNetworkDeps,
    /// `is_off_the_record_`: incognito mode.
    is_off_the_record: bool,
    /// `access_token_for_testing_`: when set, operations skip the fetch.
    access_token_for_testing: String,
    /// `operations_`: the operations in flight, by their id.
    operations: BTreeMap<RequestId, Rc<RequestOperation>>,
    /// The owner of the next operation, as the fetch ids are tagged with it.
    next_owner: u32,
}

/// `MultipleRequestPaymentsNetworkInterfaceBase`.
pub struct MultipleRequestPaymentsNetworkInterfaceBase {
    inner: Rc<RefCell<Inner>>,
}

impl MultipleRequestPaymentsNetworkInterfaceBase {
    /// The constructor. `is_off_the_record` denotes incognito mode.
    pub fn new(deps: PaymentsNetworkDeps, is_off_the_record: bool) -> Self {
        let inner = Rc::new(RefCell::new(Inner {
            deps,
            is_off_the_record,
            access_token_for_testing: String::new(),
            operations: BTreeMap::new(),
            next_owner: 0,
        }));
        Self { inner }
    }

    /// `IssueRequest`: starts an operation for `request`, and returns its id.
    /// Takes ownership of `request`.
    pub fn issue_request(&self, request: Box<dyn PaymentsRequest>) -> RequestId {
        let (owner, network) = {
            let mut s = self.inner.borrow_mut();
            let owner = s.next_owner;
            s.next_owner = s.next_owner.wrapping_add(1);
            (owner, Rc::downgrade(&self.inner))
        };
        let operation = RequestOperation::new(request, owner, network);
        let id = operation.start_operation();
        // As in C++, the operation is inserted after it has started.
        self.inner
            .borrow_mut()
            .operations
            .insert(id.clone(), operation);
        id
    }

    /// `CancelRequestWithId`: the operation with `id` reports no result. It
    /// stays in the map until its response arrives, as in C++.
    pub fn cancel_request_with_id(&self, id: &RequestId) {
        let operation = self.inner.borrow().operations.get(id).cloned();
        if let Some(operation) = operation {
            operation.invalidate_operation();
        }
    }

    /// `is_off_the_record()`.
    pub fn is_off_the_record(&self) -> bool {
        self.inner.borrow().is_off_the_record
    }

    /// `identity_manager()`: the identity manager, shared with the interface.
    pub fn identity_manager(&self) -> Rc<RefCell<dyn PaymentsIdentityManager>> {
        self.inner.borrow().deps.identity_manager.clone()
    }

    /// `url_loader_factory()`.
    pub fn url_loader_factory(&self) -> Rc<dyn SharedURLLoaderFactory> {
        self.inner.borrow().deps.url_loader_factory.clone()
    }

    /// `operations_for_testing()`: the ids of the operations in flight.
    pub fn operations_for_testing(&self) -> Vec<RequestId> {
        self.inner.borrow().operations.keys().cloned().collect()
    }

    /// The operation with `id`, for the tests that answer it.
    pub fn operation_for_testing(&self, id: &RequestId) -> Option<Rc<RequestOperation>> {
        self.inner.borrow().operations.get(id).cloned()
    }

    /// `set_url_loader_factory_for_testing`.
    pub fn set_url_loader_factory_for_testing(
        &self,
        url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
    ) {
        self.inner.borrow_mut().deps.url_loader_factory = url_loader_factory;
    }

    /// `set_access_token_for_testing`: operations use this token, and skip the
    /// fetch.
    pub fn set_access_token_for_testing(&self, access_token: String) {
        self.inner.borrow_mut().access_token_for_testing = access_token;
    }

    /// Routes the result of a fetch that the identity manager finished to the
    /// operation that started it. A result for an operation that is gone is
    /// ignored.
    pub fn access_token_fetch_finished(
        &self,
        fetch_id: FetchId,
        error: GoogleServiceAuthError,
        access_token_info: AccessTokenInfo,
    ) {
        let owner = fetch_owner(fetch_id);
        let operation = self
            .inner
            .borrow()
            .operations
            .values()
            .find(|operation| operation.owner == owner)
            .cloned();
        if let Some(operation) = operation {
            operation.route_access_token_fetch_finished(
                fetch_local_id(fetch_id),
                error,
                access_token_info,
            );
        }
    }

    /// `OnRequestFinished`: removes the operation with `id`.
    fn on_request_finished(&self, id: &RequestId) {
        let removed = self.inner.borrow_mut().operations.remove(id);
        drop(removed);
    }
}

/// `MultipleRequestPaymentsNetworkInterfaceBase::RequestOperation`: manages one
/// request inside the interface.
pub struct RequestOperation {
    /// `request_`. Taken out when the operation is invalidated or reported.
    request: RefCell<Option<Box<dyn PaymentsRequest>>>,
    /// `payments_network_interface_`: the interface that owns this operation.
    network: Weak<RefCell<Inner>>,
    /// The owner of this operation, which tags its token fetches.
    owner: u32,
    /// `request_operation_id_`: set by `start_operation`.
    request_operation_id: RefCell<RequestId>,
    /// `token_fetcher_`. Taken out while it runs, see `get_access_token`.
    token_fetcher: RefCell<Option<PaymentsAccessTokenFetcher>>,
    /// `simple_url_loader_`: the loader that sends the request.
    simple_url_loader: RefCell<Option<Rc<SimpleURLLoader>>>,
    /// `has_retried_authorization_`: whether a 401 response was retried.
    has_retried_authorization: Cell<bool>,
    /// The weak pointer that the callbacks take.
    self_weak: Weak<RequestOperation>,
}

impl RequestOperation {
    /// The constructor. Takes ownership of `request`.
    fn new(
        request: Box<dyn PaymentsRequest>,
        owner: u32,
        network: Weak<RefCell<Inner>>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            request: RefCell::new(Some(request)),
            network,
            owner,
            request_operation_id: RefCell::new(RequestId::default()),
            token_fetcher: RefCell::new(Some(PaymentsAccessTokenFetcher::new())),
            simple_url_loader: RefCell::new(None),
            has_retried_authorization: Cell::new(false),
            self_weak: weak.clone(),
        })
    }

    /// The interface of this operation, if it is still alive.
    fn network(&self) -> Option<MultipleRequestPaymentsNetworkInterfaceBase> {
        self.network
            .upgrade()
            .map(|inner| MultipleRequestPaymentsNetworkInterfaceBase { inner })
    }

    /// `StartOperation()`: gives the operation its id, and starts the access
    /// token fetch (or the request, with a test token). Returns the id.
    pub fn start_operation(&self) -> RequestId {
        let id = RequestId::new(new_request_id_string());
        *self.request_operation_id.borrow_mut() = id.clone();
        self.has_retried_authorization.set(false);

        let Some(network) = self.network() else {
            return id;
        };
        let (test_token, is_test) = {
            let s = network.inner.borrow();
            (s.access_token_for_testing.clone(), s.deps.is_test)
        };
        if test_token.is_empty() {
            self.get_access_token(false);
        } else {
            // CHECK_IS_TEST(): the test token skips the fetch only in tests.
            assert!(
                is_test,
                "CHECK_IS_TEST(): the test token is set outside a test"
            );
            self.set_access_token_and_start_request(&test_token);
        }
        id
    }

    /// `InvalidateOperation()`: the operation reports no result any more.
    pub fn invalidate_operation(&self) {
        let request = self.request.borrow_mut().take();
        drop(request);
    }

    /// Starts an access token fetch, which reports to this operation.
    fn get_access_token(&self, invalidate_old: bool) {
        let Some(network) = self.network() else {
            return;
        };
        let (identity, features) = {
            let s = network.inner.borrow();
            (s.deps.identity_manager.clone(), s.deps.features.clone())
        };
        let mut fetcher = self.token_fetcher.borrow_mut().take().unwrap_or_default();
        let weak = self.self_weak.clone();
        {
            let mut guard = identity.borrow_mut();
            let mut tagged = OwnerTaggedIdentity {
                identity: &mut *guard,
                owner: self.owner,
            };
            fetcher.get_access_token(
                &mut tagged,
                &features,
                invalidate_old,
                Box::new(move |result| {
                    if let Some(operation) = weak.upgrade() {
                        operation.on_access_token_fetch_finished(result);
                    }
                }),
            );
        }
        *self.token_fetcher.borrow_mut() = Some(fetcher);
    }

    /// Gives a token fetch result to the fetcher of this operation.
    fn route_access_token_fetch_finished(
        &self,
        local_id: FetchId,
        error: GoogleServiceAuthError,
        access_token_info: AccessTokenInfo,
    ) {
        let fetcher = self.token_fetcher.borrow_mut().take();
        let Some(mut fetcher) = fetcher else {
            return;
        };
        fetcher.access_token_fetch_finished(local_id, error, access_token_info);
        *self.token_fetcher.borrow_mut() = Some(fetcher);
    }

    /// `AccessTokenFetchFinished`: a failed fetch reports a permanent failure.
    /// C++ logs the error, which is not ported here.
    fn on_access_token_fetch_finished(&self, result: Result<String, GoogleServiceAuthError>) {
        match result {
            Err(_error) => {
                self.drop_loader();
                self.report_operation_result(PaymentsRpcResult::PermanentFailure);
            }
            Ok(access_token) => self.set_access_token_and_start_request(&access_token),
        }
    }

    /// Drops the loader of the request in flight, if there is one.
    fn drop_loader(&self) {
        let loader = self.simple_url_loader.borrow_mut().take();
        drop(loader);
    }

    /// `SetAccessTokenAndStartRequest`: sets the token, creates the loader and
    /// starts the download.
    ///
    /// # Panics
    ///
    /// Panics if the client-side timeout is not positive, as `CHECK` does.
    fn set_access_token_and_start_request(&self, access_token: &str) {
        let Some(network) = self.network() else {
            return;
        };
        let mut resource_request = self.initialize_resource_request();
        let bearer = format!("Bearer {access_token}");
        resource_request
            .headers
            .set_header(b"Authorization", bearer.as_bytes());

        let (is_off_the_record, variations, task_queue, factory, production) = {
            let s = network.inner.borrow();
            let factory: Rc<dyn URLLoaderFactory> = s.deps.url_loader_factory.clone();
            (
                s.is_off_the_record,
                s.deps.variations.clone(),
                s.deps.task_queue.clone(),
                factory,
                is_payments_production_enabled(&s.deps.command_line),
            )
        };

        let fields = self.request.borrow_mut().as_mut().map(|request| {
            (
                request.get_request_content(),
                request.get_request_content_type(),
                request.get_timeout(),
            )
        });
        let Some((content, content_type, timeout)) = fields else {
            // The operation was cancelled while its token was fetched. No
            // request is sent, and the operation finishes without a result.
            self.finish_operation();
            return;
        };

        let loader = Rc::new(variations.create_simple_url_loader_with_variations_header(
            task_queue,
            resource_request,
            is_off_the_record,
            annotation_tag("payments_autofill", TRAFFIC_ANNOTATION_TEXT),
        ));
        loader.attach_string_for_upload(content.into_bytes(), Some(content_type.as_bytes()));

        // The sandbox server is slower than production, so the client-side
        // timeout is used only with production.
        if let Some(timeout) = timeout {
            if production {
                assert!(timeout > TimeDelta::ZERO);
                loader.set_timeout_duration(timeout);
            }
        }

        let old_loader = self.simple_url_loader.replace(Some(loader.clone()));
        drop(old_loader);

        let weak = self.self_weak.clone();
        loader.download_to_string_of_unbounded_size(
            Some(factory),
            Box::new(move |body| {
                if let Some(operation) = weak.upgrade() {
                    operation.on_simple_loader_complete(body);
                }
            }),
        );
    }

    /// `InitializeResourceRequest()`: the request for the URL of this
    /// operation's request, with the flags of Payments requests.
    fn initialize_resource_request(&self) -> Box<ResourceRequest> {
        let path = self
            .request
            .borrow_mut()
            .as_mut()
            .map(|request| request.get_request_url_path())
            .unwrap_or_default();
        let url: GURL = match self.network() {
            Some(network) => get_request_url(&network.inner.borrow().deps.command_line, &path),
            None => GURL::default(),
        };
        let mut resource_request = Box::<ResourceRequest>::default();
        resource_request.url = url;
        resource_request.load_flags = LOAD_DISABLE_CACHE;
        resource_request.credentials_mode = CredentialsMode::kOmit;
        resource_request.method = b"POST".to_vec();
        resource_request
    }

    /// `OnSimpleLoaderComplete`: the body callback of the loader.
    fn on_simple_loader_complete(&self, response_body: Option<Vec<u8>>) {
        let loader = self.simple_url_loader.borrow().clone();
        let response_code = loader.as_deref().map_or(-1, response_code_of);
        self.on_simple_loader_complete_internal(response_code, &response_body.unwrap_or_default());
    }

    /// `OnSimpleLoaderCompleteInternalForTesting`: the response handling,
    /// called with the code and body of a response.
    pub fn on_simple_loader_complete_internal_for_testing(&self, response_code: i32, data: &[u8]) {
        self.on_simple_loader_complete_internal(response_code, data);
    }

    /// `OnSimpleLoaderCompleteInternal`: maps the response to a result. A 401
    /// response refreshes the token once, and then the request is retried.
    fn on_simple_loader_complete_internal(&self, response_code: i32, data: &[u8]) {
        let request_info = self.request.borrow().as_ref().map(|request| {
            (
                request.get_timeout().is_some(),
                request.get_histogram_name(),
            )
        });
        let Some((has_timeout, histogram_name)) = request_info else {
            // The operation was invalidated: it finishes without a result.
            self.finish_operation();
            return;
        };

        if has_timeout && (response_code == HTTP_OK || response_code == ERR_TIMED_OUT) {
            if let Some(network) = self.network() {
                let name = format!(
                    "Autofill.PaymentsNetworkInterface.{histogram_name}.ClientSideTimedOut"
                );
                network
                    .inner
                    .borrow()
                    .deps
                    .histograms
                    .record(&name, i64::from(response_code == ERR_TIMED_OUT));
            }
        }

        let result = match response_code {
            HTTP_OK => {
                let mut guard = self.request.borrow_mut();
                match guard.as_mut() {
                    Some(request) => rpc_result_for_ok_response(request.as_mut(), data),
                    None => PaymentsRpcResult::PermanentFailure,
                }
            }
            HTTP_UNAUTHORIZED => {
                if self.has_retried_authorization.get() {
                    PaymentsRpcResult::PermanentFailure
                } else {
                    self.has_retried_authorization.set(true);
                    self.get_access_token(true);
                    return;
                }
            }
            HTTP_REQUEST_TIMEOUT => PaymentsRpcResult::NetworkError,
            // The request hit the client-side timeout.
            ERR_TIMED_OUT => PaymentsRpcResult::ClientSideTimeout,
            _ => PaymentsRpcResult::PermanentFailure,
        };
        self.report_operation_result(result);
    }

    /// `ReportOperationResult`: gives `result` to the request, then removes the
    /// operation from the interface. The delegate may destroy the interface, in
    /// which case nothing else is done.
    ///
    /// # Panics
    ///
    /// Panics if the operation has no request, as `CHECK(request_)` does.
    fn report_operation_result(&self, result: PaymentsRpcResult) {
        let mut request = self.request.borrow_mut().take();
        assert!(request.is_some(), "CHECK(request_)");
        if let Some(request) = request.as_mut() {
            request.respond_to_delegate(result);
        }
        self.finish_operation();
        drop(request);
    }

    /// `OnRequestFinished` of the interface, if the interface is still alive.
    fn finish_operation(&self) {
        let Some(network) = self.network() else {
            return;
        };
        let id = self.request_operation_id.borrow().clone();
        network.on_request_finished(&id);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use chromium_base::command_line::CommandLine;
    use chromium_base::feature::FeatureList;
    use chromium_base::metrics::Histograms;
    use chromium_base::task::TaskQueue;
    use chromium_base::time::Time;
    use chromium_base::value::Dict;
    use chromium_mojom::bindings::{
        DataPipeConsumer, DataPipeProducer, PendingReceiver, PendingRemote,
    };
    use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
    use chromium_mojom::services::network::public::mojom::url_loader::{
        URLLoader, URLLoaderClient,
    };
    use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
    use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
    use chromium_mojom::url::mojom::url::Url as MojomUrl;
    use components_autofill_s11::payments_autofill_client::PaymentsRpcResult;
    use google_apis_gaia_s1::core_account_id::CoreAccountId;
    use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;
    use net_base_s2::net_error_list::ERR_TIMED_OUT;
    use services_network_s1::shared_url_loader_factory::{
        PendingSharedURLLoaderFactory, SharedURLLoaderFactory,
    };
    use services_network_s6::resource_request::ResourceRequest;
    use services_network_s7::simple_url_loader::environment::SimpleUrlLoaderEnvironment;
    use services_network_s7::simple_url_loader::SimpleURLLoader;
    use services_network_s7::simple_watcher::{SimpleWatcher, SimpleWatcherFactory};

    use super::*;
    use crate::payments_access_token_fetcher::{FetchId, PaymentsIdentityManager};
    use crate::payments_network_common::VariationsSimpleUrlLoaderFactory;

    const HTTP_OK_CODE: i32 = 200;
    const HTTP_UNAUTHORIZED_CODE: i32 = 401;

    /// The identity manager of the tests. It keeps the fetches that were
    /// started, and the test answers them.
    #[derive(Default)]
    struct FakeIdentityManager {
        /// The fetches that are waiting for an answer, oldest first.
        pending: Vec<(CoreAccountId, FetchId)>,
        /// The tokens that were removed from the cache.
        removed_tokens: Vec<String>,
    }

    impl PaymentsIdentityManager for FakeIdentityManager {
        fn primary_account_id(&self) -> CoreAccountId {
            CoreAccountId::default()
        }

        fn remove_access_token_from_cache(
            &mut self,
            _account_id: &CoreAccountId,
            access_token: &str,
        ) {
            self.removed_tokens.push(access_token.to_owned());
        }

        fn start_access_token_fetch(&mut self, account_id: &CoreAccountId, fetch_id: FetchId) {
            self.pending.push((account_id.clone(), fetch_id));
        }
    }

    /// The mojo pipes of one started loader: its receiver and its client.
    type ParkedPipes = (
        PendingReceiver<dyn URLLoader>,
        PendingRemote<dyn URLLoaderClient>,
    );

    /// The mojo pipes of the loaders that were started. They are kept open, so
    /// that a loader does not see its pipes close while the test runs.
    #[derive(Default)]
    struct FakeLoaderState {
        started: RefCell<Vec<ParkedPipes>>,
        clones: RefCell<Vec<PendingReceiver<dyn URLLoaderFactory>>>,
    }

    /// A URL loader factory that accepts every request and never answers. The
    /// tests answer the operations themselves.
    struct FakeLoaderFactory {
        state: Rc<FakeLoaderState>,
    }

    impl URLLoaderFactory for FakeLoaderFactory {
        fn create_loader_and_start(
            &self,
            loader: PendingReceiver<dyn URLLoader>,
            _request_id: i32,
            _options: u32,
            _request: URLRequest,
            client: PendingRemote<dyn URLLoaderClient>,
            _traffic_annotation: MutableNetworkTrafficAnnotationTag,
        ) {
            self.state.started.borrow_mut().push((loader, client));
        }

        fn clone(&self, factory: PendingReceiver<dyn URLLoaderFactory>) {
            self.state.clones.borrow_mut().push(factory);
        }
    }

    impl SharedURLLoaderFactory for FakeLoaderFactory {
        fn clone_pending(&self) -> Box<dyn PendingSharedURLLoaderFactory> {
            Box::new(FakePendingFactory {
                state: self.state.clone(),
            })
        }
    }

    struct FakePendingFactory {
        state: Rc<FakeLoaderState>,
    }

    impl PendingSharedURLLoaderFactory for FakePendingFactory {
        fn create_factory(self: Box<Self>) -> Rc<dyn SharedURLLoaderFactory> {
            Rc::new(FakeLoaderFactory { state: self.state })
        }
    }

    /// The watchers of the body pipes. The tests never send a body, so no pipe
    /// becomes ready, and a watcher that never fires is the right fake.
    struct ParkedWatcher {
        _on_ready: Rc<dyn Fn()>,
    }

    impl SimpleWatcher for ParkedWatcher {
        fn arm_or_notify(&self) {}
    }

    /// The environment of the loaders. It converts the request by its URL and
    /// method, which the tests do not look at beyond that.
    struct TestLoaderEnvironment;

    impl SimpleWatcherFactory for TestLoaderEnvironment {
        fn watch_consumer(
            &self,
            _pipe: &DataPipeConsumer,
            on_ready: Rc<dyn Fn()>,
        ) -> Box<dyn SimpleWatcher> {
            Box::new(ParkedWatcher {
                _on_ready: on_ready,
            })
        }

        fn watch_producer(
            &self,
            _pipe: &DataPipeProducer,
            on_ready: Rc<dyn Fn()>,
        ) -> Box<dyn SimpleWatcher> {
            Box::new(ParkedWatcher {
                _on_ready: on_ready,
            })
        }
    }

    impl SimpleUrlLoaderEnvironment for TestLoaderEnvironment {
        fn watcher_factory(&self) -> Rc<dyn SimpleWatcherFactory> {
            Rc::new(TestLoaderEnvironment)
        }

        fn to_mojom_url_request(&self, request: &ResourceRequest) -> Option<URLRequest> {
            Some(URLRequest {
                method: String::from_utf8(request.method.clone()).ok()?,
                url: MojomUrl {
                    url: String::from_utf8(request.url.spec().to_vec()).ok()?,
                },
                ..URLRequest::default()
            })
        }
    }

    /// The variations header is left out, since the tests do not check the
    /// headers of the requests.
    struct PlainLoaders;

    impl VariationsSimpleUrlLoaderFactory for PlainLoaders {
        fn create_simple_url_loader_with_variations_header(
            &self,
            task_queue: TaskQueue,
            resource_request: Box<ResourceRequest>,
            _is_off_the_record: bool,
            annotation: MutableNetworkTrafficAnnotationTag,
        ) -> SimpleURLLoader {
            SimpleURLLoader::create(task_queue, resource_request, annotation)
        }
    }

    /// The request of the tests. It records what the delegate was told.
    struct RecordingRequest {
        results: Rc<RefCell<Vec<PaymentsRpcResult>>>,
    }

    impl PaymentsRequest for RecordingRequest {
        // The gmock NiceMock of C++ returns empty strings for these.
        fn get_request_url_path(&mut self) -> String {
            String::new()
        }

        fn get_request_content_type(&mut self) -> String {
            String::new()
        }

        fn get_request_content(&mut self) -> String {
            String::new()
        }

        fn parse_response(&mut self, _response: &Dict) {}

        fn is_response_complete(&mut self) -> bool {
            true
        }

        fn respond_to_delegate(&mut self, result: PaymentsRpcResult) {
            self.results.borrow_mut().push(result);
        }

        // Not read by the interfaces under test.
        fn chrome_major_version(&self) -> i32 {
            0
        }
    }

    /// A request whose delegate runs `on_respond`, and returns without using
    /// itself again.
    struct ClosureRunningRequest {
        on_respond: Option<Box<dyn FnOnce()>>,
    }

    impl PaymentsRequest for ClosureRunningRequest {
        fn get_request_url_path(&mut self) -> String {
            "path".to_owned()
        }

        fn get_request_content_type(&mut self) -> String {
            "application/json".to_owned()
        }

        fn get_request_content(&mut self) -> String {
            "{}".to_owned()
        }

        fn parse_response(&mut self, _response: &Dict) {}

        fn is_response_complete(&mut self) -> bool {
            true
        }

        fn respond_to_delegate(&mut self, _result: PaymentsRpcResult) {
            if let Some(on_respond) = self.on_respond.take() {
                on_respond();
            }
        }

        fn chrome_major_version(&self) -> i32 {
            0
        }
    }

    fn recording_request() -> (
        Box<dyn PaymentsRequest>,
        Rc<RefCell<Vec<PaymentsRpcResult>>>,
    ) {
        let results = Rc::new(RefCell::new(Vec::new()));
        (
            Box::new(RecordingRequest {
                results: results.clone(),
            }),
            results,
        )
    }

    /// The state that one test shares with its interface.
    struct Harness {
        /// The interface. It is an `Option`, so that a delegate can destroy it.
        base: Rc<RefCell<Option<MultipleRequestPaymentsNetworkInterfaceBase>>>,
        identity: Rc<RefCell<FakeIdentityManager>>,
        loaders: Rc<FakeLoaderState>,
    }

    impl Harness {
        fn new() -> Self {
            let identity = Rc::new(RefCell::new(FakeIdentityManager::default()));
            let loaders = Rc::new(FakeLoaderState::default());
            let deps = PaymentsNetworkDeps {
                task_queue: TaskQueue::default(),
                url_loader_factory: Rc::new(FakeLoaderFactory {
                    state: loaders.clone(),
                }),
                identity_manager: identity.clone(),
                account_info_getter: None,
                variations: Rc::new(PlainLoaders),
                command_line: CommandLine::from_argv(["chrome"]),
                features: Rc::new(FeatureList::default()),
                histograms: Histograms::default(),
                is_test: true,
            };
            SimpleURLLoader::set_environment(Rc::new(TestLoaderEnvironment));
            let base = MultipleRequestPaymentsNetworkInterfaceBase::new(deps, false);
            Self {
                base: Rc::new(RefCell::new(Some(base))),
                identity,
                loaders,
            }
        }

        /// Runs `f` on the interface. The borrow is held only during `f`.
        fn with<R>(&self, f: impl FnOnce(&MultipleRequestPaymentsNetworkInterfaceBase) -> R) -> R {
            let guard = self.base.borrow();
            let base = guard.as_ref().expect("the interface is alive");
            f(base)
        }

        fn issue(&self, request: Box<dyn PaymentsRequest>) -> RequestId {
            self.with(|base| base.issue_request(request))
        }

        fn operations_size(&self) -> usize {
            self.with(|base| base.operations_for_testing().len())
        }

        /// The number of URL loaders that were started through the fake factory.
        fn loaders_started(&self) -> usize {
            self.loaders.started.borrow().len()
        }

        /// Answers the oldest pending token fetch with a token. Does nothing
        /// if no fetch is pending.
        fn issue_oauth_token(&self) {
            let pending = {
                let mut identity = self.identity.borrow_mut();
                if identity.pending.is_empty() {
                    None
                } else {
                    Some(identity.pending.remove(0))
                }
            };
            if let Some((_account_id, fetch_id)) = pending {
                let info = AccessTokenInfo::new("token".to_owned(), Time::default(), String::new());
                self.with(|base| {
                    base.access_token_fetch_finished(
                        fetch_id,
                        GoogleServiceAuthError::default(),
                        info,
                    )
                });
            }
        }

        /// Answers the oldest pending token fetch with `error`.
        fn respond_oauth_token_with_error(&self, error: GoogleServiceAuthError) {
            let pending = {
                let mut identity = self.identity.borrow_mut();
                if identity.pending.is_empty() {
                    None
                } else {
                    Some(identity.pending.remove(0))
                }
            };
            if let Some((_account_id, fetch_id)) = pending {
                self.with(|base| {
                    base.access_token_fetch_finished(fetch_id, error, AccessTokenInfo::default())
                });
            }
        }

        fn return_response_for_operation(&self, id: &RequestId, response_code: i32, body: &str) {
            let operation = self.with(|base| base.operation_for_testing(id));
            let operation = operation.expect("the operation is in flight");
            operation
                .on_simple_loader_complete_internal_for_testing(response_code, body.as_bytes());
        }
    }

    fn assert_results(results: &RefCell<Vec<PaymentsRpcResult>>, expected: &[PaymentsRpcResult]) {
        assert_eq!(results.borrow().as_slice(), expected);
    }

    // Tests to make sure multiple requests at one time are supported.

    // Tests that two requests both succeeded and they work independently.
    #[test]
    fn success() {
        let h = Harness::new();
        let (request1, results1) = recording_request();
        let (request2, results2) = recording_request();

        // First request starts.
        let id1 = h.issue(request1);
        h.issue_oauth_token();
        assert_eq!(h.operations_size(), 1);

        // Second request starts.
        let id2 = h.issue(request2);
        h.issue_oauth_token();
        assert_eq!(h.operations_size(), 2);

        // Simulate response for first request is received.
        h.return_response_for_operation(&id1, HTTP_OK_CODE, "{}");
        assert_eq!(h.operations_size(), 1);

        // Response for second request is received.
        h.return_response_for_operation(&id2, HTTP_OK_CODE, "{}");
        assert_eq!(h.operations_size(), 0);

        assert_results(&results1, &[PaymentsRpcResult::Success]);
        assert_results(&results2, &[PaymentsRpcResult::Success]);
    }

    // Tests that one request failing in access token fetching does not affect
    // another request.
    #[test]
    fn access_token_fetch_failed() {
        let h = Harness::new();
        let (request1, results1) = recording_request();
        let (request2, results2) = recording_request();

        // First request starts.
        let id1 = h.issue(request1);
        h.issue_oauth_token();
        assert_eq!(h.operations_size(), 1);

        // Second request is never sent because of the access token fetching failure.
        h.issue(request2);
        assert_eq!(h.operations_size(), 2);
        h.respond_oauth_token_with_error(GoogleServiceAuthError::from_connection_error(
            ERR_TIMED_OUT,
        ));
        assert_eq!(h.operations_size(), 1);

        // Simulate response for first request is received.
        h.return_response_for_operation(&id1, HTTP_OK_CODE, "{}");
        assert_eq!(h.operations_size(), 0);

        assert_results(&results1, &[PaymentsRpcResult::Success]);
        assert_results(&results2, &[PaymentsRpcResult::PermanentFailure]);
    }

    // Tests that one request having access token expired does not affect
    // another request. The request should refetch the access token and assume
    // resent request succeeded.
    #[test]
    fn access_token_expired_retry_succeeded() {
        let h = Harness::new();
        let (request1, results1) = recording_request();
        let (request2, results2) = recording_request();

        // First request starts.
        let id1 = h.issue(request1);
        h.issue_oauth_token();
        assert_eq!(h.operations_size(), 1);

        // Second request starts.
        let id2 = h.issue(request2);
        assert_eq!(h.operations_size(), 2);

        // Simulate response for first request is received, but with an unauthorized
        // error. Token refetch should start.
        h.return_response_for_operation(&id1, HTTP_UNAUTHORIZED_CODE, "{}");
        assert_eq!(h.operations_size(), 2);

        // Issue another token and resend request.
        h.issue_oauth_token();
        assert_eq!(h.operations_size(), 2);
        h.return_response_for_operation(&id1, HTTP_OK_CODE, "{}");
        assert_eq!(h.operations_size(), 1);

        // Response for the second request is received.
        h.return_response_for_operation(&id2, HTTP_OK_CODE, "{}");
        assert_eq!(h.operations_size(), 0);

        assert_results(&results1, &[PaymentsRpcResult::Success]);
        assert_results(&results2, &[PaymentsRpcResult::Success]);
    }

    // Tests that one request having access token expired does not affect
    // another request. The request should refetch the access token and assume
    // resent request still failed with unauthorized error.
    #[test]
    fn access_token_expired_retry_failed() {
        let h = Harness::new();
        let (request1, results1) = recording_request();
        let (request2, results2) = recording_request();

        // First request starts.
        let id1 = h.issue(request1);
        h.issue_oauth_token();
        assert_eq!(h.operations_size(), 1);

        // Second request starts.
        let id2 = h.issue(request2);
        assert_eq!(h.operations_size(), 2);

        // Simulate response for first request is received, but with an unauthorized
        // error. Token refetch should start.
        h.return_response_for_operation(&id1, HTTP_UNAUTHORIZED_CODE, "{}");
        assert_eq!(h.operations_size(), 2);

        // Issue another token and resend request, but still receive an unauthorized
        // error. This time the request will end with permanent failure.
        h.issue_oauth_token();
        assert_eq!(h.operations_size(), 2);
        h.return_response_for_operation(&id1, HTTP_UNAUTHORIZED_CODE, "{}");
        assert_eq!(h.operations_size(), 1);

        // Response for the second request is received.
        h.return_response_for_operation(&id2, HTTP_OK_CODE, "{}");
        assert_eq!(h.operations_size(), 0);

        assert_results(&results1, &[PaymentsRpcResult::PermanentFailure]);
        assert_results(&results2, &[PaymentsRpcResult::Success]);
    }

    // Test that one request with an error response does not affect another request.
    #[test]
    fn response_error() {
        let h = Harness::new();
        let (request1, results1) = recording_request();
        let (request2, results2) = recording_request();

        // First request starts.
        let id1 = h.issue(request1);
        h.issue_oauth_token();
        assert_eq!(h.operations_size(), 1);

        // Second request starts.
        let id2 = h.issue(request2);
        h.issue_oauth_token();
        assert_eq!(h.operations_size(), 2);

        // Simulate response for first request is received but with a temporary error.
        h.return_response_for_operation(
            &id1,
            HTTP_OK_CODE,
            "{\"error\": {\"code\": \"internal\", \
             \"api_error_reason\": \"\"}, \
             \"decline_details\": {\"user_message_title\": \
             \"\", \"user_message_description\": \
             \"\"}}",
        );
        assert_eq!(h.operations_size(), 1);

        // Response for second request is received.
        h.return_response_for_operation(&id2, HTTP_OK_CODE, "{}");
        assert_eq!(h.operations_size(), 0);

        assert_results(&results1, &[PaymentsRpcResult::TryAgainFailure]);
        assert_results(&results2, &[PaymentsRpcResult::Success]);
    }

    // Tests that canceling one request does not affect other requests.
    #[test]
    fn request_canceled() {
        let h = Harness::new();
        let (request1, results1) = recording_request();
        let (request2, results2) = recording_request();

        // First request starts.
        let id1 = h.issue(request1);
        h.issue_oauth_token();
        assert_eq!(h.operations_size(), 1);

        // Second request starts.
        let id2 = h.issue(request2);
        h.issue_oauth_token();
        assert_eq!(h.operations_size(), 2);

        // Cancel the second request (it is invalidated but is still being tracked).
        h.with(|base| base.cancel_request_with_id(&id2));
        assert_eq!(h.operations_size(), 2);

        // Simulate response for first request is received.
        h.return_response_for_operation(&id1, HTTP_OK_CODE, "{}");
        assert_eq!(h.operations_size(), 1);
        // Simulate response for second request is received.
        h.return_response_for_operation(&id2, HTTP_OK_CODE, "{}");
        assert_eq!(h.operations_size(), 0);

        assert_results(&results1, &[PaymentsRpcResult::Success]);
        assert_results(&results2, &[]);
    }

    // Tests that the delegate may destroy the network interface synchronously from
    // within `PaymentsRequest::RespondToDelegate()`.
    // Regression test for crbug.com/594668788.
    #[test]
    fn delegate_destroys_network_interface_in_response() {
        let h = Harness::new();
        let cell = h.base.clone();
        let on_respond: Box<dyn FnOnce()> = Box::new(move || {
            let taken = cell.borrow_mut().take();
            drop(taken);
        });
        let id = h.issue(Box::new(ClosureRunningRequest {
            on_respond: Some(on_respond),
        }));
        h.issue_oauth_token();
        assert_eq!(h.operations_size(), 1);

        // Must not use the destroyed interface or its operation after responding.
        h.return_response_for_operation(&id, HTTP_OK_CODE, "{}");
        assert!(h.base.borrow().is_none());
    }

    // A request that is cancelled while its token is fetched sends nothing, and
    // its operation is removed without a result when the token arrives.
    #[test]
    fn request_canceled_before_token_arrives() {
        let h = Harness::new();
        let (request1, results1) = recording_request();
        let id1 = h.issue(request1);
        h.with(|base| base.cancel_request_with_id(&id1));
        assert_eq!(h.operations_size(), 1);
        assert_eq!(h.identity.borrow().pending.len(), 1);

        h.issue_oauth_token();
        assert_eq!(h.operations_size(), 0);
        assert_eq!(h.loaders_started(), 0);
        assert_results(&results1, &[]);
    }

    #[test]
    fn test_access_token_skips_the_fetch() {
        let h = Harness::new();
        h.with(|base| base.set_access_token_for_testing("test-token".to_owned()));
        let (request, results) = recording_request();
        let id = h.issue(request);
        assert!(h.identity.borrow().pending.is_empty());
        h.return_response_for_operation(&id, HTTP_OK_CODE, "{}");
        assert_eq!(h.operations_size(), 0);
        assert_results(&results, &[PaymentsRpcResult::Success]);
    }
}
