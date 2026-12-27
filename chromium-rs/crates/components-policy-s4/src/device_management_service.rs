// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports the parts of `components/policy/core/common/cloud/device_management_service.h`
//! and `.cc` that do not need the network stack or the task runner.
//!
//! What is here:
//! - the HTTP status codes of the DM server, as associated constants of
//!   [`DeviceManagementService`], and [`response_code_to_string`];
//! - the job types ([`JobType`]), the queue priorities and their names;
//! - the classification of network errors and of proxy failures;
//! - [`JobConfiguration`], the interface of a request, and
//!   [`JobConfigurationBase`], the class that holds its parameters, its
//!   authentication and its request headers ([`JobConfigurationBase::get_resource_request`]);
//! - the retry decision of a job ([`JobRetryState::should_retry`]) and the
//!   retry delay ([`get_retry_delay`]).
//!
//! The service that starts the jobs, the scope queues, the timers and the
//! URL loader are not in this module. See the crate documentation.

use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::time::TimeDelta;
use chromium_base::token::Random;
use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;
use components_policy_s1::cloud_policy_constants::dm_protocol;
use components_policy_s1::dm_auth::{DMAuth, DMAuthTokenType};
use net_base_s1::registry_controlled_domain::RuleList;
use net_base_s1::url_util::append_query_parameter;
use net_base_s2::load_flags::{LOAD_BYPASS_PROXY, LOAD_DISABLE_CACHE};
use net_base_s2::net_error_list::{
    ERR_ADDRESS_UNREACHABLE, ERR_CONNECTION_TIMED_OUT, ERR_INTERNET_DISCONNECTED,
    ERR_MANDATORY_PROXY_CONFIGURATION_FAILED, ERR_NAME_NOT_RESOLVED, ERR_NAME_RESOLUTION_FAILED,
    ERR_NETWORK_CHANGED, ERR_PROXY_AUTH_UNSUPPORTED, ERR_PROXY_CERTIFICATE_INVALID,
    ERR_PROXY_CONNECTION_FAILED, ERR_SOCKS_CONNECTION_FAILED,
    ERR_SOCKS_CONNECTION_HOST_UNREACHABLE, ERR_TUNNEL_CONNECTION_FAILED,
};
use net_cookies_s2::site_for_cookies::SiteForCookies;
use net_http_s1::http_request_headers::HttpRequestHeaders;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};
use services_network_s6::resource_request::{ResourceRequest, TrustedParams};
use url_parse_s1::Url;
use url_s2::gurl::GURL;

/// The content type of the payload of a request (`kPostContentType`).
const POST_CONTENT_TYPE: &str = "application/protobuf";

/// The response MIME type that a DM server response has
/// (`JobConfigurationBase::IsExpectedResponseMimeType`).
const EXPECTED_RESPONSE_MIME_TYPE: &[u8] = b"application/x-protobuffer";

mod service;

pub use service::{
    get_queue_slot_timeout, DeviceManagementService, Job, JobForTesting, LoaderRequest,
    LoaderResponseInfo, LoaderResult, SharedUrlLoaderFactory,
};

/// `DeviceManagementService`: the constants of the HTTP status codes of the DM
/// server, and the retry limit. The struct itself is in the `service` module.
///
/// The C++ `static constexpr` members are the associated constants below.
impl DeviceManagementService {
    /// `kSuccess`.
    pub const SUCCESS: i32 = 200;
    /// `kInvalidArgument`.
    pub const INVALID_ARGUMENT: i32 = 400;
    /// `kInvalidAuthCookieOrDMToken`.
    pub const INVALID_AUTH_COOKIE_OR_DM_TOKEN: i32 = 401;
    /// `kMissingLicenses`.
    pub const MISSING_LICENSES: i32 = 402;
    /// `kDeviceManagementNotAllowed`.
    pub const DEVICE_MANAGEMENT_NOT_ALLOWED: i32 = 403;
    /// `kInvalidURL`: this error does not come from the GFE.
    pub const INVALID_URL: i32 = 404;
    /// `kInvalidSerialNumber`.
    pub const INVALID_SERIAL_NUMBER: i32 = 405;
    /// `kDomainMismatch`.
    pub const DOMAIN_MISMATCH: i32 = 406;
    /// `kDeviceIdConflict`.
    pub const DEVICE_ID_CONFLICT: i32 = 409;
    /// `kDeviceNotFound`.
    pub const DEVICE_NOT_FOUND: i32 = 410;
    /// `kPendingApproval`.
    pub const PENDING_APPROVAL: i32 = 412;
    /// `kRequestTooLarge`.
    pub const REQUEST_TOO_LARGE: i32 = 413;
    /// `kConsumerAccountWithPackagedLicense`.
    pub const CONSUMER_ACCOUNT_WITH_PACKAGED_LICENSE: i32 = 417;
    /// `kInvalidPackagedDeviceForKiosk`.
    pub const INVALID_PACKAGED_DEVICE_FOR_KIOSK: i32 = 418;
    /// `kOrgUnitEnrollmentLimitExceeded`.
    pub const ORG_UNIT_ENROLLMENT_LIMIT_EXCEEDED: i32 = 419;
    /// `kTooManyRequests`.
    pub const TOO_MANY_REQUESTS: i32 = 429;
    /// `kInternalServerError`.
    pub const INTERNAL_SERVER_ERROR: i32 = 500;
    /// `kServiceUnavailable`.
    pub const SERVICE_UNAVAILABLE: i32 = 503;
    /// `kPolicyNotFound`.
    pub const POLICY_NOT_FOUND: i32 = 902;
    /// `kDeprovisioned`.
    pub const DEPROVISIONED: i32 = 903;
    /// `kArcDisabled`.
    pub const ARC_DISABLED: i32 = 904;
    /// `kInvalidDomainlessCustomer`.
    pub const INVALID_DOMAINLESS_CUSTOMER: i32 = 905;
    /// `kTosHasNotBeenAccepted`.
    pub const TOS_HAS_NOT_BEEN_ACCEPTED: i32 = 906;
    /// `kIllegalAccountForPackagedEDULicense`.
    pub const ILLEGAL_ACCOUNT_FOR_PACKAGED_EDU_LICENSE: i32 = 907;

    /// `kMaxRetries`: the most retries per retry category (connection errors,
    /// and retries that the configuration asks for).
    pub const MAX_RETRIES: i32 = 3;
}

// The retry limit must fit below the `kRequestFailed` sentinel of the UMA
// enum, and the config retry buckets must match the limit.
const _: () = assert!(
    2 * DeviceManagementService::MAX_RETRIES < DMServerRequestSuccess::RequestFailed as i32
);
const _: () = assert!(DeviceManagementService::MAX_RETRIES == 3);

/// `DMServerRequestSuccess`: the number of retries of a DM request, for the
/// `Enterprise.DMServerRequestSuccess` histogram. The values are persisted to
/// logs, so they are not renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum DMServerRequestSuccess {
    /// No retries happened: the request succeeded on the first try.
    RequestNoRetry = 0,
    /// The request failed (too many retries, or a non-retryable error).
    RequestFailed = 10,
    /// The server responded with an error.
    RequestError = 11,
}

