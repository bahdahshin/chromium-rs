// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/browser/db/v5_search_hashes_cache.{h,cc}`.
//!
//! The cache is per thread (see [`V5SearchHashesCache::has_artificial_cached_url`]),
//! because the C++ static flag is process-wide and the tests run on several
//! threads.
//!
//! The 30-minute clean-up timer of the C++ `cleanup_timer_` is a task on a
//! [`TaskQueue`]. The task keeps only a `Weak` pointer to the cache state, so the
//! queue does not keep the cache alive. Dropping the cache cancels the task.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::rc::{Rc, Weak};

use crate::v5_search_hashes_util::hash_prefix_of;
use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_proto::components::safe_browsing::core::common::proto::safebrowsingv5::{
    Duration as V5Duration, FullHash, FullHash_FullHashDetail, ThreatAttribute, ThreatType,
};
use components_history_s2::history_service_observer::HistoryServiceObserver;
use components_history_s2::history_types::DeletionInfo;
use components_safe_browsing_s2::features::LOCAL_LISTS_USE_S_BV5;
use url_s2::gurl::GURL;

/// The cache entries expire no later than this, whatever the server says.
const MAX_CACHE_DURATION_MICROS: i64 = 7 * 24 * 60 * 60 * 1_000_000;

/// The duration of an artificial verdict, in seconds.
const ARTIFICIAL_VERDICT_DURATION_SECONDS: i64 = 3000;

/// The period of the clean-up of expired results, in minutes. The C++
/// `cleanup_timer_` runs every 30 minutes.
pub const CLEAN_UP_INTERVAL_MINUTES: i64 = 30;

thread_local! {
    /// `has_artificial_cached_url_`: set to true if an artificial cached URL has
    /// been set for testing. Per thread, see the module documentation.
    static HAS_ARTIFICIAL_CACHED_URL: Cell<bool> = const { Cell::new(false) };
}

/// Returns the full hashes (with their hash prefixes) for `url`. This is
/// `SBProtocolManagerUtil::UrlToFullHashes`, which the owner provides.
pub type UrlToFullHashes = Box<dyn Fn(&GURL) -> Vec<Vec<u8>>>;

/// Returns true if a threat detail is relevant for hash-prefix real-time
/// lookups. This is `hash_realtime_utils::IsHashDetailRelevant`, which the owner
/// provides.
pub type IsHashDetailRelevant = Box<dyn Fn(&FullHash_FullHashDetail) -> bool>;

/// The shared form of [`UrlToFullHashes`], which the cache state holds.
type UrlToFullHashesFn = dyn Fn(&GURL) -> Vec<Vec<u8>>;

/// The shared form of [`IsHashDetailRelevant`], which the cache state holds.
type IsHashDetailRelevantFn = dyn Fn(&FullHash_FullHashDetail) -> bool;

/// `V5SearchHashesCache::FullHashesAndDetails`.
#[derive(Clone, Debug, PartialEq)]
pub struct FullHashesAndDetails {
    /// The time at which this cache entry is no longer considered up-to-date.
    pub expiration_time: Time,
    /// The list of all full hashes (and related info) that start with a
    /// particular hash prefix and are known to be unsafe. This vector may be
    /// empty if there are no unsafe matches.
    pub full_hash_and_details: Vec<FullHash>,
}

/// `V5SearchHashesCache`.
pub struct V5SearchHashesCache {
    /// The state is shared with the clean-up timer, which holds a `Weak` pointer.
    state: Rc<RefCell<State>>,
}

/// The state of the cache. Every method that a timer or a callback can reach is
/// on this type, so the state is borrowed for the shortest time.
struct State {
    clock: Rc<dyn Clock>,
    /// The queue that runs the clean-up timer.
    queue: TaskQueue,
    features: FeatureList,
    histograms: Histograms,
    url_to_full_hashes: Rc<UrlToFullHashesFn>,
    is_hash_detail_relevant: Rc<IsHashDetailRelevantFn>,
    /// Map of hash prefix -> the matching unsafe full hashes.
    cache: HashMap<Vec<u8>, FullHashesAndDetails>,
    /// True while the cache is observing a HistoryService.
    observing_history_service: bool,
    /// The pending clean-up timer, if any. `cleanup_timer_` in C++.
    cleanup_timer: Option<TaskId>,
}

