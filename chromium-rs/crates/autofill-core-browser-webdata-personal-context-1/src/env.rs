// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! What the suppression code needs from outside this crate.

use chromium_base::time::Time;

use crate::entity::{AttributeType, EntityType};
use crate::sync::LoadDropReason;

/// Services that come from outside the slice: hashing, text normalization,
/// the schema lookup, the clock, GUID generation and the load metrics.
///
/// The caller implements this once and passes it to the functions and to the
/// bridge. Hashing is taken from the caller on purpose: this crate does not
/// implement any cryptography.
pub trait Environment {
    /// SHA-256 of the concatenation of `chunks`. Equivalent to
    /// `crypto::hash::Hasher::Update` for each chunk followed by `Finish`.
    fn sha256(&self, chunks: &[&[u8]]) -> [u8; 32];

    /// `base::CollapseWhitespace(text, /*trim_sequences_with_line_breaks=*/false)`.
    fn collapse_whitespace_keep_line_breaks(&self, text: &[u16]) -> Vec<u16>;

    /// `base::i18n::FoldCase`: locale-independent case folding.
    fn fold_case(&self, text: &[u16]) -> Vec<u16>;

    /// `StringToEntityType`. Returns `None` for unknown names.
    fn entity_type_from_name(&self, name: &str) -> Option<EntityType>;

    /// `StringToAttributeType`. Returns `None` for names that are not attribute
    /// types of `entity_type`.
    fn attribute_type_from_name(
        &self,
        entity_type: &EntityType,
        name: &str,
    ) -> Option<AttributeType>;

    /// `base::Time::Now()`.
    fn now(&self) -> Time;

    /// A new random version 4 UUID in lowercase text form, as
    /// `base::Uuid::GenerateRandomV4().AsLowercaseString()` returns it.
    fn new_guid(&self) -> String;

    /// Records one dropped record while loading, with its reason.
    fn record_load_drop_reason(&self, reason: LoadDropReason);

    /// Records how many records were dropped while loading.
    fn record_dropped_record_count(&self, count: usize);
}
