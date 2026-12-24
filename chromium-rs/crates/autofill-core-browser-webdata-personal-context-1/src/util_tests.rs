// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of personal_context_entity_metadata_sync_util_unittest.cc. The tests
//! that compare a literal SHA-256 digest are not ported (see the crate docs).

use std::collections::BTreeMap;

use crate::entity::AttributeType;
use crate::env::Environment;
use crate::proto::{
    AutofillEntitySuppressionSpecifics, Confirmation, EntitySuppressionKey,
    EntitySuppressionKeyAttribute, MetadataEntry, Suppression,
};
use crate::test_support::{
    attribute_type, entity_type, passport_entity, time_micros, vehicle_entity, FakeEnv,
};
use crate::util::*;

fn hash(env: &FakeEnv, text: &str) -> AttributeValueHash {
    AttributeValueHash::new(env.sha256(&[text.as_bytes()]))
}

fn test_hash(fill: u8) -> AttributeValueHash {
    AttributeValueHash::new([fill; 32])
}

const TEST_HASH: EntitySuppressionHash = EntitySuppressionHash::new(0x12345);
const TEST_CONFIRMATION_HASH: EntityConfirmationHash = EntityConfirmationHash::new(0x6789A);

fn create_test_passport_entry() -> EntitySuppressionEntry {
    EntitySuppressionEntry {
        entity_type: entity_type("passport").expect("the test schema has passports"),
        attribute_hashes: BTreeMap::from([(
            attribute_type("passport", "passport_number"),
            test_hash(0x01),
        )]),
    }
}

/// Builds a legacy `entity_suppression_key` for the passport entry above.
fn create_legacy_test_passport_specifics() -> AutofillEntitySuppressionSpecifics {
    let entry = create_test_passport_entry();
    let attributes = entry
        .attribute_hashes
        .iter()
        .map(
            |(attribute_type, value_hash)| EntitySuppressionKeyAttribute {
                name: Some(attribute_type.name_as_string().to_string()),
                value_hash: Some(value_hash.value().to_vec()),
                unknown_fields: Vec::new(),
            },
        )
        .collect();
    AutofillEntitySuppressionSpecifics {
        guid: Some("test-guid-1234".to_string()),
        entity_suppression_key: Some(EntitySuppressionKey {
            entity_type_name: Some(entry.entity_type.name_as_string().to_string()),
            attributes,
            unknown_fields: Vec::new(),
        }),
        ..Default::default()
    }
}

/// A field with an unknown number (1000), holding the string `name`. Used to
/// check that unknown fields are kept.
fn unknown_field(name: &str) -> Vec<u8> {
    // Tag for field 1000, wire type 2, then the length and the bytes.
    let mut bytes = vec![0xC2, 0x3E, name.len() as u8];
    bytes.extend_from_slice(name.as_bytes());
    bytes
}

#[test]
fn single_constraint_with_non_empty_attributes() {
    let env = FakeEnv::default();
    let passport = passport_entity(None, Some("P123456"), None, None, None);

    assert_eq!(
        get_entity_suppression_entries(&env, &passport),
        vec![EntitySuppressionEntry {
            entity_type: passport.entity_type().clone(),
            attribute_hashes: BTreeMap::from([(
                attribute_type("passport", "passport_number"),
                hash(&env, "P123456"),
            )]),
        }]
    );
}

#[test]
fn multiple_constraints_with_non_empty_attributes() {
    let env = FakeEnv::default();
    let vehicle = vehicle_entity(Some("ABC-123"), Some("1HGCR2F83HA000000"));

    let entries = get_entity_suppression_entries(&env, &vehicle);
    assert_eq!(entries.len(), 2);
    assert!(entries.contains(&EntitySuppressionEntry {
        entity_type: vehicle.entity_type().clone(),
        attribute_hashes: BTreeMap::from([(
            attribute_type("vehicle", "vehicle_plate_number"),
            hash(&env, "ABC-123"),
        )]),
    }));
    assert!(entries.contains(&EntitySuppressionEntry {
        entity_type: vehicle.entity_type().clone(),
        attribute_hashes: BTreeMap::from([(
            attribute_type("vehicle", "vehicle_vin"),
            hash(&env, "1HGCR2F83HA000000"),
        )]),
    }));
}

