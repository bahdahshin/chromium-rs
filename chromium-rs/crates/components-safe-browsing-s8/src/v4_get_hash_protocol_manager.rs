// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/browser/db/v4_get_hash_protocol_manager.{h,cc}`.
//!
//! The manager formats the GetHash requests of the SafeBrowsing v4 protocol,
//! reads the responses, and keeps the full-hash cache. The network request is
//! started through [`GetHashNetwork`], and the caller reports the end of each
//! request with [`V4GetHashProtocolManager::on_url_loader_complete`].
//!
//! The C++ class uses process-wide services: the histograms, the clock and
//! the feature list. Here they come in [`V4GetHashEnv`].

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::strings::base64url_encode;
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_base::token::Random;
use chromium_proto::components::safe_browsing::core::browser::db::safebrowsing::{
    ClientInfo, FindFullHashesRequest, FindFullHashesResponse, PlatformType, ThreatEntry,
    ThreatEntryType, ThreatInfo, ThreatMatch, ThreatType,
};
use chromium_proto::components::safe_browsing::core::common::proto::webui::{
    FullHashCacheInfo, FullHashCacheInfo_FullHashCache,
    FullHashCacheInfo_FullHashCache_CachedHashPrefixInfo,
    FullHashCacheInfo_FullHashCache_CachedHashPrefixInfo_FullHashInfo,
    FullHashCacheInfo_FullHashCache_CachedHashPrefixInfo_FullHashInfo_ListIdentifier,
};
use chromium_proto::wire::Message;
use components_safe_browsing_s1::sb_protocol_config::SbProtocolConfig;
use components_safe_browsing_s2::utils::{error_is_retriable, record_http_response_or_error_code};
use components_safe_browsing_s4::sb_protocol_manager_util::{
    get_chrome_url_api_id, get_sb_threat_type_for_list, FullHashStr,
    FullHashToStoreAndHashPrefixesMap, HashPrefixStr, ListIdentifier, SbProtocolManagerUtil,
    SbThreatType, SbThreatTypeSet, StoreAndHashPrefix, StoresToCheck, V4OperationResult,
};
use components_safe_browsing_s4::util::{
    SubresourceFilterLevel, SubresourceFilterType, ThreatMetadata,
};
use crypto_s1::primitives::Primitives;
use net_base_s1::registry_controlled_domain::SuffixSet;
use net_base_s2::net_error_list::OK as NET_OK;
use net_http_s1::http_request_headers::HttpRequestHeaders;
use net_http_s1::http_status_code::HttpStatusCode;
use url_parse_s1::Url;
use url_s2::gurl::GURL;

/// The name of the query parameter that the protocol uses for the method.
const METHOD_NAME: &[u8] = b"fullHashes:find";

/// The metadata key of the API abuse permissions.
const PERMISSION_KEY: &[u8] = b"permission";

/// The largest number of seconds that a server-sent duration may have. The
/// value keeps the microseconds of the duration and the time point in range.
const MAX_DURATION_SECONDS: i64 = 9_000_000_000_000;

/// The threat types in increasing order, as the C++ `SBThreatType` enum lists them.
const ALL_SB_THREAT_TYPES: [SbThreatType; 28] = [
    SbThreatType::Unused,
    SbThreatType::Safe,
    SbThreatType::UrlPhishing,
    SbThreatType::UrlMalware,
    SbThreatType::UrlUnwanted,
    SbThreatType::UrlBinaryMalware,
    SbThreatType::UrlClientSidePhishing,
    SbThreatType::Extension,
    SbThreatType::DeprecatedUrlClientSideMalware,
    SbThreatType::ApiAbuse,
    SbThreatType::SubresourceFilter,
    SbThreatType::CsdAllowlist,
    SbThreatType::DeprecatedUrlPasswordProtectionPhishing,
    SbThreatType::SavedPasswordReuse,
    SbThreatType::SignedInSyncPasswordReuse,
    SbThreatType::SignedInNonSyncPasswordReuse,
    SbThreatType::DeprecatedBlockedAdRedirect,
    SbThreatType::AdSample,
    SbThreatType::DeprecatedBlockedAdPopup,
    SbThreatType::SuspiciousSite,
    SbThreatType::EnterprisePasswordReuse,
    SbThreatType::Billing,
    SbThreatType::ApkDownload,
    SbThreatType::HighConfidenceAllowlist,
    SbThreatType::ManagedPolicyWarn,
    SbThreatType::ManagedPolicyBlock,
    SbThreatType::CsdDownloadAllowlist,
    SbThreatType::WarnableSuspiciousSite,
];

/// `base::DefaultClock`: the system time, and the process's monotonic ticks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Time {
        match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(since_epoch) => Time::UNIX_EPOCH + micros_delta(since_epoch.as_micros()),
            Err(before_epoch) => {
                Time::UNIX_EPOCH - micros_delta(before_epoch.duration().as_micros())
            }
        }
    }

    fn now_ticks(&self) -> TimeTicks {
        // The origin is a fixed point in the process, one second before the first
        // call, so that no tick is the null value.
        static ORIGIN: OnceLock<Instant> = OnceLock::new();
        let origin = *ORIGIN.get_or_init(Instant::now);
        let elapsed = Instant::now().saturating_duration_since(origin);
        TimeTicks::default() + TimeDelta::from_secs(1) + micros_delta(elapsed.as_micros())
    }
}

/// A duration of whole microseconds, saturated to the range of a [`TimeDelta`].
fn micros_delta(micros: u128) -> TimeDelta {
    TimeDelta::from_micros(i64::try_from(micros).unwrap_or(i64::MAX))
}

