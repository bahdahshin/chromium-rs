// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_string.h` and
//! `password_string.cc`.
//!
//! A [`PasswordString`] keeps a password as UTF-16 code units. Whether the
//! units are kept in plain memory or in a [`ProcessBoundU16String`] is decided
//! when the value is created, from the state of
//! `features::kUseProcessBoundPasswordString` in the `FeatureList` that the
//! caller passes. C++ reads the process-wide feature list instead. Without a
//! passed list, [`PasswordString::new`] uses the default: plain memory.
//!
//! Moves: a Rust move already leaves no value behind, so the C++ move
//! constructor's clearing of the source is done by [`std::mem::take`], which
//! leaves an empty `PasswordString` in the source.

use std::hash::{DefaultHasher, Hash, Hasher};

use chromium_base::feature::FeatureList;
use crypto_s1::process_bound_string::{ProcessBoundU16String, SecureU16String};

use crate::browser::features::password_features::USE_PROCESS_BOUND_PASSWORD_STRING;

/// Where the units of a password are kept.
#[derive(Clone)]
enum Backing {
    /// `std::u16string`.
    Plain(Vec<u16>),
    /// `crypto::ProcessBoundU16String`.
    ProcessBound(ProcessBoundU16String),
}

/// The state of the `kUseProcessBoundPasswordString` feature, for a value that
/// is created now. `UseProcessBoundBacking()` in C++.
fn use_process_bound_backing(features: &FeatureList) -> bool {
    features.is_enabled(&USE_PROCESS_BOUND_PASSWORD_STRING)
}

/// A password. Its content is never printed by `Debug`.
#[derive(Clone)]
pub struct PasswordString {
    value: Backing,
}

impl PasswordString {
    /// `PasswordString(std::u16string&& plaintext)` with the default feature
    /// state, which keeps the password in plain memory.
    pub fn new(plaintext: Vec<u16>) -> Self {
        Self::with_features(plaintext, &FeatureList::default())
    }

    /// `PasswordString(std::u16string&& plaintext)`, with the feature state
    /// taken from `features`. The units of `plaintext` are consumed. With the
    /// process-bound backing, the vector is zeroed after it has been copied
    /// into the encrypted storage.
    pub fn with_features(mut plaintext: Vec<u16>, features: &FeatureList) -> Self {
        let value = if use_process_bound_backing(features) {
            let stored = ProcessBoundU16String::new(&plaintext, true);
            plaintext.fill(0);
            Backing::ProcessBound(stored)
        } else {
            Backing::Plain(plaintext)
        };
        Self { value }
    }

    /// Returns the password as a `crypto::SecureU16String`. This is the
    /// preferred read path: callers that only need to compare, fill or hash the
    /// password should use this, so that the plaintext lives as briefly as
    /// possible.
    pub fn secure_value(&self) -> SecureU16String {
        match &self.value {
            Backing::ProcessBound(stored) => stored.secure_value(),
            Backing::Plain(plain) => SecureU16String::from_slice(plain),
        }
    }

    /// Returns the password as a plain `Vec<u16>`. Prefer
    /// [`PasswordString::secure_value`] when possible.
    pub fn value(&self) -> Vec<u16> {
        match &self.value {
            Backing::ProcessBound(stored) => stored.value(),
            Backing::Plain(plain) => plain.clone(),
        }
    }

    /// Returns true if the password is empty. Does not decrypt.
    pub fn empty(&self) -> bool {
        self.size() == 0
    }

    /// Returns the length of the password, in UTF-16 code units. Does not
    /// decrypt.
    pub fn size(&self) -> usize {
        match &self.value {
            Backing::ProcessBound(stored) => stored.size(),
            Backing::Plain(plain) => plain.len(),
        }
    }

    /// Makes the password empty. The backing keeps its kind.
    pub fn clear(&mut self) {
        match &mut self.value {
            Backing::ProcessBound(stored) => *stored = ProcessBoundU16String::default(),
            Backing::Plain(plain) => plain.clear(),
        }
    }

    /// Compares the password with `rhs` units. Decrypts only when the sizes
    /// are equal. The decrypted copy is zeroed after the comparison, as the
    /// C++ `operator==(const PasswordString&, const std::u16string&)` does.
    fn eq_units(&self, rhs: &[u16]) -> bool {
        if self.size() != rhs.len() {
            return false;
        }
        match &self.value {
            Backing::Plain(plain) => plain.as_slice() == rhs,
            Backing::ProcessBound(stored) => {
                let mut decrypted = stored.value();
                let equal = decrypted.as_slice() == rhs;
                decrypted.fill(0);
                equal
            }
        }
    }
}

