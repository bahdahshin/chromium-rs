// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/holding_space/holding_space_progress.h` and `.cc`.

use std::ops::{Add, AddAssign};

/// The progress of a holding space item. It is complete, determinate, or
/// indeterminate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HoldingSpaceProgress {
    current_bytes: Option<i64>,
    total_bytes: Option<i64>,
    complete: bool,
    hidden: bool,
}

/// Whether the byte counts show completion.
fn calculate_complete(current_bytes: Option<i64>, total_bytes: Option<i64>) -> bool {
    current_bytes.is_some() && current_bytes == total_bytes
}

impl Default for HoldingSpaceProgress {
    /// An instance that is complete.
    fn default() -> Self {
        Self::new(Some(0), Some(0))
    }
}

impl HoldingSpaceProgress {
    /// An instance for `current_bytes` and `total_bytes`. Its completion is
    /// calculated from the byte counts.
    pub fn new(current_bytes: Option<i64>, total_bytes: Option<i64>) -> Self {
        Self::with_complete(current_bytes, total_bytes, None)
    }

    /// An instance for `current_bytes` and `total_bytes` which is explicitly
    /// complete or incomplete. Without `complete`, the completion is
    /// calculated from the byte counts. If it is true, the two byte counts
    /// must be equal.
    pub fn with_complete(
        current_bytes: Option<i64>,
        total_bytes: Option<i64>,
        complete: Option<bool>,
    ) -> Self {
        Self::with_hidden(current_bytes, total_bytes, complete, false)
    }

    /// Like `with_complete`. A hidden instance is not painted and is not
    /// counted in the cumulative progress.
    pub fn with_hidden(
        current_bytes: Option<i64>,
        total_bytes: Option<i64>,
        complete: Option<bool>,
        hidden: bool,
    ) -> Self {
        let complete = complete.unwrap_or_else(|| calculate_complete(current_bytes, total_bytes));
        debug_assert!(current_bytes.unwrap_or(0) >= 0);
        debug_assert!(total_bytes.unwrap_or(0) >= 0);
        if let (Some(current), Some(total)) = (current_bytes, total_bytes) {
            if complete {
                debug_assert_eq!(current, total);
            } else {
                debug_assert!(current <= total);
            }
        } else {
            debug_assert!(!complete);
        }
        Self {
            current_bytes,
            total_bytes,
            complete,
            hidden,
        }
    }

    /// Returns the progress as a value from 0 to 1. `None` means that the
    /// progress is indeterminate. A value of 1 means complete, and an
    /// incomplete instance with equal byte counts is just below 1.
    pub fn get_value(&self) -> Option<f32> {
        if self.is_complete() {
            return Some(1.0);
        }
        if self.is_indeterminate() {
            return None;
        }
        let (Some(current), Some(total)) = (self.current_bytes, self.total_bytes) else {
            return None;
        };
        // Equal byte counts that are not complete stay just below 1.
        if current == total {
            return Some(1.0 - f32::EPSILON);
        }
        Some((current as f64 / total as f64) as f32)
    }

    /// Whether the progress is complete.
    pub fn is_complete(&self) -> bool {
        self.complete
    }

    /// Whether the progress is indeterminate.
    pub fn is_indeterminate(&self) -> bool {
        self.current_bytes.is_none() || self.total_bytes.is_none()
    }

    /// Whether the progress is hidden. A hidden instance is not painted and is
    /// not counted in the cumulative progress.
    pub fn is_hidden(&self) -> bool {
        self.hidden
    }
}

impl AddAssign for HoldingSpaceProgress {
    fn add_assign(&mut self, rhs: Self) {
        // Hidden instances are not part of a cumulative progress.
        debug_assert!(!self.hidden);
        debug_assert!(!rhs.hidden);
        let temp = *self + rhs;
        self.current_bytes = temp.current_bytes;
        self.total_bytes = temp.total_bytes;
        self.complete = temp.complete;
    }
}

impl Add for HoldingSpaceProgress {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        // Hidden instances are not part of a cumulative progress.
        debug_assert!(!self.hidden);
        debug_assert!(!rhs.hidden);
        // The sum has byte counts only when both sides have them.
        let current_bytes = match (self.current_bytes, rhs.current_bytes) {
            (Some(lhs), Some(rhs)) => Some(lhs.wrapping_add(rhs)),
            _ => None,
        };
        let total_bytes = match (self.total_bytes, rhs.total_bytes) {
            (Some(lhs), Some(rhs)) => Some(lhs.wrapping_add(rhs)),
            _ => None,
        };
        // The sum is complete only when both sides are complete.
        let complete = self.complete && rhs.complete;
        Self::with_complete(current_bytes, total_bytes, Some(complete))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An instance with explicit byte counts and no explicit completion.
    fn progress(current: Option<i64>, total: Option<i64>) -> HoldingSpaceProgress {
        HoldingSpaceProgress::new(current, total)
    }

