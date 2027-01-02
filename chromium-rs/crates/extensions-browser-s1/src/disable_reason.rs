// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/browser/disable_reason.{h,cc}`: the reasons an extension
//! may be disabled, and the conversions between a set of reasons, a bit flag,
//! and a set of integers.
//!
//! The reasons are used in histograms and in the preferences, so their values
//! are never changed, and new reasons are added at the end.
//!
//! `base::flat_set<int>` is a `BTreeSet<i32>`, and `base::flat_set<DisableReason>`
//! is a `BTreeSet<DisableReason>`. Both keep their elements sorted, as the C++
//! does.
//!
//! The C++ `DISABLE_REASON_LAST` is [`DisableReason::DisableReasonLast`].
//! Its `static_assert` that the bit mask fits in an `int` is true for `i32`,
//! and it is not repeated in Rust.

use std::collections::BTreeSet;

/// `disable_reason::DisableReason`. Each value is one bit, except
/// `DisableNone`, which is 0.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DisableReason {
    DisableNone = 0,
    DisableUserAction = 1 << 0,
    DisablePermissionsIncrease = 1 << 1,
    DisableReload = 1 << 2,
    DisableUnsupportedRequirement = 1 << 3,
    DisableSideloadWipeout = 1 << 4,
    /// Deprecated. Do not use in new code.
    DeprecatedDisableUnknownFromSync = 1 << 5,
    /// Disabled because we could not verify the install.
    DisableNotVerified = 1 << 8,
    DisableGreylist = 1 << 9,
    DisableCorrupted = 1 << 10,
    DisableRemoteInstall = 1 << 11,
    /// External extensions might be disabled for user prompting.
    DisableExternalExtension = 1 << 13,
    /// Doesn't meet minimum version requirement.
    DisableUpdateRequiredByPolicy = 1 << 14,
    /// Supervised user needs approval by custodian.
    DisableCustodianApprovalRequired = 1 << 15,
    /// Blocked due to management policy.
    DisableBlockedByPolicy = 1 << 16,
    DisableReinstall = 1 << 19,
    /// Disabled by Safe Browsing extension allowlist enforcement.
    DisableNotAllowlisted = 1 << 20,
    /// Deprecated, do not use in new code.
    DeprecatedDisableNotAshKeeplisted = 1 << 21,
    /// Disabled by policy when the extension is unpublished from the web store.
    DisablePublishedInStoreRequiredByPolicy = 1 << 22,
    /// Disabled because the extension uses an unsupported manifest version.
    DisableUnsupportedManifestVersion = 1 << 23,
    /// Disabled because the extension is a "developer extension" (for example, an
    /// unpacked extension) while the developer mode is OFF.
    DisableUnsupportedDeveloperExtension = 1 << 24,
    /// Disabled because of an unknown reason. Never written to the prefs; it
    /// marks that unknown reasons are present at runtime.
    DisableUnknown = 1 << 25,
    /// Disabled because the extension failed cloud policy-related checks.
    DisableBlockedByCloudPolicyCheck = 1 << 26,
    /// Disabled by another extension via the management API.
    DisableByAnotherExtension = 1 << 27,
    /// This should always be the last value.
    DisableReasonLast = 1 << 28,
}

/// `DisableReasonSet`: a set of reasons.
pub type DisableReasonSet = BTreeSet<DisableReason>;

/// The reasons that `IsValidDisableReason` accepts: every reason except
/// `DisableReasonLast`.
const VALID_DISABLE_REASONS: [DisableReason; 24] = [
    DisableReason::DisableNone,
    DisableReason::DisableUserAction,
    DisableReason::DisablePermissionsIncrease,
    DisableReason::DisableReload,
    DisableReason::DisableUnsupportedRequirement,
    DisableReason::DisableSideloadWipeout,
    DisableReason::DeprecatedDisableUnknownFromSync,
    DisableReason::DisableNotVerified,
    DisableReason::DisableGreylist,
    DisableReason::DisableCorrupted,
    DisableReason::DisableRemoteInstall,
    DisableReason::DisableExternalExtension,
    DisableReason::DisableUpdateRequiredByPolicy,
    DisableReason::DisableCustodianApprovalRequired,
    DisableReason::DisableBlockedByPolicy,
    DisableReason::DisableReinstall,
    DisableReason::DisableNotAllowlisted,
    DisableReason::DeprecatedDisableNotAshKeeplisted,
    DisableReason::DisablePublishedInStoreRequiredByPolicy,
    DisableReason::DisableUnsupportedManifestVersion,
    DisableReason::DisableUnsupportedDeveloperExtension,
    DisableReason::DisableUnknown,
    DisableReason::DisableBlockedByCloudPolicyCheck,
    DisableReason::DisableByAnotherExtension,
];