impl Default for PasswordString {
    /// `PasswordString()`: an empty password, which is `PasswordString(std::u16string())`.
    fn default() -> Self {
        Self::new(Vec::new())
    }
}

impl std::fmt::Debug for PasswordString {
    /// Prints only that a password is there. The content is never printed.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PasswordString(..)")
    }
}

impl PartialEq for PasswordString {
    /// Short circuits when the sizes differ, which avoids decryptions.
    fn eq(&self, other: &Self) -> bool {
        if self.size() != other.size() {
            return false;
        }
        self.secure_value() == other.secure_value()
    }
}

impl Eq for PasswordString {}

impl PartialEq<SecureU16String> for PasswordString {
    fn eq(&self, rhs: &SecureU16String) -> bool {
        if self.size() != rhs.len() {
            return false;
        }
        self.secure_value() == *rhs
    }
}

impl PartialEq<[u16]> for PasswordString {
    fn eq(&self, rhs: &[u16]) -> bool {
        self.eq_units(rhs)
    }
}

impl PartialEq<Vec<u16>> for PasswordString {
    fn eq(&self, rhs: &Vec<u16>) -> bool {
        self.eq_units(rhs.as_slice())
    }
}

impl PartialEq<&str> for PasswordString {
    /// `operator==(const PasswordString&, const char16_t*)`: the text is read as
    /// UTF-16 up to its first NUL, as `std::u16string(rhs)` does.
    fn eq(&self, rhs: &&str) -> bool {
        let units: Vec<u16> = rhs.encode_utf16().take_while(|&unit| unit != 0).collect();
        self.eq_units(&units)
    }
}

impl Hash for PasswordString {
    /// `AbslHashValue`: hashes the units, so that it agrees with
    /// [`TransparentHash::hash_slice`].
    fn hash<H: Hasher>(&self, state: &mut H) {
        let units = self.secure_value();
        units.as_slice().hash(state);
    }
}

/// Hashes a password, or a slice of units, the same way. This is
/// `PasswordString::TransparentHash`.
#[derive(Clone, Copy, Debug, Default)]
pub struct TransparentHash;

impl TransparentHash {
    /// `TransparentHash::operator()(const PasswordString&)`.
    pub fn hash_password(&self, password: &PasswordString) -> u64 {
        let units = password.secure_value();
        hash_units(units.as_slice())
    }

    /// `TransparentHash::operator()(std::u16string_view)`.
    pub fn hash_slice(&self, password: &[u16]) -> u64 {
        hash_units(password)
    }
}

fn hash_units(units: &[u16]) -> u64 {
    let mut hasher = DefaultHasher::new();
    units.hash(&mut hasher);
    hasher.finish()
}

/// Compares passwords and slices of units. This is
/// `PasswordString::TransparentEqual`.
#[derive(Clone, Copy, Debug, Default)]
pub struct TransparentEqual;

impl TransparentEqual {
    /// `TransparentEqual::operator()(const PasswordString&, const PasswordString&)`.
    pub fn eq_passwords(&self, lhs: &PasswordString, rhs: &PasswordString) -> bool {
        lhs == rhs
    }

    /// `TransparentEqual::operator()(const PasswordString&, std::u16string_view)`.
    pub fn eq_password_and_slice(&self, lhs: &PasswordString, rhs: &[u16]) -> bool {
        lhs.eq_units(rhs)
    }

    /// `TransparentEqual::operator()(std::u16string_view, const PasswordString&)`.
    pub fn eq_slice_and_password(&self, lhs: &[u16], rhs: &PasswordString) -> bool {
        rhs.eq_units(lhs)
    }