/// Records the cache hit or miss (`SafeBrowsing.V5Cache.CacheHit` or the HPRT
/// histogram).
fn log_cache_hit_or_miss(histograms: &Histograms, use_v5: bool, is_hit: bool) {
    let name = if use_v5 {
        "SafeBrowsing.V5Cache.CacheHit"
    } else {
        "SafeBrowsing.HPRT.CacheHit"
    };
    histograms.record(name, i64::from(is_hit));
}

/// Records a duration in milliseconds (`UmaHistogramLongTimes`).
fn log_long_time(histograms: &Histograms, name: &str, duration: TimeDelta) {
    histograms.record(name, duration.in_millis());
}

fn log_initial_cache_duration_on_set(histograms: &Histograms, use_v5: bool, duration: TimeDelta) {
    let name = if use_v5 {
        "SafeBrowsing.V5Cache.CacheDuration.InitialOnSet"
    } else {
        "SafeBrowsing.HPRT.CacheDuration.InitialOnSet"
    };
    log_long_time(histograms, name, duration);
}

fn log_remaining_cache_duration_on_hit(
    histograms: &Histograms,
    use_v5: bool,
    now: Time,
    expiration_time: Time,
) {
    let name = if use_v5 {
        "SafeBrowsing.V5Cache.CacheDuration.RemainingOnHit"
    } else {
        "SafeBrowsing.HPRT.CacheDuration.RemainingOnHit"
    };
    log_long_time(histograms, name, expiration_time - now);
}

/// `ScheduleNextCleanUp()`: stops the pending timer, and starts a one-shot timer
/// for the next clean-up. When it fires, it cleans up and schedules the next one.
fn schedule_next_clean_up(state: &Rc<RefCell<State>>) {
    let (queue, previous) = {
        let mut st = state.borrow_mut();
        (st.queue.clone(), st.cleanup_timer.take())
    };
    if let Some(id) = previous {
        queue.cancel(id);
    }
    let weak: Weak<RefCell<State>> = Rc::downgrade(state);
    let id = queue.post_delayed(
        TimeDelta::from_minutes(CLEAN_UP_INTERVAL_MINUTES),
        move || {
            let Some(state) = weak.upgrade() else {
                return;
            };
            // The one-shot timer is no longer running when it fires.
            state.borrow_mut().cleanup_timer = None;
            state.borrow_mut().clear_expired_results();
            schedule_next_clean_up(&state);
        },
    );
    state.borrow_mut().cleanup_timer = Some(id);
}

impl State {
    fn use_v5(&self) -> bool {
        self.features.is_enabled(&LOCAL_LISTS_USE_S_BV5)
    }

    /// `SearchCache()`: returns a map from each requested hash prefix to its
    /// cached result. A prefix that is not in the cache, or has expired, is not
    /// in the map.
    fn search_cache(&self, hash_prefixes: &BTreeSet<Vec<u8>>) -> HashMap<Vec<u8>, Vec<FullHash>> {
        let use_v5 = self.use_v5();
        let now = self.clock.now();
        let mut results = HashMap::new();
        for hash_prefix in hash_prefixes {
            match self.cache.get(hash_prefix) {
                Some(entry) if entry.expiration_time > now => {
                    results.insert(hash_prefix.clone(), entry.full_hash_and_details.clone());
                    log_remaining_cache_duration_on_hit(
                        &self.histograms,
                        use_v5,
                        now,
                        entry.expiration_time,
                    );
                    log_cache_hit_or_miss(&self.histograms, use_v5, true);
                }
                _ => log_cache_hit_or_miss(&self.histograms, use_v5, false),
            }
        }
        results
    }

