// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/model/sync_change.h` and `.cc`.

use std::fmt::{self, Write};

use components_sync_s1::base::deletion_origin::Location;
use components_sync_s7::model::sync_data::SyncData;

/// `SyncChange::SyncChangeType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncChangeType {
    ActionAdd,
    ActionUpdate,
    ActionDelete,
}

/// `SyncChange`: one change that a sync processor gets from the syncable
/// service.
#[derive(Clone, Debug)]
pub struct SyncChange {
    location: Location,
    change_type: SyncChangeType,
    sync_data: SyncData,
}

/// `SyncChangeList`.
pub type SyncChangeList = Vec<SyncChange>;

impl SyncChange {
    /// `SyncChange::ChangeTypeToString`.
    pub fn change_type_to_string(change_type: SyncChangeType) -> &'static str {
        match change_type {
            SyncChangeType::ActionAdd => "ACTION_ADD",
            SyncChangeType::ActionUpdate => "ACTION_UPDATE",
            SyncChangeType::ActionDelete => "ACTION_DELETE",
        }
    }

    /// `SyncChange::SyncChange`. The C++ DCHECKs that the data is valid and
    /// has a client tag hash, so the same checks are debug assertions here.
    pub fn new(from_here: Location, change_type: SyncChangeType, sync_data: SyncData) -> Self {
        debug_assert!(sync_data.is_valid());
        debug_assert!(sync_data
            .get_client_tag_hash()
            .is_some_and(|hash| !hash.value().is_empty()));
        Self {
            location: from_here,
            change_type,
            sync_data,
        }
    }

    /// `change_type()`.
    pub fn change_type(&self) -> SyncChangeType {
        self.change_type
    }

    /// `sync_data()`.
    pub fn sync_data(&self) -> &SyncData {
        &self.sync_data
    }

    /// `location()`.
    pub fn location(&self) -> Location {
        self.location
    }

    /// `SyncChange::ToString`. The location is written as `file:line`, since
    /// the Rust `Location` has no function name.
    pub fn to_string_debug(&self) -> String {
        format!(
            "{{ {}:{}, changeType: {}, syncData: {}}}",
            self.location.file_name,
            self.location.line_number,
            Self::change_type_to_string(self.change_type),
            self.sync_data.to_string_debug()
        )
    }
}

