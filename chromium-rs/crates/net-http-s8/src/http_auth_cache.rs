// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_auth_cache.{h,cc}`.
//!
//! The cache is a sorted vector of `(key, entry)` pairs. The order of the
//! vector is the order of the C++ `std::multimap`, including the position of
//! equal keys: a new entry with an existing key goes after the existing ones.
//! The eviction and the lookup order depend on that order.

use std::collections::BTreeSet;
use std::ops::Range;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Instant;

use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use net_base_s4::auth::AuthCredentials;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_http_s7::http_auth::auth::{Scheme, Target};
use url_parse_s1::Url;
use url_s2::gurl::GURL;
use url_s3::scheme_host_port::SchemeHostPort;

/// `base::DefaultClock` and `base::DefaultTickClock`: the system clocks.
/// Wall time comes from `SystemTime`, and ticks from a monotonic `Instant`
/// measured from the first call.
#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultClock;

fn process_start() -> &'static Instant {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now)
}

impl Clock for DefaultClock {
    fn now(&self) -> Time {
        let micros = match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
            Ok(d) => i64::try_from(d.as_micros()).unwrap_or(i64::MAX),
            Err(_) => 0,
        };
        Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
    }

    fn now_ticks(&self) -> TimeTicks {
        let micros = i64::try_from(process_start().elapsed().as_micros()).unwrap_or(i64::MAX);
        TimeTicks::default() + TimeDelta::from_micros(micros)
    }
}

/// `GetParentDirectory`. Returns the part of `path` up to and including its
/// last slash. A path without a slash (the empty proxy path) is returned as is.
fn get_parent_directory(path: &str) -> String {
    match path.rfind('/') {
        None => path.to_owned(),
        Some(last_slash) => path[..last_slash + 1].to_owned(),
    }
}

/// `IsEnclosingPath`. `container` is empty or ends with a slash.
fn is_enclosing_path(container: &str, path: &str) -> bool {
    (container.is_empty() && path.is_empty())
        || (!container.is_empty() && path.starts_with(container))
}

/// `CheckSchemeHostPortIsValid` (DCHECK only): returns whether the value is
/// valid and has an http, https, ws or wss scheme.
fn scheme_host_port_is_valid(scheme_host_port: &SchemeHostPort) -> bool {
    scheme_host_port.is_valid()
        && matches!(
            scheme_host_port.scheme(),
            b"http" | b"https" | b"ws" | b"wss"
        )
}

/// `CheckPathIsValid` (DCHECK only).
fn path_is_valid(path: &str) -> bool {
    path.is_empty() || path.starts_with('/')
}

/// An authentication realm entry.
#[derive(Clone, Debug)]
pub struct Entry {
    scheme_host_port: SchemeHostPort,
    realm: String,
    scheme: Scheme,
    auth_challenge: Vec<u8>,
    credentials: AuthCredentials,
    pub(crate) nonce_count: i32,
    // The paths that define the realm's protection space. The front is the
    // most recently added path, as with `push_front` in the C++ list.
    pub(crate) paths: std::collections::VecDeque<String>,
    creation_time_ticks: TimeTicks,
    last_use_time_ticks: TimeTicks,
    creation_time: Time,
}

impl Entry {
    /// `Entry()`. The C++ default constructor is private, so only the cache
    /// creates entries.
    pub(crate) fn new() -> Self {
        Self {
            scheme_host_port: SchemeHostPort::default(),
            realm: String::new(),
            // `HttpAuth::AUTH_SCHEME_MAX` is not a scheme. The cache sets the
            // scheme before the entry is visible.
            scheme: Scheme::Basic,
            auth_challenge: Vec::new(),
            credentials: AuthCredentials::default(),
            nonce_count: 0,
            paths: std::collections::VecDeque::new(),
            creation_time_ticks: TimeTicks::default(),
            last_use_time_ticks: TimeTicks::default(),
            creation_time: Time::default(),
        }
    }

    /// `scheme_host_port()`: the server.
    pub fn scheme_host_port(&self) -> &SchemeHostPort {
        &self.scheme_host_port
    }

    /// `realm()`: the case-sensitive realm string of the challenge.
    pub fn realm(&self) -> &str {
        &self.realm
    }

    /// `scheme()`: the authentication scheme of the challenge.
    pub fn scheme(&self) -> Scheme {
        self.scheme
    }

