// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/browser/db/v5_get_hash_protocol_manager.{h,cc}`.
//!
//! The manager formats SearchHashes requests, sends them, and handles the
//! responses. It keeps the backoff state and the in-flight lookups.
//!
//! The network is a trait, [`V5GetHashLoader`], because `SimpleURLLoader` and
//! `SharedURLLoaderFactory` are not usable from this crate yet. The owner of the
//! manager starts a request with [`V5GetHashLoader::start`] and reports the
//! outcome with [`V5GetHashProtocolManager::on_url_loader_complete`]. The C++
//! callback is bound to a `WeakPtr` of the manager; here the owner delivers the
//! outcome by loader id instead.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeTicks};
use chromium_proto::components::safe_browsing::core::common::proto::safebrowsingv5::{
    FullHash, FullHash_FullHashDetail, SearchHashesRequest, SearchHashesResponse, ThreatAttribute,
    ThreatType,
};
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_prefs_s2::threat_enums::SbThreatType;
use components_safe_browsing_s1::sb_protocol_config::SbProtocolConfig;
use components_safe_browsing_s2::utils::record_http_response_or_error_code;
use components_safe_browsing_s4::sb_protocol_manager_util::{
    FullHashStr, SbProtocolManagerUtil, SbThreatType as SetThreatType, SbThreatTypeSet,
};
use components_safe_browsing_s4::util::{ClientCallbackType, ThreatMetadata};
use net_base_s3::backoff_entry::{BackoffEntry, Policy};
use net_http_s1::http_request_headers::HttpRequestHeaders;
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

use crate::v5_search_hashes_cache::V5SearchHashesCache;
use crate::v5_search_hashes_util::{
    self as v5_search_hashes_util, ParseFailure, ParseResultSuccess,
};

/// `kV5GetHashBackoffPolicy`: starts at 30 minutes, doubles, jitters by up to
/// half, and is capped at 24 hours. Entries never expire.
pub static V5_GET_HASH_BACKOFF_POLICY: Policy = Policy {
    num_errors_to_ignore: 0,
    initial_delay_ms: 30 * 60 * 1000,
    multiply_factor: 2.0,
    jitter_factor: 0.5,
    maximum_backoff_ms: 24 * 60 * 60 * 1000,
    entry_lifetime_ms: -1,
    always_use_initial_delay: false,
};

/// The id of a request started through [`V5GetHashLoader::start`].
pub type V5GetHashLoaderId = u64;

/// Callback when GetFullHashes completes. Receives the most severe threat type
/// and its metadata.
pub type FullHashCallback = Box<dyn FnOnce(SbThreatType, &ThreatMetadata)>;

/// A GET request that the manager asks the loader to send.
#[derive(Clone, Debug, PartialEq)]
pub struct V5GetHashLoaderRequest {
    /// The full URL, from `GetResourceUrl`.
    pub url: GURL,
    /// The HTTP method. Always "GET".
    pub method: &'static str,
    /// `net::LOAD_DISABLE_CACHE`: the response is not read from or written to
    /// the HTTP cache.
    pub disable_cache: bool,
    /// `CredentialsMode::kOmit`: no cookies are sent.
    pub omit_credentials: bool,
    /// The request headers. The User-Agent is set by the manager.
    pub headers: HttpRequestHeaders,
}

/// The outcome of a loader request, as the `SimpleURLLoader` reports it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct V5GetHashLoaderOutcome {
    /// The network error code, or 0 on success.
    pub net_error: i32,
    /// The HTTP status code, or 0 when there are no response headers.
    pub response_code: i32,
    /// The response body. `None` when the body was not received.
    pub response_body: Option<Vec<u8>>,
}

/// Sends the requests of [`V5GetHashProtocolManager`]. This stands for
/// `SimpleURLLoader` on a `SharedURLLoaderFactory`.
pub trait V5GetHashLoader {
    /// Starts `request`. The owner later reports the outcome with
    /// [`V5GetHashProtocolManager::on_url_loader_complete`].
    fn start(&mut self, id: V5GetHashLoaderId, request: V5GetHashLoaderRequest);

    /// Aborts the request with `id`. The owner does not report an outcome for
    /// it afterwards. C++ destroys the `SimpleURLLoader` instead.
    fn cancel(&mut self, id: V5GetHashLoaderId);
}

