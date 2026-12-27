// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the tests of `device_management_service_unittest.cc` that go
//! through [`DeviceManagementService`], with a fake URL loader and the task
//! queue as the clock.
//!
//! The C++ `FakeJobConfiguration` is a `DMServerJobConfiguration`, which is in
//! no slice. [`TestConfig`] is its behaviour without the request building: the
//! job type, the authentication, the payload and the retry callbacks, and the
//! status of the response (`MapNetErrorAndResponseToDMStatus`). It does not add
//! the `retry` and `last_error` URL parameters, or the request type parameter.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_base::token::TestRandom;
use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;
use chromium_proto::components::policy::proto::device_management_backend::{
    DeviceManagementErrorDetail, DeviceManagementResponse,
};
use chromium_proto::wire::Message;
use components_policy_s1::cloud_policy_constants::DeviceManagementStatus;
use components_policy_s1::dm_auth::DMAuth;
use components_policy_s2::features::CBCM_REQUIRE_ERROR_DETAIL_FOR_UNENROLLMENT;
use net_base_s2::load_flags::LOAD_BYPASS_PROXY;
use net_base_s2::net_error_list::{
    ERR_NETWORK_CHANGED, ERR_PROXY_CONNECTION_FAILED, ERR_TIMED_OUT, OK,
};
use net_cookies_s2::site_for_cookies::SiteForCookies;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use url_s2::gurl::GURL;

use super::service::{
    LoaderHandle, LoaderRequest, LoaderResponseInfo, LoaderResult, SharedUrlLoaderFactory,
};
use super::*;

const SERVICE_URL: &str = "https://example.com/management_service";
const O_AUTH_TOKEN: &str = "oauth-token";
const ENROLLMENT_TOKEN: &str = "enrollment_token";

/// `MockDeviceManagementServiceConfiguration`: the server URL is the only
/// parameter that the tests read.
struct TestServiceConfiguration;

impl Configuration for TestServiceConfiguration {
    fn get_dm_server_url(&self) -> String {
        SERVICE_URL.to_owned()
    }
    fn get_agent_parameter(&self) -> String {
        String::new()
    }
    fn get_platform_parameter(&self) -> String {
        String::new()
    }
    fn get_realtime_reporting_server_url(&self) -> String {
        String::new()
    }
    fn get_encrypted_reporting_server_url(&self) -> String {
        String::new()
    }
}

/// A request that the fake loader has not answered yet.
struct PendingRequest {
    id: u64,
    /// The job was cancelled. As in `network::TestURLLoaderFactory`, the entry
    /// stays in the list until a response for its URL removes it, and it
    /// never completes.
    cancelled: bool,
    url: GURL,
    load_flags: i32,
    credentials_mode: CredentialsMode,
    site_for_cookies: SiteForCookies,
    /// The `Authorization` header, if the request has one.
    authorization: Option<Vec<u8>>,
    payload: Vec<u8>,
    complete: Box<dyn FnOnce(LoaderResult)>,
}

/// `network::TestURLLoaderFactory`: the requests wait until the test answers
/// them. A request with a timeout fails with `ERR_TIMED_OUT` when the timeout
/// passes, as a `SimpleURLLoader` does.
struct FakeUrlLoaderFactory {
    queue: TaskQueue,
    next_id: Cell<u64>,
    pending: RefCell<Vec<PendingRequest>>,
    this: RefCell<std::rc::Weak<FakeUrlLoaderFactory>>,
}

impl FakeUrlLoaderFactory {
    fn new(queue: TaskQueue) -> Rc<Self> {
        let factory = Rc::new(Self {
            queue,
            next_id: Cell::new(0),
            pending: RefCell::new(Vec::new()),
            this: RefCell::new(std::rc::Weak::new()),
        });
        *factory.this.borrow_mut() = Rc::downgrade(&factory);
        factory
    }

    /// `pending_requests()`: how many requests wait.
    fn pending_count(&self) -> usize {
        self.pending.borrow().len()
    }

    /// `pending_requests()->at(index).request`: the URL of a pending request.
    fn url_at(&self, index: usize) -> Option<GURL> {
        self.pending.borrow().get(index).map(|r| r.url.clone())
    }

    fn load_flags_at(&self, index: usize) -> Option<i32> {
        self.pending.borrow().get(index).map(|r| r.load_flags)
    }

    /// `request.SendsCookies()`.
    fn sends_cookies_at(&self, index: usize) -> Option<bool> {
        self.pending
            .borrow()
            .get(index)
            .map(|r| r.credentials_mode == CredentialsMode::kInclude)
    }

    fn site_for_cookies_at(&self, index: usize) -> Option<SiteForCookies> {
        self.pending
            .borrow()
            .get(index)
            .map(|r| r.site_for_cookies.clone())
    }

    /// `request.headers.GetHeader("Authorization")`.
    fn authorization_at(&self, index: usize) -> Option<Vec<u8>> {
        self.pending
            .borrow()
            .get(index)
            .and_then(|r| r.authorization.clone())
    }