/// All information about a particular full hash: its negative TTL, the store
/// for which it is valid, and the metadata of that store.
#[derive(Clone, Debug, PartialEq)]
pub struct FullHashInfo {
    pub full_hash: FullHashStr,
    /// The list for which this full hash is applicable.
    pub list_id: ListIdentifier,
    /// The expiration time of the full hash for a particular store.
    pub positive_expiry: Time,
    /// Any metadata for this full hash for a particular store.
    pub metadata: ThreatMetadata,
    /// Set to true if the threat type is API_ABUSE and the metadata contains
    /// "NOTIFICATIONS".
    pub is_notification_abusive: bool,
}

impl FullHashInfo {
    /// The `FullHashInfo(full_hash, list_id, positive_expiry)` constructor.
    pub fn new(full_hash: FullHashStr, list_id: ListIdentifier, positive_expiry: Time) -> Self {
        Self {
            full_hash,
            list_id,
            positive_expiry,
            metadata: ThreatMetadata::default(),
            is_notification_abusive: false,
        }
    }
}

/// Caches the individual responses of a GetHash request.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CachedHashPrefixInfo {
    /// The negative TTL for the hash prefix that leads to this
    /// `CachedHashPrefixInfo`. The client should not send any more requests for
    /// that hash prefix until this time.
    pub negative_expiry: Time,
    /// The full hashes (and related info) that start with the hash prefix and
    /// are known to be unsafe.
    pub full_hash_infos: Vec<FullHashInfo>,
}

/// Cached full hashes received from the server, for the corresponding hash
/// prefixes.
pub type FullHashCache = HashMap<HashPrefixStr, CachedHashPrefixInfo>;

/// Invoked when `GetFullHashes` completes. The argument is the list of full
/// hash results. If it is empty, there were no matches, and the resource is safe.
pub type FullHashCallback = Box<dyn FnOnce(&[FullHashInfo])>;

/// Invoked when `GetFullHashesForNotificationAbuse` completes, with whether the
/// URL is abusive for notifications.
pub type NotificationAbuseCallback = Box<dyn FnOnce(bool)>;

/// The information that the manager keeps for a request until it completes.
pub struct FullHashCallbackInfo {
    /// The `FullHashInfo` objects retrieved from the cache. They are merged with
    /// the results received from the server before the callback runs.
    pub cached_full_hash_infos: Vec<FullHashInfo>,
    /// The callback to run after the full hashes of the prefixes are collected.
    pub callback: FullHashCallback,
    /// The id that the network reports the end of the request with. It takes
    /// the place of the `SimpleURLLoader` of the C++ code.
    pub loader_id: u64,
    /// The full hashes, with the prefixes and stores in which to look for them.
    pub full_hash_to_store_and_hash_prefixes: FullHashToStoreAndHashPrefixesMap,
    /// When the network request started. Used to measure its time.
    pub network_start_time: Time,
    /// The prefixes that were requested from the server.
    pub prefixes_requested: Vec<HashPrefixStr>,
}

impl FullHashCallbackInfo {
    /// The `FullHashCallbackInfo` constructor of the C++ code.
    pub fn new(
        cached_full_hash_infos: Vec<FullHashInfo>,
        prefixes_requested: Vec<HashPrefixStr>,
        loader_id: u64,
        full_hash_to_store_and_hash_prefixes: FullHashToStoreAndHashPrefixesMap,
        callback: FullHashCallback,
        network_start_time: Time,
    ) -> Self {
        Self {
            cached_full_hash_infos,
            callback,
            loader_id,
            full_hash_to_store_and_hash_prefixes,
            network_start_time,
            prefixes_requested,
        }
    }
}

/// Starts the network requests of the manager. It stands for
/// `network::SimpleURLLoader` and the `SharedURLLoaderFactory` that starts it.
pub trait GetHashNetwork {
    /// Starts a GET request for `url` with `headers`. The request must not use
    /// the cache (`LOAD_DISABLE_CACHE`) and must not send credentials
    /// (`CredentialsMode::kOmit`). When it ends, the caller reports it with
    /// [`V4GetHashProtocolManager::on_url_loader_complete`] and `loader_id`.
    fn start_request(&self, loader_id: u64, url: &GURL, headers: &HttpRequestHeaders);
}

/// What the protocol manager takes from the process around it.
pub struct V4GetHashEnv {
    /// Starts the network requests.
    pub network: Rc<dyn GetHashNetwork>,
    /// The feature list of the process. It must not enable `LOCAL_LISTS_USE_S_BV5`.
    pub features: FeatureList,
    /// SHA-256 and the other primitives of the full hashes.
    pub primitives: Rc<dyn Primitives>,
    /// The public suffix list of the full hashes.
    pub registry: Rc<dyn SuffixSet>,
    /// The random source of the back-off times.
    pub random: Rc<dyn Random>,
    /// The histograms that the manager records into.
    pub histograms: Histograms,
    /// The clock that vends the times of the protocol.
    pub clock: Rc<dyn Clock>,
}

/// Creates the protocol managers. The C++ class has a process-wide factory,
/// which tests replace. Here the factory is per thread.
pub trait V4GetHashProtocolManagerFactory {
    fn create_protocol_manager(
        &self,
        env: V4GetHashEnv,
        stores_to_check: &StoresToCheck,
        config: SbProtocolConfig,
    ) -> V4GetHashProtocolManager;
}

/// The default factory.
#[derive(Debug, Default)]
pub struct V4GetHashProtocolManagerFactoryImpl;

impl V4GetHashProtocolManagerFactory for V4GetHashProtocolManagerFactoryImpl {
    fn create_protocol_manager(
        &self,
        env: V4GetHashEnv,
        stores_to_check: &StoresToCheck,
        config: SbProtocolConfig,
    ) -> V4GetHashProtocolManager {
        V4GetHashProtocolManager::new(env, stores_to_check, config)
    }
}