impl DMServerRequestSuccess {
    /// `kMaxValue`.
    pub const MAX_VALUE: DMServerRequestSuccess = DMServerRequestSuccess::RequestError;
}

/// `DMServerConfigRetryResult`: the final outcome of a job that did at least one
/// configuration-requested retry (for example, HTTP 429).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum DMServerConfigRetryResult {
    /// The job failed.
    Failed = 0,
    /// The job succeeded after one retry.
    SucceededAfter1Retry = 1,
    /// The job succeeded after two retries.
    SucceededAfter2Retries = 2,
    /// The job succeeded after three retries.
    SucceededAfter3Retries = 3,
}

/// `GetConfigRetrySuccessBucket`: the outcome for a success after
/// `config_retries` configuration-requested retries.
///
/// The C++ version calls `NOTREACHED()` for any other count. Here that case
/// returns `None`.
pub fn get_config_retry_success_bucket(config_retries: i32) -> Option<DMServerConfigRetryResult> {
    match config_retries {
        1 => Some(DMServerConfigRetryResult::SucceededAfter1Retry),
        2 => Some(DMServerConfigRetryResult::SucceededAfter2Retries),
        3 => Some(DMServerConfigRetryResult::SucceededAfter3Retries),
        _ => None,
    }
}

/// `DeviceManagementService::Job::RetryMethod`: what a job does after a
/// response or an error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetryMethod {
    /// No retry is needed for this request.
    NoRetry,
    /// Retry immediately, without a delay.
    RetryImmediately,
    /// Retry after a delay.
    RetryWithDelay,
}

/// `DeviceManagementService::JobConfiguration::JobType`.
///
/// The values are stated explicitly, to make the logs easy to read. The C++
/// values 16 and 17 are not used. `Invalid` is used only in tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum JobType {
    Invalid = -1,
    AutoEnrollment = 0,
    Registration = 1,
    ApiAuthCodeFetch = 2,
    PolicyFetch = 3,
    Unregistration = 4,
    UploadCertificate = 5,
    DeviceStateRetrieval = 6,
    UploadStatus = 7,
    RemoteCommands = 8,
    AttributeUpdatePermission = 9,
    AttributeUpdate = 10,
    GcmIdUpdate = 11,
    AndroidManagementCheck = 12,
    CertBasedRegistration = 13,
    ActiveDirectoryEnrollPlayUser = 14,
    ActiveDirectoryPlayActivity = 15,
    BrowserRegistration = 18,
    ChromeDesktopReport = 19,
    InitialEnrollmentStateRetrieval = 20,
    UploadPolicyValidationReport = 21,
    UploadRealTimeReport = 22,
    RequestSamlUrl = 23,
    ChromeOsUserReport = 24,
    CertProvisioningRequest = 25,
    PsmHasDeviceStateRequest = 26,
    UploadEncryptedReport = 27,
    CheckUserAccount = 28,
    UploadEuiccInfo = 29,
    BrowserUploadPublicKey = 30,
    ChromeProfileReport = 31,
    OidcRegistration = 32,
    TokenBasedDeviceRegistration = 33,
    UploadFmRegistrationToken = 34,
    PolicyAgentRegistration = 35,
    DeterminePromotionEligibility = 36,
    GenerateChromeProfileChallenge = 37,
    UserManagementStatusAndPolicies = 38,
    RenewDmToken = 39,
}

/// `JobConfiguration::GetJobTypeAsString`: the name of a job type. The names
/// are part of UMA metric names.
///
/// For the Active Directory types, the C++ calls `NOTREACHED()`. Here they
/// return `"Invalid"`.
pub fn get_job_type_as_string(job_type: JobType) -> &'static str {
    match job_type {
        JobType::AndroidManagementCheck => "AndroidManagementCheck",
        JobType::ApiAuthCodeFetch => "ApiAuthCodeFetch",
        JobType::AttributeUpdate => "AttributeUpdate",
        JobType::AttributeUpdatePermission => "AttributeUpdatePermission",
        JobType::AutoEnrollment => "AutoEnrollment",
        JobType::BrowserUploadPublicKey => "BrowserUploadPublicKey",
        JobType::CertBasedRegistration => "CertBasedRegistration",
        JobType::CertProvisioningRequest => "CertProvisioningRequest",
        JobType::CheckUserAccount => "CheckUserAccount",
        JobType::ChromeDesktopReport => "ChromeDesktopReport",
        JobType::ChromeOsUserReport => "ChromeOsUserReport",
        JobType::ChromeProfileReport => "ChromeProfileReport",
        JobType::DeviceStateRetrieval => "DeviceStateRetrieval",
        JobType::GcmIdUpdate => "GcmIdUpdate",
        JobType::InitialEnrollmentStateRetrieval => "InitialEnrollmentStateRetrieval",
        JobType::Invalid => "Invalid",
        JobType::OidcRegistration => "OidcRegistration",
        JobType::PolicyFetch => "PolicyFetch",
        JobType::PsmHasDeviceStateRequest => "PSMDeviceStateRequest",
        JobType::RequestSamlUrl => "PublicSamlUserRequest",
        JobType::Registration => "Registration",
        JobType::RemoteCommands => "RemoteCommands",
        JobType::RenewDmToken => "RenewDmToken",
        // The C++ name was "TokenEnrollment" when the type was called
        // TOKEN_ENROLLMENT. The string is kept, because it is part of a metric.
        JobType::BrowserRegistration => "TokenEnrollment",
        JobType::Unregistration => "Unregistration",
        JobType::UploadCertificate => "UploadCertificate",
        JobType::UploadEncryptedReport => "UploadEncryptedReport",
        JobType::UploadEuiccInfo => "UploadEuiccInfo",
        JobType::UploadPolicyValidationReport => "UploadPolicyValidationReport",
        JobType::UploadRealTimeReport => "UploadrealtimeReport",
        JobType::UploadStatus => "UploadStatus",
        JobType::UserManagementStatusAndPolicies => "UserManagementStatusAndPolicies",
        JobType::TokenBasedDeviceRegistration => "TokenBasedDeviceRegistration",
        JobType::UploadFmRegistrationToken => "UploadFmRegistrationToken",
        JobType::PolicyAgentRegistration => "PolicyAgentRegistration",
        JobType::ActiveDirectoryEnrollPlayUser | JobType::ActiveDirectoryPlayActivity => "Invalid",
        JobType::DeterminePromotionEligibility => "DeterminePromotionEligibility",
        JobType::GenerateChromeProfileChallenge => "GenerateChromeProfileChallenge",
    }
}

/// `JobConfiguration::QueuePriority`: lower values are dispatched first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum QueuePriority {
    /// Registration, token renewal and unregistration, and policy fetches.
    High = 0,
    /// Status reports, remote commands, the browser public key, certificate
    /// provisioning and uploads, attestation challenges, API auth code fetches,
    /// and interactive shared-scope ChromeOS calls.
    Medium = 1,
    /// Background invalidation token and ID updates, policy validation reports,
    /// promotion eligibility, and EUICC info uploads.
    Low = 2,
}

