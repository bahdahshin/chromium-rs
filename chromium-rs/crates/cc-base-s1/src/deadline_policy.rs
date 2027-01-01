// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `cc/layers/deadline_policy.h`: how long a commit may wait for the frames of
//! the layers that it changes.

use std::fmt;

/// `DeadlinePolicy::Type`. It is named `DeadlinePolicyType` because Rust has no
/// nested type with that name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeadlinePolicyType {
    UseExistingDeadline,
    UseDefaultDeadline,
    UseSpecifiedDeadline,
    UseInfiniteDeadline,
}

/// `cc::DeadlinePolicy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeadlinePolicy {
    policy_type: DeadlinePolicyType,
    deadline_in_frames: Option<u32>,
}

impl DeadlinePolicy {
    /// Use the deadline that is already in effect.
    pub fn use_existing_deadline() -> Self {
        Self::new(DeadlinePolicyType::UseExistingDeadline, None)
    }

    /// Use the default deadline.
    pub fn use_default_deadline() -> Self {
        Self::new(DeadlinePolicyType::UseDefaultDeadline, None)
    }

    /// Use a deadline of `deadline_in_frames` frames.
    pub fn use_specified_deadline(deadline_in_frames: u32) -> Self {
        Self::new(
            DeadlinePolicyType::UseSpecifiedDeadline,
            Some(deadline_in_frames),
        )
    }

    /// Never stop waiting. The deadline is `u32::MAX` frames.
    pub fn use_infinite_deadline() -> Self {
        Self::new(DeadlinePolicyType::UseInfiniteDeadline, Some(u32::MAX))
    }

    fn new(policy_type: DeadlinePolicyType, deadline_in_frames: Option<u32>) -> Self {
        Self {
            policy_type,
            deadline_in_frames,
        }
    }

    /// Returns true for `UseExistingDeadline`.
    pub fn is_use_existing_deadline(&self) -> bool {
        self.policy_type == DeadlinePolicyType::UseExistingDeadline
    }

    /// The deadline in frames. The policy must not be `UseExistingDeadline`,
    /// which the C++ checks with a DCHECK.
    pub fn deadline_in_frames(&self) -> Option<u32> {
        debug_assert!(matches!(
            self.policy_type,
            DeadlinePolicyType::UseDefaultDeadline
                | DeadlinePolicyType::UseSpecifiedDeadline
                | DeadlinePolicyType::UseInfiniteDeadline
        ));
        self.deadline_in_frames
    }

    /// The type of the policy.
    pub fn policy_type(&self) -> DeadlinePolicyType {
        self.policy_type
    }
}

fn policy_to_string(policy_type: DeadlinePolicyType) -> &'static str {
    match policy_type {
        DeadlinePolicyType::UseExistingDeadline => "UseExistingDeadline",
        DeadlinePolicyType::UseDefaultDeadline => "UseDefaultDeadline",
        DeadlinePolicyType::UseSpecifiedDeadline => "UseSpecifiedDeadline",
        DeadlinePolicyType::UseInfiniteDeadline => "UseInfiniteDeadline",
    }
}

/// `ToString()`. The frame count is printed with `%d`, as in the C++, so a
/// count above `i32::MAX` prints as a negative number, and a missing count
/// prints as -1.
impl fmt::Display for DeadlinePolicy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let frames = self.deadline_in_frames.unwrap_or(u32::MAX) as i32;
        write!(
            f,
            "DeadlinePolicy({}, {})",
            policy_to_string(self.policy_type),
            frames
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constructors_set_the_type() {
        assert_eq!(
            DeadlinePolicyType::UseExistingDeadline,
            DeadlinePolicy::use_existing_deadline().policy_type()
        );
        assert_eq!(
            DeadlinePolicyType::UseDefaultDeadline,
            DeadlinePolicy::use_default_deadline().policy_type()
        );
        assert_eq!(
            DeadlinePolicyType::UseSpecifiedDeadline,
            DeadlinePolicy::use_specified_deadline(3).policy_type()
        );
        assert_eq!(
            DeadlinePolicyType::UseInfiniteDeadline,
            DeadlinePolicy::use_infinite_deadline().policy_type()
        );
    }

    #[test]
    fn is_use_existing_deadline_only_for_that_type() {
        assert!(DeadlinePolicy::use_existing_deadline().is_use_existing_deadline());
        assert!(!DeadlinePolicy::use_default_deadline().is_use_existing_deadline());
        assert!(!DeadlinePolicy::use_specified_deadline(1).is_use_existing_deadline());
        assert!(!DeadlinePolicy::use_infinite_deadline().is_use_existing_deadline());
    }

    #[test]
    fn deadline_in_frames_values() {
        assert_eq!(
            None,
            DeadlinePolicy::use_default_deadline().deadline_in_frames()
        );
        assert_eq!(
            Some(7),
            DeadlinePolicy::use_specified_deadline(7).deadline_in_frames()
        );
        assert_eq!(
            Some(0),
            DeadlinePolicy::use_specified_deadline(0).deadline_in_frames()
        );
        assert_eq!(
            Some(u32::MAX),
            DeadlinePolicy::use_infinite_deadline().deadline_in_frames()
        );
    }

    #[test]
    fn to_string_matches_the_cc_format() {
        assert_eq!(
            "DeadlinePolicy(UseExistingDeadline, -1)",
            DeadlinePolicy::use_existing_deadline().to_string()
        );
        assert_eq!(
            "DeadlinePolicy(UseDefaultDeadline, -1)",
            DeadlinePolicy::use_default_deadline().to_string()
        );
        assert_eq!(
            "DeadlinePolicy(UseSpecifiedDeadline, 5)",
            DeadlinePolicy::use_specified_deadline(5).to_string()
        );
        assert_eq!(
            "DeadlinePolicy(UseInfiniteDeadline, -1)",
            DeadlinePolicy::use_infinite_deadline().to_string()
        );
    }

    #[test]
    fn to_string_prints_large_counts_as_signed() {
        assert_eq!(
            "DeadlinePolicy(UseSpecifiedDeadline, -2147483648)",
            DeadlinePolicy::use_specified_deadline(1 << 31).to_string()
        );
    }

    #[test]
    fn equality_compares_type_and_count() {
        assert_eq!(
            DeadlinePolicy::use_specified_deadline(2),
            DeadlinePolicy::use_specified_deadline(2)
        );
        assert_ne!(
            DeadlinePolicy::use_specified_deadline(2),
            DeadlinePolicy::use_specified_deadline(3)
        );
        assert_ne!(
            DeadlinePolicy::use_default_deadline(),
            DeadlinePolicy::use_existing_deadline()
        );
    }
}