    /// `auth_challenge()`: the authentication challenge.
    pub fn auth_challenge(&self) -> &[u8] {
        &self.auth_challenge
    }

    /// `credentials()`: the login credentials.
    pub fn credentials(&self) -> &AuthCredentials {
        &self.credentials
    }

    /// `IncrementNonceCount()`: returns the new count.
    pub fn increment_nonce_count(&mut self) -> i32 {
        self.nonce_count = self.nonce_count.wrapping_add(1);
        self.nonce_count
    }

    /// `UpdateStaleChallenge()`: replaces the challenge and resets the nonce
    /// count.
    pub fn update_stale_challenge(&mut self, auth_challenge: &[u8]) {
        self.auth_challenge = auth_challenge.to_vec();
        self.nonce_count = 1;
    }

    /// `IsEqualForTesting()`. The paths are compared as sets.
    pub fn is_equal_for_testing(&self, other: &Entry) -> bool {
        if self.scheme_host_port() != other.scheme_host_port() {
            return false;
        }
        if self.realm() != other.realm() {
            return false;
        }
        if self.scheme() != other.scheme() {
            return false;
        }
        if self.auth_challenge() != other.auth_challenge() {
            return false;
        }
        if !self.credentials().equals(other.credentials()) {
            return false;
        }
        let lhs: BTreeSet<&str> = self.paths.iter().map(String::as_str).collect();
        let rhs: BTreeSet<&str> = other.paths.iter().map(String::as_str).collect();
        lhs == rhs
    }

    /// `AddPath()`. Adds the parent directory of `path` unless an enclosing
    /// path is already present. Paths enclosed by the new one are removed.
    pub(crate) fn add_path(&mut self, path: &str) {
        let parent_dir = get_parent_directory(path);
        if !self.has_enclosing_path(&parent_dir, None) {
            // Remove any entries that have been subsumed by the new entry.
            self.paths.retain(|x| !is_enclosing_path(&parent_dir, x));
            // Failsafe to prevent unbounded memory growth of the cache.
            if self.paths.len() >= MAX_NUM_PATHS_PER_REALM_ENTRY {
                self.paths.pop_back();
            }
            // Add new path.
            self.paths.push_front(parent_dir);
        }
    }

    /// `HasEnclosingPath()`. Returns true if `dir` is in the realm's
    /// protection space, and sets `path_len` to the length of the enclosing
    /// path if it is given. A found path moves up by one place in the list,
    /// so frequently used paths come first.
    pub(crate) fn has_enclosing_path(&mut self, dir: &str, path_len: Option<&mut usize>) -> bool {
        let found = self.paths.iter().position(|p| is_enclosing_path(p, dir));
        match found {
            None => false,
            Some(index) => {
                if let Some(path_len) = path_len {
                    if let Some(p) = self.paths.get(index) {
                        *path_len = p.len();
                    }
                }
                if index > 0 {
                    self.paths.swap(index, index - 1);
                }
                true
            }
        }
    }
}

/// `HttpAuthCache::kMaxNumPathsPerRealmEntry`.
pub const MAX_NUM_PATHS_PER_REALM_ENTRY: usize = 10;

/// `HttpAuthCache::kMaxNumRealmEntries`.
pub const MAX_NUM_REALM_ENTRIES: usize = 20;

/// `HttpAuthCache::EntryMapKey`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct EntryMapKey {
    scheme_host_port: SchemeHostPort,
    target: Target,
    // Empty unless the target is `AUTH_SERVER` and the cache keys server
    // entries by network anonymization key.
    network_anonymization_key: NetworkAnonymizationKey,
}

impl EntryMapKey {
    fn new(
        scheme_host_port: &SchemeHostPort,
        target: Target,
        network_anonymization_key: &NetworkAnonymizationKey,
        key_server_entries_by_network_anonymization_key: bool,
    ) -> Self {
        let network_anonymization_key =
            if target == Target::Server && key_server_entries_by_network_anonymization_key {
                network_anonymization_key.clone()
            } else {
                NetworkAnonymizationKey::default()
            };
        Self {
            scheme_host_port: scheme_host_port.clone(),
            target,
            network_anonymization_key,
        }
    }
}

/// `HttpAuthCache`: the HTTP authentication identities and challenges.
///
/// For each (scheme_host_port, realm, scheme) triple the cache stores an
/// [`Entry`]. Entries are found by (origin, realm, scheme) or by (origin, path).
pub struct HttpAuthCache {
    tick_clock: Rc<dyn Clock>,
    clock: Rc<dyn Clock>,
    key_server_entries_by_network_anonymization_key: bool,
    // Sorted by key, as a `std::multimap`. Equal keys keep insertion order.
    entries: Vec<(EntryMapKey, Entry)>,
}

