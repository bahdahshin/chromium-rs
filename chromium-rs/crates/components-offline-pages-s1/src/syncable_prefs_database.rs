// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync_preferences/syncable_prefs_database.h` and `.cc`.
//!
//! The constructor's `CHECK`s are asserts, and the panics are documented. The
//! C++ allows the ChromeOS data types only on ChromeOS. Here the Linux rule is
//! [`SyncablePrefMetadata::new`], and [`SyncablePrefMetadata::new_for_platform`]
//! takes whether the build is for ChromeOS.

use components_sync_base_2::DataType;

/// `sync_preferences::PrefSensitivity`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrefSensitivity {
    /// The pref is not sensitive and requires only the preference sync toggle
    /// to be enabled for syncing.
    None,
    /// The pref contains sensitive information and requires history opt-in to
    /// allow syncing.
    SensitiveRequiresHistory,
    /// The pref is exempt from user control and hence, decoupled from any user
    /// toggle. Only supported for priority prefs.
    ExemptFromUserControlWhileSignedIn,
}

/// `sync_preferences::MergeBehavior`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MergeBehavior {
    /// The account value wins. This is the default behavior. Any pref update
    /// is applied to both: the local value as well as the account value.
    None,
    /// For dictionary values, all entries in `account_value` and `local_value`
    /// are merged recursively. In case of a conflict, the entry from
    /// `account_value` wins.
    MergeableDict,
    /// For list values, all entries of `account_value` come first, followed by
    /// all entries in the `local_value`. Any pref update overwrites both.
    MergeableListWithRewriteOnUpdate,
    /// A custom merge logic has been implemented for this pref.
    Custom,
}

/// `sync_preferences::WriteBehavior`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteBehavior {
    /// The pref is written to both: the local value as well as the account
    /// value.
    WriteToBoth,
    /// The pref is only written to the account value. It is written only if
    /// the user is signed in. Else, the pref is not written at all.
    WriteToAccountOnly,
}

/// `sync_preferences::SyncablePrefMetadata`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SyncablePrefMetadata {
    syncable_pref_id: i32,
    data_type: DataType,
    pref_sensitivity: PrefSensitivity,
    merge_behaviour: MergeBehavior,
    write_behavior: WriteBehavior,
}

impl SyncablePrefMetadata {
    /// The constructor for a Linux build.
    ///
    /// # Panics
    ///
    /// Panics if `data_type` is not `Preferences` or `PriorityPreferences`,
    /// or if an exempt pref is not a priority pref. The C++ `CHECK`s on these.
    pub fn new(
        syncable_pref_id: i32,
        data_type: DataType,
        pref_sensitivity: PrefSensitivity,
        merge_behavior: MergeBehavior,
        write_behavior: WriteBehavior,
    ) -> Self {
        Self::new_for_platform(
            syncable_pref_id,
            data_type,
            pref_sensitivity,
            merge_behavior,
            write_behavior,
            false,
        )
    }

    /// The constructor, with whether the build is for ChromeOS. The ChromeOS
    /// data types are allowed only on ChromeOS.
    ///
    /// # Panics
    ///
    /// Panics on the same conditions as [`SyncablePrefMetadata::new`].
    pub fn new_for_platform(
        syncable_pref_id: i32,
        data_type: DataType,
        pref_sensitivity: PrefSensitivity,
        merge_behavior: MergeBehavior,
        write_behavior: WriteBehavior,
        is_chromeos: bool,
    ) -> Self {
        let os_type = matches!(
            data_type,
            DataType::OsPreferences | DataType::OsPriorityPreferences
        );
        assert!(
            data_type == DataType::Preferences
                || data_type == DataType::PriorityPreferences
                || (is_chromeos && os_type),
            "Invalid type {data_type:?} for syncable pref with id={syncable_pref_id}"
        );
        assert!(
            pref_sensitivity != PrefSensitivity::ExemptFromUserControlWhileSignedIn
                || data_type == DataType::PriorityPreferences,
            "Always syncing prefs must be priority prefs."
        );
        Self {
            syncable_pref_id,
            data_type,
            pref_sensitivity,
            merge_behaviour: merge_behavior,
            write_behavior,
        }
    }

    /// The unique ID corresponding to the syncable preference.
    pub fn syncable_pref_id(&self) -> i32 {
        self.syncable_pref_id
    }

    /// The data type of the pref.
    pub fn data_type(&self) -> DataType {
        self.data_type
    }

