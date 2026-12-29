// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/ssl/ssl_client_session_cache.{h,cc}`.
//!
//! The cache keeps up to two TLS sessions for each key, and the least
//! recently used key is dropped when the cache is full. The sessions are
//! BoringSSL objects, so they are the [`SslSession`] trait here.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use chromium_base::time::Clock;
use net_base_s1::ip_address::IPAddress;
use net_base_s2::host_port_pair::HostPortPair;
use net_base_s2::proxy_chain::ProxyChain;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_base_s5::privacy_mode::PrivacyMode;
use net_base_s5::session_usage::SessionUsage;

use crate::http_auth_cache::DefaultClock;

/// `SSL_SESSION`: the BoringSSL session, as the calls the cache uses.
pub trait SslSession {
    /// `SSL_SESSION_get_time()`: the time the session was created.
    fn time(&self) -> u64;

    /// `SSL_SESSION_get_timeout()`: the lifetime of the session in seconds.
    fn timeout(&self) -> u32;

    /// `SSL_SESSION_should_be_single_use()`.
    fn should_be_single_use(&self) -> bool;

    /// `SSL_SESSION_copy_without_early_data()`. Returns `None` if the copy
    /// fails, which the C++ code stores as a null session.
    fn copy_without_early_data(&self) -> Option<SslSessionRef>;
}

/// A reference to a session. `bssl::UniquePtr` with `UpRef` is a shared
/// reference here.
pub type SslSessionRef = Rc<dyn SslSession>;

/// The memory limit of the process, as the cache needs it. `base::MemoryLimit`
/// is not ported, so the caller computes the values it needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryPressureThreshold {
    /// The memory limit is above the moderate threshold.
    Above,
    /// The memory limit is at or below the moderate threshold.
    AtOrBelowModerate,
    /// The memory limit is at or below the critical threshold.
    AtOrBelowCritical,
}

/// `SSLClientSessionCache::Config`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    /// The maximum number of entries in the cache.
    pub max_entries: usize,
    /// The number of calls to `lookup` before a new check for expired sessions.
    pub expiration_check_count: usize,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            max_entries: 1024,
            expiration_check_count: 256,
        }
    }
}

/// `SSLClientSessionCache::Key`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Key {
    pub server: HostPortPair,
    pub dest_ip_addr: Option<IPAddress>,
    pub network_anonymization_key: NetworkAnonymizationKey,
    pub privacy_mode: PrivacyMode,
    pub session_usage: SessionUsage,
    pub proxy_chain: ProxyChain,
    pub proxy_chain_index: usize,
}

impl Default for Key {
    fn default() -> Self {
        Self {
            server: HostPortPair::default(),
            dest_ip_addr: None,
            network_anonymization_key: NetworkAnonymizationKey::default(),
            privacy_mode: PrivacyMode::Disabled,
            session_usage: SessionUsage::Destination,
            proxy_chain: ProxyChain::direct(),
            proxy_chain_index: 0,
        }
    }
}

/// `SSLClientSessionCache::Entry`: the latest session of a key, and the one
/// before it if the latest is single use.
#[derive(Clone, Default)]
struct Entry {
    sessions: [Option<SslSessionRef>; 2],
}

impl Entry {
    /// `Push()`: adds a session, and drops the oldest one if two are stored.
    fn push(&mut self, session: Option<SslSessionRef>) {
        if let Some(first) = &self.sessions[0] {
            if first.should_be_single_use() {
                self.sessions[1] = self.sessions[0].take();
            }
        }
        self.sessions[0] = session;
    }

    /// `Pop()`: returns the latest session, and removes it if it is single use.
    fn pop(&mut self) -> Option<SslSessionRef> {
        let session = self.sessions[0].clone()?;
        if session.should_be_single_use() {
            self.sessions[0] = self.sessions[1].take();
            self.sessions[1] = None;
        }
        Some(session)
    }

    /// `ExpireSessions()`: removes expired sessions. Returns true if the entry
    /// can be deleted.
    fn expire_sessions(&mut self, now: i64) -> bool {
        let Some(first) = &self.sessions[0] else {
            return true;
        };
        if is_expired(first.as_ref(), now) {
            return true;
        }
        if let Some(second) = &self.sessions[1] {
            if is_expired(second.as_ref(), now) {
                self.sessions[1] = None;
            }
        }
        false
    }
}

