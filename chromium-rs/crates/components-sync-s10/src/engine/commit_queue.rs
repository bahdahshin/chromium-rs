// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/commit_queue.h`.

/// `CommitQueue`: the interface that tells the sync engine that a data type has
/// local changes to commit.
pub trait CommitQueue {
    /// `NudgeForCommit`: nudges the sync engine to indicate the data type has
    /// local changes to commit.
    fn nudge_for_commit(&mut self);
}
