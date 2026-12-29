// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/bookmark_update_preprocessing.h` and `.cc`.
//!
//! The functions fill in bookmark fields that legacy clients did not send.

use chromium_base::metrics::Histograms;
use chromium_proto::components::sync::protocol::bookmark_specifics::{
    BookmarkSpecifics, BookmarkSpecifics_Type,
};
use chromium_proto::components::sync::protocol::entity_specifics::{
    EntitySpecifics, EntitySpecifics_SpecificsVariantOneof,
};
use chromium_proto::components::sync::protocol::sync_entity::SyncEntity;
use chromium_proto::components::sync::protocol::unique_position::UniquePosition as ProtoUniquePosition;
use components_sync_base_2::DataType;
use components_sync_s1::base::client_tag_hash::ClientTagHash;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_obsolete_s1::sha1::Sha1;

use crate::base::unique_position::{Suffix, UniquePosition};

/// The name of the histogram of where a bookmark GUID came from.
const GUID_SOURCE_HISTOGRAM: &str = "Sync.BookmarkGUIDSource2";

/// `BookmarkGuidSource`. The values are recorded in the histogram.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BookmarkGuidSource {
    /// The UUID came from the specifics.
    Specifics = 0,
    /// The UUID came from originator_client_item_id and is valid.
    ValidOcii = 1,
    /// The UUID is inferred from originator_client_item_id and
    /// originator_cache_guid.
    ///
    /// The C++ also has the value 2, `kDeprecatedLeftEmpty`, which it never
    /// records, so it is not here.
    Inferred = 3,
    /// The update does not have enough information to infer the UUID. It likely
    /// has a client tag instead of originator information.
    LeftEmptyPossiblyForClientTag = 4,
}

/// `LogGuidSource`.
fn log_guid_source(histograms: &Histograms, source: BookmarkGuidSource) {
    histograms.record(GUID_SOURCE_HISTOGRAM, source as i64);
}

/// The text of an optional proto string, empty when it is not set, as the C++
/// getters return it.
fn text(value: &Option<String>) -> &str {
    value.as_deref().unwrap_or("")
}

/// `base::Uuid::ParseCaseInsensitive` and `ParseLowercase`: the canonical form
/// `8-4-4-4-12` of hexadecimal digits. Upper case is accepted only when
/// `case_insensitive` is set.
fn is_valid_uuid(candidate: &str, case_insensitive: bool) -> bool {
    let bytes = candidate.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    bytes.iter().enumerate().all(|(i, &b)| match i {
        8 | 13 | 18 | 23 => b == b'-',
        _ => {
            b.is_ascii_digit()
                || (b'a'..=b'f').contains(&b)
                || (case_insensitive && (b'A'..=b'F').contains(&b))
        }
    })
}

/// `ComputeUuidFromBytes`: a version 4 UUID from the first 16 bytes.
fn compute_uuid_from_bytes(bytes: &[u8]) -> String {
    debug_assert!(bytes.len() >= 16);
    let byte = |i: usize| bytes.get(i).copied().unwrap_or(0);
    // Set the version to 4, as described in RFC 4122, section 4.4.
    let byte6 = (byte(6) & 0x0f) | 0xf0;
    // Set the two most significant bits of clock_seq_hi_and_reserved.
    let byte8 = (byte(8) & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        byte(0),
        byte(1),
        byte(2),
        byte(3),
        byte(4),
        byte(5),
        byte6,
        byte(7),
        byte8,
        byte(9),
        byte(10),
        byte(11),
        byte(12),
        byte(13),
        byte(14),
        byte(15),
    )
}

/// `GenerateUniquePositionSuffixForBookmark`.
///
/// # Panics
///
/// The C++ CHECKs that the tag hash has [`SUFFIX_LENGTH`] bytes. A SHA-1 digest
/// in base64 always has that length.
fn generate_unique_position_suffix_for_bookmark(
    primitives: &dyn ObsoletePrimitives,
    originator_cache_guid: &str,
    originator_client_item_id: &str,
) -> Suffix {
    let unhashed = format!("{originator_cache_guid}{originator_client_item_id}");
    let hash = ClientTagHash::from_unhashed(primitives, DataType::Bookmarks, unhashed.as_bytes());
    let Ok(suffix) = Suffix::try_from(hash.value()) else {
        panic!("CHECK_EQ(suffix.size(), suffix_str.size()) failed");
    };
    suffix
}