/// Interface for surfacing events in `chrome://safe-browsing`.
pub trait WebUIDelegate {
    /// Returns true if there is an active `chrome://safe-browsing` listener.
    fn has_listener(&self) -> bool;

    /// Adds a completed V5 get-hash network check to WebUI.
    fn add_to_v5_get_hash_lookups(&self, lookup: V5GetHashLookup);
}

/// The environment that the manager reads and records to. In C++ these are
/// globals (UMA, the clock, the Safe Browsing URL and the API key).
#[derive(Clone)]
pub struct V5GetHashEnvironment {
    /// The clock for the request duration and the backoff.
    pub clock: Rc<dyn Clock>,
    /// The histograms that the manager records to.
    pub histograms: Histograms,
    /// `GetSbV5UrlPrefix()`.
    pub sb_v5_url_prefix: String,
    /// `google_apis::GetAPIKey()`. An empty key adds no `key` parameter.
    pub api_key: String,
}

/// Outcome of a GetHash request, for logging. The numeric values are persisted
/// in UMA, and must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum OperationOutcome {
    Success = 0,
    NetworkError = 1,
    HttpError = 2,
    ParseError = 3,
    BackoffError = 4,
    LocalCacheHit = 5,
    RetriableError = 6,
}

impl OperationOutcome {
    /// `kMaxValue`.
    pub const MAX_VALUE: OperationOutcome = OperationOutcome::RetriableError;
}

/// Holds the threat type and metadata for a full hash match.
#[derive(Clone, Debug, PartialEq)]
pub struct ThreatTypeAndMetadata {
    /// The type of threat identified.
    pub threat_type: SbThreatType,
    /// Metadata associated with the threat.
    pub metadata: ThreatMetadata,
}

impl ThreatTypeAndMetadata {
    /// Creates the value from its two parts.
    pub fn new(threat_type: SbThreatType, metadata: ThreatMetadata) -> Self {
        Self {
            threat_type,
            metadata,
        }
    }
}

/// Context of the check that triggered a GetFullHashes request. It is shown on
/// `chrome://safe-browsing`.
#[derive(Clone, Debug, PartialEq)]
pub struct CheckContext {
    /// The URLs that are being checked. Empty for non-URL checks.
    pub urls: Vec<GURL>,
    /// The type of check being performed.
    pub check_type: ClientCallbackType,
}

impl Default for CheckContext {
    fn default() -> Self {
        Self {
            urls: Vec::new(),
            check_type: ClientCallbackType::CheckOther,
        }
    }
}

/// Information about one completed V5 get-hash network check. It is shown on
/// `chrome://safe-browsing`.
#[derive(Clone, Debug, PartialEq)]
pub struct V5GetHashLookup {
    /// URLs associated with the check.
    pub urls: Vec<GURL>,
    /// The type of check performed.
    pub check_type: ClientCallbackType,
    /// Threat types matched in the local database that triggered this check.
    pub local_threat_types: SbThreatTypeSet,
    /// The SearchHashesRequest sent over the network.
    pub request_proto: SearchHashesRequest,
    /// HTTP status code of the response, or 0 on network error.
    pub response_code: i32,
    /// Network error code, or 0 if successful.
    pub net_error: i32,
    /// The response, if it was parsed.
    pub response_proto: Option<SearchHashesResponse>,
    /// The most severe threat type, from the response and the cache.
    pub severest_threat_type: SbThreatType,
    /// Metadata associated with the severest threat type.
    pub metadata: ThreatMetadata,
}

impl Default for V5GetHashLookup {
    fn default() -> Self {
        Self {
            urls: Vec::new(),
            check_type: ClientCallbackType::CheckOther,
            local_threat_types: SbThreatTypeSet::new(),
            request_proto: SearchHashesRequest::default(),
            response_code: 0,
            net_error: 0,
            response_proto: None,
            severest_threat_type: SbThreatType::Safe,
            metadata: ThreatMetadata::default(),
        }
    }
}

/// A lookup whose network request is in flight.
struct PendingLookup {
    full_hash_to_threat_types: BTreeMap<FullHashStr, Vec<SbThreatType>>,
    request: SearchHashesRequest,
    requested_prefixes: Vec<Vec<u8>>,
    cached_full_hashes: Vec<FullHash>,
    callback: FullHashCallback,
    request_start_time: TimeTicks,
    check_context: Option<CheckContext>,
}

