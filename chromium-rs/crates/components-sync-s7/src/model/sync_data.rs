// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/model/sync_data.h` and `.cc`.

use std::sync::Arc;

use chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics;
use chromium_proto::components::sync::protocol::unique_position::UniquePosition as ProtoUniquePosition;
use components_sync_base_2::{
    add_default_field_value, data_type_to_debug_string, get_data_type_from_specifics,
    is_real_data_type, DataType,
};
use components_sync_s1::base::client_tag_hash::ClientTagHash;
use components_sync_s5::proto_value_conversions::{
    entity_specifics_to_value, UniquePositionDebugString,
};
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use third_party_api::Decompressor;

use crate::pretty_json::write_pretty_json;

use crate::base::unique_position::UniquePosition;

/// The data of one sync entity, shared between copies.
#[derive(Debug)]
struct InternalData {
    client_tag_hash: ClientTagHash,
    non_unique_name: String,
    specifics: EntitySpecifics,
}

/// `SyncData`: the data of one entity. An empty value is invalid.
#[derive(Clone, Debug, Default)]
pub struct SyncData {
    ptr: Option<Arc<InternalData>>,
}

/// `SyncDataList`.
pub type SyncDataList = Vec<SyncData>;

/// A decompressor that never succeeds. The debug text of a position that is
/// stored in the gzip form therefore reads `INVALID[]`, because this crate has
/// no zlib.
struct NoDecompressor;

impl Decompressor for NoDecompressor {
    fn decompress(&self, _data: &[u8], _max_size: usize) -> Option<Vec<u8>> {
        None
    }
}

/// The debug text of the unique positions in the specifics.
struct PositionDebugStrings;

impl UniquePositionDebugString for PositionDebugStrings {
    fn to_debug_string(&self, proto: &ProtoUniquePosition) -> String {
        UniquePosition::from_proto(&NoDecompressor, proto).to_debug_string()
    }
}

impl SyncData {
    /// `SyncData::SyncData()`: an invalid value.
    pub fn new() -> Self {
        Self::default()
    }

    /// `SyncData::CreateLocalDelete`: a deletion of the entity with the given
    /// unhashed client tag.
    pub fn create_local_delete(
        primitives: &dyn ObsoletePrimitives,
        client_tag_unhashed: &[u8],
        datatype: DataType,
    ) -> SyncData {
        let mut specifics = EntitySpecifics::default();
        add_default_field_value(datatype, &mut specifics);
        Self::create_local_data(primitives, client_tag_unhashed, "", &specifics)
    }

    /// `SyncData::CreateLocalData`.
    pub fn create_local_data(
        primitives: &dyn ObsoletePrimitives,
        client_tag_unhashed: &[u8],
        non_unique_title: &str,
        specifics: &EntitySpecifics,
    ) -> SyncData {
        let data_type = get_data_type_from_specifics(specifics);
        debug_assert!(is_real_data_type(data_type));
        debug_assert!(!client_tag_unhashed.is_empty());
        SyncData {
            ptr: Some(Arc::new(InternalData {
                client_tag_hash: ClientTagHash::from_unhashed(
                    primitives,
                    data_type,
                    client_tag_unhashed,
                ),
                non_unique_name: non_unique_title.to_string(),
                specifics: specifics.clone(),
            })),
        }
    }

    /// `SyncData::CreateRemoteData`.
    pub fn create_remote_data(
        specifics: EntitySpecifics,
        client_tag_hash: &ClientTagHash,
    ) -> SyncData {
        let data = SyncData {
            ptr: Some(Arc::new(InternalData {
                client_tag_hash: client_tag_hash.clone(),
                non_unique_name: String::new(),
                specifics,
            })),
        };
        debug_assert!(data.get_data_type().is_some_and(is_real_data_type));
        data
    }

    /// `SyncData::IsValid`.
    pub fn is_valid(&self) -> bool {
        self.ptr.is_some()
    }

    /// `SyncData::GetSpecifics`. An invalid value has no specifics: the
    /// result is `None`.
    pub fn get_specifics(&self) -> Option<&EntitySpecifics> {
        self.ptr.as_ref().map(|data| &data.specifics)
    }

    /// `SyncData::GetDataType`. `None` for an invalid value.
    pub fn get_data_type(&self) -> Option<DataType> {
        self.get_specifics().map(get_data_type_from_specifics)
    }