/// `GetUniquePositionFromSyncEntity`.
fn get_unique_position_from_sync_entity(
    primitives: &dyn ObsoletePrimitives,
    update_entity: &SyncEntity,
) -> ProtoUniquePosition {
    if let Some(unique_position) = &update_entity.unique_position {
        return unique_position.clone();
    }
    let suffix = match (
        &update_entity.originator_cache_guid,
        &update_entity.originator_client_item_id,
    ) {
        (Some(cache_guid), Some(client_item_id)) => {
            generate_unique_position_suffix_for_bookmark(primitives, cache_guid, client_item_id)
        }
        _ => UniquePosition::random_suffix(),
    };
    if let Some(position) = update_entity.position_in_parent {
        return UniquePosition::from_int64(position, &suffix).to_proto();
    }
    if update_entity.insert_after_item_id.is_some() {
        return UniquePosition::from_int64(0, &suffix).to_proto();
    }
    // No positioning information. This should be unreachable today. A random
    // position is better than dropping the whole update, if the fields of
    // SyncEntity are removed in the future.
    UniquePosition::initial_position(&suffix).to_proto()
}

/// Runs `f` on the bookmark of `specifics`, as `mutable_bookmark()` does in
/// C++: a missing bookmark is created, and another variant of the oneof is
/// cleared.
fn with_mutable_bookmark<R>(
    specifics: &mut EntitySpecifics,
    f: impl FnOnce(&mut BookmarkSpecifics) -> R,
) -> R {
    let mut bookmark = match specifics.specifics_variant.take() {
        Some(EntitySpecifics_SpecificsVariantOneof::Bookmark(bookmark)) => bookmark,
        _ => BookmarkSpecifics::default(),
    };
    let result = f(&mut bookmark);
    specifics.specifics_variant = Some(EntitySpecifics_SpecificsVariantOneof::Bookmark(bookmark));
    result
}

/// `AdaptUniquePositionForBookmark`. Returns true if the position was set.
pub fn adapt_unique_position_for_bookmark(
    primitives: &dyn ObsoletePrimitives,
    update_entity: &SyncEntity,
    specifics: &mut EntitySpecifics,
) -> bool {
    // Nothing to do if the field is set, or if it is a deletion.
    if specifics.bookmark().unique_position.is_some() || update_entity.deleted == Some(true) {
        return false;
    }
    // Permanent folders do not need positioning information.
    if !text(&update_entity.server_defined_unique_tag).is_empty() {
        return false;
    }
    let position = get_unique_position_from_sync_entity(primitives, update_entity);
    with_mutable_bookmark(specifics, |bookmark| {
        bookmark.unique_position = Some(position);
    });
    true
}

/// `AdaptTypeForBookmark`.
pub fn adapt_type_for_bookmark(update_entity: &SyncEntity, specifics: &mut EntitySpecifics) {
    // Nothing to do if the field is set, or if it is a deletion.
    if specifics.bookmark().r#type.is_some() || update_entity.deleted == Some(true) {
        return;
    }
    // For legacy data prior to M94, infer folderness from the presence of the
    // `url` field, which only URL bookmarks have.
    with_mutable_bookmark(specifics, |bookmark| {
        bookmark.r#type = Some(if bookmark.url.is_some() {
            BookmarkSpecifics_Type::URL
        } else {
            BookmarkSpecifics_Type::FOLDER
        });
    });
}

/// `AdaptTitleForBookmark`.
pub fn adapt_title_for_bookmark(
    update_entity: &SyncEntity,
    specifics: &mut EntitySpecifics,
    specifics_were_encrypted: bool,
) {
    // If encrypted, the name field is never populated for privacy reasons. The
    // title is not needed here, since encryption came after the name moved out
    // of SyncEntity.
    if specifics_were_encrypted || update_entity.deleted == Some(true) {
        return;
    }
    // Legacy clients put the name in the SyncEntity, not in the title field of
    // the BookmarkSpecifics.
    let name = text(&update_entity.name);
    if specifics.bookmark().legacy_canonicalized_title.is_none() && !name.is_empty() {
        with_mutable_bookmark(specifics, |bookmark| {
            bookmark.legacy_canonicalized_title = Some(name.to_string());
        });
    }
}