/// `JobConfiguration::QueueingInfo`: the scope that a job is serialized in, and
/// its priority in that scope.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueueingInfo {
    /// Identifies the contended browser or profile scope, for example
    /// `c:<client_id>` or `p:<profile_id>`.
    pub scope_key: String,
    /// The dispatch order among the waiting jobs of the scope.
    pub priority: QueuePriority,
}

/// The query parameters of a request. The C++ type is `std::map`, so the
/// parameters are in name order.
pub type ParameterMap = BTreeMap<String, String>;

/// `DeviceManagementService::ResponseCodeToString`: the name of a response code
/// for the logs. An unknown code is shown as a number.
pub fn response_code_to_string(response_code: i32) -> String {
    let name = match response_code {
        DeviceManagementService::SUCCESS => "Success",
        DeviceManagementService::INVALID_ARGUMENT => "InvalidArgument",
        DeviceManagementService::INVALID_AUTH_COOKIE_OR_DM_TOKEN => "InvalidAuthCookieOrDMToken",
        DeviceManagementService::MISSING_LICENSES => "MissingLicenses",
        DeviceManagementService::DEVICE_MANAGEMENT_NOT_ALLOWED => "DeviceManagementNotAllowed",
        DeviceManagementService::INVALID_URL => "InvalidURL",
        DeviceManagementService::INVALID_SERIAL_NUMBER => "InvalidSerialNumber",
        DeviceManagementService::DOMAIN_MISMATCH => "DomainMismatch",
        DeviceManagementService::DEVICE_ID_CONFLICT => "DeviceIdConflict",
        DeviceManagementService::DEVICE_NOT_FOUND => "DeviceNotFound",
        DeviceManagementService::PENDING_APPROVAL => "PendingApproval",
        DeviceManagementService::REQUEST_TOO_LARGE => "RequestTooLarge",
        DeviceManagementService::CONSUMER_ACCOUNT_WITH_PACKAGED_LICENSE => {
            "ConsumerAccountWithPackagedLicense"
        }
        DeviceManagementService::TOO_MANY_REQUESTS => "TooManyRequests",
        DeviceManagementService::INTERNAL_SERVER_ERROR => "InternalServerError",
        DeviceManagementService::SERVICE_UNAVAILABLE => "ServiceUnavailable",
        DeviceManagementService::POLICY_NOT_FOUND => "PolicyNotFound",
        DeviceManagementService::DEPROVISIONED => "Deprovisioned",
        DeviceManagementService::ARC_DISABLED => "ArcDisabled",
        DeviceManagementService::INVALID_DOMAINLESS_CUSTOMER => "InvalidDomainlessCustomer",
        DeviceManagementService::TOS_HAS_NOT_BEEN_ACCEPTED => "TosHasNotBeenAccepted",
        DeviceManagementService::ILLEGAL_ACCOUNT_FOR_PACKAGED_EDU_LICENSE => {
            "IllegalAccountForPackagedEDULicense"
        }
        DeviceManagementService::INVALID_PACKAGED_DEVICE_FOR_KIOSK => {
            "InvalidPackagedDeviceForKiosk"
        }
        DeviceManagementService::ORG_UNIT_ENROLLMENT_LIMIT_EXCEEDED => {
            "OrgUnitEnrollmentLimitExceeded"
        }
        _ => return response_code.to_string(),
    };
    name.to_owned()
}

/// `IsProxyError`: true for the network errors that a proxy causes.
pub fn is_proxy_error(net_error: i32) -> bool {
    matches!(
        net_error,
        ERR_PROXY_CONNECTION_FAILED
            | ERR_TUNNEL_CONNECTION_FAILED
            | ERR_PROXY_AUTH_UNSUPPORTED
            | ERR_MANDATORY_PROXY_CONFIGURATION_FAILED
            | ERR_PROXY_CERTIFICATE_INVALID
            | ERR_SOCKS_CONNECTION_FAILED
            | ERR_SOCKS_CONNECTION_HOST_UNREACHABLE
    )
}

/// `IsConnectionError`: true for the network errors that a connection that is
/// not ready causes. These are retried.
pub fn is_connection_error(net_error: i32) -> bool {
    matches!(
        net_error,
        ERR_NETWORK_CHANGED
            | ERR_NAME_NOT_RESOLVED
            | ERR_INTERNET_DISCONNECTED
            | ERR_ADDRESS_UNREACHABLE
            | ERR_CONNECTION_TIMED_OUT
            | ERR_NAME_RESOLUTION_FAILED
    )
}

/// `FailedWithProxy`: true if the request failed because of a proxy.
///
/// The C++ logs a warning in both cases. The logs are not ported.
pub fn failed_with_proxy(
    config: &dyn JobConfiguration,
    mime_type: &[u8],
    response_code: i32,
    net_error: i32,
    was_fetched_via_proxy: bool,
) -> bool {
    if is_proxy_error(net_error) {
        return true;
    }

    // The proxy server can be misconfigured but point to an existing server
    // that replies to requests. Try to recover if a successful request that
    // went through a proxy returns an unexpected MIME type.
    net_error == net_base_s2::net_error_list::OK
        && response_code == DeviceManagementService::SUCCESS
        && was_fetched_via_proxy
        && !config.is_expected_response_mime_type(mime_type)
}

/// `DeviceManagementService::Configuration`: the parameters used to contact the
/// server. The caller supplies them, so the service can be created before the
/// parameters are known.
pub trait Configuration {
    /// `GetDMServerUrl()`: the server that the requests go to.
    fn get_dm_server_url(&self) -> String;

    /// `GetAgentParameter()`: the value of the `agent` query parameter.
    fn get_agent_parameter(&self) -> String;

    /// `GetPlatformParameter()`: the value of the `platform` query parameter.
    fn get_platform_parameter(&self) -> String;

    /// `GetRealtimeReportingServerUrl()`: the server of the real-time reports.
    fn get_realtime_reporting_server_url(&self) -> String;

    /// `GetEncryptedReportingServerUrl()`: the server of the encrypted reports.
    fn get_encrypted_reporting_server_url(&self) -> String;
}

/// `DeviceManagementService::JobConfiguration`: the parameters of one request.
///
/// The C++ class has some methods with a default: the UMA flag, the retry
/// decision, the timeout and the queueing. Those are default methods here.
/// Every other method is abstract.
///
/// The C++ `OnURLLoadComplete(Job*, ...)` takes the job that finished. The job
/// is not in this trait, so the method does not take it.
pub trait JobConfiguration {
    /// `GetType()`.
    fn get_type(&self) -> JobType;

    /// `GetAuth()`.
    fn get_auth(&self) -> &DMAuth;

    /// `GetQueryParams()`.
    fn get_query_params(&self) -> &ParameterMap;

    /// `GetResourceRequest(bypass_proxy, last_error)`: the request to send.
    fn get_resource_request(&self, bypass_proxy: bool, last_error: i32) -> ResourceRequest;