#[test]
fn constraint_with_empty_attributes_skipped() {
    let env = FakeEnv::default();
    let vehicle = vehicle_entity(Some("ABC-123"), None);

    assert_eq!(
        get_entity_suppression_entries(&env, &vehicle),
        vec![EntitySuppressionEntry {
            entity_type: vehicle.entity_type().clone(),
            attribute_hashes: BTreeMap::from([(
                attribute_type("vehicle", "vehicle_plate_number"),
                hash(&env, "ABC-123"),
            )]),
        }]
    );
}

#[test]
fn all_constraints_empty_returns_empty() {
    let env = FakeEnv::default();
    let passport = passport_entity(None, None, None, None, None);

    assert!(get_entity_suppression_entries(&env, &passport).is_empty());
}

#[test]
fn equality() {
    let env = FakeEnv::default();
    let passport_type = entity_type("passport").expect("the test schema has passports");
    let license_type = entity_type("drivers_license").expect("the test schema has licenses");
    let entry =
        |entity_type: &crate::entity::EntityType, name: &str, text: &str| EntitySuppressionEntry {
            entity_type: entity_type.clone(),
            attribute_hashes: BTreeMap::from([(AttributeType::new(name), hash(&env, text))]),
        };
    let passport_a = entry(&passport_type, "passport_number", "A");
    let passport_a_duplicate = entry(&passport_type, "passport_number", "A");
    let passport_b = entry(&passport_type, "passport_number", "B");
    let drivers_license_a = entry(&license_type, "drivers_license_number", "A");

    assert_eq!(passport_a, passport_a_duplicate);
    assert_ne!(passport_a, passport_b);
    assert_ne!(passport_a, drivers_license_a);
}

#[test]
fn suppression_hash_is_independent_of_attribute_order() {
    // Not a port of a C++ test. It checks the property that the C++ test
    // GetEntitySuppressionHash_MultipleAttributes checks through literal values.
    let env = FakeEnv::default();
    let passport_type = entity_type("passport").expect("the test schema has passports");
    let name = AttributeType::new("passport_name");
    let number = AttributeType::new("passport_number");
    let jane_doe = hash(&env, "Jane Doe");
    let p123456 = hash(&env, "P123456");
    let passport = EntitySuppressionEntry {
        entity_type: passport_type.clone(),
        attribute_hashes: BTreeMap::from([(name.clone(), jane_doe), (number.clone(), p123456)]),
    };
    let swapped = EntitySuppressionEntry {
        entity_type: passport_type,
        attribute_hashes: BTreeMap::from([(name, p123456), (number, jane_doe)]),
    };

    assert_eq!(
        get_entity_suppression_hash(&env, &passport),
        get_entity_suppression_hash(&env, &swapped)
    );
}

#[test]
fn confirmation_hash_skips_empty_and_whitespace_only_attributes() {
    let env = FakeEnv::default();
    let passport = passport_entity(Some("Jane Doe"), Some("P123456"), None, None, None);
    let passport_with_empty_attributes = passport_entity(
        Some("Jane Doe"),
        Some("P123456"),
        Some(""),
        Some(""),
        Some("   "),
    );

    assert!(get_entity_confirmation_hash(&env, &passport).is_some());
    assert_eq!(
        get_entity_confirmation_hash(&env, &passport),
        get_entity_confirmation_hash(&env, &passport_with_empty_attributes)
    );
}

#[test]
fn confirmation_hash_all_attributes_empty_or_whitespace_returns_none() {
    let env = FakeEnv::default();
    let passport = passport_entity(Some(""), Some("   "), Some("\t\n"), None, None);

    assert_eq!(get_entity_confirmation_hash(&env, &passport), None);
}

