// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/leveldb_proto/internal/leveldb_proto_feature_list.h` and
//! `.cc`.

use chromium_base::feature::Feature;

/// `kProtoDBSharedMigration`.
pub static PROTO_DB_SHARED_MIGRATION: Feature = Feature {
    name: "ProtoDBSharedMigration",
    enabled_by_default: true,
};

/// `kLevelDBProtoAsyncWrite`.
pub static LEVEL_DB_PROTO_ASYNC_WRITE: Feature = Feature {
    name: "LevelDBProtoAsyncWrite",
    enabled_by_default: true,
};

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    #[test]
    fn features_are_enabled_by_default() {
        let features = FeatureList::default();
        assert!(features.is_enabled(&PROTO_DB_SHARED_MIGRATION));
        assert!(features.is_enabled(&LEVEL_DB_PROTO_ASYNC_WRITE));
    }
}
