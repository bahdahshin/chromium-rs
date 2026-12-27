// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the `DeviceManagementServiceQueueTest` cases of
//! `device_management_service_unittest.cc`: the scope queues, the watchdog and
//! the retries of queued jobs.
//!
//! The C++ jobs are `DMServerJobConfiguration`s. [`QueueConfig`] has the
//! parts of that class that the queue reads: the request type of the URL
//! (`request=`), the queueing scope (`c:<client_id>`, or `p:<profile_id>` when
//! the client ID is empty) and the queueing info of each job type. The table of
//! the queueing info is the one of `DMServerJobConfiguration::GetQueueingInfo`,
//! and the request types are those of `JobTypeToRequestType`.
//!
//! The protobuf request bodies that a few tests set up are not built here.
//! They do not change the queue decision, which depends only on the job type.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_base::token::TestRandom;
use components_policy_s1::cloud_policy_constants::{dm_protocol, DeviceManagementStatus};
use components_policy_s1::dm_auth::DMAuth;
use components_policy_s2::features::{
    DM_SERVER_REQUEST_QUEUE_SLOT_TIMEOUT, QUEUE_CONTENDING_DM_SERVER_REQUESTS,
};
use net_base_s1::url_util::get_value_for_key_in_query;
use net_base_s2::net_error_list::{ERR_NETWORK_CHANGED, OK};
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use services_network_s6::resource_request::ResourceRequest;

use super::super::service::{Job, LoaderResponseInfo, LoaderResult, SharedUrlLoaderFactory};
use super::super::DeviceManagementService;
use super::super::{
    get_job_type_as_string, JobConfiguration, JobConfigurationBase, JobType, ParameterMap,
    QueuePriority, QueueingInfo,
};
use super::{
    map_net_error_and_response_to_dm_status, FakeUrlLoaderFactory, TestServiceConfiguration,
    SERVICE_URL,
};

use dm_protocol::{PARAM_DEVICE_ID, PARAM_PROFILE_ID, PARAM_REQUEST};

const DM_TOKEN: &str = "device-management-token";
const CLIENT_ID: &str = "device-id";
const PROFILE_ID: &str = "profile-id";

/// `JobConfiguration::JobType` to the `request=` value of the URL
/// (`JobTypeToRequestType` of `dmserver_job_configurations.cc`).
fn request_type(job_type: JobType) -> &'static str {
    use dm_protocol as p;
    match job_type {
        JobType::AutoEnrollment => p::VALUE_REQUEST_AUTO_ENROLLMENT,
        JobType::Registration => p::VALUE_REQUEST_REGISTER,
        JobType::OidcRegistration => p::VALUE_REQUEST_REGISTER_PROFILE,
        JobType::PolicyFetch => p::VALUE_REQUEST_POLICY,
        JobType::ApiAuthCodeFetch => p::VALUE_REQUEST_API_AUTHORIZATION,
        JobType::Unregistration => p::VALUE_REQUEST_UNREGISTER,
        JobType::UploadCertificate => p::VALUE_REQUEST_UPLOAD_CERTIFICATE,
        JobType::DeviceStateRetrieval => p::VALUE_REQUEST_DEVICE_STATE_RETRIEVAL,
        JobType::UploadStatus => p::VALUE_REQUEST_UPLOAD_STATUS,
        JobType::RemoteCommands => p::VALUE_REQUEST_REMOTE_COMMANDS,
        JobType::AttributeUpdatePermission => p::VALUE_REQUEST_DEVICE_ATTRIBUTE_UPDATE_PERMISSION,
        JobType::AttributeUpdate => p::VALUE_REQUEST_DEVICE_ATTRIBUTE_UPDATE,
        JobType::GcmIdUpdate => p::VALUE_REQUEST_GCM_ID_UPDATE,
        JobType::AndroidManagementCheck => p::VALUE_REQUEST_CHECK_ANDROID_MANAGEMENT,
        JobType::CertBasedRegistration => p::VALUE_REQUEST_CERT_BASED_REGISTER,
        JobType::TokenBasedDeviceRegistration => p::VALUE_REQUEST_TOKEN_BASED_REGISTER,
        JobType::ActiveDirectoryEnrollPlayUser => {
            p::VALUE_REQUEST_ACTIVE_DIRECTORY_ENROLL_PLAY_USER
        }
        JobType::ActiveDirectoryPlayActivity => p::VALUE_REQUEST_ACTIVE_DIRECTORY_PLAY_ACTIVITY,
        JobType::BrowserRegistration => p::VALUE_REQUEST_REGISTER_BROWSER,
        JobType::ChromeDesktopReport => p::VALUE_REQUEST_CHROME_DESKTOP_REPORT,
        JobType::InitialEnrollmentStateRetrieval => {
            p::VALUE_REQUEST_INITIAL_ENROLLMENT_STATE_RETRIEVAL
        }
        JobType::UploadPolicyValidationReport => p::VALUE_REQUEST_UPLOAD_POLICY_VALIDATION_REPORT,
        JobType::RequestSamlUrl => p::VALUE_REQUEST_PUBLIC_SAML_USER,
        JobType::ChromeOsUserReport => p::VALUE_REQUEST_CHROME_OS_USER_REPORT,
        JobType::CertProvisioningRequest => p::VALUE_REQUEST_CERT_PROVISIONING_REQUEST,
        JobType::PsmHasDeviceStateRequest => p::VALUE_REQUEST_PSM_HAS_DEVICE_STATE,
        JobType::CheckUserAccount => p::VALUE_CHECK_USER_ACCOUNT,
        JobType::BrowserUploadPublicKey => p::VALUE_BROWSER_UPLOAD_PUBLIC_KEY,
        JobType::UploadEuiccInfo => p::VALUE_REQUEST_UPLOAD_EUICC_INFO,
        JobType::ChromeProfileReport => p::VALUE_REQUEST_CHROME_PROFILE_REPORT,
        JobType::UploadFmRegistrationToken => p::VALUE_REQUEST_FM_REGISTRATION_TOKEN_UPLOAD,
        JobType::PolicyAgentRegistration => p::VALUE_REQUEST_REGISTER_POLICY_AGENT,
        JobType::DeterminePromotionEligibility => p::VALUE_REQUEST_DETERMINE_PROMOTION_ELIGIBILITY,
        JobType::GenerateChromeProfileChallenge => {
            p::VALUE_REQUEST_GENERATE_CHROME_PROFILE_CHALLENGE
        }
        JobType::UserManagementStatusAndPolicies => {
            p::VALUE_REQUEST_USER_MANAGEMENT_STATUS_AND_POLICIES
        }
        JobType::RenewDmToken => p::VALUE_REQUEST_RENEW_DM_TOKEN,
        // Not DM server requests: the C++ calls NOTREACHED().
        JobType::Invalid | JobType::UploadRealTimeReport | JobType::UploadEncryptedReport => "",
    }
}