#[test]
fn confirmation_hash_normalizes_case_and_whitespace_only() {
    let env = FakeEnv::default();
    let base = passport_entity(Some("Jane Doe"), Some("P123456"), None, None, None);
    let case_and_whitespace =
        passport_entity(Some("  JANE   DOE\t"), Some(" p123456 "), None, None, None);
    let diacritic = passport_entity(Some("Jané Doe"), Some("P123456"), None, None, None);
    let punctuation = passport_entity(Some("Jane Doe"), Some("P-123456"), None, None, None);
    let missing_space = passport_entity(Some("JaneDoe"), Some("P123456"), None, None, None);

    let base_hash = get_entity_confirmation_hash(&env, &base);
    assert_eq!(
        base_hash,
        get_entity_confirmation_hash(&env, &case_and_whitespace)
    );
    assert_ne!(base_hash, get_entity_confirmation_hash(&env, &diacritic));
    assert_ne!(base_hash, get_entity_confirmation_hash(&env, &punctuation));
    assert_ne!(
        base_hash,
        get_entity_confirmation_hash(&env, &missing_space)
    );
}

#[test]
fn confirmation_hash_distinguishes_attribute_types_and_values() {
    let env = FakeEnv::default();
    let passport = passport_entity(Some("Jane Doe"), Some("P123456"), None, None, None);
    let swapped = passport_entity(Some("P123456"), Some("Jane Doe"), None, None, None);
    let with_country = passport_entity(
        Some("Jane Doe"),
        Some("P123456"),
        Some("Sweden"),
        None,
        None,
    );

    let hash = get_entity_confirmation_hash(&env, &passport);
    assert_ne!(hash, get_entity_confirmation_hash(&env, &swapped));
    assert_ne!(hash, get_entity_confirmation_hash(&env, &with_country));
}

#[test]
fn round_trip_conversion() {
    let env = FakeEnv::default();
    let creation_time = time_micros(1_234_567_890);

    let specifics = create_specifics_from_entity_suppression_hash(
        "test-guid-1234",
        TEST_HASH,
        creation_time,
        &AutofillEntitySuppressionSpecifics::default(),
    );
    let converted_hash = create_entity_suppression_hash_from_specifics(&env, &specifics);

    assert_eq!(specifics.guid(), "test-guid-1234");
    assert_eq!(
        specifics.creation_time_windows_epoch_micros,
        Some(1_234_567_890)
    );
    assert_eq!(
        specifics.metadata_entry,
        MetadataEntry::Suppression(Suppression {
            hash: Some(TEST_HASH.value()),
            unknown_fields: Vec::new(),
        })
    );
    assert_eq!(specifics.entity_suppression_hash, Some(TEST_HASH.value()));
    assert_eq!(specifics.entity_suppression_key, None);
    assert!(are_entity_suppression_specifics_valid(&env, &specifics));
    assert_eq!(converted_hash, Some(TEST_HASH));
}

#[test]
fn suppression_submessage_without_legacy_hash() {
    let env = FakeEnv::default();
    let specifics = AutofillEntitySuppressionSpecifics {
        guid: Some("test-guid-1234".to_string()),
        metadata_entry: MetadataEntry::Suppression(Suppression {
            hash: Some(TEST_HASH.value()),
            unknown_fields: Vec::new(),
        }),
        ..Default::default()
    };

    assert!(are_entity_suppression_specifics_valid(&env, &specifics));
    assert_eq!(
        create_entity_suppression_hash_from_specifics(&env, &specifics),
        Some(TEST_HASH)
    );
}

#[test]
fn legacy_entity_suppression_hash_without_suppression_submessage() {
    let env = FakeEnv::default();
    let specifics = AutofillEntitySuppressionSpecifics {
        guid: Some("test-guid-1234".to_string()),
        entity_suppression_hash: Some(TEST_HASH.value()),
        ..Default::default()
    };

    assert!(are_entity_suppression_specifics_valid(&env, &specifics));
    assert_eq!(
        create_entity_suppression_hash_from_specifics(&env, &specifics),
        Some(TEST_HASH)
    );
}

