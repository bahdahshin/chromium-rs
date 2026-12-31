// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of `net/dns/host_resolver_cache.h` and
//! `net/dns/host_resolver_cache.cc`: the cache that the host resolver uses to
//! save earlier results.
//!
//! The C++ `std::multimap` keeps entries with equal keys in insertion order.
//! Here the map holds a `Vec` of entries for each key, in insertion order, so
//! that "most recently added first" is the reverse of the `Vec`.

use std::collections::BTreeMap;
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use chromium_base::feature::FeatureList;
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_base::value::{Dict, Value};
use device_fido_s7::host_resolver_internal_result::{HostResolverInternalResult, ResultFields};
use net_base_s1::registry_controlled_domain::SuffixSet;
use net_base_s2::ip_endpoint::InterfaceNames;
use net_base_s3::network_handle::{NetworkHandle, INVALID_NETWORK_HANDLE};
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_dns_s1::dns_query_type::DnsQueryType;
use net_dns_s1::host_resolver_source::{
    host_resolver_source_from_value, to_value as source_to_value, HostResolverSource,
};
use third_party_api::icu::Idna;
use url_4::component::Component;
use url_s1::url_canon::{CanonHostInfo, Family};
use url_s2::url_canon_stdstring::StdStringCanonOutput;
use url_s2::url_util::UrlFunctions;
use url_s3::url_canon_host::canonicalize_host_verbose;

const NAK_KEY: &str = "network_anonymization_key";
const SOURCE_KEY: &str = "source";
const SECURE_KEY: &str = "secure";
const RESULT_KEY: &str = "result";
const STALENESS_GENERATION_KEY: &str = "staleness_generation";
const MAX_ENTRIES_KEY: &str = "max_entries";
const ENTRIES_KEY: &str = "entries";
const TARGET_NETWORK_KEY: &str = "target_network";

/// `base::DefaultClock` and `base::DefaultTickClock`: the system clock, and a
/// monotonic clock that starts at the first call.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Time {
        let since_epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let micros = i64::try_from(since_epoch.as_micros()).unwrap_or(i64::MAX);
        Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
    }

    fn now_ticks(&self) -> TimeTicks {
        static START: OnceLock<Instant> = OnceLock::new();
        let start = START.get_or_init(Instant::now);
        let micros = i64::try_from(start.elapsed().as_micros()).unwrap_or(i64::MAX);
        TimeTicks::default() + TimeDelta::from_micros(micros)
    }
}

/// `HostResolverCache::StaleLookupResult`.
#[derive(Clone, Copy, Debug)]
pub struct StaleLookupResult<'a> {
    /// The result that was found.
    pub result: &'a HostResolverInternalResult,
    /// Time since the result's TTL has expired. `None` if not expired.
    pub expired_by: Option<TimeDelta>,
    /// True if the result is stale due to a call to
    /// [`HostResolverCache::make_all_results_stale`].
    pub stale_by_generation: bool,
}

impl StaleLookupResult<'_> {
    /// `IsStale()`: stale by generation, or expired.
    pub fn is_stale(&self) -> bool {
        self.stale_by_generation || self.expired_by.is_some()
    }
}

/// `HostResolverCache::Key`: the domain name, the anonymization key and the
/// target network. The derived order is the order of the C++ `std::tie`
/// comparison.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    /// The bytes of the canonical name, which need not be UTF-8.
    domain_name: Vec<u8>,
    network_anonymization_key: NetworkAnonymizationKey,
    target_network: NetworkHandle,
}

/// `HostResolverCache::Entry`.
#[derive(Debug)]
struct Entry {
    result: Box<HostResolverInternalResult>,
    source: HostResolverSource,
    secure: bool,
    /// The `staleness_generation_` value when this entry was created. The entry
    /// is stale if this does not match the current value.
    staleness_generation: i32,
}

impl Entry {
    fn new(
        result: Box<HostResolverInternalResult>,
        source: HostResolverSource,
        secure: bool,
        staleness_generation: i32,
    ) -> Self {
        Self {
            result,
            source,
            secure,
            staleness_generation,
        }
    }

