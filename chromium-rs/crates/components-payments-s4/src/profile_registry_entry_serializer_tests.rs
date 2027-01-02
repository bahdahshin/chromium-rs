// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `profile_registry_entry_serializer`.

use chromium_proto::wire::Message;

use super::*;
use crate::colocation_proto::Any;

fn make_entry() -> ChromeProfileRegistryEntry {
    let mut entry = ChromeProfileRegistryEntry::default();
    entry.gaia_id = "obfuscated-gaia-id".to_string();
    entry.profile_dir = "Profile 1".to_string();
    entry.bundle_id = "com.google.Chrome.canary".to_string();
    entry.mach_service_name =
        "com.google.Chrome.canary.local-actuation.3f1a9c6e5d2b4a7f8e9d0c1b2a3f4e5d6c7b8a9f0e1d2c3b4a5f6e7d8c9b0a1f"
            .to_string();
    entry.client_id = "client-id-1".to_string();
    entry
}

#[test]
fn round_trip_preserves_every_field() {
    let entry = make_entry();
    let serialized = serialize_profile_registry_entry_as_any(&entry);
    let parsed = parse_profile_registry_entry_from_any(&serialized).expect("parses");
    assert_eq!(parsed.gaia_id, entry.gaia_id);
    assert_eq!(parsed.profile_dir, entry.profile_dir);
    assert_eq!(parsed.bundle_id, entry.bundle_id);
    assert_eq!(parsed.mach_service_name, entry.mach_service_name);
    assert_eq!(parsed.client_id, entry.client_id);
}

#[test]
fn any_carries_the_expected_type_url() {
    let serialized = serialize_profile_registry_entry_as_any(&make_entry());
    let any = Any::decode(&serialized).expect("valid Any");
    // Literal string: external readers match this exact type_url.
    assert_eq!(
        any.type_url,
        "type.googleapis.com/browser_actuator.ChromeProfileRegistryEntry"
    );
}

#[test]
fn rejects_bytes_that_are_not_an_any() {
    let garbage = b"\xff\xff\xff not a protobuf";
    assert!(parse_profile_registry_entry_from_any(garbage).is_none());
}

#[test]
fn rejects_any_with_foreign_type_url() {
    let mut any = Any::default();
    any.type_url = "type.googleapis.com/browser_actuator.ChromeColocationProof".to_string();
    any.value = make_entry().encode();
    assert!(parse_profile_registry_entry_from_any(&any.encode()).is_none());
}

#[test]
fn rejects_any_whose_value_does_not_parse() {
    let mut any = Any::default();
    any.type_url = "type.googleapis.com/browser_actuator.ChromeProfileRegistryEntry".to_string();
    // A length-delimited field whose declared length runs past the end.
    any.value = vec![0x0a, 0x7f];
    assert!(parse_profile_registry_entry_from_any(&any.encode()).is_none());
}

#[test]
fn preserves_unknown_fields_for_forward_compat() {
    // Simulate an entry written by a newer Chrome that added field 15: append a
    // string field with tag (15 << 3 | 2) to a serialized entry.
    let mut value = make_entry().encode();
    let extra = b"future";
    value.push((15 << 3) | 2);
    value.push(extra.len() as u8);
    value.extend_from_slice(extra);

    let mut any = Any::default();
    any.type_url = "type.googleapis.com/browser_actuator.ChromeProfileRegistryEntry".to_string();
    any.value = value.clone();

    let parsed = parse_profile_registry_entry_from_any(&any.encode()).expect("parses");
    assert_eq!(parsed.profile_dir, "Profile 1");
    // Re-serializing preserves unknown fields from newer writers.
    assert_eq!(parsed.encode(), value);
}