impl HttpAuthCache {
    /// `HttpAuthCache(bool)`. The clocks are the system clocks.
    pub fn new(key_server_entries_by_network_anonymization_key: bool) -> Self {
        Self {
            tick_clock: Rc::new(DefaultClock),
            clock: Rc::new(DefaultClock),
            key_server_entries_by_network_anonymization_key,
            entries: Vec::new(),
        }
    }

    /// `SetKeyServerEntriesByNetworkAnonymizationKey()`. A change deletes all
    /// server entries.
    pub fn set_key_server_entries_by_network_anonymization_key(
        &mut self,
        key_server_entries_by_network_anonymization_key: bool,
    ) {
        if self.key_server_entries_by_network_anonymization_key
            == key_server_entries_by_network_anonymization_key
        {
            return;
        }
        self.key_server_entries_by_network_anonymization_key =
            key_server_entries_by_network_anonymization_key;
        self.entries.retain(|(key, _)| key.target != Target::Server);
    }

    /// `key_server_entries_by_network_anonymization_key()`.
    pub fn key_server_entries_by_network_anonymization_key(&self) -> bool {
        self.key_server_entries_by_network_anonymization_key
    }

    /// `Lookup()`: finds the entry for the realm and scheme of a server. A
    /// found entry moves up in the list of entries of the server.
    pub fn lookup(
        &mut self,
        scheme_host_port: &SchemeHostPort,
        target: Target,
        realm: &str,
        scheme: Scheme,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) -> Option<&mut Entry> {
        let index = self.lookup_entry_index(
            scheme_host_port,
            target,
            realm,
            scheme,
            network_anonymization_key,
        )?;
        self.entries.get_mut(index).map(|(_, entry)| entry)
    }

    /// `LookupByPath()`: finds the entry on the server whose protection space
    /// includes `path`. The longest enclosing path wins.
    pub fn lookup_by_path(
        &mut self,
        scheme_host_port: &SchemeHostPort,
        target: Target,
        network_anonymization_key: &NetworkAnonymizationKey,
        path: &str,
    ) -> Option<&mut Entry> {
        debug_assert!(scheme_host_port_is_valid(scheme_host_port));
        debug_assert!(path_is_valid(path));
        // RFC 2617 section 2: a client assumes that all paths at or deeper
        // than the last symbolic element of the Request-URI are in the same
        // protection space.
        let parent_dir = get_parent_directory(path);
        let range = self.equal_range(&EntryMapKey::new(
            scheme_host_port,
            target,
            network_anonymization_key,
            self.key_server_entries_by_network_anonymization_key,
        ));
        let mut best_match: Option<usize> = None;
        let mut best_match_length: usize = 0;
        for index in range {
            let Some((_, entry)) = self.entries.get_mut(index) else {
                continue;
            };
            let mut len = 0usize;
            if entry.has_enclosing_path(&parent_dir, Some(&mut len))
                && (best_match.is_none() || len > best_match_length)
            {
                best_match = Some(index);
                best_match_length = len;
            }
        }
        let now = self.tick_clock.now_ticks();
        let index = best_match?;
        let (_, entry) = self.entries.get_mut(index)?;
        entry.last_use_time_ticks = now;
        Some(entry)
    }

    /// `Add()`: adds an entry, or updates the one for the same realm and
    /// scheme so that its paths are kept. `path` joins the paths of the entry.
    #[allow(clippy::too_many_arguments)]
    pub fn add(
        &mut self,
        scheme_host_port: &SchemeHostPort,
        target: Target,
        realm: &str,
        scheme: Scheme,
        network_anonymization_key: &NetworkAnonymizationKey,
        auth_challenge: &[u8],
        credentials: &AuthCredentials,
        path: &str,
    ) -> &mut Entry {
        let index = self.add_index(
            scheme_host_port,
            target,
            realm,
            scheme,
            network_anonymization_key,
            auth_challenge,
            credentials,
            path,
        );
        // `add_index` returns the index of an entry that it has just stored.
        &mut self.entries[index].1
    }

