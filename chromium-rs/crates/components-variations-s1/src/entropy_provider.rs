// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.
//! Port of `components/variations/entropy_provider.{h,cc}`.
//!
//! `base::FieldTrial::EntropyProvider` is not in the crates, so it is the
//! [`EntropyProvider`] trait here. SHA-1 comes from [`ObsoletePrimitives`], as
//! in [`crate::hashing`].

use chromium_base::token::{Random, SystemRandom};
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_obsolete_s1::sha1::Sha1;

use crate::variations_murmur_hash;

/// `base::FieldTrial::EntropyProvider`: the entropy for a trial's group
/// selection.
pub trait EntropyProvider {
    /// Returns a value in [0, 1) for `trial_name`, using `randomization_seed`
    /// when it is nonzero.
    fn get_entropy_for_trial(&self, trial_name: &str, randomization_seed: u32) -> f64;
}

/// `base::BitsToOpenEndedUnitInterval`: the low 53 bits, scaled to [0, 1).
pub fn bits_to_open_ended_unit_interval(bits: u64) -> f64 {
    let masked = bits & ((1u64 << 53) - 1);
    masked as f64 / (1u64 << 53) as f64
}

/// The first 8 bytes of the SHA-1 digest of `input`, as a little-endian
/// integer.
pub fn sha1_for_entropy_provider(primitives: &dyn ObsoletePrimitives, input: &[u8]) -> u64 {
    let digest = Sha1::hash(primitives, input);
    let [b0, b1, b2, b3, b4, b5, b6, b7, ..] = digest;
    u64::from_le_bytes([b0, b1, b2, b3, b4, b5, b6, b7])
}

/// An entropy provider suitable for high entropy sources. It takes the first 64
/// bits of the SHA-1 hash of the entropy source concatenated with the trial name,
/// or with the randomization seed, as the final entropy value.
pub struct Sha1EntropyProvider<'a> {
    primitives: &'a dyn ObsoletePrimitives,
    entropy_source: String,
}

impl<'a> Sha1EntropyProvider<'a> {
    /// Creates a provider with `entropy_source`, which should contain a large
    /// amount of entropy, such as a textual representation of a persistent random
    /// 128-bit value.
    pub fn new(primitives: &'a dyn ObsoletePrimitives, entropy_source: &str) -> Self {
        Sha1EntropyProvider {
            primitives,
            entropy_source: entropy_source.to_owned(),
        }
    }
}

impl EntropyProvider for Sha1EntropyProvider<'_> {
    fn get_entropy_for_trial(&self, trial_name: &str, randomization_seed: u32) -> f64 {
        // Given enough input entropy, SHA-1 produces a uniformly random spread in
        // its output space. The input is `entropy_source` followed by the trial
        // name, or by the randomization seed.
        //
        // If `entropy_source` has very low entropy, such as 13 bits or less, the
        // distribution is not uniform. Use NormalizedMurmurHashEntropyProvider then.
        let suffix = if randomization_seed == 0 {
            trial_name.to_owned()
        } else {
            randomization_seed.to_string()
        };
        let input = format!("{}{}", self.entropy_source, suffix);
        let bits = sha1_for_entropy_provider(self.primitives, input.as_bytes());
        bits_to_open_ended_unit_interval(bits)
    }
}

/// A value in the range [0, range).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ValueInRange {
    pub value: u32,
    pub range: u32,
}

/// An entropy provider suitable for low entropy sources (below 16 bits). It uses
/// MurmurHash3_32 to hash the study name along with all possible low entropy
/// sources. It finds the index where the actual source's hash falls in the sorted
/// list of all those hashes, and uses that as the final value.
///
/// Keep this consistent with NormalizedMurmurHashEntropyProvider on the Java side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NormalizedMurmurHashEntropyProvider {
    entropy_source: ValueInRange,
}

impl NormalizedMurmurHashEntropyProvider {
    /// Creates a provider with `entropy_source` in the range of possible values.
    ///
    /// # Panics
    ///
    /// Debug builds panic if `value` is not below `range`, or if `range` is more
    /// than `u16::MAX`, as the C++ DCHECKs do.
    pub fn new(entropy_source: ValueInRange) -> Self {
        debug_assert!(entropy_source.value < entropy_source.range);
        debug_assert!(entropy_source.range <= u32::from(u16::MAX));
        NormalizedMurmurHashEntropyProvider { entropy_source }
    }

