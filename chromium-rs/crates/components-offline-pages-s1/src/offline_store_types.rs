// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/offline_pages/core/offline_store_types.h`.

use crate::offline_page_item::OfflinePageItem;

/// `StoreState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreState {
    /// Store is not loaded yet.
    NotLoaded,
    /// Store is properly loaded and operational.
    Loaded,
    /// Store initialization failed.
    FailedLoading,
    /// Resetting the store failed.
    FailedReset,
    /// Store is in the process of initializing.
    Initializing,
}

/// `ItemActionStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemActionStatus {
    Success,
    AlreadyExists,
    NotFound,
    StoreError,
}

/// `SyncOperationResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncOperationResult {
    /// Successful operation.
    Success,
    /// Invalid database connection.
    InvalidDbConnection,
    /// Failed when start a DB transaction.
    TransactionBeginError,
    /// Failed when commiting a DB transaction.
    TransactionCommitError,
    /// Failed when executing a DB statement.
    DbOperationError,
    /// Failed while doing file operations.
    FileOperationError,
}

impl SyncOperationResult {
    /// `SyncOperationResult::kMaxValue`.
    pub const MAX_VALUE: SyncOperationResult = SyncOperationResult::FileOperationError;
}

/// `MultipleItemStatuses`: the offline id and the status of each item.
pub type MultipleItemStatuses = Vec<(i64, ItemActionStatus)>;

/// `StoreUpdateResult<T>`. It is not copied, as in C++.
#[derive(Debug)]
pub struct StoreUpdateResult<T> {
    /// List of Offline ID to item action status mappings. It is meant to be
    /// consumed by the original caller of the operation.
    pub item_statuses: MultipleItemStatuses,
    /// List of successfully updated items as seen after the operation
    /// concludes. It is meant to be used when passing to the observers.
    pub updated_items: Vec<T>,
    /// State of the store after the operation is done.
    pub store_state: StoreState,
}

impl<T> StoreUpdateResult<T> {
    /// `StoreUpdateResult(state)`.
    pub fn new(state: StoreState) -> Self {
        Self {
            item_statuses: Vec::new(),
            updated_items: Vec::new(),
            store_state: state,
        }
    }
}

/// `OfflinePagesStoreEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OfflinePagesStoreEvent {
    OpenedFirstTime = 0,
    Reopened = 1,
    Closed = 2,
    CloseSkipped = 3,
}

impl OfflinePagesStoreEvent {
    /// `OfflinePagesStoreEvent::kMaxValue`.
    pub const MAX_VALUE: OfflinePagesStoreEvent = OfflinePagesStoreEvent::CloseSkipped;
}

/// The item type of a store update, to keep the type in one place.
pub type StoreUpdateItems = StoreUpdateResult<OfflinePageItem>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_update_result_is_empty() {
        let result = StoreUpdateItems::new(StoreState::Loaded);
        assert!(result.item_statuses.is_empty());
        assert!(result.updated_items.is_empty());
        assert_eq!(result.store_state, StoreState::Loaded);
    }
}