/// `AdaptGuidForBookmark`.
pub fn adapt_guid_for_bookmark(
    primitives: &dyn ObsoletePrimitives,
    histograms: &Histograms,
    update_entity: &SyncEntity,
    specifics: &mut EntitySpecifics,
) {
    // Tombstones and permanent entities do not have a UUID.
    if update_entity.deleted == Some(true)
        || !text(&update_entity.server_defined_unique_tag).is_empty()
    {
        return;
    }
    // Legacy clients do not populate the guid field, so use the
    // originator_client_item_id if it is a valid UUID. Otherwise leave it empty.
    if specifics.bookmark().guid.is_some() {
        log_guid_source(histograms, BookmarkGuidSource::Specifics);
        return;
    }
    let client_item_id = text(&update_entity.originator_client_item_id);
    if is_valid_uuid(client_item_id, true) {
        // Bookmarks created between M44 and M52 use an upper case UUID as the
        // originator client item ID. It must be lowercased.
        let guid = client_item_id.to_ascii_lowercase();
        with_mutable_bookmark(specifics, |bookmark| bookmark.guid = Some(guid));
        log_guid_source(histograms, BookmarkGuidSource::ValidOcii);
    } else if text(&update_entity.originator_cache_guid).is_empty() && client_item_id.is_empty() {
        // There is no UUID that could be inferred from empty originator information.
        log_guid_source(
            histograms,
            BookmarkGuidSource::LeftEmptyPossiblyForClientTag,
        );
    } else {
        let guid = infer_guid_for_legacy_bookmark(
            primitives,
            text(&update_entity.originator_cache_guid),
            client_item_id,
        );
        with_mutable_bookmark(specifics, |bookmark| bookmark.guid = Some(guid));
        log_guid_source(histograms, BookmarkGuidSource::Inferred);
    }
}

/// `InferGuidForLegacyBookmark`: a UUID from the SHA-1 of the cache GUID and the
/// client item ID.
pub fn infer_guid_for_legacy_bookmark(
    primitives: &dyn ObsoletePrimitives,
    originator_cache_guid: &str,
    originator_client_item_id: &str,
) -> String {
    debug_assert!(!is_valid_uuid(originator_client_item_id, true));
    let unique_tag = format!("{originator_cache_guid}{originator_client_item_id}");
    let hash = Sha1::hash(primitives, unique_tag.as_bytes());
    // The SHA-1 digest has 20 bytes, and 16 of them make the UUID.
    compute_uuid_from_bytes(&hash)
}

#[cfg(test)]
mod tests {
    use chromium_base::token::{Random, SystemRandom};
    use chromium_proto::components::sync::protocol::sync_entity::SyncEntity;
    use crypto_s1::primitives::{HashState, HmacState};
    use crypto_s1::reference::{digest, Alg};
    use third_party_api::Decompressor;

    use super::*;

    /// The real SHA-1, for the GUIDs and suffixes.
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

    /// The positions of these tests are not gzip-compressed.
    struct NoDecompressor;

    impl Decompressor for NoDecompressor {
        fn decompress(&self, _data: &[u8], _max_size: usize) -> Option<Vec<u8>> {
            None
        }
    }

    /// `base::Uuid::GenerateRandomV4().AsLowercaseString()`.
    fn random_uuid() -> String {
        let random = SystemRandom;
        let mut bytes = Vec::new();
        while bytes.len() < 16 {
            bytes.extend_from_slice(&random.next_u64().to_le_bytes());
        }
        compute_uuid_from_bytes(&bytes)
    }

    fn from_proto(proto: &ProtoUniquePosition) -> UniquePosition {
        UniquePosition::from_proto(&NoDecompressor, proto)
    }

    fn bookmark_position(specifics: &EntitySpecifics) -> UniquePosition {
        match &specifics.bookmark().unique_position {
            Some(proto) => from_proto(proto),
            None => UniquePosition::default(),
        }
    }

    #[test]
    fn should_propagate_unique_position_from_specifics() {
        let unique_position = UniquePosition::initial_position(&UniquePosition::random_suffix());
        let mut entity = SyncEntity::default();
        let mut specifics = EntitySpecifics::default();
        with_mutable_bookmark(&mut specifics, |bookmark| {
            bookmark.unique_position = Some(unique_position.to_proto());
        });
        entity.unique_position = Some(unique_position.to_proto());

        let is_preprocessed =
            adapt_unique_position_for_bookmark(&ReferencePrimitives, &entity, &mut specifics);
        assert!(!is_preprocessed);
        assert!(bookmark_position(&specifics).equals(&unique_position));
    }