/// The job of the queue tests: a `DMServerJobConfiguration` with the parts that
/// the queue reads.
struct QueueConfig {
    base: JobConfigurationBase,
    loader: Rc<dyn SharedUrlLoaderFactory>,
    /// `scope_key_`: empty if the job is not queued.
    scope_key: String,
    /// The callback of the job (`DMServerJobConfiguration::Callback`).
    callback: Option<Box<dyn FnOnce(DeviceManagementStatus)>>,
}

impl JobConfiguration for QueueConfig {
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
    fn get_url_loader_factory(&self) -> Rc<dyn SharedUrlLoaderFactory> {
        self.loader.clone()
    }
    fn on_url_load_complete(&mut self, net_error: i32, response_code: i32, response_body: &[u8]) {
        let _ = response_body;
        let status = map_net_error_and_response_to_dm_status(net_error, response_code);
        if let Some(callback) = self.callback.take() {
            callback(status);
        }
    }
    fn get_payload(&self) -> Vec<u8> {
        Vec::new()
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
    fn get_queueing_info(&self) -> Option<QueueingInfo> {
        if self.scope_key.is_empty() {
            return None;
        }
        let priority = match self.get_type() {
            // Bypass the queue: separate-endpoint reporting, ephemeral-ID
            // pre-enrollment and account checks, and the Active Directory types.
            JobType::Invalid
            | JobType::UploadRealTimeReport
            | JobType::UploadEncryptedReport
            | JobType::CheckUserAccount
            | JobType::AndroidManagementCheck
            | JobType::PsmHasDeviceStateRequest
            | JobType::DeviceStateRetrieval
            | JobType::AutoEnrollment
            | JobType::InitialEnrollmentStateRetrieval
            | JobType::ActiveDirectoryEnrollPlayUser
            | JobType::ActiveDirectoryPlayActivity => return None,
            JobType::Registration
            | JobType::BrowserRegistration
            | JobType::OidcRegistration
            | JobType::CertBasedRegistration
            | JobType::TokenBasedDeviceRegistration
            | JobType::PolicyAgentRegistration
            | JobType::RenewDmToken
            | JobType::Unregistration
            | JobType::PolicyFetch
            | JobType::UserManagementStatusAndPolicies => QueuePriority::High,
            JobType::ApiAuthCodeFetch
            | JobType::ChromeDesktopReport
            | JobType::ChromeProfileReport
            | JobType::ChromeOsUserReport
            | JobType::UploadStatus
            | JobType::RemoteCommands
            | JobType::BrowserUploadPublicKey
            | JobType::CertProvisioningRequest
            | JobType::UploadCertificate
            | JobType::GenerateChromeProfileChallenge
            | JobType::RequestSamlUrl
            | JobType::AttributeUpdatePermission
            | JobType::AttributeUpdate => QueuePriority::Medium,
            JobType::GcmIdUpdate
            | JobType::UploadPolicyValidationReport
            | JobType::UploadEuiccInfo
            | JobType::UploadFmRegistrationToken
            | JobType::DeterminePromotionEligibility => QueuePriority::Low,
        };
        Some(QueueingInfo {
            scope_key: self.scope_key.clone(),
            priority,
        })
    }
}

/// `MakeConfig`: a queue job of the given type, with the client ID and the
/// profile ID of the `DMServerJobConfiguration::CreateParams`.
fn queue_config(
    loader: &Rc<FakeUrlLoaderFactory>,
    job_type: JobType,
    client_id: &str,
    profile_id: Option<&str>,
    callback: Option<Box<dyn FnOnce(DeviceManagementStatus)>>,
) -> Box<dyn JobConfiguration> {
    let mut base =
        JobConfigurationBase::new(job_type, DMAuth::from_dm_token(DM_TOKEN), None, false);
    base.add_parameter(PARAM_REQUEST, request_type(job_type));
    // The constructor of `DMServerJobConfiguration` adds the device and profile
    // IDs, so that the URLs of different jobs differ.
    base.add_parameter(PARAM_DEVICE_ID, client_id);
    if let Some(profile) = profile_id {
        base.add_parameter(PARAM_PROFILE_ID, profile);
    }
    // `DMServerJobConfiguration`: the client ID wins over the profile ID for the
    // scope, and an empty scope bypasses the queue.
    let scope_key = if !client_id.is_empty() {
        format!("c:{client_id}")
    } else {
        match profile_id {
            Some(profile) if !profile.is_empty() => format!("p:{profile}"),
            _ => String::new(),
        }
    };
    Box::new(QueueConfig {
        base,
        loader: loader.clone(),
        scope_key,
        callback,
    })
}

/// `base::test::TaskEnvironment` with `MOCK_TIME`, the service and the fake URL
/// loader of the queue tests (`DeviceManagementServiceQueueTest`).
struct QueueFixture {
    queue: TaskQueue,
    histograms: Histograms,
    loader: Rc<FakeUrlLoaderFactory>,
    features: FeatureList,
    service: Rc<DeviceManagementService>,
}

/// The feature list of the fixture: the queue is on.
fn queue_features() -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(&QUEUE_CONTENDING_DM_SERVER_REQUESTS, true);
    features
}

/// A callback that records that it ran.
fn flag_callback(done: &Rc<Cell<bool>>) -> Option<Box<dyn FnOnce(DeviceManagementStatus)>> {
    let done = done.clone();
    Some(Box::new(move |_status| done.set(true)))
}

fn new_flag() -> Rc<Cell<bool>> {
    Rc::new(Cell::new(false))
}

