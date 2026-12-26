// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/metrics/structured/lib/key_data.{h,cc}`: the per-project keys
//! that hash metric names and values for structured metrics.
//!
//! The C++ uses the global clock, random numbers and crypto. Here the caller
//! gives them: `clock`, `random` and `primitives`. The storage of the keys is a
//! [`KeyData::StorageDelegate`] that the caller gives too.
//!
//! Where the C++ `CHECK` fails, [`KeyData::id`] and [`KeyData::hmac_metric`]
//! return 0, which is the documented error result here.

use std::rc::Rc;

use chromium_base::strings::hex_encode;
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_base::token::Random;
use chromium_proto::components::metrics::structured::lib::proto::key::KeyProto;
use crypto_s1::hash::sha256;
use crypto_s1::hmac::sign_sha256;
use crypto_s1::primitives::Primitives;

use super::key_util::KEY_SIZE;

/// Storage for the keys, one per project name hash.
pub trait StorageDelegate {
    /// Whether the storage has been read, so that keys can be used.
    fn is_ready(&self) -> bool;

    /// The key for `project_name_hash`, if there is one.
    fn get_key(&self, project_name_hash: u64) -> Option<&KeyProto>;

    /// Stores a key for `project_name_hash`, with its last rotation and its
    /// rotation period.
    fn upsert_key(
        &mut self,
        project_name_hash: u64,
        last_key_rotation: TimeDelta,
        key_rotation_period: TimeDelta,
    );

    /// Deletes all keys.
    fn purge(&mut self);
}

/// The first eight bytes of `bytes`, read in native byte order. Missing bytes
/// are zero. `base::U64FromNativeEndian` is given at least 8 bytes.
fn u64_from_native_endian(bytes: &[u8]) -> u64 {
    let mut out = [0u8; 8];
    for (out, byte) in out.iter_mut().zip(bytes) {
        *out = *byte;
    }
    u64::from_ne_bytes(out)
}

/// `HashToHex`: the native-endian bytes of `hash`, in hex.
fn hash_to_hex(hash: u64) -> String {
    hex_encode(&hash.to_ne_bytes())
}