    /// `GetUrlLoaderFactory()`: the factory that the requests go through.
    fn get_url_loader_factory(&self) -> Rc<dyn SharedUrlLoaderFactory>;

    /// `OnURLLoadComplete(job, net_error, response_code, response_body)`, called
    /// when a result is available for the request (possibly after retries). The
    /// `job` argument is not passed: the job that finished is the one that owns
    /// this configuration. The default does nothing.
    fn on_url_load_complete(
        &mut self,
        _net_error: i32,
        _response_code: i32,
        _response_body: &[u8],
    ) {
    }

    /// `GetPayload()`: the body of the request.
    fn get_payload(&self) -> Vec<u8>;

    /// `GetContentType()`: the content type of the body.
    fn get_content_type(&self) -> String;

    /// `IsExpectedResponseMimeType(mime_type)`: true if `mime_type` is an
    /// expected response MIME type when the request went through a proxy.
    fn is_expected_response_mime_type(&self, mime_type: &[u8]) -> bool;

    /// `AreCookiesUsed()`: whether the request sends the user's cookies.
    fn are_cookies_used(&self) -> bool;

    /// `GetTrafficAnnotationTag()`: the network annotation of the requests.
    fn get_traffic_annotation_tag(&self) -> NetworkTrafficAnnotationTag;

    /// `ShouldRecordUma()`. If this is false, [`JobConfiguration::get_uma_name`]
    /// is not used.
    fn should_record_uma(&self) -> bool {
        true
    }

    /// `GetUmaName()`: the histogram that the stats of the request go to.
    fn get_uma_name(&self) -> String;

    /// `ShouldRetry(response_code, response_body)`: whether the response is
    /// retried. It is not called for a network error.
    fn should_retry(&mut self, _response_code: i32, _response_body: &[u8]) -> RetryMethod {
        RetryMethod::NoRetry
    }

    /// `OnBeforeRetry(response_code, response_body)`: prepares the job for a
    /// retry. The default does nothing.
    fn on_before_retry(&mut self, _response_code: i32, _response_body: &[u8]) {}

    /// `GetTimeoutDuration()`: the timeout of the request, if there is one.
    fn get_timeout_duration(&self) -> Option<TimeDelta> {
        None
    }

    /// `GetQueueingInfo()`: the scope queue of the request, or `None` if the
    /// request bypasses the queue.
    fn get_queueing_info(&self) -> Option<QueueingInfo> {
        None
    }
}

/// `JobConfigurationBase`: the parameters that all requests share.
///
/// The C++ class is a base class. Here a concrete request holds a
/// `JobConfigurationBase`, implements [`JobConfiguration`] by calling its
/// methods, and provides its URL to [`JobConfigurationBase::get_resource_request`].
#[derive(Debug)]
pub struct JobConfigurationBase {
    job_type: JobType,
    /// The authentication, sent in the `Authorization` header.
    auth_data: DMAuth,
    /// An OAuth token. It is a query parameter, or the authorization of an OIDC
    /// request.
    oauth_token: Option<String>,
    /// Whether the request sends cookies.
    use_cookies: bool,
    /// The query parameters of the request.
    query_params: ParameterMap,
    /// The timeout of the request (`timeout_`).
    pub timeout: Option<TimeDelta>,
}

impl JobConfigurationBase {
    /// `JobConfigurationBase::JobConfigurationBase`.
    ///
    /// The C++ factory of the URL loader is not a parameter here. See the crate
    /// documentation.
    ///
    /// # Panics
    ///
    /// Panics if `auth_data` holds an OAuth token. The C++ `CHECK` does the same:
    /// the OAuth token is passed as `oauth_token`.
    pub fn new(
        job_type: JobType,
        auth_data: DMAuth,
        oauth_token: Option<String>,
        use_cookies: bool,
    ) -> Self {
        assert!(!auth_data.has_oauth_token(), "Use |oauth_token| instead");
        let add_oauth_query =
            oauth_token.is_some() && auth_data.token_type() != DMAuthTokenType::Oidc;
        let mut base = Self {
            job_type,
            auth_data,
            oauth_token,
            use_cookies,
            query_params: ParameterMap::new(),
            timeout: None,
        };
        // The OAuth token goes in the query parameters, except for OIDC
        // requests, which send it in the authorization header.
        if add_oauth_query {
            if let Some(token) = base.oauth_token.clone() {
                base.add_parameter(dm_protocol::PARAM_O_AUTH_TOKEN, &token);
            }
        }
        base
    }

    /// `JobConfigurationBase::set_use_cookies`.
    pub fn set_use_cookies(&mut self, use_cookies: bool) {
        self.use_cookies = use_cookies;
    }

    /// `type()`: the job type, as stored.
    pub fn job_type(&self) -> JobType {
        self.job_type
    }

    /// `AddParameter(name, value)`: adds a query parameter. An existing
    /// parameter with the same name is replaced.
    pub fn add_parameter(&mut self, name: &str, value: &str) {
        self.query_params.insert(name.to_owned(), value.to_owned());
    }

    /// `GetType()`.
    pub fn get_type(&self) -> JobType {
        self.job_type
    }

    /// `GetQueryParams()`.
    pub fn get_query_params(&self) -> &ParameterMap {
        &self.query_params
    }

    /// `GetAuth()`.
    pub fn get_auth(&self) -> &DMAuth {
        &self.auth_data
    }

    /// `GetContentType()`: always `application/protobuf`.
    pub fn get_content_type(&self) -> String {
        POST_CONTENT_TYPE.to_owned()
    }

    /// `IsExpectedResponseMimeType(mime_type)`.
    pub fn is_expected_response_mime_type(&self, mime_type: &[u8]) -> bool {
        mime_type == EXPECTED_RESPONSE_MIME_TYPE
    }

    /// `AreCookiesUsed()`.
    pub fn are_cookies_used(&self) -> bool {
        self.use_cookies
    }

    /// `ShouldRecordUma()`: always true in the base class.
    pub fn should_record_uma(&self) -> bool {
        true
    }

    /// `GetTimeoutDuration()`.
    pub fn get_timeout_duration(&self) -> Option<TimeDelta> {
        self.timeout
    }

