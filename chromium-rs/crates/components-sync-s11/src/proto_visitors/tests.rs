// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use super::*;
use chromium_proto::components::sync::protocol::agile_encryption_keys::{
    AgileSymmetricKey, AgileSymmetricKeySet, AgileSymmetricKey_Aes256GcmKey,
};
use chromium_proto::components::sync::protocol::app_list_specifics::{
    AppListSpecifics, AppListSpecifics_AppListItemType,
};
use chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics;
use chromium_proto::components::sync::protocol::sharing_message_specifics::SharingMessageSpecifics_ChannelConfiguration_ChimeChannelConfiguration;
use chromium_proto::google::protobuf::timestamp::Timestamp;

/// Records each call as (kind, field name). The values are not kept.
#[derive(Default)]
struct Recorder {
    calls: Vec<(&'static str, &'static str)>,
}

impl ProtoFieldVisitor for Recorder {
    fn visit<P: ?Sized, T: ?Sized>(&mut self, _proto: &P, field_name: &'static str, _value: &T) {
        self.calls.push(("visit", field_name));
    }
    fn visit_bytes<P: ?Sized, T: ?Sized>(
        &mut self,
        _proto: &P,
        field_name: &'static str,
        _value: &T,
    ) {
        self.calls.push(("visit_bytes", field_name));
    }
    fn visit_enum<P: ?Sized, T: ?Sized>(
        &mut self,
        _proto: &P,
        field_name: &'static str,
        _value: &T,
    ) {
        self.calls.push(("visit_enum", field_name));
    }
    fn visit_secret<P: ?Sized, T: ?Sized>(
        &mut self,
        _proto: &P,
        field_name: &'static str,
        _value: &T,
    ) {
        self.calls.push(("visit_secret", field_name));
    }
}

fn record<P: VisitProtoFields>(proto: &P) -> Vec<(&'static str, &'static str)> {
    let mut recorder = Recorder::default();
    visit_proto_fields(&mut recorder, proto);
    recorder.calls
}

#[test]
fn agile_symmetric_key_visits_no_field_when_no_key_is_set() {
    // Each member of the oneof is visited only when it is set.
    assert_eq!(record(&AgileSymmetricKey::default()), vec![]);
}

#[test]
fn agile_symmetric_key_set_always_visits_repeated_keys() {
    // `primary_key_id` is visited only when present. `key` is repeated, so it is
    // always visited, even when empty.
    assert_eq!(
        record(&AgileSymmetricKeySet::default()),
        vec![("visit", "key")]
    );
    let set = AgileSymmetricKeySet {
        primary_key_id: Some(0),
        ..Default::default()
    };
    assert_eq!(
        record(&set),
        vec![("visit", "primary_key_id"), ("visit", "key")]
    );
}

#[test]
fn secret_key_is_visited_as_a_secret() {
    let key = AgileSymmetricKey_Aes256GcmKey {
        key: Some(vec![1, 2, 3]),
        ..Default::default()
    };
    assert_eq!(record(&key), vec![("visit_secret", "key")]);
    assert_eq!(record(&AgileSymmetricKey_Aes256GcmKey::default()), vec![]);
}

#[test]
fn enum_and_scalar_fields_keep_declaration_order() {
    // Declared order: item_id, item_type (enum), item_name, parent_id, item_ordinal,
    // item_pin_ordinal, promise_package_id.
    let proto = AppListSpecifics {
        item_id: Some("id".to_string()),
        item_type: Some(AppListSpecifics_AppListItemType::TYPE_FOLDER),
        ..Default::default()
    };
    assert_eq!(
        record(&proto),
        vec![("visit", "item_id"), ("visit_enum", "item_type")]
    );
}

#[test]
fn bytes_field_is_visited_as_bytes() {
    // Declared order: device_token (bytes), channel_type (enum), type_id, representative_target_id.
    let proto = SharingMessageSpecifics_ChannelConfiguration_ChimeChannelConfiguration {
        device_token: Some(vec![0xff]),
        type_id: Some("t".to_string()),
        ..Default::default()
    };
    assert_eq!(
        record(&proto),
        vec![("visit_bytes", "device_token"), ("visit", "type_id")]
    );
}

#[test]
fn timestamp_always_visits_seconds_and_nanos() {
    // Timestamp has no presence: both fields are visited, even when zero.
    assert_eq!(
        record(&Timestamp {
            seconds: 0,
            nanos: 0,
            ..Default::default()
        }),
        vec![("visit", "seconds"), ("visit", "nanos")]
    );
}

#[test]
fn entity_specifics_without_fields_visits_nothing() {
    assert_eq!(record(&EntitySpecifics::default()), vec![]);
}

#[test]
fn data_type_count_matches_the_static_assert() {
    // C++: static_assert(64 == GetNumDataTypes()) in the EntitySpecifics visitor.
    assert_eq!(components_sync_base_2::data_type::get_num_data_types(), 64);
}
