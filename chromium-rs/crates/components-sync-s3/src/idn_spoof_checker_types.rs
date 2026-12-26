// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/url_formatter/spoof_checks/idn_spoof_checker_types.h`.

/// `SkeletonType`: what a skeleton of a domain covers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum SkeletonType {
    /// The full domain, such as google.corn.
    #[default]
    Full = 0,
    /// The domain with the `.` and `-` removed, such as googlecorn.
    SeparatorsRemoved = 1,
}

/// `kMaxValue` of [`SkeletonType`].
pub const SKELETON_TYPE_MAX_VALUE: SkeletonType = SkeletonType::SeparatorsRemoved;

/// `kSkeletonTypeBitLength`.
pub const SKELETON_TYPE_BIT_LENGTH: u8 = 1;

/// `TopDomainEntry`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TopDomainEntry {
    /// The domain in ASCII, which is punycode for an IDN.
    pub domain: String,
    /// Whether the domain is in the top bucket, the most popular domains. Those
    /// domains can have more skeletons.
    pub is_top_bucket: bool,
    /// The type of the skeleton that the trie node stores.
    pub skeleton_type: SkeletonType,
}

/// `IDNSpoofCheckerResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdnSpoofCheckerResult {
    /// The spoof checks were not run, because the domain is not an IDN. Never
    /// returned by the safe-to-display check.
    None,
    /// The domain passed all spoof checks.
    Safe,
    /// Failed the ICU spoof checks, such as Greek mixed with Latin.
    IcuSpoofChecks,
    /// The domain contains deviation characters.
    DeviationCharacters,
    /// The domain contains characters that only some TLDs allow, such as thorn
    /// outside Icelandic.
    TldSpecificCharacters,
    /// The domain has an unsafe middle dot.
    UnsafeMiddleDot,
    /// The domain is only Latin-like characters from a non-Latin script.
    WholeScriptConfusable,
    /// The domain is only characters that look like digits.
    DigitLookalikes,
    /// The domain mixes non-ASCII Latin with non-Latin characters.
    NonAsciiLatinCharMixedWithNonLatin,
    /// The domain has a dangerous pattern, mostly mixing Latin and CJK.
    DangerousPattern,
}