    // Verifies that `HoldingSpaceProgress()` is WAI.
    #[test]
    fn default_constructor() {
        let progress = HoldingSpaceProgress::default();
        assert_eq!(progress.get_value(), Some(1.0));
        assert!(progress.is_complete());
        assert!(!progress.is_indeterminate());
    }

    // Verifies that `HoldingSpaceProgress(...)` is WAI.
    #[test]
    fn explicit_constructor() {
        {
            let progress = progress(Some(0), Some(0));
            assert_eq!(progress.get_value(), Some(1.0));
            assert!(progress.is_complete());
            assert!(!progress.is_indeterminate());
        }
        {
            let progress = HoldingSpaceProgress::with_complete(Some(0), Some(0), Some(false));
            assert_eq!(progress.get_value(), Some(1.0 - f32::EPSILON));
            assert!(!progress.is_complete());
            assert!(!progress.is_indeterminate());
        }
        {
            let progress = HoldingSpaceProgress::with_complete(Some(0), Some(0), Some(true));
            assert_eq!(progress.get_value(), Some(1.0));
            assert!(progress.is_complete());
            assert!(!progress.is_indeterminate());
        }
        {
            let progress = progress(Some(50), Some(100));
            assert_eq!(progress.get_value(), Some(0.5));
            assert!(!progress.is_complete());
            assert!(!progress.is_indeterminate());
        }
        {
            let progress = HoldingSpaceProgress::with_complete(Some(50), Some(100), Some(false));
            assert_eq!(progress.get_value(), Some(0.5));
            assert!(!progress.is_complete());
            assert!(!progress.is_indeterminate());
        }
        {
            let progress = progress(Some(100), Some(100));
            assert_eq!(progress.get_value(), Some(1.0));
            assert!(progress.is_complete());
            assert!(!progress.is_indeterminate());
        }
        {
            let progress = HoldingSpaceProgress::with_complete(Some(100), Some(100), Some(false));
            assert_eq!(progress.get_value(), Some(1.0 - f32::EPSILON));
            assert!(!progress.is_complete());
            assert!(!progress.is_indeterminate());
        }
        {
            let progress = HoldingSpaceProgress::with_complete(Some(100), Some(100), Some(true));
            assert_eq!(progress.get_value(), Some(1.0));
            assert!(progress.is_complete());
            assert!(!progress.is_indeterminate());
        }
    }

    // Verifies that `HoldingSpaceProgress(const HoldingSpaceProgress&)` is WAI.
    #[test]
    fn copy_constructor() {
        {
            let progress = progress(Some(100), Some(100));
            let copy = progress;
            assert_eq!(copy.get_value(), Some(1.0));
            assert!(copy.is_complete());
            assert!(!copy.is_indeterminate());
            assert_eq!(progress, copy);
        }
        {
            let progress = HoldingSpaceProgress::with_complete(Some(100), Some(100), Some(false));
            let copy = progress;
            assert_eq!(copy.get_value(), Some(1.0 - f32::EPSILON));
            assert!(!copy.is_complete());
            assert!(!copy.is_indeterminate());
            assert_eq!(progress, copy);
        }
        {
            let progress = HoldingSpaceProgress::with_complete(Some(100), Some(100), Some(true));
            let copy = progress;
            assert_eq!(copy.get_value(), Some(1.0));
            assert!(copy.is_complete());
            assert!(!copy.is_indeterminate());
            assert_eq!(progress, copy);
        }
    }

    // Verifies that the `+` operator is WAI.
    #[test]
    fn plus_operator() {
        let test_cases = [
            (
                HoldingSpaceProgress::default(),
                HoldingSpaceProgress::default(),
                HoldingSpaceProgress::default(),
            ),
            (
                HoldingSpaceProgress::default(),
                progress(None, Some(0)),
                progress(None, Some(0)),
            ),
            (
                HoldingSpaceProgress::default(),
                progress(Some(0), None),
                progress(Some(0), None),
            ),
            (
                progress(None, Some(1)),
                progress(None, Some(1)),
                progress(None, Some(2)),
            ),
            (
                progress(Some(1), None),
                progress(Some(1), None),
                progress(Some(2), None),
            ),
            (
                progress(Some(50), Some(100)),
                progress(Some(50), Some(100)),
                progress(Some(100), Some(200)),
            ),
            (
                progress(Some(100), Some(100)),
                progress(Some(100), Some(100)),
                progress(Some(200), Some(200)),
            ),
            (
                HoldingSpaceProgress::with_complete(Some(100), Some(100), Some(true)),
                HoldingSpaceProgress::with_complete(Some(100), Some(100), Some(false)),
                HoldingSpaceProgress::with_complete(Some(200), Some(200), Some(false)),
            ),
        ];
        for (lhs, rhs, expected_result) in test_cases {
            assert_eq!(lhs + rhs, expected_result);
        }
    }