    /// `Entry::IsStale`.
    fn is_stale(&self, now: Time, now_ticks: TimeTicks, current_staleness_generation: i32) -> bool {
        self.staleness_generation != current_staleness_generation
            || is_negative(self.time_until_expiration(now, now_ticks))
    }

    /// `Entry::TimeUntilExpiration`.
    ///
    /// # Panics
    ///
    /// If the result has neither an expiration nor a timed expiration. The
    /// C++ `DCHECK` also fails.
    fn time_until_expiration(&self, now: Time, now_ticks: TimeTicks) -> TimeDelta {
        if let Some(expiration) = self.result.expiration() {
            expiration - now_ticks
        } else {
            let timed = self
                .result
                .timed_expiration()
                .expect("a cached result has a timed expiration");
            timed - now
        }
    }
}

fn is_negative(delta: TimeDelta) -> bool {
    delta.in_micros() < 0
}

/// The magnitude of a time delta: `base::TimeDelta::magnitude()`.
fn magnitude(delta: TimeDelta) -> TimeDelta {
    TimeDelta::from_micros(delta.in_micros().saturating_abs())
}

/// Whether an entry matches the criteria of a lookup. This is the filter of
/// `LookupInternal()`, applied to one entry.
fn entry_matches(
    entry: &Entry,
    query_type: DnsQueryType,
    source: HostResolverSource,
    secure: Option<bool>,
) -> bool {
    (query_type == DnsQueryType::Unspecified
        || entry.result.query_type() == DnsQueryType::Unspecified
        || query_type == entry.result.query_type())
        && (source == HostResolverSource::Any || source == entry.source)
        && secure.is_none_or(|secure| secure == entry.secure)
}

/// The parameters of `HostResolverCache::Set` that are not the key.
#[derive(Clone, Copy, Debug)]
struct SetOptions {
    source: HostResolverSource,
    secure: bool,
    /// Whether matching entries are replaced, or the new one is dropped.
    replace_existing: bool,
    staleness_generation: i32,
}

/// Cache used by `HostResolverManager` to save previously resolved information.
///
/// The C++ constructor takes two clocks. Here one [`Clock`] gives both the wall
/// clock and the monotonic clock. The C++ `url::CanonicalizeHostVerbose` uses
/// the ICU library, which here is the [`Idna`] trait given to the constructor.
pub struct HostResolverCache {
    /// Entries, by key. Entries with the same key are in insertion order.
    entries: BTreeMap<Key, Vec<Entry>>,
    max_entries: usize,
    /// Number of times `make_all_results_stale()` has been called.
    staleness_generation: i32,
    clock: Box<dyn Clock>,
    idna: Box<dyn Idna>,
}

impl HostResolverCache {
    /// `HostResolverCache::HostResolverCache`.
    ///
    /// # Panics
    ///
    /// If `max_results` is zero. The C++ `DCHECK_GT` also fails.
    pub fn new(max_results: usize, clock: Box<dyn Clock>, idna: Box<dyn Idna>) -> Self {
        assert!(max_results > 0, "the cache needs room for an entry");
        Self {
            entries: BTreeMap::new(),
            max_entries: max_results,
            staleness_generation: 0,
            clock,
            idna,
        }
    }

    /// The number of entries, over all keys.
    fn len(&self) -> usize {
        self.entries.values().map(Vec::len).sum()
    }