    /// `CacheSearchHashesResponse()`. `cache_duration` is capped at 7 days, and
    /// negative durations are treated as 0 (immediately expired).
    fn cache_search_hashes_response(
        &mut self,
        requested_hash_prefixes: &[Vec<u8>],
        response_full_hashes: &[FullHash],
        cache_duration: &V5Duration,
    ) {
        let use_v5 = self.use_v5();
        // Per `Duration`, non-zero `seconds` and `nanos` must have the same sign,
        // so either field being negative indicates a negative or malformed
        // duration.
        let cache_duration_time_delta = if cache_duration.seconds < 0 || cache_duration.nanos < 0 {
            TimeDelta::from_micros(0)
        } else {
            // `base::Seconds` and `base::Nanoseconds` saturate in C++. The
            // nanoseconds are truncated to microseconds.
            let micros = cache_duration
                .seconds
                .saturating_mul(1_000_000)
                .saturating_add(i64::from(cache_duration.nanos) / 1000);
            TimeDelta::from_micros(micros.min(MAX_CACHE_DURATION_MICROS))
        };
        let expiration_time = self.clock.now() + cache_duration_time_delta;

        // First, wipe all the results for the relevant hash prefixes, and set
        // the latest expiry.
        for hash_prefix in requested_hash_prefixes {
            self.cache.insert(
                hash_prefix.clone(),
                FullHashesAndDetails {
                    expiration_time,
                    full_hash_and_details: Vec::new(),
                },
            );
            log_initial_cache_duration_on_set(&self.histograms, use_v5, cache_duration_time_delta);
        }

        // Then, add all matching and relevant full hashes into the cache.
        // Hash prefixes only sometimes have matching full hashes, so some may
        // remain empty due to the wiping above.
        for fh in response_full_hashes {
            // Narrow down each full hash's results to just the threat types
            // that are relevant for hash-prefix real-time lookups.
            let mut full_hash_to_store = FullHash {
                full_hash: fh.full_hash.clone(),
                ..Default::default()
            };
            for fhd in &fh.full_hash_details {
                if use_v5 || (*self.is_hash_detail_relevant)(fhd) {
                    full_hash_to_store
                        .full_hash_details
                        .push(FullHash_FullHashDetail {
                            threat_type: fhd.threat_type,
                            attributes: fhd.attributes.clone(),
                            ..Default::default()
                        });
                }
            }
            // If none of the threat types were relevant for the full hash,
            // don't store it in the cache.
            if full_hash_to_store.full_hash_details.is_empty() {
                continue;
            }
            // Update the cache with the remaining results for the associated
            // hash prefix. The C++ has NOTREACHED() when the prefix is not in
            // the cache. This port skips the full hash in that case.
            let prefix = hash_prefix_of(&fh.full_hash);
            if let Some(entry) = self.cache.get_mut(prefix) {
                entry.full_hash_and_details.push(full_hash_to_store);
            }
        }
    }

    /// `ClearExpiredResults()`: removes the expired entries, and records the
    /// sizes before the removal.
    fn clear_expired_results(&mut self) {
        let use_v5 = self.use_v5();
        let now = self.clock.now();
        let num_hash_prefixes = self.cache.len();
        let mut num_full_hashes = 0usize;
        self.cache.retain(|_, entry| {
            num_full_hashes += entry.full_hash_and_details.len();
            entry.expiration_time > now
        });
        let (prefix_name, full_hash_name) = if use_v5 {
            (
                "SafeBrowsing.V5Cache.HashPrefixCount",
                "SafeBrowsing.V5Cache.FullHashCount",
            )
        } else {
            (
                "SafeBrowsing.HPRT.Cache.HashPrefixCount",
                "SafeBrowsing.HPRT.Cache.FullHashCount",
            )
        };
        self.histograms.record(
            prefix_name,
            i64::try_from(num_hash_prefixes).unwrap_or(i64::MAX),
        );
        self.histograms.record(
            full_hash_name,
            i64::try_from(num_full_hashes).unwrap_or(i64::MAX),
        );
    }