impl QueueFixture {
    /// `DeviceManagementServiceQueueTest()`: the queue is on, and the service is
    /// initialized.
    fn new() -> Self {
        Self::with_features(queue_features(), true)
    }

    /// A fixture with the given features. `initialize` is `ResetService`'s flag.
    fn with_features(features: FeatureList, initialize: bool) -> Self {
        let queue = TaskQueue::default();
        let histograms = Histograms::default();
        let loader = FakeUrlLoaderFactory::new(queue.clone());
        let service = Self::make_service(&queue, &features, &histograms);
        let fixture = Self {
            queue,
            histograms,
            loader,
            features,
            service,
        };
        if initialize {
            fixture.service.schedule_initialization(0);
            fixture.queue.fast_forward_by(TimeDelta::ZERO);
        }
        fixture
    }

    fn make_service(
        queue: &TaskQueue,
        features: &FeatureList,
        histograms: &Histograms,
    ) -> Rc<DeviceManagementService> {
        Rc::new(DeviceManagementService::new(
            Box::new(TestServiceConfiguration),
            queue.clone(),
            features.clone(),
            histograms.clone(),
            Rc::new(TestRandom(Cell::new(7))),
        ))
    }

    /// `ResetService(initialize)`: a new service with the fixture's features.
    /// The old service is destroyed, and its jobs are not cancelled by it.
    fn reset_service(&mut self, initialize: bool) {
        self.service = Self::make_service(&self.queue, &self.features, &self.histograms);
        if initialize {
            self.service.schedule_initialization(0);
            self.queue.fast_forward_by(TimeDelta::ZERO);
        }
    }

    /// `MakeConfig(type, client_id, profile_id, callback)`.
    fn make_config(
        &self,
        job_type: JobType,
        client_id: &str,
        profile_id: Option<&str>,
        callback: Option<Box<dyn FnOnce(DeviceManagementStatus)>>,
    ) -> Box<dyn JobConfiguration> {
        queue_config(&self.loader, job_type, client_id, profile_id, callback)
    }

    /// `service_->CreateJob(MakeConfig(...))`.
    fn start(&self, job_type: JobType, client_id: &str, profile_id: Option<&str>) -> Job {
        self.service
            .create_job(self.make_config(job_type, client_id, profile_id, None))
    }

    /// `pending_requests()->size()`.
    fn pending(&self) -> usize {
        self.loader.pending_count()
    }

    /// `GetPendingRequestParam(index, key)`: empty if there is no such request.
    fn param(&self, index: usize, key: &str) -> String {
        let Some(url) = self.loader.url_at(index) else {
            return String::new();
        };
        get_value_for_key_in_query(&url, key)
            .map(|value| String::from_utf8_lossy(&value).into_owned())
            .unwrap_or_default()
    }

    /// `CompletePendingRequest(index, net_error, http_status, body)`.
    fn complete(&self, index: usize, net_error: i32, http_status: i32, body: &[u8]) {
        assert!(index < self.pending(), "no request to complete");
        self.loader.respond(
            index,
            LoaderResult {
                net_error,
                response_info: Some(LoaderResponseInfo {
                    was_fetched_via_proxy: false,
                    mime_type: b"application/x-protobuffer".to_vec(),
                    response_code: Some(http_status),
                }),
                response_body: Some(body.to_vec()),
            },
        );
    }

    /// `FastForwardBy(delta)`.
    fn fast_forward_by(&self, delta: TimeDelta) {
        self.queue.fast_forward_by(delta);
    }

    /// The histogram samples of `name`.
    fn samples(&self, name: &str) -> Vec<i64> {
        self.histograms.samples(name)
    }
}

/// `Enterprise.DMServerRequestQueueWaitTime.<type>`.
fn wait_time_name(job_type: &str) -> String {
    format!("Enterprise.DMServerRequestQueueWaitTime.{job_type}")
}

/// `Enterprise.DMServerRequestQueueWatchdogEvicted.<type>`.
fn evicted_name(job_type: &str) -> String {
    format!("Enterprise.DMServerRequestQueueWatchdogEvicted.{job_type}")
}

/// `ExpectUniqueSample` of a boolean histogram: one sample, with the value.
fn expect_unique_bool(fixture: &QueueFixture, name: &str, value: bool) {
    assert_eq!(fixture.samples(name), vec![i64::from(value)], "{name}");
}

#[test]
fn feature_disabled_does_not_queue() {
    let mut features = FeatureList::default();
    features.set_enabled(&QUEUE_CONTENDING_DM_SERVER_REQUESTS, false);
    let fixture = QueueFixture::with_features(features, true);

    let _job1 = fixture.start(JobType::PolicyFetch, CLIENT_ID, None);
    let _job2 = fixture.start(JobType::ChromeDesktopReport, CLIENT_ID, None);

    assert_eq!(fixture.pending(), 2);
    for job_type in ["PolicyFetch", "ChromeDesktopReport"] {
        assert!(fixture.samples(&wait_time_name(job_type)).is_empty());
        assert!(fixture.samples(&evicted_name(job_type)).is_empty());
    }
}

#[test]
fn serializes_contending_requests_in_same_browser_scope() {
    let fixture = QueueFixture::new();
    let job1_done = new_flag();
    let job2_done = new_flag();
    let _job1 = fixture.service.create_job(fixture.make_config(
        JobType::PolicyFetch,
        CLIENT_ID,
        None,
        flag_callback(&job1_done),
    ));
    let _job2 = fixture.service.create_job(fixture.make_config(
        JobType::ChromeDesktopReport,
        CLIENT_ID,
        None,
        flag_callback(&job2_done),
    ));

    // Only the first request starts; the second waits in the scope queue.
    assert_eq!(fixture.pending(), 1);
    assert_eq!(
        fixture.param(0, PARAM_REQUEST),
        dm_protocol::VALUE_REQUEST_POLICY
    );
    assert_eq!(fixture.samples(&wait_time_name("PolicyFetch")), vec![0]);

    fixture.fast_forward_by(TimeDelta::from_secs(2));
    fixture.complete(0, OK, 200, b"");
    assert!(job1_done.get());
    assert!(!job2_done.get());

    // Pumping the queue starts the report with a 2s wait time.
    fixture.fast_forward_by(TimeDelta::ZERO);
    assert_eq!(fixture.pending(), 1);
    assert_eq!(
        fixture.param(0, PARAM_REQUEST),
        dm_protocol::VALUE_REQUEST_CHROME_DESKTOP_REPORT
    );
    expect_unique_bool(&fixture, &evicted_name("PolicyFetch"), false);
    assert_eq!(
        fixture.samples(&wait_time_name("ChromeDesktopReport")),
        vec![2000]
    );

    fixture.complete(0, OK, 200, b"");
    assert!(job2_done.get());
    expect_unique_bool(&fixture, &evicted_name("ChromeDesktopReport"), false);
}