    /// `GetTrafficAnnotationTag()`: the annotation of the job type. The
    /// annotation text (the proto) is not kept, since only the unique ID is used.
    pub fn get_traffic_annotation_tag(&self) -> NetworkTrafficAnnotationTag {
        let id = match self.job_type {
            JobType::Registration
            | JobType::CertBasedRegistration
            | JobType::BrowserRegistration
            | JobType::OidcRegistration
            | JobType::TokenBasedDeviceRegistration
            | JobType::CheckUserAccount
            | JobType::Unregistration
            | JobType::UploadCertificate => "device_management_enrollment",
            JobType::UploadStatus | JobType::ChromeDesktopReport | JobType::ChromeProfileReport => {
                "device_management_reporting"
            }
            JobType::UploadRealTimeReport | JobType::UploadEncryptedReport => {
                "device_management_realtime_and_encrypted_reporting"
            }
            JobType::RemoteCommands => "device_management_remote_commands",
            JobType::PolicyFetch
            | JobType::UploadPolicyValidationReport
            | JobType::BrowserUploadPublicKey
            | JobType::ApiAuthCodeFetch
            | JobType::DeterminePromotionEligibility
            | JobType::GenerateChromeProfileChallenge
            | JobType::UserManagementStatusAndPolicies
            | JobType::GcmIdUpdate
            | JobType::UploadFmRegistrationToken
            | JobType::RequestSamlUrl
            | JobType::Invalid
            | JobType::AutoEnrollment
            | JobType::DeviceStateRetrieval
            | JobType::AttributeUpdatePermission
            | JobType::AttributeUpdate
            | JobType::AndroidManagementCheck
            | JobType::ActiveDirectoryEnrollPlayUser
            | JobType::ActiveDirectoryPlayActivity
            | JobType::InitialEnrollmentStateRetrieval
            | JobType::ChromeOsUserReport
            | JobType::CertProvisioningRequest
            | JobType::PsmHasDeviceStateRequest
            | JobType::UploadEuiccInfo
            | JobType::PolicyAgentRegistration
            | JobType::RenewDmToken => "device_management_service",
        };
        define_network_traffic_annotation(StringLiteralToHash::new(id), "")
    }

    /// `GetResourceRequest(bypass_proxy, last_error)` of the base class.
    ///
    /// `base_url` is the URL that the concrete request gives (`GetURL(last_error)`
    /// in C++). The query parameters are appended to it in name order.
    ///
    /// The C++ `net::SiteForCookies::FromUrl` uses the public suffix list. Here it
    /// uses an empty list, so the site of a host under a public suffix may differ.
    /// The iOS branch, which sends the OAuth token in a header, is not built.
    pub fn get_resource_request(&self, base_url: &GURL, bypass_proxy: bool) -> ResourceRequest {
        let deps = Url::default();
        let mut url = base_url.clone();
        for (name, value) in &self.query_params {
            url = append_query_parameter(&deps, &url, name, value);
        }

        // Secure DNS is disabled for device management requests, so that a
        // misconfigured secure DNS policy can be recovered from.
        let mut trusted_params = TrustedParams::new();
        trusted_params.disable_secure_dns = true;

        let mut rr = ResourceRequest {
            url,
            method: b"POST".to_vec(),
            load_flags: LOAD_DISABLE_CACHE | if bypass_proxy { LOAD_BYPASS_PROXY } else { 0 },
            trusted_params: Some(trusted_params),
            ..Default::default()
        };

        if self.use_cookies {
            rr.credentials_mode = CredentialsMode::kInclude;
            rr.site_for_cookies = SiteForCookies::from_url(&deps, &RuleList::default(), &rr.url);
        } else {
            rr.credentials_mode = CredentialsMode::kOmit;
        }

        self.set_auth_headers(&mut rr.headers);
        rr
    }

    /// Sets the `Authorization` header from the authentication data
    /// (the switch of the C++ `GetResourceRequest`).
    fn set_auth_headers(&self, headers: &mut HttpRequestHeaders) {
        let auth = dm_protocol::AUTH_HEADER.as_bytes();
        match self.auth_data.token_type() {
            DMAuthTokenType::NoAuth => {}
            DMAuthTokenType::Dm => {
                let value = format!(
                    "{}{}",
                    dm_protocol::DM_TOKEN_AUTH_HEADER_PREFIX,
                    self.auth_data.dm_token()
                );
                headers.set_header(auth, value.as_bytes());
            }
            DMAuthTokenType::Enrollment => {
                let value = format!(
                    "{}{}",
                    dm_protocol::ENROLLMENT_TOKEN_AUTH_HEADER_PREFIX,
                    self.auth_data.enrollment_token()
                );
                headers.set_header(auth, value.as_bytes());
            }
            // The OAuth token is sent as a query parameter.
            DMAuthTokenType::Oauth => {}
            DMAuthTokenType::Oidc => {
                let value = match self.oauth_token.as_deref() {
                    Some(token) if !token.is_empty() => format!(
                        "{}{}{},{}{}",
                        dm_protocol::OIDC_AUTH_HEADER_PREFIX,
                        dm_protocol::OIDC_AUTH_TOKEN_HEADER_PREFIX,
                        token,
                        dm_protocol::OIDC_ID_TOKEN_HEADER_PREFIX,
                        self.auth_data.oidc_id_token()
                    ),
                    _ => format!(
                        "{}{}{}",
                        dm_protocol::OIDC_AUTH_HEADER_PREFIX,
                        dm_protocol::OIDC_ENCRYPTED_USER_INFO_PREFIX,
                        self.auth_data.oidc_id_token()
                    ),
                };
                headers.set_header(auth, value.as_bytes());
            }
        }
    }
}

/// `JobImpl::RetryMethod` and the retry counters of one job: which retry a
/// failed attempt gets.
///
/// `bypass_proxy`, the retry counts and `last_error` are the fields of
/// `JobImpl`. The UMA records of the response code of a retry are not made here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JobRetryState {
    /// Whether the next attempt bypasses the proxy.
    pub bypass_proxy: bool,
    /// The number of retries after connection errors.
    pub connection_retries_count: i32,
    /// The number of retries that the configuration asked for.
    pub config_retries_count: i32,
    /// The network error of the last attempt (`last_error_`).
    pub last_error: i32,
}

impl JobRetryState {
    /// The total number of retries (`total_retries()`).
    pub fn total_retries(&self) -> i32 {
        self.connection_retries_count + self.config_retries_count
    }

    /// `JobImpl::ShouldRetry(...)`: the retry for a finished attempt.
    ///
    /// The order of the checks is the one of the C++ code: a broken proxy first,
    /// then a connection error (up to [`DeviceManagementService::MAX_RETRIES`]),
    /// then the retry that the configuration asks for (also up to the limit).
    pub fn should_retry(
        &mut self,
        config: &mut dyn JobConfiguration,
        response_body: &[u8],
        mime_type: &[u8],
        response_code: i32,
        net_error: i32,
        was_fetched_via_proxy: bool,
    ) -> RetryMethod {
        self.last_error = net_error;
        if !self.bypass_proxy
            && failed_with_proxy(
                &*config,
                mime_type,
                response_code,
                net_error,
                was_fetched_via_proxy,
            )
        {
            // Retry immediately without the proxy.
            self.bypass_proxy = true;
            return RetryMethod::RetryImmediately;
        }

        // Early policy fetches and enrollment checks are often interrupted during
        // startup, when the network is not ready. Retry up to MAX_RETRIES times.
        if is_connection_error(net_error)
            && self.connection_retries_count < DeviceManagementService::MAX_RETRIES
        {
            self.connection_retries_count += 1;
            if config.get_type() == JobType::PolicyFetch {
                // A policy fetch must not wait, since it blocks the login.
                return RetryMethod::RetryImmediately;
            }
            return RetryMethod::RetryWithDelay;
        }

        // The request did not fail with a retryable network error, or the limit
        // of network retries was reached. Ask the configuration.
        if self.config_retries_count < DeviceManagementService::MAX_RETRIES {
            let retry_method = config.should_retry(response_code, response_body);
            if retry_method != RetryMethod::NoRetry {
                self.config_retries_count += 1;
                return retry_method;
            }
        }

        RetryMethod::NoRetry
    }
}

