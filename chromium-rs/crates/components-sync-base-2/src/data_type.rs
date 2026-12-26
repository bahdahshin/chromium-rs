// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/base/data_type.h` and `data_type.cc`.
//!
//! Sync data types, the sets of them, and the table that describes each one.

use std::fmt;

use chromium_proto::components::sync::protocol::entity_specifics::{
    EntitySpecifics, EntitySpecifics_SpecificsVariantOneof as Variant,
};

/// Enumerates the item subtypes that are supported by sync. Port of `DataType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum DataType {
    Unspecified = 0,
    Bookmarks = 1,
    Preferences = 2,
    Passwords = 3,
    AutofillProfile = 4,
    Autofill = 5,
    AutofillWalletCredential = 6,
    AutofillWalletData = 7,
    AutofillWalletMetadata = 8,
    AutofillWalletUsage = 9,
    Themes = 10,
    Extensions = 11,
    SearchEngines = 12,
    Sessions = 13,
    Apps = 14,
    AppSettings = 15,
    ExtensionSettings = 16,
    HistoryDeleteDirectives = 17,
    Dictionary = 18,
    DeviceInfo = 19,
    PriorityPreferences = 20,
    SupervisedUserSettings = 21,
    AppList = 22,
    ArcPackage = 23,
    Printers = 24,
    ReadingList = 25,
    UserEvents = 26,
    UserConsents = 27,
    SendTabToSelf = 28,
    SecurityEvents = 29,
    WifiConfigurations = 30,
    WebApps = 31,
    OsPreferences = 32,
    OsPriorityPreferences = 33,
    SharingMessage = 34,
    WorkspaceDesk = 35,
    History = 36,
    PrintersAuthorizationServers = 37,
    ContactInfo = 38,
    SavedTabGroup = 39,
    WebauthnCredential = 40,
    IncomingPasswordSharingInvitation = 41,
    OutgoingPasswordSharingInvitation = 42,
    SharedTabGroupData = 43,
    CollaborationGroup = 44,
    ProductComparison = 45,
    Cookies = 46,
    AutofillValuable = 47,
    SharedTabGroupAccountData = 48,
    SharedComment = 49,
    AccountSetting = 50,
    AiThread = 51,
    ContextualTask = 52,
    AutofillValuableMetadata = 53,
    Skill = 54,
    GeminiThread = 55,
    ThemesIos = 56,
    ThemesAndroid = 57,
    EncryptedTabContextContainer = 58,
    EncryptedTabContextItem = 59,
    Notebook = 60,
    Journey = 61,
    AutofillEntitySuppression = 62,
    Nigori = 63,
}

/// Alias of `BOOKMARKS` in C++.
pub const FIRST_USER_DATA_TYPE: DataType = DataType::Bookmarks;
/// Alias of `FIRST_USER_DATA_TYPE` in C++.
pub const FIRST_REAL_DATA_TYPE: DataType = FIRST_USER_DATA_TYPE;
/// Alias of `AUTOFILL_ENTITY_SUPPRESSION` in C++.
pub const LAST_USER_DATA_TYPE: DataType = DataType::AutofillEntitySuppression;
/// Alias of `NIGORI` in C++.
pub const LAST_REAL_DATA_TYPE: DataType = DataType::Nigori;
/// Alias of `LAST_REAL_DATA_TYPE` in C++.
pub const LAST_ENTRY: DataType = LAST_REAL_DATA_TYPE;

/// Values of `DataTypeForHistograms`, as persisted in logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum DataTypeForHistograms {
    Unspecified = 0,
    Bookmarks = 2,
    Preferences = 3,
    Passwords = 4,
    AutofillProfile = 5,
    Autofill = 6,
    Themes = 7,
    Extensions = 9,
    SearchEngines = 10,
    Sessions = 11,
    Apps = 12,
    AppSettings = 13,
    ExtensionSettings = 14,
    HistoryDeleteDirectices = 16,
    Nigori = 17,
    DeviceInfo = 18,
    PriorityPreferences = 21,
    Dictionary = 22,
    SupervisedUserSettings = 26,
    AppList = 29,
    DeprecatedSupervisedUserAllowlists = 33,
    AutofillWalletData = 34,
    AutofillWalletMetadata = 35,
    ArcPackage = 36,
    Printers = 37,
    ReadingList = 38,
    UserEvents = 39,
    UserConsents = 41,
    SendTabToSelf = 42,
    SecurityEvents = 43,
    WifiConfigurations = 44,
    WebApps = 45,
    OsPreferences = 46,
    OsPriorityPreferences = 47,
    SharingMessage = 48,
    DeprecatedAutofillWalletOffer = 49,
    WorkspaceDesk = 50,
    History = 51,
    PrintersAuthorizationServers = 52,
    ContactInfo = 53,
    AutofillWalletUsage = 54,
    SavedTabGroups = 56,
    WebAuthnCredentials = 58,
    IncomingPasswordSharingInvitations = 59,
    OutgoingPasswordSharingInvitations = 60,
    AutofillWalletCredential = 61,
    SharedTabGroupData = 63,
    CollaborationGroup = 64,
    ProductComparison = 66,
    Cookies = 67,
    AutofillValuable = 69,
    SharedTabGroupAccountData = 70,
    SharedComment = 71,
    AccountSetting = 72,
    AIThread = 73,
    ContextualTask = 74,
    AutofillValuableMetadata = 75,
    Skill = 76,
    GeminiThread = 77,
    ThemesIos = 78,
    ThemesAndroid = 80,
    EncryptedTabContextContainer = 81,
    EncryptedTabContextItem = 82,
    Notebook = 83,
    Journey = 84,
    AutofillEntitySuppression = 85,
}

impl DataTypeForHistograms {
    /// Alias of `kAutofillEntitySuppression` in C++.
    pub const MAX_VALUE: Self = Self::AutofillEntitySuppression;
}

/// Number of entries in `DataType`: `LAST_ENTRY + 1` in C++.
pub fn get_num_data_types() -> usize {
    LAST_ENTRY as usize + 1
}

/// The number of `DataType` values, for array sizes.
const NUM_DATA_TYPES: usize = LAST_ENTRY as usize + 1;

/// Determines when and if the additional Nigori encryption layer is used for a
/// datatype.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EncryptionPolicy {
    /// Default: the type is encrypted using Nigori encryption only if the user
    /// configured a custom passphrase (or the legacy frozen implicit
    /// passphrase).
    EncryptedIfCustomPassphraseSet,
    /// The type is always encrypted (e.g. PASSWORDS).
    AlwaysEncrypted,
    /// The type is never encrypted (e.g. DEVICE_INFO).
    NeverEncrypted,
}

/// Determines the priority of downloading or uploading changes for a datatype.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DataTypePriority {
    Low,
    Regular,
    High,
}