#[test]
fn migrate_legacy_suppression_specifics_if_needed_populates_suppression() {
    let env = FakeEnv::default();
    let specifics = AutofillEntitySuppressionSpecifics {
        guid: Some("test-guid-1234".to_string()),
        entity_suppression_hash: Some(TEST_HASH.value()),
        ..Default::default()
    };

    let migrated = migrate_legacy_suppression_specifics_if_needed(&env, &specifics);
    let Some(migrated) = migrated else {
        panic!("expected a migrated record");
    };
    assert_eq!(
        migrated.metadata_entry,
        MetadataEntry::Suppression(Suppression {
            hash: Some(TEST_HASH.value()),
            unknown_fields: Vec::new(),
        })
    );
    assert_eq!(migrated.entity_suppression_hash, Some(TEST_HASH.value()));
    assert_eq!(
        migrate_legacy_suppression_specifics_if_needed(&env, &migrated),
        None
    );
}

#[test]
fn invalid_specifics_empty_suppression_submessage() {
    let env = FakeEnv::default();
    let specifics = AutofillEntitySuppressionSpecifics {
        guid: Some("test-guid-1234".to_string()),
        metadata_entry: MetadataEntry::Suppression(Suppression::default()),
        ..Default::default()
    };

    assert!(!are_entity_suppression_specifics_valid(&env, &specifics));
}

#[test]
fn confirmation_round_trip_conversion() {
    let env = FakeEnv::default();
    let creation_time = time_micros(1_234_567_890);

    let specifics = create_specifics_from_entity_confirmation_hash(
        "test-guid-1234",
        TEST_CONFIRMATION_HASH,
        creation_time,
        &AutofillEntitySuppressionSpecifics::default(),
    );

    assert_eq!(specifics.guid(), "test-guid-1234");
    assert_eq!(
        specifics.creation_time_windows_epoch_micros,
        Some(1_234_567_890)
    );
    assert_eq!(
        specifics.metadata_entry,
        MetadataEntry::Confirmation(Confirmation {
            hash: Some(TEST_CONFIRMATION_HASH.value()),
            unknown_fields: Vec::new(),
        })
    );
    assert_eq!(specifics.entity_suppression_hash, None);
    assert_eq!(specifics.entity_suppression_key, None);
    assert!(are_entity_confirmation_specifics_valid(&specifics));
    assert!(!are_entity_suppression_specifics_valid(&env, &specifics));
    assert_eq!(
        create_entity_confirmation_hash_from_specifics(&specifics),
        Some(TEST_CONFIRMATION_HASH)
    );
    assert_eq!(
        create_entity_suppression_hash_from_specifics(&env, &specifics),
        None
    );
    assert_eq!(
        migrate_legacy_suppression_specifics_if_needed(&env, &specifics),
        None
    );
}

#[test]
fn invalid_specifics_empty_confirmation_submessage() {
    let specifics = AutofillEntitySuppressionSpecifics {
        guid: Some("test-guid-1234".to_string()),
        metadata_entry: MetadataEntry::Confirmation(Confirmation::default()),
        ..Default::default()
    };

    assert!(!are_entity_confirmation_specifics_valid(&specifics));
}

#[test]
fn create_entity_data_from_entity_confirmation_hash_sets_fields() {
    let entity_data = create_entity_data_from_entity_confirmation_hash(
        "test-guid-1234",
        TEST_CONFIRMATION_HASH,
        time_micros(1_000_000),
        &AutofillEntitySuppressionSpecifics::default(),
    );

    assert_eq!(entity_data.name, "test-guid-1234");
    let Some(specifics) = &entity_data.specifics.autofill_entity_suppression else {
        panic!("expected suppression specifics");
    };
    assert_eq!(specifics.guid(), "test-guid-1234");
    assert_eq!(
        specifics.metadata_entry,
        MetadataEntry::Confirmation(Confirmation {
            hash: Some(TEST_CONFIRMATION_HASH.value()),
            unknown_fields: Vec::new(),
        })
    );
}

