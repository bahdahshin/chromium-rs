// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/translate/core/browser/ranker_model.h` and `.cc`.

use chromium_base::time::{Time, TimeDelta};
use chromium_proto::wire::Message;

use crate::translate_ranker_proto::RankerModelProto;

/// `translate::RankerModel`: a ranker model, with the proto that it holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RankerModel {
    proto: RankerModelProto,
}

impl RankerModel {
    /// A new model with an empty proto.
    pub fn new() -> Self {
        Self::default()
    }

    /// `RankerModel::FromString`: a new model read from `data`. Returns `None`
    /// if the data does not parse.
    pub fn from_string(data: &[u8]) -> Option<Self> {
        let proto = RankerModelProto::decode(data).ok()?;
        Some(Self { proto })
    }

    /// The underlying ranker model proto.
    pub fn proto(&self) -> &RankerModelProto {
        &self.proto
    }

    /// The underlying ranker model proto, for writing.
    pub fn mutable_proto(&mut self) -> &mut RankerModelProto {
        &mut self.proto
    }

    /// Returns true if this model has expired. A model whose age is unknown is
    /// expired. A model with no cache duration, or a duration of zero, never
    /// expires.
    pub fn is_expired(&self) -> bool {
        let Some(metadata) = self.proto.metadata.as_ref() else {
            return true;
        };

        // If the age of the model cannot be determined, presume it to be expired.
        let Some(last_modified_sec) = metadata.last_modified_sec else {
            return true;
        };

        // If the model has no set cache duration, then it never expires.
        let cache_duration_sec = metadata.cache_duration_sec.unwrap_or(0);
        if cache_duration_sec == 0 {
            return false;
        }

        // Otherwise, a model is expired if its age exceeds the cache duration.
        // The seconds count from the origin of `base::Time`, which is 1601.
        let last_modified = Time::default() + TimeDelta::from_secs(last_modified_sec);
        let age = crate::wall_clock_now() - last_modified;
        age > TimeDelta::from_secs(cache_duration_sec)
    }

    /// The source URL of the model, or the empty string if it is not set.
    pub fn get_source_url(&self) -> &str {
        self.proto
            .metadata
            .as_ref()
            .map_or("", |metadata| metadata.source())
    }

    /// `SerializeAsString()`: a serialization of this model.
    pub fn serialize_as_string(&self) -> Vec<u8> {
        self.proto.encode()
    }
}
