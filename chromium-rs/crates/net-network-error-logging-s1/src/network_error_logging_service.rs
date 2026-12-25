// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/network_error_logging/network_error_logging_service.h` and
//! `.cc`: the Network Error Logging (NEL) policies of origins, and the reports
//! that they ask for, which are queued on the Reporting service.
//!
//! The C++ class has pure virtual methods, so the public API is the trait
//! [`NetworkErrorLoggingService`]. The implementation is
//! [`NetworkErrorLoggingServiceImpl`], made by [`create`].
//!
//! The policies are stored in a map keyed by `(NetworkAnonymizationKey,
//! Origin)`. Wildcard policies (`include_subdomains`) are indexed by
//! `(NetworkAnonymizationKey, domain)`. Where the C++ keeps pointers into the
//! map, this port keeps the keys.
//!
//! Calls made before the policies are loaded are kept in a backlog, as in C++.
//! Each backlog task runs with no `RefCell` borrow held, so a callback or a
//! store can call back into the service.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_base::token::{Random, SystemRandom};
use chromium_base::value::{Dict, List, Value};
use net_base_s1::ip_address::IPAddress;
use net_base_s1::registry_controlled_domain::{
    get_registry, PrivateRegistryFilter, SuffixSet, UnknownRegistryFilter,
};
use net_base_s1::url_util::get_superdomain;
use net_base_s2::net_error_list::{
    Error, ERR_ABORTED, ERR_ADDRESS_INVALID, ERR_ADDRESS_UNREACHABLE, ERR_BAD_SSL_CLIENT_AUTH_CERT,
    ERR_CERT_AUTHORITY_INVALID, ERR_CERT_COMMON_NAME_INVALID, ERR_CERT_DATE_INVALID,
    ERR_CERT_INVALID, ERR_CERT_REVOKED, ERR_CONNECTION_ABORTED, ERR_CONNECTION_CLOSED,
    ERR_CONNECTION_FAILED, ERR_CONNECTION_REFUSED, ERR_CONNECTION_RESET, ERR_CONNECTION_TIMED_OUT,
    ERR_CONTENT_DECODING_FAILED, ERR_CONTENT_LENGTH_MISMATCH, ERR_DNS_FORMAT_ERROR,
    ERR_DNS_MALFORMED_RESPONSE, ERR_DNS_NOT_IMPLEMENTED, ERR_DNS_OTHER_FAILURE, ERR_DNS_REFUSED,
    ERR_DNS_SERVER_FAILURE, ERR_DNS_TIMED_OUT, ERR_EMPTY_RESPONSE, ERR_HTTP2_PING_FAILED,
    ERR_HTTP2_PROTOCOL_ERROR, ERR_INCOMPLETE_CHUNKED_ENCODING, ERR_INSECURE_RESPONSE,
    ERR_INVALID_CHUNKED_ENCODING, ERR_INVALID_HTTP_RESPONSE, ERR_INVALID_RESPONSE,
    ERR_NAME_NOT_RESOLVED, ERR_NAME_RESOLUTION_FAILED, ERR_QUIC_PROTOCOL_ERROR,
    ERR_REQUEST_RANGE_NOT_SATISFIABLE, ERR_RESPONSE_HEADERS_MULTIPLE_CONTENT_DISPOSITION,
    ERR_RESPONSE_HEADERS_MULTIPLE_CONTENT_LENGTH, ERR_RESPONSE_HEADERS_TRUNCATED,
    ERR_SSL_PINNED_KEY_NOT_IN_CERT_CHAIN, ERR_SSL_PROTOCOL_ERROR, ERR_SSL_UNRECOGNIZED_NAME_ALERT,
    ERR_SSL_VERSION_OR_CIPHER_MISMATCH, ERR_TIMED_OUT, ERR_TOO_MANY_REDIRECTS,
    ERR_UNEXPECTED_CONTENT_DICTIONARY_HEADER, ERR_ZSTD_WINDOW_SIZE_TOO_BIG, OK,
};
use net_base_s2::net_errors::is_certificate_error;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_http_s8::http_auth_cache::DefaultClock;
use net_log_s1::net_log::NetLog;
use net_reporting_s1::reporting_service::ReportingService;
use net_reporting_s1::reporting_target_type::ReportingTargetType;
use url_parse_s1::Url;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `features::kNetworkErrorLogging`. The C++ declares it in this header and
/// defines it in `services/network/public/cpp/features.cc`, which is not ported
/// yet. It is enabled by default there.
pub mod features {
    use chromium_base::feature::Feature;

    /// `features::kNetworkErrorLogging`.
    pub const NETWORK_ERROR_LOGGING: Feature = Feature {
        name: "NetworkErrorLogging",
        enabled_by_default: true,
    };
}

/// `NetworkErrorLoggingService::kHeaderName`.
pub const HEADER_NAME: &str = "NEL";

/// `NetworkErrorLoggingService::kReportType`.
pub const REPORT_TYPE: &str = "network-error";

/// `NetworkErrorLoggingService::kSignedExchangeRequestOutcomeHistogram`.
pub const SIGNED_EXCHANGE_REQUEST_OUTCOME_HISTOGRAM: &str =
    "Net.NetworkErrorLogging.SignedExchangeRequestOutcome";

/// `NetworkErrorLoggingService::kMaxNestedReportDepth`. Allows NEL reports on
/// regular requests, and on Reporting uploads of regular requests, but not on
/// Reporting uploads of Reporting uploads.
pub const MAX_NESTED_REPORT_DEPTH: i32 = 1;

/// `NetworkErrorLoggingService::kReferrerKey`.
pub const REFERRER_KEY: &str = "referrer";
/// `NetworkErrorLoggingService::kSamplingFractionKey`.
pub const SAMPLING_FRACTION_KEY: &str = "sampling_fraction";
/// `NetworkErrorLoggingService::kServerIpKey`.
pub const SERVER_IP_KEY: &str = "server_ip";
/// `NetworkErrorLoggingService::kProtocolKey`.
pub const PROTOCOL_KEY: &str = "protocol";
/// `NetworkErrorLoggingService::kMethodKey`.
pub const METHOD_KEY: &str = "method";
/// `NetworkErrorLoggingService::kStatusCodeKey`.
pub const STATUS_CODE_KEY: &str = "status_code";
/// `NetworkErrorLoggingService::kElapsedTimeKey`.
pub const ELAPSED_TIME_KEY: &str = "elapsed_time";
/// `NetworkErrorLoggingService::kPhaseKey`.
pub const PHASE_KEY: &str = "phase";
/// `NetworkErrorLoggingService::kTypeKey`.
pub const TYPE_KEY: &str = "type";

/// `NetworkErrorLoggingService::kSignedExchangePhaseValue`.
pub const SIGNED_EXCHANGE_PHASE_VALUE: &str = "sxg";
/// `NetworkErrorLoggingService::kSignedExchangeBodyKey`.
pub const SIGNED_EXCHANGE_BODY_KEY: &str = "sxg";
/// `NetworkErrorLoggingService::kOuterUrlKey`.
pub const OUTER_URL_KEY: &str = "outer_url";
/// `NetworkErrorLoggingService::kInnerUrlKey`.
pub const INNER_URL_KEY: &str = "inner_url";
/// `NetworkErrorLoggingService::kCertUrlKey`.
pub const CERT_URL_KEY: &str = "cert_url";