#[test]
fn create_specifics_from_entity_suppression_hash_merges_base_specifics() {
    let key_unknown = unknown_field("unknown_key_field");
    let base_specifics = AutofillEntitySuppressionSpecifics {
        unknown_fields: unknown_field("unknown_field"),
        entity_suppression_key: Some(EntitySuppressionKey {
            unknown_fields: key_unknown.clone(),
            ..Default::default()
        }),
        ..Default::default()
    };

    let specifics = create_specifics_from_entity_suppression_hash(
        "test-guid-1234",
        TEST_HASH,
        time_micros(1_000_000),
        &base_specifics,
    );

    assert_eq!(specifics.guid(), "test-guid-1234");
    assert_eq!(specifics.unknown_fields, unknown_field("unknown_field"));
    assert_eq!(
        specifics
            .entity_suppression_key
            .as_ref()
            .map(|key| key.unknown_fields.clone()),
        Some(key_unknown)
    );
}

#[test]
fn create_entity_data_sets_name_and_specifics() {
    let specifics = create_specifics_from_entity_suppression_hash(
        "test-guid-1234",
        TEST_HASH,
        time_micros(1_000_000),
        &AutofillEntitySuppressionSpecifics::default(),
    );

    let entity_data = create_entity_data_from_specifics(&specifics);

    assert_eq!(entity_data.name, "test-guid-1234");
    let Some(stored) = &entity_data.specifics.autofill_entity_suppression else {
        panic!("expected suppression specifics");
    };
    assert_eq!(stored.guid(), "test-guid-1234");
}

#[test]
fn create_entity_data_from_entity_suppression_hash_sets_fields() {
    let entity_data = create_entity_data_from_entity_suppression_hash(
        "test-guid-1234",
        TEST_HASH,
        time_micros(1_000_000),
        &AutofillEntitySuppressionSpecifics::default(),
    );

    assert_eq!(entity_data.name, "test-guid-1234");
    let Some(stored) = &entity_data.specifics.autofill_entity_suppression else {
        panic!("expected suppression specifics");
    };
    assert_eq!(stored.guid(), "test-guid-1234");
}

#[test]
fn invalid_specifics_empty_guid() {
    let env = FakeEnv::default();
    let specifics = create_specifics_from_entity_suppression_hash(
        "",
        TEST_HASH,
        time_micros(1_000_000),
        &AutofillEntitySuppressionSpecifics::default(),
    );

    assert!(!are_entity_suppression_specifics_valid(&env, &specifics));
}

#[test]
fn invalid_specifics_missing_key() {
    let env = FakeEnv::default();
    let specifics = AutofillEntitySuppressionSpecifics {
        guid: Some("test-guid-1234".to_string()),
        ..Default::default()
    };

    assert!(!are_entity_suppression_specifics_valid(&env, &specifics));
}

#[test]
fn trim_autofill_entity_suppression_specifics_data_for_caching_keeps_unknown_fields() {
    let suppression = create_specifics_from_entity_suppression_hash(
        "test-guid-1234",
        TEST_HASH,
        time_micros(1_000_000),
        &AutofillEntitySuppressionSpecifics::default(),
    );
    assert_eq!(
        trim_autofill_entity_suppression_specifics_data_for_caching(&suppression).encoded_len(),
        0
    );

    let mut confirmation = create_specifics_from_entity_confirmation_hash(
        "test-guid-1234",
        TEST_CONFIRMATION_HASH,
        time_micros(1_000_000),
        &AutofillEntitySuppressionSpecifics::default(),
    );
    assert_eq!(
        trim_autofill_entity_suppression_specifics_data_for_caching(&confirmation).encoded_len(),
        0
    );

    confirmation.metadata_entry = MetadataEntry::Confirmation(Confirmation {
        hash: Some(TEST_CONFIRMATION_HASH.value()),
        unknown_fields: unknown_field("unknown_confirmation_field"),
    });
    let trimmed = trim_autofill_entity_suppression_specifics_data_for_caching(&confirmation);
    assert_eq!(
        trimmed.metadata_entry,
        MetadataEntry::Confirmation(Confirmation {
            hash: None,
            unknown_fields: unknown_field("unknown_confirmation_field"),
        })
    );
}