    /// `SyncData::GetClientTagHash`. `None` for an invalid value.
    pub fn get_client_tag_hash(&self) -> Option<ClientTagHash> {
        self.ptr.as_ref().map(|data| data.client_tag_hash.clone())
    }

    /// `SyncData::GetTitle`. `None` for an invalid value.
    pub fn get_title(&self) -> Option<&str> {
        self.ptr.as_ref().map(|data| data.non_unique_name.as_str())
    }

    /// `SyncData::ToString`: the type, the tag hash, the title and the
    /// specifics, pretty-printed.
    pub fn to_string_debug(&self) -> String {
        let Some(data) = self.ptr.as_ref() else {
            return String::from("<Invalid SyncData>");
        };
        let data_type = get_data_type_from_specifics(&data.specifics);
        let value = entity_specifics_to_value(&data.specifics, &PositionDebugStrings);
        let mut specifics = String::new();
        write_pretty_json(&value, 0, &mut specifics);
        // `JSONWriter::WriteWithOptions` ends the pretty-printed text with a line
        // break, and the C++ keeps it.
        specifics.push('\n');
        format!(
            "{{ type: {}, tagHash: {}, title: {}, specifics: {}}}",
            data_type_to_debug_string(data_type),
            String::from_utf8_lossy(data.client_tag_hash.value()),
            data.non_unique_name,
            specifics
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_s1::primitives::{HashState, HmacState};
    use crypto_s1::reference::{digest, Alg};

    const SYNC_TAG: &[u8] = b"3984729834";
    const DATATYPE: DataType = DataType::Preferences;
    const NON_UNIQUE_TITLE: &str = "my preference";

    /// The real SHA-1, for the tag hashes.
    struct ReferencePrimitives;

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
            Box::new(ReferenceSha1 {
                data: self.data.clone(),
            })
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

    #[test]
    fn no_arg_ctor() {
        let data = SyncData::new();
        assert!(!data.is_valid());
    }

    #[test]
    fn create_local_delete() {
        let primitives = ReferencePrimitives;
        let data = SyncData::create_local_delete(&primitives, SYNC_TAG, DATATYPE);
        assert!(data.is_valid());
        assert_eq!(
            Some(ClientTagHash::from_unhashed(
                &primitives,
                DATATYPE,
                SYNC_TAG
            )),
            data.get_client_tag_hash()
        );
        assert_eq!(Some(DATATYPE), data.get_data_type());
    }

    #[test]
    fn create_local_data() {
        let primitives = ReferencePrimitives;
        let specifics = EntitySpecifics {
            specifics_variant: Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::Preference(Default::default())),
            ..Default::default()
        };
        let data = SyncData::create_local_data(&primitives, SYNC_TAG, NON_UNIQUE_TITLE, &specifics);
        assert!(data.is_valid());
        assert_eq!(
            Some(ClientTagHash::from_unhashed(
                &primitives,
                DATATYPE,
                SYNC_TAG
            )),
            data.get_client_tag_hash()
        );
        assert_eq!(Some(DATATYPE), data.get_data_type());
        assert_eq!(Some(NON_UNIQUE_TITLE), data.get_title());
        assert!(data.get_specifics().is_some_and(|s| s.has_preference()));
        assert!(!data.to_string_debug().is_empty());
    }

    #[test]
    fn to_string_debug_ends_the_specifics_with_a_line_break() {
        let primitives = ReferencePrimitives;
        let data = SyncData::create_local_delete(&primitives, SYNC_TAG, DATATYPE);
        // The pretty-printed specifics end with a line break, as the C++ output
        // does, before the closing brace of the text.
        assert!(data.to_string_debug().ends_with("}\n}"));
    }

    #[test]
    fn create_remote_data() {
        let primitives = ReferencePrimitives;
        let specifics = EntitySpecifics {
            specifics_variant: Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::Preference(Default::default())),
            ..Default::default()
        };
        let hash = ClientTagHash::from_unhashed(&primitives, DATATYPE, SYNC_TAG);
        let data = SyncData::create_remote_data(specifics, &hash);
        assert!(data.is_valid());
        assert_eq!(Some(hash), data.get_client_tag_hash());
        assert!(data.get_specifics().is_some_and(|s| s.has_preference()));
        assert!(!data.to_string_debug().is_empty());
    }
}