    fn payload_at(&self, index: usize) -> Option<Vec<u8>> {
        self.pending.borrow().get(index).map(|r| r.payload.clone())
    }

    /// `AddResponse` and `ClearResponses`: completes every pending request
    /// with the URL of the request at `index`.
    fn respond(&self, index: usize, result: LoaderResult) {
        let completed: Vec<PendingRequest> = {
            let mut pending = self.pending.borrow_mut();
            let Some(url) = pending.get(index).map(|r| r.url.clone()) else {
                return;
            };
            let mut completed = Vec::new();
            let mut i = 0;
            while i < pending.len() {
                if pending[i].url == url {
                    completed.push(pending.remove(i));
                } else {
                    i += 1;
                }
            }
            completed
        };
        for request in completed {
            if !request.cancelled {
                (request.complete)(result.clone());
            }
        }
    }
}

impl SharedUrlLoaderFactory for FakeUrlLoaderFactory {
    fn download_to_string(
        &self,
        request: LoaderRequest,
        on_complete: Box<dyn FnOnce(LoaderResult)>,
    ) -> LoaderHandle {
        let id = self.next_id.get() + 1;
        self.next_id.set(id);
        let timeout = request.timeout;
        self.pending.borrow_mut().push(PendingRequest {
            id,
            cancelled: false,
            url: request.resource_request.url.clone(),
            load_flags: request.resource_request.load_flags,
            credentials_mode: request.resource_request.credentials_mode,
            site_for_cookies: request.resource_request.site_for_cookies.clone(),
            authorization: request
                .resource_request
                .headers
                .get_header(b"Authorization"),
            payload: request.payload,
            complete: on_complete,
        });
        let weak = self.this.borrow().clone();
        if let Some(timeout) = timeout {
            let weak = weak.clone();
            self.queue.post_delayed(timeout, move || {
                if let Some(factory) = weak.upgrade() {
                    factory.time_out(id);
                }
            });
        }
        // Cancelling marks the request, as destroying the loader does. The
        // entry stays in the list, as in `TestURLLoaderFactory`.
        LoaderHandle::new(move || {
            if let Some(factory) = weak.upgrade() {
                if let Some(entry) = factory.pending.borrow_mut().iter_mut().find(|r| r.id == id) {
                    entry.cancelled = true;
                }
            }
        })
    }
}

impl FakeUrlLoaderFactory {
    /// The timeout of a request passed without an answer.
    fn time_out(&self, id: u64) {
        let request = {
            let mut pending = self.pending.borrow_mut();
            match pending.iter().position(|r| r.id == id) {
                // A cancelled request keeps its entry and never completes.
                Some(index) if !pending[index].cancelled => pending.remove(index),
                _ => return,
            }
        };
        (request.complete)(LoaderResult {
            net_error: ERR_TIMED_OUT,
            response_info: None,
            response_body: None,
        });
    }
}

/// What the callbacks of a job reported (`OnJobDone`, `OnJobRetry` and
/// `OnShouldJobRetry`).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Event {
    JobDone {
        status: DeviceManagementStatus,
        net_error: i32,
        body: Vec<u8>,
    },
    JobRetry {
        response_code: i32,
        body: Vec<u8>,
    },
    ShouldJobRetry {
        response_code: i32,
        body: Vec<u8>,
    },
}

/// `MapNetErrorAndResponseToDMStatus` of `DMServerJobConfiguration` for the
/// `kDeviceNotFound` response code, as on Linux (not ChromeOS). The response
/// body is read for its error details, and `require_error_detail` is the value
/// of `kCbcmRequireErrorDetailForUnenrollment`. Other codes use
/// [`map_net_error_and_response_to_dm_status`].
fn map_job_status(
    net_error: i32,
    response_code: i32,
    response_body: &[u8],
    require_error_detail: bool,
) -> DeviceManagementStatus {
    if net_error != OK || response_code != DeviceManagementService::DEVICE_NOT_FOUND {
        return map_net_error_and_response_to_dm_status(net_error, response_code);
    }
    // The error details of the body decide the status, if the body parses.
    if let Ok(response) = DeviceManagementResponse::decode(response_body) {
        if response
            .error_detail
            .contains(&DeviceManagementErrorDetail::CBCM_DELETION_POLICY_PREFERENCE_DELETE_TOKEN)
        {
            return DeviceManagementStatus::DmStatusServiceDeviceNeedsReset;
        }
        if response.error_detail.contains(
            &DeviceManagementErrorDetail::CBCM_DELETION_POLICY_PREFERENCE_INVALIDATE_TOKEN,
        ) {
            return DeviceManagementStatus::DmStatusServiceDeviceNotFound;
        }
    }
    if require_error_detail {
        DeviceManagementStatus::DmStatusHttpStatusError
    } else {
        DeviceManagementStatus::DmStatusServiceDeviceNotFound
    }
}