    /// One test case: the progress and the value that it must have.
    struct TestCase<T> {
        progress: HoldingSpaceProgress,
        expected_result: T,
    }

    // Verifies that `HoldingSpaceProgress::GetValue()` is WAI.
    #[test]
    fn get_value() {
        let test_cases = [
            TestCase {
                progress: HoldingSpaceProgress::default(),
                expected_result: Some(1.0),
            },
            TestCase {
                progress: progress(Some(0), Some(0)),
                expected_result: Some(1.0),
            },
            TestCase {
                progress: progress(None, None),
                expected_result: None,
            },
            TestCase {
                progress: progress(None, Some(0)),
                expected_result: None,
            },
            TestCase {
                progress: progress(Some(0), None),
                expected_result: None,
            },
            TestCase {
                progress: progress(Some(50), Some(100)),
                expected_result: Some(0.5),
            },
            TestCase {
                progress: progress(Some(100), Some(100)),
                expected_result: Some(1.0),
            },
            TestCase {
                progress: HoldingSpaceProgress::with_complete(Some(100), Some(100), Some(true)),
                expected_result: Some(1.0),
            },
            TestCase {
                progress: HoldingSpaceProgress::with_complete(Some(100), Some(100), Some(false)),
                expected_result: Some(1.0 - f32::EPSILON),
            },
        ];
        for test_case in test_cases {
            assert_eq!(test_case.progress.get_value(), test_case.expected_result);
        }
    }

    // Verifies that `HoldingSpaceProgress::IsComplete()` is WAI.
    #[test]
    fn is_complete() {
        let test_cases = [
            TestCase {
                progress: HoldingSpaceProgress::default(),
                expected_result: true,
            },
            TestCase {
                progress: progress(Some(0), Some(0)),
                expected_result: true,
            },
            TestCase {
                progress: progress(None, None),
                expected_result: false,
            },
            TestCase {
                progress: progress(None, Some(0)),
                expected_result: false,
            },
            TestCase {
                progress: progress(Some(0), None),
                expected_result: false,
            },
            TestCase {
                progress: progress(Some(50), Some(100)),
                expected_result: false,
            },
            TestCase {
                progress: progress(Some(100), Some(100)),
                expected_result: true,
            },
            TestCase {
                progress: HoldingSpaceProgress::with_complete(Some(100), Some(100), Some(true)),
                expected_result: true,
            },
            TestCase {
                progress: HoldingSpaceProgress::with_complete(Some(100), Some(100), Some(false)),
                expected_result: false,
            },
        ];
        for test_case in test_cases {
            assert_eq!(test_case.progress.is_complete(), test_case.expected_result);
        }
    }

    // Verifies that `HoldingSpaceProgress::IsIndeterminate()` is WAI.
    #[test]
    fn is_indeterminate() {
        let test_cases = [
            TestCase {
                progress: HoldingSpaceProgress::default(),
                expected_result: false,
            },
            TestCase {
                progress: progress(Some(0), Some(0)),
                expected_result: false,
            },
            TestCase {
                progress: progress(None, None),
                expected_result: true,
            },
            TestCase {
                progress: progress(None, Some(0)),
                expected_result: true,
            },
            TestCase {
                progress: progress(Some(0), None),
                expected_result: true,
            },
            TestCase {
                progress: progress(Some(50), Some(100)),
                expected_result: false,
            },
            TestCase {
                progress: progress(Some(100), Some(100)),
                expected_result: false,
            },
            TestCase {
                progress: HoldingSpaceProgress::with_complete(Some(100), Some(100), Some(true)),
                expected_result: false,
            },
            TestCase {
                progress: HoldingSpaceProgress::with_complete(Some(100), Some(100), Some(false)),
                expected_result: false,
            },
        ];
        for test_case in test_cases {
            assert_eq!(
                test_case.progress.is_indeterminate(),
                test_case.expected_result
            );
        }
    }
}