/// `NetworkErrorLoggingService::kMaxPolicies`. See also the maximum number of
/// Reporting endpoints in `ReportingPolicy`.
pub const MAX_POLICIES: usize = 1000;

/// The keys and values of the report body and of the header, in
/// `network_error_logging_service.cc`.
const MAX_JSON_SIZE: usize = 16 * 1024;
/// The JSON reader fails when the nesting reaches this depth, as in
/// `JSONReader::Read(..., max_depth)`. See [`container_depth`].
const MAX_JSON_DEPTH: usize = 4;

const REPORT_TO_KEY: &str = "report_to";
const MAX_AGE_KEY: &str = "max_age";
const INCLUDE_SUBDOMAINS_KEY: &str = "include_subdomains";
const SUCCESS_FRACTION_KEY: &str = "success_fraction";
const FAILURE_FRACTION_KEY: &str = "failure_fraction";

const APPLICATION_PHASE: &str = "application";
const CONNECTION_PHASE: &str = "connection";
const DNS_PHASE: &str = "dns";

const DNS_ADDRESS_CHANGED_TYPE: &str = "dns.address_changed";
const HTTP_ERROR_TYPE: &str = "http.error";

/// The histogram of the backlog size, which is sampled.
const TASK_BACKLOG_SIZE_HISTOGRAM: &str = "Net.NetworkErrorLoggingService.TaskBacklogSize";

/// `kErrorTypes` in the C++, which maps a net error to a phase and a type.
const ERROR_TYPES: &[(Error, &str, &str)] = &[
    (OK, APPLICATION_PHASE, "ok"),
    // dns.unreachable?
    (ERR_NAME_NOT_RESOLVED, DNS_PHASE, "dns.name_not_resolved"),
    (ERR_NAME_RESOLUTION_FAILED, DNS_PHASE, "dns.failed"),
    (ERR_DNS_TIMED_OUT, DNS_PHASE, "dns.timed_out"),
    (ERR_DNS_MALFORMED_RESPONSE, DNS_PHASE, "dns.protocol"),
    // The following were all historically mapped to "dns.server".
    (ERR_DNS_FORMAT_ERROR, DNS_PHASE, "dns.server"),
    (ERR_DNS_SERVER_FAILURE, DNS_PHASE, "dns.server"),
    (ERR_DNS_NOT_IMPLEMENTED, DNS_PHASE, "dns.server"),
    (ERR_DNS_REFUSED, DNS_PHASE, "dns.server"),
    (ERR_DNS_OTHER_FAILURE, DNS_PHASE, "dns.server"),
    (ERR_TIMED_OUT, CONNECTION_PHASE, "tcp.timed_out"),
    (ERR_CONNECTION_TIMED_OUT, CONNECTION_PHASE, "tcp.timed_out"),
    (ERR_CONNECTION_CLOSED, CONNECTION_PHASE, "tcp.closed"),
    (ERR_CONNECTION_RESET, CONNECTION_PHASE, "tcp.reset"),
    (ERR_CONNECTION_REFUSED, CONNECTION_PHASE, "tcp.refused"),
    (ERR_CONNECTION_ABORTED, CONNECTION_PHASE, "tcp.aborted"),
    (ERR_ADDRESS_INVALID, CONNECTION_PHASE, "tcp.address_invalid"),
    (
        ERR_ADDRESS_UNREACHABLE,
        CONNECTION_PHASE,
        "tcp.address_unreachable",
    ),
    (ERR_CONNECTION_FAILED, CONNECTION_PHASE, "tcp.failed"),
    (
        ERR_SSL_VERSION_OR_CIPHER_MISMATCH,
        CONNECTION_PHASE,
        "tls.version_or_cipher_mismatch",
    ),
    (
        ERR_BAD_SSL_CLIENT_AUTH_CERT,
        CONNECTION_PHASE,
        "tls.bad_client_auth_cert",
    ),
    (ERR_CERT_INVALID, CONNECTION_PHASE, "tls.cert.invalid"),
    (
        ERR_CERT_COMMON_NAME_INVALID,
        CONNECTION_PHASE,
        "tls.cert.name_invalid",
    ),
    (
        ERR_CERT_DATE_INVALID,
        CONNECTION_PHASE,
        "tls.cert.date_invalid",
    ),
    (
        ERR_CERT_AUTHORITY_INVALID,
        CONNECTION_PHASE,
        "tls.cert.authority_invalid",
    ),
    (ERR_CERT_REVOKED, CONNECTION_PHASE, "tls.cert.revoked"),
    (
        ERR_SSL_PINNED_KEY_NOT_IN_CERT_CHAIN,
        CONNECTION_PHASE,
        "tls.cert.pinned_key_not_in_cert_chain",
    ),
    (
        ERR_SSL_PROTOCOL_ERROR,
        CONNECTION_PHASE,
        "tls.protocol.error",
    ),
    (ERR_INSECURE_RESPONSE, CONNECTION_PHASE, "tls.failed"),
    (
        ERR_SSL_UNRECOGNIZED_NAME_ALERT,
        CONNECTION_PHASE,
        "tls.unrecognized_name_alert",
    ),
    // tls.failed?
    (ERR_HTTP2_PING_FAILED, APPLICATION_PHASE, "h2.ping_failed"),
    (
        ERR_HTTP2_PROTOCOL_ERROR,
        CONNECTION_PHASE,
        "h2.protocol.error",
    ),
    (
        ERR_QUIC_PROTOCOL_ERROR,
        CONNECTION_PHASE,
        "h3.protocol.error",
    ),
    // http.protocol.error?
    (
        ERR_TOO_MANY_REDIRECTS,
        APPLICATION_PHASE,
        "http.response.redirect_loop",
    ),
    (
        ERR_INVALID_RESPONSE,
        APPLICATION_PHASE,
        "http.response.invalid",
    ),
    (
        ERR_INVALID_HTTP_RESPONSE,
        APPLICATION_PHASE,
        "http.response.invalid",
    ),
    (
        ERR_EMPTY_RESPONSE,
        APPLICATION_PHASE,
        "http.response.invalid.empty",
    ),
    (
        ERR_CONTENT_LENGTH_MISMATCH,
        APPLICATION_PHASE,
        "http.response.invalid.content_length_mismatch",
    ),
    (
        ERR_INCOMPLETE_CHUNKED_ENCODING,
        APPLICATION_PHASE,
        "http.response.invalid.incomplete_chunked_encoding",
    ),
    (
        ERR_INVALID_CHUNKED_ENCODING,
        APPLICATION_PHASE,
        "http.response.invalid.invalid_chunked_encoding",
    ),
    (
        ERR_UNEXPECTED_CONTENT_DICTIONARY_HEADER,
        APPLICATION_PHASE,
        "http.response.invalid.content_encoding",
    ),
    (
        ERR_CONTENT_DECODING_FAILED,
        APPLICATION_PHASE,
        "http.response.invalid.content_encoding",
    ),
    (
        ERR_ZSTD_WINDOW_SIZE_TOO_BIG,
        APPLICATION_PHASE,
        "http.response.invalid.content_encoding",
    ),
    (
        ERR_REQUEST_RANGE_NOT_SATISFIABLE,
        APPLICATION_PHASE,
        "http.request.range_not_satisfiable",
    ),
    (
        ERR_RESPONSE_HEADERS_TRUNCATED,
        APPLICATION_PHASE,
        "http.response.headers.truncated",
    ),
    (
        ERR_RESPONSE_HEADERS_MULTIPLE_CONTENT_DISPOSITION,
        APPLICATION_PHASE,
        "http.response.headers.multiple_content_disposition",
    ),
    (
        ERR_RESPONSE_HEADERS_MULTIPLE_CONTENT_LENGTH,
        APPLICATION_PHASE,
        "http.response.headers.multiple_content_length",
    ),
    // http.failed?
    (ERR_ABORTED, APPLICATION_PHASE, "abandoned"),
    // unknown?
    // Still open (juliatuttle): Surely there are more errors we want here.
];

