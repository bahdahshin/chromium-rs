// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `personal_context_entity_metadata_sync_util.{h,cc}`: suppression and
//! confirmation hashes, and the conversion between hashes and the sync
//! specifics.

use std::collections::{BTreeMap, BTreeSet};

use chromium_base::time::{Time, TimeDelta};

use crate::entity::{AttributeInstance, AttributeType, EntityInstance, EntityType};
use crate::env::Environment;
use crate::proto::{
    AutofillEntitySuppressionSpecifics, Confirmation, EntitySuppressionKey, MetadataEntry,
    Suppression,
};
use crate::sync::{EntityData, EntitySpecifics};

/// Changing this breaks matching against previously synced hashes.
const ENTITY_METADATA_HASH_BIT_LENGTH: u32 = 20;

/// The length of a SHA-256 digest.
const SHA256_SIZE: usize = 32;

/// The SHA-256 hash of the complete raw info of an attribute value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AttributeValueHash([u8; SHA256_SIZE]);

impl AttributeValueHash {
    /// Wraps a digest.
    pub const fn new(digest: [u8; SHA256_SIZE]) -> Self {
        Self(digest)
    }

    /// The digest bytes.
    pub fn value(&self) -> &[u8; SHA256_SIZE] {
        &self.0
    }
}

/// The hash of one suppressed entity, as its 20 leading bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EntitySuppressionHash(u32);

impl EntitySuppressionHash {
    /// Wraps a hash value.
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    /// The hash value.
    pub const fn value(self) -> u32 {
        self.0
    }
}

/// The hash of a confirmed entity, as its 20 leading bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EntityConfirmationHash(u32);

impl EntityConfirmationHash {
    /// Wraps a hash value.
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    /// The hash value.
    pub const fn value(self) -> u32 {
        self.0
    }
}

/// One suppression entry: an entity type and the hashes of attribute values
/// that together identify an entity.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct EntitySuppressionEntry {
    pub entity_type: EntityType,
    pub attribute_hashes: BTreeMap<AttributeType, AttributeValueHash>,
}

/// Builds the suppression entries of `entity`: one for each merge constraint
/// whose attributes all have values.
pub fn get_entity_suppression_entries(
    env: &impl Environment,
    entity: &EntityInstance,
) -> Vec<EntitySuppressionEntry> {
    let mut entries = Vec::new();
    for constraint_set in entity.entity_type().merge_constraints() {
        let all_present = constraint_set
            .iter()
            .all(|attribute_type| entity.attribute(attribute_type).is_some());
        if !all_present {
            continue;
        }
        let attribute_hashes = constraint_set
            .iter()
            .filter_map(|attribute_type| {
                entity
                    .attribute(attribute_type)
                    .map(|attribute| (attribute_type.clone(), hash_attribute_value(env, attribute)))
            })
            .collect();
        entries.push(EntitySuppressionEntry {
            entity_type: entity.entity_type().clone(),
            attribute_hashes,
        });
    }
    entries
}

/// The hash of an entry: the entity type name, then the attribute value hashes
/// in ascending order. Sorting makes the result independent of the order of the
/// attribute types, which follows the schema.
pub fn get_entity_suppression_hash(
    env: &impl Environment,
    entry: &EntitySuppressionEntry,
) -> EntitySuppressionHash {
    let mut value_hashes: Vec<AttributeValueHash> =
        entry.attribute_hashes.values().copied().collect();
    value_hashes.sort();
    let mut chunks: Vec<&[u8]> = Vec::with_capacity(value_hashes.len() + 1);
    chunks.push(entry.entity_type.name_as_string().as_bytes());
    for value_hash in &value_hashes {
        chunks.push(value_hash.value());
    }
    let digest = env.sha256(&chunks);
    EntitySuppressionHash::new(truncate_hash(&digest))
}

