// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the test `UniquePositionToValue` of
//! `components/sync/protocol/proto_value_conversions_unittest.cc`.
//!
//! It is an integration test of this crate, and not a test of
//! `components-sync-s5`, because it needs `UniquePosition::to_debug_string`,
//! which is ported here, and `components-sync-s5` cannot depend on this crate.

use chromium_base::value::Value;
use chromium_proto::components::sync::protocol::sync_entity::SyncEntity;
use chromium_proto::components::sync::protocol::unique_position::UniquePosition as ProtoUniquePosition;
use components_sync_s5::proto_value_conversions::{
    sync_entity_to_value, ProtoValueConversionOptions, UniquePositionDebugString,
};
use components_sync_s7::base::unique_position::UniquePosition;
use third_party_api::Decompressor;

/// The test sets only `custom_compressed_v1`, which is not decompressed, so
/// the decompressor is never called.
struct NoDecompressor;

impl Decompressor for NoDecompressor {
    fn decompress(&self, _data: &[u8], _max_size: usize) -> Option<Vec<u8>> {
        None
    }
}

/// `UniquePosition::FromProto(proto).ToDebugString()`, as the C++ converter
/// calls it.
struct PositionDebugStrings;

impl UniquePositionDebugString for PositionDebugStrings {
    fn to_debug_string(&self, proto: &ProtoUniquePosition) -> String {
        UniquePosition::from_proto(&NoDecompressor, proto).to_debug_string()
    }
}

#[test]
fn unique_position_to_value_test() {
    let entity = SyncEntity {
        unique_position: Some(ProtoUniquePosition {
            custom_compressed_v1: Some(b"test".to_vec()),
            ..Default::default()
        }),
        ..Default::default()
    };

    // The C++ test computes its expected value with the same calls that the
    // converter makes, so the expected value is not written down by hand.
    let expected = match &entity.unique_position {
        Some(proto) => UniquePosition::from_proto(&NoDecompressor, proto).to_debug_string(),
        None => panic!("the test sets a unique position"),
    };

    let options = ProtoValueConversionOptions {
        include_specifics: false,
        ..Default::default()
    };
    let Value::Dict(dict) = sync_entity_to_value(&entity, options, &PositionDebugStrings) else {
        panic!("a sync entity converts to a dictionary");
    };
    assert_eq!(
        dict.get("unique_position").and_then(Value::as_str),
        Some(expected.as_str())
    );
}