    /// The body of `Add()`. Returns the index of the entry in `entries`.
    #[allow(clippy::too_many_arguments)]
    fn add_index(
        &mut self,
        scheme_host_port: &SchemeHostPort,
        target: Target,
        realm: &str,
        scheme: Scheme,
        network_anonymization_key: &NetworkAnonymizationKey,
        auth_challenge: &[u8],
        credentials: &AuthCredentials,
        path: &str,
    ) -> usize {
        debug_assert!(scheme_host_port_is_valid(scheme_host_port));
        debug_assert!(path_is_valid(path));
        let now_ticks = self.tick_clock.now_ticks();
        // Check for an existing entry. It is re-used if present.
        let found = self.lookup_entry_index(
            scheme_host_port,
            target,
            realm,
            scheme,
            network_anonymization_key,
        );
        let index = match found {
            Some(index) => index,
            None => {
                // Failsafe to prevent unbounded memory growth of the cache.
                // Eviction happens only when the cache is full.
                if self.entries.len() >= MAX_NUM_REALM_ENTRIES {
                    self.evict_least_recently_used_entry();
                }
                let key = EntryMapKey::new(
                    scheme_host_port,
                    target,
                    network_anonymization_key,
                    self.key_server_entries_by_network_anonymization_key,
                );
                let mut entry = Entry::new();
                entry.scheme_host_port = scheme_host_port.clone();
                entry.realm = realm.to_owned();
                entry.scheme = scheme;
                entry.creation_time_ticks = now_ticks;
                entry.creation_time = self.clock.now();
                // Insert after the equal keys, as `std::multimap::insert` does.
                let position = self.upper_bound(&key);
                self.entries.insert(position, (key, entry));
                position
            }
        };
        let (_, entry) = &mut self.entries[index];
        entry.auth_challenge = auth_challenge.to_vec();
        entry.credentials = credentials.clone();
        entry.nonce_count = 1;
        entry.add_path(path);
        entry.last_use_time_ticks = now_ticks;
        index
    }

    /// `Remove()`: removes the entry if the cached credentials match.
    pub fn remove(
        &mut self,
        scheme_host_port: &SchemeHostPort,
        target: Target,
        realm: &str,
        scheme: Scheme,
        network_anonymization_key: &NetworkAnonymizationKey,
        credentials: &AuthCredentials,
    ) -> bool {
        let Some(index) = self.lookup_entry_index(
            scheme_host_port,
            target,
            realm,
            scheme,
            network_anonymization_key,
        ) else {
            return false;
        };
        let matches = self
            .entries
            .get(index)
            .is_some_and(|(_, entry)| credentials.equals(&entry.credentials));
        if matches {
            self.entries.remove(index);
            return true;
        }
        false
    }

    /// `ClearEntriesAddedBetween()`. Clears the entries created at or after
    /// `begin_time` and before `end_time`, and whose URL `url_matcher`
    /// accepts. With the minimum and maximum times and no matcher, all
    /// entries are cleared. Returns true if any entry was cleared.
    pub fn clear_entries_added_between(
        &mut self,
        begin_time: Time,
        end_time: Time,
        url_matcher: Option<&dyn Fn(&GURL) -> bool>,
    ) -> bool {
        if begin_time == min_time() && end_time == Time::MAX && url_matcher.is_none() {
            return self.clear_all_entries();
        }
        let num_entries_before = self.entries.len();
        self.entries.retain(|(_, entry)| {
            let in_range = entry.creation_time >= begin_time && entry.creation_time < end_time;
            if !in_range {
                return true;
            }
            let matches = match url_matcher {
                Some(matcher) => matcher(&entry.scheme_host_port.get_url(&Url::default())),
                None => true,
            };
            // Keep the entry unless it is in range and matches.
            !matches
        });
        self.entries.len() != num_entries_before
    }

    /// `ClearAllEntries()`. Returns true if any entry was cleared.
    pub fn clear_all_entries(&mut self) -> bool {
        if self.entries.is_empty() {
            return false;
        }
        self.entries.clear();
        true
    }

    /// `UpdateStaleChallenge()`: replaces the challenge of a stale digest
    /// entry. Returns false if there is no matching entry.
    pub fn update_stale_challenge(
        &mut self,
        scheme_host_port: &SchemeHostPort,
        target: Target,
        realm: &str,
        scheme: Scheme,
        network_anonymization_key: &NetworkAnonymizationKey,
        auth_challenge: &[u8],
    ) -> bool {
        let Some(index) = self.lookup_entry_index(
            scheme_host_port,
            target,
            realm,
            scheme,
            network_anonymization_key,
        ) else {
            return false;
        };
        let now = self.tick_clock.now_ticks();
        let Some((_, entry)) = self.entries.get_mut(index) else {
            return false;
        };
        entry.update_stale_challenge(auth_challenge);
        entry.last_use_time_ticks = now;
        true
    }

