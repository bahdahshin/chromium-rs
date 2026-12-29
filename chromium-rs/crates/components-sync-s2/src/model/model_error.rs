// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/model/model_error.h` and `.cc`.

use std::rc::Rc;

use components_sync_s1::base::deletion_origin::Location;

/// `ModelError::Type`: the kind of model error. The values are persisted to
/// logs. They are the same as `SyncModelError` in the histogram enums, and
/// entries are never renumbered or reused. Value 0 is not used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ModelErrorType {
    PasswordDbInitFailed = 1,
    PasswordMergeDecryptionFailed = 2,
    PasswordMergeUpdateFailed = 3,
    PasswordIncrementalAddFailed = 4,
    PasswordCleanupDbFailed = 5,
    PasswordMergeReadFromDbFailed = 6,
    PasswordMergeReadAfterCleanupFailed = 7,
    PasswordCommitReadFailed = 8,
    PasswordDebugReadFailed = 9,
    PasswordMergeAddFailed = 10,
    PasswordCleanupDecryptionFailed = 11,
    PasswordIncrementalUpdateFailed = 12,
    AppListSyncableServiceNotStarted = 13,
    ArcPackageSyncableServiceNotStarted = 14,
    AutocompleteFailedToClearMetadataForExpiredEntry = 15,
    ContactInfoFailedToAddProfileToTable = 16,
    ContactInfoFailedToDeleteIncompleteHwProfile = 17,
    ContactInfoFailedToDeleteProfileForRemoteDelete = 18,
    ContactInfoFailedToDeleteProfileFromTable = 19,
    ContactInfoFailedToReadMetadataFromWebDatabase = 20,
    ContactInfoFailedToUpdateProfileInTable = 21,
    AutofillProfileFailedToAddToDatabase = 22,
    AutofillProfileFailedToAddProfileForSync = 23,
    AutofillProfileFailedToDeleteFromDatabase = 24,
    AutofillProfileFailedToDeleteProfileForSync = 25,
    AutofillProfileFailedToLoadDatabase = 26,
    AutofillProfileFailedToLoadEntriesForCommit = 27,
    AutofillProfileFailedToLoadEntriesForDebugging = 28,
    AutofillProfileFailedToLoadMetadata = 29,
    AutofillProfileFailedToReadDatabase = 30,
    AutofillProfileFailedToReadLocalDataForDeletion = 31,
    AutofillProfileFailedToReadLocalDataForInitialSync = 32,
    AutofillProfileFailedToReadLocalDataForInitialSyncMerge = 33,
    AutofillProfileFailedToReadLocalDataForRemoteUpdate = 34,
    AutofillProfileFailedToUpdateDatabase = 35,
    AutofillProfileFailedToUpdateProfileForSync = 36,
    AutofillValuableFailedToLoadDatabase = 37,
    AutofillValuableFailedToLoadMetadata = 38,
    AutofillValuableFailedToReadMetadata = 39,
    AutofillValuableFailedToWriteToDatabase = 40,
    AutofillValuableUnsupportedActionType = 41,
    AutofillWalletFailedToLoadBenefitsFromTable = 42,
    AutofillWalletFailedToLoadDatabase = 43,
    AutofillWalletFailedToLoadEntriesFromTable = 44,
    AutofillWalletFailedToReadMetadata = 45,
    WalletCredentialFailedToAddDatabase = 46,
    WalletCredentialFailedToDeleteFromDatabase = 47,
    WalletCredentialFailedToDeleteOnDisable = 48,
    WalletCredentialFailedToLoadDatabase = 49,
    WalletCredentialFailedToReadMetadata = 50,
    WalletCredentialFailedToUpdateDatabase = 51,
    WalletMetadataFailedToLoadDatabase = 52,
    WalletMetadataFailedToReadData = 53,
    WalletMetadataFailedToReadMetadata = 54,
    AutofillWalletOfferFailedToLoadFromTable = 55,
    AutofillWalletOfferFailedToLoadTable = 56,
    AutofillWalletOfferFailedToReadMetadata = 57,
    AutofillWalletUsageFailedToAddOrUpdateVirtualCardUsageData = 58,
    AutofillWalletUsageFailedToDeleteAllVirtualCardUsageData = 59,
    AutofillWalletUsageFailedToDeleteVirtualCardUsageData = 60,
    AutofillWalletUsageFailedToLoadAutofillTable = 61,
    AutofillWalletUsageFailedToLoadData = 62,
    AutofillWalletUsageFailedToReadMetadata = 63,
    BookmarksInitialMergePermanentEntitiesMissing = 64,
    BookmarksLocalCountExceededLimitNudgeForCommit = 65,
    BookmarksPermanentEntitiesMissing = 66,
    BookmarksRemoteCountExceededLimitInitialMerge = 67,
    BookmarksRemoteCountExceededLimitLastInitialMerge = 68,
    BookmarksTestError = 69,
    CollaborationGroupDeserializeDataFailed = 71,
    CollaborationGroupReadAllDataFailed = 72,
    CollaborationGroupReadAllMetadataFailed = 73,
    CollaborationGroupStoreCreationFailed = 74,
    DataTypeStoreBackendDbIterationFailed = 75,
    DataTypeStoreBackendDbOpenFailed = 76,
    DataTypeStoreBackendDbReadFailed = 77,
    DataTypeStoreBackendDbWriteFailed = 78,
    DataTypeStoreBackendDeletePrefixFailed = 79,
    DataTypeStoreBackendInvalidSchemaDescriptor = 80,
    DataTypeStoreBackendSchemaUpgradeFailed = 81,
    DataTypeStoreBackendSchemaVersionTooHigh = 82,
    DataTypeStoreBackendWriteModificationsFailed = 83,
    DataTypeStoreFailedToDeserializeDataTypeState = 84,
    DataTypeStoreFailedToDeserializeEntityMetadata = 85,
    DataTypeStoreServiceBackendInitializationFailed = 86,
    ProcessorNonEmptyUpdateWithoutVersionWatermark = 87,
    ProcessorTestError = 88,
    ProcessorVersionWatermarkWithIncrementalUpdates = 89,
    DeviceInfoCommitFailed = 90,
    DeviceInfoDeserializeSpecificsFailed = 91,
    DeviceInfoReadDataFailed = 92,
    DeviceInfoReadMetadataFailed = 93,
    DeviceInfoStoreCreationFailed = 94,
    HistoryDatabaseError = 95,
    HistoryFailedToLoadMetadata = 96,
    HistoryFailedToLoadMetadataForDebugging = 97,
    HistoryDeleteDirectiveSyncDisabled = 98,
    HistoryDeleteDirectiveSyncDisabledOnLocalCreation = 99,
    HistoryDeleteDirectiveSyncDisabledOnRemoteChange = 100,
    ModelLoadManagerDataTypeInFailedState = 101,
    NigoriEmptyEntityDataDuringInitialSync = 102,
    NigoriInvalidEncryptedTypesTransition = 103,
    NigoriInvalidPassphraseTransition = 104,
    NigoriInvalidSpecifics = 105,
    NigoriMissingKeystoreKeysDuringInitialSync = 106,
    NigoriMissingLastPrimaryKeyInKeybag = 107,
    NigoriMissingNewPrimaryKeyInKeybag = 108,
    PrefFailedToDeserializeValue = 138,
    PrefModelsNotAssociated = 139,
    PrintersFailedToDeserializeSpecifics = 140,
    ProfileAuthServersFailedToDeserializeSpecifics = 141,
    ReadingListStorageLoadFailed = 142,
    SavedTabGroupFailedToSaveMetadata = 144,
    SharedTabGroupDataDatabaseSaveFailed = 145,
    SharedTabGroupDuplicateTabGuid = 146,
    SharedTabGroupUnexpectedCollaborationIdForGroup = 147,
    SharedTabGroupUnexpectedCollaborationIdForTab = 148,
    SearchEngineDeleteNonExistentAtAccountLevel = 149,
    SearchEngineLocalDbLoadFailed = 150,
    SearchEngineModelsNotAssociated = 151,
    SendTabToSelfFailedToDeserializeSpecifics = 152,
    SettingsFailedToApplySyncDelete = 153,
    SettingsFailedToApplySyncUpdate = 154,
    SettingsFailedToGetLocalSettingForKey = 155,
    SettingsFailedToGetLocalSettings = 156,
    SettingsFailedToApplySyncAdd = 157,
    SettingsSyncInactive = 158,
    SpellcheckCustomDictionaryUpdateFailed = 159,
    SyncableServiceBasedBridgeFailedToDeserializeData = 160,
    SyncMetadataStoreChangeListInvalidStore = 161,
    SyncMetadataStoreClearDataTypeStateFailed = 162,
    SyncMetadataStoreClearEntityMetadataFailed = 163,
    SyncMetadataStoreUpdateDataTypeStateFailed = 164,
    SyncMetadataStoreUpdateEntityMetadataFailed = 165,
    ThemeInvalidChangeType = 166,
    ThemeMissingSpecifics = 167,
    ThemeSyncableServiceNotStarted = 168,
    ThemeTooManyChanges = 169,
    ThemeTooManySpecifics = 170,
    WorkspaceDeskFailedToDeserializeSpecifics = 171,
    WorkspaceDeskFailedToParseUuid = 172,
    BookmarksLocalCountExceededLimitOnSyncStart = 173,
    BookmarksLocalCountExceededLimitOnUpdateReceived = 174,
    AutocompleteFailedToDeleteEntriesFromDatabase = 175,
    AutocompleteFailedToLoadAutofillWebDatabase = 176,
    AutocompleteFailedToLoadEntriesFromDatabase = 177,
    AutocompleteFailedToParseStorageKey = 178,
    AutocompleteFailedToReadEntryFromDatabase = 179,
    AutocompleteFailedToReadFromDatabase = 180,
    AutocompleteFailedToReadMetadataFromWebDatabase = 181,
    AutocompleteFailedToUpdateEntriesInDatabase = 182,
    ContactInfoFailedToDeleteProfilesFromTable = 183,
    ContactInfoFailedToDeleteProfilesOnDisableSync = 184,
    ContactInfoFailedToLoadAutofillWebDatabase = 185,
    ContactInfoFailedToLoadProfilesFromTable = 186,
    GenericTestError = 187,
    AutofillValuableMetadataFailedToLoadDatabase = 188,
    AutofillValuableMetadataTransactionCommitFailedOnIncrementalSync = 189,
    AutofillValuableMetadataFailedToLoadMetadata = 190,
    DataTypeControllerInFailedState = 191,
    BookmarksLocalCountExceededLimitAfterInitialMerge = 192,
    TabContextContainerFailedToDeserializeSpecifics = 193,
    JourneysFailedToLoadMetadata = 194,
    JourneysDatabaseError = 195,
    AutofillEntitySuppressionEncryptionUnavailable = 196,
}