    /// The value of the low entropy source.
    pub fn entropy_source(&self) -> u32 {
        self.entropy_source.value
    }

    /// The number of possible values of the low entropy source.
    pub fn entropy_domain(&self) -> u32 {
        self.entropy_source.range
    }
}

impl EntropyProvider for NormalizedMurmurHashEntropyProvider {
    fn get_entropy_for_trial(&self, trial_name: &str, randomization_seed: u32) -> f64 {
        let mut seed = randomization_seed;
        if seed == 0 {
            seed = variations_murmur_hash::hash(
                &variations_murmur_hash::string_to_le32(trial_name.as_bytes()),
                trial_name.len(),
            );
        }
        // The hashes take 16-bit data, so the value is truncated as in C++.
        let x = variations_murmur_hash::hash16(seed, self.entropy_source.value as u16);
        let mut x_ordinal: u32 = 0;
        for i in 0..self.entropy_source.range {
            let y = variations_murmur_hash::hash16(seed, i as u16);
            x_ordinal += u32::from(y < x);
        }
        // There was at least one iteration where `x == y`, because `i` reaches
        // `entropy_source`, and `x_ordinal` was not incremented in it. So
        // `x_ordinal < range`.
        debug_assert!(x_ordinal < self.entropy_source.range);
        f64::from(x_ordinal) / f64::from(self.entropy_source.range)
    }
}

/// An entropy provider that returns fresh random values on every call.
#[derive(Clone, Copy, Debug, Default)]
pub struct SessionEntropyProvider;

impl EntropyProvider for SessionEntropyProvider {
    fn get_entropy_for_trial(&self, _trial_name: &str, _randomization_seed: u32) -> f64 {
        SystemRandom.double()
    }
}

/// The entropy providers of a client. See [`EntropyProviders::new`].
pub struct EntropyProviders<'a> {
    high_entropy: Option<Sha1EntropyProvider<'a>>,
    limited_entropy: Option<Sha1EntropyProvider<'a>>,
    low_entropy: NormalizedMurmurHashEntropyProvider,
    session_entropy: SessionEntropyProvider,
    benchmarking_enabled: bool,
}

impl<'a> EntropyProviders<'a> {
    /// Creates the providers from the given entropy sources.
    ///
    /// - An empty `high_entropy_source` creates no high entropy provider.
    /// - A limited entropy provider is created when `limited_entropy_source` is
    ///   not empty. It is a 128-bit GUID string, used to randomize studies that
    ///   are constrained to a layer with LIMITED entropy mode.
    /// - `enable_benchmarking` is returned by [`Self::benchmarking_enabled`]. If
    ///   true, the caller should suppress randomization.
    pub fn new(
        primitives: &'a dyn ObsoletePrimitives,
        high_entropy_source: &str,
        low_entropy_source: ValueInRange,
        limited_entropy_source: &str,
        enable_benchmarking: bool,
    ) -> Self {
        EntropyProviders {
            high_entropy: (!high_entropy_source.is_empty())
                .then(|| Sha1EntropyProvider::new(primitives, high_entropy_source)),
            limited_entropy: (!limited_entropy_source.is_empty())
                .then(|| Sha1EntropyProvider::new(primitives, limited_entropy_source)),
            low_entropy: NormalizedMurmurHashEntropyProvider::new(low_entropy_source),
            session_entropy: SessionEntropyProvider,
            benchmarking_enabled: enable_benchmarking,
        }
    }

    /// The high entropy source, if available, otherwise the low entropy source.
    pub fn default_entropy(&self) -> &dyn EntropyProvider {
        match &self.high_entropy {
            Some(high) => high,
            None => &self.low_entropy,
        }
    }

    /// The low entropy source.
    pub fn low_entropy(&self) -> &dyn EntropyProvider {
        &self.low_entropy
    }