/// `NetworkErrorLoggingService::RequestOutcome`: why a signed exchange report
/// was or was not queued. The values are recorded in a histogram.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum RequestOutcome {
    DiscardedNoNetworkErrorLoggingService = 0,
    DiscardedNoReportingService = 1,
    DiscardedInsecureOrigin = 2,
    DiscardedNoOriginPolicy = 3,
    DiscardedUnmappedError = 4,
    DiscardedReportingUpload = 5,
    DiscardedUnsampledSuccess = 6,
    DiscardedUnsampledFailure = 7,
    Queued = 8,
    DiscardedNonDnsSubdomainReport = 9,
    DiscardedIpAddressMismatch = 10,
}

/// `NetworkErrorLoggingService::RequestOutcome::kMaxValue`.
pub const REQUEST_OUTCOME_MAX_VALUE: RequestOutcome = RequestOutcome::DiscardedIpAddressMismatch;

/// `NetworkErrorLoggingService::NelPolicyKey`: the key of a policy.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NelPolicyKey {
    pub network_anonymization_key: NetworkAnonymizationKey,
    pub origin: Origin,
}

impl NelPolicyKey {
    /// The constructor from a key and an origin.
    pub fn new(network_anonymization_key: NetworkAnonymizationKey, origin: Origin) -> Self {
        Self {
            network_anonymization_key,
            origin,
        }
    }
}

/// `NetworkErrorLoggingService::WildcardNelPolicyKey`. The domain is the host of
/// the origin of a policy.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WildcardNelPolicyKey {
    pub network_anonymization_key: NetworkAnonymizationKey,
    pub domain: String,
}

impl WildcardNelPolicyKey {
    /// The constructor from a key and a domain.
    pub fn new(network_anonymization_key: NetworkAnonymizationKey, domain: &str) -> Self {
        Self {
            network_anonymization_key,
            domain: domain.to_owned(),
        }
    }

    /// The explicit constructor from a policy key: the domain is the host of the
    /// origin.
    pub fn from_origin_key(origin_key: &NelPolicyKey) -> Self {
        Self::new(
            origin_key.network_anonymization_key.clone(),
            &origin_host(&origin_key.origin),
        )
    }
}

/// `NetworkErrorLoggingService::NelPolicy`.
#[derive(Clone, Debug, PartialEq)]
pub struct NelPolicy {
    pub key: NelPolicyKey,
    pub received_ip_address: IPAddress,
    pub report_to: String,
    pub expires: Time,
    pub success_fraction: f64,
    pub failure_fraction: f64,
    pub include_subdomains: bool,
    /// `mutable` in the C++.
    pub last_used: Time,
}

impl Default for NelPolicy {
    fn default() -> Self {
        Self {
            key: NelPolicyKey::default(),
            received_ip_address: IPAddress::default(),
            report_to: String::new(),
            expires: Time::default(),
            success_fraction: 0.0,
            failure_fraction: 1.0,
            include_subdomains: false,
            last_used: Time::default(),
        }
    }
}

/// `NetworkErrorLoggingService::RequestDetails`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RequestDetails {
    pub network_anonymization_key: NetworkAnonymizationKey,
    pub uri: GURL,
    pub referrer: GURL,
    pub user_agent: String,
    pub server_ip: IPAddress,
    pub other_server_ips: Vec<IPAddress>,
    pub protocol: String,
    pub method: String,
    pub status_code: i32,
    pub elapsed_time: TimeDelta,
    /// `type` in the C++, the net error of the request.
    pub r#type: Error,
    pub reporting_upload_depth: i32,
}

/// `NetworkErrorLoggingService::SignedExchangeReportDetails`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SignedExchangeReportDetails {
    pub network_anonymization_key: NetworkAnonymizationKey,
    pub success: bool,
    /// `type` in the C++.
    pub r#type: String,
    pub outer_url: GURL,
    pub inner_url: GURL,
    pub cert_url: GURL,
    pub referrer: String,
    pub server_ip_address: IPAddress,
    pub protocol: String,
    pub method: String,
    pub status_code: i32,
    pub elapsed_time: TimeDelta,
    pub user_agent: String,
}

/// `NetworkErrorLoggingService::PersistentNelStore`: the store that keeps the
/// policies on disk.
///
/// The methods take `&self`, so that the service can call them while it is
/// borrowed. A store keeps its own state in a `RefCell` or similar. The loaded
/// policies are passed to `loaded_callback`, which may run during
/// `load_nel_policies` or later.
pub trait PersistentNelStore {
    /// `LoadNelPolicies`.
    fn load_nel_policies(&self, loaded_callback: Box<dyn FnOnce(Vec<NelPolicy>)>);
    /// `AddNelPolicy`.
    fn add_nel_policy(&self, policy: &NelPolicy);
    /// `UpdateNelPolicyAccessTime`.
    fn update_nel_policy_access_time(&self, policy: &NelPolicy);
    /// `DeleteNelPolicy`.
    fn delete_nel_policy(&self, policy: &NelPolicy);
    /// `Flush`.
    fn flush(&self);
}

/// `NetworkErrorLoggingService`: the policies and reports of NEL.
///
/// The methods that the C++ base class implements with `NOTIMPLEMENTED()` have
/// the same default values here.
pub trait NetworkErrorLoggingService {
    /// The type of the Reporting service that the reports are queued on.
    type Reporting: ReportingService;

    /// `OnHeader`: a `NEL` header from a response.
    fn on_header(
        &self,
        network_anonymization_key: &NetworkAnonymizationKey,
        origin: &Origin,
        received_ip_address: &IPAddress,
        value: &str,
    );

    /// `OnRequest`: the details of a request that ends. Only for secure requests.
    fn on_request(&self, details: RequestDetails);

    /// `QueueSignedExchangeReport`.
    fn queue_signed_exchange_report(&self, details: SignedExchangeReportDetails);

    /// `RemoveBrowsingData`: removes the policies whose origin the filter accepts.
    fn remove_browsing_data(&self, origin_filter: Rc<dyn Fn(&Origin) -> bool>);

    /// `RemoveAllBrowsingData`.
    fn remove_all_browsing_data(&self);

    /// `SetReportingService`. It may be set only once.
    fn set_reporting_service(&self, reporting_service: Rc<RefCell<Self::Reporting>>);

    /// `OnShutdown`. After this, the service does nothing.
    fn on_shutdown(&self);

    /// `SetClockForTesting`.
    fn set_clock_for_testing(&self, clock: Rc<dyn Clock>);

    /// `StatusAsValue`. The default is `base::Value()`, that is `Null`.
    fn status_as_value(&self) -> Value {
        Value::Null
    }

    /// `GetPolicyKeysForTesting`. The default is an empty set.
    /// The set is ordered by the key, as the C++ `std::set` is. The interior
    /// mutability is the token of an opaque origin, which is made once, when
    /// the key is first compared, so the order does not change afterwards.
    #[allow(clippy::mutable_key_type)]
    fn get_policy_keys_for_testing(&self) -> BTreeSet<NelPolicyKey> {
        BTreeSet::new()
    }

