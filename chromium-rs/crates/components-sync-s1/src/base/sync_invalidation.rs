// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/base/sync_invalidation.h` and `.cc`.

/// An invalidation for one data type. The interface is supplied by the
/// implementation; `Acknowledge` and `Drop` are the C++ calls of the same
/// names, and `drop` is `drop_invalidation` here.
pub trait SyncInvalidation {
    /// True for an "unknown version" invalidation. It has no valid payload or
    /// version number.
    fn is_unknown_version(&self) -> bool;

    /// The payload of this item. It may hold any bytes.
    fn payload(&self) -> &[u8];

    /// The version of this item. It is only valid when
    /// [`Self::is_unknown_version`] is false. Prefer [`less_than_by_version`],
    /// which handles unknown versions.
    fn version(&self) -> i64;

    /// Called when the invalidation has been handled successfully.
    fn acknowledge(&mut self);

    /// Called when a lack of buffer space made us drop this invalidation. The
    /// receiver of this invalidation acknowledges the most recently dropped one
    /// to show the recovery from the drop.
    fn drop_invalidation(&mut self);
}

/// `SyncInvalidation::LessThanByVersion`. Unknown versions sort first. Two
/// unknown versions are equal.
pub fn less_than_by_version(a: &dyn SyncInvalidation, b: &dyn SyncInvalidation) -> bool {
    match (a.is_unknown_version(), b.is_unknown_version()) {
        (true, false) => true,
        (false, true) => false,
        (true, true) => false,
        (false, false) => a.version() < b.version(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake {
        unknown: bool,
        version: i64,
    }

    impl SyncInvalidation for Fake {
        fn is_unknown_version(&self) -> bool {
            self.unknown
        }
        fn payload(&self) -> &[u8] {
            b""
        }
        fn version(&self) -> i64 {
            self.version
        }
        fn acknowledge(&mut self) {}
        fn drop_invalidation(&mut self) {}
    }

    #[test]
    fn unknown_versions_sort_first() {
        let unknown = Fake {
            unknown: true,
            version: 0,
        };
        let known = Fake {
            unknown: false,
            version: 5,
        };
        assert!(less_than_by_version(&unknown, &known));
        assert!(!less_than_by_version(&known, &unknown));
        assert!(!less_than_by_version(
            &unknown,
            &Fake {
                unknown: true,
                version: 0
            }
        ));
    }

    #[test]
    fn known_versions_compare_by_number() {
        let three = Fake {
            unknown: false,
            version: 3,
        };
        let four = Fake {
            unknown: false,
            version: 4,
        };
        assert!(less_than_by_version(&three, &four));
        assert!(!less_than_by_version(&four, &three));
    }
}