    /// The provider of session consistency.
    pub fn session_entropy(&self) -> &dyn EntropyProvider {
        &self.session_entropy
    }

    /// The limited entropy provider. Call [`Self::has_limited_entropy`] first.
    ///
    /// # Panics
    ///
    /// Panics if the providers were created without a limited entropy source, as
    /// the C++ `CHECK` does.
    pub fn limited_entropy(&self) -> &dyn EntropyProvider {
        match &self.limited_entropy {
            Some(limited) => limited,
            None => panic!("limited_entropy() needs a limited entropy source"),
        }
    }

    /// Whether a high entropy source was created.
    pub fn default_entropy_is_high_entropy(&self) -> bool {
        self.high_entropy.is_some()
    }

    /// Whether a limited entropy source was created.
    pub fn has_limited_entropy(&self) -> bool {
        self.limited_entropy.is_some()
    }

    /// The value of the low entropy source.
    pub fn low_entropy_source(&self) -> usize {
        self.low_entropy.entropy_source() as usize
    }

    /// The number of possible values of the low entropy source.
    pub fn low_entropy_domain(&self) -> usize {
        self.low_entropy.entropy_domain() as usize
    }

    /// Whether benchmarking is enabled.
    pub fn benchmarking_enabled(&self) -> bool {
        self.benchmarking_enabled
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::KnownDigests;

    /// Size of the low entropy source for testing.
    const MAX_LOW_ENTROPY_SIZE: u32 = 8000;

    fn generate_sha1_entropy(entropy_source: &str, trial_name: &str) -> f64 {
        Sha1EntropyProvider::new(&KnownDigests, entropy_source).get_entropy_for_trial(trial_name, 0)
    }

    fn generate_normalized_murmur_hash_entropy(
        entropy_source: ValueInRange,
        trial_name: &str,
    ) -> f64 {
        NormalizedMurmurHashEntropyProvider::new(entropy_source)
            .get_entropy_for_trial(trial_name, 0)
    }

    #[test]
    fn sha1_entropy() {
        let results = [
            generate_sha1_entropy("hi", "1"),
            generate_sha1_entropy("there", "1"),
        ];
        assert_ne!(results[0], results[1]);
        for result in results {
            assert!(0.0 <= result);
            assert!(1.0 > result);
        }
        assert_eq!(
            generate_sha1_entropy("yo", "1"),
            generate_sha1_entropy("yo", "1")
        );
        assert_ne!(
            generate_sha1_entropy("yo", "something"),
            generate_sha1_entropy("yo", "else")
        );
    }

    #[test]
    fn normalized_murmur_hash_entropy() {
        let results = [
            generate_normalized_murmur_hash_entropy(
                ValueInRange {
                    value: 1234,
                    range: MAX_LOW_ENTROPY_SIZE,
                },
                "1",
            ),
            generate_normalized_murmur_hash_entropy(
                ValueInRange {
                    value: 4321,
                    range: MAX_LOW_ENTROPY_SIZE,
                },
                "1",
            ),
        ];
        assert_ne!(results[0], results[1]);
        for result in results {
            assert!(0.0 <= result);
            assert!(1.0 > result);
        }
        let source = ValueInRange {
            value: 1234,
            range: MAX_LOW_ENTROPY_SIZE,
        };
        assert_eq!(
            generate_normalized_murmur_hash_entropy(source, "1"),
            generate_normalized_murmur_hash_entropy(source, "1")
        );
        assert_ne!(
            generate_normalized_murmur_hash_entropy(source, "something"),
            generate_normalized_murmur_hash_entropy(source, "else")
        );
    }

    #[test]
    fn normalized_murmur_hash_entropy_provider_results() {
        // The results must be the same on every platform.
        let entropy = |value, name| {
            generate_normalized_murmur_hash_entropy(
                ValueInRange {
                    value,
                    range: MAX_LOW_ENTROPY_SIZE,
                },
                name,
            )
        };
        assert_eq!(
            1612.0 / f64::from(MAX_LOW_ENTROPY_SIZE),
            entropy(1234, "XYZ")
        );
        assert_eq!(7066.0 / f64::from(MAX_LOW_ENTROPY_SIZE), entropy(1, "Test"));
        assert_eq!(
            5668.0 / f64::from(MAX_LOW_ENTROPY_SIZE),
            entropy(5000, "Foo")
        );
    }

    #[test]
    fn instantiation_with_limited_entropy_randomization_source() {
        let providers = EntropyProviders::new(
            &KnownDigests,
            "client_id",
            ValueInRange {
                value: 0,
                range: 8000,
            },
            "limited_entropy_randomization_source",
            false,
        );
        assert!(providers.has_limited_entropy());
    }

    #[test]
    fn instantiation_with_limited_entropy_randomization_source_as_empty_string() {
        let providers = EntropyProviders::new(
            &KnownDigests,
            "client_id",
            ValueInRange {
                value: 0,
                range: 8000,
            },
            "",
            false,
        );
        assert!(!providers.has_limited_entropy());
    }

    /// `FieldTrial::GetGroupBoundaryValue`: the entropy value as a group
    /// boundary in [0, divisor). A small epsilon makes the conversion of
    /// boundary values consistent.
    fn group_boundary_value(divisor: u32, entropy_value: f64) -> u32 {
        const EPSILON: f64 = 1e-8;
        let result = (f64::from(divisor) * entropy_value + EPSILON) as u32;
        result.min(divisor - 1)
    }

    /// The group choice of a `base::FieldTrial` with one-time randomization, as
    /// `FieldTrialList::FactoryGetFieldTrial` makes it. It has no list and no
    /// observers, only the rule that picks the group from the entropy of the
    /// provider (`field_trial.cc`: `AppendGroup`, `SetGroupChoice` and
    /// `FinalizeGroupChoice`).
    struct FakeFieldTrial {
        divisor: u32,
        random: u32,
        accumulated_group_probability: u32,
        next_group_number: u32,
        group_chosen: bool,
        group_name: String,
        default_group_name: String,
    }

    impl FakeFieldTrial {
        /// Creates the trial with the entropy of `entropy_provider` for
        /// `trial_name` and `randomization_seed`.
        fn new(
            trial_name: &str,
            divisor: u32,
            default_group_name: &str,
            entropy_provider: &dyn EntropyProvider,
            randomization_seed: u32,
        ) -> Self {
            let entropy_value =
                entropy_provider.get_entropy_for_trial(trial_name, randomization_seed);
            FakeFieldTrial {
                divisor,
                random: group_boundary_value(divisor, entropy_value),
                accumulated_group_probability: 0,
                // The default group has number 0, so the first group has number 1.
                next_group_number: 1,
                group_chosen: false,
                group_name: String::new(),
                default_group_name: default_group_name.to_owned(),
            }
        }

        fn set_group_choice(&mut self, group_name: &str, number: u32) {
            self.group_chosen = true;
            if group_name.is_empty() {
                self.group_name = number.to_string();
            } else {
                self.group_name = group_name.to_owned();
            }
        }

        /// `AppendGroup`: the group that crosses the random line is chosen.
        fn append_group(&mut self, name: &str, group_probability: u32) {
            self.accumulated_group_probability += group_probability;
            assert!(self.accumulated_group_probability <= self.divisor);
            if !self.group_chosen && self.accumulated_group_probability > self.random {
                self.set_group_choice(name, self.next_group_number);
            }
            self.next_group_number += 1;
        }

        /// `group_name()`: finalizes the choice, with the default group if no
        /// group crossed the random line.
        fn group_name(&mut self) -> &str {
            if !self.group_chosen {
                self.accumulated_group_probability = self.divisor;
                let default_group_name = self.default_group_name.clone();
                self.set_group_choice(&default_group_name, 0);
            }
            &self.group_name
        }
    }

    /// The trials of the C++ tests: two trials with 100 groups of weight 1 each.
    fn one_time_randomized_group_names(
        trial_names: [&str; 2],
        entropy_provider: &dyn EntropyProvider,
        randomization_seed: u32,
    ) -> [String; 2] {
        let mut trials = trial_names.map(|trial_name| {
            FakeFieldTrial::new(
                trial_name,
                100,
                "default",
                entropy_provider,
                randomization_seed,
            )
        });
        for trial in &mut trials {
            for _ in 0..100 {
                trial.append_group("", 1);
            }
        }
        let [first, second] = &mut trials;
        [
            first.group_name().to_owned(),
            second.group_name().to_owned(),
        ]
    }

    #[test]
    fn use_one_time_randomization_sha1() {
        // Two trials using one-time randomization that have different names
        // normally generate different results.
        let provider = Sha1EntropyProvider::new(&KnownDigests, "client_id");
        let [first, second] = one_time_randomized_group_names(["one", "two"], &provider, 0);
        assert_ne!(first, second);
    }

    #[test]
    fn use_one_time_randomization_normalized_murmur_hash() {
        // The same, with the low entropy source of the C++ test.
        let provider = NormalizedMurmurHashEntropyProvider::new(ValueInRange {
            value: 1234,
            range: MAX_LOW_ENTROPY_SIZE,
        });
        let [first, second] = one_time_randomized_group_names(["one", "two"], &provider, 0);
        assert_ne!(first, second);
    }

    #[test]
    fn use_one_time_randomization_with_custom_seed_sha1() {
        // Two trials with different names and the same custom seed produce the
        // same group assignments.
        let provider = Sha1EntropyProvider::new(&KnownDigests, "client_id");
        let [first, second] = one_time_randomized_group_names(["one", "two"], &provider, 9001);
        assert_eq!(first, second);
    }

    #[test]
    fn use_one_time_randomization_with_custom_seed_normalized_murmur_hash() {
        // The same, with the normalized MurmurHash provider.
        let provider = NormalizedMurmurHashEntropyProvider::new(ValueInRange {
            value: 1234,
            range: MAX_LOW_ENTROPY_SIZE,
        });
        let [first, second] = one_time_randomized_group_names(["one", "two"], &provider, 9001);
        assert_eq!(first, second);
    }
}

#[cfg(test)]
mod uniformity_tests {
    //! `SHA1EntropyIsUniform` and `NormalizedMurmurHashEntropyIsUniform`. The C++
    //! draws random UUIDs and random low entropy values. These tests draw them from
    //! a seeded generator, so a run is the same every time. SHA-1 is the reference
    //! implementation below, since the digests of random inputs are not in the
    //! known answers of `test_support`.