/// `InDays()` of a `TimeDelta`, saturated to `int`.
fn in_days(delta: TimeDelta) -> i32 {
    delta
        .in_days()
        .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

/// `KeyData`: the keys of the projects, kept in `storage_delegate`.
pub struct KeyData {
    storage_delegate: Box<dyn StorageDelegate>,
    clock: Rc<dyn Clock>,
    random: Rc<dyn Random>,
    primitives: Rc<dyn Primitives>,
}

impl KeyData {
    /// Creates the keys over `storage_delegate`. The current time comes from
    /// `clock`, random numbers from `random`, and the hashes from `primitives`.
    pub fn new(
        storage_delegate: Box<dyn StorageDelegate>,
        clock: Rc<dyn Clock>,
        random: Rc<dyn Random>,
        primitives: Rc<dyn Primitives>,
    ) -> Self {
        Self {
            storage_delegate,
            clock,
            random,
            primitives,
        }
    }

    /// `NowInDays()`: the days since the Unix epoch, now.
    fn now_in_days(&self) -> i32 {
        in_days(self.clock.now() - Time::UNIX_EPOCH)
    }

    /// `KeyData::HmacMetric`: the first 8 bytes of the HMAC of the metric's
    /// value, with the key of the project. Returns 0 if the storage is not
    /// ready, or if the key is missing or of the wrong size.
    pub fn hmac_metric(
        &mut self,
        project_name_hash: u64,
        metric_name_hash: u64,
        value: &[u8],
        key_rotation_period: TimeDelta,
    ) -> u64 {
        if !self.storage_delegate.is_ready() {
            return 0;
        }

        // Retrieve the key for `project_name_hash`.
        self.ensure_key_updated(project_name_hash, key_rotation_period);
        let Some(key) = self.get_key_bytes(project_name_hash) else {
            return 0;
        };

        // Compute and return the digest.
        let mut salted_value = hash_to_hex(metric_name_hash).into_bytes();
        salted_value.extend_from_slice(value);
        let hmac = sign_sha256(self.primitives.as_ref(), &key, &salted_value);
        u64_from_native_endian(&hmac)
    }

    /// `KeyData::Id`: the first 8 bytes of the SHA-256 of the key of the
    /// project. Returns 0 if the storage is not ready, or if the key is missing
    /// or of the wrong size.
    pub fn id(&mut self, project_name_hash: u64, key_rotation_period: TimeDelta) -> u64 {
        if !self.storage_delegate.is_ready() {
            return 0;
        }

        // Retrieve the key for `project_name_hash`.
        self.ensure_key_updated(project_name_hash, key_rotation_period);
        let Some(key) = self.get_key_bytes(project_name_hash) else {
            return 0;
        };

        // Compute and return the hash.
        let hash = sha256(self.primitives.as_ref(), &key);
        u64_from_native_endian(&hash)
    }

    /// `KeyData::LastKeyRotation`: when the key of the project was last
    /// rotated, or `None` if there is no key.
    pub fn last_key_rotation(&self, project_name_hash: u64) -> Option<TimeDelta> {
        let key = self.storage_delegate.get_key(project_name_hash)?;
        Some(TimeDelta::from_days(key.last_rotation()))
    }

    /// `KeyData::GetKeyAgeInWeeks`: the whole weeks since the last rotation, or
    /// `None` if there is no key.
    pub fn get_key_age_in_weeks(&self, project_name_hash: u64) -> Option<i32> {
        let last_rotation = self.last_key_rotation(project_name_hash)?;
        let now = self.now_in_days();
        let days_since_rotation = now.wrapping_sub(in_days(last_rotation));
        Some(days_since_rotation / 7)
    }

    /// `KeyData::Purge`: deletes all keys.
    pub fn purge(&mut self) {
        self.storage_delegate.purge();
    }

    /// `KeyData::EnsureKeyUpdated`: creates the key of the project if it is
    /// missing or has never been rotated, and rotates it if it is outdated.
    ///
    /// # Panics
    ///
    /// Panics if the storage is not ready. The callers check this first.
    fn ensure_key_updated(&mut self, project_name_hash: u64, key_rotation_period: TimeDelta) {
        assert!(
            self.storage_delegate.is_ready(),
            "the key storage is not ready"
        );

        let now = i64::from(self.now_in_days());
        let key_rotation_period_days = i64::from(in_days(key_rotation_period));
        // The last rotation of the key, if there is a key.
        let key_last_rotation = self
            .storage_delegate
            .get_key(project_name_hash)
            .map(KeyProto::last_rotation);

        // Generate or rotate key.
        match key_last_rotation {
            None | Some(0) => {
                // If the key does not exist, generate a new one. Set the last
                // rotation to a uniformly selected day between today and
                // `key_rotation_period` days ago, to uniformly distribute users
                // amongst rotation cohorts.
                let rotation_seed = self
                    .random
                    .int_in(0, saturate_to_i32(key_rotation_period_days - 1));
                self.storage_delegate.upsert_key(
                    project_name_hash,
                    TimeDelta::from_days(now - i64::from(rotation_seed)),
                    key_rotation_period,
                );
            }
            Some(last_rotation) if now.wrapping_sub(last_rotation) > key_rotation_period_days => {
                // If the key is outdated, generate a new one. Update the last
                // rotation such that the user stays in the same cohort.
                //
                // If the max key rotation period has changed, the new rotation
                // period is used to decide whether the key should be rotated.
                //
                // A rotation period of zero is not a rotation: the C++ divides
                // by it, and here the key is kept.
                let difference = now.wrapping_sub(last_rotation);
                let Some(remainder) = difference.checked_rem(key_rotation_period_days) else {
                    return;
                };
                // The C++ stores this in an `int`, which truncates.
                let new_last_rotation = (now - remainder) as i32;
                self.storage_delegate.upsert_key(
                    project_name_hash,
                    TimeDelta::from_days(i64::from(new_last_rotation)),
                    key_rotation_period,
                );
            }
            Some(_) => {}
        }
    }

    /// `KeyData::GetKeyBytes`: the key of the project, if there is one of the
    /// right size. The key is copied out, as the storage may change it.
    fn get_key_bytes(&self, project_name_hash: u64) -> Option<Vec<u8>> {
        // Re-fetch the key after keys are rotated.
        let key = self.storage_delegate.get_key(project_name_hash)?;

        // Return the key unless it is the wrong size.
        let key_string = key.key();
        if key_string.len() != KEY_SIZE {
            return None;
        }
        Some(key_string.as_bytes().to_vec())
    }
}

/// Saturates an `i64` to the range of `int`, as `saturated_cast` does.
fn saturate_to_i32(value: i64) -> i32 {
    value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::rc::Rc;

    use chromium_base::time::{TestClock, Time, TimeDelta};
    use chromium_base::token::Random;
    use chromium_proto::components::metrics::structured::lib::proto::key::KeyProto;
    use crypto_s1::reference::ReferencePrimitives;

    use super::{KeyData, StorageDelegate};

    /// Storage that keeps the keys in memory, and records the upserts.
    #[derive(Default)]
    struct MemoryStorage {
        ready: bool,
        keys: BTreeMap<u64, KeyProto>,
        upserts: Rc<RefCell<Vec<(u64, TimeDelta, TimeDelta)>>>,
    }

    impl StorageDelegate for MemoryStorage {
        fn is_ready(&self) -> bool {
            self.ready
        }

        fn get_key(&self, project_name_hash: u64) -> Option<&KeyProto> {
            self.keys.get(&project_name_hash)
        }

        fn upsert_key(
            &mut self,
            project_name_hash: u64,
            last_key_rotation: TimeDelta,
            key_rotation_period: TimeDelta,
        ) {
            self.upserts.borrow_mut().push((
                project_name_hash,
                last_key_rotation,
                key_rotation_period,
            ));
            let key = self.keys.entry(project_name_hash).or_default();
            key.last_rotation = Some(last_key_rotation.in_days());
            key.rotation_period = Some(key_rotation_period.in_days());
        }

        fn purge(&mut self) {
            self.keys.clear();
        }
    }

    /// Random numbers that always give the same `int_in` answer.
    struct FixedRandom(i32);

    impl Random for FixedRandom {
        fn next_u64(&self) -> u64 {
            0
        }

        fn int_in(&self, _min: i32, _max: i32) -> i32 {
            self.0
        }
    }

    /// A day, `days` after the Unix epoch.
    fn day(days: i64) -> Time {
        Time::UNIX_EPOCH + TimeDelta::from_days(days)
    }

    fn key_data(storage: MemoryStorage, clock: &TestClock, seed: i32) -> KeyData {
        KeyData::new(
            Box::new(storage),
            Rc::new(clock.clone()),
            Rc::new(FixedRandom(seed)),
            Rc::new(ReferencePrimitives),
        )
    }

    fn key_proto(key: &str, last_rotation: i64) -> KeyProto {
        KeyProto {
            key: Some(key.to_string()),
            last_rotation: Some(last_rotation),
            rotation_period: Some(30),
            ..KeyProto::default()
        }
    }

    const PROJECT: u64 = 7;
    const KEY: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn id_is_zero_when_storage_is_not_ready() {
        let clock = TestClock::default();
        clock.set_now(day(100));
        let mut data = key_data(MemoryStorage::default(), &clock, 0);
        assert_eq!(data.id(PROJECT, TimeDelta::from_days(30)), 0);
        assert_eq!(
            data.hmac_metric(PROJECT, 1, b"value", TimeDelta::from_days(30)),
            0
        );
    }

    #[test]
    fn missing_key_is_created_with_seed_days_ago() {
        let clock = TestClock::default();
        clock.set_now(day(100));
        let upserts = Rc::new(RefCell::new(Vec::new()));
        let storage = MemoryStorage {
            ready: true,
            upserts: upserts.clone(),
            ..MemoryStorage::default()
        };
        let mut data = key_data(storage, &clock, 5);

        // The key has no content yet, so the id is 0 after the key is made.
        assert_eq!(data.id(PROJECT, TimeDelta::from_days(30)), 0);
        assert_eq!(
            upserts.borrow().as_slice(),
            &[(PROJECT, TimeDelta::from_days(95), TimeDelta::from_days(30))]
        );
    }

    #[test]
    fn zero_last_rotation_is_rotated_as_missing() {
        let clock = TestClock::default();
        clock.set_now(day(100));
        let upserts = Rc::new(RefCell::new(Vec::new()));
        let mut storage = MemoryStorage {
            ready: true,
            upserts: upserts.clone(),
            ..MemoryStorage::default()
        };
        storage.keys.insert(PROJECT, key_proto(KEY, 0));
        let mut data = key_data(storage, &clock, 0);

        data.id(PROJECT, TimeDelta::from_days(30));
        assert_eq!(
            upserts.borrow().as_slice(),
            &[(PROJECT, TimeDelta::from_days(100), TimeDelta::from_days(30))]
        );
    }

    #[test]
    fn outdated_key_keeps_its_cohort() {
        // The key was rotated 90 days ago, and the period is 7 days. 90 modulo
        // 7 is 6, so the last rotation moves back to 94 days.
        let clock = TestClock::default();
        clock.set_now(day(100));
        let upserts = Rc::new(RefCell::new(Vec::new()));
        let mut storage = MemoryStorage {
            ready: true,
            upserts: upserts.clone(),
            ..MemoryStorage::default()
        };
        storage.keys.insert(PROJECT, key_proto(KEY, 10));
        let mut data = key_data(storage, &clock, 0);

        data.id(PROJECT, TimeDelta::from_days(7));
        assert_eq!(
            upserts.borrow().as_slice(),
            &[(PROJECT, TimeDelta::from_days(94), TimeDelta::from_days(7))]
        );
    }

    #[test]
    fn current_key_is_not_rotated() {
        let clock = TestClock::default();
        clock.set_now(day(100));
        let upserts = Rc::new(RefCell::new(Vec::new()));
        let mut storage = MemoryStorage {
            ready: true,
            upserts: upserts.clone(),
            ..MemoryStorage::default()
        };
        storage.keys.insert(PROJECT, key_proto(KEY, 100));
        let mut data = key_data(storage, &clock, 0);

        assert_eq!(
            data.id(PROJECT, TimeDelta::from_days(30)),
            8_569_021_439_594_574_142
        );
        assert!(upserts.borrow().is_empty());
    }

    #[test]
    fn hmac_metric_uses_the_hex_of_the_metric_name() {
        let clock = TestClock::default();
        clock.set_now(day(100));
        let mut storage = MemoryStorage {
            ready: true,
            ..MemoryStorage::default()
        };
        storage.keys.insert(PROJECT, key_proto(KEY, 100));
        let mut data = key_data(storage, &clock, 0);

        assert_eq!(
            data.hmac_metric(
                PROJECT,
                0x0102_0304_0506_0708,
                b"value",
                TimeDelta::from_days(30)
            ),
            12_716_006_094_874_578_444
        );
    }

    #[test]
    fn key_of_the_wrong_size_gives_zero() {
        let clock = TestClock::default();
        clock.set_now(day(100));
        let mut storage = MemoryStorage {
            ready: true,
            ..MemoryStorage::default()
        };
        storage.keys.insert(PROJECT, key_proto("short", 100));
        let mut data = key_data(storage, &clock, 0);

        assert_eq!(data.id(PROJECT, TimeDelta::from_days(30)), 0);
    }

    #[test]
    fn last_rotation_and_age_in_weeks() {
        let clock = TestClock::default();
        clock.set_now(day(100));
        let mut storage = MemoryStorage {
            ready: true,
            ..MemoryStorage::default()
        };
        storage.keys.insert(PROJECT, key_proto(KEY, 79));
        let data = key_data(storage, &clock, 0);

        assert_eq!(
            data.last_key_rotation(PROJECT),
            Some(TimeDelta::from_days(79))
        );
        assert_eq!(data.last_key_rotation(8), None);
        // 21 days since the rotation is 3 weeks.
        assert_eq!(data.get_key_age_in_weeks(PROJECT), Some(3));
        assert_eq!(data.get_key_age_in_weeks(8), None);
    }

    #[test]
    fn purge_removes_the_keys() {
        let clock = TestClock::default();
        clock.set_now(day(100));
        let mut storage = MemoryStorage {
            ready: true,
            ..MemoryStorage::default()
        };
        storage.keys.insert(PROJECT, key_proto(KEY, 79));
        let mut data = key_data(storage, &clock, 0);

        data.purge();
        assert_eq!(data.last_key_rotation(PROJECT), None);
    }
}
