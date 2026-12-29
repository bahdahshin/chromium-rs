// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/capture_version.h` and `capture_version.cc`.

use std::fmt;

/// `media::CaptureVersion`: the version of a capture. The order is by
/// `source`, then by `sub_capture`, as the C++ defaulted `<=>` compares them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CaptureVersion {
    pub source: u32,
    pub sub_capture: u32,
}

impl CaptureVersion {
    /// `CaptureVersion(uint32_t source, uint32_t sub_capture)`.
    pub fn new(source: u32, sub_capture: u32) -> Self {
        Self {
            source,
            sub_capture,
        }
    }
}

/// `CaptureVersion::ToString`: `{.source = S, .sub_capture = C}`.
impl fmt::Display for CaptureVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{{.source = {}, .sub_capture = {}}}",
            self.source, self.sub_capture
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_string() {
        assert_eq!(
            CaptureVersion::default().to_string(),
            "{.source = 0, .sub_capture = 0}"
        );
        assert_eq!(
            CaptureVersion::new(11, 22).to_string(),
            "{.source = 11, .sub_capture = 22}"
        );
    }

    #[test]
    fn source_lesser_sub_capture_lesser() {
        let (lhs, rhs) = (CaptureVersion::new(1, 1), CaptureVersion::new(2, 2));
        assert!(lhs != rhs);
        assert!(lhs <= rhs);
        assert!(lhs < rhs);
        assert!(!(lhs == rhs));
        assert!(!(lhs >= rhs));
        assert!(!(lhs > rhs));
    }

    #[test]
    fn source_lesser_sub_capture_equal() {
        let (lhs, rhs) = (CaptureVersion::new(1, 2), CaptureVersion::new(2, 2));
        assert!(lhs != rhs);
        assert!(lhs <= rhs);
        assert!(lhs < rhs);
        assert!(!(lhs == rhs));
        assert!(!(lhs >= rhs));
        assert!(!(lhs > rhs));
    }

    #[test]
    fn source_lesser_sub_capture_greater() {
        let (lhs, rhs) = (CaptureVersion::new(1, 3), CaptureVersion::new(2, 2));
        assert!(lhs != rhs);
        assert!(lhs <= rhs);
        assert!(lhs < rhs);
        assert!(!(lhs == rhs));
        assert!(!(lhs >= rhs));
        assert!(!(lhs > rhs));
    }

    #[test]
    fn source_equal_sub_capture_lesser() {
        let (lhs, rhs) = (CaptureVersion::new(2, 1), CaptureVersion::new(2, 2));
        assert!(lhs != rhs);
        assert!(lhs <= rhs);
        assert!(lhs < rhs);
        assert!(!(lhs == rhs));
        assert!(!(lhs >= rhs));
        assert!(!(lhs > rhs));
    }

    #[test]
    fn source_equal_sub_capture_equal() {
        let (lhs, rhs) = (CaptureVersion::new(2, 2), CaptureVersion::new(2, 2));
        assert!(lhs == rhs);
        assert!(lhs <= rhs);
        assert!(lhs >= rhs);
        assert!(!(lhs != rhs));
        assert!(!(lhs < rhs));
        assert!(!(lhs > rhs));
    }

    #[test]
    fn source_equal_sub_capture_greater() {
        let (lhs, rhs) = (CaptureVersion::new(2, 3), CaptureVersion::new(2, 2));
        assert!(lhs != rhs);
        assert!(lhs >= rhs);
        assert!(lhs > rhs);
        assert!(!(lhs == rhs));
        assert!(!(lhs <= rhs));
        assert!(!(lhs < rhs));
    }

    #[test]
    fn source_greater_sub_capture_lesser() {
        let (lhs, rhs) = (CaptureVersion::new(3, 1), CaptureVersion::new(2, 2));
        assert!(lhs != rhs);
        assert!(lhs >= rhs);
        assert!(lhs > rhs);
        assert!(!(lhs == rhs));
        assert!(!(lhs <= rhs));
        assert!(!(lhs < rhs));
    }

    #[test]
    fn source_greater_sub_capture_equal() {
        let (lhs, rhs) = (CaptureVersion::new(3, 2), CaptureVersion::new(2, 2));
        assert!(lhs != rhs);
        assert!(lhs >= rhs);
        assert!(lhs > rhs);
        assert!(!(lhs == rhs));
        assert!(!(lhs <= rhs));
        assert!(!(lhs < rhs));
    }

    #[test]
    fn source_greater_sub_capture_greater() {
        let (lhs, rhs) = (CaptureVersion::new(3, 3), CaptureVersion::new(2, 2));
        assert!(lhs != rhs);
        assert!(lhs >= rhs);
        assert!(lhs > rhs);
        assert!(!(lhs == rhs));
        assert!(!(lhs <= rhs));
        assert!(!(lhs < rhs));
    }
}