    /// `CopyProxyEntriesFrom()`: copies the proxy entries of `other`. The
    /// paths are copied in the same order, and so is the nonce count.
    pub fn copy_proxy_entries_from(&mut self, other: &HttpAuthCache) {
        for (key, e) in &other.entries {
            // Skip non-proxy entries.
            if key.target != Target::Proxy {
                continue;
            }
            // Proxy entries have an empty network anonymization key.
            debug_assert!(key.network_anonymization_key == NetworkAnonymizationKey::default());
            // The paths list is never empty for a stored entry.
            let Some(last_path) = e.paths.back() else {
                continue;
            };
            // Add an entry with one of the original entry's paths.
            let index = self.add_index(
                &e.scheme_host_port,
                key.target,
                &e.realm,
                e.scheme,
                &key.network_anonymization_key,
                &e.auth_challenge,
                &e.credentials,
                last_path,
            );
            // Copy all other paths.
            let Some((_, entry)) = self.entries.get_mut(index) else {
                continue;
            };
            for path in e.paths.iter().rev().skip(1) {
                entry.add_path(path);
            }
            // Copy the nonce count, for digest authentication.
            entry.nonce_count = e.nonce_count;
        }
    }

    /// `GetEntriesSizeForTesting()`.
    pub fn get_entries_size_for_testing(&self) -> usize {
        self.entries.len()
    }

    /// `set_tick_clock_for_testing()`.
    pub fn set_tick_clock_for_testing(&mut self, tick_clock: Rc<dyn Clock>) {
        self.tick_clock = tick_clock;
    }

    /// `set_clock_for_testing()`.
    pub fn set_clock_for_testing(&mut self, clock: Rc<dyn Clock>) {
        self.clock = clock;
    }

    /// The range of `entries` whose key equals `key`.
    fn equal_range(&self, key: &EntryMapKey) -> Range<usize> {
        let start = self.entries.partition_point(|(k, _)| k < key);
        let end = self.entries.partition_point(|(k, _)| k <= key);
        start..end
    }

    /// The position after the last entry whose key is at most `key`.
    fn upper_bound(&self, key: &EntryMapKey) -> usize {
        self.entries.partition_point(|(k, _)| k <= key)
    }

    /// `LookupEntryIt()`: the index of the entry for the realm and scheme.
    /// A found entry gets its last use time set.
    fn lookup_entry_index(
        &mut self,
        scheme_host_port: &SchemeHostPort,
        target: Target,
        realm: &str,
        scheme: Scheme,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) -> Option<usize> {
        debug_assert!(scheme_host_port_is_valid(scheme_host_port));
        let range = self.equal_range(&EntryMapKey::new(
            scheme_host_port,
            target,
            network_anonymization_key,
            self.key_server_entries_by_network_anonymization_key,
        ));
        let now = self.tick_clock.now_ticks();
        for index in range {
            let Some((_, entry)) = self.entries.get_mut(index) else {
                continue;
            };
            if entry.scheme == scheme && entry.realm == realm {
                entry.last_use_time_ticks = now;
                return Some(index);
            }
        }
        None
    }

    /// `EvictLeastRecentlyUsedEntry()`. The first entry with the earliest
    /// last use time is removed. Does nothing if the cache is empty, where the
    /// C++ `CHECK` would crash.
    fn evict_least_recently_used_entry(&mut self) {
        let now_ticks = self.tick_clock.now_ticks();
        let mut oldest: Option<usize> = None;
        let mut oldest_last_use_time_ticks = now_ticks;
        for (index, (_, entry)) in self.entries.iter().enumerate() {
            if entry.last_use_time_ticks < oldest_last_use_time_ticks || oldest.is_none() {
                oldest = Some(index);
                oldest_last_use_time_ticks = entry.last_use_time_ticks;
            }
        }
        if let Some(index) = oldest {
            self.entries.remove(index);
        }
    }
}

/// `base::Time::Min()`: the smallest time.
fn min_time() -> Time {
    Time::from_origin(TimeDelta::MIN)
}