#[test]
fn reentrant_callback_creates_and_cancels_jobs_while_pending_exists() {
    let fixture = QueueFixture::new();
    let canceled_pending: Rc<RefCell<Option<Job>>> = Rc::new(RefCell::new(None));
    let reentrant_low: Rc<RefCell<Option<Job>>> = Rc::new(RefCell::new(None));
    let active_done = new_flag();
    let canceled_done = new_flag();
    let surviving_done = new_flag();
    let reentrant_done = new_flag();

    // The callback of the active job cancels a waiting job and creates another
    // one in the same scope.
    let service = fixture.service.clone();
    let loader = fixture.loader.clone();
    let canceled_slot = canceled_pending.clone();
    let reentrant_slot = reentrant_low.clone();
    let reentrant_flag = reentrant_done.clone();
    let active_flag = active_done.clone();
    let active_job = fixture.service.create_job(fixture.make_config(
        JobType::PolicyFetch,
        CLIENT_ID,
        None,
        Some(Box::new(move |_status| {
            active_flag.set(true);
            let taken = canceled_slot.borrow_mut().take();
            drop(taken);
            let job = service.create_job(queue_config(
                &loader,
                JobType::UploadFmRegistrationToken,
                CLIENT_ID,
                None,
                Some(Box::new(move |_status| reentrant_flag.set(true))),
            ));
            *reentrant_slot.borrow_mut() = Some(job);
            // `reentrant_low` queues behind `surviving_pending`.
            assert_eq!(loader.pending_count(), 0);
        })),
    ));
    *canceled_pending.borrow_mut() = Some(fixture.service.create_job(fixture.make_config(
        JobType::PolicyFetch,
        CLIENT_ID,
        None,
        flag_callback(&canceled_done),
    )));
    let _surviving_pending = fixture.service.create_job(fixture.make_config(
        JobType::ChromeDesktopReport,
        CLIENT_ID,
        None,
        flag_callback(&surviving_done),
    ));
    assert_eq!(fixture.pending(), 1);

    // Completing `active_job` releases the lease, runs the re-entrant callback,
    // and then the posted pump starts only the higher-priority report.
    fixture.complete(0, OK, 200, b"");
    assert!(active_done.get());
    assert!(reentrant_low.borrow().is_some());
    fixture.fast_forward_by(TimeDelta::ZERO);
    assert_eq!(fixture.pending(), 1);
    assert_eq!(
        fixture.param(0, PARAM_REQUEST),
        dm_protocol::VALUE_REQUEST_CHROME_DESKTOP_REPORT
    );

    fixture.complete(0, OK, 200, b"");
    assert!(surviving_done.get());
    assert!(!canceled_done.get());
    assert!(!reentrant_done.get());

    // Completing `surviving_pending` releases the slot for `reentrant_low`.
    fixture.fast_forward_by(TimeDelta::ZERO);
    assert_eq!(fixture.pending(), 1);
    assert_eq!(
        fixture.param(0, PARAM_REQUEST),
        dm_protocol::VALUE_REQUEST_FM_REGISTRATION_TOKEN_UPLOAD
    );
    fixture.complete(0, OK, 200, b"");
    assert!(reentrant_done.get());
    drop(active_job);
}

#[test]
fn independent_scopes_run_concurrently() {
    let fixture = QueueFixture::new();
    let _browser_job = fixture.start(JobType::ChromeDesktopReport, "browser-client-id", None);
    let _profile_a_job = fixture.start(
        JobType::ChromeProfileReport,
        "profile-a-client",
        Some("profile-a"),
    );
    let _profile_b_job = fixture.start(
        JobType::ChromeProfileReport,
        "profile-b-client",
        Some("profile-b"),
    );
    // Jobs with an empty `client_id` fall back to keying on `profile_id`,
    // running concurrently with `client_id`-scoped jobs while serializing
    // within that `profile_id`.
    let _profile_only_job1 = fixture.start(JobType::PolicyFetch, "", Some("profile-only"));
    let _profile_only_job2 = fixture.start(JobType::ChromeProfileReport, "", Some("profile-only"));

    assert_eq!(fixture.pending(), 4);
}