/// Used to identify the communication direction of a data type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CommunicationDirection {
    RegularTwoWay,
    CommitOnly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UnsyncedDataCheckOnSignoutPolicy {
    None,
    Required,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CrossUserSharingPolicy {
    None,
    Shared,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ApplyUpdatesBatchPolicy {
    Standard,
    Immediately,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LocalSyncSupportPolicy {
    Supported,
    Unsupported,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DataTypeInfo {
    data_type: DataType,
    specifics_field_number: i32,
    debug_string: &'static str,
    histogram_suffix: &'static str,
    stable_lowercase_string: &'static str,
    encryption_policy: EncryptionPolicy,
    priority: DataTypePriority,
    communication_direction: CommunicationDirection,
    apply_updates_batch_policy: ApplyUpdatesBatchPolicy,
    unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy,
    cross_user_sharing_policy: CrossUserSharingPolicy,
    local_sync_support_policy: LocalSyncSupportPolicy,
}

/// The entry for `UNSPECIFIED`. It is also the answer for an unknown type.
const UNSPECIFIED_INFO: DataTypeInfo = DataTypeInfo {
    data_type: DataType::Unspecified,
    specifics_field_number: -1,
    debug_string: "Unspecified",
    histogram_suffix: "",
    stable_lowercase_string: "",
    encryption_policy: EncryptionPolicy::NeverEncrypted,
    priority: DataTypePriority::Regular,
    communication_direction: CommunicationDirection::RegularTwoWay,
    apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
    unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
    cross_user_sharing_policy: CrossUserSharingPolicy::None,
    local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
};

/// One entry per data type, in the order of `kDataTypeInfoTable`.
static DATA_TYPE_INFO_TABLE: [DataTypeInfo; NUM_DATA_TYPES] = [
    UNSPECIFIED_INFO,
    DataTypeInfo {
        data_type: DataType::Bookmarks,
        specifics_field_number: 32904,
        debug_string: "Bookmarks",
        histogram_suffix: "BOOKMARK",
        stable_lowercase_string: "bookmarks",
        encryption_policy: EncryptionPolicy::EncryptedIfCustomPassphraseSet,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::Required,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Supported,
    },
    DataTypeInfo {
        data_type: DataType::Preferences,
        specifics_field_number: 37702,
        debug_string: "Preferences",
        histogram_suffix: "PREFERENCE",
        stable_lowercase_string: "preferences",
        encryption_policy: EncryptionPolicy::EncryptedIfCustomPassphraseSet,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Supported,
    },
    DataTypeInfo {
        data_type: DataType::Passwords,
        specifics_field_number: 45873,
        debug_string: "Passwords",
        histogram_suffix: "PASSWORD",
        stable_lowercase_string: "passwords",
        encryption_policy: EncryptionPolicy::AlwaysEncrypted,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::Required,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Supported,
    },
    DataTypeInfo {
        data_type: DataType::AutofillProfile,
        specifics_field_number: 63951,
        debug_string: "Autofill Profiles",
        histogram_suffix: "AUTOFILL_PROFILE",
        stable_lowercase_string: "autofill_profiles",
        encryption_policy: EncryptionPolicy::EncryptedIfCustomPassphraseSet,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Supported,
    },
    DataTypeInfo {
        data_type: DataType::Autofill,
        specifics_field_number: 31729,
        debug_string: "Autofill",
        histogram_suffix: "AUTOFILL",
        stable_lowercase_string: "autofill",
        encryption_policy: EncryptionPolicy::EncryptedIfCustomPassphraseSet,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Supported,
    },
    DataTypeInfo {
        data_type: DataType::AutofillWalletCredential,
        specifics_field_number: 1164238,
        debug_string: "Autofill Wallet Credential",
        histogram_suffix: "AUTOFILL_WALLET_CREDENTIAL",
        stable_lowercase_string: "autofill_wallet_credential",
        encryption_policy: EncryptionPolicy::AlwaysEncrypted,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Supported,
    },
    DataTypeInfo {
        data_type: DataType::AutofillWalletData,
        specifics_field_number: 306270,
        debug_string: "Autofill Wallet",
        histogram_suffix: "AUTOFILL_WALLET",
        stable_lowercase_string: "autofill_wallet",
        encryption_policy: EncryptionPolicy::NeverEncrypted,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
    },
    DataTypeInfo {
        data_type: DataType::AutofillWalletMetadata,
        specifics_field_number: 330441,
        debug_string: "Autofill Wallet Metadata",
        histogram_suffix: "WALLET_METADATA",
        stable_lowercase_string: "autofill_wallet_metadata",
        encryption_policy: EncryptionPolicy::EncryptedIfCustomPassphraseSet,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
    },
    DataTypeInfo {
        data_type: DataType::AutofillWalletUsage,
        specifics_field_number: 1033580,
        debug_string: "Autofill Wallet Usage",
        histogram_suffix: "AUTOFILL_WALLET_USAGE",
        stable_lowercase_string: "autofill_wallet_usage",
        encryption_policy: EncryptionPolicy::NeverEncrypted,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
    },
    DataTypeInfo {
        data_type: DataType::Themes,
        specifics_field_number: 41210,
        debug_string: "Themes",
        histogram_suffix: "THEME",
        stable_lowercase_string: "themes",
        encryption_policy: EncryptionPolicy::EncryptedIfCustomPassphraseSet,
        priority: DataTypePriority::High,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::Required,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Supported,
    },
    DataTypeInfo {
        data_type: DataType::Extensions,
        specifics_field_number: 48119,
        debug_string: "Extensions",
        histogram_suffix: "EXTENSION",
        stable_lowercase_string: "extensions",
        encryption_policy: EncryptionPolicy::EncryptedIfCustomPassphraseSet,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::Required,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Supported,
    },
    DataTypeInfo {
        data_type: DataType::SearchEngines,
        specifics_field_number: 88610,
        debug_string: "Search Engines",
        histogram_suffix: "SEARCH_ENGINE",
        stable_lowercase_string: "search_engines",
        encryption_policy: EncryptionPolicy::EncryptedIfCustomPassphraseSet,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Supported,
    },
    DataTypeInfo {
        data_type: DataType::Sessions,
        specifics_field_number: 50119,
        debug_string: "Sessions",
        histogram_suffix: "SESSION",
        stable_lowercase_string: "sessions",
        encryption_policy: EncryptionPolicy::EncryptedIfCustomPassphraseSet,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Supported,
    },
    DataTypeInfo {
        data_type: DataType::Apps,
        specifics_field_number: 48364,
        debug_string: "Apps",
        histogram_suffix: "APP",
        stable_lowercase_string: "apps",
        encryption_policy: EncryptionPolicy::EncryptedIfCustomPassphraseSet,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Supported,
    },
    DataTypeInfo {
        data_type: DataType::AppSettings,
        specifics_field_number: 103656,
        debug_string: "App settings",
        histogram_suffix: "APP_SETTING",
        stable_lowercase_string: "app_settings",
        encryption_policy: EncryptionPolicy::EncryptedIfCustomPassphraseSet,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Supported,
    },
    DataTypeInfo {
        data_type: DataType::ExtensionSettings,
        specifics_field_number: 96159,
        debug_string: "Extension settings",
        histogram_suffix: "EXTENSION_SETTING",
        stable_lowercase_string: "extension_settings",
        encryption_policy: EncryptionPolicy::EncryptedIfCustomPassphraseSet,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Supported,
    },
    DataTypeInfo {
        data_type: DataType::HistoryDeleteDirectives,
        specifics_field_number: 150251,
        debug_string: "History Delete Directives",
        histogram_suffix: "HISTORY_DELETE_DIRECTIVE",
        stable_lowercase_string: "history_delete_directives",
        encryption_policy: EncryptionPolicy::NeverEncrypted,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
    },
    DataTypeInfo {
        data_type: DataType::Dictionary,
        specifics_field_number: 170540,
        debug_string: "Dictionary",
        histogram_suffix: "DICTIONARY",
        stable_lowercase_string: "dictionary",
        encryption_policy: EncryptionPolicy::EncryptedIfCustomPassphraseSet,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Supported,
    },
    DataTypeInfo {
        data_type: DataType::DeviceInfo,
        specifics_field_number: 154522,
        debug_string: "Device Info",
        histogram_suffix: "DEVICE_INFO",
        stable_lowercase_string: "device_info",
        encryption_policy: EncryptionPolicy::NeverEncrypted,
        priority: DataTypePriority::High,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Supported,
    },
    DataTypeInfo {
        data_type: DataType::PriorityPreferences,
        specifics_field_number: 163425,
        debug_string: "Priority Preferences",
        histogram_suffix: "PRIORITY_PREFERENCE",
        stable_lowercase_string: "priority_preferences",
        encryption_policy: EncryptionPolicy::NeverEncrypted,
        priority: DataTypePriority::High,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Supported,
    },
    DataTypeInfo {
        data_type: DataType::SupervisedUserSettings,
        specifics_field_number: 186662,
        debug_string: "Managed User Settings",
        histogram_suffix: "MANAGED_USER_SETTING",
        stable_lowercase_string: "managed_user_settings",
        encryption_policy: EncryptionPolicy::NeverEncrypted,
        priority: DataTypePriority::High,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Supported,
    },
    DataTypeInfo {
        data_type: DataType::AppList,
        specifics_field_number: 229170,
        debug_string: "App List",
        histogram_suffix: "APP_LIST",
        stable_lowercase_string: "app_list",
        encryption_policy: EncryptionPolicy::EncryptedIfCustomPassphraseSet,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
    },
    DataTypeInfo {
        data_type: DataType::ArcPackage,
        specifics_field_number: 340906,
        debug_string: "Arc Package",
        histogram_suffix: "ARC_PACKAGE",
        stable_lowercase_string: "arc_package",
        encryption_policy: EncryptionPolicy::EncryptedIfCustomPassphraseSet,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Supported,
    },
    DataTypeInfo {
        data_type: DataType::Printers,
        specifics_field_number: 410745,
        debug_string: "Printers",
        histogram_suffix: "PRINTER",
        stable_lowercase_string: "printers",
        encryption_policy: EncryptionPolicy::EncryptedIfCustomPassphraseSet,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Supported,
    },
    DataTypeInfo {
        data_type: DataType::ReadingList,
        specifics_field_number: 411028,
        debug_string: "Reading List",
        histogram_suffix: "READING_LIST",
        stable_lowercase_string: "reading_list",
        encryption_policy: EncryptionPolicy::EncryptedIfCustomPassphraseSet,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::Required,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Supported,
    },
    DataTypeInfo {
        data_type: DataType::UserEvents,
        specifics_field_number: 455206,
        debug_string: "User Events",
        histogram_suffix: "USER_EVENT",
        stable_lowercase_string: "user_events",
        encryption_policy: EncryptionPolicy::NeverEncrypted,
        priority: DataTypePriority::Low,
        communication_direction: CommunicationDirection::CommitOnly,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
    },
    DataTypeInfo {
        data_type: DataType::UserConsents,
        specifics_field_number: 556014,
        debug_string: "User Consents",
        histogram_suffix: "USER_CONSENT",
        stable_lowercase_string: "user_consent",
        encryption_policy: EncryptionPolicy::NeverEncrypted,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::CommitOnly,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
    },
    DataTypeInfo {
        data_type: DataType::SendTabToSelf,
        specifics_field_number: 601980,
        debug_string: "Send Tab To Self",
        histogram_suffix: "SEND_TAB_TO_SELF",
        stable_lowercase_string: "send_tab_to_self",
        encryption_policy: EncryptionPolicy::EncryptedIfCustomPassphraseSet,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
    },
    DataTypeInfo {
        data_type: DataType::SecurityEvents,
        specifics_field_number: 600372,
        debug_string: "Security Events",
        histogram_suffix: "SECURITY_EVENT",
        stable_lowercase_string: "security_events",
        encryption_policy: EncryptionPolicy::NeverEncrypted,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::CommitOnly,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
    },
    DataTypeInfo {
        data_type: DataType::WifiConfigurations,
        specifics_field_number: 662827,
        debug_string: "Wifi Configurations",
        histogram_suffix: "WIFI_CONFIGURATION",
        stable_lowercase_string: "wifi_configurations",
        encryption_policy: EncryptionPolicy::AlwaysEncrypted,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Supported,
    },
    DataTypeInfo {
        data_type: DataType::WebApps,
        specifics_field_number: 673225,
        debug_string: "Web Apps",
        histogram_suffix: "WEB_APP",
        stable_lowercase_string: "web_apps",
        encryption_policy: EncryptionPolicy::EncryptedIfCustomPassphraseSet,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Supported,
    },
    DataTypeInfo {
        data_type: DataType::OsPreferences,
        specifics_field_number: 702141,
        debug_string: "OS Preferences",
        histogram_suffix: "OS_PREFERENCE",
        stable_lowercase_string: "os_preferences",
        encryption_policy: EncryptionPolicy::EncryptedIfCustomPassphraseSet,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Supported,
    },
    DataTypeInfo {
        data_type: DataType::OsPriorityPreferences,
        specifics_field_number: 703915,
        debug_string: "OS Priority Preferences",
        histogram_suffix: "OS_PRIORITY_PREFERENCE",
        stable_lowercase_string: "os_priority_preferences",
        encryption_policy: EncryptionPolicy::NeverEncrypted,
        priority: DataTypePriority::High,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Supported,
    },
    DataTypeInfo {
        data_type: DataType::SharingMessage,
        specifics_field_number: 728866,
        debug_string: "Sharing Message",
        histogram_suffix: "SHARING_MESSAGE",
        stable_lowercase_string: "sharing_message",
        encryption_policy: EncryptionPolicy::NeverEncrypted,
        priority: DataTypePriority::High,
        communication_direction: CommunicationDirection::CommitOnly,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
    },
    DataTypeInfo {
        data_type: DataType::WorkspaceDesk,
        specifics_field_number: 874841,
        debug_string: "Workspace Desk",
        histogram_suffix: "WORKSPACE_DESK",
        stable_lowercase_string: "workspace_desk",
        encryption_policy: EncryptionPolicy::EncryptedIfCustomPassphraseSet,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
    },
    DataTypeInfo {
        data_type: DataType::History,
        specifics_field_number: 963985,
        debug_string: "History",
        histogram_suffix: "HISTORY",
        stable_lowercase_string: "history",
        encryption_policy: EncryptionPolicy::NeverEncrypted,
        priority: DataTypePriority::Low,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Immediately,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
    },
    DataTypeInfo {
        data_type: DataType::PrintersAuthorizationServers,
        specifics_field_number: 974304,
        debug_string: "Printers Authorization Servers",
        histogram_suffix: "PRINTERS_AUTHORIZATION_SERVER",
        stable_lowercase_string: "printers_authorization_servers",
        encryption_policy: EncryptionPolicy::EncryptedIfCustomPassphraseSet,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Supported,
    },
    DataTypeInfo {
        data_type: DataType::ContactInfo,
        specifics_field_number: 1034378,
        debug_string: "Contact Info",
        histogram_suffix: "CONTACT_INFO",
        stable_lowercase_string: "contact_info",
        encryption_policy: EncryptionPolicy::NeverEncrypted,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::Required,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
    },
    DataTypeInfo {
        data_type: DataType::SavedTabGroup,
        specifics_field_number: 1004874,
        debug_string: "Saved Tab Group",
        histogram_suffix: "SAVED_TAB_GROUP",
        stable_lowercase_string: "saved_tab_group",
        encryption_policy: EncryptionPolicy::EncryptedIfCustomPassphraseSet,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::Required,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Supported,
    },
    DataTypeInfo {
        data_type: DataType::WebauthnCredential,
        specifics_field_number: 895275,
        debug_string: "WebAuthn Credentials",
        histogram_suffix: "WEBAUTHN_CREDENTIAL",
        stable_lowercase_string: "webauthn_credential",
        encryption_policy: EncryptionPolicy::EncryptedIfCustomPassphraseSet,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Supported,
    },
    DataTypeInfo {
        data_type: DataType::IncomingPasswordSharingInvitation,
        specifics_field_number: 1141935,
        debug_string: "Incoming Password Sharing Invitations",
        histogram_suffix: "INCOMING_PASSWORD_SHARING_INVITATION",
        stable_lowercase_string: "incoming_password_sharing_invitation",
        encryption_policy: EncryptionPolicy::NeverEncrypted,
        priority: DataTypePriority::Low,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
    },
    DataTypeInfo {
        data_type: DataType::OutgoingPasswordSharingInvitation,
        specifics_field_number: 1142081,
        debug_string: "Outgoing Password Sharing Invitations",
        histogram_suffix: "OUTGOING_PASSWORD_SHARING_INVITATION",
        stable_lowercase_string: "outgoing_password_sharing_invitation",
        encryption_policy: EncryptionPolicy::NeverEncrypted,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::CommitOnly,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
    },
    DataTypeInfo {
        data_type: DataType::SharedTabGroupData,
        specifics_field_number: 1239418,
        debug_string: "Shared Tab Group Data",
        histogram_suffix: "SHARED_TAB_GROUP_DATA",
        stable_lowercase_string: "shared_tab_group_data",
        encryption_policy: EncryptionPolicy::NeverEncrypted,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::Shared,
        local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
    },
    DataTypeInfo {
        data_type: DataType::CollaborationGroup,
        specifics_field_number: 1259076,
        debug_string: "Collaboration Group",
        histogram_suffix: "COLLABORATION_GROUP",
        stable_lowercase_string: "collaboration_group",
        encryption_policy: EncryptionPolicy::NeverEncrypted,
        priority: DataTypePriority::High,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
    },
    DataTypeInfo {
        data_type: DataType::ProductComparison,
        specifics_field_number: 1329438,
        debug_string: "Product Comparison",
        histogram_suffix: "PRODUCT_COMPARISON",
        stable_lowercase_string: "product_comparison",
        encryption_policy: EncryptionPolicy::EncryptedIfCustomPassphraseSet,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Supported,
    },
    DataTypeInfo {
        data_type: DataType::Cookies,
        specifics_field_number: 1281100,
        debug_string: "Cookies",
        histogram_suffix: "COOKIE",
        stable_lowercase_string: "cookies",
        encryption_policy: EncryptionPolicy::AlwaysEncrypted,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
    },
    DataTypeInfo {
        data_type: DataType::AutofillValuable,
        specifics_field_number: 1419865,
        debug_string: "Autofill Valuable",
        histogram_suffix: "AUTOFILL_VALUABLE",
        stable_lowercase_string: "autofill_valuable",
        encryption_policy: EncryptionPolicy::NeverEncrypted,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
    },
    DataTypeInfo {
        data_type: DataType::AutofillValuableMetadata,
        specifics_field_number: 1520954,
        debug_string: "Autofill Valuable Metadata",
        histogram_suffix: "AUTOFILL_VALUABLE_METADATA",
        stable_lowercase_string: "autofill_valuable_metadata",
        encryption_policy: EncryptionPolicy::NeverEncrypted,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
    },
    DataTypeInfo {
        data_type: DataType::SharedTabGroupAccountData,
        specifics_field_number: 1429255,
        debug_string: "Shared Tab Group Account Data",
        histogram_suffix: "SHARED_TAB_GROUP_ACCOUNT_DATA",
        stable_lowercase_string: "shared_tab_group_account_data",
        encryption_policy: EncryptionPolicy::EncryptedIfCustomPassphraseSet,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
    },
    DataTypeInfo {
        data_type: DataType::SharedComment,
        specifics_field_number: 1484017,
        debug_string: "SharedComment",
        histogram_suffix: "SHARED_COMMENT",
        stable_lowercase_string: "shared_comment",
        encryption_policy: EncryptionPolicy::NeverEncrypted,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
    },
    DataTypeInfo {
        data_type: DataType::AccountSetting,
        specifics_field_number: 1438954,
        debug_string: "Account Setting",
        histogram_suffix: "ACCOUNT_SETTING",
        stable_lowercase_string: "account_setting",
        encryption_policy: EncryptionPolicy::NeverEncrypted,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
    },
    DataTypeInfo {
        data_type: DataType::AiThread,
        specifics_field_number: 1517585,
        debug_string: "AI Thread",
        histogram_suffix: "AI_THREAD",
        stable_lowercase_string: "ai_thread",
        encryption_policy: EncryptionPolicy::EncryptedIfCustomPassphraseSet,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
    },
    DataTypeInfo {
        data_type: DataType::ContextualTask,
        specifics_field_number: 1518931,
        debug_string: "Contextual Task",
        histogram_suffix: "CONTEXTUAL_TASK",
        stable_lowercase_string: "contextual_task",
        encryption_policy: EncryptionPolicy::EncryptedIfCustomPassphraseSet,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
    },
    DataTypeInfo {
        data_type: DataType::Skill,
        specifics_field_number: 1564245,
        debug_string: "Skill",
        histogram_suffix: "SKILL",
        stable_lowercase_string: "skill",
        encryption_policy: EncryptionPolicy::NeverEncrypted,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
    },
    DataTypeInfo {
        data_type: DataType::GeminiThread,
        specifics_field_number: 1569348,
        debug_string: "Gemini Thread",
        histogram_suffix: "GEMINI_THREAD",
        stable_lowercase_string: "gemini_thread",
        encryption_policy: EncryptionPolicy::EncryptedIfCustomPassphraseSet,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
    },
    DataTypeInfo {
        data_type: DataType::EncryptedTabContextContainer,
        specifics_field_number: 1656053,
        debug_string: "Encrypted Tab Context Container",
        histogram_suffix: "ENCRYPTED_TAB_CONTEXT_CONTAINER",
        stable_lowercase_string: "encrypted_tab_context_container",
        encryption_policy: EncryptionPolicy::AlwaysEncrypted,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
    },
    DataTypeInfo {
        data_type: DataType::EncryptedTabContextItem,
        specifics_field_number: 1661069,
        debug_string: "Encrypted Tab Context Item",
        histogram_suffix: "ENCRYPTED_TAB_CONTEXT_ITEM",
        stable_lowercase_string: "encrypted_tab_context_item",
        encryption_policy: EncryptionPolicy::NeverEncrypted,
        priority: DataTypePriority::Low,
        communication_direction: CommunicationDirection::CommitOnly,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
    },
    DataTypeInfo {
        data_type: DataType::ThemesIos,
        specifics_field_number: 1577986,
        debug_string: "Themes (iOS)",
        histogram_suffix: "THEME_IOS",
        stable_lowercase_string: "themes_ios",
        encryption_policy: EncryptionPolicy::EncryptedIfCustomPassphraseSet,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
    },
    DataTypeInfo {
        data_type: DataType::ThemesAndroid,
        specifics_field_number: 1587331,
        debug_string: "Themes (Android)",
        histogram_suffix: "THEMES_ANDROID",
        stable_lowercase_string: "themes_android",
        encryption_policy: EncryptionPolicy::EncryptedIfCustomPassphraseSet,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
    },
    DataTypeInfo {
        data_type: DataType::Journey,
        specifics_field_number: 1670131,
        debug_string: "Journey",
        histogram_suffix: "JOURNEY",
        stable_lowercase_string: "journey",
        encryption_policy: EncryptionPolicy::NeverEncrypted,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
    },
    DataTypeInfo {
        data_type: DataType::Nigori,
        specifics_field_number: 47745,
        debug_string: "Encryption Keys",
        histogram_suffix: "NIGORI",
        stable_lowercase_string: "nigori",
        encryption_policy: EncryptionPolicy::NeverEncrypted,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Supported,
    },
    DataTypeInfo {
        data_type: DataType::Notebook,
        specifics_field_number: 1670544,
        debug_string: "Notebook",
        histogram_suffix: "NOTEBOOK",
        stable_lowercase_string: "notebook",
        encryption_policy: EncryptionPolicy::NeverEncrypted,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
    },
    DataTypeInfo {
        data_type: DataType::AutofillEntitySuppression,
        specifics_field_number: 1688594,
        debug_string: "Autofill Entity Suppression",
        histogram_suffix: "AUTOFILL_ENTITY_SUPPRESSION",
        stable_lowercase_string: "autofill_entity_suppression",
        encryption_policy: EncryptionPolicy::AlwaysEncrypted,
        priority: DataTypePriority::Regular,
        communication_direction: CommunicationDirection::RegularTwoWay,
        apply_updates_batch_policy: ApplyUpdatesBatchPolicy::Standard,
        unsynced_data_check_on_signout_policy: UnsyncedDataCheckOnSignoutPolicy::None,
        cross_user_sharing_policy: CrossUserSharingPolicy::None,
        local_sync_support_policy: LocalSyncSupportPolicy::Unsupported,
    },
];

/// Every data type, in the order of the enum.
const ALL_DATA_TYPES: [DataType; NUM_DATA_TYPES] = [
    DataType::Unspecified,
    DataType::Bookmarks,
    DataType::Preferences,
    DataType::Passwords,
    DataType::AutofillProfile,
    DataType::Autofill,
    DataType::AutofillWalletCredential,
    DataType::AutofillWalletData,
    DataType::AutofillWalletMetadata,
    DataType::AutofillWalletUsage,
    DataType::Themes,
    DataType::Extensions,
    DataType::SearchEngines,
    DataType::Sessions,
    DataType::Apps,
    DataType::AppSettings,
    DataType::ExtensionSettings,
    DataType::HistoryDeleteDirectives,
    DataType::Dictionary,
    DataType::DeviceInfo,
    DataType::PriorityPreferences,
    DataType::SupervisedUserSettings,
    DataType::AppList,
    DataType::ArcPackage,
    DataType::Printers,
    DataType::ReadingList,
    DataType::UserEvents,
    DataType::UserConsents,
    DataType::SendTabToSelf,
    DataType::SecurityEvents,
    DataType::WifiConfigurations,
    DataType::WebApps,
    DataType::OsPreferences,
    DataType::OsPriorityPreferences,
    DataType::SharingMessage,
    DataType::WorkspaceDesk,
    DataType::History,
    DataType::PrintersAuthorizationServers,
    DataType::ContactInfo,
    DataType::SavedTabGroup,
    DataType::WebauthnCredential,
    DataType::IncomingPasswordSharingInvitation,
    DataType::OutgoingPasswordSharingInvitation,
    DataType::SharedTabGroupData,
    DataType::CollaborationGroup,
    DataType::ProductComparison,
    DataType::Cookies,
    DataType::AutofillValuable,
    DataType::SharedTabGroupAccountData,
    DataType::SharedComment,
    DataType::AccountSetting,
    DataType::AiThread,
    DataType::ContextualTask,
    DataType::AutofillValuableMetadata,
    DataType::Skill,
    DataType::GeminiThread,
    DataType::ThemesIos,
    DataType::ThemesAndroid,
    DataType::EncryptedTabContextContainer,
    DataType::EncryptedTabContextItem,
    DataType::Notebook,
    DataType::Journey,
    DataType::AutofillEntitySuppression,
    DataType::Nigori,
];

fn get_data_type_info(data_type: DataType) -> &'static DataTypeInfo {
    DATA_TYPE_INFO_TABLE
        .iter()
        .find(|info| info.data_type == data_type)
        .unwrap_or(&UNSPECIFIED_INFO)
}

/// Returns the entries of the table whose `pred` is true, as a set.
fn collect_types(pred: impl Fn(&DataTypeInfo) -> bool) -> DataTypeSet {
    DATA_TYPE_INFO_TABLE
        .iter()
        .filter(|info| pred(info))
        .map(|info| info.data_type)
        .collect()
}

/// The bit for a real data type, or `None` for any other value.
fn data_type_bit(data_type: DataType) -> Option<u64> {
    let index = data_type as i32;
    if (FIRST_REAL_DATA_TYPE as i32..=LAST_REAL_DATA_TYPE as i32).contains(&index) {
        Some(1u64 << index)
    } else {
        None
    }
}

/// A set of real data types. The C++ `DataTypeSet` is a `base::EnumSet` over
/// `FIRST_REAL_DATA_TYPE..=LAST_REAL_DATA_TYPE`, and so is this.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct DataTypeSet(u64);

impl DataTypeSet {
    /// The empty set.
    pub const fn new() -> Self {
        Self(0)
    }

    /// The set of the types in `types`, the initializer list in C++.
    pub fn from_types(types: &[DataType]) -> Self {
        types.iter().copied().collect()
    }

    /// `base::EnumSet::FromRange`: every real type from `first` to `last`.
    pub fn from_range(first: DataType, last: DataType) -> Self {
        ALL_DATA_TYPES
            .iter()
            .copied()
            .filter(|t| (first as i32..=last as i32).contains(&(*t as i32)))
            .collect()
    }

    /// `DataTypeSet::All()`: every real data type.
    pub fn all() -> Self {
        Self::from_range(FIRST_REAL_DATA_TYPE, LAST_REAL_DATA_TYPE)
    }

    /// Adds `data_type`. A type that is not real is ignored.
    pub fn put(&mut self, data_type: DataType) {
        if let Some(bit) = data_type_bit(data_type) {
            self.0 |= bit;
        }
    }

    /// Removes `data_type`.
    pub fn remove(&mut self, data_type: DataType) {
        if let Some(bit) = data_type_bit(data_type) {
            self.0 &= !bit;
        }
    }

    /// True if `data_type` is in the set.
    pub fn has(&self, data_type: DataType) -> bool {
        data_type_bit(data_type).is_some_and(|bit| self.0 & bit != 0)
    }

    /// True if every type in `other` is in this set.
    pub fn has_all(&self, other: DataTypeSet) -> bool {
        other.0 & !self.0 == 0
    }

    /// True if the set has no types.
    pub fn empty(&self) -> bool {
        self.0 == 0
    }

    /// The number of types in the set.
    pub fn size(&self) -> usize {
        self.0.count_ones() as usize
    }

    /// The types in both sets.
    pub fn intersection(self, other: DataTypeSet) -> DataTypeSet {
        DataTypeSet(self.0 & other.0)
    }

    /// The types in increasing order of their enum value.
    pub fn iter(self) -> impl Iterator<Item = DataType> {
        ALL_DATA_TYPES.iter().copied().filter(move |t| self.has(*t))
    }
}

impl FromIterator<DataType> for DataTypeSet {
    fn from_iter<I: IntoIterator<Item = DataType>>(iter: I) -> Self {
        let mut set = DataTypeSet::new();
        for data_type in iter {
            set.put(data_type);
        }
        set
    }
}

impl fmt::Debug for DataTypeSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&data_type_set_to_debug_string(*self))
    }
}