/// `MapNetErrorAndResponseToDMStatus` of `DMServerJobConfiguration`, without
/// the error details of a `kDeviceNotFound` response: that code maps to
/// `DmStatusServiceDeviceNotFound` here. [`map_job_status`] adds the error
/// details.
fn map_net_error_and_response_to_dm_status(
    net_error: i32,
    response_code: i32,
) -> DeviceManagementStatus {
    use DeviceManagementService as S;
    if net_error != OK {
        return DeviceManagementStatus::DmStatusRequestFailed;
    }
    match response_code {
        S::SUCCESS => DeviceManagementStatus::DmStatusSuccess,
        S::INVALID_ARGUMENT => DeviceManagementStatus::DmStatusRequestInvalid,
        S::INVALID_AUTH_COOKIE_OR_DM_TOKEN => {
            DeviceManagementStatus::DmStatusServiceManagementTokenInvalid
        }
        S::MISSING_LICENSES => DeviceManagementStatus::DmStatusServiceMissingLicenses,
        S::DEVICE_MANAGEMENT_NOT_ALLOWED => {
            DeviceManagementStatus::DmStatusServiceManagementNotSupported
        }
        S::PENDING_APPROVAL => DeviceManagementStatus::DmStatusServiceActivationPending,
        S::REQUEST_TOO_LARGE => DeviceManagementStatus::DmStatusRequestTooLarge,
        S::CONSUMER_ACCOUNT_WITH_PACKAGED_LICENSE => {
            DeviceManagementStatus::DmStatusServiceConsumerAccountWithPackagedLicense
        }
        S::INVALID_URL | S::INTERNAL_SERVER_ERROR | S::SERVICE_UNAVAILABLE => {
            DeviceManagementStatus::DmStatusTemporaryUnavailable
        }
        S::DEVICE_NOT_FOUND => DeviceManagementStatus::DmStatusServiceDeviceNotFound,
        S::POLICY_NOT_FOUND => DeviceManagementStatus::DmStatusServicePolicyNotFound,
        S::INVALID_SERIAL_NUMBER => DeviceManagementStatus::DmStatusServiceInvalidSerialNumber,
        S::TOO_MANY_REQUESTS => DeviceManagementStatus::DmStatusServiceTooManyRequests,
        S::DOMAIN_MISMATCH => DeviceManagementStatus::DmStatusServiceDomainMismatch,
        S::DEPROVISIONED => DeviceManagementStatus::DmStatusServiceDeprovisioned,
        S::DEVICE_ID_CONFLICT => DeviceManagementStatus::DmStatusServiceDeviceIdConflict,
        S::ARC_DISABLED => DeviceManagementStatus::DmStatusServiceArcDisabled,
        S::INVALID_DOMAINLESS_CUSTOMER => {
            DeviceManagementStatus::DmStatusServiceEnterpriseAccountIsNotEligibleToEnroll
        }
        S::TOS_HAS_NOT_BEEN_ACCEPTED => {
            DeviceManagementStatus::DmStatusServiceEnterpriseTosHasNotBeenAccepted
        }
        S::ILLEGAL_ACCOUNT_FOR_PACKAGED_EDU_LICENSE => {
            DeviceManagementStatus::DmStatusServiceIllegalAccountForPackagedEduLicense
        }
        S::INVALID_PACKAGED_DEVICE_FOR_KIOSK => {
            DeviceManagementStatus::DmStatusServiceInvalidPackagedDeviceForKiosk
        }
        S::ORG_UNIT_ENROLLMENT_LIMIT_EXCEEDED => {
            DeviceManagementStatus::DmStatusServiceOrgUnitEnrollmentLimitExceeeded
        }
        _ if (500..=599).contains(&response_code) => {
            DeviceManagementStatus::DmStatusTemporaryUnavailable
        }
        _ => DeviceManagementStatus::DmStatusHttpStatusError,
    }
}

/// The job configuration of the tests (`FakeJobConfiguration`).
/// A hook that runs once, after the job's callback.
type OnDone = Rc<RefCell<Option<Box<dyn FnOnce()>>>>;

struct TestConfig {
    base: JobConfigurationBase,
    loader: Rc<dyn SharedUrlLoaderFactory>,
    payload: Vec<u8>,
    should_retry_response: RetryMethod,
    timeout: Option<TimeDelta>,
    /// The HTTP status codes that the configuration retries
    /// (`DMServerJobConfiguration::retryable_http_status_codes_`). `None`
    /// uses `should_retry_response` for every response.
    retryable_codes: Option<Vec<i32>>,
    /// `kCbcmRequireErrorDetailForUnenrollment`, read when the response arrives.
    require_error_detail: bool,
    events: Rc<RefCell<Vec<Event>>>,
    /// Runs inside the completion callback, after the event is recorded. The
    /// tests use it to drop the job in its own callback.
    on_done: OnDone,
}

