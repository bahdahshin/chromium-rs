// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/image_annotation/image_annotation_utils.{h,cc}.

/// An enum to describe the modes of description engine failure.
///
/// Logged in metrics - do not reuse or reassign values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DescFailureReason {
    #[default]
    Unknown = 0,
    Other = 1,
    PolicyViolation = 2,
    Adult = 3,
}

impl DescFailureReason {
    /// `kMaxValue`.
    pub const MAX_VALUE: DescFailureReason = DescFailureReason::Adult;
}

/// Returns the [`DescFailureReason`] that `reason_string` names, or
/// [`DescFailureReason::Unknown`] if none applies. The names are compared as
/// bytes, so any input is accepted.
pub fn parse_desc_failure_reason(reason_string: &[u8]) -> DescFailureReason {
    match reason_string {
        b"UNKNOWN" => DescFailureReason::Unknown,
        b"OTHER" => DescFailureReason::Other,
        b"POLICY_VIOLATION" => DescFailureReason::PolicyViolation,
        b"ADULT" => DescFailureReason::Adult,
        _ => DescFailureReason::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_each_name() {
        assert_eq!(
            DescFailureReason::Unknown,
            parse_desc_failure_reason(b"UNKNOWN")
        );
        assert_eq!(
            DescFailureReason::Other,
            parse_desc_failure_reason(b"OTHER")
        );
        assert_eq!(
            DescFailureReason::PolicyViolation,
            parse_desc_failure_reason(b"POLICY_VIOLATION")
        );
        assert_eq!(
            DescFailureReason::Adult,
            parse_desc_failure_reason(b"ADULT")
        );
    }

    #[test]
    fn other_input_is_unknown() {
        assert_eq!(DescFailureReason::Unknown, parse_desc_failure_reason(b""));
        assert_eq!(
            DescFailureReason::Unknown,
            parse_desc_failure_reason(b"adult")
        );
        assert_eq!(
            DescFailureReason::Unknown,
            parse_desc_failure_reason(b"ADULT ")
        );
        assert_eq!(
            DescFailureReason::Unknown,
            parse_desc_failure_reason(&[0xff, b'A'])
        );
    }

    #[test]
    fn max_value_is_adult() {
        assert_eq!(3, DescFailureReason::MAX_VALUE as i32);
    }
}