#[test]
fn legacy_entity_suppression_key_conversion_and_migration() {
    let env = FakeEnv::default();
    let specifics = create_legacy_test_passport_specifics();
    let expected_hash = get_entity_suppression_hash(&env, &create_test_passport_entry());

    assert_eq!(specifics.metadata_entry, MetadataEntry::NotSet);
    assert_eq!(specifics.entity_suppression_hash, None);
    assert!(are_entity_suppression_specifics_valid(&env, &specifics));
    assert_eq!(
        create_entity_suppression_hash_from_specifics(&env, &specifics),
        Some(expected_hash)
    );

    let migrated = migrate_legacy_suppression_specifics_if_needed(&env, &specifics);
    let Some(migrated) = migrated else {
        panic!("expected a migrated record");
    };
    assert_eq!(
        migrated.metadata_entry,
        MetadataEntry::Suppression(Suppression {
            hash: Some(expected_hash.value()),
            unknown_fields: Vec::new(),
        })
    );
    assert_eq!(
        migrated.entity_suppression_hash,
        Some(expected_hash.value())
    );
    assert_eq!(
        migrated.entity_suppression_key,
        specifics.entity_suppression_key
    );
    assert_eq!(
        migrate_legacy_suppression_specifics_if_needed(&env, &migrated),
        None
    );
}

#[test]
fn invalid_specifics_unknown_entity_type() {
    let env = FakeEnv::default();
    let mut specifics = create_legacy_test_passport_specifics();
    if let Some(key) = specifics.entity_suppression_key.as_mut() {
        key.entity_type_name = Some("unknown_entity_type".to_string());
    }

    assert!(!are_entity_suppression_specifics_valid(&env, &specifics));
}

#[test]
fn invalid_specifics_unknown_attribute_type() {
    let env = FakeEnv::default();
    let mut specifics = create_legacy_test_passport_specifics();
    if let Some(attribute) = specifics
        .entity_suppression_key
        .as_mut()
        .and_then(|key| key.attributes.first_mut())
    {
        attribute.name = Some("unknown_attribute".to_string());
    }

    assert!(!are_entity_suppression_specifics_valid(&env, &specifics));
}

#[test]
fn invalid_specifics_invalid_hash_size() {
    let env = FakeEnv::default();
    let mut specifics = create_legacy_test_passport_specifics();
    if let Some(attribute) = specifics
        .entity_suppression_key
        .as_mut()
        .and_then(|key| key.attributes.first_mut())
    {
        attribute.value_hash = Some(b"short_hash".to_vec());
    }

    assert!(!are_entity_suppression_specifics_valid(&env, &specifics));
}

#[test]
fn invalid_specifics_duplicate_attributes() {
    let env = FakeEnv::default();
    let mut specifics = create_legacy_test_passport_specifics();
    if let Some(key) = specifics.entity_suppression_key.as_mut() {
        let first = key.attributes.first().cloned().unwrap_or_default();
        key.attributes.push(first);
    }

    assert!(!are_entity_suppression_specifics_valid(&env, &specifics));
}

#[test]
fn invalid_specifics_empty_attributes() {
    let env = FakeEnv::default();
    let specifics = AutofillEntitySuppressionSpecifics {
        guid: Some("test-guid-1234".to_string()),
        entity_suppression_key: Some(EntitySuppressionKey {
            entity_type_name: Some("passport".to_string()),
            ..Default::default()
        }),
        ..Default::default()
    };

    assert!(!are_entity_suppression_specifics_valid(&env, &specifics));
}

#[test]
fn suppression_hash_keeps_20_bits() {
    // The hash of a suppression is the leading 20 bits of its digest.
    let env = FakeEnv::default();
    let value = get_entity_suppression_hash(&env, &create_test_passport_entry()).value();
    assert!(value < (1 << 20));
}