    use std::cell::Cell;

    use chromium_base::token::Random;
    use crypto_obsolete_s1::primitives::ObsoletePrimitives;
    use crypto_s1::primitives::{HashState, HmacState};

    use super::*;

    /// Size of the low entropy source for testing.
    const MAX_LOW_ENTROPY_SIZE: u32 = 8000;

    /// The trial names of the C++ test.
    const TEST_TRIAL_NAMES: [&str; 3] = ["TestTrial", "AnotherTestTrial", "NewTabButton"];

    /// SHA-1 of `data`, from FIPS 180-4. It is only used by these tests.
    fn reference_sha1(data: &[u8]) -> [u8; 20] {
        let mut h: [u32; 5] = [
            0x6745_2301,
            0xEFCD_AB89,
            0x98BA_DCFE,
            0x1032_5476,
            0xC3D2_E1F0,
        ];
        let mut message = data.to_vec();
        let bit_length = (data.len() as u64).wrapping_mul(8);
        message.push(0x80);
        while message.len() % 64 != 56 {
            message.push(0);
        }
        message.extend_from_slice(&bit_length.to_be_bytes());
        for chunk in message.chunks(64) {
            let mut w = [0u32; 80];
            for (i, word) in w.iter_mut().take(16).enumerate() {
                let bytes = [
                    chunk[4 * i],
                    chunk[4 * i + 1],
                    chunk[4 * i + 2],
                    chunk[4 * i + 3],
                ];
                *word = u32::from_be_bytes(bytes);
            }
            for i in 16..80 {
                w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
            }
            let [mut a, mut b, mut c, mut d, mut e] = h;
            for (i, wi) in w.iter().enumerate() {
                let (f, k) = match i {
                    0..=19 => ((b & c) | (!b & d), 0x5A82_7999),
                    20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
                    40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                    _ => (b ^ c ^ d, 0xCA62_C1D6),
                };
                let temp = a
                    .rotate_left(5)
                    .wrapping_add(f)
                    .wrapping_add(e)
                    .wrapping_add(k)
                    .wrapping_add(*wi);
                e = d;
                d = c;
                c = b.rotate_left(30);
                b = a;
                a = temp;
            }
            for (state, value) in h.iter_mut().zip([a, b, c, d, e]) {
                *state = state.wrapping_add(value);
            }
        }
        let mut digest = [0u8; 20];
        for (out, word) in digest.chunks_mut(4).zip(h) {
            out.copy_from_slice(&word.to_be_bytes());
        }
        digest
    }

