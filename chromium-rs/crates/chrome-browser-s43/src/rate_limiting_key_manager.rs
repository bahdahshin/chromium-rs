// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/safe_browsing/download_protection/rate_limiting_key_manager.{h,cc}`.
//!
//! The C++ calls `base::Time::Now()`, `crypto::RandBytesAsVector` and
//! `base::FastHash`. Here the caller supplies the clock, the random source and
//! the hash function, as [`Clock`], [`SecureRandom`] and [`FastHash`].

use std::collections::BTreeMap;

use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_base::token::UnguessableToken;
use crypto_s1::random::rand_bytes_as_vector;
use third_party_api::crypto::SecureRandom;

/// `base::FastHash` (`base/hash/hash.cc`). It is not in any crate of this
/// workspace, so the caller supplies it.
pub trait FastHash {
    fn fast_hash(&self, data: &[u8]) -> usize;
}

/// How many random bytes to use as a nonce in generating the key.
const RANDOM_NONCE_LENGTH: usize = 16;

/// One rate-limiting key of a profile: its value, and when it expires.
#[derive(Clone, Debug, PartialEq, Eq)]
struct RateLimitingKey {
    expiry: Time,
    value: String,
}

impl RateLimitingKey {
    /// Creates a key that expires `RateLimitingKeyManager::TIME_TO_LIVE` after
    /// `creation_time`.
    fn new(
        creation_time: Time,
        stable_input: &[u8],
        random: &dyn SecureRandom,
        hash: &dyn FastHash,
    ) -> Self {
        Self {
            expiry: creation_time + RateLimitingKeyManager::TIME_TO_LIVE,
            value: generate_new_value(stable_input, random, hash),
        }
    }

    fn value(&self) -> &str {
        &self.value
    }

    fn is_expired(&self, now: Time) -> bool {
        self.expiry < now
    }
}

/// Generates a new rate_limiting_key value by hashing `stable_input` with a
/// random nonce. The format is subject to change and should not be relied on.
fn generate_new_value(
    stable_input: &[u8],
    random: &dyn SecureRandom,
    hash: &dyn FastHash,
) -> String {
    // Some random bytes, then the stable input.
    let mut bytes = rand_bytes_as_vector(random, RANDOM_NONCE_LENGTH);
    bytes.extend_from_slice(stable_input);
    // Hash the whole thing and output it as a decimal string, as PRIuS does.
    hash.fast_hash(&bytes).to_string()
}

/// Manages the rate_limiting_key values of the profiles, for the
/// `ClientDownloadRequest.rate_limiting_key` field. The values are kept in
/// memory only, and each one is used for [`RateLimitingKeyManager::TIME_TO_LIVE`].
pub struct RateLimitingKeyManager {
    /// The stable input used in generating the keys.
    stable_input: Vec<u8>,
    /// The most recent key of each profile. Expired entries are removed
    /// whenever a new key is inserted.
    rate_limiting_keys: BTreeMap<UnguessableToken, RateLimitingKey>,
    clock: Box<dyn Clock>,
    random: Box<dyn SecureRandom>,
    hash: Box<dyn FastHash>,
}

impl RateLimitingKeyManager {
    /// How long each rate_limiting_key value may be used for.
    pub const TIME_TO_LIVE: TimeDelta = TimeDelta::from_minutes(15);

    /// Creates a manager with no keys. `stable_input` is cached and used to
    /// generate all new keys.
    pub fn new(
        stable_input: &[u8],
        clock: Box<dyn Clock>,
        random: Box<dyn SecureRandom>,
        hash: Box<dyn FastHash>,
    ) -> Self {
        Self {
            stable_input: stable_input.to_vec(),
            rate_limiting_keys: BTreeMap::new(),
            clock,
            random,
            hash,
        }
    }

    /// Returns a non-expired rate_limiting_key value for the profile with the
    /// given `profile_id`.
    pub fn get_current_rate_limiting_key(&mut self, profile_id: UnguessableToken) -> &str {
        let now = self.clock.now();
        let needs_new_key = match self.rate_limiting_keys.get(&profile_id) {
            Some(key) => key.is_expired(now),
            None => true,
        };
        if needs_new_key {
            self.garbage_collect_expired(now);
            let key = RateLimitingKey::new(
                now,
                &self.stable_input,
                self.random.as_ref(),
                self.hash.as_ref(),
            );
            // The expired keys are gone, so this profile has no key here.
            self.rate_limiting_keys.insert(profile_id, key);
        }
        self.rate_limiting_keys
            .get(&profile_id)
            .map_or("", RateLimitingKey::value)
    }