impl JobConfiguration for TestConfig {
    fn get_type(&self) -> JobType {
        self.base.get_type()
    }
    fn get_auth(&self) -> &DMAuth {
        self.base.get_auth()
    }
    fn get_query_params(&self) -> &ParameterMap {
        self.base.get_query_params()
    }
    fn get_resource_request(&self, bypass_proxy: bool, _last_error: i32) -> ResourceRequest {
        self.base
            .get_resource_request(&url_parse_s1::gurl(SERVICE_URL), bypass_proxy)
    }
    fn get_payload(&self) -> Vec<u8> {
        self.payload.clone()
    }
    fn get_content_type(&self) -> String {
        self.base.get_content_type()
    }
    fn is_expected_response_mime_type(&self, mime_type: &[u8]) -> bool {
        self.base.is_expected_response_mime_type(mime_type)
    }
    fn are_cookies_used(&self) -> bool {
        self.base.are_cookies_used()
    }
    fn get_traffic_annotation_tag(&self) -> NetworkTrafficAnnotationTag {
        self.base.get_traffic_annotation_tag()
    }
    fn get_uma_name(&self) -> String {
        format!(
            "Enterprise.DMServerRequestSuccess.{}",
            get_job_type_as_string(self.get_type())
        )
    }
    fn should_retry(&mut self, response_code: i32, response_body: &[u8]) -> RetryMethod {
        self.events.borrow_mut().push(Event::ShouldJobRetry {
            response_code,
            body: response_body.to_vec(),
        });
        match &self.retryable_codes {
            // `DMServerJobConfiguration::ShouldRetry`.
            Some(codes) if codes.contains(&response_code) => RetryMethod::RetryWithDelay,
            Some(_) => RetryMethod::NoRetry,
            None => self.should_retry_response,
        }
    }
    fn on_before_retry(&mut self, response_code: i32, response_body: &[u8]) {
        self.events.borrow_mut().push(Event::JobRetry {
            response_code,
            body: response_body.to_vec(),
        });
    }
    fn get_timeout_duration(&self) -> Option<TimeDelta> {
        self.timeout
    }
    fn get_url_loader_factory(&self) -> Rc<dyn SharedUrlLoaderFactory> {
        self.loader.clone()
    }
    fn on_url_load_complete(&mut self, net_error: i32, response_code: i32, response_body: &[u8]) {
        let status = map_job_status(
            net_error,
            response_code,
            response_body,
            self.require_error_detail,
        );
        self.events.borrow_mut().push(Event::JobDone {
            status,
            net_error,
            body: response_body.to_vec(),
        });
        let hook = self.on_done.borrow_mut().take();
        if let Some(hook) = hook {
            hook();
        }
    }
}

/// The fixture of the tests (`DeviceManagementServiceTestBase`).
struct Fixture {
    queue: TaskQueue,
    histograms: Histograms,
    loader: Rc<FakeUrlLoaderFactory>,
    service: DeviceManagementService,
    events: Rc<RefCell<Vec<Event>>>,
    on_done: OnDone,
    /// `expected_retry_count_`.
    expected_retry_count: i64,
    /// `last_job_type_`.
    last_job_type: String,
    /// How many samples of the request histogram were checked so far.
    checked_samples: usize,
    /// Whether `kCbcmRequireErrorDetailForUnenrollment` is on in `features`.
    require_error_detail: bool,
}

impl Fixture {
    /// `DeviceManagementServiceTestBase()`: a service that is initialized.
    fn new() -> Self {
        let fixture = Self::with_features(FeatureList::default(), true);
        fixture.service.set_retry_delay_for_testing(0);
        fixture
    }

    /// A service with the given features. It is initialized if `initialize` is set.
    fn with_features(features: FeatureList, initialize: bool) -> Self {
        let queue = TaskQueue::default();
        let histograms = Histograms::default();
        let require_error_detail = features.is_enabled(&CBCM_REQUIRE_ERROR_DETAIL_FOR_UNENROLLMENT);
        let loader = FakeUrlLoaderFactory::new(queue.clone());
        let service = DeviceManagementService::new(
            Box::new(TestServiceConfiguration),
            queue.clone(),
            features,
            histograms.clone(),
            Rc::new(TestRandom(Cell::new(7))),
        );
        if initialize {
            service.schedule_initialization(0);
            queue.run_until_idle();
        }
        Self {
            queue,
            histograms,
            loader,
            service,
            events: Rc::new(RefCell::new(Vec::new())),
            on_done: Rc::new(RefCell::new(None)),
            expected_retry_count: 0,
            last_job_type: String::new(),
            checked_samples: 0,
            require_error_detail,
        }
    }

    /// `StartJob(type, auth, oauth_token, payload, method, timeout)`.
    fn start_job(
        &mut self,
        job_type: JobType,
        auth: DMAuth,
        oauth_token: Option<&str>,
        payload: &[u8],
        method: RetryMethod,
        timeout: TimeDelta,
    ) -> Job {
        self.start_job_with_cookies(job_type, auth, oauth_token, payload, method, timeout, false)
    }

    /// `StartJob` with the `use_cookies` parameter.
    #[allow(clippy::too_many_arguments)]
    fn start_job_with_cookies(
        &mut self,
        job_type: JobType,
        auth: DMAuth,
        oauth_token: Option<&str>,
        payload: &[u8],
        method: RetryMethod,
        timeout: TimeDelta,
        use_cookies: bool,
    ) -> Job {
        self.last_job_type = get_job_type_as_string(job_type).to_owned();
        let config = TestConfig {
            base: JobConfigurationBase::new(
                job_type,
                auth,
                oauth_token.map(str::to_owned),
                use_cookies,
            ),
            loader: self.loader.clone(),
            payload: payload.to_vec(),
            should_retry_response: method,
            timeout: (timeout.in_micros() != 0).then_some(timeout),
            retryable_codes: None,
            require_error_detail: self.require_error_detail,
            events: self.events.clone(),
            on_done: self.on_done.clone(),
        };
        self.service.create_job(Box::new(config))
    }