/// The hash of a confirmed entity: the entity type name, then each non-empty
/// attribute's name and the hash of its normalized value, sorted by attribute
/// name. Returns `None` if no attribute is non-empty after normalization.
///
/// Normalization folds case and collapses whitespace. Other differences, such as
/// punctuation or diacritics, still change the hash.
pub fn get_entity_confirmation_hash(
    env: &impl Environment,
    entity: &EntityInstance,
) -> Option<EntityConfirmationHash> {
    let mut attributes: Vec<(&str, AttributeValueHash)> =
        Vec::with_capacity(entity.attributes().len());
    for attribute in entity.attributes() {
        let normalized =
            env.fold_case(&env.collapse_whitespace_keep_line_breaks(attribute.complete_raw_info()));
        if normalized.is_empty() {
            continue;
        }
        let normalized_utf8 = utf16_to_utf8(&normalized);
        let value_hash = AttributeValueHash::new(env.sha256(&[normalized_utf8.as_bytes()]));
        attributes.push((attribute.attribute_type().name_as_string(), value_hash));
    }
    if attributes.is_empty() {
        return None;
    }
    attributes.sort_by(|a, b| a.0.cmp(b.0));

    let mut chunks: Vec<&[u8]> = Vec::with_capacity(attributes.len() * 2 + 1);
    chunks.push(entity.entity_type().name_as_string().as_bytes());
    for (attribute_name, value_hash) in &attributes {
        chunks.push(attribute_name.as_bytes());
        chunks.push(value_hash.value());
    }
    let digest = env.sha256(&chunks);
    Some(EntityConfirmationHash::new(truncate_hash(&digest)))
}

/// Returns `base_specifics` with the GUID, the creation time and the suppression
/// hash set. Unknown fields of `base_specifics` are kept.
pub fn create_specifics_from_entity_suppression_hash(
    guid: &str,
    suppression_hash: EntitySuppressionHash,
    creation_time: Time,
    base_specifics: &AutofillEntitySuppressionSpecifics,
) -> AutofillEntitySuppressionSpecifics {
    let mut specifics = base_specifics.clone();
    specifics.guid = Some(guid.to_string());
    specifics.creation_time_windows_epoch_micros =
        Some(time_to_windows_epoch_micros(creation_time));

    // `mutable_suppression()` keeps an existing suppression message and
    // replaces a confirmation.
    let mut suppression = match std::mem::take(&mut specifics.metadata_entry) {
        MetadataEntry::Suppression(suppression) => suppression,
        _ => Suppression::default(),
    };
    suppression.hash = Some(suppression_hash.value());
    specifics.metadata_entry = MetadataEntry::Suppression(suppression);
    specifics.entity_suppression_hash = Some(suppression_hash.value());
    specifics
}

/// `EntityData` for a suppression hash. See
/// [`create_specifics_from_entity_suppression_hash`].
pub fn create_entity_data_from_entity_suppression_hash(
    guid: &str,
    suppression_hash: EntitySuppressionHash,
    creation_time: Time,
    base_specifics: &AutofillEntitySuppressionSpecifics,
) -> EntityData {
    create_entity_data_from_specifics(&create_specifics_from_entity_suppression_hash(
        guid,
        suppression_hash,
        creation_time,
        base_specifics,
    ))
}

/// Returns `base_specifics` with the GUID, the creation time and the
/// confirmation hash set. Unknown fields of `base_specifics` are kept.
pub fn create_specifics_from_entity_confirmation_hash(
    guid: &str,
    confirmation_hash: EntityConfirmationHash,
    creation_time: Time,
    base_specifics: &AutofillEntitySuppressionSpecifics,
) -> AutofillEntitySuppressionSpecifics {
    let mut specifics = base_specifics.clone();
    specifics.guid = Some(guid.to_string());
    specifics.creation_time_windows_epoch_micros =
        Some(time_to_windows_epoch_micros(creation_time));
    let mut confirmation = match std::mem::take(&mut specifics.metadata_entry) {
        MetadataEntry::Confirmation(confirmation) => confirmation,
        _ => Confirmation::default(),
    };
    confirmation.hash = Some(confirmation_hash.value());
    specifics.metadata_entry = MetadataEntry::Confirmation(confirmation);
    specifics
}

/// `EntityData` for a confirmation hash. See
/// [`create_specifics_from_entity_confirmation_hash`].
pub fn create_entity_data_from_entity_confirmation_hash(
    guid: &str,
    confirmation_hash: EntityConfirmationHash,
    creation_time: Time,
    base_specifics: &AutofillEntitySuppressionSpecifics,
) -> EntityData {
    create_entity_data_from_specifics(&create_specifics_from_entity_confirmation_hash(
        guid,
        confirmation_hash,
        creation_time,
        base_specifics,
    ))
}