    /// `GetPersistentNelStoreForTesting`. The default is none.
    fn get_persistent_nel_store_for_testing(&self) -> Option<Rc<dyn PersistentNelStore>> {
        None
    }

    /// `GetReportingServiceForTesting`. The default is none.
    fn get_reporting_service_for_testing(&self) -> Option<Rc<RefCell<Self::Reporting>>> {
        None
    }

    /// `LoadPoliciesForTesting`. The default does nothing.
    fn load_policies_for_testing(&self, policies: Vec<NelPolicy>) {
        let _ = policies;
    }
}

/// `NetworkErrorLoggingService::Create`. The store may be `None`, and then the
/// policies are only kept in memory.
///
/// `graph` is the public suffix list that the C++ takes from the global
/// registry. `features` is the feature list that the C++ reads globally.
/// `histograms` records the UMA histograms of the C++.
pub fn create<R: ReportingService + 'static>(
    store: Option<Rc<dyn PersistentNelStore>>,
    graph: Rc<dyn SuffixSet>,
    features: &FeatureList,
    histograms: Histograms,
) -> Box<dyn NetworkErrorLoggingService<Reporting = R>> {
    let respect_network_anonymization_key =
        NetworkAnonymizationKey::is_partitioning_enabled(features);
    let initialized = store.is_none();
    Box::new(NetworkErrorLoggingServiceImpl {
        inner: Rc::new(RefCell::new(Inner {
            clock: Rc::new(DefaultClock),
            reporting_service: None,
            shut_down: false,
            policies: BTreeMap::new(),
            wildcard_policies: BTreeMap::new(),
            store,
            started_loading_policies: false,
            initialized,
            task_backlog: Vec::new(),
            respect_network_anonymization_key,
            graph,
            histograms,
            random: Rc::new(SystemRandom),
        })),
    })
}

/// A task that waits for the policies to load. It runs with no borrow of the
/// state held.
type Task<R> = Box<dyn FnOnce(&RefCell<Inner<R>>)>;

/// The state of `NetworkErrorLoggingServiceImpl`.
struct Inner<R: ReportingService> {
    /// `clock_`.
    clock: Rc<dyn Clock>,
    /// `reporting_service_`. The service is not owned here.
    reporting_service: Option<Rc<RefCell<R>>>,
    /// `shut_down_`.
    shut_down: bool,
    /// `policies_`.
    policies: BTreeMap<NelPolicyKey, NelPolicy>,
    /// `wildcard_policies_`. The C++ holds pointers into `policies_`, which are
    /// keys here.
    wildcard_policies: BTreeMap<WildcardNelPolicyKey, BTreeSet<NelPolicyKey>>,
    /// `store_`. Null if the policies are only in memory.
    store: Option<Rc<dyn PersistentNelStore>>,
    /// `started_loading_policies_`.
    started_loading_policies: bool,
    /// `initialized_`.
    initialized: bool,
    /// `task_backlog_`.
    task_backlog: Vec<Task<R>>,
    /// `respect_network_anonymization_key_`.
    respect_network_anonymization_key: bool,
    /// The suffix set that `registry_controlled_domains::GetRegistry` uses.
    graph: Rc<dyn SuffixSet>,
    /// The UMA histograms.
    histograms: Histograms,
    /// The random numbers for the sampling.
    random: Rc<dyn Random>,
}

impl<R: ReportingService> Drop for Inner<R> {
    /// `~NetworkErrorLoggingServiceImpl`: flushes the store.
    fn drop(&mut self) {
        if self.policies_are_persisted() && self.initialized {
            if let Some(store) = &self.store {
                store.flush();
            }
        }
    }
}

impl<R: ReportingService> Inner<R> {
    /// `PoliciesArePersisted`.
    fn policies_are_persisted(&self) -> bool {
        self.store.is_some()
    }

    /// `RecordSignedExchangeRequestOutcome`.
    fn record_signed_exchange_request_outcome(&self, outcome: RequestOutcome) {
        self.histograms
            .record(SIGNED_EXCHANGE_REQUEST_OUTCOME_HISTOGRAM, outcome as i64);
    }

    /// `RemovePolicy`. Removes the policy with `key`.
    ///
    /// # Panics
    ///
    /// If there is no policy with `key`. The C++ has a `CHECK`.
    fn remove_policy(&mut self, key: &NelPolicyKey) {
        let Some(policy) = self.policies.get(key).cloned() else {
            panic!("NEL policy to remove is not in the map");
        };
        self.maybe_remove_wildcard_policy(&policy);
        if self.policies_are_persisted() && self.initialized {
            if let Some(store) = &self.store {
                store.delete_nel_policy(&policy);
            }
        }
        self.policies.remove(key);
    }

    /// `MaybeRemoveWildcardPolicy`.
    ///
    /// # Panics
    ///
    /// If the policy is a wildcard policy that is not indexed. The C++ has a
    /// `CHECK`.
    fn maybe_remove_wildcard_policy(&mut self, policy: &NelPolicy) {
        if !policy.include_subdomains {
            return;
        }
        let origin_key = &policy.key;
        let wildcard_key = WildcardNelPolicyKey::from_origin_key(origin_key);
        let now_empty = {
            let Some(set) = self.wildcard_policies.get_mut(&wildcard_key) else {
                panic!("wildcard NEL policy to remove is not indexed");
            };
            let erased = set.remove(origin_key);
            debug_assert!(erased);
            set.is_empty()
        };
        if now_empty {
            self.wildcard_policies.remove(&wildcard_key);
        }
    }

    /// `AddPolicy`. There must be no policy with the same key. The policy is
    /// stored when the store is in use and the policies are initialized.
    ///
    /// # Panics
    ///
    /// If a policy with the same key is already there. The C++ has a `CHECK`.
    fn add_policy(&mut self, policy: NelPolicy) {
        if self.policies_are_persisted() && self.initialized {
            if let Some(store) = &self.store {
                store.add_nel_policy(&policy);
            }
        }
        let key = policy.key.clone();
        assert!(
            !self.policies.contains_key(&key),
            "NEL policy with the same key is already there"
        );
        self.policies.insert(key.clone(), policy);
        self.maybe_add_wildcard_policy(&key);
    }

    /// `MaybeAddWildcardPolicy`.
    fn maybe_add_wildcard_policy(&mut self, origin_key: &NelPolicyKey) {
        let include_subdomains = self
            .policies
            .get(origin_key)
            .is_some_and(|policy| policy.include_subdomains);
        if !include_subdomains {
            return;
        }
        let wildcard_key = WildcardNelPolicyKey::from_origin_key(origin_key);
        let inserted = self
            .wildcard_policies
            .entry(wildcard_key)
            .or_default()
            .insert(origin_key.clone());
        debug_assert!(inserted);
    }

    /// `MarkPolicyUsed`: sets the time that the policy was used, and stores it.
    fn mark_policy_used(&mut self, key: &NelPolicyKey, time_used: Time) {
        let Some(policy) = self.policies.get_mut(key) else {
            return;
        };
        policy.last_used = time_used;
        let updated = policy.clone();
        if self.policies_are_persisted() && self.initialized {
            if let Some(store) = &self.store {
                store.update_nel_policy_access_time(&updated);
            }
        }
    }