    /// `CacheArtificialV5SearchHashesLookupVerdict(GURL, ThreatType, bool)`.
    fn cache_artificial_for_url(
        &mut self,
        url: &GURL,
        threat_type: ThreatType,
        is_warn_only: bool,
    ) {
        if !url.is_valid() {
            return;
        }
        HAS_ARTIFICIAL_CACHED_URL.with(|flag| flag.set(true));
        let full_hashes = (*self.url_to_full_hashes)(url);
        let mut hash_prefixes = Vec::new();
        let mut full_hash_objects = Vec::new();
        for full_hash in &full_hashes {
            let prefix = hash_prefix_of(full_hash).to_vec();
            hash_prefixes.push(prefix.clone());
            let mut full_hash_proto = FullHash {
                full_hash: full_hash.clone(),
                ..Default::default()
            };
            // Cache the caller's threat type. For the "safe" case, the absence
            // of full hash details communicates it's safe.
            if threat_type != ThreatType::THREAT_TYPE_UNSPECIFIED {
                let mut details = FullHash_FullHashDetail {
                    threat_type,
                    ..Default::default()
                };
                if is_warn_only {
                    details.attributes.push(ThreatAttribute::CANARY);
                }
                full_hash_proto.full_hash_details.push(details);
            }
            // Look up existing cache entries under this prefix to preserve
            // other full hashes or existing threat details for this full hash.
            let single: BTreeSet<Vec<u8>> = std::iter::once(prefix.clone()).collect();
            let existing = self.search_cache(&single);
            if let Some(existing_full_hashes) = existing.get(&prefix) {
                for fh in existing_full_hashes {
                    if fh.full_hash != *full_hash {
                        // Preserve other full hashes under the same prefix.
                        full_hash_objects.push(fh.clone());
                        continue;
                    }
                    if threat_type == ThreatType::THREAT_TYPE_UNSPECIFIED {
                        // Don't keep the existing cached full hash details if
                        // the caller wants to cache "safe"; "unsafe" is
                        // replaced with "safe".
                        continue;
                    }
                    for detail in &fh.full_hash_details {
                        // Copy over the existing threat types, except for the
                        // caller's threat type which has already been added.
                        if detail.threat_type != threat_type {
                            full_hash_proto.full_hash_details.push(detail.clone());
                        }
                    }
                }
            }
            full_hash_objects.push(full_hash_proto);
        }
        let cache_duration = V5Duration {
            seconds: ARTIFICIAL_VERDICT_DURATION_SECONDS,
            ..Default::default()
        };
        self.cache_search_hashes_response(&hash_prefixes, &full_hash_objects, &cache_duration);
    }

    /// `CacheArtificialV5SearchHashesLookupVerdict(string, bool)`. An empty spec
    /// adds nothing.
    fn cache_artificial_by_spec(&mut self, url_spec: &str, is_unsafe: bool) {
        if url_spec.is_empty() {
            return;
        }
        let url = url_parse_s1::gurl(url_spec);
        let threat_type = if is_unsafe {
            ThreatType::SOCIAL_ENGINEERING
        } else {
            ThreatType::THREAT_TYPE_UNSPECIFIED
        };
        self.cache_artificial_for_url(&url, threat_type, false);
    }

    /// `OnHistoryDeletions()`.
    fn on_history_deletions(&mut self, deletion_info: &DeletionInfo) {
        if !self.use_v5() {
            return;
        }
        if deletion_info.is_all_history() {
            self.cache.clear();
            return;
        }
        // If any hash prefix of a cleared URL is found, wipe it from the cache.
        for row in deletion_info.deleted_rows() {
            if !row.url().is_valid() {
                continue;
            }
            for full_hash in (*self.url_to_full_hashes)(row.url()) {
                self.cache.remove(hash_prefix_of(&full_hash));
            }
        }
    }
}