    /// The sensitivity of the pref. It decides whether the pref requires
    /// history opt-in.
    pub fn pref_sensitivity(&self) -> PrefSensitivity {
        self.pref_sensitivity
    }

    /// Whether the pref requires history opt-in to be synced.
    pub fn is_history_opt_in_required(&self) -> bool {
        self.pref_sensitivity() == PrefSensitivity::SensitiveRequiresHistory
    }

    /// The merge behavior of the pref.
    pub fn merge_behavior(&self) -> MergeBehavior {
        self.merge_behaviour
    }

    /// The write behavior of the pref.
    pub fn write_behavior(&self) -> WriteBehavior {
        self.write_behavior
    }
}

/// `sync_preferences::SyncablePrefsDatabase`: the allowlist of syncable prefs.
pub trait SyncablePrefsDatabase {
    /// The metadata of the pref, or `None` if `pref_name` is not syncable.
    fn get_syncable_pref_metadata(&self, pref_name: &str) -> Option<&SyncablePrefMetadata>;

    /// Whether `pref_name` is part of the allowlist of syncable preferences.
    fn is_preference_syncable(&self, pref_name: &str) -> bool {
        self.get_syncable_pref_metadata(pref_name).is_some()
    }

    /// Whether `pref_name` is a mergeable syncable preference.
    ///
    /// # Panics
    ///
    /// Panics if `pref_name` is not syncable. The C++ `CHECK`s on this.
    fn is_preference_mergeable(&self, pref_name: &str) -> bool {
        let metadata = self.get_syncable_pref_metadata(pref_name);
        assert!(metadata.is_some(), "pref {pref_name} is not syncable");
        metadata.is_some_and(|m| m.merge_behavior() != MergeBehavior::None)
    }

    /// Whether `pref_name` is part of the allowlist of preferences that are
    /// always synced, irrespective of the preference sync user toggle.
    ///
    /// # Panics
    ///
    /// Panics if `pref_name` is not syncable. The C++ `CHECK`s on this.
    fn is_preference_always_syncing(&self, pref_name: &str) -> bool {
        let metadata = self.get_syncable_pref_metadata(pref_name);
        assert!(metadata.is_some(), "pref {pref_name} is not syncable");
        metadata.is_some_and(|m| {
            m.pref_sensitivity() == PrefSensitivity::ExemptFromUserControlWhileSignedIn
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Db(SyncablePrefMetadata);

    impl SyncablePrefsDatabase for Db {
        fn get_syncable_pref_metadata(&self, pref_name: &str) -> Option<&SyncablePrefMetadata> {
            (pref_name == "pref.a").then_some(&self.0)
        }
    }

    #[test]
    fn metadata_accessors() {
        let metadata = SyncablePrefMetadata::new(
            7,
            DataType::Preferences,
            PrefSensitivity::SensitiveRequiresHistory,
            MergeBehavior::MergeableDict,
            WriteBehavior::WriteToAccountOnly,
        );
        assert_eq!(metadata.syncable_pref_id(), 7);
        assert_eq!(metadata.data_type(), DataType::Preferences);
        assert!(metadata.is_history_opt_in_required());
        assert_eq!(metadata.merge_behavior(), MergeBehavior::MergeableDict);
        assert_eq!(metadata.write_behavior(), WriteBehavior::WriteToAccountOnly);
    }

    #[test]
    fn database_queries() {
        let db = Db(SyncablePrefMetadata::new(
            1,
            DataType::PriorityPreferences,
            PrefSensitivity::ExemptFromUserControlWhileSignedIn,
            MergeBehavior::None,
            WriteBehavior::WriteToBoth,
        ));
        assert!(db.is_preference_syncable("pref.a"));
        assert!(!db.is_preference_syncable("pref.b"));
        assert!(!db.is_preference_mergeable("pref.a"));
        assert!(db.is_preference_always_syncing("pref.a"));
    }

    #[test]
    #[should_panic]
    fn exempt_pref_must_be_priority() {
        let _ = SyncablePrefMetadata::new(
            1,
            DataType::Preferences,
            PrefSensitivity::ExemptFromUserControlWhileSignedIn,
            MergeBehavior::None,
            WriteBehavior::WriteToBoth,
        );
    }

    #[test]
    #[should_panic]
    fn os_types_are_refused_on_linux() {
        let _ = SyncablePrefMetadata::new(
            1,
            DataType::OsPreferences,
            PrefSensitivity::None,
            MergeBehavior::None,
            WriteBehavior::WriteToBoth,
        );
    }
}