thread_local! {
    /// `V4GetHashProtocolManager::factory_`, per thread. `None` means the default factory.
    static FACTORY: RefCell<Option<Box<dyn V4GetHashProtocolManagerFactory>>> =
        const { RefCell::new(None) };
}

/// Makes `factory` the factory of [`V4GetHashProtocolManager::create`] on this
/// thread. The old factory, if any, is dropped. Useful for tests.
pub fn register_factory(factory: Box<dyn V4GetHashProtocolManagerFactory>) {
    FACTORY.with(|slot| *slot.borrow_mut() = Some(factory));
}

/// `ParseResultType`: the failures of a response, for histograms. The values are
/// fixed. Value 5 is the C++ `InconsistentThreatTypeError`, which the C++ code
/// never records, so it has no variant here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
enum ParseResultType {
    /// Error parsing the protocol buffer from a string.
    ParseFromString = 0,
    /// A match had an unexpected THREAT_ENTRY_TYPE.
    UnexpectedThreatEntryType = 1,
    /// A match had an unexpected THREAT_TYPE.
    UnexpectedThreatType = 2,
    /// A match had an unexpected PLATFORM_TYPE.
    UnexpectedPlatformType = 3,
    /// A match contained no metadata where metadata was expected.
    NoMetadata = 4,
    /// A match contained metadata, but the metadata is invalid.
    UnexpectedMetadataValue = 6,
    /// A match had no information in the threat field.
    NoThreat = 7,
}

/// `V4FullHashCacheResultType`: the cache lookups, for histograms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
enum V4FullHashCacheResultType {
    /// Full hashes for which there is no cache hit.
    Miss = 0,
    /// Full hashes with a cache hit.
    Hit = 1,
    /// Full hashes with a negative cache hit.
    NegativeHit = 2,
}

/// `V4GetHashCheckResultType`: the outcome of a response, for histograms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
enum V4GetHashCheckResultType {
    /// Successful responses which returned no full hashes.
    Empty = 0,
    /// Successful responses for which one or more of the full hashes matched.
    Hit = 1,
    /// Successful responses which were not empty but had no matches.
    Miss = 2,
}

fn record_get_hash_result(histograms: &Histograms, result: V4OperationResult) {
    histograms.record("SafeBrowsing.V4GetHash.Result", result as i64);
}

fn record_backoff_error_count_result(histograms: &Histograms, count: usize) {
    let sample = i64::try_from(count).unwrap_or(i64::MAX);
    histograms.record("SafeBrowsing.V4GetHash.Result.BackoffErrorCount", sample);
    histograms.record("SafeBrowsing.SBGetHash.Result.BackoffErrorCount", sample);
}

fn record_parse_get_hash_result(histograms: &Histograms, result_type: ParseResultType) {
    histograms.record("SafeBrowsing.V4GetHash.Parse.Result", result_type as i64);
}

fn record_v4_full_hash_cache_result(
    histograms: &Histograms,
    result_type: V4FullHashCacheResultType,
) {
    histograms.record("SafeBrowsing.V4GetHash.CacheHit.Result", result_type as i64);
}

fn record_v4_get_hash_check_result(histograms: &Histograms, result_type: V4GetHashCheckResultType) {
    histograms.record("SafeBrowsing.V4GetHash.Check.Result", result_type as i64);
}

/// A duration of `seconds` from a server response. The value is clamped to the
/// range that a [`TimeDelta`] and a [`Time`] can hold, so that no server value
/// can overflow.
fn seconds_delta(seconds: i64) -> TimeDelta {
    TimeDelta::from_secs(seconds.clamp(-MAX_DURATION_SECONDS, MAX_DURATION_SECONDS))
}

/// The Rust counterpart of `FullHashInfo` for `operator<<`: the debug text.
impl std::fmt::Display for FullHashInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{{full_hash: {:?}; list_id: {}; positive_expiry: {:?}; is_notification_abusive: {}}}",
            self.full_hash, self.list_id, self.positive_expiry, self.is_notification_abusive
        )
    }
}

/// The threat types of a set, in increasing order.
fn threat_types_of(set: &SbThreatTypeSet) -> impl Iterator<Item = SbThreatType> + '_ {
    ALL_SB_THREAT_TYPES
        .iter()
        .copied()
        .filter(move |&t| set.contains(t))
}

/// Calls `callback` with whether any of the `full_hash_infos` that have a full
/// hash in `full_hashes` are abusive for notifications.
fn on_full_hash_for_notification_abuse(
    callback: NotificationAbuseCallback,
    full_hashes: &[FullHashStr],
    full_hash_infos: &[FullHashInfo],
) {
    let mut is_abusive = false;
    for full_hash_info in full_hash_infos {
        debug_assert!(full_hashes.contains(&full_hash_info.full_hash));
        if full_hash_info.is_notification_abusive {
            is_abusive = true;
            break;
        }
    }
    callback(is_abusive);
}

/// The v4 GetHash protocol manager. It is used on one thread.
pub struct V4GetHashProtocolManager {
    /// A cache of full hash results.
    full_hash_cache: FullHashCache,
    /// The number of HTTP response errors since the last successful response,
    /// used for request backoff timing.
    gethash_error_count: usize,
    /// The number of backoff errors since the last successful response.
    backoff_error_count: usize,
    /// Multiplier for the backoff error after the second.
    gethash_back_off_mult: usize,
    /// The requests in flight, by loader id.
    pending_hash_requests: HashMap<u64, FullHashCallbackInfo>,
    /// The id of the next request.
    next_loader_id: u64,
    /// The next time a GetHash request may be sent: the backoff time after an
    /// error, or the minimum wait time after a success.
    next_gethash_time: Time,
    /// The config of the client that makes the requests.
    config: SbProtocolConfig,
    /// The number of cache hits since the beginning of the session.
    number_of_hits: i32,
    /// The platform types of all the lists, sorted and without duplicates.
    platform_types: Vec<PlatformType>,
    /// The threat entry types of all the lists, sorted and without duplicates.
    threat_entry_types: Vec<ThreatEntryType>,
    /// The threat types of all the lists, sorted and without duplicates.
    threat_types: Vec<ThreatType>,
    /// The process around the manager.
    env: V4GetHashEnv,
}