    /// `HostResolverCache::Lookup`: an active (non-stale) cached result that
    /// matches the criteria. `None` on a cache miss.
    ///
    /// `query_type` `Unspecified`, `source` `Any` or `secure` `None` are
    /// wildcards. Among several matches the most secure result wins, then the
    /// most recently set one.
    pub fn lookup(
        &self,
        domain_name: &str,
        network_anonymization_key: &NetworkAnonymizationKey,
        target_network: NetworkHandle,
        query_type: DnsQueryType,
        source: HostResolverSource,
        secure: Option<bool>,
    ) -> Option<&HostResolverInternalResult> {
        let candidates = self.lookup_internal(
            domain_name,
            network_anonymization_key,
            target_network,
            query_type,
            source,
            secure,
        );

        // Get the most secure, last-matching (which is first in the list
        // returned by lookup_internal()) non-expired result.
        let now_ticks = self.clock.now_ticks();
        let now = self.clock.now();
        let mut most_secure_result = None;
        for candidate in candidates {
            debug_assert!(candidate.result.timed_expiration().is_some());

            if candidate.is_stale(now, now_ticks, self.staleness_generation) {
                continue;
            }

            // If the candidate is secure, or all results are insecure, no need
            // to check any more.
            if candidate.secure || !secure.unwrap_or(true) {
                return Some(&*candidate.result);
            } else if most_secure_result.is_none() {
                most_secure_result = Some(&*candidate.result);
            }
        }

        most_secure_result
    }

    /// `HostResolverCache::LookupStale`: like [`HostResolverCache::lookup`],
    /// but may return a stale result. Among several matches, active results
    /// win, then the least stale by generation, then the least stale by
    /// expiration, then the most secure, then the most recently set one.
    pub fn lookup_stale(
        &self,
        domain_name: &str,
        network_anonymization_key: &NetworkAnonymizationKey,
        target_network: NetworkHandle,
        query_type: DnsQueryType,
        source: HostResolverSource,
        secure: Option<bool>,
    ) -> Option<StaleLookupResult<'_>> {
        let candidates = self.lookup_internal(
            domain_name,
            network_anonymization_key,
            target_network,
            query_type,
            source,
            secure,
        );

        // Get the least expired, most secure result.
        let now_ticks = self.clock.now_ticks();
        let now = self.clock.now();
        let mut best_match: Option<&Entry> = None;
        let mut best_match_time_until_expiration = TimeDelta::default();
        for candidate in candidates {
            debug_assert!(candidate.result.timed_expiration().is_some());

            let candidate_time_until_expiration = candidate.time_until_expiration(now, now_ticks);
            let candidate_stale = candidate.is_stale(now, now_ticks, self.staleness_generation);

            if !candidate_stale && (candidate.secure || !secure.unwrap_or(true)) {
                // If a non-stale candidate is secure, or all results are
                // insecure, no need to check any more.
                best_match = Some(candidate);
                best_match_time_until_expiration = candidate_time_until_expiration;
                break;
            }

            let replace = match best_match {
                None => true,
                Some(best) => {
                    let best_stale = best.is_stale(now, now_ticks, self.staleness_generation);
                    (!candidate_stale && best_stale)
                        || candidate.staleness_generation > best.staleness_generation
                        || (candidate.staleness_generation == best.staleness_generation
                            && candidate_time_until_expiration > best_match_time_until_expiration)
                        || (candidate.staleness_generation == best.staleness_generation
                            && candidate_time_until_expiration == best_match_time_until_expiration
                            && candidate.secure
                            && !best.secure)
                }
            };
            if replace {
                best_match = Some(candidate);
                best_match_time_until_expiration = candidate_time_until_expiration;
            }
        }