/// `IsExpired()`: whether the session is expired at `now`, with one second of
/// slack for the difference in clocks.
///
/// The bounds are computed with wrapping `u64` arithmetic, as the C++ does:
/// a session time of zero makes the lower bound the largest value, so the
/// session counts as expired.
fn is_expired(session: &dyn SslSession, now: i64) -> bool {
    let Ok(now_u64) = u64::try_from(now) else {
        return true;
    };
    // `now` may be slightly behind the time of BoringSSL. Allow a second.
    let time = session.time();
    now_u64 < time.wrapping_sub(1) || now_u64 >= time.wrapping_add(u64::from(session.timeout()))
}

/// A map with a recency order, the `base::LRUCache` that the cache uses. The
/// least recently used entry is removed when the map is full. A maximum size
/// of zero stores nothing.
#[derive(Clone)]
struct LruCache<K: Ord + Clone, V> {
    max_size: usize,
    // The last use of each entry, as a counter.
    tick: u64,
    map: BTreeMap<K, (u64, V)>,
}

impl<K: Ord + Clone, V> LruCache<K, V> {
    fn new(max_size: usize) -> Self {
        Self {
            max_size,
            tick: 0,
            map: BTreeMap::new(),
        }
    }

    fn len(&self) -> usize {
        self.map.len()
    }

    /// `Get()`: returns the value and moves the entry to the front.
    fn get(&mut self, key: &K) -> Option<&mut V> {
        self.tick = self.tick.wrapping_add(1);
        let tick = self.tick;
        self.map.get_mut(key).map(|(last_use, value)| {
            *last_use = tick;
            value
        })
    }

    /// `Put()` for a key that is not in the cache. Evicts the least recently
    /// used entry if the cache is full. Returns `None` if the maximum size is
    /// zero.
    fn put(&mut self, key: K, value: V) -> Option<&mut V> {
        if self.max_size == 0 {
            return None;
        }
        while self.map.len() >= self.max_size {
            let oldest = self
                .map
                .iter()
                .min_by_key(|(_, (last_use, _))| *last_use)
                .map(|(k, _)| k.clone());
            match oldest {
                Some(k) => {
                    self.map.remove(&k);
                }
                None => break,
            }
        }
        self.tick = self.tick.wrapping_add(1);
        let tick = self.tick;
        self.map.insert(key.clone(), (tick, value));
        self.map.get_mut(&key).map(|(_, value)| value)
    }

    /// `Erase()`.
    fn erase(&mut self, key: &K) {
        self.map.remove(key);
    }

    /// `Clear()`.
    fn clear(&mut self) {
        self.map.clear();
    }

    /// `UpdateMaxSize()`: the least recently used entries are removed if the
    /// new size is smaller.
    fn update_max_size(&mut self, max_size: usize) {
        self.max_size = max_size;
        while self.map.len() > self.max_size {
            let oldest = self
                .map
                .iter()
                .min_by_key(|(_, (last_use, _))| *last_use)
                .map(|(k, _)| k.clone());
            match oldest {
                Some(k) => {
                    self.map.remove(&k);
                }
                None => break,
            }
        }
    }

    /// Keeps the entries for which `keep` returns true. The recency order is
    /// not changed, as the C++ iterates without `Get()`.
    fn retain(&mut self, mut keep: impl FnMut(&K, &mut V) -> bool) {
        self.map.retain(|k, (_, v)| keep(k, v));
    }

    fn max_size(&self) -> usize {
        self.max_size
    }
}

/// `SSLClientSessionCache`: the TLS sessions for resumption.
pub struct SSLClientSessionCache {
    clock: Rc<dyn Clock>,
    generation_number: u64,
    config: Config,
    cache: LruCache<Key, Entry>,
    lookups_since_flush: usize,
}

impl SSLClientSessionCache {
    /// `SSLClientSessionCache(const Config&)`. The clock is the system clock.
    /// The memory consumer registration of the C++ is not made here: the owner
    /// calls [`Self::on_update_memory_limit`] and [`Self::on_release_memory`].
    pub fn new(config: Config) -> Self {
        Self {
            clock: Rc::new(DefaultClock),
            generation_number: 0,
            config,
            cache: LruCache::new(config.max_entries),
            lookups_since_flush: 0,
        }
    }

    /// `IsExpired()`. See the free function of the same name.
    pub fn is_expired(session: &dyn SslSession, now: i64) -> bool {
        is_expired(session, now)
    }

    /// `size()`.
    pub fn size(&self) -> usize {
        self.cache.len()
    }

    /// `max_size()`.
    pub fn max_size(&self) -> usize {
        self.cache.max_size()
    }

    /// `generation_number()`. A socket records the number when it starts, and
    /// passes it to [`Self::insert`].
    pub fn generation_number(&self) -> u64 {
        self.generation_number
    }

