// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/sync_file_system/sync_operation_type.{h,cc}`.

/// `sync_file_system::SyncOperationType`, with the values of the C++ enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum SyncOperationType {
    AddFile = 0,
    AddDirectory = 1,
    UpdateFile = 2,
    Delete = 3,
    None = 4,
    Conflict = 5,
    ResolveToLocal = 6,
    ResolveToRemote = 7,
    DeleteMetadata = 8,
    Fail = 9,
}

/// `SyncOperationTypeToString()`.
pub fn sync_operation_type_to_string(operation_type: SyncOperationType) -> &'static str {
    match operation_type {
        SyncOperationType::AddFile => "ADD_FILE",
        SyncOperationType::AddDirectory => "ADD_DIRECTORY",
        SyncOperationType::UpdateFile => "UPDATE_FILE",
        SyncOperationType::Delete => "DELETE",
        SyncOperationType::None => "NONE",
        SyncOperationType::Conflict => "CONFLICT",
        SyncOperationType::ResolveToLocal => "RESOLVE_TO_LOCAL",
        SyncOperationType::ResolveToRemote => "RESOLVE_TO_REMOTE",
        SyncOperationType::DeleteMetadata => "DELETE_METADATA",
        SyncOperationType::Fail => "FAIL",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_all_operations() {
        let cases = [
            (SyncOperationType::AddFile, "ADD_FILE"),
            (SyncOperationType::AddDirectory, "ADD_DIRECTORY"),
            (SyncOperationType::UpdateFile, "UPDATE_FILE"),
            (SyncOperationType::Delete, "DELETE"),
            (SyncOperationType::None, "NONE"),
            (SyncOperationType::Conflict, "CONFLICT"),
            (SyncOperationType::ResolveToLocal, "RESOLVE_TO_LOCAL"),
            (SyncOperationType::ResolveToRemote, "RESOLVE_TO_REMOTE"),
            (SyncOperationType::DeleteMetadata, "DELETE_METADATA"),
            (SyncOperationType::Fail, "FAIL"),
        ];
        for (operation_type, name) in cases {
            assert_eq!(sync_operation_type_to_string(operation_type), name);
        }
    }

    #[test]
    fn values_follow_the_c_enum() {
        assert_eq!(SyncOperationType::AddFile as i32, 0);
        assert_eq!(SyncOperationType::Fail as i32, 9);
    }
}