    #[test]
    fn should_propagate_unique_position_from_sync_entity() {
        let unique_position = UniquePosition::initial_position(&UniquePosition::random_suffix());
        let entity = SyncEntity {
            unique_position: Some(unique_position.to_proto()),
            ..Default::default()
        };
        let mut specifics = EntitySpecifics::default();
        let is_preprocessed =
            adapt_unique_position_for_bookmark(&ReferencePrimitives, &entity, &mut specifics);
        assert!(is_preprocessed);
        assert!(bookmark_position(&specifics).equals(&unique_position));
    }

    #[test]
    fn should_compute_unique_position_from_position_in_parent() {
        let mut entity = SyncEntity {
            originator_cache_guid: Some(random_uuid()),
            originator_client_item_id: Some(String::from("1")),
            position_in_parent: Some(5),
            ..Default::default()
        };
        let mut specifics1 = EntitySpecifics::default();
        assert!(adapt_unique_position_for_bookmark(
            &ReferencePrimitives,
            &entity,
            &mut specifics1
        ));

        let mut specifics2 = EntitySpecifics::default();
        entity.position_in_parent = Some(6);
        assert!(adapt_unique_position_for_bookmark(
            &ReferencePrimitives,
            &entity,
            &mut specifics2
        ));

        let first = bookmark_position(&specifics1);
        let second = bookmark_position(&specifics2);
        assert!(first.is_valid());
        assert!(second.is_valid());
        assert!(first.less_than(&second));
    }

    #[test]
    fn should_compute_unique_position_from_insert_after_item_id() {
        let entity = SyncEntity {
            originator_cache_guid: Some(random_uuid()),
            originator_client_item_id: Some(String::from("1")),
            insert_after_item_id: Some(String::from("ITEM_ID")),
            ..Default::default()
        };
        let mut specifics = EntitySpecifics::default();
        assert!(adapt_unique_position_for_bookmark(
            &ReferencePrimitives,
            &entity,
            &mut specifics
        ));
        assert!(bookmark_position(&specifics).is_valid());
    }

    #[test]
    fn should_fall_back_to_random_unique_position() {
        let entity = SyncEntity::default();
        let mut specifics = EntitySpecifics::default();
        assert!(adapt_unique_position_for_bookmark(
            &ReferencePrimitives,
            &entity,
            &mut specifics
        ));
        assert!(bookmark_position(&specifics).is_valid());
    }

    #[test]
    fn should_propagate_guid_from_specifics() {
        let guid_in_specifics = random_uuid();
        let entity = SyncEntity {
            originator_cache_guid: Some(random_uuid()),
            originator_client_item_id: Some(random_uuid()),
            ..Default::default()
        };
        let mut specifics = EntitySpecifics::default();
        with_mutable_bookmark(&mut specifics, |bookmark| {
            bookmark.guid = Some(guid_in_specifics.clone());
        });

        let histograms = Histograms::default();
        adapt_guid_for_bookmark(&ReferencePrimitives, &histograms, &entity, &mut specifics);
        assert_eq!(
            specifics.bookmark().guid.as_deref(),
            Some(guid_in_specifics.as_str())
        );
        assert_eq!(histograms.count(GUID_SOURCE_HISTOGRAM, 0), 1);
        assert_eq!(histograms.total(GUID_SOURCE_HISTOGRAM), 1);
    }

    #[test]
    fn should_use_originator_client_item_id_as_guid() {
        let client_item_id = random_uuid();
        let entity = SyncEntity {
            originator_cache_guid: Some(random_uuid()),
            originator_client_item_id: Some(client_item_id.clone()),
            ..Default::default()
        };
        let mut specifics = EntitySpecifics::default();
        with_mutable_bookmark(&mut specifics, |_| {});

        let histograms = Histograms::default();
        adapt_guid_for_bookmark(&ReferencePrimitives, &histograms, &entity, &mut specifics);
        assert_eq!(
            specifics.bookmark().guid.as_deref(),
            Some(client_item_id.as_str())
        );
        assert_eq!(histograms.count(GUID_SOURCE_HISTOGRAM, 1), 1);
        assert_eq!(histograms.total(GUID_SOURCE_HISTOGRAM), 1);
    }