    /// Deletes any expired keys.
    fn garbage_collect_expired(&mut self, now: Time) {
        self.rate_limiting_keys
            .retain(|_, key| !key.is_expired(now));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;
    use std::cell::Cell;
    use std::rc::Rc;

    /// A random source that gives different bytes on every call. Clones share
    /// the state, so that two managers do not repeat each other's nonces.
    #[derive(Clone)]
    struct CountingRandom(Rc<Cell<u64>>);

    impl SecureRandom for CountingRandom {
        fn fill(&self, out: &mut [u8]) {
            for byte in out.iter_mut() {
                let state = self.0.get().wrapping_add(0x9E37_79B9_7F4A_7C15);
                self.0.set(state);
                *byte = (state >> 56) as u8;
            }
        }
    }

    /// Stands in for `base::FastHash` (FNV-1a). The tests only compare keys for
    /// equality, so any hash that depends on every byte serves.
    struct Fnv;

    impl FastHash for Fnv {
        fn fast_hash(&self, data: &[u8]) -> usize {
            let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
            for &byte in data {
                hash ^= u64::from(byte);
                hash = hash.wrapping_mul(0x0100_0000_01b3);
            }
            hash as usize
        }
    }

    fn manager_with(
        clock: &TestClock,
        random: &CountingRandom,
        stable_input: &[u8],
    ) -> RateLimitingKeyManager {
        RateLimitingKeyManager::new(
            stable_input,
            Box::new(clock.clone()),
            Box::new(random.clone()),
            Box::new(Fnv),
        )
    }

    fn token(low: u64) -> UnguessableToken {
        UnguessableToken::deserialize(0, low).expect("non-zero token")
    }

    #[test]
    fn time_to_live_is_fifteen_minutes() {
        assert_eq!(
            TimeDelta::from_minutes(15),
            RateLimitingKeyManager::TIME_TO_LIVE
        );
    }

    #[test]
    fn generates_unique_keys() {
        let clock = TestClock::default();
        let random = CountingRandom(Rc::new(Cell::new(1)));
        let mut manager = manager_with(&clock, &random, b"stable_input");
        let key1 = manager.get_current_rate_limiting_key(token(1)).to_owned();
        let key2 = manager.get_current_rate_limiting_key(token(2)).to_owned();
        assert!(!key1.is_empty());
        assert!(!key2.is_empty());
        assert_ne!(key1, key2);
    }

    #[test]
    fn returns_same_key_for_same_profile() {
        let clock = TestClock::default();
        let random = CountingRandom(Rc::new(Cell::new(1)));
        let mut manager = manager_with(&clock, &random, b"stable_input");
        let key1 = manager.get_current_rate_limiting_key(token(1)).to_owned();
        let key1_again = manager.get_current_rate_limiting_key(token(1)).to_owned();
        assert_eq!(key1, key1_again);
    }

    #[test]
    fn returns_same_key_for_same_profile_before_expiry() {
        let clock = TestClock::default();
        let random = CountingRandom(Rc::new(Cell::new(1)));
        let mut manager = manager_with(&clock, &random, b"stable_input");
        let key1 = manager.get_current_rate_limiting_key(token(1)).to_owned();
        clock.advance(TimeDelta::from_secs(450));
        let key1_again = manager.get_current_rate_limiting_key(token(1)).to_owned();
        assert_eq!(key1, key1_again);
    }

    #[test]
    fn returns_new_keys_for_same_profile_after_expiry() {
        let clock = TestClock::default();
        let random = CountingRandom(Rc::new(Cell::new(1)));
        let mut manager = manager_with(&clock, &random, b"stable_input");
        let key1 = manager.get_current_rate_limiting_key(token(1)).to_owned();
        clock.advance(TimeDelta::from_secs(990));
        let key1_new = manager.get_current_rate_limiting_key(token(1)).to_owned();
        clock.advance(TimeDelta::from_secs(990));
        let key1_newer = manager.get_current_rate_limiting_key(token(1)).to_owned();
        assert_ne!(key1, key1_new);
        assert_ne!(key1, key1_newer);
        assert_ne!(key1_new, key1_newer);
    }

    #[test]
    fn different_instances_generate_unique_keys() {
        let clock = TestClock::default();
        let random = CountingRandom(Rc::new(Cell::new(1)));
        let mut manager1 = manager_with(&clock, &random, b"stable_input");
        let manager1_key1 = manager1.get_current_rate_limiting_key(token(1)).to_owned();
        // A different instance with the same stable input still makes new keys.
        let mut manager2 = manager_with(&clock, &random, b"stable_input");
        let manager2_key1 = manager2.get_current_rate_limiting_key(token(1)).to_owned();
        // So does one with a different stable input.
        let mut manager3 = manager_with(&clock, &random, b"different_stable_input");
        let manager3_key1 = manager3.get_current_rate_limiting_key(token(1)).to_owned();
        assert_ne!(manager1_key1, manager2_key1);
        assert_ne!(manager2_key1, manager3_key1);
        assert_ne!(manager1_key1, manager3_key1);
    }
}
