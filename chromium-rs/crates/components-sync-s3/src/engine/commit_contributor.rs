// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/commit_contributor.h`.

/// `CommitContributor`: something that adds items to a commit message.
pub trait CommitContributor {
    /// `CommitContribution`: the items that one call gathers. The class is not
    /// in any crate yet, so the caller names it.
    type CommitContribution;

    /// `GetContribution`. Gathers up to `max_entries` unsynced items, stopping
    /// once the accumulated `EntitySpecifics` byte size reaches or exceeds
    /// `max_target_specifics_bytes`. Returns `None` when there is nothing to
    /// contribute.
    fn get_contribution(
        &mut self,
        max_entries: usize,
        max_target_specifics_bytes: usize,
    ) -> Option<Box<Self::CommitContribution>>;
}