impl V4GetHashProtocolManager {
    /// Creates a manager with the factory of this thread. This is the
    /// `V4GetHashProtocolManager::Create` of the C++ code.
    pub fn create(
        env: V4GetHashEnv,
        stores_to_check: &StoresToCheck,
        config: SbProtocolConfig,
    ) -> Self {
        FACTORY.with(|slot| match slot.borrow().as_ref() {
            Some(factory) => factory.create_protocol_manager(env, stores_to_check, config),
            None => V4GetHashProtocolManagerFactoryImpl.create_protocol_manager(
                env,
                stores_to_check,
                config,
            ),
        })
    }

    /// Creates a manager that issues requests through `env.network`. The
    /// constructor of the C++ class is protected, so only the factories create
    /// managers in the C++ code.
    ///
    /// # Panics
    ///
    /// Debug builds panic if `stores_to_check` is empty, as the `DCHECK` does.
    pub fn new(
        env: V4GetHashEnv,
        stores_to_check: &StoresToCheck,
        config: SbProtocolConfig,
    ) -> Self {
        debug_assert!(!stores_to_check.is_empty());
        let mut platform_types = BTreeSet::new();
        let mut threat_entry_types = BTreeSet::new();
        let mut threat_types = BTreeSet::new();
        for store in stores_to_check {
            platform_types.insert(store.platform_type());
            threat_entry_types.insert(store.threat_entry_type());
            threat_types.insert(store.threat_type());
        }
        Self {
            full_hash_cache: HashMap::new(),
            gethash_error_count: 0,
            backoff_error_count: 0,
            gethash_back_off_mult: 1,
            pending_hash_requests: HashMap::new(),
            next_loader_id: 0,
            // `Time::FromSecondsSinceUnixEpoch(0)` is the null time: zero keeps its
            // meaning of "no time" in the C++ code.
            next_gethash_time: Time::default(),
            config,
            number_of_hits: 0,
            platform_types: platform_types.into_iter().collect(),
            threat_entry_types: threat_entry_types.into_iter().collect(),
            threat_types: threat_types.into_iter().collect(),
            env,
        }
    }

    /// Retrieves the full hashes of a set of prefixes, and calls `callback` when
    /// they are known. The callback may run before this returns.
    /// `list_client_states` is the client state of each list. It is reported to
    /// the server but does not change the response.
    pub fn get_full_hashes(
        &mut self,
        full_hash_to_store_and_hash_prefixes: FullHashToStoreAndHashPrefixesMap,
        list_client_states: &[Vec<u8>],
        callback: FullHashCallback,
    ) {
        debug_assert!(!full_hash_to_store_and_hash_prefixes.is_empty());
        let mut unique_attempt_threat_types = SbThreatTypeSet::new();
        for store_and_prefixes in full_hash_to_store_and_hash_prefixes.values() {
            for store_and_prefix in store_and_prefixes {
                unique_attempt_threat_types.insert(get_sb_threat_type_for_list(
                    &self.env.features,
                    &store_and_prefix.list_id,
                ));
            }
        }
        for threat_type in threat_types_of(&unique_attempt_threat_types) {
            self.env.histograms.record(
                "SafeBrowsing.V4GetHash.AttemptThreatType",
                threat_type as i64,
            );
            self.env.histograms.record(
                "SafeBrowsing.SBGetHash.AttemptThreatType",
                threat_type as i64,
            );
        }

        let mut prefixes_to_request = Vec::new();
        let mut cached_full_hash_infos = Vec::new();
        self.get_full_hash_cached_results(
            &full_hash_to_store_and_hash_prefixes,
            SystemClock.now(),
            &mut prefixes_to_request,
            &mut cached_full_hash_infos,
        );
        let fully_hit = i64::from(prefixes_to_request.is_empty());
        self.env
            .histograms
            .record("SafeBrowsing.V4GetHash.CacheFullyHit", fully_hit);
        self.env
            .histograms
            .record("SafeBrowsing.SBGetHash.CacheHitAllPrefixes", fully_hit);
        if prefixes_to_request.is_empty() {
            // 100% cache hits (positive or negative), so the callback runs now.
            callback(&cached_full_hash_infos);
            return;
        }

        // The minimum waiting duration applies, and in backoff the next allowed
        // time. Within them the results are only those of the cache, and an
        // unsafe resource may be reported as safe.
        let now = self.env.clock.now();
        if now <= self.next_gethash_time {
            if self.gethash_error_count != 0 {
                record_get_hash_result(&self.env.histograms, V4OperationResult::BackoffError);
                self.backoff_error_count += 1;
            } else {
                record_get_hash_result(
                    &self.env.histograms,
                    V4OperationResult::MinWaitDurationError,
                );
            }
            callback(&cached_full_hash_infos);
            return;
        }

        let requested_prefixes: HashSet<&HashPrefixStr> = prefixes_to_request.iter().collect();
        let mut unique_network_threat_types = SbThreatTypeSet::new();
        for store_and_prefixes in full_hash_to_store_and_hash_prefixes.values() {
            for store_and_prefix in store_and_prefixes {
                if requested_prefixes.contains(&store_and_prefix.hash_prefix) {
                    unique_network_threat_types.insert(get_sb_threat_type_for_list(
                        &self.env.features,
                        &store_and_prefix.list_id,
                    ));
                }
            }
        }
        for threat_type in threat_types_of(&unique_network_threat_types) {
            self.env.histograms.record(
                "SafeBrowsing.V4GetHash.Network.RequestThreatType",
                threat_type as i64,
            );
            self.env.histograms.record(
                "SafeBrowsing.SBGetHash.Network.RequestThreatType",
                threat_type as i64,
            );
        }

        let req_base64 = self.get_hash_request(&prefixes_to_request, list_client_states);
        let (url, headers) = self.get_hash_url_and_headers(&req_base64);
        let loader_id = self.next_loader_id;
        self.next_loader_id += 1;
        let prefix_count = i64::try_from(prefixes_to_request.len()).unwrap_or(i64::MAX);
        self.pending_hash_requests.insert(
            loader_id,
            FullHashCallbackInfo::new(
                cached_full_hash_infos,
                prefixes_to_request,
                loader_id,
                full_hash_to_store_and_hash_prefixes,
                callback,
                now,
            ),
        );
        self.env.network.start_request(loader_id, &url, &headers);
        self.env
            .histograms
            .record("SafeBrowsing.V4GetHash.CountOfPrefixes", prefix_count);
        self.env.histograms.record(
            "SafeBrowsing.SBGetHash.Request.CountOfPrefixes",
            prefix_count,
        );
    }

