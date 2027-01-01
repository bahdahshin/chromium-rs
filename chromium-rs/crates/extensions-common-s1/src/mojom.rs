// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The types of `extensions/common/mojom/` that the ported files use.
//!
//! No crate has these generated types, so they are written here with the
//! fields that the ported code reads. `SerializationFormat` is from
//! `message_port.mojom`, and `EventFilteringInfo` from `event_dispatcher.mojom`.
//! The `url` field of `EventFilteringInfo` is not here, because no ported code
//! reads it.

/// `extensions::mojom::SerializationFormat`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SerializationFormat {
    /// Serialized using the structured clone algorithm.
    StructuredClone,
    /// Serialized using JSON.
    Json,
}

/// `extensions::mojom::EventFilteringInfo`, without its `url` field.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EventFilteringInfo {
    /// `string? service_type`.
    pub service_type: Option<String>,
    /// `int32? instance_id`.
    pub instance_id: Option<i32>,
    /// `string? window_type`.
    pub window_type: Option<String>,
    /// `bool? window_exposed_by_default`.
    pub window_exposed_by_default: Option<bool>,
}