/// Draws a number in `[0, range)`, without bias. `range` must not be 0; for 0
/// the result is 0.
fn rand_below(random: &dyn Random, range: u64) -> u64 {
    if range == 0 {
        return 0;
    }
    // Numbers past the last full range would make the first ones likelier.
    let limit = u64::MAX - u64::MAX % range;
    let mut number = random.next_u64();
    while number >= limit {
        number = random.next_u64();
    }
    number % range
}

/// `base::RandTimeDelta(start, limit)`: a duration in `[start, limit)`, in
/// microseconds.
///
/// The C++ `CHECK_LT(start, limit)` is an assertion here.
///
/// # Panics
///
/// Panics if `start` is not less than `limit`.
pub fn rand_time_delta(random: &dyn Random, start: TimeDelta, limit: TimeDelta) -> TimeDelta {
    assert!(start < limit, "start must be less than limit");
    let range = (limit.in_micros() - start.in_micros()) as u64;
    let delta_us = rand_below(random, range);
    TimeDelta::from_micros(start.in_micros() + delta_us as i64)
}

/// `JobImpl::GetRetryDelay(method)`.
///
/// For a retry with a delay, the delay is between half of the exponential
/// backoff and the whole of it. The base is `retry_delay_ms` (the C++ global
/// `g_retry_delay_ms`, which is 10 seconds unless a test changes it).
///
/// # Panics
///
/// Panics for [`RetryMethod::RetryWithDelay`] when `total_retries` is not
/// positive (`CHECK_GT`). The C++ `NOTREACHED()` for [`RetryMethod::NoRetry`] is
/// not a panic here: the delay is zero.
pub fn get_retry_delay(
    method: RetryMethod,
    total_retries: i32,
    retry_delay_ms: i64,
    random: &dyn Random,
) -> TimeDelta {
    match method {
        RetryMethod::RetryWithDelay => {
            assert!(total_retries > 0, "total_retries must be positive");
            let exponent = total_retries.min(DeviceManagementService::MAX_RETRIES) - 1;
            // The shift is at most 2 here, so it cannot exceed the bit width.
            let max_delay = TimeDelta::from_millis(retry_delay_ms.wrapping_shl(exponent as u32));
            if max_delay.in_micros() > 0 {
                // Half of the delay is the lower bound. This spreads concurrent
                // retries (for example after HTTP 429) out in time.
                let half = TimeDelta::from_micros(max_delay.in_micros() / 2);
                rand_time_delta(random, half, max_delay)
            } else {
                TimeDelta::from_micros(0)
            }
        }
        RetryMethod::RetryImmediately | RetryMethod::NoRetry => TimeDelta::from_micros(0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::token::TestRandom;
    use std::cell::Cell;

    const O_AUTH_TOKEN: &str = "oauth-token";
    const DM_TOKEN: &str = "device-management-token";
    const ENROLLMENT_TOKEN: &str = "enrollment_token";
    const ID_TOKEN: &str = "id-token";
    const SERVICE_URL: &str = "https://example.com/management_service";

    /// A loader for the tests that never send a request.
    struct NoRequests;

    impl SharedUrlLoaderFactory for NoRequests {
        fn download_to_string(
            &self,
            _request: service::LoaderRequest,
            _on_complete: Box<dyn FnOnce(service::LoaderResult)>,
        ) -> service::LoaderHandle {
            panic!("this test does not send requests");
        }
    }

    /// A configuration with a fixed URL, for the tests.
    struct TestConfig {
        base: JobConfigurationBase,
        retries: Vec<RetryMethod>,
    }

    impl TestConfig {
        fn new(job_type: JobType, auth: DMAuth, oauth_token: Option<&str>) -> Self {
            Self {
                base: JobConfigurationBase::new(
                    job_type,
                    auth,
                    oauth_token.map(str::to_owned),
                    false,
                ),
                retries: Vec::new(),
            }
        }

        fn url(&self) -> GURL {
            url_parse_s1::gurl(SERVICE_URL)
        }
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
            self.base.get_resource_request(&self.url(), bypass_proxy)
        }
        fn get_url_loader_factory(&self) -> Rc<dyn SharedUrlLoaderFactory> {
            // The authentication tests only build the request, never send it.
            Rc::new(NoRequests)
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
                "Enterprise.Test.{}",
                get_job_type_as_string(self.get_type())
            )
        }
        fn should_retry(&mut self, _response_code: i32, _response_body: &[u8]) -> RetryMethod {
            self.retries.pop().unwrap_or(RetryMethod::NoRetry)
        }
    }

    fn header_value(rr: &ResourceRequest, name: &str) -> Option<Vec<u8>> {
        rr.headers.get_header(name.as_bytes()).map(|v| v.to_vec())
    }

    fn oauth_params(rr: &ResourceRequest) -> Vec<String> {
        let query = rr.url.get_query();
        let query = String::from_utf8_lossy(&query).into_owned();
        query
            .split('&')
            .filter_map(|pair| pair.strip_prefix("oauth_token="))
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn job_type_strings() {
        assert_eq!(get_job_type_as_string(JobType::PolicyFetch), "PolicyFetch");
        assert_eq!(
            get_job_type_as_string(JobType::BrowserRegistration),
            "TokenEnrollment"
        );
        assert_eq!(
            get_job_type_as_string(JobType::UploadRealTimeReport),
            "UploadrealtimeReport"
        );
        assert_eq!(
            get_job_type_as_string(JobType::PsmHasDeviceStateRequest),
            "PSMDeviceStateRequest"
        );
        assert_eq!(
            get_job_type_as_string(JobType::RequestSamlUrl),
            "PublicSamlUserRequest"
        );
        assert_eq!(get_job_type_as_string(JobType::Invalid), "Invalid");
    }

    #[test]
    fn job_type_values_are_stable() {
        assert_eq!(JobType::Invalid as i32, -1);
        assert_eq!(JobType::BrowserRegistration as i32, 18);
        assert_eq!(JobType::RenewDmToken as i32, 39);
    }

    #[test]
    fn response_codes_have_names() {
        assert_eq!(response_code_to_string(200), "Success");
        assert_eq!(response_code_to_string(429), "TooManyRequests");
        assert_eq!(response_code_to_string(902), "PolicyNotFound");
        assert_eq!(
            response_code_to_string(418),
            "InvalidPackagedDeviceForKiosk"
        );
        assert_eq!(response_code_to_string(999), "999");
        assert_eq!(response_code_to_string(0), "0");
    }

    #[test]
    fn network_error_classes() {
        assert!(is_proxy_error(ERR_PROXY_CONNECTION_FAILED));
        assert!(is_proxy_error(ERR_SOCKS_CONNECTION_HOST_UNREACHABLE));
        assert!(!is_proxy_error(ERR_NAME_NOT_RESOLVED));
        assert!(is_connection_error(ERR_NETWORK_CHANGED));
        assert!(is_connection_error(ERR_CONNECTION_TIMED_OUT));
        assert!(!is_connection_error(ERR_PROXY_CONNECTION_FAILED));
    }

    #[test]
    fn failed_with_proxy_on_unexpected_mime_type() {
        let config = TestConfig::new(JobType::RemoteCommands, DMAuth::no_auth(), None);
        let ok = net_base_s2::net_error_list::OK;
        // A proxy error always counts.
        assert!(failed_with_proxy(
            &config,
            b"",
            0,
            ERR_PROXY_CONNECTION_FAILED,
            false
        ));
        // A successful response through a proxy with another MIME type counts.
        assert!(failed_with_proxy(&config, b"text/html", 200, ok, true));
        // The expected MIME type does not count.
        assert!(!failed_with_proxy(
            &config,
            b"application/x-protobuffer",
            200,
            ok,
            true
        ));
        // A response that did not go through a proxy does not count.
        assert!(!failed_with_proxy(&config, b"text/html", 200, ok, false));
    }

    #[test]
    fn oauth_token_is_a_query_parameter() {
        let config = TestConfig::new(JobType::PolicyFetch, DMAuth::no_auth(), Some(O_AUTH_TOKEN));
        assert_eq!(
            config
                .get_query_params()
                .get("oauth_token")
                .map(String::as_str),
            Some(O_AUTH_TOKEN)
        );
        let rr = config.get_resource_request(false, 0);
        assert_eq!(oauth_params(&rr), vec![O_AUTH_TOKEN.to_owned()]);
        assert_eq!(header_value(&rr, dm_protocol::AUTH_HEADER), None);
    }

    #[test]
    fn only_dm_token() {
        let config = TestConfig::new(JobType::PolicyFetch, DMAuth::from_dm_token(DM_TOKEN), None);
        let rr = config.get_resource_request(false, 0);
        assert!(oauth_params(&rr).is_empty());
        assert_eq!(
            header_value(&rr, dm_protocol::AUTH_HEADER),
            Some(format!("{}{}", dm_protocol::DM_TOKEN_AUTH_HEADER_PREFIX, DM_TOKEN).into_bytes())
        );
    }

    #[test]
    fn only_enrollment_token() {
        let config = TestConfig::new(
            JobType::PolicyFetch,
            DMAuth::from_enrollment_token(ENROLLMENT_TOKEN),
            None,
        );
        let rr = config.get_resource_request(false, 0);
        assert!(oauth_params(&rr).is_empty());
        assert_eq!(
            header_value(&rr, dm_protocol::AUTH_HEADER),
            Some(
                format!(
                    "{}{}",
                    dm_protocol::ENROLLMENT_TOKEN_AUTH_HEADER_PREFIX,
                    ENROLLMENT_TOKEN
                )
                .into_bytes()
            )
        );
    }

    #[test]
    fn oauth_and_dm_token() {
        let config = TestConfig::new(
            JobType::PolicyFetch,
            DMAuth::from_dm_token(DM_TOKEN),
            Some(O_AUTH_TOKEN),
        );
        let rr = config.get_resource_request(false, 0);
        assert_eq!(oauth_params(&rr), vec![O_AUTH_TOKEN.to_owned()]);
        assert_eq!(
            header_value(&rr, dm_protocol::AUTH_HEADER),
            Some(format!("{}{}", dm_protocol::DM_TOKEN_AUTH_HEADER_PREFIX, DM_TOKEN).into_bytes())
        );
    }

    #[test]
    fn oauth_and_enrollment_token() {
        let config = TestConfig::new(
            JobType::PolicyFetch,
            DMAuth::from_enrollment_token(ENROLLMENT_TOKEN),
            Some(O_AUTH_TOKEN),
        );
        let rr = config.get_resource_request(false, 0);
        assert_eq!(oauth_params(&rr), vec![O_AUTH_TOKEN.to_owned()]);
        assert_eq!(
            header_value(&rr, dm_protocol::AUTH_HEADER),
            Some(
                format!(
                    "{}{}",
                    dm_protocol::ENROLLMENT_TOKEN_AUTH_HEADER_PREFIX,
                    ENROLLMENT_TOKEN
                )
                .into_bytes()
            )
        );
    }

    #[test]
    fn oidc_auth_and_id_token() {
        let config = TestConfig::new(
            JobType::PolicyFetch,
            DMAuth::from_oidc_response(ID_TOKEN),
            Some(O_AUTH_TOKEN),
        );
        let rr = config.get_resource_request(false, 0);
        // The OIDC request sends the OAuth token in the header, not in the query.
        assert!(oauth_params(&rr).is_empty());
        let expected = format!(
            "{}{}{},{}{}",
            dm_protocol::OIDC_AUTH_HEADER_PREFIX,
            dm_protocol::OIDC_AUTH_TOKEN_HEADER_PREFIX,
            O_AUTH_TOKEN,
            dm_protocol::OIDC_ID_TOKEN_HEADER_PREFIX,
            ID_TOKEN
        );
        assert_eq!(
            header_value(&rr, dm_protocol::AUTH_HEADER),
            Some(expected.into_bytes())
        );
    }

    #[test]
    #[should_panic(expected = "Use |oauth_token| instead")]
    fn cannot_use_oauth_token_as_auth_data() {
        let _ = JobConfigurationBase::new(
            JobType::PolicyFetch,
            DMAuth::from_oauth_token(O_AUTH_TOKEN),
            Some(String::new()),
            false,
        );
    }

    #[test]
    fn cookies_choose_the_credentials_mode() {
        let mut base =
            JobConfigurationBase::new(JobType::PolicyFetch, DMAuth::no_auth(), None, false);
        let rr = base.get_resource_request(&url_parse_s1::gurl(SERVICE_URL), false);
        assert_eq!(rr.credentials_mode, CredentialsMode::kOmit);
        base.set_use_cookies(true);
        assert!(base.are_cookies_used());
        let rr = base.get_resource_request(&url_parse_s1::gurl(SERVICE_URL), false);
        assert_eq!(rr.credentials_mode, CredentialsMode::kInclude);
    }

    #[test]
    fn request_flags_and_method() {
        let base = JobConfigurationBase::new(JobType::PolicyFetch, DMAuth::no_auth(), None, false);
        let rr = base.get_resource_request(&url_parse_s1::gurl(SERVICE_URL), true);
        assert_eq!(rr.method, b"POST".to_vec());
        assert_eq!(rr.load_flags, LOAD_DISABLE_CACHE | LOAD_BYPASS_PROXY);
        let rr = base.get_resource_request(&url_parse_s1::gurl(SERVICE_URL), false);
        assert_eq!(rr.load_flags, LOAD_DISABLE_CACHE);
        assert_eq!(
            rr.trusted_params.as_ref().map(|t| t.disable_secure_dns),
            Some(true)
        );
    }

    #[test]
    fn add_parameter_replaces_the_value() {
        let mut base =
            JobConfigurationBase::new(JobType::PolicyFetch, DMAuth::no_auth(), None, false);
        base.add_parameter("request", "policy");
        base.add_parameter("request", "register");
        assert_eq!(
            base.get_query_params().get("request").map(String::as_str),
            Some("register")
        );
        assert_eq!(base.get_query_params().len(), 1);
    }

    #[test]
    fn expected_response_mime_type() {
        let base = JobConfigurationBase::new(JobType::PolicyFetch, DMAuth::no_auth(), None, false);
        assert!(base.is_expected_response_mime_type(b"application/x-protobuffer"));
        assert!(!base.is_expected_response_mime_type(b"application/json"));
        assert_eq!(base.get_content_type(), "application/protobuf");
    }

    #[test]
    fn policy_fetch_retries_connection_errors_immediately() {
        let mut config = TestConfig::new(JobType::PolicyFetch, DMAuth::no_auth(), None);
        let mut state = JobRetryState::default();
        for _ in 0..DeviceManagementService::MAX_RETRIES {
            assert_eq!(
                state.should_retry(&mut config, b"", b"", 0, ERR_NAME_NOT_RESOLVED, false),
                RetryMethod::RetryImmediately
            );
        }
        assert_eq!(state.connection_retries_count, 3);
        // The limit is reached: the connection error is not retried any more.
        assert_eq!(
            state.should_retry(&mut config, b"", b"", 0, ERR_NAME_NOT_RESOLVED, false),
            RetryMethod::NoRetry
        );
        assert_eq!(state.last_error, ERR_NAME_NOT_RESOLVED);
    }

    #[test]
    fn other_jobs_retry_connection_errors_with_delay() {
        let mut config = TestConfig::new(JobType::RemoteCommands, DMAuth::no_auth(), None);
        let mut state = JobRetryState::default();
        assert_eq!(
            state.should_retry(&mut config, b"", b"", 0, ERR_INTERNET_DISCONNECTED, false),
            RetryMethod::RetryWithDelay
        );
        assert_eq!(state.total_retries(), 1);
    }

    #[test]
    fn broken_proxy_bypasses_the_proxy_once() {
        let mut config = TestConfig::new(JobType::RemoteCommands, DMAuth::no_auth(), None);
        let mut state = JobRetryState::default();
        assert_eq!(
            state.should_retry(
                &mut config,
                b"",
                b"",
                0,
                ERR_TUNNEL_CONNECTION_FAILED,
                false
            ),
            RetryMethod::RetryImmediately
        );
        assert!(state.bypass_proxy);
        // After the proxy is bypassed, the same error is not a proxy retry again.
        assert_eq!(
            state.should_retry(
                &mut config,
                b"",
                b"",
                0,
                ERR_TUNNEL_CONNECTION_FAILED,
                false
            ),
            RetryMethod::NoRetry
        );
    }

    #[test]
    fn configuration_retries_are_limited() {
        let mut config = TestConfig::new(JobType::RemoteCommands, DMAuth::no_auth(), None);
        config.retries = vec![RetryMethod::RetryWithDelay; 10];
        let mut state = JobRetryState::default();
        let ok = net_base_s2::net_error_list::OK;
        for _ in 0..DeviceManagementService::MAX_RETRIES {
            assert_eq!(
                state.should_retry(&mut config, b"", b"", 429, ok, false),
                RetryMethod::RetryWithDelay
            );
        }
        assert_eq!(state.config_retries_count, 3);
        assert_eq!(
            state.should_retry(&mut config, b"", b"", 429, ok, false),
            RetryMethod::NoRetry
        );
    }

    #[test]
    fn no_retry_when_the_response_is_final() {
        let mut config = TestConfig::new(JobType::RemoteCommands, DMAuth::no_auth(), None);
        let mut state = JobRetryState::default();
        let ok = net_base_s2::net_error_list::OK;
        assert_eq!(
            state.should_retry(&mut config, b"", b"", 200, ok, false),
            RetryMethod::NoRetry
        );
        assert_eq!(state.total_retries(), 0);
    }

    #[test]
    fn retry_delay_is_between_half_and_all_of_the_backoff() {
        let random = TestRandom(Cell::new(7));
        // One retry: the base delay.
        for _ in 0..50 {
            let delay = get_retry_delay(RetryMethod::RetryWithDelay, 1, 10_000, &random);
            assert!(
                delay.in_millis() >= 5_000 && delay.in_millis() < 10_000,
                "{delay:?}"
            );
        }
        // Two retries: twice the base delay.
        for _ in 0..50 {
            let delay = get_retry_delay(RetryMethod::RetryWithDelay, 2, 10_000, &random);
            assert!(
                delay.in_millis() >= 10_000 && delay.in_millis() < 20_000,
                "{delay:?}"
            );
        }
        // The exponent is capped at MAX_RETRIES - 1: four retries are as long as three.
        for _ in 0..50 {
            let delay = get_retry_delay(RetryMethod::RetryWithDelay, 4, 10_000, &random);
            assert!(
                delay.in_millis() >= 20_000 && delay.in_millis() < 40_000,
                "{delay:?}"
            );
        }
    }

    #[test]
    fn immediate_retry_has_no_delay() {
        let random = TestRandom(Cell::new(1));
        assert_eq!(
            get_retry_delay(RetryMethod::RetryImmediately, 1, 10_000, &random),
            TimeDelta::from_micros(0)
        );
        assert_eq!(
            get_retry_delay(RetryMethod::NoRetry, 1, 10_000, &random),
            TimeDelta::from_micros(0)
        );
    }

    #[test]
    #[should_panic(expected = "total_retries must be positive")]
    fn retry_delay_needs_a_retry() {
        let random = TestRandom(Cell::new(1));
        let _ = get_retry_delay(RetryMethod::RetryWithDelay, 0, 10_000, &random);
    }

    #[test]
    fn config_retry_buckets() {
        assert_eq!(
            get_config_retry_success_bucket(1),
            Some(DMServerConfigRetryResult::SucceededAfter1Retry)
        );
        assert_eq!(
            get_config_retry_success_bucket(3),
            Some(DMServerConfigRetryResult::SucceededAfter3Retries)
        );
        assert_eq!(get_config_retry_success_bucket(0), None);
        assert_eq!(get_config_retry_success_bucket(4), None);
    }

    #[test]
    fn queue_priorities_order() {
        assert!(QueuePriority::High < QueuePriority::Medium);
        assert!(QueuePriority::Medium < QueuePriority::Low);
    }

    #[test]
    fn traffic_annotation_is_per_job_type() {
        let a = JobConfigurationBase::new(JobType::PolicyFetch, DMAuth::no_auth(), None, false);
        let b = JobConfigurationBase::new(JobType::UploadStatus, DMAuth::no_auth(), None, false);
        assert_ne!(
            a.get_traffic_annotation_tag(),
            b.get_traffic_annotation_tag()
        );
    }
}

#[cfg(test)]
mod service_tests;
