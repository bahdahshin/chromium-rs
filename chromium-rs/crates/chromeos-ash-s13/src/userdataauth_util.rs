// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/cryptohome/userdataauth_util.h` and `.cc`.
//!
//! The C++ takes replies of `user_data_auth` protocol buffers. Those messages
//! are generated from a `.proto` file that is not in this tree, so the reply
//! fields that these functions read are taken as the traits [`UserDataAuthReply`]
//! and [`DiskUsageReply`]. The concrete [`Reply`] type stands in for all the
//! reply messages, and [`RemoveReply`] and [`GetAccountDiskUsageReply`] are
//! aliases of it.
//!
//! `cryptohome::MountError` is declared in a header that is not in this tree.
//! Its values are the ones this file uses, see [`MountError`].
//!
//! C++ `NOTREACHED()` is a panic here, since the C++ does not return after it.

/// `cryptohome::MountError`, the values used by this file. Declared in a header
/// that is not in this tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MountError {
    /// `MOUNT_ERROR_NONE`.
    None,
    /// `MOUNT_ERROR_FATAL`.
    Fatal,
    /// `MOUNT_ERROR_USER_DOES_NOT_EXIST`.
    UserDoesNotExist,
    /// `MOUNT_ERROR_KEY_FAILURE`.
    KeyFailure,
    /// `MOUNT_ERROR_TPM_COMM_ERROR`.
    TpmCommError,
    /// `MOUNT_ERROR_TPM_DEFEND_LOCK`.
    TpmDefendLock,
    /// `MOUNT_ERROR_MOUNT_POINT_BUSY`.
    MountPointBusy,
    /// `MOUNT_ERROR_TPM_NEEDS_REBOOT`.
    TpmNeedsReboot,
    /// `MOUNT_ERROR_OLD_ENCRYPTION`.
    OldEncryption,
    /// `MOUNT_ERROR_PREVIOUS_MIGRATION_INCOMPLETE`.
    PreviousMigrationIncomplete,
    /// `MOUNT_ERROR_REMOVE_FAILED`.
    RemoveFailed,
    /// `MOUNT_ERROR_TPM_UPDATE_REQUIRED`.
    TpmUpdateRequired,
    /// `MOUNT_ERROR_VAULT_UNRECOVERABLE`.
    VaultUnrecoverable,
}

/// `user_data_auth::CryptohomeErrorCode`. Only the values that this file and
/// its tests name are listed. The proto has more values, which the C++ switch
/// reaches through `default`, and those are a panic here.
///
/// The numeric values of the proto enum are not in this tree. [`From`] gives the
/// position in this list, which is not compared with the proto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CryptohomeErrorCode {
    NotSet,
    AccountNotFound,
    NotImplemented,
    MountFatal,
    KeyQuotaExceeded,
    BackingStoreFailure,
    InstallAttributesFinalizeFailed,
    InstallAttributesGetFailed,
    InstallAttributesSetFailed,
    InvalidArgument,
    FingerprintErrorInternal,
    FingerprintRetryRequired,
    FingerprintDenied,
    AuthorizationKeyNotFound,
    KeyNotFound,
    MigrateKeyFailed,
    AuthorizationKeyFailed,
    TpmCommError,
    TpmDefendLock,
    MountMountPointBusy,
    TpmNeedsReboot,
    AuthorizationKeyDenied,
    KeyLabelExists,
    UpdateSignatureInvalid,
    MountOldEncryption,
    MountPreviousMigrationIncomplete,
    RemoveFailed,
    TpmUpdateRequired,
    VaultUnrecoverable,
    LockboxSignatureInvalid,
    LockboxCannotSign,
    BootAttributeNotFound,
    BootAttributesCannotSign,
    TpmEkNotAvailable,
    AttestationNotReady,
    CannotConnectToCa,
    CaRefusedEnrollment,
    CaRefusedCertificate,
    InternalAttestationError,
    FirmwareManagementParametersInvalid,
    FirmwareManagementParametersCannotStore,
    FirmwareManagementParametersCannotRemove,
    UpdateUserActivityTimestampFailed,
    FailedToExtendPcr,
    FailedToReadPcr,
    PcrAlreadyExtended,
}