    /// `TransparentEqual::operator()(std::u16string_view, std::u16string_view)`.
    pub fn eq_slices(&self, lhs: &[u16], rhs: &[u16]) -> bool {
        lhs == rhs
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// Runs `body` for both states of the feature, as the `TestWithParam<bool>`
    /// of the C++ test does.
    fn for_each_feature_state(body: impl Fn(&FeatureList)) {
        for enabled in [false, true] {
            let mut features = FeatureList::default();
            features.set_enabled(&USE_PROCESS_BOUND_PASSWORD_STRING, enabled);
            body(&features);
        }
    }

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn default_constructed_is_empty() {
        for_each_feature_state(|_| {
            let ps = PasswordString::default();
            assert!(ps.empty());
            assert_eq!(0, ps.size());
            assert_eq!(Vec::<u16>::new(), ps.value());
        });
    }

    #[test]
    fn value_round_trips() {
        for_each_feature_state(|features| {
            let password = units("hunter2");
            let ps = PasswordString::with_features(password.clone(), features);
            assert!(!ps.empty());
            assert_eq!(password.len(), ps.size());
            assert_eq!(password, ps.value());
        });
    }

    #[test]
    fn secure_value_round_trips() {
        for_each_feature_state(|features| {
            let password = units("correct horse battery staple");
            let ps = PasswordString::with_features(password.clone(), features);
            let secure = ps.secure_value();
            assert_eq!(password.len(), secure.len());
            assert_eq!(password, secure.as_slice().to_vec());
        });
    }

    #[test]
    fn empty_password_round_trips() {
        for_each_feature_state(|features| {
            let ps = PasswordString::with_features(Vec::new(), features);
            assert!(ps.empty());
            assert_eq!(0, ps.size());
            assert_eq!(Vec::<u16>::new(), ps.value());
            assert!(ps.secure_value().is_empty());
        });
    }

    #[test]
    fn equality_matches_for_same_value() {
        for_each_feature_state(|features| {
            let a = PasswordString::with_features(units("same"), features);
            let b = PasswordString::with_features(units("same"), features);
            let c = SecureU16String::from_slice(&units("same"));
            let d = units("same");
            assert!(a == b);
            assert!(a == c);
            assert!(a == d);
        });
    }

    #[test]
    fn equality_rejects_different_values() {
        for_each_feature_state(|features| {
            let a = PasswordString::with_features(units("one"), features);
            let b = PasswordString::with_features(units("two"), features);
            assert!(!(a == b));
        });
    }

    #[test]
    fn abseil_hash_value() {
        // `absl::VerifyTypeImplementsAbslHashCorrectly`: equal values hash the
        // same, and values that are not equal are told apart.
        for_each_feature_state(|features| {
            let values = [
                PasswordString::with_features(Vec::new(), features),
                PasswordString::with_features(Vec::new(), features),
                PasswordString::with_features(units("same"), features),
                PasswordString::with_features(units("same"), features),
                PasswordString::with_features(units("different"), features),
            ];
            let hasher = TransparentHash;
            for (i, a) in values.iter().enumerate() {
                for (j, b) in values.iter().enumerate() {
                    let equal = a == b;
                    let same_hash = hasher.hash_password(a) == hasher.hash_password(b);
                    if equal {
                        assert!(same_hash, "equal values {i} and {j} hash differently");
                    } else {
                        assert!(!same_hash, "unequal values {i} and {j} hash the same");
                    }
                }
            }
            assert!(values[0] == values[1]);
            assert!(values[2] == values[3]);
            assert!(!(values[2] == values[4]));
        });
    }

    #[test]
    fn heterogeneous_abseil_hash_value() {
        // The C++ test lists a `PasswordString` and a `u16string_view` for each
        // value. Each pair must be equal under `TransparentEqual` and must hash
        // the same under `TransparentHash`.
        for_each_feature_state(|features| {
            let hash = TransparentHash;
            let equal = TransparentEqual;
            let pairs = [
                (
                    PasswordString::with_features(Vec::new(), features),
                    Vec::<u16>::new(),
                ),
                (
                    PasswordString::with_features(units("same"), features),
                    units("same"),
                ),
                (
                    PasswordString::with_features(units("different"), features),
                    units("different"),
                ),
            ];
            for (password, slice) in &pairs {
                assert!(equal.eq_password_and_slice(password, slice));
                assert!(equal.eq_slice_and_password(slice, password));
                assert_eq!(hash.hash_password(password), hash.hash_slice(slice));
            }
            assert!(!equal.eq_password_and_slice(&pairs[0].0, &pairs[1].1));
            assert!(!equal.eq_slice_and_password(&pairs[2].1, &pairs[1].0));
            assert!(equal.eq_passwords(&pairs[1].0, &pairs[1].0));
            assert!(equal.eq_slices(&pairs[1].1, &pairs[1].1));
        });
    }

    #[test]
    fn heterogeneous_lookup() {
        // `absl::flat_hash_set` with transparent lookup, written as a map from the
        // hash to the passwords with that hash.
        for_each_feature_state(|features| {
            let hash = TransparentHash;
            let equal = TransparentEqual;
            let mut passwords: HashMap<u64, Vec<PasswordString>> = HashMap::new();
            for password in [
                PasswordString::with_features(Vec::new(), features),
                PasswordString::with_features(units("same"), features),
            ] {
                passwords
                    .entry(hash.hash_password(&password))
                    .or_default()
                    .push(password);
            }
            let contains = |slice: &[u16]| {
                passwords
                    .get(&hash.hash_slice(slice))
                    .is_some_and(|bucket| {
                        bucket
                            .iter()
                            .any(|password| equal.eq_password_and_slice(password, slice))
                    })
            };
            assert!(contains(&[]));
            assert!(contains(&units("same")));
            assert!(!contains(&units("different")));
        });
    }

    #[test]
    fn move_construction_clears_source() {
        for_each_feature_state(|features| {
            let mut source = PasswordString::with_features(units("hunter2"), features);
            let moved = std::mem::take(&mut source);
            assert_eq!(moved, "hunter2");
            assert!(source.empty());
            assert_eq!(0, source.size());
            assert_eq!(Vec::<u16>::new(), source.value());
            assert!(source.secure_value().is_empty());
        });
    }

    #[test]
    fn move_assignment_clears_source() {
        for_each_feature_state(|features| {
            let mut source = PasswordString::with_features(units("hunter2"), features);
            let mut moved = PasswordString::with_features(units("placeholder"), features);
            assert_eq!(moved, "placeholder");
            moved = std::mem::take(&mut source);
            assert_eq!(moved, "hunter2");
            assert!(source.empty());
            assert_eq!(0, source.size());
            assert_eq!(Vec::<u16>::new(), source.value());
            assert!(source.secure_value().is_empty());
        });
    }

    #[test]
    fn moved_from_can_be_assigned_again() {
        for_each_feature_state(|features| {
            let mut source = PasswordString::with_features(units("hunter2"), features);
            let moved = std::mem::take(&mut source);
            source = PasswordString::with_features(units("reused"), features);
            assert_eq!(source, "reused");
            assert_eq!(6, source.size());
            assert_eq!(moved, "hunter2");
        });
    }

    #[test]
    fn self_move_assignment_keeps_value() {
        // `ps = std::move(*alias)` with `alias = &ps`. The alias is a `&mut`
        // to the same place, so the move is a take from `*alias` followed by an
        // assignment to it. The value must survive.
        for_each_feature_state(|features| {
            let mut ps = PasswordString::with_features(units("hunter2"), features);
            let alias: &mut PasswordString = &mut ps;
            *alias = std::mem::take(alias);
            assert_eq!(ps, "hunter2");
            assert!(!ps.empty());
        });
    }

    #[test]
    fn copy_leaves_source_intact_and_is_independent() {
        for_each_feature_state(|features| {
            let source = PasswordString::with_features(units("hunter2"), features);
            let mut copy = source.clone();
            assert_eq!(copy, "hunter2");
            assert_eq!(source, "hunter2");
            copy.clear();
            assert!(copy.empty());
            assert_eq!(source, "hunter2");
        });
    }

    #[test]
    fn text_comparison_stops_at_nul() {
        // The text "ab\0cd" is compared as "ab", as `std::u16string(rhs)` does.
        let ps = PasswordString::new(units("ab"));
        assert_eq!(ps, "ab\u{0}cd");
        assert!(!(PasswordString::new(units("ab\u{0}cd")) == "ab"));
    }

    #[test]
    fn debug_does_not_print_the_password() {
        let ps = PasswordString::new(units("hunter2"));
        assert_eq!(format!("{ps:?}"), "PasswordString(..)");
    }

    #[test]
    fn feature_selects_process_bound_backing() {
        let mut features = FeatureList::default();
        assert!(!use_process_bound_backing(&features));
        features.set_enabled(&USE_PROCESS_BOUND_PASSWORD_STRING, true);
        assert!(use_process_bound_backing(&features));
        let ps = PasswordString::with_features(units("hunter2"), &features);
        assert!(matches!(ps.value, Backing::ProcessBound(_)));
        assert_eq!(ps, "hunter2");
    }
}