        let best = best_match?;
        let expired_by = if is_negative(best_match_time_until_expiration) {
            Some(magnitude(best_match_time_until_expiration))
        } else {
            None
        };
        Some(StaleLookupResult {
            result: &best.result,
            expired_by,
            stale_by_generation: best.staleness_generation != self.staleness_generation,
        })
    }

    /// `HostResolverCache::Set`: stores the result, replacing any previous
    /// entries that match the same criteria.
    ///
    /// # Panics
    ///
    /// If the result has no timed expiration. The C++ `DCHECK` also fails.
    pub fn set(
        &mut self,
        result: Box<HostResolverInternalResult>,
        network_anonymization_key: &NetworkAnonymizationKey,
        target_network: NetworkHandle,
        source: HostResolverSource,
        secure: bool,
    ) {
        let options = SetOptions {
            source,
            secure,
            replace_existing: true,
            staleness_generation: self.staleness_generation,
        };
        self.set_internal(result, network_anonymization_key, target_network, options);
    }

    /// `HostResolverCache::MakeAllResultsStale`.
    pub fn make_all_results_stale(&mut self) {
        self.staleness_generation += 1;
    }

    /// `HostResolverCache::Serialize`: serializes the results that are still of
    /// value after a restore. Results with a transient anonymization key, and
    /// results for a specific network, are left out.
    pub fn serialize(&self, names: &dyn InterfaceNames) -> Value {
        // When serializing for persistence, we are not interested in entries
        // that cannot be used once they will be restored.
        self.serialize_entries(names, /*serialize_non_persistable_parameters=*/ false)
    }

    /// `HostResolverCache::RestoreFromValue`. Results already in the cache are
    /// preferred, and restoring stops at the maximum size. Restored results are
    /// stale by generation. Entries whose anonymization key can no longer be
    /// read are skipped.
    ///
    /// Returns false if `value` is malformed.
    ///
    /// # Panics
    ///
    /// If the cache is over its maximum size after the restore. The C++
    /// `CHECK_LE` also fails.
    pub fn restore_from_value<D: UrlFunctions>(
        &mut self,
        value: &Value,
        names: &dyn InterfaceNames,
        url_functions: &D,
        graph: &dyn SuffixSet,
        features: &FeatureList,
    ) -> bool {
        let Value::List(list) = value else {
            return false;
        };

        for list_value in list {
            // Simply stop on reaching max size rather than attempting to figure
            // out if any current entries should be evicted over the deserialized
            // entries.
            if self.len() == self.max_entries {
                return true;
            }

            let Value::Dict(dict) = list_value else {
                return false;
            };

            let Some(anonymization_key_value) = dict.get(NAK_KEY) else {
                return false;
            };
            let Some(anonymization_key) = NetworkAnonymizationKey::from_value(
                url_functions,
                graph,
                features,
                anonymization_key_value,
            ) else {
                // The key may be from an older version of Chrome, and use a
                // format or values that are no longer supported. Skip just this
                // entry, rather than failing to restore the whole cache.
                continue;
            };

            let Some(source) = dict
                .get(SOURCE_KEY)
                .and_then(host_resolver_source_from_value)
            else {
                return false;
            };

            let Some(secure) = dict.get(SECURE_KEY).and_then(Value::as_bool) else {
                return false;
            };

            let Some(result) = dict
                .get(RESULT_KEY)
                .and_then(|result_value| {
                    HostResolverInternalResult::from_value(result_value, names, &*self.idna)
                })
                .filter(|result| result.timed_expiration().is_some())
            else {
                return false;
            };

            // `staleness_generation_ - 1` to make the entry stale by generation.
            let options = SetOptions {
                source,
                secure,
                replace_existing: false,
                staleness_generation: self.staleness_generation - 1,
            };
            self.set_internal(
                Box::new(result),
                &anonymization_key,
                INVALID_NETWORK_HANDLE,
                options,
            );
        }

        assert!(self.len() <= self.max_entries, "the cache is over its size");
        true
    }

    /// `HostResolverCache::SerializeForLogging`: all entries, including those
    /// with transient anonymization keys, and the cache-wide data. This cannot
    /// be restored with [`HostResolverCache::restore_from_value`].
    ///
    /// # Panics
    ///
    /// If the maximum size does not fit in an `i32`. The C++ `checked_cast`
    /// also fails.
    pub fn serialize_for_logging(&self, names: &dyn InterfaceNames) -> Value {
        let max_entries =
            i32::try_from(self.max_entries).expect("the maximum size of the cache fits in an int");
        let mut dict = Dict::new();
        dict.insert(MAX_ENTRIES_KEY.to_owned(), Value::Int(max_entries));
        dict.insert(
            STALENESS_GENERATION_KEY.to_owned(),
            Value::Int(self.staleness_generation),
        );

        // Include all entries for debugging purposes, even those. Restoring from
        // this serialization is not supported.
        dict.insert(
            ENTRIES_KEY.to_owned(),
            self.serialize_entries(names, /*serialize_non_persistable_parameters=*/ true),
        );

        Value::Dict(dict)
    }

    /// `HostResolverCache::AtMaxSizeForTesting`.
    pub fn at_max_size_for_testing(&self) -> bool {
        self.len() >= self.max_entries
    }

    /// `HostResolverCache::size_for_testing`.
    pub fn size_for_testing(&self) -> usize {
        self.len()
    }

    /// `HostResolverCache::LookupInternal`: all matching entries, from the most
    /// recently added to the least recent.
    fn lookup_internal(
        &self,
        domain_name: &str,
        network_anonymization_key: &NetworkAnonymizationKey,
        target_network: NetworkHandle,
        query_type: DnsQueryType,
        source: HostResolverSource,
        secure: Option<bool>,
    ) -> Vec<&Entry> {
        let key = self.canonical_key(domain_name, network_anonymization_key, target_network);
        let Some(list) = self.entries.get(&key) else {
            return Vec::new();
        };
        list.iter()
            .rev()
            .filter(|entry| entry_matches(entry, query_type, source, secure))
            .collect()
    }

    /// The key that `LookupInternal()` searches. The domain name is
    /// canonicalized as the URL library does, so that names that differ only in
    /// case or in IDN form find the same entries.
    fn canonical_key(
        &self,
        domain_name: &str,
        network_anonymization_key: &NetworkAnonymizationKey,
        target_network: NetworkHandle,
    ) -> Key {
        let input = domain_name.as_bytes();
        let mut canonicalized = Vec::new();
        let mut output = StdStringCanonOutput::new(&mut canonicalized);
        let mut host_info = CanonHostInfo::default();
        let host = Component::new(0, i32::try_from(input.len()).unwrap_or(i32::MAX));
        canonicalize_host_verbose(&*self.idna, input, &host, &mut output, &mut host_info);

        // For performance, when canonicalization can't canonicalize, the input
        // is used as it is.
        let domain_name = if host_info.family == Family::Neutral {
            output.complete();
            canonicalized
        } else {
            input.to_vec()
        };

        Key {
            domain_name,
            network_anonymization_key: network_anonymization_key.clone(),
            target_network,
        }
    }

    /// `HostResolverCache::Set` with all parameters.
    ///
    /// # Panics
    ///
    /// If the result has no timed expiration, or if the cache is over its size
    /// after eviction. The C++ `DCHECK` and `CHECK_LE` also fail.
    fn set_internal(
        &mut self,
        result: Box<HostResolverInternalResult>,
        network_anonymization_key: &NetworkAnonymizationKey,
        target_network: NetworkHandle,
        options: SetOptions,
    ) {
        let SetOptions {
            source,
            secure,
            replace_existing,
            staleness_generation,
        } = options;
        // Result must have at least a timed expiration to be a cacheable result.
        assert!(
            result.timed_expiration().is_some(),
            "a cached result needs a timed expiration"
        );

        let query_type = result.query_type();
        let lookup_key = self.canonical_key(
            result.domain_name(),
            network_anonymization_key,
            target_network,
        );
        let matches = |entry: &Entry| entry_matches(entry, query_type, source, Some(secure));
        let has_matches = self
            .entries
            .get(&lookup_key)
            .is_some_and(|list| list.iter().any(matches));

        if has_matches && !replace_existing {
            // Matches already present that are not to be replaced.
            return;
        }

        if let Some(list) = self.entries.get_mut(&lookup_key) {
            list.retain(|entry| !matches(entry));
            if list.is_empty() {
                self.entries.remove(&lookup_key);
            }
        }

        let key = Key {
            domain_name: result.domain_name().as_bytes().to_vec(),
            network_anonymization_key: network_anonymization_key.clone(),
            target_network,
        };
        self.entries.entry(key).or_default().push(Entry::new(
            result,
            source,
            secure,
            staleness_generation,
        ));

        if self.len() > self.max_entries {
            self.evict_entries();
        }
    }

    /// `HostResolverCache::EvictEntries`: removes all stale entries, or if none
    /// is stale, the soonest-to-expire, least-secure entry.
    ///
    /// # Panics
    ///
    /// If nothing can be removed. The C++ `CHECK` also fails.
    fn evict_entries(&mut self) {
        let now_ticks = self.clock.now_ticks();
        let now = self.clock.now();
        let generation = self.staleness_generation;

        // First remove the stale entries.
        let mut stale_found = false;
        for list in self.entries.values_mut() {
            let before = list.len();
            list.retain(|entry| !entry.is_stale(now, now_ticks, generation));
            stale_found |= list.len() != before;
        }
        self.entries.retain(|_, list| !list.is_empty());

        if !stale_found {
            // Then find the soonest-to-expire entry, and among ties the one
            // that is not secure.
            let mut soonest_time_till_expiration = TimeDelta::MAX;
            let mut best_for_removal: Option<(Key, usize)> = None;
            let mut best_secure = false;
            for (key, list) in &self.entries {
                for (index, entry) in list.iter().enumerate() {
                    let time_till_expiration = entry.time_until_expiration(now, now_ticks);
                    let is_better = best_for_removal.is_none()
                        || time_till_expiration < soonest_time_till_expiration
                        || (time_till_expiration == soonest_time_till_expiration
                            && best_secure
                            && !entry.secure);
                    if is_better {
                        soonest_time_till_expiration = time_till_expiration;
                        best_for_removal = Some((key.clone(), index));
                        best_secure = entry.secure;
                    }
                }
            }
            let (key, index) =
                best_for_removal.expect("an entry is removed when the cache is full");
            if let Some(list) = self.entries.get_mut(&key) {
                list.remove(index);
                if list.is_empty() {
                    self.entries.remove(&key);
                }
            }
        }

        assert!(self.len() <= self.max_entries, "the cache is over its size");
    }

    /// `HostResolverCache::SerializeEntries`.
    fn serialize_entries(
        &self,
        names: &dyn InterfaceNames,
        serialize_non_persistable_parameters: bool,
    ) -> Value {
        let mut list = Vec::new();

        for (key, entries) in &self.entries {
            for entry in entries {
                let mut dict = Dict::new();

                if serialize_non_persistable_parameters {
                    dict.insert(
                        STALENESS_GENERATION_KEY.to_owned(),
                        Value::Int(entry.staleness_generation),
                    );
                }

                let anonymization_key_value = match key.network_anonymization_key.to_value() {
                    Some(value) => value,
                    None if !serialize_non_persistable_parameters => continue,
                    // If the caller does not care about anonymization keys that
                    // can be serialized and restored, the serialization is only
                    // for logging.
                    None => Value::String(format!(
                        "Non-persistable network anonymization key: {}",
                        key.network_anonymization_key.to_debug_string()
                    )),
                };

                if !serialize_non_persistable_parameters
                    && key.target_network != INVALID_NETWORK_HANDLE
                {
                    // Don't save entries associated with a specific network.
                    continue;
                }

                dict.insert(NAK_KEY.to_owned(), anonymization_key_value);
                dict.insert(SOURCE_KEY.to_owned(), source_to_value(entry.source));
                dict.insert(SECURE_KEY.to_owned(), Value::Bool(entry.secure));
                dict.insert(RESULT_KEY.to_owned(), entry.result.to_value(names));

                if serialize_non_persistable_parameters {
                    dict.insert(
                        TARGET_NETWORK_KEY.to_owned(),
                        Value::String(key.target_network.to_string()),
                    );
                }

                list.push(Value::Dict(dict));
            }
        }

        Value::List(list)
    }
}

#[cfg(test)]
mod tests;