    /// `StartRegistrationJob(payload, method)`.
    fn start_registration_job(&mut self, payload: &[u8], method: RetryMethod) -> Job {
        self.start_job(
            JobType::Registration,
            DMAuth::no_auth(),
            Some(O_AUTH_TOKEN),
            payload,
            method,
            TimeDelta::ZERO,
        )
    }

    /// `StartBrowserRegistrationJob(payload, method, timeout)`.
    fn start_browser_registration_job(
        &mut self,
        payload: &[u8],
        method: RetryMethod,
        timeout: TimeDelta,
    ) -> Job {
        self.start_job(
            JobType::BrowserRegistration,
            DMAuth::from_enrollment_token(ENROLLMENT_TOKEN),
            None,
            payload,
            method,
            timeout,
        )
    }

    /// `StartPolicyFetchJob(payload, method)`.
    fn start_policy_fetch_job(&mut self, payload: &[u8], method: RetryMethod) -> Job {
        self.start_job(
            JobType::PolicyFetch,
            DMAuth::no_auth(),
            Some(O_AUTH_TOKEN),
            payload,
            method,
            TimeDelta::ZERO,
        )
    }

    /// `SendResponse(net_error, http_status, response, index, mime, proxied)`,
    /// then `RunUntilIdle()`.
    fn send_response(
        &mut self,
        net_error: i32,
        http_status: i32,
        response: &[u8],
        index: usize,
        mime_type: &str,
        was_fetched_via_proxy: bool,
    ) {
        assert!(index < self.loader.pending_count(), "no request to answer");
        self.loader.respond(
            index,
            LoaderResult {
                net_error,
                response_info: Some(LoaderResponseInfo {
                    was_fetched_via_proxy,
                    mime_type: mime_type.as_bytes().to_vec(),
                    response_code: Some(http_status),
                }),
                response_body: Some(response.to_vec()),
            },
        );
        self.queue.run_until_idle();
    }

    /// `SendResponse` for a request that is the first one.
    fn send_response_ok(&mut self, http_status: i32, response: &[u8]) {
        self.send_response(OK, http_status, response, 0, "", false);
    }

    /// `VerifyMetrics(status, net_error)`, for the job that finished. The
    /// histogram of the job type has one new sample: the retry count of a
    /// success, `RequestFailed` for a network error, and `RequestError` for a
    /// server error.
    fn verify_metrics(&mut self, status: DeviceManagementStatus, net_error: i32) {
        let name = format!("Enterprise.DMServerRequestSuccess.{}", self.last_job_type);
        let samples = self.histograms.samples(&name);
        assert_eq!(
            samples.len(),
            self.checked_samples + 1,
            "one new sample of {name}"
        );
        self.checked_samples = samples.len();
        let expected = if net_error != OK {
            i64::from(DMServerRequestSuccess::RequestFailed as i32)
        } else if status != DeviceManagementStatus::DmStatusSuccess
            && status != DeviceManagementStatus::DmStatusResponseDecodingError
        {
            i64::from(DMServerRequestSuccess::RequestError as i32)
        } else {
            self.expected_retry_count
        };
        assert_eq!(samples.last().copied(), Some(expected), "sample of {name}");
    }

    /// Takes the events of the callbacks, and checks the metrics of each
    /// finished job.
    fn take_events(&mut self) -> Vec<Event> {
        let events: Vec<Event> = self.events.borrow_mut().drain(..).collect();
        for event in &events {
            if let Event::JobDone {
                status, net_error, ..
            } = event
            {
                self.verify_metrics(*status, *net_error);
            }
        }
        events
    }
}

#[test]
fn cancel_request_after_shutdown() {
    let mut fixture = Fixture::new();
    let request_job = fixture.start_policy_fetch_job(b"", RetryMethod::NoRetry);
    assert_eq!(fixture.loader.pending_count(), 1);

    // Shut down the service, then cancel the job.
    fixture.service.shutdown();
    drop(request_job);
    fixture.queue.run_until_idle();
    assert!(fixture.take_events().is_empty());
}

#[test]
fn job_queueing() {
    // Start with a service that is not initialized.
    let mut fixture = Fixture::with_features(FeatureList::default(), false);
    fixture.service.set_retry_delay_for_testing(0);

    let body = b"expected-response".to_vec();
    let request_job = fixture.start_registration_job(b"", RetryMethod::NoRetry);
    // No request is made before the service is initialized.
    assert_eq!(fixture.loader.pending_count(), 0);

    // Initializing the service starts the job.
    fixture.service.schedule_initialization(0);
    fixture.queue.run_until_idle();
    assert_eq!(fixture.loader.pending_count(), 1);

    fixture.send_response_ok(200, &body);
    let events = fixture.take_events();
    assert_eq!(
        events,
        vec![
            Event::ShouldJobRetry {
                response_code: 200,
                body: body.clone(),
            },
            Event::JobDone {
                status: DeviceManagementStatus::DmStatusSuccess,
                net_error: OK,
                body,
            },
        ]
    );
    drop(request_job);
}