    /// `RemoveAllExpiredPolicies`.
    fn remove_all_expired_policies(&mut self) {
        let now = self.clock.now();
        let expired: Vec<NelPolicyKey> = self
            .policies
            .iter()
            .filter(|(_, policy)| policy.expires < now)
            .map(|(key, _)| key.clone())
            .collect();
        for key in expired {
            self.remove_policy(&key);
        }
    }

    /// `EvictStalestPolicy`: removes the policy that was used the longest ago.
    /// The first such policy in key order is taken.
    ///
    /// # Panics
    ///
    /// If there is no policy. The C++ has a `CHECK`.
    fn evict_stalest_policy(&mut self) {
        let mut stalest: Option<(&NelPolicyKey, Time)> = None;
        for (key, policy) in &self.policies {
            let is_staler = match stalest {
                None => true,
                Some((_, last_used)) => policy.last_used < last_used,
            };
            if is_staler {
                stalest = Some((key, policy.last_used));
            }
        }
        let Some((key, _)) = stalest else {
            panic!("no NEL policy to evict");
        };
        let key = key.clone();
        self.remove_policy(&key);
    }

    /// `FindPolicyForReport`. Returns the key of the policy that applies to the
    /// origin, first its own policy and then the wildcard policies of the parent
    /// domains.
    fn find_policy_for_report(
        &self,
        network_anonymization_key: &NetworkAnonymizationKey,
        report_origin: &Origin,
    ) -> Option<NelPolicyKey> {
        let key = NelPolicyKey::new(network_anonymization_key.clone(), report_origin.clone());
        if let Some(policy) = self.policies.get(&key) {
            if self.clock.now() < policy.expires {
                return Some(key);
            }
        }

        let mut domain = origin_host(report_origin);
        let mut wildcard_policy = None;
        while wildcard_policy.is_none() && !domain.is_empty() {
            wildcard_policy = self.find_wildcard_policy(network_anonymization_key, &domain);
            domain = get_superdomain(&domain);
        }
        wildcard_policy
    }

    /// `FindWildcardPolicy`. Returns the key of the first unexpired wildcard
    /// policy of the domain, in key order. The C++ takes the first in pointer
    /// order, which is not defined.
    #[allow(clippy::mutable_key_type)]
    fn find_wildcard_policy(
        &self,
        network_anonymization_key: &NetworkAnonymizationKey,
        domain: &str,
    ) -> Option<NelPolicyKey> {
        debug_assert!(!domain.is_empty());
        let wildcard_key = WildcardNelPolicyKey::new(network_anonymization_key.clone(), domain);
        let keys = self.wildcard_policies.get(&wildcard_key)?;
        debug_assert!(!keys.is_empty());
        let now = self.clock.now();
        for key in keys {
            if let Some(policy) = self.policies.get(key) {
                if now < policy.expires {
                    return Some(key.clone());
                }
            }
        }
        None
    }

    /// `SampleAndReturnFraction`. Returns the fraction if the event is sampled.
    fn sample_and_return_fraction(&self, policy: &NelPolicy, success: bool) -> Option<f64> {
        let sampling_fraction = if success {
            policy.success_fraction
        } else {
            policy.failure_fraction
        };

        // Sampling fractions are often either 0.0 or 1.0, so in those cases we
        // can avoid having to call RandDouble().
        if sampling_fraction <= 0.0 {
            return None;
        }
        if sampling_fraction >= 1.0 {
            return Some(sampling_fraction);
        }

        if self.random.double() >= sampling_fraction {
            return None;
        }
        Some(sampling_fraction)
    }

    /// `DoOnHeader`. Runs once the policies are loaded.
    fn do_on_header(
        &mut self,
        network_anonymization_key: NetworkAnonymizationKey,
        origin: Origin,
        received_ip_address: IPAddress,
        value: String,
        header_received_time: Time,
    ) {
        debug_assert!(self.initialized);

        let mut policy = NelPolicy {
            key: NelPolicyKey::new(network_anonymization_key, origin),
            received_ip_address,
            last_used: header_received_time,
            ..NelPolicy::default()
        };

        if !parse_header(&value, self.clock.now(), &mut policy) {
            return;
        }

        // Disallow eTLDs from setting include_subdomains policies.
        if policy.include_subdomains {
            let deps = Url::default();
            let gurl = policy.key.origin.get_url(&deps);
            let registry = get_registry(
                &*self.graph,
                &gurl,
                UnknownRegistryFilter::IncludeUnknownRegistries,
                PrivateRegistryFilter::IncludePrivateRegistries,
            );
            if registry.unwrap_or("").is_empty() {
                return;
            }
        }

        // If a policy for this NelPolicyKey already existed, remove the old policy.
        if self.policies.contains_key(&policy.key) {
            let key = policy.key.clone();
            self.remove_policy(&key);
        }

        // A policy's `expires` field is set to a null time if the max_age was 0.
        // Having a max_age of 0 means that the policy should be removed, so return
        // here instead of continuing on to inserting the policy.
        if policy.expires.is_null() {
            return;
        }

        self.add_policy(policy);

        // Evict policies if the policy limit is exceeded.
        if self.policies.len() > MAX_POLICIES {
            self.remove_all_expired_policies();
            while self.policies.len() > MAX_POLICIES {
                self.evict_stalest_policy();
            }
        }
    }

    /// `DoOnRequest`. Runs once the policies are loaded.
    fn do_on_request(&mut self, details: RequestDetails, request_received_time: Time) {
        let Some(reporting_service) = self.reporting_service.clone() else {
            debug_assert!(false, "reporting service is not set");
            return;
        };
        debug_assert!(self.initialized);
        let mut details = details;

        if !self.respect_network_anonymization_key {
            details.network_anonymization_key = NetworkAnonymizationKey::default();
        }

        let deps = Url::default();
        let report_origin = Origin::create(&deps, &details.uri);
        let Some(policy_key) =
            self.find_policy_for_report(&details.network_anonymization_key, &report_origin)
        else {
            return;
        };

        self.mark_policy_used(&policy_key, request_received_time);
        let Some(policy) = self.policies.get(&policy_key).cloned() else {
            return;
        };

        let mut error_type = details.r#type;
        // It is expected for Reporting uploads to terminate with ERR_ABORTED, since
        // the ReportingUploader cancels them after receiving the response code and
        // headers.
        if details.reporting_upload_depth > 0 && error_type == ERR_ABORTED {
            // Still open (juliatuttle): Modify ReportingUploader to drain successful uploads
            // instead of aborting them, so NEL can properly report on aborted
            // requests.
            error_type = OK;
        }

        let (mut phase_string, mut type_string) = get_phase_and_type_from_net_error(error_type);

        if is_http_error_for_request(&details) {
            phase_string = APPLICATION_PHASE.to_owned();
            type_string = HTTP_ERROR_TYPE.to_owned();
        }

        // This check would go earlier, but the histogram bucket will be more
        // meaningful if it only includes reports that otherwise could have been
        // uploaded.
        if details.reporting_upload_depth > MAX_NESTED_REPORT_DEPTH {
            return;
        }

        // include_subdomains policies are only allowed to report on DNS resolution
        // errors, and cannot include information about the path or query of the
        // requested URL.
        if is_mismatching_subdomain_report(&policy, &report_origin) {
            if phase_string != DNS_PHASE {
                return;
            }
            details.uri = report_origin.get_url(&deps);
        }

        // If the server that handled the request is different than the server that
        // delivered the NEL policy (as determined by their IP address), then we
        // have to "downgrade" the NEL report, so that it only includes information
        // about DNS resolution. This also applies if any other address contacted
        // during the request differs from the policy's address, since the report
        // would otherwise reflect the behaviour of those addresses too.
        let server_ip_changed = (details.server_ip.is_valid()
            && details.server_ip != policy.received_ip_address)
            || details
                .other_server_ips
                .iter()
                .any(|ip| *ip != policy.received_ip_address);
        if phase_string != DNS_PHASE && server_ip_changed {
            phase_string = DNS_PHASE.to_owned();
            type_string = DNS_ADDRESS_CHANGED_TYPE.to_owned();
            details.elapsed_time = TimeDelta::ZERO;
            details.status_code = 0;
        }

        let success = error_type == OK && !is_http_error_for_request(&details);
        let Some(sampling_fraction) = self.sample_and_return_fraction(&policy, success) else {
            return;
        };

        // A null reporting source token is used since this report is not associated
        // with any particular document.
        let body = create_report_body(&phase_string, &type_string, sampling_fraction, &details);
        reporting_service.borrow_mut().queue_report(
            &details.uri,
            None,
            &details.network_anonymization_key,
            &details.user_agent,
            &policy.report_to,
            REPORT_TYPE,
            body,
            details.reporting_upload_depth,
            ReportingTargetType::Developer,
        );
    }