impl fmt::Display for DataType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(data_type_to_debug_string(*self))
    }
}

impl fmt::Display for DataTypeSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&data_type_set_to_debug_string(*self))
    }
}

/// Used to mark the type of EntitySpecifics that has no actual data.
pub fn add_default_field_value(data_type: DataType, specifics: &mut EntitySpecifics) {
    match data_type {
        DataType::Bookmarks if !specifics.has_bookmark() => {
            specifics.specifics_variant = Some(Variant::Bookmark(Default::default()));
        }
        DataType::Preferences if !specifics.has_preference() => {
            specifics.specifics_variant = Some(Variant::Preference(Default::default()));
        }
        DataType::Passwords if !specifics.has_password() => {
            specifics.specifics_variant = Some(Variant::Password(Default::default()));
        }
        DataType::AutofillProfile if !specifics.has_autofill_profile() => {
            specifics.specifics_variant = Some(Variant::AutofillProfile(Default::default()));
        }
        DataType::Autofill if !specifics.has_autofill() => {
            specifics.specifics_variant = Some(Variant::Autofill(Default::default()));
        }
        DataType::AutofillWalletCredential if !specifics.has_autofill_wallet_credential() => {
            specifics.specifics_variant =
                Some(Variant::AutofillWalletCredential(Default::default()));
        }
        DataType::AutofillWalletData if !specifics.has_autofill_wallet() => {
            specifics.specifics_variant = Some(Variant::AutofillWallet(Default::default()));
        }
        DataType::AutofillWalletMetadata if !specifics.has_wallet_metadata() => {
            specifics.specifics_variant = Some(Variant::WalletMetadata(Default::default()));
        }
        DataType::AutofillWalletUsage if !specifics.has_autofill_wallet_usage() => {
            specifics.specifics_variant = Some(Variant::AutofillWalletUsage(Default::default()));
        }
        DataType::Themes if !specifics.has_theme() => {
            specifics.specifics_variant = Some(Variant::Theme(Default::default()));
        }
        DataType::EncryptedTabContextContainer
            if !specifics.has_encrypted_tab_context_container() =>
        {
            specifics.specifics_variant =
                Some(Variant::EncryptedTabContextContainer(Default::default()));
        }
        DataType::EncryptedTabContextItem if !specifics.has_encrypted_tab_context_item() => {
            specifics.specifics_variant =
                Some(Variant::EncryptedTabContextItem(Default::default()));
        }
        DataType::ThemesIos if !specifics.has_theme_ios() => {
            specifics.specifics_variant = Some(Variant::ThemeIos(Default::default()));
        }
        DataType::Extensions if !specifics.has_extension() => {
            specifics.specifics_variant = Some(Variant::Extension(Default::default()));
        }
        DataType::SearchEngines if !specifics.has_search_engine() => {
            specifics.specifics_variant = Some(Variant::SearchEngine(Default::default()));
        }
        DataType::Sessions if !specifics.has_session() => {
            specifics.specifics_variant = Some(Variant::Session(Default::default()));
        }
        DataType::Apps if !specifics.has_app() => {
            specifics.specifics_variant = Some(Variant::App(Default::default()));
        }
        DataType::AppSettings if !specifics.has_app_setting() => {
            specifics.specifics_variant = Some(Variant::AppSetting(Default::default()));
        }
        DataType::ExtensionSettings if !specifics.has_extension_setting() => {
            specifics.specifics_variant = Some(Variant::ExtensionSetting(Default::default()));
        }
        DataType::HistoryDeleteDirectives if !specifics.has_history_delete_directive() => {
            specifics.specifics_variant = Some(Variant::HistoryDeleteDirective(Default::default()));
        }
        DataType::Dictionary if !specifics.has_dictionary() => {
            specifics.specifics_variant = Some(Variant::Dictionary(Default::default()));
        }
        DataType::DeviceInfo if !specifics.has_device_info() => {
            specifics.specifics_variant = Some(Variant::DeviceInfo(Default::default()));
        }
        DataType::PriorityPreferences if !specifics.has_priority_preference() => {
            specifics.specifics_variant = Some(Variant::PriorityPreference(Default::default()));
        }
        DataType::SupervisedUserSettings if !specifics.has_managed_user_setting() => {
            specifics.specifics_variant = Some(Variant::ManagedUserSetting(Default::default()));
        }
        DataType::AppList if !specifics.has_app_list() => {
            specifics.specifics_variant = Some(Variant::AppList(Default::default()));
        }
        DataType::ArcPackage if !specifics.has_arc_package() => {
            specifics.specifics_variant = Some(Variant::ArcPackage(Default::default()));
        }
        DataType::Printers if !specifics.has_printer() => {
            specifics.specifics_variant = Some(Variant::Printer(Default::default()));
        }
        DataType::PrintersAuthorizationServers
            if !specifics.has_printers_authorization_server() =>
        {
            specifics.specifics_variant =
                Some(Variant::PrintersAuthorizationServer(Default::default()));
        }
        DataType::ReadingList if !specifics.has_reading_list() => {
            specifics.specifics_variant = Some(Variant::ReadingList(Default::default()));
        }
        DataType::UserEvents if !specifics.has_user_event() => {
            specifics.specifics_variant = Some(Variant::UserEvent(Default::default()));
        }
        DataType::SecurityEvents if !specifics.has_security_event() => {
            specifics.specifics_variant = Some(Variant::SecurityEvent(Default::default()));
        }
        DataType::UserConsents if !specifics.has_user_consent() => {
            specifics.specifics_variant = Some(Variant::UserConsent(Default::default()));
        }
        DataType::SendTabToSelf if !specifics.has_send_tab_to_self() => {
            specifics.specifics_variant = Some(Variant::SendTabToSelf(Default::default()));
        }
        DataType::Nigori if !specifics.has_nigori() => {
            specifics.specifics_variant = Some(Variant::Nigori(Default::default()));
        }
        DataType::WebApps if !specifics.has_web_app() => {
            specifics.specifics_variant = Some(Variant::WebApp(Default::default()));
        }
        DataType::WifiConfigurations if !specifics.has_wifi_configuration() => {
            specifics.specifics_variant = Some(Variant::WifiConfiguration(Default::default()));
        }
        DataType::WorkspaceDesk if !specifics.has_workspace_desk() => {
            specifics.specifics_variant = Some(Variant::WorkspaceDesk(Default::default()));
        }
        DataType::OsPreferences if !specifics.has_os_preference() => {
            specifics.specifics_variant = Some(Variant::OsPreference(Default::default()));
        }
        DataType::OsPriorityPreferences if !specifics.has_os_priority_preference() => {
            specifics.specifics_variant = Some(Variant::OsPriorityPreference(Default::default()));
        }
        DataType::SharingMessage if !specifics.has_sharing_message() => {
            specifics.specifics_variant = Some(Variant::SharingMessage(Default::default()));
        }
        DataType::History if !specifics.has_history() => {
            specifics.specifics_variant = Some(Variant::History(Default::default()));
        }
        DataType::ContactInfo if !specifics.has_contact_info() => {
            specifics.specifics_variant = Some(Variant::ContactInfo(Default::default()));
        }
        DataType::SavedTabGroup if !specifics.has_saved_tab_group() => {
            specifics.specifics_variant = Some(Variant::SavedTabGroup(Default::default()));
        }
        DataType::WebauthnCredential if !specifics.has_webauthn_credential() => {
            specifics.specifics_variant = Some(Variant::WebauthnCredential(Default::default()));
        }
        DataType::IncomingPasswordSharingInvitation
            if !specifics.has_incoming_password_sharing_invitation() =>
        {
            specifics.specifics_variant = Some(Variant::IncomingPasswordSharingInvitation(
                Default::default(),
            ));
        }
        DataType::OutgoingPasswordSharingInvitation
            if !specifics.has_outgoing_password_sharing_invitation() =>
        {
            specifics.specifics_variant = Some(Variant::OutgoingPasswordSharingInvitation(
                Default::default(),
            ));
        }
        DataType::SharedTabGroupData if !specifics.has_shared_tab_group_data() => {
            specifics.specifics_variant = Some(Variant::SharedTabGroupData(Default::default()));
        }
        DataType::CollaborationGroup if !specifics.has_collaboration_group() => {
            specifics.specifics_variant = Some(Variant::CollaborationGroup(Default::default()));
        }
        DataType::ProductComparison if !specifics.has_product_comparison() => {
            specifics.specifics_variant = Some(Variant::ProductComparison(Default::default()));
        }
        DataType::Cookies if !specifics.has_cookie() => {
            specifics.specifics_variant = Some(Variant::Cookie(Default::default()));
        }
        DataType::AutofillValuable if !specifics.has_autofill_valuable() => {
            specifics.specifics_variant = Some(Variant::AutofillValuable(Default::default()));
        }
        DataType::AutofillValuableMetadata if !specifics.has_autofill_valuable_metadata() => {
            specifics.specifics_variant =
                Some(Variant::AutofillValuableMetadata(Default::default()));
        }
        DataType::AccountSetting if !specifics.has_account_setting() => {
            specifics.specifics_variant = Some(Variant::AccountSetting(Default::default()));
        }
        DataType::SharedTabGroupAccountData if !specifics.has_shared_tab_group_account_data() => {
            specifics.specifics_variant =
                Some(Variant::SharedTabGroupAccountData(Default::default()));
        }
        DataType::SharedComment if !specifics.has_shared_comment() => {
            specifics.specifics_variant = Some(Variant::SharedComment(Default::default()));
        }
        DataType::AiThread if !specifics.has_ai_thread() => {
            specifics.specifics_variant = Some(Variant::AiThread(Default::default()));
        }
        DataType::ContextualTask if !specifics.has_contextual_task() => {
            specifics.specifics_variant = Some(Variant::ContextualTask(Default::default()));
        }
        DataType::Skill if !specifics.has_skill() => {
            specifics.specifics_variant = Some(Variant::Skill(Default::default()));
        }
        DataType::GeminiThread if !specifics.has_gemini_thread() => {
            specifics.specifics_variant = Some(Variant::GeminiThread(Default::default()));
        }
        DataType::ThemesAndroid if !specifics.has_theme_android() => {
            specifics.specifics_variant = Some(Variant::ThemeAndroid(Default::default()));
        }
        DataType::Notebook if !specifics.has_notebook() => {
            specifics.specifics_variant = Some(Variant::Notebook(Default::default()));
        }
        DataType::Journey if !specifics.has_journey() => {
            specifics.specifics_variant = Some(Variant::Journey(Default::default()));
        }
        DataType::AutofillEntitySuppression if !specifics.has_autofill_entity_suppression() => {
            specifics.specifics_variant =
                Some(Variant::AutofillEntitySuppression(Default::default()));
        }
        // UNSPECIFIED has no default value. The C++ hits NOTREACHED() for it.
        _ => {}
    }
}