/// Implements the V5 SearchHashes protocol: it reads the cache, applies the
/// backoff, sends the request, and checks the response.
pub struct V5GetHashProtocolManager {
    /// The in-flight lookups, by loader id. The loaders are owned by `loader`.
    pending: BTreeMap<V5GetHashLoaderId, PendingLookup>,
    next_loader_id: V5GetHashLoaderId,
    loader: Box<dyn V5GetHashLoader>,
    /// The config of the client that makes the requests.
    config: SbProtocolConfig,
    /// The shared cache of full hashes. `None` in C++ is a null pointer.
    cache: Option<Rc<RefCell<V5SearchHashesCache>>>,
    /// Enforces the exponential backoff on requests.
    backoff_entry: BackoffEntry<'static>,
    /// The delegate that surfaces lookups in `chrome://safe-browsing`.
    webui_delegate: Option<Rc<dyn WebUIDelegate>>,
    /// Number of GetHash attempts skipped due to backoff in the current window.
    num_requests_skipped_for_backoff: usize,
    clock: Rc<dyn Clock>,
    histograms: Histograms,
    sb_v5_url_prefix: String,
    api_key: String,
}

/// The same threat type as the `SbThreatType` that `SbThreatTypeSet` uses. The
/// two enums are separate types with the same values.
fn to_set_threat_type(threat_type: SbThreatType) -> SetThreatType {
    match threat_type {
        SbThreatType::Unused => SetThreatType::Unused,
        SbThreatType::Safe => SetThreatType::Safe,
        SbThreatType::UrlPhishing => SetThreatType::UrlPhishing,
        SbThreatType::UrlMalware => SetThreatType::UrlMalware,
        SbThreatType::UrlUnwanted => SetThreatType::UrlUnwanted,
        SbThreatType::UrlBinaryMalware => SetThreatType::UrlBinaryMalware,
        SbThreatType::UrlClientSidePhishing => SetThreatType::UrlClientSidePhishing,
        SbThreatType::Extension => SetThreatType::Extension,
        SbThreatType::DeprecatedUrlClientSideMalware => {
            SetThreatType::DeprecatedUrlClientSideMalware
        }
        SbThreatType::ApiAbuse => SetThreatType::ApiAbuse,
        SbThreatType::SubresourceFilter => SetThreatType::SubresourceFilter,
        SbThreatType::CsdAllowlist => SetThreatType::CsdAllowlist,
        SbThreatType::DeprecatedUrlPasswordProtectionPhishing => {
            SetThreatType::DeprecatedUrlPasswordProtectionPhishing
        }
        SbThreatType::SavedPasswordReuse => SetThreatType::SavedPasswordReuse,
        SbThreatType::SignedInSyncPasswordReuse => SetThreatType::SignedInSyncPasswordReuse,
        SbThreatType::SignedInNonSyncPasswordReuse => SetThreatType::SignedInNonSyncPasswordReuse,
        SbThreatType::DeprecatedBlockedAdRedirect => SetThreatType::DeprecatedBlockedAdRedirect,
        SbThreatType::AdSample => SetThreatType::AdSample,
        SbThreatType::DeprecatedBlockedAdPopup => SetThreatType::DeprecatedBlockedAdPopup,
        SbThreatType::SuspiciousSite => SetThreatType::SuspiciousSite,
        SbThreatType::EnterprisePasswordReuse => SetThreatType::EnterprisePasswordReuse,
        SbThreatType::Billing => SetThreatType::Billing,
        SbThreatType::ApkDownload => SetThreatType::ApkDownload,
        SbThreatType::HighConfidenceAllowlist => SetThreatType::HighConfidenceAllowlist,
        SbThreatType::ManagedPolicyWarn => SetThreatType::ManagedPolicyWarn,
        SbThreatType::ManagedPolicyBlock => SetThreatType::ManagedPolicyBlock,
        SbThreatType::CsdDownloadAllowlist => SetThreatType::CsdDownloadAllowlist,
        SbThreatType::WarnableSuspiciousSite => SetThreatType::WarnableSuspiciousSite,
    }
}

fn record_both(histograms: &Histograms, v5_name: &str, sb_name: &str, sample: i64) {
    histograms.record(v5_name, sample);
    histograms.record(sb_name, sample);
}

fn count_sample(count: usize) -> i64 {
    i64::try_from(count).unwrap_or(i64::MAX)
}

