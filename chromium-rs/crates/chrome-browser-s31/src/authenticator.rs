// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/child_accounts/parent_access_code/authenticator.{h,cc}`.
//!
//! The C++ `Authenticator` calls `crypto::obsolete::Sha1::SignHmac` directly.
//! The Rust one takes the primitive as an [`ObsoletePrimitives`] reference, as
//! `crypto-obsolete-s1` does. The embedder supplies the real implementation.
//!
//! `base::Time` has no `operator<<` in `chromium-base`. [`AccessCode`] prints
//! its validity times as milliseconds since the Unix epoch.

use std::fmt;

use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{Dict, Value};
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_obsolete_s1::sha1::{Sha1, SHA1_SIZE};

use crate::time_util::{time_from_millis_since_unix_epoch, time_in_millis_since_unix_epoch};

const MIN_CODE_VALIDITY: TimeDelta = TimeDelta::from_secs(60);
const MAX_CODE_VALIDITY: TimeDelta = TimeDelta::from_minutes(60);
const MIN_CLOCK_DRIFT_TOLERANCE: TimeDelta = TimeDelta::from_minutes(0);
const MAX_CLOCK_DRIFT_TOLERANCE: TimeDelta = TimeDelta::from_minutes(30);
const SHARED_SECRET_DICT_KEY: &str = "shared_secret";
const CODE_VALIDITY_DICT_KEY: &str = "access_code_ttl";
const CLOCK_DRIFT_DICT_KEY: &str = "clock_drift_tolerance";

/// `HmacSha1ForParentAccessCode`: HMAC-SHA1 of `data` with `key`.
pub fn hmac_sha1_for_parent_access_code(
    primitives: &dyn ObsoletePrimitives,
    key: &[u8],
    data: &[u8],
) -> [u8; SHA1_SIZE] {
    Sha1::sign_hmac(primitives, key, data)
}

/// `FindStr` of `base::DictValue`: the string under `key`, if it is one.
fn find_str<'a>(dict: &'a Dict, key: &str) -> Option<&'a str> {
    dict.get(key).and_then(Value::as_str)
}

/// `FindInt` of `base::DictValue`: the int under `key`. Only an int counts.
fn find_int(dict: &Dict, key: &str) -> Option<i32> {
    match dict.get(key) {
        Some(Value::Int(value)) => Some(*value),
        _ => None,
    }
}

/// `AccessCodeConfig`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccessCodeConfig {
    shared_secret: String,
    code_validity: TimeDelta,
    clock_drift_tolerance: TimeDelta,
}

impl AccessCodeConfig {
    /// `AccessCodeConfig::FromDictionary`: the config in `dict`, if it is valid.
    pub fn from_dictionary(dict: &Dict) -> Option<AccessCodeConfig> {
        let secret = find_str(dict, SHARED_SECRET_DICT_KEY)?;
        if secret.is_empty() {
            return None;
        }

        let validity = find_int(dict, CODE_VALIDITY_DICT_KEY)?;
        if !(MIN_CODE_VALIDITY.in_secs() <= i64::from(validity)
            && i64::from(validity) <= MAX_CODE_VALIDITY.in_secs())
        {
            return None;
        }

        let clock_drift = find_int(dict, CLOCK_DRIFT_DICT_KEY)?;
        if !(MIN_CLOCK_DRIFT_TOLERANCE.in_secs() <= i64::from(clock_drift)
            && i64::from(clock_drift) <= MAX_CLOCK_DRIFT_TOLERANCE.in_secs())
        {
            return None;
        }

        Some(AccessCodeConfig::new(
            secret,
            TimeDelta::from_secs(i64::from(validity)),
            TimeDelta::from_secs(i64::from(clock_drift)),
        ))
    }