    #[test]
    fn should_infer_guid() {
        let entity = SyncEntity {
            originator_cache_guid: Some(random_uuid()),
            originator_client_item_id: Some(String::from("1")),
            ..Default::default()
        };
        let mut specifics = EntitySpecifics::default();
        with_mutable_bookmark(&mut specifics, |_| {});

        let histograms = Histograms::default();
        adapt_guid_for_bookmark(&ReferencePrimitives, &histograms, &entity, &mut specifics);
        let guid = specifics.bookmark().guid.clone().unwrap_or_default();
        assert!(is_valid_uuid(&guid, false));
        assert_eq!(histograms.count(GUID_SOURCE_HISTOGRAM, 3), 1);
        assert_eq!(histograms.total(GUID_SOURCE_HISTOGRAM), 1);
    }

    #[test]
    fn should_not_infer_guid_if_no_originator_information() {
        let entity = SyncEntity::default();
        let mut specifics = EntitySpecifics::default();
        with_mutable_bookmark(&mut specifics, |_| {});

        let histograms = Histograms::default();
        adapt_guid_for_bookmark(&ReferencePrimitives, &histograms, &entity, &mut specifics);
        assert!(specifics.bookmark().guid.is_none());
        assert_eq!(histograms.count(GUID_SOURCE_HISTOGRAM, 4), 1);
        assert_eq!(histograms.total(GUID_SOURCE_HISTOGRAM), 1);
    }

    #[test]
    fn should_infer_deterministic_guid() {
        let primitives = ReferencePrimitives;
        assert_eq!(
            infer_guid_for_legacy_bookmark(&primitives, "cacheguid1", "1"),
            infer_guid_for_legacy_bookmark(&primitives, "cacheguid1", "1")
        );
        assert_eq!(
            infer_guid_for_legacy_bookmark(&primitives, "cacheguid1", "2"),
            infer_guid_for_legacy_bookmark(&primitives, "cacheguid1", "2")
        );
    }

    #[test]
    fn should_infer_distinct_guids() {
        let primitives = ReferencePrimitives;
        assert_ne!(
            infer_guid_for_legacy_bookmark(&primitives, "cacheguid1", "1"),
            infer_guid_for_legacy_bookmark(&primitives, "cacheguid1", "2")
        );
        assert_ne!(
            infer_guid_for_legacy_bookmark(&primitives, "cacheguid1", "1"),
            infer_guid_for_legacy_bookmark(&primitives, "cacheguid2", "1")
        );
    }

    #[test]
    fn should_use_type_in_specifics() {
        let entity = SyncEntity::default();
        let mut specifics = EntitySpecifics::default();
        with_mutable_bookmark(&mut specifics, |bookmark| {
            *bookmark = BookmarkSpecifics {
                r#type: Some(BookmarkSpecifics_Type::FOLDER),
                ..Default::default()
            };
        });
        adapt_type_for_bookmark(&entity, &mut specifics);
        assert_eq!(
            specifics.bookmark().r#type,
            Some(BookmarkSpecifics_Type::FOLDER)
        );

        let url_type = BookmarkSpecifics {
            r#type: Some(BookmarkSpecifics_Type::URL),
            ..Default::default()
        };
        with_mutable_bookmark(&mut specifics, |bookmark| *bookmark = url_type.clone());
        adapt_type_for_bookmark(&entity, &mut specifics);
        assert_eq!(
            specifics.bookmark().r#type,
            Some(BookmarkSpecifics_Type::URL)
        );

        // Even if SyncEntity says otherwise, the specifics prevail.
        let entity = SyncEntity {
            folder: Some(true),
            ..Default::default()
        };
        with_mutable_bookmark(&mut specifics, |bookmark| *bookmark = url_type.clone());
        adapt_type_for_bookmark(&entity, &mut specifics);
        assert_eq!(
            specifics.bookmark().r#type,
            Some(BookmarkSpecifics_Type::URL)
        );
    }

    #[test]
    fn should_infer_type_from_presence_of_url_in_specifics() {
        let entity = SyncEntity::default();
        let mut specifics = EntitySpecifics::default();
        with_mutable_bookmark(&mut specifics, |bookmark| {
            *bookmark = BookmarkSpecifics::default()
        });
        adapt_type_for_bookmark(&entity, &mut specifics);
        assert_eq!(
            specifics.bookmark().r#type,
            Some(BookmarkSpecifics_Type::FOLDER)
        );

        with_mutable_bookmark(&mut specifics, |bookmark| {
            *bookmark = BookmarkSpecifics {
                url: Some(String::from("http://foo.com")),
                ..Default::default()
            };
        });
        adapt_type_for_bookmark(&entity, &mut specifics);
        assert_eq!(
            specifics.bookmark().r#type,
            Some(BookmarkSpecifics_Type::URL)
        );
    }
}