/// The field number of the oneof variant that `specifics` holds, if it holds a
/// variant that has a data type.
fn specifics_field_number_of(specifics: &EntitySpecifics) -> Option<i32> {
    match &specifics.specifics_variant {
        Some(Variant::Bookmark(_)) => Some(32904),
        Some(Variant::Preference(_)) => Some(37702),
        Some(Variant::Password(_)) => Some(45873),
        Some(Variant::AutofillProfile(_)) => Some(63951),
        Some(Variant::Autofill(_)) => Some(31729),
        Some(Variant::AutofillWalletCredential(_)) => Some(1164238),
        Some(Variant::AutofillWallet(_)) => Some(306270),
        Some(Variant::WalletMetadata(_)) => Some(330441),
        Some(Variant::AutofillWalletUsage(_)) => Some(1033580),
        Some(Variant::Theme(_)) => Some(41210),
        Some(Variant::Extension(_)) => Some(48119),
        Some(Variant::SearchEngine(_)) => Some(88610),
        Some(Variant::Session(_)) => Some(50119),
        Some(Variant::App(_)) => Some(48364),
        Some(Variant::AppSetting(_)) => Some(103656),
        Some(Variant::ExtensionSetting(_)) => Some(96159),
        Some(Variant::HistoryDeleteDirective(_)) => Some(150251),
        Some(Variant::Dictionary(_)) => Some(170540),
        Some(Variant::DeviceInfo(_)) => Some(154522),
        Some(Variant::PriorityPreference(_)) => Some(163425),
        Some(Variant::ManagedUserSetting(_)) => Some(186662),
        Some(Variant::AppList(_)) => Some(229170),
        Some(Variant::ArcPackage(_)) => Some(340906),
        Some(Variant::Printer(_)) => Some(410745),
        Some(Variant::ReadingList(_)) => Some(411028),
        Some(Variant::UserEvent(_)) => Some(455206),
        Some(Variant::UserConsent(_)) => Some(556014),
        Some(Variant::SendTabToSelf(_)) => Some(601980),
        Some(Variant::SecurityEvent(_)) => Some(600372),
        Some(Variant::WifiConfiguration(_)) => Some(662827),
        Some(Variant::WebApp(_)) => Some(673225),
        Some(Variant::OsPreference(_)) => Some(702141),
        Some(Variant::OsPriorityPreference(_)) => Some(703915),
        Some(Variant::SharingMessage(_)) => Some(728866),
        Some(Variant::WorkspaceDesk(_)) => Some(874841),
        Some(Variant::History(_)) => Some(963985),
        Some(Variant::PrintersAuthorizationServer(_)) => Some(974304),
        Some(Variant::ContactInfo(_)) => Some(1034378),
        Some(Variant::SavedTabGroup(_)) => Some(1004874),
        Some(Variant::WebauthnCredential(_)) => Some(895275),
        Some(Variant::IncomingPasswordSharingInvitation(_)) => Some(1141935),
        Some(Variant::OutgoingPasswordSharingInvitation(_)) => Some(1142081),
        Some(Variant::SharedTabGroupData(_)) => Some(1239418),
        Some(Variant::CollaborationGroup(_)) => Some(1259076),
        Some(Variant::ProductComparison(_)) => Some(1329438),
        Some(Variant::Cookie(_)) => Some(1281100),
        Some(Variant::AutofillValuable(_)) => Some(1419865),
        Some(Variant::AutofillValuableMetadata(_)) => Some(1520954),
        Some(Variant::SharedTabGroupAccountData(_)) => Some(1429255),
        Some(Variant::SharedComment(_)) => Some(1484017),
        Some(Variant::AccountSetting(_)) => Some(1438954),
        Some(Variant::AiThread(_)) => Some(1517585),
        Some(Variant::ContextualTask(_)) => Some(1518931),
        Some(Variant::Skill(_)) => Some(1564245),
        Some(Variant::GeminiThread(_)) => Some(1569348),
        Some(Variant::EncryptedTabContextContainer(_)) => Some(1656053),
        Some(Variant::EncryptedTabContextItem(_)) => Some(1661069),
        Some(Variant::ThemeIos(_)) => Some(1577986),
        Some(Variant::ThemeAndroid(_)) => Some(1587331),
        Some(Variant::Journey(_)) => Some(1670131),
        Some(Variant::Nigori(_)) => Some(47745),
        Some(Variant::Notebook(_)) => Some(1670544),
        Some(Variant::AutofillEntitySuppression(_)) => Some(1688594),
        _ => None,
    }
}

