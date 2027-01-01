// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/collaboration/public/service_status.h` and `.cc`.

/// Whether the user is signed in. `collaboration::SigninStatus` in C++.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SigninStatus {
    /// `kNotSignedIn`.
    #[default]
    NotSignedIn = 0,
    /// `kSigninDisabled`.
    SigninDisabled = 1,
    /// `kSignedInPaused`.
    SignedInPaused = 2,
    /// `kSignedIn`.
    SignedIn = 3,
}

/// The state of sync. `collaboration::SyncStatus` in C++.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SyncStatus {
    /// `kNotSyncing`.
    #[default]
    NotSyncing = 0,
    /// `kSyncWithoutTabGroup`.
    SyncWithoutTabGroup = 1,
    /// `kSyncEnabled`.
    SyncEnabled = 2,
    /// `kSyncDisabledByEnterprise`.
    SyncDisabledByEnterprise = 3,
}

/// Whether collaboration is allowed. `collaboration::CollaborationStatus` in C++.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CollaborationStatus {
    /// `kDisabled`.
    #[default]
    Disabled = 0,
    /// `kDisabledPending`.
    DisabledPending = 1,
    /// `kDisabledForPolicy`.
    DisabledForPolicy = 2,
    /// `kAllowedToJoin`.
    AllowedToJoin = 3,
    /// `kEnabledJoinOnly`.
    EnabledJoinOnly = 4,
    /// `kEnabledCreateAndJoin`.
    EnabledCreateAndJoin = 5,
    /// `kVersionOutOfDate`.
    VersionOutOfDate = 6,
    /// `kVersionOutOfDateShowUpdateChromeUi`.
    VersionOutOfDateShowUpdateChromeUi = 7,
}

/// The status of the collaboration service. `collaboration::ServiceStatus` in C++.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ServiceStatus {
    /// The sign-in state.
    pub signin_status: SigninStatus,
    /// The sync state.
    pub sync_status: SyncStatus,
    /// The collaboration state.
    pub collaboration_status: CollaborationStatus,
}

impl ServiceStatus {
    /// Returns true if the user may join a shared group.
    pub fn is_allowed_to_join(&self) -> bool {
        match self.collaboration_status {
            CollaborationStatus::Disabled
            | CollaborationStatus::DisabledPending
            | CollaborationStatus::DisabledForPolicy => false,
            CollaborationStatus::AllowedToJoin
            | CollaborationStatus::EnabledJoinOnly
            | CollaborationStatus::EnabledCreateAndJoin
            | CollaborationStatus::VersionOutOfDate
            | CollaborationStatus::VersionOutOfDateShowUpdateChromeUi => true,
        }
    }

    /// Returns true if the user may create a shared group.
    pub fn is_allowed_to_create(&self) -> bool {
        if self.signin_status == SigninStatus::SigninDisabled {
            return false;
        }
        match self.collaboration_status {
            CollaborationStatus::Disabled
            | CollaborationStatus::DisabledPending
            | CollaborationStatus::DisabledForPolicy
            | CollaborationStatus::AllowedToJoin
            | CollaborationStatus::EnabledJoinOnly
            | CollaborationStatus::VersionOutOfDate => false,
            CollaborationStatus::EnabledCreateAndJoin
            | CollaborationStatus::VersionOutOfDateShowUpdateChromeUi => true,
        }
    }

    /// Returns true if the user is signed in and sync is enabled.
    pub fn is_authentication_valid(&self) -> bool {
        self.signin_status == SigninStatus::SignedIn && self.sync_status == SyncStatus::SyncEnabled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowed_to_join_per_collaboration_status() {
        let status = |collaboration_status| ServiceStatus {
            collaboration_status,
            ..ServiceStatus::default()
        };
        assert!(!status(CollaborationStatus::Disabled).is_allowed_to_join());
        assert!(!status(CollaborationStatus::DisabledPending).is_allowed_to_join());
        assert!(!status(CollaborationStatus::DisabledForPolicy).is_allowed_to_join());
        assert!(status(CollaborationStatus::AllowedToJoin).is_allowed_to_join());
        assert!(status(CollaborationStatus::EnabledJoinOnly).is_allowed_to_join());
        assert!(status(CollaborationStatus::EnabledCreateAndJoin).is_allowed_to_join());
        assert!(status(CollaborationStatus::VersionOutOfDate).is_allowed_to_join());
        assert!(
            status(CollaborationStatus::VersionOutOfDateShowUpdateChromeUi).is_allowed_to_join()
        );
    }

    #[test]
    fn allowed_to_create_needs_signin_and_the_right_status() {
        let status = |signin_status, collaboration_status| ServiceStatus {
            signin_status,
            collaboration_status,
            ..ServiceStatus::default()
        };
        assert!(!status(
            SigninStatus::SigninDisabled,
            CollaborationStatus::EnabledCreateAndJoin
        )
        .is_allowed_to_create());
        assert!(
            !status(SigninStatus::SignedIn, CollaborationStatus::AllowedToJoin)
                .is_allowed_to_create()
        );
        assert!(!status(
            SigninStatus::SignedIn,
            CollaborationStatus::VersionOutOfDate
        )
        .is_allowed_to_create());
        assert!(status(
            SigninStatus::SignedIn,
            CollaborationStatus::EnabledCreateAndJoin
        )
        .is_allowed_to_create());
        assert!(status(
            SigninStatus::SignedInPaused,
            CollaborationStatus::VersionOutOfDateShowUpdateChromeUi
        )
        .is_allowed_to_create());
    }

    #[test]
    fn authentication_needs_signed_in_and_sync_enabled() {
        let valid = ServiceStatus {
            signin_status: SigninStatus::SignedIn,
            sync_status: SyncStatus::SyncEnabled,
            collaboration_status: CollaborationStatus::Disabled,
        };
        assert!(valid.is_authentication_valid());
        let paused = ServiceStatus {
            signin_status: SigninStatus::SignedInPaused,
            ..valid
        };
        assert!(!paused.is_authentication_valid());
        let no_sync = ServiceStatus {
            sync_status: SyncStatus::SyncWithoutTabGroup,
            ..valid
        };
        assert!(!no_sync.is_authentication_valid());
    }
}