impl From<CryptohomeErrorCode> for i64 {
    /// The position of the value in the list, see the type documentation.
    fn from(code: CryptohomeErrorCode) -> i64 {
        // The enum has fewer than 2^16 variants, so the position fits in i64.
        code as i64
    }
}

/// `user_data_auth::CryptohomeErrorInfo`, the parts that `ErrorWrapper` uses.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CryptohomeErrorInfo {
    /// `error_id()`.
    pub error_id: String,
    /// `primary_action()`, as the enum value.
    pub primary_action: i64,
    /// `possible_actions()`, as the enum values.
    pub possible_actions: Vec<i64>,
}

/// The stand-in for the reply messages of `user_data_auth`. Only the fields that
/// this file reads.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Reply {
    /// `error()`. Not set means [`CryptohomeErrorCode::NotSet`].
    pub error: Option<CryptohomeErrorCode>,
    /// `error_info()`.
    pub error_info: CryptohomeErrorInfo,
    /// `size()`, for the account disk usage reply.
    pub size: i64,
}

/// `user_data_auth::RemoveReply` and the other reply messages that take the same
/// fields, see [`Reply`].
pub type RemoveReply = Reply;
/// `user_data_auth::GetAccountDiskUsageReply`, see [`Reply`].
pub type GetAccountDiskUsageReply = Reply;

impl Reply {
    /// `reply->error()`. A reply without an error is `NOT_SET`.
    pub fn error(&self) -> CryptohomeErrorCode {
        self.error.unwrap_or(CryptohomeErrorCode::NotSet)
    }
}

/// The reply fields that [`reply_to_mount_error`] and
/// [`reply_to_cryptohome_error`] read.
pub trait UserDataAuthReply {
    /// `reply->error()`.
    fn error(&self) -> CryptohomeErrorCode;
    /// `reply->error_info()`.
    fn error_info(&self) -> CryptohomeErrorInfo;
}

/// The reply fields that [`account_disk_usage_reply_to_usage_size`] reads.
pub trait DiskUsageReply: UserDataAuthReply {
    /// `reply->size()`.
    fn size(&self) -> i64;
}

impl UserDataAuthReply for Reply {
    fn error(&self) -> CryptohomeErrorCode {
        Reply::error(self)
    }

    fn error_info(&self) -> CryptohomeErrorInfo {
        self.error_info.clone()
    }
}

impl DiskUsageReply for Reply {
    fn size(&self) -> i64 {
        self.size
    }
}

/// `cryptohome::ErrorWrapper` over the `user_data_auth` types. Used by
/// [`reply_to_cryptohome_error`].
pub type ErrorWrapper = chromeos_ash_s1::error_types::ErrorWrapper<UserDataAuthErrorTypes>;

/// The types of `user_data_auth` that `ErrorWrapper` uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UserDataAuthErrorTypes;

impl chromeos_ash_s1::error_types::CryptohomeErrorTypes for UserDataAuthErrorTypes {
    type Code = CryptohomeErrorCode;
    type Info = CryptohomeErrorInfo;

    fn error_not_set() -> CryptohomeErrorCode {
        CryptohomeErrorCode::NotSet
    }

    fn info_primary_no_error() -> CryptohomeErrorInfo {
        // The C++ sets PRIMARY_NO_ERROR, whose value is not in this tree.
        CryptohomeErrorInfo::default()
    }

    fn info_error_id(info: &CryptohomeErrorInfo) -> String {
        info.error_id.clone()
    }

    fn info_primary_action(info: &CryptohomeErrorInfo) -> i64 {
        info.primary_action
    }

