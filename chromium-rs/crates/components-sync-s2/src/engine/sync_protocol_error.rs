// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/sync_protocol_error.h` and `.cc`.

use components_sync_base_2::DataTypeSet;

/// `SyncProtocolErrorType`: the error that the server reports in a response.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SyncProtocolErrorType {
    /// Success case.
    SyncSuccess,
    /// Birthday does not match that of the server.
    NotMyBirthday,
    /// Server is busy. Try later.
    Throttled,
    /// Server cannot service the request now.
    TransientError,
    /// The datatypes have been migrated and the client should resync them to
    /// get the latest progress markers.
    MigrationDone,
    /// An administrator disabled sync for this domain.
    DisabledByAdmin,
    /// Some of the servers are busy. Try later with the busy servers.
    PartialFailure,
    /// The server detects that this client's data is obsolete. The client
    /// should reset local data and restart syncing.
    ClientDataObsolete,
    /// The server detects that the encryption state (Nigori, keystore keys) has
    /// been reset or overridden, so the local Nigori state is obsolete.
    EncryptionObsolete,
    /// The default value.
    UnknownError,
    /// Commit specific values, which correspond to `CommitResponse::ResponseType`.
    /// At least one of the entities had a conflict.
    Conflict,
    /// The server reports that the request was malformed.
    InvalidMessage,
}

/// `ClientAction`: what the client should do after a protocol error.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ClientAction {
    /// Upgrade the client to the latest version.
    UpgradeClient,
    /// Wipe this client of any sync data.
    DisableSyncOnClient,
    /// The account is disabled by an admin. Stop sync, clear prefs and show a
    /// message on the settings page.
    StopSyncForDisabledAccount,
    /// Generated in response to a `ClientDataObsolete` error. The engine stops,
    /// deletes the data and restarts.
    ResetLocalSyncData,
    /// The default. No action.
    UnknownAction,
}

/// `SyncProtocolError`.
#[derive(Clone, Debug, PartialEq)]
pub struct SyncProtocolError {
    pub error_type: SyncProtocolErrorType,
    pub error_description: String,
    pub action: ClientAction,
    pub error_data_types: DataTypeSet,
}

impl Default for SyncProtocolError {
    fn default() -> Self {
        Self {
            error_type: SyncProtocolErrorType::UnknownError,
            error_description: String::new(),
            action: ClientAction::UnknownAction,
            error_data_types: DataTypeSet::default(),
        }
    }
}

/// `GetSyncErrorTypeString`: the name of the enum value, as the C++ spells it.
pub fn get_sync_error_type_string(error_type: SyncProtocolErrorType) -> &'static str {
    match error_type {
        SyncProtocolErrorType::SyncSuccess => "SYNC_SUCCESS",
        SyncProtocolErrorType::NotMyBirthday => "NOT_MY_BIRTHDAY",
        SyncProtocolErrorType::Throttled => "THROTTLED",
        SyncProtocolErrorType::TransientError => "TRANSIENT_ERROR",
        SyncProtocolErrorType::MigrationDone => "MIGRATION_DONE",
        SyncProtocolErrorType::DisabledByAdmin => "DISABLED_BY_ADMIN",
        SyncProtocolErrorType::PartialFailure => "PARTIAL_FAILURE",
        SyncProtocolErrorType::ClientDataObsolete => "CLIENT_DATA_OBSOLETE",
        SyncProtocolErrorType::EncryptionObsolete => "ENCRYPTION_OBSOLETE",
        SyncProtocolErrorType::UnknownError => "UNKNOWN_ERROR",
        SyncProtocolErrorType::Conflict => "CONFLICT",
        SyncProtocolErrorType::InvalidMessage => "INVALID_MESSAGE",
    }
}

/// `GetClientActionString`: the name of the enum value, as the C++ spells it.
pub fn get_client_action_string(action: ClientAction) -> &'static str {
    match action {
        ClientAction::UpgradeClient => "UPGRADE_CLIENT",
        ClientAction::DisableSyncOnClient => "DISABLE_SYNC_ON_CLIENT",
        ClientAction::StopSyncForDisabledAccount => "STOP_SYNC_FOR_DISABLED_ACCOUNT",
        ClientAction::ResetLocalSyncData => "RESET_LOCAL_SYNC_DATA",
        ClientAction::UnknownAction => "UNKNOWN_ACTION",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_type_names() {
        assert_eq!(
            get_sync_error_type_string(SyncProtocolErrorType::SyncSuccess),
            "SYNC_SUCCESS"
        );
        assert_eq!(
            get_sync_error_type_string(SyncProtocolErrorType::InvalidMessage),
            "INVALID_MESSAGE"
        );
    }

    #[test]
    fn client_action_names() {
        assert_eq!(
            get_client_action_string(ClientAction::ResetLocalSyncData),
            "RESET_LOCAL_SYNC_DATA"
        );
        assert_eq!(
            get_client_action_string(ClientAction::UnknownAction),
            "UNKNOWN_ACTION"
        );
    }

    #[test]
    fn default_error_is_unknown() {
        let error = SyncProtocolError::default();
        assert_eq!(error.error_type, SyncProtocolErrorType::UnknownError);
        assert_eq!(error.action, ClientAction::UnknownAction);
        assert!(error.error_description.is_empty());
    }
}