/// `PrintTo`: writes the text of [`SyncChange::to_string_debug`].
pub fn print_to(sync_change: &SyncChange, os: &mut dyn Write) -> fmt::Result {
    os.write_str(&sync_change.to_string_debug())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::components::sync::protocol::entity_specifics::{
        EntitySpecifics, EntitySpecifics_SpecificsVariantOneof,
    };
    use chromium_proto::components::sync::protocol::preference_specifics::PreferenceSpecifics;
    use components_sync_base_2::data_type::DataType;
    use components_sync_s1::base::client_tag_hash::ClientTagHash;
    use crypto_obsolete_s1::primitives::ObsoletePrimitives;
    use crypto_s1::primitives::{HashState, HmacState};
    use crypto_s1::reference::{digest, Alg};

    /// The primitives of the tests. Only SHA-1 is used, and it is the real one.
    struct ReferencePrimitives;

    /// A SHA-1 in progress, which collects its input.
    #[derive(Clone)]
    struct ReferenceSha1 {
        data: Vec<u8>,
    }

    impl HashState for ReferenceSha1 {
        fn update(&mut self, data: &[u8]) {
            self.data.extend_from_slice(data);
        }
        fn finish(&mut self) -> Vec<u8> {
            digest(Alg::Sha1, &self.data)
        }
        fn digest_size(&self) -> usize {
            20
        }
        fn clone_state(&self) -> Box<dyn HashState> {
            Box::new(self.clone())
        }
    }

    impl ObsoletePrimitives for ReferencePrimitives {
        fn sha1_start(&self) -> Box<dyn HashState> {
            Box::new(ReferenceSha1 { data: Vec::new() })
        }
        fn md5_start(&self) -> Box<dyn HashState> {
            panic!("MD5 is not used by these tests")
        }
        fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
            panic!("HMAC is not used by these tests")
        }
    }

    /// The specifics of a preference, named `name`.
    fn preference_specifics(name: &str) -> EntitySpecifics {
        EntitySpecifics {
            specifics_variant: Some(EntitySpecifics_SpecificsVariantOneof::Preference(
                PreferenceSpecifics {
                    name: Some(name.to_owned()),
                    ..PreferenceSpecifics::default()
                },
            )),
            ..EntitySpecifics::default()
        }
    }

    /// The location of the call, as `FROM_HERE`.
    fn here() -> Location {
        Location {
            file_name: file!(),
            line_number: line!() as i32,
        }
    }

    fn unused_hash() -> ClientTagHash {
        ClientTagHash::from_hashed(b"unused".to_vec())
    }

    #[test]
    fn local_delete() {
        let primitives = ReferencePrimitives;
        let change_type = SyncChangeType::ActionDelete;
        let tag = "client_tag";
        let e = SyncChange::new(
            here(),
            change_type,
            SyncData::create_local_delete(&primitives, tag.as_bytes(), DataType::Preferences),
        );
        assert_eq!(change_type, e.change_type());
        assert_eq!(
            ClientTagHash::from_unhashed(&primitives, DataType::Preferences, tag.as_bytes()),
            e.sync_data().get_client_tag_hash().unwrap_or_default()
        );
        assert_eq!(Some(DataType::Preferences), e.sync_data().get_data_type());
    }

    #[test]
    fn local_update() {
        let primitives = ReferencePrimitives;
        let change_type = SyncChangeType::ActionUpdate;
        let specifics = preference_specifics("test");
        let tag = "client_tag";
        let title = "client_title";
        let e = SyncChange::new(
            here(),
            change_type,
            SyncData::create_local_data(&primitives, tag.as_bytes(), title, &specifics),
        );
        assert_eq!(change_type, e.change_type());
        assert_eq!(
            ClientTagHash::from_unhashed(&primitives, DataType::Preferences, tag.as_bytes()),
            e.sync_data().get_client_tag_hash().unwrap_or_default()
        );
        assert_eq!(Some(title), e.sync_data().get_title());
        assert_eq!(Some(DataType::Preferences), e.sync_data().get_data_type());
        assert_eq!(Some(&specifics), e.sync_data().get_specifics());
    }

    #[test]
    fn local_add() {
        let primitives = ReferencePrimitives;
        let change_type = SyncChangeType::ActionAdd;
        let specifics = preference_specifics("test");
        let tag = "client_tag";
        let title = "client_title";
        let e = SyncChange::new(
            here(),
            change_type,
            SyncData::create_local_data(&primitives, tag.as_bytes(), title, &specifics),
        );
        assert_eq!(change_type, e.change_type());
        assert_eq!(
            ClientTagHash::from_unhashed(&primitives, DataType::Preferences, tag.as_bytes()),
            e.sync_data().get_client_tag_hash().unwrap_or_default()
        );
        assert_eq!(Some(title), e.sync_data().get_title());
        assert_eq!(Some(DataType::Preferences), e.sync_data().get_data_type());
        assert_eq!(Some(&specifics), e.sync_data().get_specifics());
    }

    #[test]
    fn syncer_changes() {
        let update_specifics = preference_specifics("update");
        let add_specifics = preference_specifics("add");
        let delete_specifics = preference_specifics("add");
        let change_list: SyncChangeList = vec![
            SyncChange::new(
                here(),
                SyncChangeType::ActionUpdate,
                SyncData::create_remote_data(update_specifics.clone(), &unused_hash()),
            ),
            SyncChange::new(
                here(),
                SyncChangeType::ActionAdd,
                SyncData::create_remote_data(add_specifics.clone(), &unused_hash()),
            ),
            SyncChange::new(
                here(),
                SyncChangeType::ActionDelete,
                SyncData::create_remote_data(delete_specifics.clone(), &unused_hash()),
            ),
        ];
        assert_eq!(3, change_list.len());

        // Verify update.
        let e = &change_list[0];
        assert_eq!(SyncChangeType::ActionUpdate, e.change_type());
        assert_eq!(Some(DataType::Preferences), e.sync_data().get_data_type());
        assert_eq!(Some(&update_specifics), e.sync_data().get_specifics());

        // Verify add.
        let e = &change_list[1];
        assert_eq!(SyncChangeType::ActionAdd, e.change_type());
        assert_eq!(Some(DataType::Preferences), e.sync_data().get_data_type());
        assert_eq!(Some(&add_specifics), e.sync_data().get_specifics());

        // Verify delete.
        let e = &change_list[2];
        assert_eq!(SyncChangeType::ActionDelete, e.change_type());
        assert_eq!(Some(DataType::Preferences), e.sync_data().get_data_type());
        assert_eq!(Some(&delete_specifics), e.sync_data().get_specifics());
    }

    #[test]
    fn move_is_copy() {
        let primitives = ReferencePrimitives;
        let tag = "client_tag";
        let title = "client_title";
        let pref_name = "test_name";
        let change_type = SyncChangeType::ActionUpdate;
        let specifics = preference_specifics(pref_name);
        let original = SyncChange::new(
            here(),
            change_type,
            SyncData::create_local_data(&primitives, tag.as_bytes(), title, &specifics),
        );
        // A move in C++ is a copy in Rust, so the original stays usable.
        let other = original.clone();
        assert_eq!(change_type, other.change_type());
        assert_eq!(
            ClientTagHash::from_unhashed(&primitives, DataType::Preferences, tag.as_bytes()),
            other.sync_data().get_client_tag_hash().unwrap_or_default()
        );
        assert_eq!(
            Some(DataType::Preferences),
            other.sync_data().get_data_type()
        );
        assert_eq!(
            Some(pref_name),
            other
                .sync_data()
                .get_specifics()
                .map(|s| s.preference().name())
        );
        // The original instance remains valid and unmodified.
        assert_eq!(change_type, original.change_type());
        assert_eq!(
            ClientTagHash::from_unhashed(&primitives, DataType::Preferences, tag.as_bytes()),
            original
                .sync_data()
                .get_client_tag_hash()
                .unwrap_or_default()
        );
        assert_eq!(
            Some(DataType::Preferences),
            original.sync_data().get_data_type()
        );
        assert_eq!(
            Some(pref_name),
            original
                .sync_data()
                .get_specifics()
                .map(|s| s.preference().name())
        );
    }
}