    /// `DoQueueSignedExchangeReport`. Runs once the policies are loaded.
    fn do_queue_signed_exchange_report(
        &mut self,
        details: SignedExchangeReportDetails,
        request_received_time: Time,
    ) {
        let Some(reporting_service) = self.reporting_service.clone() else {
            debug_assert!(false, "reporting service is not set");
            return;
        };

        let deps = Url::default();
        let report_origin = Origin::create(&deps, &details.outer_url);
        let Some(policy_key) =
            self.find_policy_for_report(&details.network_anonymization_key, &report_origin)
        else {
            self.record_signed_exchange_request_outcome(RequestOutcome::DiscardedNoOriginPolicy);
            return;
        };

        self.mark_policy_used(&policy_key, request_received_time);
        let Some(policy) = self.policies.get(&policy_key).cloned() else {
            self.record_signed_exchange_request_outcome(RequestOutcome::DiscardedNoOriginPolicy);
            return;
        };

        if is_mismatching_subdomain_report(&policy, &report_origin) {
            self.record_signed_exchange_request_outcome(
                RequestOutcome::DiscardedNonDnsSubdomainReport,
            );
            return;
        }
        // Don't send the report when the IP addresses of the server and the policy
        // don't match. This case is covered by OnRequest() while processing the HTTP
        // response.
        // This happens if the server has set the NEL policy previously, but doesn't
        // set the NEL policy for the signed exchange response, and the IP address
        // has changed due to DNS round robin.
        if details.server_ip_address != policy.received_ip_address {
            self.record_signed_exchange_request_outcome(RequestOutcome::DiscardedIpAddressMismatch);
            return;
        }
        let Some(sampling_fraction) = self.sample_and_return_fraction(&policy, details.success)
        else {
            self.record_signed_exchange_request_outcome(if details.success {
                RequestOutcome::DiscardedUnsampledSuccess
            } else {
                RequestOutcome::DiscardedUnsampledFailure
            });
            return;
        };

        // A null reporting source token is used since this report is not associated
        // with any particular document.
        let body = create_signed_exchange_report_body(&details, sampling_fraction);
        reporting_service.borrow_mut().queue_report(
            &details.outer_url,
            None,
            &details.network_anonymization_key,
            &details.user_agent,
            &policy.report_to,
            REPORT_TYPE,
            body,
            0,
            ReportingTargetType::Developer,
        );
        self.record_signed_exchange_request_outcome(RequestOutcome::Queued);
    }

    /// `DoRemoveAllBrowsingData`. Runs once the policies are loaded.
    fn do_remove_all_browsing_data(&mut self) {
        debug_assert!(self.initialized);
        if self.policies_are_persisted() {
            // Still open (chlily): Add a DeleteAllNelPolicies command to PersistentNelStore.
            if let Some(store) = &self.store {
                for policy in self.policies.values() {
                    store.delete_nel_policy(policy);
                }
                store.flush();
            }
        }

        self.wildcard_policies.clear();
        self.policies.clear();
    }

    /// `shut_down_`, which the C++ checks before it runs or backlogs a task.
    fn is_shut_down(&self) -> bool {
        self.shut_down
    }
}

/// `DoRemoveBrowsingData`. The filter runs with no borrow of the state held, so
/// that it may call back into the service. Its results are the same as in the
/// C++, which removes each policy whose origin the filter accepts.
fn do_remove_browsing_data<R: ReportingService>(
    inner: &RefCell<Inner<R>>,
    origin_filter: &dyn Fn(&Origin) -> bool,
) {
    let keys: Vec<NelPolicyKey> = {
        let state = inner.borrow();
        debug_assert!(state.initialized);
        state.policies.keys().cloned().collect()
    };
    let matching: Vec<NelPolicyKey> = keys
        .into_iter()
        .filter(|key| origin_filter(&key.origin))
        .collect();

    let mut state = inner.borrow_mut();
    for key in &matching {
        state.remove_policy(key);
    }
    if state.policies_are_persisted() {
        if let Some(store) = &state.store {
            store.flush();
        }
    }
}

/// `DoOrBacklogTask`. Runs `task` now, or after the policies have loaded.
fn do_or_backlog<R: ReportingService + 'static>(inner: &Rc<RefCell<Inner<R>>>, task: Task<R>) {
    if inner.borrow().is_shut_down() {
        return;
    }

    fetch_all_policies_from_store_if_necessary(inner);

    {
        let mut state = inner.borrow_mut();
        if !state.initialized {
            let backlog_size = state.task_backlog.len() + 1;
            state.task_backlog.push(task);
            // Sample with a 0.001 probability to reduce metrics overhead.
            if state.random.double() < 0.001 {
                state
                    .histograms
                    .record(TASK_BACKLOG_SIZE_HISTOGRAM, backlog_size as i64);
            }
            return;
        }
    }

    task(inner);
}

/// `ExecuteBacklog`. Runs the tasks that waited for the policies to load.
fn execute_backlog<R: ReportingService + 'static>(inner: &Rc<RefCell<Inner<R>>>) {
    if inner.borrow().is_shut_down() {
        return;
    }
    let tasks = std::mem::take(&mut inner.borrow_mut().task_backlog);
    for task in tasks {
        task(inner);
    }
}

/// `FetchAllPoliciesFromStoreIfNecessary`.
fn fetch_all_policies_from_store_if_necessary<R: ReportingService + 'static>(
    inner: &Rc<RefCell<Inner<R>>>,
) {
    let store = {
        let mut state = inner.borrow_mut();
        if !state.policies_are_persisted() || state.started_loading_policies {
            return;
        }
        state.started_loading_policies = true;
        state.store.clone()
    };
    if let Some(store) = store {
        fetch_all_policies_from_store(inner, &store);
    }
}

/// `FetchAllPoliciesFromStore`. The store calls back once the load completes,
/// whether it succeeds or not.
fn fetch_all_policies_from_store<R: ReportingService + 'static>(
    inner: &Rc<RefCell<Inner<R>>>,
    store: &Rc<dyn PersistentNelStore>,
) {
    debug_assert!(!inner.borrow().initialized);
    let weak: Weak<RefCell<Inner<R>>> = Rc::downgrade(inner);
    store.load_nel_policies(Box::new(move |loaded_policies| {
        if let Some(inner) = weak.upgrade() {
            on_policies_loaded(&inner, loaded_policies);
        }
    }));
}