impl ModelErrorType {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::AutofillEntitySuppressionEncryptionUnavailable;
}

/// `ModelError`: a minimal error object that the data types can report.
#[derive(Clone, Debug, PartialEq)]
pub struct ModelError {
    location: Location,
    /// The type of the error. The C++ comment says it is optional for backwards
    /// compatibility, but the constructor always sets it.
    type_: ModelErrorType,
}

impl ModelError {
    /// Creates an error object with the given location and error type.
    pub fn new(location: Location, model_error_type: ModelErrorType) -> Self {
        Self {
            location,
            type_: model_error_type,
        }
    }

    /// The location of the error.
    pub fn location(&self) -> &Location {
        &self.location
    }

    /// The type of the error.
    pub fn type_(&self) -> ModelErrorType {
        self.type_
    }

    /// `ModelError::ToString`: a string for logging. The location is written as
    /// `file:line`, which is what the Rust `FROM_HERE` records.
    pub fn to_string_for_log(&self) -> String {
        format!(
            "{}:{} - Model error type: {}",
            self.location.file_name, self.location.line_number, self.type_ as i32
        )
    }
}

/// `ModelErrorHandler`: a simple error callback, which can be copied.
pub type ModelErrorHandler = Option<Rc<dyn Fn(&ModelError)>>;