/// `RecordNumRequestsSkippedDuringBackoff`.
fn record_num_requests_skipped_during_backoff(histograms: &Histograms, count: usize) {
    histograms.record(
        "SafeBrowsing.V5GetHash.NumRequestsSkippedDuringBackoff",
        count_sample(count),
    );
    histograms.record(
        "SafeBrowsing.SBGetHash.Result.BackoffErrorCount",
        count_sample(count),
    );
}

/// `IsHashDetailRelevantForLocalChecks`. Linux and ChromeOS: the iOS rule that
/// rejects every canary detail is not applied.
pub(crate) fn is_hash_detail_relevant_for_local_checks(detail: &FullHash_FullHashDetail) -> bool {
    let has_canary = detail.attributes.contains(&ThreatAttribute::CANARY);
    let has_frame_only = detail.attributes.contains(&ThreatAttribute::FRAME_ONLY);
    if has_canary && has_frame_only {
        return false;
    }
    match detail.threat_type {
        ThreatType::SOCIAL_ENGINEERING
        | ThreatType::ABUSIVE_EXPERIENCE_VIOLATION
        | ThreatType::BETTER_ADS_VIOLATION => true,
        ThreatType::MALWARE
        | ThreatType::POTENTIALLY_HARMFUL_APPLICATION
        | ThreatType::MALICIOUS_BINARY
        | ThreatType::UNWANTED_SOFTWARE
        | ThreatType::TRICK_TO_BILL
        | ThreatType::NOTIFICATION_ABUSE => !has_canary,
        // THREAT_TYPE_UNSPECIFIED, SUBRESOURCE_FILTER and unknown values.
        _ => false,
    }
}

impl V5GetHashProtocolManager {
    /// Constructs a manager that sends its requests through `loader`.
    ///
    /// - `loader`: sends the requests (the `url_loader_factory` of C++).
    /// - `config`: the protocol configuration, used for the User-Agent.
    /// - `cache`: the shared cache of full hashes, or `None`.
    /// - `webui_delegate`: surfaces the lookups in WebUI, or `None`.
    /// - `environment`: the clock, histograms, URL prefix and API key.
    pub fn new(
        loader: Box<dyn V5GetHashLoader>,
        config: SbProtocolConfig,
        cache: Option<Rc<RefCell<V5SearchHashesCache>>>,
        webui_delegate: Option<Rc<dyn WebUIDelegate>>,
        environment: V5GetHashEnvironment,
    ) -> Self {
        let backoff_entry =
            BackoffEntry::with_shared_clock(&V5_GET_HASH_BACKOFF_POLICY, environment.clock.clone());
        Self {
            pending: BTreeMap::new(),
            next_loader_id: 0,
            loader,
            config,
            cache,
            backoff_entry,
            webui_delegate,
            num_requests_skipped_for_backoff: 0,
            clock: environment.clock,
            histograms: environment.histograms,
            sb_v5_url_prefix: environment.sb_v5_url_prefix,
            api_key: environment.api_key,
        }
    }

    /// Returns true if a WebUI delegate is attached and has an active listener
    /// on `chrome://safe-browsing`.
    pub fn has_webui_listener(&self) -> bool {
        self.webui_delegate
            .as_ref()
            .is_some_and(|delegate| delegate.has_listener())
    }