/// `OnPoliciesLoaded`. The store may pass an empty vector after a failure, which
/// is not told apart from a load with no policies.
fn on_policies_loaded<R: ReportingService + 'static>(
    inner: &Rc<RefCell<Inner<R>>>,
    loaded_policies: Vec<NelPolicy>,
) {
    {
        let mut state = inner.borrow_mut();
        debug_assert!(state.policies_are_persisted());
        debug_assert!(!state.initialized);

        // Still open (chlily): Toss any expired policies we encounter.
        for policy in loaded_policies {
            if !state.policies.contains_key(&policy.key) {
                state.add_policy(policy);
            }
        }
        state.initialized = true;
    }
    execute_backlog(inner);
}

/// `NetworkErrorLoggingServiceImpl`. Its state is shared, so that the store can
/// call back into it.
struct NetworkErrorLoggingServiceImpl<R: ReportingService + 'static> {
    inner: Rc<RefCell<Inner<R>>>,
}

impl<R: ReportingService + 'static> NetworkErrorLoggingService
    for NetworkErrorLoggingServiceImpl<R>
{
    type Reporting = R;

    fn on_header(
        &self,
        network_anonymization_key: &NetworkAnonymizationKey,
        origin: &Origin,
        received_ip_address: &IPAddress,
        value: &str,
    ) {
        // NEL is only available to secure origins, so don't permit insecure origins
        // to set policies.
        let deps = Url::default();
        if !origin.get_url(&deps).scheme_is_cryptographic() {
            return;
        }

        let (header_received_time, key) = {
            let state = self.inner.borrow();
            let key = if state.respect_network_anonymization_key {
                network_anonymization_key.clone()
            } else {
                NetworkAnonymizationKey::default()
            };
            (state.clock.now(), key)
        };
        let origin = origin.clone();
        let received_ip_address = *received_ip_address;
        let value = value.to_owned();
        do_or_backlog(
            &self.inner,
            Box::new(move |inner: &RefCell<Inner<R>>| {
                inner.borrow_mut().do_on_header(
                    key,
                    origin,
                    received_ip_address,
                    value,
                    header_received_time,
                );
            }),
        );
    }

    fn on_request(&self, mut details: RequestDetails) {
        // This method is only called on secure requests.
        debug_assert!(details.uri.scheme_is_cryptographic());

        let (request_received_time, respect) = {
            let state = self.inner.borrow();
            if state.reporting_service.is_none() {
                return;
            }
            (state.clock.now(), state.respect_network_anonymization_key)
        };

        if !respect {
            details.network_anonymization_key = NetworkAnonymizationKey::default();
        }

        do_or_backlog(
            &self.inner,
            Box::new(move |inner: &RefCell<Inner<R>>| {
                inner
                    .borrow_mut()
                    .do_on_request(details, request_received_time);
            }),
        );
    }

    fn queue_signed_exchange_report(&self, mut details: SignedExchangeReportDetails) {
        let (request_received_time, respect) = {
            let state = self.inner.borrow();
            if state.reporting_service.is_none() {
                state.record_signed_exchange_request_outcome(
                    RequestOutcome::DiscardedNoReportingService,
                );
                return;
            }
            if !details.outer_url.scheme_is_cryptographic() {
                state.record_signed_exchange_request_outcome(
                    RequestOutcome::DiscardedInsecureOrigin,
                );
                return;
            }
            (state.clock.now(), state.respect_network_anonymization_key)
        };

        if !respect {
            details.network_anonymization_key = NetworkAnonymizationKey::default();
        }

        do_or_backlog(
            &self.inner,
            Box::new(move |inner: &RefCell<Inner<R>>| {
                inner
                    .borrow_mut()
                    .do_queue_signed_exchange_report(details, request_received_time);
            }),
        );
    }

    fn remove_browsing_data(&self, origin_filter: Rc<dyn Fn(&Origin) -> bool>) {
        do_or_backlog(
            &self.inner,
            Box::new(move |inner: &RefCell<Inner<R>>| {
                do_remove_browsing_data(inner, origin_filter.as_ref());
            }),
        );
    }

    fn remove_all_browsing_data(&self) {
        do_or_backlog(
            &self.inner,
            Box::new(|inner: &RefCell<Inner<R>>| {
                inner.borrow_mut().do_remove_all_browsing_data();
            }),
        );
    }

    fn set_reporting_service(&self, reporting_service: Rc<RefCell<R>>) {
        let mut state = self.inner.borrow_mut();
        debug_assert!(state.reporting_service.is_none());
        state.reporting_service = Some(reporting_service);
    }

    fn on_shutdown(&self) {
        let mut state = self.inner.borrow_mut();
        state.shut_down = true;
        state.reporting_service = None;
    }

    fn set_clock_for_testing(&self, clock: Rc<dyn Clock>) {
        self.inner.borrow_mut().clock = clock;
    }

    fn status_as_value(&self) -> Value {
        let state = self.inner.borrow();
        let mut policy_list: List = Vec::new();
        // We wanted sorted (or at least reproducible) output; luckily, policies_ is
        // a std::map, and therefore already sorted.
        for (key, policy) in &state.policies {
            let mut policy_dict = Dict::new();
            policy_dict.insert(
                "NetworkAnonymizationKey".to_owned(),
                Value::from(key.network_anonymization_key.to_debug_string()),
            );
            policy_dict.insert(
                "origin".to_owned(),
                Value::from(String::from_utf8_lossy(&key.origin.serialize()).into_owned()),
            );
            policy_dict.insert(
                "includeSubdomains".to_owned(),
                Value::from(policy.include_subdomains),
            );
            policy_dict.insert(
                "reportTo".to_owned(),
                Value::from(policy.report_to.as_str()),
            );
            policy_dict.insert(
                "expires".to_owned(),
                Value::from(NetLog::time_to_string(policy.expires)),
            );
            policy_dict.insert(
                "successFraction".to_owned(),
                Value::from(policy.success_fraction),
            );
            policy_dict.insert(
                "failureFraction".to_owned(),
                Value::from(policy.failure_fraction),
            );
            policy_list.push(Value::from(policy_dict));
        }
        let mut dict = Dict::new();
        dict.insert("originPolicies".to_owned(), Value::from(policy_list));
        Value::from(dict)
    }

    fn get_policy_keys_for_testing(&self) -> BTreeSet<NelPolicyKey> {
        self.inner.borrow().policies.keys().cloned().collect()
    }

    fn get_persistent_nel_store_for_testing(&self) -> Option<Rc<dyn PersistentNelStore>> {
        self.inner.borrow().store.clone()
    }

    fn get_reporting_service_for_testing(&self) -> Option<Rc<RefCell<R>>> {
        self.inner.borrow().reporting_service.clone()
    }

    fn load_policies_for_testing(&self, policies: Vec<NelPolicy>) {
        self.inner.borrow_mut().started_loading_policies = true;
        on_policies_loaded(&self.inner, policies);
    }
}

/// `GetPhaseAndTypeFromNetError`. Returns the phase and the type of an error.
fn get_phase_and_type_from_net_error(error: Error) -> (String, String) {
    for (table_error, phase, type_name) in ERROR_TYPES {
        if *table_error == error {
            return ((*phase).to_owned(), (*type_name).to_owned());
        }
    }
    let phase = if is_certificate_error(error) {
        CONNECTION_PHASE
    } else {
        APPLICATION_PHASE
    };
    (phase.to_owned(), "unknown".to_owned())
}