    /// `AccessCodeConfig(std::string_view shared_secret, base::TimeDelta
    /// code_validity, base::TimeDelta clock_drift_tolerance)`.
    ///
    /// # Panics
    ///
    /// Panics if the secret is empty, or if a time is out of range (`CHECK`).
    pub fn new(
        shared_secret: &str,
        code_validity: TimeDelta,
        clock_drift_tolerance: TimeDelta,
    ) -> Self {
        assert!(!shared_secret.is_empty(), "the shared secret is empty");
        assert!(
            code_validity >= MIN_CODE_VALIDITY,
            "code validity too short"
        );
        assert!(code_validity <= MAX_CODE_VALIDITY, "code validity too long");
        assert!(
            clock_drift_tolerance >= MIN_CLOCK_DRIFT_TOLERANCE,
            "clock drift tolerance is negative"
        );
        assert!(
            clock_drift_tolerance <= MAX_CLOCK_DRIFT_TOLERANCE,
            "clock drift tolerance too long"
        );
        Self {
            shared_secret: shared_secret.to_string(),
            code_validity,
            clock_drift_tolerance,
        }
    }

    /// `shared_secret()`: the secret shared between the child and parent
    /// devices.
    pub fn shared_secret(&self) -> &str {
        &self.shared_secret
    }

    /// `code_validity()`: the time that an access code is valid for.
    pub fn code_validity(&self) -> TimeDelta {
        self.code_validity
    }

    /// `clock_drift_tolerance()`: the allowed difference between the clocks of
    /// the child and parent devices.
    pub fn clock_drift_tolerance(&self) -> TimeDelta {
        self.clock_drift_tolerance
    }

    /// `ToDictionary()`.
    pub fn to_dictionary(&self) -> Dict {
        let mut config = Dict::new();
        config.insert(
            SHARED_SECRET_DICT_KEY.to_string(),
            Value::String(self.shared_secret.clone()),
        );
        // `static_cast<int>`: the seconds are truncated to 32 bits.
        config.insert(
            CODE_VALIDITY_DICT_KEY.to_string(),
            Value::Int(self.code_validity.in_secs() as i32),
        );
        config.insert(
            CLOCK_DRIFT_DICT_KEY.to_string(),
            Value::Int(self.clock_drift_tolerance.in_secs() as i32),
        );
        config
    }
}

/// `AccessCode`: a parent access code and the time range it is valid for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccessCode {
    code: String,
    valid_from: Time,
    valid_to: Time,
}

impl AccessCode {
    /// `AccessCode(const std::string& code, base::Time valid_from, base::Time
    /// valid_to)`.
    ///
    /// # Panics
    ///
    /// Panics if `code` is not 6 bytes, or if `valid_to` is not after
    /// `valid_from` (`CHECK`).
    pub fn new(code: &str, valid_from: Time, valid_to: Time) -> Self {
        assert_eq!(6, code.len(), "an access code has 6 characters");
        assert!(valid_to > valid_from, "the code must end after it starts");
        Self {
            code: code.to_string(),
            valid_from,
            valid_to,
        }
    }

    /// `code()`: the parent access code.
    pub fn code(&self) -> &str {
        &self.code
    }

    /// `valid_from()`: the start of the validity.
    pub fn valid_from(&self) -> Time {
        self.valid_from
    }

    /// `valid_to()`: the end of the validity.
    pub fn valid_to(&self) -> Time {
        self.valid_to
    }
}

impl fmt::Display for AccessCode {
    /// `operator<<`: the code, then the validity in milliseconds since the
    /// Unix epoch.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} [{} - {}]",
            self.code,
            time_in_millis_since_unix_epoch(self.valid_from),
            time_in_millis_since_unix_epoch(self.valid_to)
        )
    }
}

/// `Authenticator`: generates and validates parent access codes.
pub struct Authenticator<'a> {
    /// Configuration used to generate and validate parent access code.
    config: AccessCodeConfig,
    primitives: &'a dyn ObsoletePrimitives,
}

impl<'a> Authenticator<'a> {
    /// `Authenticator::kAccessCodeGranularity`: the granularity of generation
    /// and verification. It should not exceed the code validity period.
    pub const ACCESS_CODE_GRANULARITY: TimeDelta = TimeDelta::from_minutes(1);

    /// `explicit Authenticator(AccessCodeConfig config)`, with the HMAC
    /// primitive as a parameter.
    pub fn new(config: AccessCodeConfig, primitives: &'a dyn ObsoletePrimitives) -> Self {
        Self { config, primitives }
    }