    /// Retrieves the full hashes for a set of prefixes, and runs `callback`
    /// with the most severe threat when the check completes. It runs before
    /// this returns when the cache answers or the backoff rejects the request.
    /// Otherwise it runs later, from [`Self::on_url_loader_complete`].
    ///
    /// `full_hash_to_threat_types` maps each full hash to the threat types that
    /// it is checked against. `check_context` is only used for WebUI logging.
    ///
    /// # Panics
    ///
    /// Panics if `full_hash_to_threat_types` is empty (C++ `CHECK`).
    pub fn get_full_hashes(
        &mut self,
        full_hash_to_threat_types: BTreeMap<FullHashStr, Vec<SbThreatType>>,
        callback: FullHashCallback,
        check_context: Option<CheckContext>,
    ) {
        assert!(!full_hash_to_threat_types.is_empty());
        let mut unique_attempt_threat_types = BTreeSet::new();
        for threat_types in full_hash_to_threat_types.values() {
            unique_attempt_threat_types.extend(threat_types.iter().copied());
        }
        for &threat_type in &unique_attempt_threat_types {
            record_both(
                &self.histograms,
                "SafeBrowsing.V5GetHash.AttemptThreatType",
                "SafeBrowsing.SBGetHash.AttemptThreatType",
                threat_type as i64,
            );
        }

        let unique_prefixes: BTreeSet<Vec<u8>> = full_hash_to_threat_types
            .keys()
            .map(|full_hash| SbProtocolManagerUtil::get_hash_prefix(full_hash))
            .collect();
        let mut hash_prefixes_to_request: Vec<Vec<u8>> = Vec::new();
        let mut cached_full_hashes: Vec<FullHash> = Vec::new();
        {
            let cache = self.cache.as_ref().map(|cache| cache.borrow());
            v5_search_hashes_util::search_cache(
                cache.as_deref(),
                &unique_prefixes,
                &mut hash_prefixes_to_request,
                &mut cached_full_hashes,
            );
        }
        let cache_hit_all = hash_prefixes_to_request.is_empty();
        record_both(
            &self.histograms,
            "SafeBrowsing.V5GetHash.CacheHitAllPrefixes",
            "SafeBrowsing.SBGetHash.CacheHitAllPrefixes",
            i64::from(cache_hit_all),
        );

        if cache_hit_all {
            let result = self.determine_most_severe_threat_for_local_checks(
                &cached_full_hashes,
                &full_hash_to_threat_types,
            );
            self.complete_lookup(
                callback,
                OperationOutcome::LocalCacheHit,
                result.threat_type,
                &result.metadata,
            );
            return;
        }

        if self.backoff_entry.should_reject_request() {
            self.num_requests_skipped_for_backoff += 1;
            self.complete_lookup(
                callback,
                OperationOutcome::BackoffError,
                SbThreatType::Safe,
                &ThreatMetadata::default(),
            );
            return;
        }

        record_both(
            &self.histograms,
            "SafeBrowsing.V5GetHash.Request.CountOfPrefixes",
            "SafeBrowsing.SBGetHash.Request.CountOfPrefixes",
            count_sample(hash_prefixes_to_request.len()),
        );
        let requested_prefixes: BTreeSet<Vec<u8>> =
            hash_prefixes_to_request.iter().cloned().collect();
        let mut unique_network_threat_types = BTreeSet::new();
        for (full_hash, threat_types) in &full_hash_to_threat_types {
            if requested_prefixes.contains(&SbProtocolManagerUtil::get_hash_prefix(full_hash)) {
                unique_network_threat_types.extend(threat_types.iter().copied());
            }
        }
        for &threat_type in &unique_network_threat_types {
            record_both(
                &self.histograms,
                "SafeBrowsing.V5GetHash.Network.RequestThreatType",
                "SafeBrowsing.SBGetHash.Network.RequestThreatType",
                threat_type as i64,
            );
        }

        let mut request = SearchHashesRequest::default();
        for prefix in &hash_prefixes_to_request {
            request.hash_prefixes.push(prefix.clone());
        }
        let url = gurl(&v5_search_hashes_util::get_resource_url(
            &request,
            &self.sb_v5_url_prefix,
            &self.api_key,
        ));
        let mut headers = HttpRequestHeaders::new();
        SbProtocolManagerUtil::set_v5_user_agent_header(&mut headers, &self.config);
        let loader_request = V5GetHashLoaderRequest {
            url,
            method: "GET",
            disable_cache: true,
            omit_credentials: true,
            headers,
        };

        let id = self.next_loader_id;
        self.next_loader_id += 1;
        let request_start_time = self.clock.now_ticks();
        self.pending.insert(
            id,
            PendingLookup {
                full_hash_to_threat_types,
                request,
                requested_prefixes: hash_prefixes_to_request,
                cached_full_hashes,
                callback,
                request_start_time,
                check_context,
            },
        );
        self.loader.start(id, loader_request);
    }