/// `EntityData` for `specifics`. The name is the GUID.
pub fn create_entity_data_from_specifics(
    specifics: &AutofillEntitySuppressionSpecifics,
) -> EntityData {
    EntityData {
        name: specifics.guid().to_string(),
        specifics: EntitySpecifics {
            autofill_entity_suppression: Some(specifics.clone()),
        },
    }
}

/// Tests whether suppression `specifics` are valid. A suppression is valid if it
/// has a GUID and either a `suppression` hash, a legacy `entity_suppression_hash`,
/// or a complete legacy `entity_suppression_key`.
pub fn are_entity_suppression_specifics_valid(
    env: &impl Environment,
    specifics: &AutofillEntitySuppressionSpecifics,
) -> bool {
    if specifics.guid().is_empty() {
        return false;
    }

    match &specifics.metadata_entry {
        MetadataEntry::Suppression(suppression) => return suppression.hash.is_some(),
        MetadataEntry::Confirmation(_) => return false,
        MetadataEntry::NotSet => {}
    }

    if specifics.entity_suppression_hash.is_some() {
        return true;
    }

    // Legacy records only. Removed once they are no longer supported.
    let Some(key) = &specifics.entity_suppression_key else {
        return false;
    };
    let Some(entity_type) = env.entity_type_from_name(key.entity_type_name()) else {
        return false;
    };
    if key.attributes.is_empty() {
        return false;
    }

    let mut seen_attributes: BTreeSet<AttributeType> = BTreeSet::new();
    for attribute in &key.attributes {
        if attribute.name().is_empty() || attribute.value_hash().len() != SHA256_SIZE {
            return false;
        }
        let Some(attribute_type) = env.attribute_type_from_name(&entity_type, attribute.name())
        else {
            return false;
        };
        if !seen_attributes.insert(attribute_type) {
            return false;
        }
    }

    true
}

/// Tests whether confirmation `specifics` are valid: a GUID and a `confirmation`
/// hash.
pub fn are_entity_confirmation_specifics_valid(
    specifics: &AutofillEntitySuppressionSpecifics,
) -> bool {
    if specifics.guid().is_empty() {
        return false;
    }
    matches!(
        &specifics.metadata_entry,
        MetadataEntry::Confirmation(Confirmation { hash: Some(_), .. })
    )
}

/// Returns a copy of `specifics` with `suppression.hash` and
/// `entity_suppression_hash` set, if `suppression` is not yet set and the
/// specifics can be converted. Returns `None` if no migration is needed. Legacy
/// entries are covered by crbug.com/501036619.
pub fn migrate_legacy_suppression_specifics_if_needed(
    env: &impl Environment,
    specifics: &AutofillEntitySuppressionSpecifics,
) -> Option<AutofillEntitySuppressionSpecifics> {
    if matches!(specifics.metadata_entry, MetadataEntry::Suppression(_)) {
        return None;
    }
    let hash = create_entity_suppression_hash_from_specifics(env, specifics)?;
    let mut migrated = specifics.clone();
    let mut suppression = match std::mem::take(&mut migrated.metadata_entry) {
        MetadataEntry::Suppression(suppression) => suppression,
        _ => Suppression::default(),
    };
    suppression.hash = Some(hash.value());
    migrated.metadata_entry = MetadataEntry::Suppression(suppression);
    migrated.entity_suppression_hash = Some(hash.value());
    Some(migrated)
}

/// Converts valid suppression `specifics` into their hash. Returns `None` if the
/// specifics are invalid, are a confirmation, or have an unknown type.
pub fn create_entity_suppression_hash_from_specifics(
    env: &impl Environment,
    specifics: &AutofillEntitySuppressionSpecifics,
) -> Option<EntitySuppressionHash> {
    if !are_entity_suppression_specifics_valid(env, specifics) {
        return None;
    }

    match &specifics.metadata_entry {
        MetadataEntry::Suppression(suppression) => {
            return suppression.hash.map(EntitySuppressionHash::new);
        }
        MetadataEntry::Confirmation(_) => return None,
        MetadataEntry::NotSet => {}
    }

    if let Some(hash) = specifics.entity_suppression_hash {
        return Some(EntitySuppressionHash::new(hash));
    }

    // Legacy records only. The key was validated above, so these lookups succeed.
    let key = specifics.entity_suppression_key.as_ref()?;
    let entity_type = env.entity_type_from_name(key.entity_type_name())?;
    let mut attribute_hashes = BTreeMap::new();
    for attribute in &key.attributes {
        let attribute_type = env.attribute_type_from_name(&entity_type, attribute.name())?;
        let digest: [u8; SHA256_SIZE] = attribute.value_hash().try_into().ok()?;
        attribute_hashes.insert(attribute_type, AttributeValueHash::new(digest));
    }
    Some(get_entity_suppression_hash(
        env,
        &EntitySuppressionEntry {
            entity_type,
            attribute_hashes,
        },
    ))
}