/// Determines a data type from the field number of its EntitySpecifics field.
/// Returns `Unspecified` if the field number is not recognized.
pub fn get_data_type_from_specifics_field_number(field_number: i32) -> DataType {
    DATA_TYPE_INFO_TABLE
        .iter()
        .find(|info| info.specifics_field_number == field_number)
        .map_or(DataType::Unspecified, |info| info.data_type)
}

/// The field number of the EntitySpecifics field for `data_type`. `None` for a
/// type that is not a protocol type, where the C++ `CHECK`s.
pub fn get_specifics_field_number_from_data_type(data_type: DataType) -> Option<i32> {
    if !protocol_types().has(data_type) {
        return None;
    }
    Some(get_data_type_info(data_type).specifics_field_number)
}

pub mod internal {
    use super::{get_data_type_from_specifics_field_number, is_real_data_type, DataTypeSet};

    /// Adds the data type for `field_number` to `data_types`, if it is real.
    pub fn get_data_type_set_from_specifics_field_number_list_helper(
        data_types: &mut DataTypeSet,
        field_number: i32,
    ) {
        let data_type = get_data_type_from_specifics_field_number(field_number);
        if is_real_data_type(data_type) {
            data_types.put(data_type);
        }
    }
}

/// Builds a set from a list of field numbers. Unknown field numbers are
/// ignored.
pub fn get_data_type_set_from_specifics_field_number_list(
    field_numbers: impl IntoIterator<Item = i32>,
) -> DataTypeSet {
    let mut data_types = DataTypeSet::new();
    for field_number in field_numbers {
        internal::get_data_type_set_from_specifics_field_number_list_helper(
            &mut data_types,
            field_number,
        );
    }
    data_types
}