    /// Runs when the loader with `id` has finished. This is the
    /// `OnURLLoaderComplete` of C++. A `loader_id` that is not in flight is
    /// ignored: after [`KeyedService::shutdown`], the loader was cancelled, and
    /// its outcome is dropped.
    pub fn on_url_loader_complete(
        &mut self,
        loader_id: V5GetHashLoaderId,
        outcome: V5GetHashLoaderOutcome,
    ) {
        let Some(pending) = self.pending.remove(&loader_id) else {
            return;
        };
        let request_duration = self.clock.now_ticks() - pending.request_start_time;
        record_both(
            &self.histograms,
            "SafeBrowsing.V5GetHash.Network.Time",
            "SafeBrowsing.SBGetHash.Network.Time",
            request_duration.in_millis(),
        );
        let net_error = outcome.net_error;
        let response_code = outcome.response_code;
        record_http_response_or_error_code(
            &self.histograms,
            "SafeBrowsing.V5GetHash.Network.Result",
            net_error,
            response_code,
        );
        record_http_response_or_error_code(
            &self.histograms,
            "SafeBrowsing.SBGetHash.Network.Result",
            net_error,
            response_code,
        );

        let body = outcome.response_body.unwrap_or_default();
        let parsed = match self.parse_response_and_update_backoff(
            net_error,
            response_code,
            &body,
            &pending.requested_prefixes,
        ) {
            Ok(parsed) => parsed,
            Err(outcome) => {
                self.maybe_log_lookup_to_webui(
                    false,
                    pending.check_context,
                    &pending.full_hash_to_threat_types,
                    &pending.request,
                    response_code,
                    net_error,
                    None,
                    None,
                );
                self.complete_lookup(
                    pending.callback,
                    outcome,
                    SbThreatType::Safe,
                    &ThreatMetadata::default(),
                );
                return;
            }
        };

        let response_proto = parsed.response;
        let response_full_hashes: Vec<FullHash> = response_proto.full_hashes.clone();
        if let Some(cache) = &self.cache {
            cache.borrow_mut().cache_search_hashes_response(
                &pending.requested_prefixes,
                &response_full_hashes,
                response_proto.cache_duration(),
            );
        }
        let mut matches = pending.cached_full_hashes;
        matches.extend(response_full_hashes);
        let result = self.determine_most_severe_threat_for_local_checks(
            &matches,
            &pending.full_hash_to_threat_types,
        );
        self.maybe_log_lookup_to_webui(
            true,
            pending.check_context,
            &pending.full_hash_to_threat_types,
            &pending.request,
            response_code,
            net_error,
            Some(response_proto),
            Some(&result),
        );
        self.complete_lookup(
            pending.callback,
            OperationOutcome::Success,
            result.threat_type,
            &result.metadata,
        );
    }

    /// `HandleBackoffResult`: records the requests skipped during backoff when
    /// a request succeeds after failures, then informs the backoff entry.
    fn handle_backoff_result(&mut self, succeeded: bool) {
        if succeeded && self.backoff_entry.failure_count() > 0 {
            record_num_requests_skipped_during_backoff(
                &self.histograms,
                self.num_requests_skipped_for_backoff,
            );
            self.num_requests_skipped_for_backoff = 0;
        }
        self.backoff_entry.inform_of_request(succeeded);
    }

    /// `ParseResponseAndUpdateBackoff`. Parses the response and updates the
    /// backoff. A network or HTTP error counts against the backoff. A
    /// retriable error does not. A parse error counts as a success for the
    /// backoff, since the server answered.
    fn parse_response_and_update_backoff(
        &mut self,
        net_error: i32,
        response_code: i32,
        response_body: &[u8],
        requested_prefixes: &[Vec<u8>],
    ) -> Result<ParseResultSuccess, OperationOutcome> {
        match v5_search_hashes_util::parse_response(
            net_error,
            response_code,
            response_body,
            requested_prefixes,
        ) {
            Ok(parsed) => {
                self.histograms.record(
                    "SafeBrowsing.V5GetHash.FoundUnmatchedFullHashes",
                    i64::from(parsed.found_unmatched_full_hashes),
                );
                self.handle_backoff_result(true);
                Ok(parsed)
            }
            Err(failure) => {
                self.histograms
                    .record("SafeBrowsing.V5GetHash.ParseFailureReason", failure as i64);
                match failure {
                    ParseFailure::NetworkError => {
                        self.handle_backoff_result(false);
                        Err(OperationOutcome::NetworkError)
                    }
                    ParseFailure::HttpError => {
                        self.handle_backoff_result(false);
                        Err(OperationOutcome::HttpError)
                    }
                    ParseFailure::RetriableError => Err(OperationOutcome::RetriableError),
                    ParseFailure::ParseError
                    | ParseFailure::NoCacheDurationError
                    | ParseFailure::IncorrectFullHashLengthError => {
                        self.handle_backoff_result(true);
                        Err(OperationOutcome::ParseError)
                    }
                }
            }
        }
    }

