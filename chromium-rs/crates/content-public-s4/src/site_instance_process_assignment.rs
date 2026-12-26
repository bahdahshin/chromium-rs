// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/site_instance_process_assignment.h`.

/// `content::SiteInstanceProcessAssignment`: how a renderer process is
/// assigned to a SiteInstance. These values are persisted to logs: they are
/// not to be renumbered, and numeric values are not to be reused.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SiteInstanceProcessAssignment {
    /// No renderer process has been assigned to the SiteInstance yet.
    Unknown = 0,
    /// Reused some pre-existing process.
    ReusedExistingProcess = 1,
    /// Used an existing spare process.
    UsedSpareProcess = 2,
    /// No renderer could be reused, so a new one was created.
    CreatedNewProcess = 3,
}

impl SiteInstanceProcessAssignment {
    /// `SiteInstanceProcessAssignment::kMaxValue`.
    pub const MAX_VALUE: SiteInstanceProcessAssignment =
        SiteInstanceProcessAssignment::CreatedNewProcess;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_stable_and_max_is_last() {
        assert_eq!(0, SiteInstanceProcessAssignment::Unknown as i32);
        assert_eq!(
            1,
            SiteInstanceProcessAssignment::ReusedExistingProcess as i32
        );
        assert_eq!(2, SiteInstanceProcessAssignment::UsedSpareProcess as i32);
        assert_eq!(3, SiteInstanceProcessAssignment::CreatedNewProcess as i32);
        assert_eq!(
            SiteInstanceProcessAssignment::CreatedNewProcess,
            SiteInstanceProcessAssignment::MAX_VALUE
        );
    }
}