/// Validates that `reason` is a valid `DisableReason` (i.e. we have an enum
/// value for it).
pub fn is_valid_disable_reason(reason: i32) -> bool {
    VALID_DISABLE_REASONS
        .iter()
        .any(|valid| *valid as i32 == reason)
}

/// Converts a set of single-bit reasons to a bit flag: the bitwise OR of the
/// values.
///
/// # Panics
///
/// Panics if an element has more than one bit set (`CHECK_EQ`).
pub fn integer_set_to_bitflag(set: &BTreeSet<i32>) -> i32 {
    let mut bitflag = 0;
    for &reason in set {
        // `reason - 1` wraps, as the C++ does for the value 0 and below.
        assert_eq!(
            reason & reason.wrapping_sub(1),
            0,
            "Only one bit should be set for each reason"
        );
        bitflag |= reason;
    }
    bitflag
}

/// Converts a bit flag to the set of its bits, from bit 0 to bit 31.
pub fn bitflag_to_integer_set(bit_flag: i32) -> BTreeSet<i32> {
    let mut set = BTreeSet::new();
    for i in 0..32 {
        let val = 1i32 << i;
        if bit_flag & val != 0 {
            set.insert(val);
        }
    }
    set
}

/// Converts a `DisableReasonSet` to a set of integers. This is useful for code
/// which works with ExtensionPrefs's raw disable reason setters.
pub fn disable_reason_set_to_integer_set(set: &DisableReasonSet) -> BTreeSet<i32> {
    set.iter().map(|reason| *reason as i32).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enum_values_are_bits() {
        assert_eq!(0, DisableReason::DisableNone as i32);
        assert_eq!(1, DisableReason::DisableUserAction as i32);
        assert_eq!(1 << 8, DisableReason::DisableNotVerified as i32);
        assert_eq!(1 << 25, DisableReason::DisableUnknown as i32);
        assert_eq!(1 << 27, DisableReason::DisableByAnotherExtension as i32);
        assert_eq!(1 << 28, DisableReason::DisableReasonLast as i32);
    }

    #[test]
    fn is_valid_disable_reason_accepts_every_reason_but_last() {
        for reason in VALID_DISABLE_REASONS {
            assert!(is_valid_disable_reason(reason as i32), "{reason:?}");
        }
        assert!(!is_valid_disable_reason(
            DisableReason::DisableReasonLast as i32
        ));
        assert!(!is_valid_disable_reason(3));
        assert!(!is_valid_disable_reason(-1));
        assert!(!is_valid_disable_reason(1 << 12));
    }

    #[test]
    fn integer_set_to_bitflag_ors_the_values() {
        let set = BTreeSet::from([0, 1 << 1, 1 << 9]);
        assert_eq!((1 << 1) | (1 << 9), integer_set_to_bitflag(&set));
        assert_eq!(0, integer_set_to_bitflag(&BTreeSet::new()));
    }

    #[test]
    #[should_panic(expected = "Only one bit should be set for each reason")]
    fn integer_set_to_bitflag_rejects_two_bits() {
        let _ = integer_set_to_bitflag(&BTreeSet::from([3]));
    }

    #[test]
    #[should_panic(expected = "Only one bit should be set for each reason")]
    fn integer_set_to_bitflag_rejects_negative_values() {
        let _ = integer_set_to_bitflag(&BTreeSet::from([-1]));
    }

    #[test]
    fn bitflag_to_integer_set_lists_the_bits() {
        assert_eq!(BTreeSet::new(), bitflag_to_integer_set(0));
        assert_eq!(
            BTreeSet::from([1, 1 << 4, 1 << 30]),
            bitflag_to_integer_set(1 | (1 << 4) | (1 << 30))
        );
        // Bit 31 is the sign bit of an int, and it is listed as the value
        // `i32::MIN`.
        assert_eq!(BTreeSet::from([i32::MIN]), bitflag_to_integer_set(i32::MIN));
    }

    #[test]
    fn bitflag_round_trips_through_the_set() {
        let flag = (1 << 2) | (1 << 16) | (1 << 27);
        assert_eq!(flag, integer_set_to_bitflag(&bitflag_to_integer_set(flag)));
    }

    #[test]
    fn disable_reason_set_converts_to_integers() {
        let set: DisableReasonSet = BTreeSet::from([
            DisableReason::DisableReload,
            DisableReason::DisableUserAction,
        ]);
        assert_eq!(
            BTreeSet::from([1, 1 << 2]),
            disable_reason_set_to_integer_set(&set)
        );
        assert_eq!(
            BTreeSet::new(),
            disable_reason_set_to_integer_set(&BTreeSet::new())
        );
    }
}