    /// Retrieves the full hash and the API metadata of the origin of `url`, and
    /// calls `callback` with whether the origin is abusive for notifications.
    ///
    /// # Panics
    ///
    /// Debug builds panic if `url` is not an http or https URL.
    pub fn get_full_hashes_for_notification_abuse(
        &mut self,
        url: &GURL,
        list_client_states: &[Vec<u8>],
        callback: NotificationAbuseCallback,
    ) {
        debug_assert!(url.scheme_is(b"http") || url.scheme_is(b"https"));
        let origin = url.deprecated_get_origin_as_url(&Url::default());
        let mut full_hashes: Vec<FullHashStr> = Vec::new();
        SbProtocolManagerUtil::url_to_full_hashes(
            &self.env.features,
            self.env.primitives.as_ref(),
            &origin,
            &mut full_hashes,
            self.env.registry.as_ref(),
        );
        let chrome_url_api_id = get_chrome_url_api_id(&self.env.features);
        let mut full_hash_to_store_and_hash_prefixes: FullHashToStoreAndHashPrefixesMap =
            HashMap::new();
        for full_hash in &full_hashes {
            let mut prefix = HashPrefixStr::new();
            let found =
                SbProtocolManagerUtil::full_hash_to_smallest_hash_prefix(full_hash, &mut prefix);
            debug_assert!(found);
            full_hash_to_store_and_hash_prefixes
                .entry(full_hash.clone())
                .or_default()
                .push(StoreAndHashPrefix::new(chrome_url_api_id, &prefix));
        }
        let hashes_for_callback = full_hashes.clone();
        self.get_full_hashes(
            full_hash_to_store_and_hash_prefixes,
            list_client_states,
            Box::new(move |full_hash_infos: &[FullHashInfo]| {
                on_full_hash_for_notification_abuse(
                    callback,
                    &hashes_for_callback,
                    full_hash_infos,
                );
            }),
        );
    }

    /// Looks up the cached results for the full hashes in `map`. It fills
    /// `prefixes_to_request` with the prefixes that must be requested, and
    /// `cached_full_hash_infos` with the cached results. Both may be empty after
    /// this.
    ///
    /// # Panics
    ///
    /// Debug builds panic if `map` is empty or the output vectors are not empty.
    fn get_full_hash_cached_results(
        &mut self,
        map: &FullHashToStoreAndHashPrefixesMap,
        now: Time,
        prefixes_to_request: &mut Vec<HashPrefixStr>,
        cached_full_hash_infos: &mut Vec<FullHashInfo>,
    ) {
        debug_assert!(!map.is_empty());
        debug_assert!(prefixes_to_request.is_empty());
        debug_assert!(cached_full_hash_infos.is_empty());
        // Caching behaviour: https://developers.google.com/safe-browsing/v4/caching
        //
        // Lookup, for each full hash and list:
        //   1. The prefix is in the cache.
        //      a. The full hash is in the cache.
        //         i.  The positive result has not expired: it is unsafe, and no request is sent.
        //         ii. The positive result has expired: a request is sent.
        //      b. The full hash is not in the cache.
        //         i.  The negative entry has not expired: it is safe, and no request is sent.
        //         ii. The negative entry has expired: a request is sent.
        //   2. The prefix is not in the cache: a request is sent.
        //
        // An entry leaves the cache only when its negative expiry and the expiry of
        // all its full hashes have passed. A full hash leaves the prefix's entry
        // when it has expired and its expiry is after the negative expiry.
        //
        // The prefixes are sorted here. The C++ code uses an unordered set.
        let mut unique_prefixes_to_request: BTreeSet<HashPrefixStr> = BTreeSet::new();
        for (full_hash, matched) in map {
            for matched_it in matched {
                let list_id = &matched_it.list_id;
                let prefix = &matched_it.hash_prefix;
                let histograms = &self.env.histograms;
                let Some(cached_prefix_info) = self.full_hash_cache.get(prefix) else {
                    // Case 2.
                    unique_prefixes_to_request.insert(prefix.clone());
                    record_v4_full_hash_cache_result(histograms, V4FullHashCacheResultType::Miss);
                    continue;
                };
                // Case 1.
                let mut found_full_hash = false;
                for full_hash_info in &cached_prefix_info.full_hash_infos {
                    if full_hash_info.full_hash == *full_hash && full_hash_info.list_id == *list_id
                    {
                        // Case a.
                        found_full_hash = true;
                        self.number_of_hits += 1;
                        if full_hash_info.positive_expiry > now {
                            // Case i.
                            cached_full_hash_infos.push(full_hash_info.clone());
                            record_v4_full_hash_cache_result(
                                histograms,
                                V4FullHashCacheResultType::Hit,
                            );
                        } else {
                            // Case ii.
                            unique_prefixes_to_request.insert(prefix.clone());
                            record_v4_full_hash_cache_result(
                                histograms,
                                V4FullHashCacheResultType::Miss,
                            );
                        }
                        break;
                    }
                }
                if !found_full_hash {
                    // Case b.
                    if cached_prefix_info.negative_expiry > now {
                        // Case i.
                        record_v4_full_hash_cache_result(
                            histograms,
                            V4FullHashCacheResultType::NegativeHit,
                        );
                    } else {
                        // Case ii.
                        unique_prefixes_to_request.insert(prefix.clone());
                        record_v4_full_hash_cache_result(
                            histograms,
                            V4FullHashCacheResultType::Miss,
                        );
                    }
                }
            }
        }
        prefixes_to_request.extend(unique_prefixes_to_request);
    }

