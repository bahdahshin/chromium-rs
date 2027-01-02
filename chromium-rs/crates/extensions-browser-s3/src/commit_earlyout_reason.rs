// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `cc/scheduler/commit_earlyout_reason.h`.

/// Why a commit ended early. The values are reported in metrics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommitEarlyOutReason {
    AbortedNotVisible,
    AbortedDeferredMainFrameUpdate,
    AbortedDeferredCommit,
    FinishedNoUpdates,
    /// Not an early out case, this is only for metrics.
    NoEarlyOut,
}

impl CommitEarlyOutReason {
    /// `CommitEarlyOutReasonToString`: the name of the enum value, with its
    /// C++ prefix.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AbortedNotVisible => "CommitEarlyOutReason::kAbortedNotVisible",
            Self::AbortedDeferredMainFrameUpdate => {
                "CommitEarlyOutReason::kAbortedDeferredMainFrameUpdate"
            }
            Self::AbortedDeferredCommit => "CommitEarlyOutReason::kAbortedDeferredCommit",
            Self::FinishedNoUpdates => "CommitEarlyOutReason::kFinishedNoUpdates",
            Self::NoEarlyOut => "CommitEarlyOutReason::kNoEarlyOut",
        }
    }
}

/// `MainFrameAppliedDeltas`: true only when the main frame finished with no
/// updates.
pub fn main_frame_applied_deltas(reason: CommitEarlyOutReason) -> bool {
    reason == CommitEarlyOutReason::FinishedNoUpdates
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_have_the_cpp_prefix() {
        assert_eq!(
            "CommitEarlyOutReason::kAbortedNotVisible",
            CommitEarlyOutReason::AbortedNotVisible.as_str()
        );
        assert_eq!(
            "CommitEarlyOutReason::kNoEarlyOut",
            CommitEarlyOutReason::NoEarlyOut.as_str()
        );
    }

    #[test]
    fn only_finished_no_updates_applied_deltas() {
        assert!(main_frame_applied_deltas(
            CommitEarlyOutReason::FinishedNoUpdates
        ));
        assert!(!main_frame_applied_deltas(
            CommitEarlyOutReason::AbortedDeferredCommit
        ));
        assert!(!main_frame_applied_deltas(CommitEarlyOutReason::NoEarlyOut));
    }
}
