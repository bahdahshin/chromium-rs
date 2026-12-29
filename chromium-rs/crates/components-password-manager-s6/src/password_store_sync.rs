// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/sync/password_store_sync.{h,cc}`.
//!
//! `password_store_sync.cc` only defines the constructor and the destructor of
//! `PasswordStoreSync`. In Rust, `PasswordStoreSync` is a trait, so those two
//! are the default construction of an implementation and the drop of the value.

use std::collections::BTreeMap;

use chromium_proto::components::sync::protocol::password_specifics::PasswordSpecificsData;
use components_password_manager_s4::browser::password_form::FormPrimaryKey;
use components_password_manager_s4::browser::password_store::password_store_change::PasswordStoreChangeList;
use components_sync_base_2::data_type::DataType;
use components_sync_s2::model::metadata_batch::MetadataBatch;
use components_sync_s2::model::sync_metadata_store::SyncMetadataStore;
use sql_s2::transaction::Transaction;

/// `PrimaryKeyToPasswordSpecificsDataMap`. Maps the database primary key of each
/// credential to its sync specifics.
pub type PrimaryKeyToPasswordSpecificsDataMap =
    BTreeMap<FormPrimaryKey, Box<PasswordSpecificsData>>;

/// `DatabaseCleanupResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DatabaseCleanupResult {
    Success,
    ItemFailure,
    DatabaseUnavailable,
    EncryptionUnavailable,
}

/// `FormRetrievalResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormRetrievalResult {
    /// Success.
    Success,
    /// Database error.
    DbError,
    /// A service-level failure (e.g., on a platform using a keyring, the keyring
    /// is temporarily unavailable).
    EncryptionServiceFailure,
    /// A service-level failure, but some forms can be retrieved successfully.
    EncryptionServiceFailureWithPartialData,
}

/// `AddCredentialError`. The values are recorded in histograms, so they must not
/// change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddCredentialError {
    /// Success.
    None = 0,
    /// Database not available.
    DbNotAvailable = 1,
    /// The form doesn't satisfy the constraints.
    ConstraintViolation = 2,
    /// A service-level failure (e.g., on a platform using a keyring, the keyring
    /// is temporarily unavailable).
    EncryptionServiceFailure = 3,
    /// Database error.
    DbError = 4,
}

impl AddCredentialError {
    /// `kMaxValue`.
    pub const MAX_VALUE: AddCredentialError = AddCredentialError::DbError;
}

/// `UpdateCredentialError`. The values are recorded in histograms, so they must
/// not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateCredentialError {
    /// Success.
    None = 0,
    /// Database not available.
    DbNotAvailable = 1,
    /// No records were updated.
    NoUpdatedRecords = 2,
    /// A service-level failure (e.g., on a platform using a keyring, the keyring
    /// is temporarily unavailable).
    EncryptionServiceFailure = 3,
    /// Database error.
    DbError = 4,
}

impl UpdateCredentialError {
    /// `kMaxValue`.
    pub const MAX_VALUE: UpdateCredentialError = UpdateCredentialError::DbError;
}

/// `PasswordStoreSync::MetadataStore`. The sync metadata store of the password
/// store, with the two calls that sync needs for passwords.
pub trait PasswordStoreSyncMetadataStore: SyncMetadataStore {
    /// Reads and returns all the stored sync metadata for `data_type`. This is
    /// currently used only for passwords. `None` when there is no batch.
    fn get_all_sync_metadata(&mut self, data_type: DataType) -> Option<Box<MetadataBatch>>;

    /// Deletes all the stored sync metadata for `data_type`. This is currently
    /// used only for passwords.
    fn delete_all_sync_metadata(&mut self, data_type: DataType);
}

/// `PasswordStoreSync`. The synchronous part of a password store that sync
/// uses.
pub trait PasswordStoreSync {
    /// Overwrites `key_to_specifics_map` with a map from the DB primary key to
    /// the corresponding form for all stored credentials.
    #[must_use]
    fn read_all_credentials(
        &mut self,
        key_to_specifics_map: &mut PrimaryKeyToPasswordSpecificsDataMap,
    ) -> FormRetrievalResult;

    /// Deletes credentials that cannot be decrypted.
    fn delete_undecryptable_credentials(&mut self) -> DatabaseCleanupResult;

    /// Synchronous implementation to add the given credential. `error`, when
    /// given, receives the reason of a failure.
    fn add_credential_sync(
        &mut self,
        specifics: &PasswordSpecificsData,
        error: Option<&mut AddCredentialError>,
    ) -> PasswordStoreChangeList;

    /// Synchronous implementation to update the given credential. `error`, when
    /// given, receives the reason of a failure.
    fn update_credential_sync(
        &mut self,
        specifics: &PasswordSpecificsData,
        error: Option<&mut UpdateCredentialError>,
    ) -> PasswordStoreChangeList;

    /// Synchronous implementation to remove the credential with the given
    /// primary key.
    fn remove_credential_by_primary_key_sync(
        &mut self,
        primary_key: FormPrimaryKey,
    ) -> PasswordStoreChangeList;

    /// Notifies observers that password store data may have been changed.
    fn notify_credentials_changed(&mut self, changes: &PasswordStoreChangeList);

    /// Creates a transaction in the password store, which sync requires to
    /// guarantee atomic writes of data and sync metadata.
    fn create_transaction(&mut self) -> Box<Transaction>;

    /// Returns the sync metadata store that the sync machinery uses to persist
    /// the sync metadata.
    fn get_metadata_store(&mut self) -> Option<&mut dyn PasswordStoreSyncMetadataStore>;

    /// Returns whether this is the profile-scoped or the account-scoped storage:
    /// `true` is the Gaia-account-scoped store, which is used for signed-in but
    /// not syncing users. `false` is the profile-scoped store, which is used for
    /// local storage and for syncing users.
    fn is_account_store(&self) -> bool;

    fn delete_and_recreate_database_file(&mut self) -> bool;

    fn were_undecryptable_logins_deleted(&self) -> Option<bool>;

    /// Called after all sync metadata was deleted as a result of deleting
    /// undecryptable passwords. Used to avoid unnecessary sync by clearing the
    /// flag that triggers it.
    fn clear_were_undecryptable_logins_deleted(&mut self);
}