    /// Fills a `FindFullHashesRequest` for `prefixes_to_request`, and returns it
    /// serialized and base64url-encoded with padding.
    ///
    /// # Panics
    ///
    /// Debug builds panic if `prefixes_to_request` is empty.
    fn get_hash_request(
        &self,
        prefixes_to_request: &[HashPrefixStr],
        list_client_states: &[Vec<u8>],
    ) -> String {
        debug_assert!(!prefixes_to_request.is_empty());
        let mut req = FindFullHashesRequest::default();
        let client = req.client.get_or_insert_with(ClientInfo::default);
        SbProtocolManagerUtil::set_client_info_from_config(client, &self.config);
        req.client_states.extend(list_client_states.iter().cloned());
        let info = req.threat_info.get_or_insert_with(ThreatInfo::default);
        info.platform_types
            .extend(self.platform_types.iter().copied());
        info.threat_entry_types
            .extend(self.threat_entry_types.iter().copied());
        info.threat_types.extend(self.threat_types.iter().copied());
        for prefix in prefixes_to_request {
            info.threat_entries.push(ThreatEntry {
                hash: Some(prefix.clone()),
                ..ThreatEntry::default()
            });
        }
        let req_data = req.encode();
        base64url_encode(&req_data, true)
    }

    /// The URL and the headers of a request that carries `req_base64`.
    fn get_hash_url_and_headers(&self, req_base64: &str) -> (GURL, HttpRequestHeaders) {
        let mut headers = HttpRequestHeaders::default();
        let url = SbProtocolManagerUtil::get_request_url_and_headers(
            req_base64.as_bytes(),
            METHOD_NAME,
            &self.config,
            &mut headers,
        );
        (url, headers)
    }

    /// Updates the state after an error of a GetHash request, at time `now`.
    fn handle_get_hash_error(&mut self, now: Time) {
        let next = SbProtocolManagerUtil::get_next_back_off_interval(
            &mut self.gethash_error_count,
            &mut self.gethash_back_off_mult,
            self.env.random.as_ref(),
        );
        self.next_gethash_time = now + next;
    }

    /// Parses a `FindFullHashesResponse` and fills `full_hash_infos` and
    /// `negative_cache_expire`. Returns false if the response is not valid.
    /// Matches for lists that are not tracked are dropped.
    fn parse_hash_response(
        &mut self,
        response_data: &[u8],
        full_hash_infos: &mut Vec<FullHashInfo>,
        negative_cache_expire: &mut Time,
    ) -> bool {
        let response = match FindFullHashesResponse::decode(response_data) {
            Ok(response) => response,
            Err(_) => {
                record_parse_get_hash_result(
                    &self.env.histograms,
                    ParseResultType::ParseFromString,
                );
                return false;
            }
        };
        // The negative cache duration is always set.
        debug_assert!(response.has_negative_cache_duration());
        // The seconds are enough, so the nanoseconds are ignored.
        let now = self.env.clock.now();
        *negative_cache_expire = now + seconds_delta(response.negative_cache_duration().seconds());
        if response.has_minimum_wait_duration() {
            self.next_gethash_time =
                now + seconds_delta(response.minimum_wait_duration().seconds());
        }
        for m in &response.matches {
            if !m.has_platform_type() {
                record_parse_get_hash_result(
                    &self.env.histograms,
                    ParseResultType::UnexpectedPlatformType,
                );
                return false;
            }
            if !m.has_threat_entry_type() {
                record_parse_get_hash_result(
                    &self.env.histograms,
                    ParseResultType::UnexpectedThreatEntryType,
                );
                return false;
            }
            if !m.has_threat_type() {
                record_parse_get_hash_result(
                    &self.env.histograms,
                    ParseResultType::UnexpectedThreatType,
                );
                return false;
            }
            if !m.has_threat() {
                record_parse_get_hash_result(&self.env.histograms, ParseResultType::NoThreat);
                return false;
            }
            let platform_type = m.platform_type();
            let threat_entry_type = m.threat_entry_type();
            let threat_type = m.threat_type();
            // A value that is not a known enum value names no list. No stored
            // list has such a value, so the match is dropped as in the C++ code.
            if platform_type.name().is_empty()
                || threat_entry_type.name().is_empty()
                || threat_type.name().is_empty()
            {
                continue;
            }
            if !self.platform_types.contains(&platform_type)
                || !self.threat_entry_types.contains(&threat_entry_type)
                || !self.threat_types.contains(&threat_type)
            {
                // The server may send matches for lists that were not asked for.
                continue;
            }
            let list_id = ListIdentifier::new_v4(
                &self.env.features,
                platform_type,
                threat_entry_type,
                threat_type,
            );
            let positive_expiry = if m.has_cache_duration() {
                // The seconds are enough, so the nanoseconds are ignored.
                now + seconds_delta(m.cache_duration().seconds())
            } else {
                now - TimeDelta::from_secs(1)
            };
            let mut full_hash_info =
                FullHashInfo::new(m.threat().hash().to_vec(), list_id, positive_expiry);
            Self::parse_metadata(m, &mut full_hash_info, &self.env.histograms);
            full_hash_infos.push(full_hash_info);
        }
        true
    }