/// The data type of the field that `specifics` holds, or `Unspecified`.
pub fn get_data_type_from_specifics(specifics: &EntitySpecifics) -> DataType {
    match specifics_field_number_of(specifics) {
        Some(field_number) => get_data_type_from_specifics_field_number(field_number),
        None => DataType::Unspecified,
    }
}

/// The types that have protocol buffer representations: every type except
/// `UNSPECIFIED`.
pub fn protocol_types() -> DataTypeSet {
    collect_types(|info| info.data_type != DataType::Unspecified)
}

/// The normal user-controlled types.
pub fn user_types() -> DataTypeSet {
    DataTypeSet::from_range(FIRST_USER_DATA_TYPE, LAST_USER_DATA_TYPE)
}

/// User types which are not user-controlled, or for which the user controls
/// are outside of sync settings.
pub fn always_preferred_user_types() -> DataTypeSet {
    DataTypeSet::from_types(&[
        DataType::AccountSetting,
        DataType::DeviceInfo,
        DataType::UserConsents,
        DataType::PriorityPreferences,
        DataType::SecurityEvents,
        DataType::SendTabToSelf,
        DataType::SupervisedUserSettings,
        DataType::SharingMessage,
        DataType::Skill,
        DataType::AiThread,
        DataType::GeminiThread,
        DataType::EncryptedTabContextContainer,
        DataType::EncryptedTabContextItem,
        DataType::AutofillEntitySuppression,
    ])
}