    /// A SHA-1 state that keeps its input, and hashes it when it is finished.
    struct ReferenceSha1 {
        data: Vec<u8>,
    }

    impl HashState for ReferenceSha1 {
        fn update(&mut self, data: &[u8]) {
            self.data.extend_from_slice(data);
        }

        fn finish(&mut self) -> Vec<u8> {
            reference_sha1(&self.data).to_vec()
        }

        fn digest_size(&self) -> usize {
            20
        }

        fn clone_state(&self) -> Box<dyn HashState> {
            Box::new(ReferenceSha1 {
                data: self.data.clone(),
            })
        }
    }

    /// The SHA-1 answers of the reference implementation.
    struct ReferencePrimitives;

    impl ObsoletePrimitives for ReferencePrimitives {
        fn sha1_start(&self) -> Box<dyn HashState> {
            Box::new(ReferenceSha1 { data: Vec::new() })
        }

        fn md5_start(&self) -> Box<dyn HashState> {
            panic!("MD5 is not used by these tests")
        }

        fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
            panic!("HMAC is not used by these tests")
        }
    }

    /// A seeded generator (splitmix64), in place of the random numbers of the C++.
    struct SeededRandom(Cell<u64>);

    impl Random for SeededRandom {
        fn next_u64(&self) -> u64 {
            let state = self.0.get().wrapping_add(0x9E37_79B9_7F4A_7C15);
            self.0.set(state);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        }
    }