#[test]
fn cancel_during_callback() {
    let mut fixture = Fixture::new();
    let request_job = Rc::new(RefCell::new(Some(
        fixture.start_registration_job(b"", RetryMethod::NoRetry),
    )));
    assert_eq!(fixture.loader.pending_count(), 1);

    // The callback drops the job that it belongs to.
    let holder = request_job.clone();
    *fixture.on_done.borrow_mut() = Some(Box::new(move || {
        holder.borrow_mut().take();
    }));

    fixture.send_response_ok(500, b"");
    let events = fixture.take_events();
    assert_eq!(
        events.last(),
        Some(&Event::JobDone {
            status: DeviceManagementStatus::DmStatusTemporaryUnavailable,
            net_error: OK,
            body: Vec::new(),
        })
    );
    // The job was reset inside its callback.
    assert!(request_job.borrow().is_none());
}

#[test]
fn retry_on_bad_response_from_proxy() {
    // A request that is not expected to succeed.
    let mut fixture = Fixture::new();
    let request_job = fixture.start_registration_job(b"payload", RetryMethod::NoRetry);
    assert_eq!(
        fixture
            .loader
            .load_flags_at(0)
            .map(|f| f & LOAD_BYPASS_PROXY),
        Some(0)
    );
    let original_url = fixture.loader.url_at(0).expect("one request");
    let upload_data = fixture.loader.payload_at(0).expect("one request");

    // A valid HTTP response, that was made by a bad proxy. The job retries
    // at once, so the configuration is not asked, only told.
    fixture.send_response(OK, 200, b"", 0, "bad/type", true);
    let events = fixture.take_events();
    assert_eq!(
        events,
        vec![Event::JobRetry {
            response_code: 200,
            body: Vec::new(),
        }]
    );

    // A new fetch bypasses the proxy, to the same URL, with the same body.
    assert_eq!(fixture.loader.pending_count(), 1);
    assert_ne!(
        fixture.loader.load_flags_at(0).unwrap_or(0) & LOAD_BYPASS_PROXY,
        0
    );
    assert_eq!(fixture.loader.url_at(0), Some(original_url));
    assert_eq!(fixture.loader.payload_at(0), Some(upload_data));
    drop(request_job);
}

#[test]
fn accept_mime_type_from_proxy() {
    // A request that is expected to succeed.
    let mut fixture = Fixture::new();
    let request_job = fixture.start_registration_job(b"", RetryMethod::NoRetry);
    assert_eq!(
        fixture
            .loader
            .load_flags_at(0)
            .map(|f| f & LOAD_BYPASS_PROXY),
        Some(0)
    );

    fixture.send_response(OK, 200, b"", 0, "application/x-protobuffer", true);
    let events = fixture.take_events();
    assert_eq!(
        events,
        vec![
            Event::ShouldJobRetry {
                response_code: 200,
                body: Vec::new(),
            },
            Event::JobDone {
                status: DeviceManagementStatus::DmStatusSuccess,
                net_error: OK,
                body: Vec::new(),
            },
        ]
    );
    drop(request_job);
}

#[test]
fn retry_on_json_mime_type_from_proxy_for_dm_server() {
    let mut fixture = Fixture::new();
    let request_job = fixture.start_registration_job(b"", RetryMethod::NoRetry);
    assert_eq!(
        fixture
            .loader
            .load_flags_at(0)
            .map(|f| f & LOAD_BYPASS_PROXY),
        Some(0)
    );

    fixture.send_response(OK, 200, b"{}", 0, "application/json", true);
    let events = fixture.take_events();
    assert!(events.iter().all(|e| !matches!(e, Event::JobDone { .. })));
    assert!(events.iter().any(|e| *e
        == Event::JobRetry {
            response_code: 200,
            body: b"{}".to_vec(),
        }));

    assert_eq!(fixture.loader.pending_count(), 1);
    assert_ne!(
        fixture.loader.load_flags_at(0).unwrap_or(0) & LOAD_BYPASS_PROXY,
        0
    );
    drop(request_job);
}

#[test]
fn browser_registration_request_with_timeout() {
    let mut fixture = Fixture::new();
    let timeout = TimeDelta::from_secs(30);
    let request_job = fixture.start_browser_registration_job(b"", RetryMethod::NoRetry, timeout);
    assert_eq!(fixture.loader.pending_count(), 1);

    // Fast forward 30 seconds and one more.
    fixture
        .queue
        .fast_forward_by(timeout + TimeDelta::from_secs(1));
    let events = fixture.take_events();
    // In enrollment timeout cases, the status is DM_STATUS_REQUEST_FAILED, and
    // the network error is ERR_TIMED_OUT.
    assert_eq!(
        events.last(),
        Some(&Event::JobDone {
            status: DeviceManagementStatus::DmStatusRequestFailed,
            net_error: ERR_TIMED_OUT,
            body: Vec::new(),
        })
    );
    drop(request_job);
}

