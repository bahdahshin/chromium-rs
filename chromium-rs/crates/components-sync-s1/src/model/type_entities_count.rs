// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/model/type_entities_count.h`.

use components_sync_base_2::DataType;

/// The number of entities of one data type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TypeEntitiesCount {
    pub data_type: DataType,
    pub entities: i32,
    pub non_tombstone_entities: i32,
}

impl TypeEntitiesCount {
    /// A count for `data_type` with no entities yet.
    pub fn new(data_type: DataType) -> Self {
        Self {
            data_type,
            entities: 0,
            non_tombstone_entities: 0,
        }
    }
}
