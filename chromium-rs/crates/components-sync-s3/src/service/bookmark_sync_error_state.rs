// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/service/bookmark_sync_error_state.h` and `.cc`.

use components_sync_s2::model::model_error::ModelErrorType;

use super::sync_error::{ErrorType, SyncError};

/// `IsBookmarksLimitExceededError`: whether `error` is a bookmark count limit
/// error.
pub fn is_bookmarks_limit_exceeded_error(error: &SyncError) -> bool {
    if error.error_type() != ErrorType::ModelError {
        return false;
    }
    let Some(model_error_type) = error.model_error_type() else {
        return false;
    };
    matches!(
        model_error_type,
        ModelErrorType::BookmarksRemoteCountExceededLimitInitialMerge
            | ModelErrorType::BookmarksRemoteCountExceededLimitLastInitialMerge
            | ModelErrorType::BookmarksLocalCountExceededLimitOnSyncStart
            | ModelErrorType::BookmarksLocalCountExceededLimitOnUpdateReceived
            | ModelErrorType::BookmarksLocalCountExceededLimitNudgeForCommit
            | ModelErrorType::BookmarksLocalCountExceededLimitAfterInitialMerge
    )
}

/// `BookmarkSyncErrorState`: whether the user has acknowledged the bookmark
/// limit error.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BookmarkSyncErrorState {
    error_acknowledged: bool,
}

impl BookmarkSyncErrorState {
    /// `IsActionableError`: a bookmark limit error that is not acknowledged yet.
    pub fn is_actionable_error(&self, error: &SyncError) -> bool {
        is_bookmarks_limit_exceeded_error(error) && !self.error_acknowledged
    }

    /// `AcknowledgeError`: the error is not actionable again until the next
    /// browser restart.
    pub fn acknowledge_error(&mut self) {
        self.error_acknowledged = true;
    }
}