#[test]
fn retry_on_proxy_error() {
    // The URL query checks of the C++ test (`retry` and `last_error`) are not
    // here: `DMServerJobConfiguration::GetURL` adds them, and it is in no slice.
    let mut fixture = Fixture::new();
    let request_job = fixture.start_registration_job(b"", RetryMethod::NoRetry);
    assert_eq!(
        fixture
            .loader
            .load_flags_at(0)
            .map(|f| f & LOAD_BYPASS_PROXY),
        Some(0)
    );
    let upload_data = fixture.loader.payload_at(0).expect("one request");

    // Generate a callback with a proxy failure.
    fixture.send_response(ERR_PROXY_CONNECTION_FAILED, 0, b"", 0, "", false);
    assert_eq!(
        fixture.take_events(),
        vec![Event::JobRetry {
            response_code: 0,
            body: Vec::new()
        }]
    );

    // A new fetch was started that bypasses the proxy, with the same body.
    assert_eq!(fixture.loader.pending_count(), 1);
    assert_ne!(
        fixture.loader.load_flags_at(0).unwrap_or(0) & LOAD_BYPASS_PROXY,
        0
    );
    assert_eq!(fixture.loader.payload_at(0), Some(upload_data));
    drop(request_job);
}

#[test]
fn retry_on_network_changes() {
    // The URL query checks of the C++ test are not here, see retry_on_proxy_error.
    let mut fixture = Fixture::new();
    let request_job = fixture.start_registration_job(b"", RetryMethod::NoRetry);
    let original_upload_data = fixture.loader.payload_at(0).expect("one request");

    // Make it fail with ERR_NETWORK_CHANGED.
    fixture.send_response(ERR_NETWORK_CHANGED, 0, b"", 0, "", false);

    // A new fetch retries this job, after OnJobRetry, with the same body.
    assert_eq!(
        fixture.take_events(),
        vec![Event::JobRetry {
            response_code: 0,
            body: Vec::new()
        }]
    );
    assert_eq!(fixture.loader.pending_count(), 1);
    assert_eq!(fixture.loader.payload_at(0), Some(original_upload_data));
    drop(request_job);
}

#[test]
fn policy_fetch_retry_immediately() {
    // A policy fetch must not wait before its retry.
    let mut fixture = Fixture::new();
    fixture.service.set_retry_delay_for_testing(60_000);
    let request_job = fixture.start_policy_fetch_job(b"", RetryMethod::NoRetry);
    let original_upload_data = fixture.loader.payload_at(0).expect("one request");

    // Make it fail with ERR_NETWORK_CHANGED.
    fixture.send_response(ERR_NETWORK_CHANGED, 0, b"", 0, "", false);
    assert_eq!(
        fixture.take_events(),
        vec![Event::JobRetry {
            response_code: 0,
            body: Vec::new()
        }]
    );
    assert_eq!(fixture.loader.pending_count(), 1);
    assert_eq!(fixture.loader.payload_at(0), Some(original_upload_data));

    // The request succeeds after one retry.
    fixture.expected_retry_count = 1;
    fixture.send_response_ok(200, b"");
    let events = fixture.take_events();
    assert_eq!(
        events.last(),
        Some(&Event::JobDone {
            status: DeviceManagementStatus::DmStatusSuccess,
            net_error: OK,
            body: Vec::new(),
        })
    );
    drop(request_job);
}

#[test]
fn retry_limit() {
    let mut fixture = Fixture::new();
    let request_job = fixture.start_registration_job(b"", RetryMethod::NoRetry);

    // The network fails kMaxRetries times, and each failure is retried.
    for _ in 0..DeviceManagementService::MAX_RETRIES {
        assert_eq!(fixture.loader.pending_count(), 1);
        fixture.send_response(ERR_NETWORK_CHANGED, 0, b"", 0, "", false);
        assert_eq!(
            fixture.take_events(),
            vec![Event::JobRetry {
                response_code: 0,
                body: Vec::new()
            }]
        );
    }

    // At the next failure the service gives up, and passes the error on.
    assert_eq!(fixture.loader.pending_count(), 1);
    fixture.send_response(ERR_NETWORK_CHANGED, 0, b"", 0, "", false);
    let events = fixture.take_events();
    assert_eq!(
        events.last(),
        Some(&Event::JobDone {
            status: DeviceManagementStatus::DmStatusRequestFailed,
            net_error: ERR_NETWORK_CHANGED,
            body: Vec::new(),
        })
    );
    drop(request_job);
}