    /// `base::Uuid::GenerateRandomV4().AsLowercaseString()`, from random bits.
    fn random_uuid(random: &SeededRandom) -> String {
        let high = random.next_u64();
        let low = random.next_u64();
        let mut bytes = [0u8; 16];
        bytes[..8].copy_from_slice(&high.to_be_bytes());
        bytes[8..].copy_from_slice(&low.to_be_bytes());
        bytes[6] = (bytes[6] & 0x0F) | 0x40;
        bytes[8] = (bytes[8] & 0x3F) | 0x80;
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        format!(
            "{}-{}-{}-{}-{}",
            &hex[0..8],
            &hex[8..12],
            &hex[12..16],
            &hex[16..20],
            &hex[20..32]
        )
    }

    /// The Chi-Square statistic of `values`, for a uniform distribution where each
    /// entry has the expected value `expected_value`.
    fn compute_chi_square(values: &[i32], expected_value: f64) -> f64 {
        values
            .iter()
            .map(|&value| {
                let delta = f64::from(value) - expected_value;
                (delta * delta) / expected_value
            })
            .sum()
    }

    /// The generator of one trial, which draws the entropy values itself.
    trait TrialEntropyGenerator {
        fn generate_entropy_value(&self, random: &SeededRandom) -> f64;
    }

    struct Sha1Generator {
        trial_name: &'static str,
        primitives: ReferencePrimitives,
    }

    impl TrialEntropyGenerator for Sha1Generator {
        fn generate_entropy_value(&self, random: &SeededRandom) -> f64 {
            // A random UUID, with 13 more bits of entropy from a low entropy source,
            // as metrics_service.cc uses it.
            let low_entropy_source = random.int_in(0, MAX_LOW_ENTROPY_SIZE as i32 - 1);
            let high_entropy_source = format!(
                "{}{}",
                random_uuid(random),
                u16::try_from(low_entropy_source).unwrap_or(0)
            );
            Sha1EntropyProvider::new(&self.primitives, &high_entropy_source)
                .get_entropy_for_trial(self.trial_name, 0)
        }
    }