    /// `Generate`: the parent access code for `timestamp`, which must be at or
    /// after the Unix epoch. It is always `Some`, as in C++.
    ///
    /// # Panics
    ///
    /// Panics if `timestamp` is before the Unix epoch (`CHECK`).
    pub fn generate(&self, timestamp: Time) -> Option<AccessCode> {
        assert!(
            Time::UNIX_EPOCH <= timestamp,
            "timestamp before the Unix epoch"
        );

        // Find the beginning of the interval for the given timestamp, and adjust
        // it by the granularity.
        let validity_millis = self.config.code_validity().in_millis();
        let interval = time_in_millis_since_unix_epoch(timestamp) / validity_millis;
        let interval_beginning_timestamp = interval * validity_millis;
        let adjusted_timestamp =
            interval_beginning_timestamp / Self::ACCESS_CODE_GRANULARITY.in_millis();

        // A negative value becomes a large positive one, as in C++.
        let big_endian_timestamp = (adjusted_timestamp as u64).to_be_bytes();
        let digest = hmac_sha1_for_parent_access_code(
            self.primitives,
            self.config.shared_secret().as_bytes(),
            &big_endian_timestamp,
        );

        // Read 4 bytes in big-endian order, starting at the offset that the last
        // byte gives.
        let offset = usize::from(digest.last().copied().unwrap_or(0) & 0xf);
        let word = digest
            .get(offset..offset + 4)
            .and_then(|bytes| <[u8; 4]>::try_from(bytes).ok())
            .unwrap_or([0; 4]);
        // Clear the sign bit.
        let result = (u32::from_be_bytes(word) as i32) & 0x7fff_ffff;

        let valid_from = time_from_millis_since_unix_epoch(interval_beginning_timestamp);
        Some(AccessCode::new(
            &format!("{:06}", result % 1_000_000),
            valid_from,
            valid_from + self.config.code_validity(),
        ))
    }

    /// `Validate`: the access code for `code` if it is valid at `timestamp`,
    /// allowing for the clock drift tolerance.
    ///
    /// # Panics
    ///
    /// Panics if `timestamp` is before the Unix epoch (`CHECK`).
    pub fn validate(&self, code: &str, timestamp: Time) -> Option<AccessCode> {
        assert!(
            Time::UNIX_EPOCH <= timestamp,
            "timestamp before the Unix epoch"
        );

        let mut valid_from = timestamp - self.config.clock_drift_tolerance();
        if valid_from < Time::UNIX_EPOCH {
            valid_from = Time::UNIX_EPOCH;
        }
        self.validate_in_range(
            code,
            valid_from,
            timestamp + self.config.clock_drift_tolerance(),
        )
    }