/// Converts valid confirmation `specifics` into their hash. Returns `None` if
/// the specifics are invalid or not a confirmation.
pub fn create_entity_confirmation_hash_from_specifics(
    specifics: &AutofillEntitySuppressionSpecifics,
) -> Option<EntityConfirmationHash> {
    if !are_entity_confirmation_specifics_valid(specifics) {
        return None;
    }
    let MetadataEntry::Confirmation(confirmation) = &specifics.metadata_entry else {
        return None;
    };
    confirmation.hash.map(EntityConfirmationHash::new)
}

/// Returns a copy of `specifics` with all supported fields cleared, so that only
/// unknown fields remain. Used before caching remote specifics.
// LINT.IfChange(TrimAutofillEntitySuppressionSpecificsDataForCaching)
pub fn trim_autofill_entity_suppression_specifics_data_for_caching(
    specifics: &AutofillEntitySuppressionSpecifics,
) -> AutofillEntitySuppressionSpecifics {
    let mut trimmed = specifics.clone();
    trimmed.guid = None;
    if let Some(key) = trimmed.entity_suppression_key.as_mut() {
        trim_entity_suppression_key(key);
        if key.encoded_len() == 0 {
            trimmed.entity_suppression_key = None;
        }
    }
    trimmed.creation_time_windows_epoch_micros = None;
    trimmed.entity_suppression_hash = None;
    let is_empty = match &mut trimmed.metadata_entry {
        MetadataEntry::NotSet => false,
        MetadataEntry::Suppression(suppression) => {
            suppression.hash = None;
            suppression.encoded_len() == 0
        }
        MetadataEntry::Confirmation(confirmation) => {
            confirmation.hash = None;
            confirmation.encoded_len() == 0
        }
    };
    if is_empty {
        trimmed.metadata_entry = MetadataEntry::NotSet;
    }
    trimmed
}
// LINT.ThenChange(//components/sync/protocol/autofill_entity_suppression_specifics.proto:AutofillEntitySuppressionSpecifics)

// LINT.IfChange(TrimEntitySuppressionKey)
fn trim_entity_suppression_key(key: &mut EntitySuppressionKey) {
    key.entity_type_name = None;
    key.attributes.clear();
}
// LINT.ThenChange(//components/sync/protocol/autofill_entity_suppression_specifics.proto:EntitySuppressionKey)

/// The SHA-256 hash of the complete raw info of an attribute value. The raw
/// info is not normalized.
fn hash_attribute_value(
    env: &impl Environment,
    attribute: &AttributeInstance,
) -> AttributeValueHash {
    let text = utf16_to_utf8(attribute.complete_raw_info());
    AttributeValueHash::new(env.sha256(&[text.as_bytes()]))
}

/// `base::UTF16ToUTF8`: unpaired surrogates become U+FFFD.
fn utf16_to_utf8(text: &[u16]) -> String {
    String::from_utf16_lossy(text)
}

/// The leading 20 bits of a digest, read as a big-endian integer.
fn truncate_hash(digest: &[u8; SHA256_SIZE]) -> u32 {
    let leading = u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]);
    leading >> (32 - ENTITY_METADATA_HASH_BIT_LENGTH)
}

/// `creation_time.ToDeltaSinceWindowsEpoch().InMicroseconds()`.
fn time_to_windows_epoch_micros(time: Time) -> i64 {
    time.since_origin().in_micros()
}

/// Used by the bridge to build the null-time and max-time bounds. Kept here so
/// the conversions live in one place.
pub(crate) fn time_from_windows_epoch_micros(micros: i64) -> Time {
    Time::from_origin(TimeDelta::from_micros(micros))
}

#[cfg(test)]
#[path = "util_tests.rs"]
mod tests;