/// `OnceModelErrorHandler`: an error callback that is called once.
pub type OnceModelErrorHandler = Option<Box<dyn FnOnce(&ModelError)>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_keeps_location_and_type() {
        let location = Location {
            file_name: "components/sync/model/model_error.rs",
            line_number: 12,
        };
        let error = ModelError::new(location, ModelErrorType::GenericTestError);
        assert_eq!(error.location(), &location);
        assert_eq!(error.type_(), ModelErrorType::GenericTestError);
    }

    #[test]
    fn log_text_has_the_location_and_the_number() {
        let location = Location {
            file_name: "model.cc",
            line_number: 7,
        };
        let error = ModelError::new(location, ModelErrorType::PasswordDbInitFailed);
        assert_eq!(
            error.to_string_for_log(),
            "model.cc:7 - Model error type: 1"
        );
    }

    #[test]
    fn values_match_the_histogram_enum() {
        assert_eq!(ModelErrorType::PasswordDbInitFailed as i32, 1);
        assert_eq!(
            ModelErrorType::NigoriMissingNewPrimaryKeyInKeybag as i32,
            108
        );
        assert_eq!(
            ModelErrorType::MAX_VALUE as i32,
            ModelErrorType::AutofillEntitySuppressionEncryptionUnavailable as i32
        );
    }
}