    /// `ValidateInRange`: the access code for `code` if it is valid for some
    /// interval in `[valid_from, valid_to)`.
    ///
    /// # Panics
    ///
    /// Panics if `valid_from` is before the Unix epoch, or if `valid_to` is
    /// before `valid_from` (`CHECK`).
    fn validate_in_range(
        &self,
        code: &str,
        valid_from: Time,
        valid_to: Time,
    ) -> Option<AccessCode> {
        assert!(
            Time::UNIX_EPOCH <= valid_from,
            "valid_from before the Unix epoch"
        );
        assert!(valid_to >= valid_from, "valid_to before valid_from");

        let granularity = Self::ACCESS_CODE_GRANULARITY.in_millis();
        let start_interval = time_in_millis_since_unix_epoch(valid_from) / granularity;
        let end_interval = time_in_millis_since_unix_epoch(valid_to) / granularity;
        for i in start_interval..=end_interval {
            let generation_timestamp = time_from_millis_since_unix_epoch(i * granularity);
            if let Some(pac) = self.generate(generation_timestamp) {
                if pac.code() == code {
                    return Some(pac);
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    //! Port of `authenticator_unittest.cc`. The expected codes are the values
    //! that the C++ tests check. `base::Time::FromString` is replaced by the
    //! epoch milliseconds of the same instants (the zone is PST, UTC-8, unless
    //! it says UTC).

    use super::*;
    use crate::time_util::time_now;
    use crypto_s1::primitives::{HashState, HmacState};
    use crypto_s1::reference::{digest, hmac, Alg};

    /// `kTestSharedSecret` of `parent_access_test_utils.h`.
    const TEST_SHARED_SECRET: &str = "AIfVJHITSar8keeq3779V70dWiS1xbPv8g";

    /// A SHA-1 state that collects its input and hashes it when it ends. The
    /// hash is the reference implementation of `crypto-s1`, which checks its
    /// own answers against known vectors.
    #[derive(Clone)]
    struct CollectedSha1 {
        data: Vec<u8>,
    }

    impl HashState for CollectedSha1 {
        fn update(&mut self, data: &[u8]) {
            self.data.extend_from_slice(data);
        }

        fn finish(&mut self) -> Vec<u8> {
            digest(Alg::Sha1, &self.data)
        }

        fn digest_size(&self) -> usize {
            SHA1_SIZE
        }

        fn clone_state(&self) -> Box<dyn HashState> {
            Box::new(self.clone())
        }
    }

    /// An HMAC-SHA1 state that collects its input and computes the MAC when it
    /// ends, with the reference implementation of `crypto-s1`.
    struct CollectedHmacSha1 {
        key: Vec<u8>,
        data: Vec<u8>,
    }

    impl HmacState for CollectedHmacSha1 {
        fn update(&mut self, data: &[u8]) {
            self.data.extend_from_slice(data);
        }

        fn finish(&mut self) -> Vec<u8> {
            hmac(Alg::Sha1, &self.key, &self.data)
        }
    }

    /// The SHA-1 and HMAC-SHA1 calls of the authenticator. MD5 is not used by
    /// the authenticator.
    struct ReferenceObsolete;

    impl ObsoletePrimitives for ReferenceObsolete {
        fn sha1_start(&self) -> Box<dyn HashState> {
            Box::new(CollectedSha1 { data: Vec::new() })
        }

        fn md5_start(&self) -> Box<dyn HashState> {
            panic!("the authenticator does not use MD5")
        }

        fn hmac_sha1_start(&self, key: &[u8]) -> Box<dyn HmacState> {
            Box::new(CollectedHmacSha1 {
                key: key.to_vec(),
                data: Vec::new(),
            })
        }
    }

    /// `kDefaultCodeValidity`.
    fn default_validity() -> TimeDelta {
        TimeDelta::from_minutes(10)
    }

    /// `kDefaultClockDrift`.
    fn default_clock_drift() -> TimeDelta {
        TimeDelta::from_minutes(5)
    }

    /// `GetDefaultTestConfig()`.
    fn default_config() -> AccessCodeConfig {
        AccessCodeConfig::new(
            TEST_SHARED_SECRET,
            default_validity(),
            default_clock_drift(),
        )
    }

    /// `GetZeroClockDriftConfig()`.
    fn zero_clock_drift_config() -> AccessCodeConfig {
        AccessCodeConfig::new(
            TEST_SHARED_SECRET,
            default_validity(),
            TimeDelta::from_minutes(0),
        )
    }

    /// `GetTestAccessCodeValues()`, in the order of the `std::map`.
    fn test_access_code_values() -> Vec<(Time, &'static str)> {
        vec![
            // 8 Jan 2019 16:58:07 PST
            (
                time_from_millis_since_unix_epoch(1_546_995_487_000),
                "734261",
            ),
            // 14 Jan 2019 15:35:05 PST
            (
                time_from_millis_since_unix_epoch(1_547_508_905_000),
                "472150",
            ),
            // 14 Jan 2019 15:42:49 PST
            (
                time_from_millis_since_unix_epoch(1_547_509_369_000),
                "204984",
            ),
            // 14 Jan 2019 15:53:01 PST
            (
                time_from_millis_since_unix_epoch(1_547_509_981_000),
                "157758",
            ),
            // 14 Jan 2019 16:00:00 PST
            (
                time_from_millis_since_unix_epoch(1_547_510_400_000),
                "524186",
            ),
        ]
    }

    /// `Authenticator::kAccessCodeGranularity`.
    fn granularity() -> TimeDelta {
        Authenticator::ACCESS_CODE_GRANULARITY
    }

    /// `ClampFloor(code_validity / kAccessCodeGranularity)` for positive times.
    fn validity_in_granules(validity: TimeDelta) -> i64 {
        validity.in_micros() / granularity().in_micros()
    }

    /// `delta / 2` for a `TimeDelta`.
    fn half(delta: TimeDelta) -> TimeDelta {
        TimeDelta::from_micros(delta.in_micros() / 2)
    }

    /// `Verify()` of the fixture: the code exists and is valid at `timestamp`.
    fn verify(code: &Option<AccessCode>, timestamp: Time) {
        let code = code.as_ref().expect("a code was expected");
        assert!(
            timestamp >= code.valid_from(),
            "{timestamp:?} before the code"
        );
        assert!(timestamp <= code.valid_to(), "{timestamp:?} after the code");
    }

    #[test]
    fn generate_hardcoded_code_values() {
        let primitives = ReferenceObsolete;
        let gen = Authenticator::new(default_config(), &primitives);
        for (timestamp, expected) in test_access_code_values() {
            let code = gen.generate(timestamp);
            verify(&code, timestamp);
            assert_eq!(expected, code.expect("checked by verify").code());
        }
    }

    #[test]
    fn generate_in_the_same_time_bucket() {
        // The same code is generated for the whole time bucket.
        let primitives = ReferenceObsolete;
        let config = default_config();
        let mut timestamp = time_from_millis_since_unix_epoch(1_547_506_800_000);

        let gen = Authenticator::new(default_config(), &primitives);
        let first_code = gen.generate(timestamp);
        verify(&first_code, timestamp);

        let range = validity_in_granules(config.code_validity()) - 1;
        for _ in 0..range {
            timestamp = timestamp + granularity();
            let code = gen.generate(timestamp);
            verify(&code, timestamp);
            assert_eq!(first_code, code);
        }
    }

    #[test]
    fn generate_in_different_time_buckets() {
        // Different codes for the buckets before and after the first one.
        let primitives = ReferenceObsolete;
        let initial_timestamp = time_from_millis_since_unix_epoch(1_547_506_800_000);

        let gen = Authenticator::new(default_config(), &primitives);
        let first_code = gen.generate(initial_timestamp);
        verify(&first_code, initial_timestamp);

        for i in 1..10 {
            // "Earlier" time bucket.
            {
                let timestamp = initial_timestamp - default_validity().mul(i);
                let code = gen.generate(timestamp);
                verify(&code, timestamp);
                assert_ne!(first_code, code);
            }
            // "Later" time bucket.
            {
                let timestamp = initial_timestamp + default_validity().mul(i);
                let code = gen.generate(timestamp);
                verify(&code, timestamp);
                assert_ne!(first_code, code);
            }
        }
    }

    #[test]
    fn generate_with_same_timestamp() {
        // Codes generated with the same timestamp and config are the same.
        let primitives = ReferenceObsolete;
        let timestamp = time_now();

        let gen1 = Authenticator::new(default_config(), &primitives);
        let code1 = gen1.generate(timestamp);
        verify(&code1, timestamp);

        let gen2 = Authenticator::new(default_config(), &primitives);
        let code2 = gen2.generate(timestamp);
        verify(&code2, timestamp);

        assert_eq!(code1, code2);
    }

    #[test]
    fn generate_with_different_shared_secret() {
        // Codes generated with different secrets are not the same.
        let primitives = ReferenceObsolete;
        let timestamp = time_now();

        let gen1 = Authenticator::new(
            AccessCodeConfig::new(
                "AAAAAAAAAAAAAAAAAAA",
                default_validity(),
                default_clock_drift(),
            ),
            &primitives,
        );
        let code1 = gen1.generate(timestamp);
        verify(&code1, timestamp);

        let gen2 = Authenticator::new(
            AccessCodeConfig::new(
                "AAAAAAAAAAAAAAAAAAB",
                default_validity(),
                default_clock_drift(),
            ),
            &primitives,
        );
        let code2 = gen2.generate(timestamp);
        verify(&code2, timestamp);

        assert_ne!(code1, code2);
    }

    #[test]
    fn generate_with_different_code_validity() {
        // Codes generated with different validity periods are not the same.
        let primitives = ReferenceObsolete;
        let timestamp = time_now();

        let gen1 = Authenticator::new(
            AccessCodeConfig::new(
                TEST_SHARED_SECRET,
                TimeDelta::from_minutes(1),
                default_clock_drift(),
            ),
            &primitives,
        );
        let code1 = gen1.generate(timestamp);
        verify(&code1, timestamp);

        let gen2 = Authenticator::new(
            AccessCodeConfig::new(
                TEST_SHARED_SECRET,
                TimeDelta::from_minutes(3),
                default_clock_drift(),
            ),
            &primitives,
        );
        let code2 = gen2.generate(timestamp);
        verify(&code2, timestamp);

        assert_ne!(code1, code2);
    }

    #[test]
    fn generate_with_different_clock_drift_tolerance() {
        // The clock drift tolerance does not affect code generation.
        let primitives = ReferenceObsolete;
        let timestamp = time_now();

        let gen1 = Authenticator::new(
            AccessCodeConfig::new(
                TEST_SHARED_SECRET,
                default_validity(),
                TimeDelta::from_minutes(1),
            ),
            &primitives,
        );
        let code1 = gen1.generate(timestamp);
        verify(&code1, timestamp);

        let gen2 = Authenticator::new(
            AccessCodeConfig::new(
                TEST_SHARED_SECRET,
                default_validity(),
                TimeDelta::from_minutes(10),
            ),
            &primitives,
        );
        let code2 = gen2.generate(timestamp);
        verify(&code2, timestamp);

        assert_eq!(code1, code2);
    }

    #[test]
    fn validate_hardcoded_code_values() {
        let primitives = ReferenceObsolete;
        let gen = Authenticator::new(zero_clock_drift_config(), &primitives);
        for (timestamp, expected) in test_access_code_values() {
            let code = gen.validate(expected, timestamp);
            verify(&code, timestamp);
            assert_eq!(expected, code.expect("checked by verify").code());
        }
    }

    #[test]
    fn validation_and_generation_on_different_authenticators() {
        // Validation with a separate authenticator, inside and outside the
        // valid time bucket.
        let primitives = ReferenceObsolete;
        let config = zero_clock_drift_config();
        let generator = Authenticator::new(zero_clock_drift_config(), &primitives);
        let validator = Authenticator::new(zero_clock_drift_config(), &primitives);

        let generation_timestamp = time_from_millis_since_unix_epoch(1_547_539_200_000);
        let generated_code = generator.generate(generation_timestamp);
        verify(&generated_code, generation_timestamp);
        let generated_code = generated_code.expect("checked by verify");

        // Before the valid period.
        let validated_code = validator.validate(
            generated_code.code(),
            generation_timestamp - TimeDelta::from_secs(1),
        );
        assert!(validated_code.is_none());

        // In the valid period.
        let range = validity_in_granules(config.code_validity());
        for i in 0..range {
            let validated_code = validator.validate(
                generated_code.code(),
                generation_timestamp + granularity().mul(i),
            );
            assert_eq!(Some(generated_code.clone()), validated_code);
        }

        // After the valid period.
        let validated_code = validator.validate(
            generated_code.code(),
            generation_timestamp + config.code_validity(),
        );
        assert!(validated_code.is_none());
    }

    #[test]
    fn validation_and_generation_on_same_authenticator() {
        // Generation and validation on the same authenticator, inside and
        // outside the valid time bucket.
        let primitives = ReferenceObsolete;
        let config = zero_clock_drift_config();
        let authenticator = Authenticator::new(zero_clock_drift_config(), &primitives);

        let generation_timestamp = time_from_millis_since_unix_epoch(1_547_539_200_000);
        let generated_code = authenticator.generate(generation_timestamp);
        verify(&generated_code, generation_timestamp);
        let generated_code = generated_code.expect("checked by verify");

        // Before the valid period.
        let validated_code = authenticator.validate(
            generated_code.code(),
            generation_timestamp - TimeDelta::from_secs(1),
        );
        assert!(validated_code.is_none());

        // In the valid period.
        let range = validity_in_granules(config.code_validity());
        for i in 0..range {
            let validated_code = authenticator.validate(
                generated_code.code(),
                generation_timestamp + granularity().mul(i),
            );
            assert_eq!(Some(generated_code.clone()), validated_code);
        }

        // After the valid period.
        let validated_code = authenticator.validate(
            generated_code.code(),
            generation_timestamp + config.code_validity(),
        );
        assert!(validated_code.is_none());
    }

    #[test]
    fn validation_with_clock_drift_tolerance() {
        let primitives = ReferenceObsolete;
        let generator = Authenticator::new(default_config(), &primitives);
        let validator_with_tolerance = Authenticator::new(default_config(), &primitives);
        let validator_no_tolerance = Authenticator::new(
            AccessCodeConfig::new(
                TEST_SHARED_SECRET,
                default_validity(),
                TimeDelta::from_minutes(0),
            ),
            &primitives,
        );

        // The code is valid [15:30:00-15:40:00) by default, and
        // [15:25:00-15:45:00) with the clock drift tolerance.
        let generation_timestamp = time_from_millis_since_unix_epoch(1_547_595_000_000);
        let generated_code = generator.generate(generation_timestamp);
        verify(&generated_code, generation_timestamp);
        let generated_code = generated_code.expect("checked by verify");

        // Both validators accept the code in the valid period.
        let range = validity_in_granules(default_validity());
        for i in 0..range {
            let timestamp = generation_timestamp + granularity().mul(i);

            let no_tolerance = validator_no_tolerance.validate(generated_code.code(), timestamp);
            assert!(no_tolerance.is_some());

            let with_tolerance =
                validator_with_tolerance.validate(generated_code.code(), timestamp);
            assert!(with_tolerance.is_some());

            assert_eq!(no_tolerance, with_tolerance);
        }

        // The clock of the validator is late by the tolerated drift.
        let timestamp = generation_timestamp - half(default_clock_drift());
        assert!(validator_no_tolerance
            .validate(generated_code.code(), timestamp)
            .is_none());
        assert!(validator_with_tolerance
            .validate(generated_code.code(), timestamp)
            .is_some());

        // The clock of the validator is late outside of the tolerated drift.
        let timestamp = generation_timestamp - default_clock_drift() - TimeDelta::from_secs(1);
        assert!(validator_no_tolerance
            .validate(generated_code.code(), timestamp)
            .is_none());
        assert!(validator_with_tolerance
            .validate(generated_code.code(), timestamp)
            .is_none());

        // The clock of the validator is ahead by the tolerated drift.
        let timestamp = generation_timestamp + default_validity() + half(default_clock_drift());
        assert!(validator_no_tolerance
            .validate(generated_code.code(), timestamp)
            .is_none());
        assert!(validator_with_tolerance
            .validate(generated_code.code(), timestamp)
            .is_some());

        // The clock of the validator is ahead outside of the tolerated drift.
        let timestamp = generation_timestamp + default_validity() + default_clock_drift();
        assert!(validator_no_tolerance
            .validate(generated_code.code(), timestamp)
            .is_none());
        assert!(validator_with_tolerance
            .validate(generated_code.code(), timestamp)
            .is_none());
    }

    #[test]
    fn unix_epoch() {
        // The authenticator works at the Unix epoch.
        let primitives = ReferenceObsolete;
        let unix_epoch = Time::UNIX_EPOCH;

        let authenticator = Authenticator::new(default_config(), &primitives);
        let generated = authenticator.generate(unix_epoch);
        verify(&generated, unix_epoch);
        let generated = generated.expect("checked by verify");
        let validated = authenticator.validate(generated.code(), unix_epoch);
        verify(&validated, unix_epoch);
        assert_eq!(Some(generated), validated);
    }

    #[test]
    fn large_timestamp() {
        // A timestamp that would overflow a 32-bit loop counter. It is
        // 01 Jan 6100 00:00:00 UTC.
        let primitives = ReferenceObsolete;
        let large_timestamp = time_from_millis_since_unix_epoch(130_330_252_800_000);

        let authenticator = Authenticator::new(default_config(), &primitives);

        let generated = authenticator.generate(large_timestamp);
        verify(&generated, large_timestamp);
        let generated = generated.expect("checked by verify");

        let validated = authenticator.validate(generated.code(), large_timestamp);
        verify(&validated, large_timestamp);
        assert_eq!(Some(generated.clone()), validated);

        // An incorrect code is still rejected. It differs from the valid code.
        let incorrect_code = if generated.code() == "000000" {
            "000001"
        } else {
            "000000"
        };
        assert!(authenticator
            .validate(incorrect_code, large_timestamp)
            .is_none());
    }
}