/// User types which are always encrypted.
pub fn always_encrypted_user_types() -> DataTypeSet {
    collect_types(|info| info.encryption_policy == EncryptionPolicy::AlwaysEncrypted)
}

/// The subset of `user_types()` that have priority over other types.
pub fn high_priority_user_types() -> DataTypeSet {
    collect_types(|info| info.priority == DataTypePriority::High)
}

/// The subset of `user_types()` that have a lower priority than other types.
pub fn low_priority_user_types() -> DataTypeSet {
    collect_types(|info| info.priority == DataTypePriority::Low)
}

/// The control types, which are always enabled.
pub fn control_types() -> DataTypeSet {
    DataTypeSet::from_types(&[DataType::Nigori])
}

/// Types that may commit data, but never appear in a GetUpdates.
pub fn commit_only_types() -> DataTypeSet {
    collect_types(|info| info.communication_direction == CommunicationDirection::CommitOnly)
}

/// Types for which downloaded updates are applied immediately.
pub fn apply_updates_immediately_types() -> DataTypeSet {
    collect_types(|info| info.apply_updates_batch_policy == ApplyUpdatesBatchPolicy::Immediately)
}

/// Types for which the `collaboration_id` field in SyncEntity is provided.
pub fn shared_types() -> DataTypeSet {
    collect_types(|info| info.cross_user_sharing_policy == CrossUserSharingPolicy::Shared)
}

/// Types that trigger a warning on sign-out when they have unsynced data.
pub fn types_requiring_unsynced_data_check_on_signout() -> DataTypeSet {
    collect_types(|info| {
        info.unsynced_data_check_on_signout_policy == UnsyncedDataCheckOnSignoutPolicy::Required
    })
}

/// User types that can be encrypted: a subset of `user_types()` and a superset
/// of `always_encrypted_user_types()`.
pub fn encryptable_user_types() -> DataTypeSet {
    let user = user_types();
    collect_types(|info| {
        user.has(info.data_type) && info.encryption_policy != EncryptionPolicy::NeverEncrypted
    })
}

/// The types that support local sync.
pub fn local_sync_supported_types() -> DataTypeSet {
    collect_types(|info| info.local_sync_support_policy == LocalSyncSupportPolicy::Supported)
}

/// The name of `data_type`, with application lifetime.
pub fn data_type_to_debug_string(data_type: DataType) -> &'static str {
    get_data_type_info(data_type).debug_string
}

/// The histogram suffix of `data_type`, with application lifetime.
pub fn data_type_to_histogram_suffix(data_type: DataType) -> &'static str {
    get_data_type_info(data_type).histogram_suffix
}

/// The integer that histograms use for `data_type`. The order is not the enum
/// order, and it must match `SyncDataTypes` in enums.xml.
pub fn data_type_histogram_value(data_type: DataType) -> DataTypeForHistograms {
    match data_type {
        DataType::Unspecified => DataTypeForHistograms::Unspecified,
        DataType::Bookmarks => DataTypeForHistograms::Bookmarks,
        DataType::Preferences => DataTypeForHistograms::Preferences,
        DataType::Passwords => DataTypeForHistograms::Passwords,
        DataType::AutofillProfile => DataTypeForHistograms::AutofillProfile,
        DataType::Autofill => DataTypeForHistograms::Autofill,
        DataType::AutofillWalletCredential => DataTypeForHistograms::AutofillWalletCredential,
        DataType::AutofillWalletData => DataTypeForHistograms::AutofillWalletData,
        DataType::AutofillWalletMetadata => DataTypeForHistograms::AutofillWalletMetadata,
        DataType::AutofillWalletUsage => DataTypeForHistograms::AutofillWalletUsage,
        DataType::Themes => DataTypeForHistograms::Themes,
        DataType::EncryptedTabContextContainer => {
            DataTypeForHistograms::EncryptedTabContextContainer
        }
        DataType::EncryptedTabContextItem => DataTypeForHistograms::EncryptedTabContextItem,
        DataType::ThemesIos => DataTypeForHistograms::ThemesIos,
        DataType::Extensions => DataTypeForHistograms::Extensions,
        DataType::SearchEngines => DataTypeForHistograms::SearchEngines,
        DataType::Sessions => DataTypeForHistograms::Sessions,
        DataType::Apps => DataTypeForHistograms::Apps,
        DataType::AppSettings => DataTypeForHistograms::AppSettings,
        DataType::ExtensionSettings => DataTypeForHistograms::ExtensionSettings,
        DataType::HistoryDeleteDirectives => DataTypeForHistograms::HistoryDeleteDirectices,
        DataType::Dictionary => DataTypeForHistograms::Dictionary,
        DataType::DeviceInfo => DataTypeForHistograms::DeviceInfo,
        DataType::PriorityPreferences => DataTypeForHistograms::PriorityPreferences,
        DataType::SupervisedUserSettings => DataTypeForHistograms::SupervisedUserSettings,
        DataType::AppList => DataTypeForHistograms::AppList,
        DataType::ArcPackage => DataTypeForHistograms::ArcPackage,
        DataType::Printers => DataTypeForHistograms::Printers,
        DataType::ReadingList => DataTypeForHistograms::ReadingList,
        DataType::UserEvents => DataTypeForHistograms::UserEvents,
        DataType::UserConsents => DataTypeForHistograms::UserConsents,
        DataType::SendTabToSelf => DataTypeForHistograms::SendTabToSelf,
        DataType::SecurityEvents => DataTypeForHistograms::SecurityEvents,
        DataType::WifiConfigurations => DataTypeForHistograms::WifiConfigurations,
        DataType::WebApps => DataTypeForHistograms::WebApps,
        DataType::OsPreferences => DataTypeForHistograms::OsPreferences,
        DataType::OsPriorityPreferences => DataTypeForHistograms::OsPriorityPreferences,
        DataType::SharingMessage => DataTypeForHistograms::SharingMessage,
        DataType::WorkspaceDesk => DataTypeForHistograms::WorkspaceDesk,
        DataType::History => DataTypeForHistograms::History,
        DataType::PrintersAuthorizationServers => {
            DataTypeForHistograms::PrintersAuthorizationServers
        }
        DataType::ContactInfo => DataTypeForHistograms::ContactInfo,
        DataType::SavedTabGroup => DataTypeForHistograms::SavedTabGroups,
        DataType::WebauthnCredential => DataTypeForHistograms::WebAuthnCredentials,
        DataType::IncomingPasswordSharingInvitation => {
            DataTypeForHistograms::IncomingPasswordSharingInvitations
        }
        DataType::OutgoingPasswordSharingInvitation => {
            DataTypeForHistograms::OutgoingPasswordSharingInvitations
        }
        DataType::SharedTabGroupData => DataTypeForHistograms::SharedTabGroupData,
        DataType::CollaborationGroup => DataTypeForHistograms::CollaborationGroup,
        DataType::ProductComparison => DataTypeForHistograms::ProductComparison,
        DataType::Cookies => DataTypeForHistograms::Cookies,
        DataType::AutofillValuable => DataTypeForHistograms::AutofillValuable,
        DataType::AutofillValuableMetadata => DataTypeForHistograms::AutofillValuableMetadata,
        DataType::AccountSetting => DataTypeForHistograms::AccountSetting,
        DataType::SharedTabGroupAccountData => DataTypeForHistograms::SharedTabGroupAccountData,
        DataType::SharedComment => DataTypeForHistograms::SharedComment,
        DataType::AiThread => DataTypeForHistograms::AIThread,
        DataType::ContextualTask => DataTypeForHistograms::ContextualTask,
        DataType::Nigori => DataTypeForHistograms::Nigori,
        DataType::Skill => DataTypeForHistograms::Skill,
        DataType::GeminiThread => DataTypeForHistograms::GeminiThread,
        DataType::ThemesAndroid => DataTypeForHistograms::ThemesAndroid,
        DataType::Notebook => DataTypeForHistograms::Notebook,
        DataType::Journey => DataTypeForHistograms::Journey,
        DataType::AutofillEntitySuppression => DataTypeForHistograms::AutofillEntitySuppression,
    }
}