    struct NormalizedMurmurHashGenerator {
        trial_name: &'static str,
    }

    impl TrialEntropyGenerator for NormalizedMurmurHashGenerator {
        fn generate_entropy_value(&self, random: &SeededRandom) -> f64 {
            let value = random.int_in(0, MAX_LOW_ENTROPY_SIZE as i32 - 1);
            let provider = NormalizedMurmurHashEntropyProvider::new(ValueInRange {
                value: u32::try_from(value).unwrap_or(0),
                range: MAX_LOW_ENTROPY_SIZE,
            });
            provider.get_entropy_for_trial(self.trial_name, 0)
        }
    }

    /// Tests the uniformity of `generator` with the Chi-Square goodness of fit test,
    /// as `PerformEntropyUniformityTest` does.
    fn perform_entropy_uniformity_test(trial_name: &str, generator: &dyn TrialEntropyGenerator) {
        // Number of buckets in the simulated field trials.
        const BUCKET_COUNT: usize = 20;
        // The number of iterations before the result is checked, and the most
        // iterations that are tried before giving up.
        const CHECK_ITERATION_COUNT: usize = 10_000;
        const MAX_ITERATION_COUNT: usize = 100_000;
        // The Chi-Square threshold for 19 degrees of freedom, at 99.9% confidence.
        const CHI_SQUARE_THRESHOLD: f64 = 43.82;

        let random = SeededRandom(Cell::new(0x1234_5678_9ABC_DEF0));
        let mut distribution = vec![0i32; BUCKET_COUNT];
        for i in 1..=MAX_ITERATION_COUNT {
            let entropy_value = generator.generate_entropy_value(&random);
            let bucket = (BUCKET_COUNT as f64 * entropy_value) as usize;
            assert!(bucket < BUCKET_COUNT, "bucket {bucket} is out of range");
            distribution[bucket] += 1;

            // The statistic is checked every CHECK_ITERATION_COUNT iterations. A
            // result above the threshold is not a failure yet: the distribution must
            // converge before MAX_ITERATION_COUNT.
            if i % CHECK_ITERATION_COUNT == 0 {
                let expected_value_per_bucket = i as f64 / BUCKET_COUNT as f64;
                let chi_square = compute_chi_square(&distribution, expected_value_per_bucket);
                if chi_square < CHI_SQUARE_THRESHOLD {
                    break;
                }
                assert_ne!(
                    i, MAX_ITERATION_COUNT,
                    "failed for trial {trial_name} with chi_square = {chi_square} after {MAX_ITERATION_COUNT} iterations"
                );
            }
        }
    }

    #[test]
    fn reference_sha1_matches_known_vectors() {
        // FIPS 180 examples, to check the reference implementation.
        let abc = reference_sha1(b"abc");
        assert_eq!(
            abc,
            [
                0xa9, 0x99, 0x3e, 0x36, 0x47, 0x06, 0x81, 0x6a, 0xba, 0x3e, 0x25, 0x71, 0x78, 0x50,
                0xc2, 0x6c, 0x9c, 0xd0, 0xd8, 0x9d
            ]
        );
        let empty = reference_sha1(b"");
        assert_eq!(
            empty,
            [
                0xda, 0x39, 0xa3, 0xee, 0x5e, 0x6b, 0x4b, 0x0d, 0x32, 0x55, 0xbf, 0xef, 0x95, 0x60,
                0x18, 0x90, 0xaf, 0xd8, 0x07, 0x09
            ]
        );
    }

    #[test]
    fn sha1_entropy_is_uniform() {
        for name in TEST_TRIAL_NAMES {
            let generator = Sha1Generator {
                trial_name: name,
                primitives: ReferencePrimitives,
            };
            perform_entropy_uniformity_test(name, &generator);
        }
    }

    #[test]
    fn normalized_murmur_hash_entropy_is_uniform() {
        for name in TEST_TRIAL_NAMES {
            let generator = NormalizedMurmurHashGenerator { trial_name: name };
            perform_entropy_uniformity_test(name, &generator);
        }
    }
}