#[test]
fn priority_ordering_and_fifo_within_tier() {
    let fixture = QueueFixture::new();

    // The holder takes the slot, then jobs of all three tiers queue behind it.
    let _holder = fixture.start(JobType::PolicyFetch, CLIENT_ID, None);
    assert_eq!(fixture.pending(), 1);

    let queued_types = [
        // Low.
        JobType::UploadFmRegistrationToken,
        JobType::UploadPolicyValidationReport,
        JobType::DeterminePromotionEligibility,
        // Medium.
        JobType::ChromeDesktopReport,
        JobType::RemoteCommands,
        JobType::BrowserUploadPublicKey,
        JobType::CertProvisioningRequest,
        JobType::UploadCertificate,
        JobType::GenerateChromeProfileChallenge,
        JobType::RequestSamlUrl,
        JobType::AttributeUpdatePermission,
        JobType::AttributeUpdate,
        JobType::ApiAuthCodeFetch,
        // High.
        JobType::PolicyFetch,
        JobType::RenewDmToken,
        JobType::TokenBasedDeviceRegistration,
        JobType::PolicyAgentRegistration,
        JobType::UserManagementStatusAndPolicies,
    ];
    let jobs: Vec<Job> = queued_types
        .iter()
        .map(|&job_type| fixture.start(job_type, CLIENT_ID, None))
        .collect();

    // Still only the holder is in flight.
    assert_eq!(fixture.pending(), 1);

    let expected_order = [
        // High (FIFO).
        dm_protocol::VALUE_REQUEST_POLICY,
        dm_protocol::VALUE_REQUEST_RENEW_DM_TOKEN,
        dm_protocol::VALUE_REQUEST_TOKEN_BASED_REGISTER,
        dm_protocol::VALUE_REQUEST_REGISTER_POLICY_AGENT,
        dm_protocol::VALUE_REQUEST_USER_MANAGEMENT_STATUS_AND_POLICIES,
        // Medium (FIFO).
        dm_protocol::VALUE_REQUEST_CHROME_DESKTOP_REPORT,
        dm_protocol::VALUE_REQUEST_REMOTE_COMMANDS,
        dm_protocol::VALUE_BROWSER_UPLOAD_PUBLIC_KEY,
        dm_protocol::VALUE_REQUEST_CERT_PROVISIONING_REQUEST,
        dm_protocol::VALUE_REQUEST_UPLOAD_CERTIFICATE,
        dm_protocol::VALUE_REQUEST_GENERATE_CHROME_PROFILE_CHALLENGE,
        dm_protocol::VALUE_REQUEST_PUBLIC_SAML_USER,
        dm_protocol::VALUE_REQUEST_DEVICE_ATTRIBUTE_UPDATE_PERMISSION,
        dm_protocol::VALUE_REQUEST_DEVICE_ATTRIBUTE_UPDATE,
        dm_protocol::VALUE_REQUEST_API_AUTHORIZATION,
        // Low (FIFO).
        dm_protocol::VALUE_REQUEST_FM_REGISTRATION_TOKEN_UPLOAD,
        dm_protocol::VALUE_REQUEST_UPLOAD_POLICY_VALIDATION_REPORT,
        dm_protocol::VALUE_REQUEST_DETERMINE_PROMOTION_ELIGIBILITY,
    ];
    for expected in expected_order {
        fixture.complete(0, OK, 200, b"");
        fixture.fast_forward_by(TimeDelta::ZERO);
        assert_eq!(fixture.pending(), 1);
        assert_eq!(fixture.param(0, PARAM_REQUEST), expected);
    }
    fixture.complete(0, OK, 200, b"");
    fixture.fast_forward_by(TimeDelta::ZERO);
    assert_eq!(fixture.pending(), 0);
    drop(jobs);
}

#[test]
fn startup_buffered_jobs_ordered_by_priority() {
    let fixture = QueueFixture::with_features(queue_features(), false);
    let _fm_token = fixture.start(JobType::UploadFmRegistrationToken, CLIENT_ID, None);
    let _report = fixture.start(JobType::ChromeDesktopReport, CLIENT_ID, None);
    let _commands = fixture.start(JobType::RemoteCommands, CLIENT_ID, None);
    let _policy_fetch = fixture.start(JobType::PolicyFetch, CLIENT_ID, None);
    assert_eq!(fixture.pending(), 0);

    fixture.service.schedule_initialization(0);
    fixture.fast_forward_by(TimeDelta::ZERO);

    // The policy fetch (high) takes the slot ahead of the report and the
    // commands (medium, FIFO), and the FM token upload (low), although the FM
    // token was buffered first.
    let expected_order = [
        dm_protocol::VALUE_REQUEST_POLICY,
        dm_protocol::VALUE_REQUEST_CHROME_DESKTOP_REPORT,
        dm_protocol::VALUE_REQUEST_REMOTE_COMMANDS,
        dm_protocol::VALUE_REQUEST_FM_REGISTRATION_TOKEN_UPLOAD,
    ];
    for expected in expected_order {
        assert_eq!(fixture.pending(), 1);
        assert_eq!(fixture.param(0, PARAM_REQUEST), expected);
        fixture.complete(0, OK, 200, b"");
        fixture.fast_forward_by(TimeDelta::ZERO);
    }
    assert_eq!(fixture.pending(), 0);
}

#[test]
fn all_scoped_dm_server_requests_queue_by_priority_and_unscoped_bypass() {
    let fixture = QueueFixture::new();

    // Hold the profile scope slot with a policy fetch.
    let _holder = fixture.start(JobType::PolicyFetch, CLIENT_ID, Some(PROFILE_ID));
    assert_eq!(fixture.pending(), 1);

    // Promotion eligibility, the profile report, the certificate upload, the
    // attestation challenge and the extension-install policy fetch all queue in
    // the same scope as the holder, rather than bypassing the queue.
    let _promotion_eligibility_job = fixture.start(
        JobType::DeterminePromotionEligibility,
        CLIENT_ID,
        Some(PROFILE_ID),
    );
    let _signals_job = fixture.start(JobType::ChromeProfileReport, CLIENT_ID, Some(PROFILE_ID));
    let _certificate_job =
        fixture.start(JobType::BrowserUploadPublicKey, CLIENT_ID, Some(PROFILE_ID));
    let _challenge_job = fixture.start(
        JobType::GenerateChromeProfileChallenge,
        CLIENT_ID,
        Some(PROFILE_ID),
    );
    // Extension-install policy fetches omit `profile_id`, and must still queue
    // in the same scope as the requests that pass it.
    let _extension_policy_job = fixture.start(JobType::PolicyFetch, CLIENT_ID, None);
    assert_eq!(fixture.pending(), 1);

    // Unscoped DM server jobs (empty `client_id`, no `profile_id`) bypass the
    // queue even for normally queued job types.
    let _unscoped_job = fixture.start(JobType::PolicyFetch, "", None);
    assert_eq!(fixture.pending(), 2);
    assert_eq!(
        fixture.param(1, PARAM_REQUEST),
        dm_protocol::VALUE_REQUEST_POLICY
    );
    fixture.complete(1, OK, 200, b"");
    assert_eq!(fixture.pending(), 1);

    // Ephemeral-ID pre-enrollment and account-check types bypass the queue even
    // when a non-empty `client_id` is passed.
    let _account_check_job = fixture.start(JobType::CheckUserAccount, CLIENT_ID, None);
    let _android_check_job = fixture.start(JobType::AndroidManagementCheck, CLIENT_ID, None);
    let _psm_job = fixture.start(JobType::PsmHasDeviceStateRequest, CLIENT_ID, None);
    let _state_retrieval_job = fixture.start(JobType::DeviceStateRetrieval, CLIENT_ID, None);
    let _auto_enrollment_job = fixture.start(JobType::AutoEnrollment, CLIENT_ID, None);
    let _initial_enrollment_job =
        fixture.start(JobType::InitialEnrollmentStateRetrieval, CLIENT_ID, None);
    assert_eq!(fixture.pending(), 7);
    for index in (1..=6).rev() {
        fixture.complete(index, OK, 200, b"");
    }
    assert_eq!(fixture.pending(), 1);

    // Remaining scoped jobs dispatch in priority order: the extension-install
    // policy fetch (high), then the profile report, the certificate upload and
    // the challenge (medium, FIFO), then promotion eligibility (low).
    let expected_order = [
        dm_protocol::VALUE_REQUEST_POLICY,
        dm_protocol::VALUE_REQUEST_CHROME_PROFILE_REPORT,
        dm_protocol::VALUE_BROWSER_UPLOAD_PUBLIC_KEY,
        dm_protocol::VALUE_REQUEST_GENERATE_CHROME_PROFILE_CHALLENGE,
        dm_protocol::VALUE_REQUEST_DETERMINE_PROMOTION_ELIGIBILITY,
    ];
    for expected in expected_order {
        fixture.complete(0, OK, 200, b"");
        fixture.fast_forward_by(TimeDelta::ZERO);
        assert_eq!(fixture.pending(), 1);
        assert_eq!(fixture.param(0, PARAM_REQUEST), expected);
    }
    fixture.complete(0, OK, 200, b"");
    fixture.fast_forward_by(TimeDelta::ZERO);
    assert_eq!(fixture.pending(), 0);
}