    /// Parses the store-specific metadata of `m` into `full_hash_info`. Errors are
    /// recorded in the histogram of the parse results.
    fn parse_metadata(m: &ThreatMatch, full_hash_info: &mut FullHashInfo, histograms: &Histograms) {
        // Each threat type handles its metadata differently.
        if m.threat_type() == ThreatType::API_ABUSE {
            if !m.has_platform_type() {
                record_parse_get_hash_result(histograms, ParseResultType::UnexpectedPlatformType);
                return;
            }
            if !m.has_threat_entry_metadata() {
                record_parse_get_hash_result(histograms, ParseResultType::NoMetadata);
                return;
            }
            // For API abuse, the permissions must be NOTIFICATIONS to be abusive.
            for entry in &m.threat_entry_metadata().entries {
                if entry.key() != PERMISSION_KEY {
                    record_parse_get_hash_result(
                        histograms,
                        ParseResultType::UnexpectedMetadataValue,
                    );
                    return;
                }
                if entry.value() == b"NOTIFICATIONS" {
                    full_hash_info.is_notification_abusive = true;
                }
            }
        } else if m.threat_type() == ThreatType::SUBRESOURCE_FILTER {
            for entry in &m.threat_entry_metadata().entries {
                // Any value other than "warn" is enforce. Enforce is the more common
                // level, so a future change can make the other one shorter.
                let level = |value: &[u8]| {
                    if value == b"warn" {
                        SubresourceFilterLevel::Warn
                    } else {
                        SubresourceFilterLevel::Enforce
                    }
                };
                if entry.key() == b"sf_absv" {
                    full_hash_info
                        .metadata
                        .subresource_filter_match
                        .insert(SubresourceFilterType::Abusive, level(entry.value()));
                } else if entry.key() == b"sf_bas" {
                    full_hash_info
                        .metadata
                        .subresource_filter_match
                        .insert(SubresourceFilterType::BetterAds, level(entry.value()));
                }
            }
        } else if m.has_threat_entry_metadata() && m.threat_entry_metadata().entries.len() > 1 {
            record_parse_get_hash_result(histograms, ParseResultType::UnexpectedThreatType);
        }
    }

    /// Resets the GetHash error counter and multiplier.
    fn reset_get_hash_errors(&mut self) {
        self.gethash_error_count = 0;
        self.gethash_back_off_mult = 1;
        self.backoff_error_count = 0;
        self.next_gethash_time = Time::default();
    }

    /// The cache, for tests.
    #[cfg(test)]
    fn full_hash_cache_for_tests(&mut self) -> &mut FullHashCache {
        &mut self.full_hash_cache
    }

    /// Overrides the clock that the manager reads. Useful for tests.
    pub fn set_clock_for_tests(&mut self, clock: Rc<dyn Clock>) {
        self.env.clock = clock;
    }

    /// Updates the cache after a valid response: the prefixes that were requested
    /// get their negative expiry and the full hashes that match them.
    fn update_cache(
        &mut self,
        prefixes_requested: &[HashPrefixStr],
        full_hash_infos: &[FullHashInfo],
        negative_cache_expire: Time,
    ) {
        // Without a negative expiry, the results cannot be cached: it is not clear
        // until when they are valid.
        if negative_cache_expire.is_null() {
            return;
        }
        for prefix in prefixes_requested {
            // Create or reset the cached result for this prefix.
            let chpi = self.full_hash_cache.entry(prefix.clone()).or_default();
            chpi.full_hash_infos.clear();
            chpi.negative_expiry = negative_cache_expire;
            for full_hash_info in full_hash_infos {
                if SbProtocolManagerUtil::full_hash_matches_hash_prefix(
                    &full_hash_info.full_hash,
                    prefix,
                ) {
                    chpi.full_hash_infos.push(full_hash_info.clone());
                }
            }
        }
    }

    /// Merges the server results with the cached ones. The response may hold
    /// full hashes of stores that were not asked for, so only the matching ones
    /// are kept.
    fn merge_results(
        &self,
        map: &FullHashToStoreAndHashPrefixesMap,
        full_hash_infos: &[FullHashInfo],
        merged_full_hash_infos: &mut Vec<FullHashInfo>,
    ) {
        let mut get_hash_hit = false;
        for fhi in full_hash_infos {
            if let Some(store_and_prefixes) = map.get(&fhi.full_hash) {
                if store_and_prefixes
                    .iter()
                    .any(|sahp| fhi.list_id == sahp.list_id)
                {
                    merged_full_hash_infos.push(fhi.clone());
                    get_hash_hit = true;
                }
            }
        }
        let result_type = if get_hash_hit {
            V4GetHashCheckResultType::Hit
        } else if full_hash_infos.is_empty() {
            V4GetHashCheckResultType::Empty
        } else {
            V4GetHashCheckResultType::Miss
        };
        record_v4_get_hash_check_result(&self.env.histograms, result_type);
    }

    /// Reports the end of the request `loader_id`. `net_error` and
    /// `response_code` are the network result and the HTTP status (0 when there
    /// is no response), and `response_body` is the body if there is one.
    ///
    /// # Panics
    ///
    /// Panics if no request with `loader_id` is pending, as the `CHECK` does.
    pub fn on_url_loader_complete(
        &mut self,
        loader_id: u64,
        net_error: i32,
        response_code: i32,
        response_body: Option<&[u8]>,
    ) {
        self.on_url_loader_complete_internal(
            loader_id,
            net_error,
            response_code,
            response_body.unwrap_or(&[]),
        );
    }