    fn info_possible_actions(info: &CryptohomeErrorInfo) -> Vec<i64> {
        info.possible_actions.clone()
    }
}

/// `IsEmpty`. True if there is no reply. The C++ logs an error here, which is
/// left out.
fn is_empty<R>(reply: &Option<R>) -> bool {
    reply.is_none()
}

/// `ReplyToMountError`. Returns a [`MountError`] code from `reply`, or
/// `MountError::None` if the reply has no error.
pub fn reply_to_mount_error<R: UserDataAuthReply>(reply: &Option<R>) -> MountError {
    if is_empty(reply) {
        return MountError::Fatal;
    }
    match reply.as_ref() {
        Some(reply) => cryptohome_error_to_mount_error(reply.error()),
        None => MountError::Fatal,
    }
}

/// `ReplyToCryptohomeError`. Returns the error and info from `reply`.
pub fn reply_to_cryptohome_error<R: UserDataAuthReply>(reply: &Option<R>) -> ErrorWrapper {
    match reply.as_ref() {
        None => ErrorWrapper::create_from_error_code_only(CryptohomeErrorCode::MountFatal),
        Some(reply) => ErrorWrapper::create_from(reply.error(), reply.error_info()),
    }
}

/// `AccountDiskUsageReplyToUsageSize`. Returns the disk usage in bytes, or -1 if
/// the reply is missing or has an error.
pub fn account_disk_usage_reply_to_usage_size<R: DiskUsageReply>(reply: &Option<R>) -> i64 {
    if is_empty(reply) {
        return -1;
    }
    match reply.as_ref() {
        None => -1,
        Some(reply) => {
            if reply.error() != CryptohomeErrorCode::NotSet {
                return -1;
            }
            reply.size()
        }
    }
}