#[test]
fn watchdog_evicts_lease_without_canceling_slow_job() {
    let fixture = QueueFixture::new();
    let slow_done = new_flag();
    let next_done = new_flag();
    let _slow_report = fixture.service.create_job(fixture.make_config(
        JobType::ChromeDesktopReport,
        CLIENT_ID,
        None,
        flag_callback(&slow_done),
    ));
    let _queued_policy = fixture.service.create_job(fixture.make_config(
        JobType::PolicyFetch,
        CLIENT_ID,
        None,
        flag_callback(&next_done),
    ));
    let _third_commands = fixture.start(JobType::RemoteCommands, CLIENT_ID, None);
    assert_eq!(fixture.pending(), 1);

    // Before the 15s default watchdog expires, queued jobs still wait.
    fixture.fast_forward_by(TimeDelta::from_secs(14));
    assert_eq!(fixture.pending(), 1);

    // At 15s, the watchdog releases the slot for the policy fetch, without
    // canceling the slow report.
    fixture.fast_forward_by(TimeDelta::from_secs(1));
    assert_eq!(fixture.pending(), 2);
    assert_eq!(
        fixture.param(0, PARAM_REQUEST),
        dm_protocol::VALUE_REQUEST_CHROME_DESKTOP_REPORT
    );
    assert_eq!(
        fixture.param(1, PARAM_REQUEST),
        dm_protocol::VALUE_REQUEST_POLICY
    );
    expect_unique_bool(&fixture, &evicted_name("ChromeDesktopReport"), true);
    assert_eq!(
        fixture.samples(&wait_time_name("PolicyFetch")),
        vec![15_000]
    );

    // Completing the slow report still succeeds, and does not release the
    // policy fetch's lease, so the commands stay queued.
    fixture.complete(0, OK, 200, b"");
    fixture.fast_forward_by(TimeDelta::ZERO);
    assert!(slow_done.get());
    assert_eq!(fixture.pending(), 1);
    assert_eq!(
        fixture.param(0, PARAM_REQUEST),
        dm_protocol::VALUE_REQUEST_POLICY
    );

    // Completing the policy fetch releases its lease and starts the commands.
    fixture.complete(0, OK, 200, b"");
    fixture.fast_forward_by(TimeDelta::ZERO);
    assert!(next_done.get());
    assert_eq!(fixture.pending(), 1);
    assert_eq!(
        fixture.param(0, PARAM_REQUEST),
        dm_protocol::VALUE_REQUEST_REMOTE_COMMANDS
    );
}

#[test]
fn watchdog_evicted_immediate_retry_requeues_behind_active_lease() {
    let fixture = QueueFixture::new();
    let policy_done = new_flag();
    let report_done = new_flag();
    let _policy_fetch = fixture.service.create_job(fixture.make_config(
        JobType::PolicyFetch,
        CLIENT_ID,
        None,
        flag_callback(&policy_done),
    ));
    let _report = fixture.service.create_job(fixture.make_config(
        JobType::ChromeDesktopReport,
        CLIENT_ID,
        None,
        flag_callback(&report_done),
    ));
    assert_eq!(fixture.pending(), 1);

    // After the 15s watchdog evicts the policy fetch, the report acquires the
    // slot.
    fixture.fast_forward_by(TimeDelta::from_secs(15));
    assert_eq!(fixture.pending(), 2);
    assert_eq!(
        fixture.param(0, PARAM_REQUEST),
        dm_protocol::VALUE_REQUEST_POLICY
    );
    assert_eq!(
        fixture.param(1, PARAM_REQUEST),
        dm_protocol::VALUE_REQUEST_CHROME_DESKTOP_REPORT
    );

    // A connection error on the evicted policy fetch retries immediately, but
    // its lease was cleared by the eviction, so it re-queues behind the report.
    fixture.complete(0, ERR_NETWORK_CHANGED, 0, b"");
    fixture.fast_forward_by(TimeDelta::ZERO);
    assert_eq!(fixture.pending(), 1);
    assert_eq!(
        fixture.param(0, PARAM_REQUEST),
        dm_protocol::VALUE_REQUEST_CHROME_DESKTOP_REPORT
    );
    assert!(!policy_done.get());

    // Completing the report after 2s releases the slot, so the retried policy
    // fetch acquires a fresh lease and finishes.
    fixture.fast_forward_by(TimeDelta::from_secs(2));
    fixture.complete(0, OK, 200, b"");
    assert!(report_done.get());
    fixture.fast_forward_by(TimeDelta::ZERO);
    assert_eq!(fixture.pending(), 1);
    assert_eq!(
        fixture.param(0, PARAM_REQUEST),
        dm_protocol::VALUE_REQUEST_POLICY
    );

    fixture.complete(0, OK, 200, b"");
    assert!(policy_done.get());
    let evicted = evicted_name("PolicyFetch");
    assert_eq!(fixture.histograms.count(&evicted, 1), 1);
    assert_eq!(fixture.histograms.count(&evicted, 0), 1);
    assert_eq!(
        fixture.histograms.count(&wait_time_name("PolicyFetch"), 0),
        1
    );
    assert_eq!(
        fixture
            .histograms
            .count(&wait_time_name("PolicyFetch"), 2000),
        1
    );
}