impl V5SearchHashesCache {
    /// Creates the cache. The clock of the cache is `clock`. The clean-up timer
    /// runs on a queue that the cache creates, which [`Self::task_queue`]
    /// returns, so the owner can move the timer forward. Use
    /// [`Self::new_with_task_queue`] to give both the same time.
    ///
    /// - `history_service_present`: true if a HistoryService exists. The owner
    ///   then calls [`HistoryServiceObserver`] methods on this cache.
    /// - `artificial_unsafe_url`: the value of the command-line switch that marks
    ///   a URL as unsafe in the cache. An empty value adds nothing.
    pub fn new(
        clock: Rc<dyn Clock>,
        features: FeatureList,
        histograms: Histograms,
        url_to_full_hashes: UrlToFullHashes,
        is_hash_detail_relevant: IsHashDetailRelevant,
        history_service_present: bool,
        artificial_unsafe_url: &str,
    ) -> Self {
        Self::build(
            clock,
            TaskQueue::default(),
            features,
            histograms,
            url_to_full_hashes,
            is_hash_detail_relevant,
            history_service_present,
            artificial_unsafe_url,
        )
    }

    /// Creates the cache on `queue`. The clock of the cache is `queue`, so the
    /// clean-up timer and the expiry of the entries use the same time. The
    /// owner moves time forward with [`TaskQueue::fast_forward_by`].
    #[allow(clippy::too_many_arguments)]
    pub fn new_with_task_queue(
        queue: TaskQueue,
        features: FeatureList,
        histograms: Histograms,
        url_to_full_hashes: UrlToFullHashes,
        is_hash_detail_relevant: IsHashDetailRelevant,
        history_service_present: bool,
        artificial_unsafe_url: &str,
    ) -> Self {
        let clock: Rc<dyn Clock> = Rc::new(queue.clone());
        Self::build(
            clock,
            queue,
            features,
            histograms,
            url_to_full_hashes,
            is_hash_detail_relevant,
            history_service_present,
            artificial_unsafe_url,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn build(
        clock: Rc<dyn Clock>,
        queue: TaskQueue,
        features: FeatureList,
        histograms: Histograms,
        url_to_full_hashes: UrlToFullHashes,
        is_hash_detail_relevant: IsHashDetailRelevant,
        history_service_present: bool,
        artificial_unsafe_url: &str,
    ) -> Self {
        let state = Rc::new(RefCell::new(State {
            clock,
            queue,
            features,
            histograms,
            url_to_full_hashes: Rc::from(url_to_full_hashes),
            is_hash_detail_relevant: Rc::from(is_hash_detail_relevant),
            cache: HashMap::new(),
            observing_history_service: history_service_present,
            cleanup_timer: None,
        }));
        schedule_next_clean_up(&state);
        let cache = V5SearchHashesCache { state };
        cache.cache_artificial_unsafe_verdict_from_switch(artificial_unsafe_url);
        cache
    }

    /// `CacheArtificialUnsafeV5SearchHashesLookupVerdictFromSwitch()`. The
    /// switch value is passed in by the owner.
    fn cache_artificial_unsafe_verdict_from_switch(&self, phishing_url: &str) {
        self.state
            .borrow_mut()
            .cache_artificial_by_spec(phishing_url, true);
    }

    /// The queue that runs the clean-up timer.
    pub fn task_queue(&self) -> TaskQueue {
        self.state.borrow().queue.clone()
    }

    /// `has_artificial_cached_url()`: true if an artificial cached URL has been
    /// set on this thread.
    pub fn has_artificial_cached_url() -> bool {
        HAS_ARTIFICIAL_CACHED_URL.with(Cell::get)
    }

    /// `ResetHasArtificialCachedUrlForTesting()`.
    pub fn reset_has_artificial_cached_url_for_testing() {
        HAS_ARTIFICIAL_CACHED_URL.with(|flag| flag.set(false));
    }

    /// Returns a map from each requested hash prefix to its cached result. A
    /// prefix that is not in the cache, or has expired, is not in the map.
    pub fn search_cache(
        &self,
        hash_prefixes: &BTreeSet<Vec<u8>>,
    ) -> HashMap<Vec<u8>, Vec<FullHash>> {
        self.state.borrow().search_cache(hash_prefixes)
    }

    /// Adds the responses to the cache. `cache_duration` is capped at 7 days,
    /// and negative durations are treated as 0 (immediately expired).
    pub fn cache_search_hashes_response(
        &mut self,
        requested_hash_prefixes: &[Vec<u8>],
        response_full_hashes: &[FullHash],
        cache_duration: &V5Duration,
    ) {
        self.state.borrow_mut().cache_search_hashes_response(
            requested_hash_prefixes,
            response_full_hashes,
            cache_duration,
        );
    }

    /// `Shutdown()`: stops the observation of the history service, stops the
    /// clean-up timer, and drops the cache.
    pub fn shutdown(&mut self) {
        let (queue, timer) = {
            let mut st = self.state.borrow_mut();
            st.observing_history_service = false;
            st.cache.clear();
            (st.queue.clone(), st.cleanup_timer.take())
        };
        if let Some(id) = timer {
            queue.cancel(id);
        }
    }

    /// Removes the expired entries from the cache, and records the sizes. The
    /// purpose is memory management. The clean-up timer calls this every
    /// [`CLEAN_UP_INTERVAL_MINUTES`].
    pub fn clear_expired_results(&mut self) {
        self.state.borrow_mut().clear_expired_results();
    }

    /// Adds a cached verdict for a URL and threat type. If `threat_type` is a
    /// threat, existing threat details for the full hash are preserved. If
    /// `threat_type` is `THREAT_TYPE_UNSPECIFIED`, existing threat details are
    /// cleared. `is_warn_only` adds the `CANARY` attribute.
    pub fn cache_artificial_v5_search_hashes_lookup_verdict_for_url(
        &mut self,
        url: &GURL,
        threat_type: ThreatType,
        is_warn_only: bool,
    ) {
        self.state
            .borrow_mut()
            .cache_artificial_for_url(url, threat_type, is_warn_only);
    }

    /// Adds a cached verdict for the URL `url_spec`, which is unsafe (social
    /// engineering) or safe. An empty spec adds nothing.
    pub fn cache_artificial_v5_search_hashes_lookup_verdict(
        &mut self,
        url_spec: &str,
        is_unsafe: bool,
    ) {
        self.state
            .borrow_mut()
            .cache_artificial_by_spec(url_spec, is_unsafe);
    }
}

impl Drop for V5SearchHashesCache {
    /// The C++ timer is destroyed with the cache, which stops it.
    fn drop(&mut self) {
        let (queue, timer) = {
            let mut st = self.state.borrow_mut();
            (st.queue.clone(), st.cleanup_timer.take())
        };
        if let Some(id) = timer {
            queue.cancel(id);
        }
    }
}

impl HistoryServiceObserver for V5SearchHashesCache {
    /// The owner passes the notifications without a HistoryService object, as
    /// the cache does not use it.
    type HistoryService = ();

    /// `OnHistoryDeletions`: removes the entries of the deleted URLs.
    fn on_history_deletions(&mut self, _history_service: &(), deletion_info: &DeletionInfo) {
        self.state.borrow_mut().on_history_deletions(deletion_info);
    }

    /// `HistoryServiceBeingDeleted`: stops observing.
    ///
    /// # Panics
    ///
    /// Panics if the cache is not observing a history service. The C++ has
    /// `CHECK(history_service_observation_.IsObservingSource(history_service))`.
    fn history_service_being_deleted(&mut self, _history_service: &()) {
        let mut st = self.state.borrow_mut();
        assert!(
            st.observing_history_service,
            "HistoryServiceBeingDeleted for a service that is not observed"
        );
        st.observing_history_service = false;
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::rc::Rc;

    use chromium_base::feature::FeatureList;
    use chromium_base::metrics::Histograms;
    use chromium_base::time::{TestClock, TimeDelta};
    use chromium_proto::components::safe_browsing::core::common::proto::safebrowsingv5::{
        Duration as V5Duration, FullHash, FullHash_FullHashDetail, ThreatType,
    };

    use super::*;

    fn cache_with_clock(clock: Rc<TestClock>) -> V5SearchHashesCache {
        V5SearchHashesCache::new(
            clock,
            FeatureList::default(),
            Histograms::default(),
            Box::new(|_url| Vec::new()),
            Box::new(|_detail| true),
            false,
            "",
        )
    }

    fn unsafe_hash(prefix: u8) -> FullHash {
        let mut full_hash = vec![prefix, 0, 0, 0];
        full_hash.resize(32, 7);
        FullHash {
            full_hash,
            full_hash_details: vec![FullHash_FullHashDetail {
                threat_type: ThreatType::MALWARE,
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn cached_entry_expires_after_its_duration() {
        let clock = Rc::new(TestClock::default());
        let mut cache = cache_with_clock(clock.clone());
        let prefix = vec![1, 0, 0, 0];
        let duration = V5Duration {
            seconds: 60,
            ..Default::default()
        };
        cache.cache_search_hashes_response(
            std::slice::from_ref(&prefix),
            &[unsafe_hash(1)],
            &duration,
        );
        let wanted: BTreeSet<Vec<u8>> = std::iter::once(prefix.clone()).collect();
        assert_eq!(
            cache.search_cache(&wanted).get(&prefix).map(Vec::len),
            Some(1)
        );
        clock.advance(TimeDelta::from_secs(61));
        assert!(cache.search_cache(&wanted).is_empty());
    }

    #[test]
    fn cache_duration_is_capped_at_seven_days() {
        let clock = Rc::new(TestClock::default());
        let mut cache = cache_with_clock(clock.clone());
        let prefix = vec![2, 0, 0, 0];
        let duration = V5Duration {
            seconds: 30 * 24 * 60 * 60,
            ..Default::default()
        };
        cache.cache_search_hashes_response(std::slice::from_ref(&prefix), &[], &duration);
        let wanted: BTreeSet<Vec<u8>> = std::iter::once(prefix.clone()).collect();
        clock.advance(TimeDelta::from_secs(6 * 24 * 60 * 60));
        assert!(cache.search_cache(&wanted).contains_key(&prefix));
        clock.advance(TimeDelta::from_secs(2 * 24 * 60 * 60));
        assert!(!cache.search_cache(&wanted).contains_key(&prefix));
    }

    #[test]
    fn negative_duration_is_immediately_expired() {
        let clock = Rc::new(TestClock::default());
        let mut cache = cache_with_clock(clock);
        let prefix = vec![3, 0, 0, 0];
        let duration = V5Duration {
            seconds: -5,
            ..Default::default()
        };
        cache.cache_search_hashes_response(
            std::slice::from_ref(&prefix),
            &[unsafe_hash(3)],
            &duration,
        );
        let wanted: BTreeSet<Vec<u8>> = std::iter::once(prefix.clone()).collect();
        assert!(cache.search_cache(&wanted).is_empty());
    }

    #[test]
    fn artificial_safe_verdict_clears_threat_details() {
        let clock = Rc::new(TestClock::default());
        let mut cache = cache_with_clock(clock);
        let url = url_parse_s1::gurl("https://example.com/");
        let prefix = vec![0, 0, 0, 0];
        let hashes = vec![prefix.clone()];
        cache.state.borrow_mut().url_to_full_hashes = Rc::new(move |_: &GURL| hashes.clone());
        cache.cache_artificial_v5_search_hashes_lookup_verdict_for_url(
            &url,
            ThreatType::MALWARE,
            false,
        );
        assert!(V5SearchHashesCache::has_artificial_cached_url());
        cache.cache_artificial_v5_search_hashes_lookup_verdict_for_url(
            &url,
            ThreatType::THREAT_TYPE_UNSPECIFIED,
            false,
        );
        let wanted: BTreeSet<Vec<u8>> = std::iter::once(vec![0, 0, 0, 0]).collect();
        let results = cache.search_cache(&wanted);
        let stored = results.get(&vec![0, 0, 0, 0]).cloned().unwrap_or_default();
        assert!(stored.iter().all(|fh| fh.full_hash_details.is_empty()));
        V5SearchHashesCache::reset_has_artificial_cached_url_for_testing();
        assert!(!V5SearchHashesCache::has_artificial_cached_url());
    }
}

#[cfg(test)]
mod unittest;