/// `CryptohomeErrorToMountError`. Converts a `user_data_auth` error code to a
/// [`MountError`].
///
/// # Panics
///
/// Panics for the codes that the C++ marks `NOTREACHED()`, and for the codes
/// that its `default` case marks `NOTREACHED()`.
pub fn cryptohome_error_to_mount_error(code: CryptohomeErrorCode) -> MountError {
    use CryptohomeErrorCode as C;
    match code {
        C::NotSet => MountError::None,
        C::AccountNotFound => MountError::UserDoesNotExist,
        C::NotImplemented
        | C::MountFatal
        | C::KeyQuotaExceeded
        | C::BackingStoreFailure
        | C::InstallAttributesFinalizeFailed
        | C::InstallAttributesGetFailed
        | C::InstallAttributesSetFailed
        | C::InvalidArgument
        | C::FingerprintErrorInternal
        | C::FingerprintRetryRequired
        | C::FingerprintDenied => MountError::Fatal,
        C::AuthorizationKeyNotFound
        | C::KeyNotFound
        | C::MigrateKeyFailed
        | C::AuthorizationKeyFailed => MountError::KeyFailure,
        C::TpmCommError => MountError::TpmCommError,
        C::TpmDefendLock => MountError::TpmDefendLock,
        C::MountMountPointBusy => MountError::MountPointBusy,
        C::TpmNeedsReboot => MountError::TpmNeedsReboot,
        C::AuthorizationKeyDenied | C::KeyLabelExists | C::UpdateSignatureInvalid => {
            MountError::KeyFailure
        }
        C::MountOldEncryption => MountError::OldEncryption,
        C::MountPreviousMigrationIncomplete => MountError::PreviousMigrationIncomplete,
        C::RemoveFailed => MountError::RemoveFailed,
        C::TpmUpdateRequired => MountError::TpmUpdateRequired,
        C::VaultUnrecoverable => MountError::VaultUnrecoverable,
        // The C++ refers to crbug.com/797563 here and marks these NOTREACHED.
        C::LockboxSignatureInvalid
        | C::LockboxCannotSign
        | C::BootAttributeNotFound
        | C::BootAttributesCannotSign
        | C::TpmEkNotAvailable
        | C::AttestationNotReady
        | C::CannotConnectToCa
        | C::CaRefusedEnrollment
        | C::CaRefusedCertificate
        | C::InternalAttestationError
        | C::FirmwareManagementParametersInvalid
        | C::FirmwareManagementParametersCannotStore
        | C::FirmwareManagementParametersCannotRemove
        | C::UpdateUserActivityTimestampFailed
        | C::FailedToExtendPcr
        | C::FailedToReadPcr
        | C::PcrAlreadyExtended => {
            panic!("NOTREACHED: CryptohomeErrorToMountError({code:?})")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply_with_error(error: CryptohomeErrorCode) -> Option<RemoveReply> {
        Some(Reply {
            error: Some(error),
            ..Reply::default()
        })
    }

    #[test]
    fn reply_to_mount_error_null_optional() {
        let reply: Option<RemoveReply> = None;
        assert_eq!(reply_to_mount_error(&reply), MountError::Fatal);
    }

    #[test]
    fn reply_to_mount_error_no_error() {
        let reply = reply_with_error(CryptohomeErrorCode::NotSet);
        assert_eq!(reply_to_mount_error(&reply), MountError::None);
    }

    #[test]
    fn base_reply_to_mount_error_auth_failure() {
        let reply = reply_with_error(CryptohomeErrorCode::AuthorizationKeyNotFound);
        assert_eq!(reply_to_mount_error(&reply), MountError::KeyFailure);
    }

    #[test]
    fn cryptohome_error_to_mount_error_common_pairs() {
        assert_eq!(
            cryptohome_error_to_mount_error(CryptohomeErrorCode::NotSet),
            MountError::None
        );
        assert_eq!(
            cryptohome_error_to_mount_error(CryptohomeErrorCode::MountFatal),
            MountError::Fatal
        );
        assert_eq!(
            cryptohome_error_to_mount_error(CryptohomeErrorCode::TpmDefendLock),
            MountError::TpmDefendLock
        );
        assert_eq!(
            cryptohome_error_to_mount_error(CryptohomeErrorCode::TpmNeedsReboot),
            MountError::TpmNeedsReboot
        );
    }

    #[test]
    fn reply_to_cryptohome_error_without_reply_is_fatal() {
        let reply: Option<RemoveReply> = None;
        let error = reply_to_cryptohome_error(&reply);
        assert_eq!(error.code(), CryptohomeErrorCode::MountFatal);
        assert!(error.info().is_none());
    }

    #[test]
    fn reply_to_cryptohome_error_with_reply_keeps_info() {
        let info = CryptohomeErrorInfo {
            error_id: "id".to_string(),
            primary_action: 3,
            possible_actions: vec![1, 2],
        };
        let reply = Some(Reply {
            error: Some(CryptohomeErrorCode::KeyNotFound),
            error_info: info.clone(),
            size: 0,
        });
        let error = reply_to_cryptohome_error(&reply);
        assert_eq!(error.code(), CryptohomeErrorCode::KeyNotFound);
        assert_eq!(error.info(), Some(info));
    }

    #[test]
    fn account_disk_usage_null_optional() {
        let reply: Option<GetAccountDiskUsageReply> = None;
        assert_eq!(account_disk_usage_reply_to_usage_size(&reply), -1);
    }

    #[test]
    fn account_disk_usage_error_in_reply() {
        let reply = Some(Reply {
            error: Some(CryptohomeErrorCode::NotImplemented),
            ..Reply::default()
        });
        assert_eq!(account_disk_usage_reply_to_usage_size(&reply), -1);
    }

    #[test]
    fn account_disk_usage_validity() {
        const SIZE: i64 = 0x0123_4567_89AB;
        let reply = Some(Reply {
            size: SIZE,
            ..Reply::default()
        });
        assert_eq!(account_disk_usage_reply_to_usage_size(&reply), SIZE);
    }
}
