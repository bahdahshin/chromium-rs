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
}
