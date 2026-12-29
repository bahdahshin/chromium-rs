// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/protocol/data_type_state_helper.h` and `.cc`.

use chromium_proto::components::sync::protocol::data_type_state::DataTypeState_InitialSyncState;

/// `IsInitialSyncDone`: whether the initial sync of a type is done. The
/// `UNSPECIFIED` and `PARTIALLY_DONE` states are not done. `DONE` and
/// `UNNECESSARY` are.
///
/// The C++ switch has no return for other values, which is undefined. Here such
/// a value gives `false`.
pub fn is_initial_sync_done(state: DataTypeState_InitialSyncState) -> bool {
    if state == DataTypeState_InitialSyncState::INITIAL_SYNC_DONE
        || state == DataTypeState_InitialSyncState::INITIAL_SYNC_UNNECESSARY
    {
        return true;
    }
    false
}

/// `IsInitialSyncAtLeastPartiallyDone`: whether the initial sync of a type is at
/// least partly done. Only `UNSPECIFIED` is not.
///
/// The C++ switch has no return for other values, which is undefined. Here such
/// a value gives `false`.
pub fn is_initial_sync_at_least_partially_done(state: DataTypeState_InitialSyncState) -> bool {
    if state == DataTypeState_InitialSyncState::INITIAL_SYNC_PARTIALLY_DONE
        || state == DataTypeState_InitialSyncState::INITIAL_SYNC_DONE
        || state == DataTypeState_InitialSyncState::INITIAL_SYNC_UNNECESSARY
    {
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn done_states() {
        assert!(!is_initial_sync_done(
            DataTypeState_InitialSyncState::INITIAL_SYNC_STATE_UNSPECIFIED
        ));
        assert!(!is_initial_sync_done(
            DataTypeState_InitialSyncState::INITIAL_SYNC_PARTIALLY_DONE
        ));
        assert!(is_initial_sync_done(
            DataTypeState_InitialSyncState::INITIAL_SYNC_DONE
        ));
        assert!(is_initial_sync_done(
            DataTypeState_InitialSyncState::INITIAL_SYNC_UNNECESSARY
        ));
    }

    #[test]
    fn at_least_partially_done_states() {
        assert!(!is_initial_sync_at_least_partially_done(
            DataTypeState_InitialSyncState::INITIAL_SYNC_STATE_UNSPECIFIED
        ));
        assert!(is_initial_sync_at_least_partially_done(
            DataTypeState_InitialSyncState::INITIAL_SYNC_PARTIALLY_DONE
        ));
        assert!(is_initial_sync_at_least_partially_done(
            DataTypeState_InitialSyncState::INITIAL_SYNC_DONE
        ));
        assert!(is_initial_sync_at_least_partially_done(
            DataTypeState_InitialSyncState::INITIAL_SYNC_UNNECESSARY
        ));
    }
}