#[test]
fn custom_watchdog_param_respected() {
    let mut features = queue_features();
    features.set_param(&QUEUE_CONTENDING_DM_SERVER_REQUESTS, "slot_timeout", "5s");
    let fixture = QueueFixture::with_features(features, true);

    let _slow_report = fixture.start(JobType::ChromeDesktopReport, CLIENT_ID, None);
    let _queued_policy = fixture.start(JobType::PolicyFetch, CLIENT_ID, None);

    fixture.fast_forward_by(TimeDelta::from_secs(4));
    assert_eq!(fixture.pending(), 1);

    fixture.fast_forward_by(TimeDelta::from_secs(1));
    assert_eq!(fixture.pending(), 2);
}

#[test]
fn delayed_retry_releases_slot_and_requeues_after_backoff() {
    let fixture = QueueFixture::new();
    fixture.service.set_retry_delay_for_testing(10_000);

    let _report = fixture.start(JobType::ChromeDesktopReport, CLIENT_ID, None);
    let _policy_fetch = fixture.start(JobType::PolicyFetch, CLIENT_ID, None);
    assert_eq!(fixture.pending(), 1);

    // A connection error triggers a retry with a 10s backoff, and releases the
    // slot at once, so the policy fetch can run.
    fixture.complete(0, ERR_NETWORK_CHANGED, 0, b"");
    fixture.fast_forward_by(TimeDelta::ZERO);
    assert_eq!(fixture.pending(), 1);
    assert_eq!(
        fixture.param(0, PARAM_REQUEST),
        dm_protocol::VALUE_REQUEST_POLICY
    );
    expect_unique_bool(&fixture, &evicted_name("ChromeDesktopReport"), false);

    // When the 10s backoff ends while the policy fetch is active, the report
    // re-enters the queue rather than overlapping the policy fetch.
    fixture.fast_forward_by(TimeDelta::from_secs(10));
    assert_eq!(fixture.pending(), 1);
    assert_eq!(
        fixture.param(0, PARAM_REQUEST),
        dm_protocol::VALUE_REQUEST_POLICY
    );

    // Completing the policy fetch lets the retrying report acquire the slot.
    fixture.complete(0, OK, 200, b"");
    fixture.fast_forward_by(TimeDelta::ZERO);
    assert_eq!(fixture.pending(), 1);
    assert_eq!(
        fixture.param(0, PARAM_REQUEST),
        dm_protocol::VALUE_REQUEST_CHROME_DESKTOP_REPORT
    );
}

#[test]
fn cancel_active_and_pending_jobs() {
    let fixture = QueueFixture::new();
    let active_done = new_flag();
    let canceled_done = new_flag();
    let surviving_done = new_flag();
    let active_job = fixture.service.create_job(fixture.make_config(
        JobType::PolicyFetch,
        CLIENT_ID,
        None,
        flag_callback(&active_done),
    ));
    let canceled_pending = fixture.service.create_job(fixture.make_config(
        JobType::RemoteCommands,
        CLIENT_ID,
        None,
        flag_callback(&canceled_done),
    ));
    let _surviving_pending = fixture.service.create_job(fixture.make_config(
        JobType::ChromeDesktopReport,
        CLIENT_ID,
        None,
        flag_callback(&surviving_done),
    ));
    assert_eq!(fixture.pending(), 1);

    // Cancel the medium-priority pending job before the active job releases.
    drop(canceled_pending);

    // Cancel the active job. The surviving report acquires the slot, and the
    // canceled job is skipped. The canceled loader keeps its entry at index 0,
    // so the report is at index 1.
    drop(active_job);
    fixture.fast_forward_by(TimeDelta::ZERO);
    assert_eq!(fixture.pending(), 2);
    assert_eq!(
        fixture.param(1, PARAM_REQUEST),
        dm_protocol::VALUE_REQUEST_CHROME_DESKTOP_REPORT
    );
    fixture.complete(1, OK, 200, b"");
    assert!(!active_done.get());
    assert!(!canceled_done.get());
    assert!(surviving_done.get());

    assert_eq!(fixture.samples(&wait_time_name("PolicyFetch")), vec![0]);
    expect_unique_bool(&fixture, &evicted_name("PolicyFetch"), false);
    assert!(fixture
        .samples(&wait_time_name("RemoteCommands"))
        .is_empty());
    assert!(fixture.samples(&evicted_name("RemoteCommands")).is_empty());
    assert_eq!(
        fixture.samples(&wait_time_name("ChromeDesktopReport")),
        vec![0]
    );
    expect_unique_bool(&fixture, &evicted_name("ChromeDesktopReport"), false);

    // Destroying the service while an active job and a queued waiter exist is
    // safe, when those jobs are destroyed afterwards.
    let shutdown_active = fixture.start(JobType::PolicyFetch, CLIENT_ID, None);
    let shutdown_queued = fixture.start(JobType::ChromeDesktopReport, CLIENT_ID, None);
    let mut fixture = fixture;
    fixture.reset_service(false);
    drop(shutdown_queued);
    drop(shutdown_active);
}