/// `IsHttpError`, for the request details.
fn is_http_error_for_request(request: &RequestDetails) -> bool {
    request.status_code >= 400 && request.status_code < 600
}

/// `ParseHeader`. Returns whether the JSON value was parsed as a valid header
/// that either sets a NEL policy (max age > 0) or removes an existing one (max
/// age == 0). The fields of `policy_out` are set only when it returns true.
fn parse_header(json_value: &str, now: Time, policy_out: &mut NelPolicy) -> bool {
    // JSON is malformed (too large, syntax error, not a dictionary).
    if json_value.len() > MAX_JSON_SIZE {
        return false;
    }

    let Some(value) = Value::from_json(json_value) else {
        return false;
    };
    // The reader fails when the nesting reaches the maximum depth.
    if container_depth(&value) >= MAX_JSON_DEPTH {
        return false;
    }

    let Some(dict) = value.as_dict() else {
        return false;
    };

    // Max-Age property is missing or malformed.
    let max_age_sec = dict.get(MAX_AGE_KEY).and_then(|v| v.as_int()).unwrap_or(-1);
    if max_age_sec < 0 {
        return false;
    }

    // Report-To property is missing or malformed.
    let mut report_to = String::new();
    if max_age_sec > 0 {
        let Some(maybe_report_to) = dict.get(REPORT_TO_KEY).and_then(|v| v.as_str()) else {
            return false;
        };
        report_to = maybe_report_to.to_owned();
    }

    // include_subdomains is optional and defaults to false, so it's okay if
    // GetBoolean fails.
    let include_subdomains = dict
        .get(INCLUDE_SUBDOMAINS_KEY)
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    // Still open (chlily): According to the spec we should restrict these sampling
    // fractions to [0.0, 1.0].
    // success_fraction is optional and defaults to 0.0, so it's okay if
    // GetDouble fails.
    let success_fraction = dict
        .get(SUCCESS_FRACTION_KEY)
        .and_then(|v| v.as_double())
        .unwrap_or(0.0);

    // failure_fraction is optional and defaults to 1.0, so it's okay if
    // GetDouble fails.
    let failure_fraction = dict
        .get(FAILURE_FRACTION_KEY)
        .and_then(|v| v.as_double())
        .unwrap_or(1.0);

    policy_out.report_to = report_to;
    policy_out.include_subdomains = include_subdomains;
    policy_out.success_fraction = success_fraction;
    policy_out.failure_fraction = failure_fraction;
    policy_out.expires = if max_age_sec > 0 {
        now + TimeDelta::from_secs(i64::from(max_age_sec))
    } else {
        Time::default()
    };
    true
}

/// The nesting depth of the dictionaries and lists of a JSON value, where a
/// value with no containers has depth 0 and `{}` has depth 1.
fn container_depth(value: &Value) -> usize {
    match value {
        Value::List(list) => 1 + list.iter().map(container_depth).max().unwrap_or(0),
        Value::Dict(dict) => 1 + dict.values().map(container_depth).max().unwrap_or(0),
        _ => 0,
    }
}

/// `IsMismatchingSubdomainReport`.
fn is_mismatching_subdomain_report(policy: &NelPolicy, report_origin: &Origin) -> bool {
    policy.include_subdomains && policy.key.origin != *report_origin
}

/// `CreateReportBody`.
fn create_report_body(
    phase: &str,
    type_name: &str,
    sampling_fraction: f64,
    details: &RequestDetails,
) -> Dict {
    let mut body = Dict::new();
    body.insert(
        REFERRER_KEY.to_owned(),
        Value::from(spec_string(&details.referrer)),
    );
    body.insert(
        SAMPLING_FRACTION_KEY.to_owned(),
        Value::from(sampling_fraction),
    );
    body.insert(
        SERVER_IP_KEY.to_owned(),
        Value::from(details.server_ip.to_string()),
    );
    body.insert(
        PROTOCOL_KEY.to_owned(),
        Value::from(details.protocol.as_str()),
    );
    body.insert(METHOD_KEY.to_owned(), Value::from(details.method.as_str()));
    body.insert(STATUS_CODE_KEY.to_owned(), Value::from(details.status_code));
    body.insert(
        ELAPSED_TIME_KEY.to_owned(),
        Value::from(elapsed_millis_i32(details.elapsed_time)),
    );
    body.insert(PHASE_KEY.to_owned(), Value::from(phase));
    body.insert(TYPE_KEY.to_owned(), Value::from(type_name));
    body
}

/// `CreateSignedExchangeReportBody`.
fn create_signed_exchange_report_body(
    details: &SignedExchangeReportDetails,
    sampling_fraction: f64,
) -> Dict {
    let deps = Url::default();
    let mut body = Dict::new();
    body.insert(
        PHASE_KEY.to_owned(),
        Value::from(SIGNED_EXCHANGE_PHASE_VALUE),
    );
    body.insert(TYPE_KEY.to_owned(), Value::from(details.r#type.as_str()));
    body.insert(
        SAMPLING_FRACTION_KEY.to_owned(),
        Value::from(sampling_fraction),
    );
    body.insert(
        REFERRER_KEY.to_owned(),
        Value::from(details.referrer.as_str()),
    );
    body.insert(
        SERVER_IP_KEY.to_owned(),
        Value::from(details.server_ip_address.to_string()),
    );
    body.insert(
        PROTOCOL_KEY.to_owned(),
        Value::from(details.protocol.as_str()),
    );
    body.insert(METHOD_KEY.to_owned(), Value::from(details.method.as_str()));
    body.insert(STATUS_CODE_KEY.to_owned(), Value::from(details.status_code));
    body.insert(
        ELAPSED_TIME_KEY.to_owned(),
        Value::from(elapsed_millis_i32(details.elapsed_time)),
    );

    // Strip username, password, and ref fragment from the URLs in the body,
    // matching what ReportingService::QueueReport() does for the top-level URL.
    let mut sxg_body = Dict::new();
    sxg_body.insert(
        OUTER_URL_KEY.to_owned(),
        Value::from(spec_string(&details.outer_url.get_as_referrer(&deps))),
    );
    if details.inner_url.is_valid() {
        sxg_body.insert(
            INNER_URL_KEY.to_owned(),
            Value::from(spec_string(&details.inner_url.get_as_referrer(&deps))),
        );
    }

    let mut cert_url_list: List = Vec::new();
    if details.cert_url.is_valid() {
        cert_url_list.push(Value::from(spec_string(
            &details.cert_url.get_as_referrer(&deps),
        )));
    }
    sxg_body.insert(CERT_URL_KEY.to_owned(), Value::from(cert_url_list));
    body.insert(SIGNED_EXCHANGE_BODY_KEY.to_owned(), Value::from(sxg_body));

    body
}

/// `static_cast<int>(elapsed_time.InMilliseconds())`. The C++ cast wraps.
fn elapsed_millis_i32(elapsed_time: TimeDelta) -> i32 {
    elapsed_time.in_millis() as i32
}

/// The host of an origin, as a string. Hosts are ASCII.
fn origin_host(origin: &Origin) -> String {
    String::from_utf8_lossy(origin.host()).into_owned()
}

/// The spec of a URL, as a string. Specs are ASCII.
fn spec_string(url: &GURL) -> String {
    String::from_utf8_lossy(url.spec()).into_owned()
}