/// A positive integer for `data_type` that is stable over time, for
/// persisting.
pub fn data_type_to_stable_identifier(data_type: DataType) -> i32 {
    // Make sure the value is stable and positive.
    data_type_histogram_value(data_type) as i32 + 1
}

/// The data type for `stable_identifier`, or `Unspecified` if none matches.
pub fn get_data_type_from_stable_identifier(stable_identifier: i32) -> DataType {
    if stable_identifier <= 0 {
        return DataType::Unspecified;
    }
    DataTypeSet::all()
        .iter()
        .find(|data_type| data_type_to_stable_identifier(*data_type) == stable_identifier)
        .unwrap_or(DataType::Unspecified)
}

/// The names of `data_types`, separated by ", ".
pub fn data_type_set_to_debug_string(data_types: DataTypeSet) -> String {
    let mut result = String::new();
    for data_type in data_types.iter() {
        if !result.is_empty() {
            result += ", ";
        }
        result += data_type_to_debug_string(data_type);
    }
    result
}

/// A lowercase name for `data_type` that is stable over time, for local
/// persistence.
pub fn data_type_to_stable_lower_case_string(data_type: DataType) -> &'static str {
    get_data_type_info(data_type).stable_lowercase_string
}

/// The root tag of `data_type` in the sync protocol, as `google_chrome_` and
/// the stable lowercase name. `None` where the C++ `CHECK`s.
pub fn data_type_to_protocol_root_tag(data_type: DataType) -> Option<String> {
    if !protocol_types().has(data_type) || !is_real_data_type(data_type) {
        return None;
    }
    let root_tag = data_type_to_stable_lower_case_string(data_type);
    if root_tag.is_empty() {
        return None;
    }
    Some(format!("google_chrome_{root_tag}"))
}

/// True if `data_type` is a real data type.
pub fn is_real_data_type(data_type: DataType) -> bool {
    data_type_bit(data_type).is_some()
}

/// True if `data_type` is an act-once type. Act-once types drop entities after
/// applying them. Drops are deletes that are not synced to other clients.
pub fn is_act_once_data_type(data_type: DataType) -> bool {
    data_type == DataType::HistoryDeleteDirectives
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use chromium_proto::wire::Message;
    use std::collections::BTreeSet;

    #[test]
    fn is_real_data_type_values() {
        assert!(!is_real_data_type(DataType::Unspecified));
        assert!(is_real_data_type(FIRST_REAL_DATA_TYPE));
        assert!(is_real_data_type(LAST_REAL_DATA_TYPE));
        assert!(is_real_data_type(DataType::Bookmarks));
        assert!(is_real_data_type(DataType::Apps));
        assert!(is_real_data_type(DataType::ArcPackage));
        assert!(is_real_data_type(DataType::Printers));
        assert!(is_real_data_type(DataType::PrintersAuthorizationServers));
        assert!(is_real_data_type(DataType::ReadingList));
    }

    // Converts data types to and from specifics field numbers.
    #[test]
    fn data_type_to_from_specifics_field_number() {
        for data_type in protocol_types().iter() {
            let field_number = get_specifics_field_number_from_data_type(data_type);
            assert_eq!(
                Some(data_type),
                field_number.map(get_data_type_from_specifics_field_number)
            );
        }
    }

    #[test]
    fn data_type_of_invalid_specifics_field_number() {
        assert_eq!(
            DataType::Unspecified,
            get_data_type_from_specifics_field_number(0)
        );
    }

    #[test]
    fn data_type_histogram_mapping() {
        let mut histogram_values = BTreeSet::new();
        for data_type in DataTypeSet::all().iter() {
            let histogram_value = data_type_histogram_value(data_type) as i32;
            assert!(
                histogram_values.insert(histogram_value),
                "histogram values must be unique"
            );
            assert!(histogram_value <= DataTypeForHistograms::MAX_VALUE as i32);
        }
    }

    #[test]
    fn get_data_type_from_stable_identifier_round_trips() {
        for data_type in DataTypeSet::all().iter() {
            assert_eq!(
                data_type,
                get_data_type_from_stable_identifier(data_type_to_stable_identifier(data_type))
            );
        }
        assert_eq!(
            DataType::Unspecified,
            get_data_type_from_stable_identifier(0)
        );
        assert_eq!(
            DataType::Unspecified,
            get_data_type_from_stable_identifier(-1)
        );
        assert_eq!(
            DataType::Unspecified,
            get_data_type_from_stable_identifier(9999)
        );
    }

    #[test]
    fn data_type_to_stable_identifier_values() {
        let mut identifiers = BTreeSet::new();
        for data_type in DataTypeSet::all().iter() {
            let stable_identifier = data_type_to_stable_identifier(data_type);
            assert!(stable_identifier > 0);
            assert!(
                identifiers.insert(stable_identifier),
                "identifiers must be unique"
            );
        }
        // Hard code a few example data types, to notice if the identifiers
        // stop being stable.
        assert_eq!(3, data_type_to_stable_identifier(DataType::Bookmarks));
        assert_eq!(7, data_type_to_stable_identifier(DataType::Autofill));
        assert_eq!(52, data_type_to_stable_identifier(DataType::History));
    }

    #[test]
    fn default_field_values() {
        for data_type in protocol_types().iter() {
            let mut specifics = EntitySpecifics::default();
            add_default_field_value(data_type, &mut specifics);
            let encoded = specifics.encode();
            let from_bytes = EntitySpecifics::decode(&encoded).expect("decodes");
            assert_eq!(data_type, get_data_type_from_specifics(&from_bytes));
        }
    }

    #[test]
    fn data_type_to_protocol_root_tag_values() {
        for data_type in protocol_types().iter() {
            let root_tag = data_type_to_protocol_root_tag(data_type);
            if is_real_data_type(data_type) {
                assert!(root_tag
                    .as_deref()
                    .is_some_and(|tag| tag.to_ascii_lowercase().starts_with("google_chrome_")));
            } else {
                assert_eq!(root_tag, None);
            }
        }
    }

    #[test]
    fn data_type_debug_string_is_not_empty() {
        for data_type in DataTypeSet::all().iter() {
            assert!(!data_type_to_debug_string(data_type).is_empty());
        }
    }

    #[test]
    fn data_types_subsets_sanity() {
        // UserTypes and ControlTypes shouldn't overlap.
        assert!(user_types().intersection(control_types()).empty());
        // UserTypes should contain all *UserTypes.
        assert!(user_types().has_all(always_preferred_user_types()));
        assert!(user_types().has_all(always_encrypted_user_types()));
        assert!(user_types().has_all(low_priority_user_types()));
        assert!(user_types().has_all(high_priority_user_types()));
        // Low-prio types and high-prio types shouldn't overlap.
        assert!(low_priority_user_types()
            .intersection(high_priority_user_types())
            .empty());
        // The always-encrypted types should be encryptable.
        assert!(encryptable_user_types().has_all(always_encrypted_user_types()));
        // Commit-only types are meant for consumption on the server, and so
        // should not be encryptable (with a custom passphrase).
        assert!(commit_only_types()
            .intersection(encryptable_user_types())
            .empty());
    }

    #[test]
    fn data_type_set_from_specifics_field_number_list() {
        // Get field numbers corresponding to each data type in protocol_types().
        let field_numbers: Vec<i32> = protocol_types()
            .iter()
            .filter_map(get_specifics_field_number_from_data_type)
            .collect();
        assert_eq!(
            get_data_type_set_from_specifics_field_number_list(field_numbers),
            protocol_types()
        );
    }

    #[test]
    fn local_sync_supported_types_values() {
        assert!(local_sync_supported_types().has(DataType::Bookmarks));
        assert!(local_sync_supported_types().has(DataType::Preferences));
        assert!(local_sync_supported_types().has(DataType::Passwords));
        assert!(!local_sync_supported_types().has(DataType::AccountSetting));
        assert!(!local_sync_supported_types().has(DataType::AppList));
        assert!(!local_sync_supported_types().has(DataType::History));
        assert!(!local_sync_supported_types().has(DataType::ThemesAndroid));
    }
}