#[test]
fn immediate_retry_keeps_lease_and_prevents_overlap() {
    let fixture = QueueFixture::new();
    let _policy_fetch = fixture.start(JobType::PolicyFetch, CLIENT_ID, None);
    let _report = fixture.start(JobType::ChromeDesktopReport, CLIENT_ID, None);
    assert_eq!(fixture.pending(), 1);
    assert_eq!(
        fixture.param(0, PARAM_REQUEST),
        dm_protocol::VALUE_REQUEST_POLICY
    );

    // A connection error on the policy fetch retries at once, and keeps the
    // scope lease, so the report does not overlap.
    fixture.complete(0, ERR_NETWORK_CHANGED, 0, b"");
    fixture.fast_forward_by(TimeDelta::ZERO);
    assert_eq!(fixture.pending(), 1);
    assert_eq!(
        fixture.param(0, PARAM_REQUEST),
        dm_protocol::VALUE_REQUEST_POLICY
    );
    assert!(fixture.samples(&evicted_name("PolicyFetch")).is_empty());

    // Completing the retried fetch releases the lease and starts the report.
    fixture.complete(0, OK, 200, b"");
    fixture.fast_forward_by(TimeDelta::ZERO);
    assert_eq!(fixture.pending(), 1);
    assert_eq!(
        fixture.param(0, PARAM_REQUEST),
        dm_protocol::VALUE_REQUEST_CHROME_DESKTOP_REPORT
    );
    expect_unique_bool(&fixture, &evicted_name("PolicyFetch"), false);
}

#[test]
fn non_positive_watchdog_param_falls_back() {
    let mut features = queue_features();
    features.set_param(&QUEUE_CONTENDING_DM_SERVER_REQUESTS, "slot_timeout", "0s");
    let fixture = QueueFixture::with_features(features.clone(), true);
    assert_eq!(
        DM_SERVER_REQUEST_QUEUE_SLOT_TIMEOUT
            .get(&features)
            .in_micros(),
        0
    );

    let _slow_report = fixture.start(JobType::ChromeDesktopReport, CLIENT_ID, None);
    let _queued_policy = fixture.start(JobType::PolicyFetch, CLIENT_ID, None);

    // The default of 15s applies.
    fixture.fast_forward_by(TimeDelta::from_secs(14));
    assert_eq!(fixture.pending(), 1);

    fixture.fast_forward_by(TimeDelta::from_secs(1));
    assert_eq!(fixture.pending(), 2);
}

#[test]
fn infinite_watchdog_param_falls_back() {
    let mut features = queue_features();
    features.set_param(&QUEUE_CONTENDING_DM_SERVER_REQUESTS, "slot_timeout", "inf");
    let fixture = QueueFixture::with_features(features.clone(), true);
    assert!(DM_SERVER_REQUEST_QUEUE_SLOT_TIMEOUT
        .get(&features)
        .is_infinite());

    let _slow_report = fixture.start(JobType::ChromeDesktopReport, CLIENT_ID, None);
    let _queued_policy = fixture.start(JobType::PolicyFetch, CLIENT_ID, None);

    // The default of 15s applies, not an infinite wait.
    fixture.fast_forward_by(TimeDelta::from_secs(14));
    assert_eq!(fixture.pending(), 1);

    fixture.fast_forward_by(TimeDelta::from_secs(1));
    assert_eq!(fixture.pending(), 2);
}

#[test]
fn shutdown_clears_scope_queues_and_stops_watchdog() {
    // Shutdown before initialization clears the buffered jobs, so a later
    // initialization does not grant leases to them.
    let mut fixture = QueueFixture::with_features(queue_features(), false);
    let pre_init_job = fixture.start(JobType::PolicyFetch, CLIENT_ID, None);
    fixture.service.shutdown();
    fixture.service.schedule_initialization(0);
    fixture.fast_forward_by(TimeDelta::ZERO);
    assert_eq!(fixture.pending(), 0);
    drop(pre_init_job);

    fixture.reset_service(true);
    let active_job = fixture.start(JobType::PolicyFetch, CLIENT_ID, None);
    let queued_job = fixture.start(JobType::ChromeDesktopReport, CLIENT_ID, None);
    assert_eq!(fixture.pending(), 1);

    // The scope queues are cleared, so the watchdog does not evict the active
    // job.
    fixture.service.shutdown();
    fixture.fast_forward_by(TimeDelta::from_secs(20));
    assert_eq!(fixture.pending(), 1);
    assert!(fixture.samples(&evicted_name("PolicyFetch")).is_empty());

    // A job in the same scope after shutdown is not blocked by the stale entry
    // of `active_job`.
    let post_shutdown_job = fixture.start(JobType::PolicyFetch, CLIENT_ID, None);
    assert_eq!(fixture.pending(), 2);
    drop(post_shutdown_job);
    drop(queued_job);
    drop(active_job);
}

/// `RealtimeEventsBypassQueue`: real-time event uploads start at once, while
/// both scope slots are held, and record no queue histograms. The C++ test
/// checks the real-time URL and parses the uploaded event IDs of the response
/// in `RealtimeReportingJobConfiguration`, which is not ported here; the
/// queue behaviour is the same for any job of the type.
#[test]
fn realtime_events_bypass_queue() {
    let fixture = QueueFixture::new();
    // Hold both scope slots with contending requests.
    let _browser_holder = fixture.start(JobType::PolicyFetch, "browser-client-id", None);
    let _profile_holder =
        fixture.start(JobType::PolicyFetch, "profile-client-id", Some(PROFILE_ID));
    assert_eq!(fixture.pending(), 2);

    // Real-time event uploads bypass the queue and start immediately.
    let _browser_realtime = fixture.start(JobType::UploadRealTimeReport, "browser-client-id", None);
    let _profile_realtime = fixture.start(
        JobType::UploadRealTimeReport,
        "profile-client-id",
        Some(PROFILE_ID),
    );
    assert_eq!(fixture.pending(), 4);

    fixture.complete(3, OK, 200, br#"{"uploadedEventIds":["evt-p"]}"#);
    fixture.complete(2, OK, 200, br#"{"uploadedEventIds":["evt-b"]}"#);

    // No queue histogram is recorded for the real-time type.
    let job_type = get_job_type_as_string(JobType::UploadRealTimeReport);
    assert!(fixture.samples(&wait_time_name(job_type)).is_empty());
    assert!(fixture.samples(&evicted_name(job_type)).is_empty());
}