    /// The body of [`Self::on_url_loader_complete`] with the body as bytes.
    ///
    /// # Panics
    ///
    /// Panics if no request with `loader_id` is pending, as the `CHECK` does.
    fn on_url_loader_complete_internal(
        &mut self,
        loader_id: u64,
        net_error: i32,
        response_code: i32,
        data: &[u8],
    ) {
        assert!(
            self.pending_hash_requests.contains_key(&loader_id),
            "Request not found"
        );
        record_http_response_or_error_code(
            &self.env.histograms,
            "SafeBrowsing.V4GetHash.Network.Result",
            net_error,
            response_code,
        );
        record_http_response_or_error_code(
            &self.env.histograms,
            "SafeBrowsing.SBGetHash.Network.Result",
            net_error,
            response_code,
        );

        let mut full_hash_infos = Vec::new();
        let mut negative_cache_expire = Time::default();
        if net_error == NET_OK && response_code == HttpStatusCode::HTTP_OK.0 {
            record_get_hash_result(&self.env.histograms, V4OperationResult::Status200);
            if self.gethash_error_count != 0 {
                record_backoff_error_count_result(&self.env.histograms, self.backoff_error_count);
            }
            self.reset_get_hash_errors();
            if !self.parse_hash_response(data, &mut full_hash_infos, &mut negative_cache_expire) {
                full_hash_infos.clear();
                record_get_hash_result(&self.env.histograms, V4OperationResult::ParseError);
            }
        } else if error_is_retriable(net_error, response_code) {
            if net_error != NET_OK {
                record_get_hash_result(
                    &self.env.histograms,
                    V4OperationResult::RetriableNetworkError,
                );
            } else {
                record_get_hash_result(&self.env.histograms, V4OperationResult::RetriableHttpError);
            }
        } else {
            let now = self.env.clock.now();
            self.handle_get_hash_error(now);
            if net_error != NET_OK {
                record_get_hash_result(&self.env.histograms, V4OperationResult::NetworkError);
            } else {
                record_get_hash_result(&self.env.histograms, V4OperationResult::HttpError);
            }
        }

        let Some(fhci) = self.pending_hash_requests.remove(&loader_id) else {
            return;
        };
        let FullHashCallbackInfo {
            mut cached_full_hash_infos,
            callback,
            loader_id: _,
            full_hash_to_store_and_hash_prefixes,
            network_start_time,
            prefixes_requested,
        } = fhci;
        let elapsed = self.env.clock.now() - network_start_time;
        self.env
            .histograms
            .record("SafeBrowsing.V4GetHash.Network.Time", elapsed.in_millis());
        self.env
            .histograms
            .record("SafeBrowsing.SBGetHash.Network.Time", elapsed.in_millis());
        self.update_cache(&prefixes_requested, &full_hash_infos, negative_cache_expire);
        self.merge_results(
            &full_hash_to_store_and_hash_prefixes,
            &full_hash_infos,
            &mut cached_full_hash_infos,
        );
        callback(&cached_full_hash_infos);
    }

    /// Fills `full_hash_cache_info` with the cache, for the debugging page.
    ///
    /// Hash prefixes and full hashes are binary, and the proto fields are strings.
    /// Their bytes are read as UTF-8 with U+FFFD for each invalid sequence.
    pub fn collect_full_hash_cache_info(&self, full_hash_cache_info: &mut FullHashCacheInfo) {
        full_hash_cache_info.number_of_hits = Some(self.number_of_hits);
        for (prefix, entry) in &self.full_hash_cache {
            let mut cached_info = FullHashCacheInfo_FullHashCache_CachedHashPrefixInfo {
                negative_expiry: Some(millis_since_unix_epoch(entry.negative_expiry)),
                ..Default::default()
            };
            for full_hash_info in &entry.full_hash_infos {
                let list_identifier = FullHashCacheInfo_FullHashCache_CachedHashPrefixInfo_FullHashInfo_ListIdentifier {
                    platform_type: Some(full_hash_info.list_id.platform_type().0),
                    threat_entry_type: Some(full_hash_info.list_id.threat_entry_type().0),
                    threat_type: Some(full_hash_info.list_id.threat_type().0),
                    ..Default::default()
                };
                cached_info.full_hash_info.push(
                    FullHashCacheInfo_FullHashCache_CachedHashPrefixInfo_FullHashInfo {
                        positive_expiry: Some(millis_since_unix_epoch(
                            full_hash_info.positive_expiry,
                        )),
                        full_hash: Some(
                            String::from_utf8_lossy(&full_hash_info.full_hash).into_owned(),
                        ),
                        list_identifier: Some(list_identifier),
                        ..Default::default()
                    },
                );
            }
            full_hash_cache_info
                .full_hash_cache
                .push(FullHashCacheInfo_FullHashCache {
                    hash_prefix: Some(String::from_utf8_lossy(prefix).into_owned()),
                    cached_hash_prefix_info: Some(cached_info),
                    ..Default::default()
                });
        }
    }
}

/// `Time::InMillisecondsSinceUnixEpoch`. The null time is 0, so that it is told
/// apart from a real time, and the infinite times are the limits of `i64`.
fn millis_since_unix_epoch(time: Time) -> i64 {
    if time.is_null() {
        return 0;
    }
    let origin = time.since_origin();
    if origin.is_infinite() {
        return if origin < TimeDelta::default() {
            i64::MIN
        } else {
            i64::MAX
        };
    }
    (time - Time::UNIX_EPOCH).in_millis()
}

#[cfg(test)]
mod tests;