    /// `DetermineMostSevereThreatForLocalChecks`. Keeps the details of the
    /// matches that are relevant for local checks and that the client asked
    /// for, then picks the most severe one.
    fn determine_most_severe_threat_for_local_checks(
        &self,
        matches: &[FullHash],
        full_hash_to_threat_types: &BTreeMap<FullHashStr, Vec<SbThreatType>>,
    ) -> ThreatTypeAndMetadata {
        let mut filtered_details: Vec<&FullHash_FullHashDetail> = Vec::new();
        for full_hash_match in matches {
            let Some(relevant_threat_types) =
                full_hash_to_threat_types.get(&full_hash_match.full_hash)
            else {
                continue;
            };
            for detail in &full_hash_match.full_hash_details {
                if !is_hash_detail_relevant_for_local_checks(detail) {
                    continue;
                }
                let result_threat_type =
                    v5_search_hashes_util::map_full_hash_detail_to_sb_threat_type(detail);
                if relevant_threat_types.contains(&result_threat_type) {
                    filtered_details.push(detail);
                }
            }
        }
        self.histograms.record(
            "SafeBrowsing.V5GetHash.ThreatInfoSize",
            count_sample(filtered_details.len()),
        );
        let result = v5_search_hashes_util::determine_most_severe_threat(&filtered_details);
        ThreatTypeAndMetadata::new(result.threat_type, result.metadata)
    }

    /// `CompleteLookup`: records the outcome, then runs the callback.
    fn complete_lookup(
        &self,
        callback: FullHashCallback,
        outcome: OperationOutcome,
        threat_type: SbThreatType,
        metadata: &ThreatMetadata,
    ) {
        self.histograms
            .record("SafeBrowsing.V5GetHash.OperationOutcome", outcome as i64);
        callback(threat_type, metadata);
    }

    /// `MaybeLogLookupToWebUI`. Logs a network lookup to WebUI when there is a
    /// listener and a `check_context`.
    ///
    /// # Panics
    ///
    /// Panics if `lookup_succeeded` is true and `response_proto` or `result` is
    /// `None` (C++ `CHECK`).
    #[allow(clippy::too_many_arguments)]
    fn maybe_log_lookup_to_webui(
        &self,
        lookup_succeeded: bool,
        check_context: Option<CheckContext>,
        full_hash_to_threat_types: &BTreeMap<FullHashStr, Vec<SbThreatType>>,
        request: &SearchHashesRequest,
        response_code: i32,
        net_error: i32,
        response_proto: Option<SearchHashesResponse>,
        result: Option<&ThreatTypeAndMetadata>,
    ) {
        if !self.has_webui_listener() {
            return;
        }
        let Some(check_context) = check_context else {
            return;
        };
        let Some(delegate) = &self.webui_delegate else {
            return;
        };
        let mut lookup = V5GetHashLookup {
            urls: check_context.urls,
            check_type: check_context.check_type,
            request_proto: request.clone(),
            response_code,
            net_error,
            ..V5GetHashLookup::default()
        };
        for threat_types in full_hash_to_threat_types.values() {
            for &threat_type in threat_types {
                lookup
                    .local_threat_types
                    .insert(to_set_threat_type(threat_type));
            }
        }
        if lookup_succeeded {
            match (response_proto, result) {
                (Some(response), Some(result)) => {
                    lookup.response_proto = Some(response);
                    lookup.severest_threat_type = result.threat_type;
                    lookup.metadata = result.metadata.clone();
                }
                _ => panic!("CHECK failed: response and result are set on success"),
            }
        }
        delegate.add_to_v5_get_hash_lookups(lookup);
    }
}

impl KeyedService for V5GetHashProtocolManager {
    /// `Shutdown`: cancels the in-flight loaders. Their callbacks do not run.
    fn shutdown(&mut self) {
        let loader_ids: Vec<V5GetHashLoaderId> = self.pending.keys().copied().collect();
        self.pending.clear();
        for loader_id in loader_ids {
            self.loader.cancel(loader_id);
        }
    }
}

impl Drop for V5GetHashProtocolManager {
    /// The C++ destructor destroys the in-flight loaders, which cancels them.
    fn drop(&mut self) {
        KeyedService::shutdown(self);
    }
}

#[cfg(test)]
mod unittest;