#[test]
fn cancel_during_retry() {
    let mut fixture = Fixture::new();
    let request_job = fixture.start_registration_job(b"", RetryMethod::NoRetry);

    // Make it fail with ERR_NETWORK_CHANGED: the retry is scheduled.
    fixture.send_response(ERR_NETWORK_CHANGED, 0, b"", 0, "", false);

    // Cancel the job before the retry runs. This must not crash, and no request
    // is made.
    drop(request_job);
    fixture.queue.run_until_idle();
    // The retry request was started during the response, and it is cancelled
    // now. Its entry stays in the list, as in `TestURLLoaderFactory`.
    assert_eq!(fixture.loader.pending_count(), 1);
    assert_eq!(
        fixture.take_events(),
        vec![Event::JobRetry {
            response_code: 0,
            body: Vec::new()
        }]
    );
}

/// `StartOidcEnrollmentJob` without the profile ID, which is a DM server
/// parameter.
impl Fixture {
    fn start_oidc_enrollment_job(&mut self) -> Job {
        self.start_job(
            JobType::OidcRegistration,
            DMAuth::from_oidc_response(ID_TOKEN),
            Some(O_AUTH_TOKEN),
            b"",
            RetryMethod::NoRetry,
            TimeDelta::ZERO,
        )
    }
}

const ID_TOKEN: &str = "id-token";

/// Cancelling a job that waits for its response makes no callbacks.
fn check_cancel(mut fixture: Fixture, job: Job) {
    assert_eq!(fixture.loader.pending_count(), 1);
    // There shouldn't be any callbacks.
    drop(job);
    fixture.queue.run_until_idle();
    assert!(fixture.take_events().is_empty());
}

#[test]
fn cancel_register_request() {
    let mut fixture = Fixture::new();
    let job = fixture.start_registration_job(b"", RetryMethod::NoRetry);
    assert_eq!(fixture.loader.pending_count(), 1);
    check_cancel(fixture, job);
}

#[test]
fn cancel_cert_based_register_request() {
    let mut fixture = Fixture::new();
    let job = fixture.start_job(
        JobType::CertBasedRegistration,
        DMAuth::no_auth(),
        None,
        b"",
        RetryMethod::NoRetry,
        TimeDelta::ZERO,
    );
    check_cancel(fixture, job);
}

#[test]
fn cancel_browser_registration_request() {
    let mut fixture = Fixture::new();
    let job = fixture.start_browser_registration_job(b"", RetryMethod::NoRetry, TimeDelta::ZERO);
    check_cancel(fixture, job);
}

#[test]
fn cancel_oidc_enrollment_request() {
    let mut fixture = Fixture::new();
    let job = fixture.start_oidc_enrollment_job();
    check_cancel(fixture, job);
}

#[test]
fn cancel_api_auth_code_fetch() {
    let mut fixture = Fixture::new();
    let job = fixture.start_job(
        JobType::ApiAuthCodeFetch,
        DMAuth::no_auth(),
        Some(O_AUTH_TOKEN),
        b"",
        RetryMethod::NoRetry,
        TimeDelta::ZERO,
    );
    check_cancel(fixture, job);
}

#[test]
fn cancel_policy_request() {
    let mut fixture = Fixture::new();
    let job = fixture.start_policy_fetch_job(b"", RetryMethod::NoRetry);
    check_cancel(fixture, job);
}

#[test]
fn request_with_cookies() {
    let mut fixture = Fixture::new();
    let job = fixture.start_job_with_cookies(
        JobType::ChromeProfileReport,
        DMAuth::no_auth(),
        None,
        b"",
        RetryMethod::NoRetry,
        TimeDelta::ZERO,
        true,
    );
    assert_eq!(fixture.loader.sends_cookies_at(0), Some(true));
    let site = fixture.loader.site_for_cookies_at(0).expect("one request");
    let expected = SiteForCookies::from_url(
        &url_parse_s1::Url::default(),
        &net_base_s1::registry_controlled_domain::RuleList::default(),
        &url_parse_s1::gurl(SERVICE_URL),
    );
    assert!(site.is_equivalent(&expected));

    // Generate the response.
    fixture.send_response_ok(200, b"");
    assert_eq!(
        fixture.take_events(),
        vec![
            Event::ShouldJobRetry {
                response_code: 200,
                body: Vec::new(),
            },
            Event::JobDone {
                status: DeviceManagementStatus::DmStatusSuccess,
                net_error: OK,
                body: Vec::new(),
            },
        ]
    );
    drop(job);
}

#[test]
fn request_without_cookies() {
    let mut fixture = Fixture::new();
    let job = fixture.start_job_with_cookies(
        JobType::ChromeProfileReport,
        DMAuth::no_auth(),
        None,
        b"",
        RetryMethod::NoRetry,
        TimeDelta::ZERO,
        false,
    );
    assert_eq!(fixture.loader.sends_cookies_at(0), Some(false));

    // Generate the response.
    fixture.send_response_ok(200, b"");
    assert_eq!(fixture.take_events().len(), 2);
    drop(job);
}

/// The `DeviceManagementServiceFailedRequestTest` cases.
mod failed_request;

/// The request-building cases of `DeviceManagementServiceTest`.
mod requests;

/// The `DeviceManagementServiceQueueTest` cases.
mod queue;

/// The retry cases of the time manipulation and the histogram tests.
mod retry;
