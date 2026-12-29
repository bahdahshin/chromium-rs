// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/filling/field_filling_skip_reason.h`
//! and `.cc`.

/// Why a field was not filled. The values are recorded as metrics, so they
/// must not change or be reused. The values that the C++ marks as deprecated
/// are not here, and their numbers are not used again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum FieldFillingSkipReason {
    #[default]
    Unknown = 0,
    NotSkipped = 1,
    NotInFilledSection = 2,
    NotFocused = 3,
    // 4 is kFormChanged, deprecated.
    InvisibleField = 5,
    ValuePrefilled = 6,
    UserFilledFields = 7,
    AlreadyAutofilled = 8,
    // 9 is kNoFillableGroup, deprecated.
    RefillNotInInitialFill = 10,
    // 11 is kExpiredCards, deprecated.
    FillingLimitReachedType = 12,
    UnrecognizedAutocompleteAttribute = 13,
    // 14 and 15 are deprecated.
    NoValueToFill = 16,
    AutofilledValueDidNotChange = 17,
    /// The field was blocked by either a different filling operation (which
    /// will fill it) or by another product (e.g., by AutofillAi).
    BlockedByOtherFillingOperationOrProduct = 18,
    IframeSecurityPolicy = 19,
}

impl FieldFillingSkipReason {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::IframeSecurityPolicy;
}

/// `GetSkipFieldFillLogMessage(skip_reason)`: the message that is logged for
/// the reason. Returns `None` for [`FieldFillingSkipReason::Unknown`], which the
/// C++ reaches only through `NOTREACHED()`.
pub fn get_skip_field_fill_log_message(
    skip_reason: FieldFillingSkipReason,
) -> Option<&'static str> {
    use FieldFillingSkipReason::*;
    Some(match skip_reason {
        NotInFilledSection => "Skipped: Not part of filled section",
        NotFocused => "Skipped: Only fill when focused",
        UnrecognizedAutocompleteAttribute => "Skipped: Unrecognized autocomplete attribute",
        InvisibleField => "Skipped: Invisible field",
        ValuePrefilled => "Skipped: Value is prefilled",
        UserFilledFields => "Skipped: User filled the field",
        AlreadyAutofilled => "Skipped: Field is already autofilled.",
        RefillNotInInitialFill => "Skipped: Refill field type not permitted based on initial fill",
        FillingLimitReachedType => "Skipped: Field type filling limit reached",
        NoValueToFill => "Skipped: No value to fill.",
        AutofilledValueDidNotChange => "Skipped: Field already autofilled with same value.",
        BlockedByOtherFillingOperationOrProduct => {
            "Skipped: Blocked by other filling operation or product."
        }
        IframeSecurityPolicy => "Skipped: Field violates the iframe security policy.",
        NotSkipped => "Fillable",
        Unknown => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_the_metrics_numbers() {
        assert_eq!(FieldFillingSkipReason::Unknown as u8, 0);
        assert_eq!(FieldFillingSkipReason::RefillNotInInitialFill as u8, 10);
        assert_eq!(FieldFillingSkipReason::MAX_VALUE as u8, 19);
    }

    #[test]
    fn messages_are_the_cpp_strings() {
        assert_eq!(
            get_skip_field_fill_log_message(FieldFillingSkipReason::NotSkipped),
            Some("Fillable")
        );
        assert_eq!(
            get_skip_field_fill_log_message(FieldFillingSkipReason::AlreadyAutofilled),
            Some("Skipped: Field is already autofilled.")
        );
        assert_eq!(
            get_skip_field_fill_log_message(FieldFillingSkipReason::Unknown),
            None
        );
    }
}