    /// `Lookup()`: returns the session of the key and moves the key to the
    /// front. Returns `None` if there is no session, or it is expired.
    pub fn lookup(&mut self, cache_key: &Key) -> Option<SslSessionRef> {
        // Expire stale sessions.
        self.lookups_since_flush += 1;
        if self.lookups_since_flush >= self.config.expiration_check_count {
            self.lookups_since_flush = 0;
            self.flush_expired_sessions();
        }

        let now = self.now();
        let entry = self.cache.get(cache_key)?;
        let session = entry.pop();
        if entry.expire_sessions(now) {
            self.cache.erase(cache_key);
        }
        match session {
            Some(session) if !is_expired(session.as_ref(), now) => Some(session),
            _ => None,
        }
    }

    /// `Insert()`: adds the session to the key. The insert is ignored if the
    /// generation number is not the current one.
    pub fn insert(
        &mut self,
        generation_number: u64,
        cache_key: &Key,
        session: Option<SslSessionRef>,
    ) {
        if generation_number != self.generation_number {
            return;
        }
        if self.cache.get(cache_key).is_none() {
            // Insertion fails if the maximum size is zero. Then nothing is stored.
            if self
                .cache
                .put(cache_key.clone(), Entry::default())
                .is_none()
            {
                return;
            }
        }
        if let Some(entry) = self.cache.get(cache_key) {
            entry.push(session);
        }
    }

    /// `ClearEarlyData()`: replaces the sessions of the key with copies that
    /// have no early data.
    pub fn clear_early_data(&mut self, cache_key: &Key) {
        if let Some(entry) = self.cache.get(cache_key) {
            for session in entry.sessions.iter_mut() {
                if let Some(old) = session.take() {
                    *session = old.copy_without_early_data();
                }
            }
        }
    }

    /// `FlushForServers()`: removes the entries of the servers. The generation
    /// number changes for all keys.
    pub fn flush_for_servers(&mut self, servers: &BTreeSet<HostPortPair>) {
        self.generation_number = self.generation_number.wrapping_add(1);
        self.cache.retain(|key, _| !servers.contains(&key.server));
    }

    /// `Flush()`: removes all entries. Only the insertions of the new
    /// generation are stored.
    pub fn flush(&mut self) {
        self.generation_number = self.generation_number.wrapping_add(1);
        self.cache.clear();
    }

    /// `SetClockForTesting()`.
    pub fn set_clock_for_testing(&mut self, clock: Rc<dyn Clock>) {
        self.clock = clock;
    }

    /// `FlushExpiredSessions()`: removes the expired sessions and the entries
    /// that have no session left.
    fn flush_expired_sessions(&mut self) {
        let now = self.now();
        self.cache.retain(|_, entry| !entry.expire_sessions(now));
    }

    /// `OnUpdateMemoryLimit()`. `stateful_memory_pressure` is
    /// `base::ShouldUseStatefulMemoryPressure()`, and `scaled_max_entries` is
    /// the memory limit scaled to `max_entries`. The size is never reduced.
    pub fn on_update_memory_limit(
        &mut self,
        stateful_memory_pressure: bool,
        scaled_max_entries: usize,
    ) {
        if !stateful_memory_pressure {
            return;
        }
        let size = self.cache.len();
        self.cache.update_max_size(size.max(scaled_max_entries));
    }

    /// `OnReleaseMemory()`. `ignore_memory_pressure` is the state of
    /// `kIgnoreMemoryPressureForSslClientSessionCache`. With stateful memory
    /// pressure the cache shrinks to `scaled_max_entries`. Otherwise, below the
    /// critical threshold it is flushed, and below the moderate threshold the
    /// expired sessions are removed.
    pub fn on_release_memory(
        &mut self,
        ignore_memory_pressure: bool,
        stateful_memory_pressure: bool,
        scaled_max_entries: usize,
        threshold: MemoryPressureThreshold,
    ) {
        if ignore_memory_pressure {
            // The entries are likely to be used again soon, so they are kept.
            return;
        }
        if stateful_memory_pressure {
            self.cache.update_max_size(scaled_max_entries);
            return;
        }
        // The traditional one-shot logic for the legacy memory pressure.
        match threshold {
            MemoryPressureThreshold::AtOrBelowCritical => self.flush(),
            MemoryPressureThreshold::AtOrBelowModerate => self.flush_expired_sessions(),
            MemoryPressureThreshold::Above => {}
        }
    }

    /// `time_t` of the clock.
    fn now(&self) -> i64 {
        self.clock.now().to_time_t()
    }
}

impl Drop for SSLClientSessionCache {
    /// `~SSLClientSessionCache()`: flushes the cache.
    fn drop(&mut self) {
        self.flush();
    }
}
