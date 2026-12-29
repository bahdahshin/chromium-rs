// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the `VerificationStatus` functions in
//! autofill_structured_address_component.h and .cc.

/// Represents the validation status of value stored in the AutofillProfile.
/// The discriminants are the integer values stored in SQL and must not change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum VerificationStatus {
    /// No verification status assigned.
    NoStatus = 0,
    /// The value token was parsed from a parent token.
    Parsed = 1,
    /// Value was built from its subcomponents.
    Formatted = 2,
    /// The value was observed in a form transmission.
    Observed = 3,
    /// The user used the autofill settings to verify and store this token.
    UserVerified = 4,
    /// The token was parsed by the server.
    ServerParsed = 5,
}

/// The largest valid discriminant, `kMaxValue` in C++.
pub const MAX_VALUE: VerificationStatus = VerificationStatus::ServerParsed;

/// Validates a raw value corresponding to a `VerificationStatus` and returns
/// the corresponding enum value if valid and `None` otherwise.
pub fn to_safe_verification_status(raw_value: i32) -> Option<VerificationStatus> {
    match raw_value {
        0 => Some(VerificationStatus::NoStatus),
        1 => Some(VerificationStatus::Parsed),
        2 => Some(VerificationStatus::Formatted),
        3 => Some(VerificationStatus::Observed),
        4 => Some(VerificationStatus::UserVerified),
        5 => Some(VerificationStatus::ServerParsed),
        _ => None,
    }
}

/// Returns a string view representation of `status`.
pub fn verification_status_to_str(status: VerificationStatus) -> &'static str {
    match status {
        VerificationStatus::NoStatus => "NoStatus",
        VerificationStatus::Parsed => "Parsed",
        VerificationStatus::Formatted => "Formatted",
        VerificationStatus::Observed => "Observed",
        VerificationStatus::ServerParsed => "ServerParsed",
        VerificationStatus::UserVerified => "UserVerified",
    }
}

/// Prints the string representation of `status`, like C++ `operator<<`.
impl std::fmt::Display for VerificationStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(verification_status_to_str(*self))
    }
}

/// Returns true if `left` has a less significant verification status compared
/// to `right`.
pub fn is_less_significant_verification_status(
    left: VerificationStatus,
    right: VerificationStatus,
) -> bool {
    // Both kUserVerified and kObserved are larger than kServerParsed, although
    // the underlying integer suggests otherwise.
    if left == VerificationStatus::ServerParsed
        && (right == VerificationStatus::Observed || right == VerificationStatus::UserVerified)
    {
        return true;
    }

    if right == VerificationStatus::ServerParsed
        && (left == VerificationStatus::Observed || left == VerificationStatus::UserVerified)
    {
        return false;
    }

    // In all other cases, it is sufficient to compare the integer values.
    (left as i32) < (right as i32)
}

/// Returns the more significant verification status according to
/// `is_less_significant_verification_status`.
pub fn get_more_significant_verification_status(
    left: VerificationStatus,
    right: VerificationStatus,
) -> VerificationStatus {
    if is_less_significant_verification_status(left, right) {
        return right;
    }
    left
}

#[cfg(test)]
mod tests {
    use super::VerificationStatus::*;
    use super::*;

    // No C++ unit test covers this function. The expectations come from the C++ source.
    #[test]
    fn test_is_less_significant_verification_status() {
        assert!(is_less_significant_verification_status(Parsed, Formatted));
        assert!(is_less_significant_verification_status(
            Parsed,
            ServerParsed
        ));
        assert!(is_less_significant_verification_status(
            ServerParsed,
            Observed
        ));
        assert!(is_less_significant_verification_status(
            ServerParsed,
            UserVerified
        ));
        assert!(!is_less_significant_verification_status(
            ServerParsed,
            Formatted
        ));
        assert!(!is_less_significant_verification_status(
            ServerParsed,
            Parsed
        ));
        assert!(!is_less_significant_verification_status(
            Observed,
            ServerParsed
        ));
        assert!(!is_less_significant_verification_status(
            UserVerified,
            ServerParsed
        ));
    }

    // No C++ unit test covers this function. The expectations come from the C++ source.
    #[test]
    fn get_more_significant_verification_status_cases() {
        assert_eq!(
            get_more_significant_verification_status(Formatted, Parsed),
            Formatted
        );
        assert_eq!(
            get_more_significant_verification_status(Formatted, Observed),
            Observed
        );
        assert_eq!(
            get_more_significant_verification_status(UserVerified, UserVerified),
            UserVerified
        );
    }

    // Derived from ToSafeVerificationStatus in the C++ source.
    #[test]
    fn to_safe_verification_status_accepts_only_enum_values() {
        assert_eq!(to_safe_verification_status(0), Some(NoStatus));
        assert_eq!(to_safe_verification_status(1), Some(Parsed));
        assert_eq!(to_safe_verification_status(2), Some(Formatted));
        assert_eq!(to_safe_verification_status(3), Some(Observed));
        assert_eq!(to_safe_verification_status(4), Some(UserVerified));
        assert_eq!(to_safe_verification_status(5), Some(ServerParsed));
        assert_eq!(to_safe_verification_status(-1), None);
        assert_eq!(to_safe_verification_status(6), None);
        assert_eq!(to_safe_verification_status(i32::MAX), None);
        assert_eq!(to_safe_verification_status(i32::MIN), None);
    }

    // Derived from VerificationStatusToStringView in the C++ source.
    #[test]
    fn to_str_names() {
        assert_eq!(verification_status_to_str(NoStatus), "NoStatus");
        assert_eq!(verification_status_to_str(Parsed), "Parsed");
        assert_eq!(verification_status_to_str(Formatted), "Formatted");
        assert_eq!(verification_status_to_str(Observed), "Observed");
        assert_eq!(verification_status_to_str(ServerParsed), "ServerParsed");
        assert_eq!(verification_status_to_str(UserVerified), "UserVerified");
    }

    #[test]
    fn max_value_is_server_parsed() {
        assert_eq!(MAX_VALUE, ServerParsed);
        assert_eq!(MAX_VALUE as i32, 5);
    }
}
