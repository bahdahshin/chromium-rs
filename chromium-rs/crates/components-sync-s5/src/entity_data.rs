// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/protocol/entity_data.h` and `.cc`.
//!
//! `EstimateMemoryUsage` is ported in [`EntityData::estimate_memory_usage`].
//!
//! `ToDictionaryValue` is [`EntityData::to_dictionary_value`]. It takes the
//! time formatting of `GetTimeDebugString` from the caller, since that needs the
//! local time zone, and chromium-base has no local time. `PrintTo` is
//! [`print_to`], which writes the specifics as pretty-printed JSON.

use chromium_base::time::Time;
use chromium_base::value::{Dict, Value};
use chromium_proto::components::sync::protocol::deletion_origin::DeletionOrigin;
use chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics;
use chromium_proto::components::sync::protocol::nigori_specifics::CrossUserSharingPublicKey;
use chromium_proto::wire::Message;
use components_password_manager_s3::collaboration_metadata::CollaborationMetadata;
use components_sync_s1::base::client_tag_hash::ClientTagHash;

use crate::attachment_metadata::AttachmentMetadata;
use crate::proto_value_conversions::{
    cross_user_sharing_public_key_to_value, entity_specifics_to_value, UniquePositionDebugString,
};

/// `GetTimeDebugString()`, which is in `components/sync/base/time.cc`. It writes
/// a time in the local time zone, and chromium-base has no local time zone, so
/// the caller supplies it.
pub trait TimeDebugString {
    /// Returns the time as `YYYY-MM-DD hh:mm:ss` with the offset of the local
    /// time zone.
    fn get_time_debug_string(&self, time: Time) -> String;
}
use crate::proto_memory_estimations::{string_usage, EstimateMemoryUsage};

/// `EntityData`: a light-weight container for sync entity data. It holds either
/// local data created on the model side, or remote data created by a
/// `DataTypeWorker`. It is passed by reference.
#[derive(Debug, Default)]
pub struct EntityData {
    /// The server-assigned sync ID. For a local change that creates an entity,
    /// it can be empty, or hold a temporary client sync ID.
    pub id: String,
    /// A hash of the client tag and the data type. It is used for map lookups.
    /// It is available for all data types except bookmarks.
    pub client_tag_hash: ClientTagHash,
    /// The GUID of the sync client that first committed this entity. Relevant
    /// only for bookmarks.
    pub originator_cache_guid: String,
    /// The local item ID of this entry, from the client that first committed
    /// the entity. Relevant only for bookmarks.
    pub originator_client_item_id: String,
    /// A tag that makes this item uniquely instanced. An item can't have both a
    /// `client_tag_hash` and a `server_defined_unique_tag`.
    pub server_defined_unique_tag: String,
    /// The name of the entity. It is used mostly for debugging.
    pub name: String,
    /// The data type specific sync data.
    pub specifics: EntitySpecifics,
    /// The creation and modification times of the entity.
    pub creation_time: Time,
    pub modification_time: Time,
    /// The server-provided sync ID of the parent entity. Used for legacy
    /// bookmarks only.
    pub legacy_parent_id: String,
    /// The public key of the recipient, for cross-user sharing. It is used only
    /// for outgoing password sharing invitations, which are created locally.
    pub recipient_public_key: CrossUserSharingPublicKey,
    /// Whether the `unique_position` of a bookmark was missing in the specifics
    /// during GetUpdates, and was then set by `AdaptUniquePositionForBookmark()`.
    /// Relevant only for bookmarks.
    pub is_bookmark_unique_position_in_specifics_preprocessed: bool,
    /// The collaboration metadata. It is present only for shared entities.
    pub collaboration_metadata: Option<CollaborationMetadata>,
    /// The origin of an outgoing deletion, if it is set.
    pub deletion_origin: Option<DeletionOrigin>,
    /// The metadata of the blob attachment that the entity refers to, if any.
    pub attachment_metadata: Option<AttachmentMetadata>,
}

impl EntityData {
    /// `EntityData()`. Equal to `EntityData::default()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `EstimateMemoryUsage()`: the estimate of the dynamically allocated memory,
    /// in bytes. The strings and the protos are estimated as in
    /// [`crate::proto_memory_estimations`]. See the module documentation for the
    /// differences from C++.
    pub fn estimate_memory_usage(&self) -> usize {
        let strings = [
            &self.id,
            &self.originator_cache_guid,
            &self.originator_client_item_id,
            &self.server_defined_unique_tag,
            &self.name,
            &self.legacy_parent_id,
        ];
        let mut memory = 0usize;
        for text in strings {
            memory = memory.saturating_add(string_usage(text.capacity()));
        }
        memory = memory.saturating_add(self.client_tag_hash.estimate_memory_usage());
        memory = memory.saturating_add(self.specifics.estimate_memory_usage());
        memory = memory.saturating_add(self.recipient_public_key.estimate_memory_usage());
        if let Some(metadata) = &self.collaboration_metadata {
            memory = memory.saturating_add(metadata.estimate_memory_usage());
        }
        if let Some(origin) = &self.deletion_origin {
            memory = memory.saturating_add(origin.estimate_memory_usage());
        }
        if let Some(metadata) = &self.attachment_metadata {
            memory = memory.saturating_add(metadata.estimate_memory_usage());
        }
        memory
    }

    /// `ToDictionaryValue()`: all the information of the entity, for the
    /// sync-internals page. The keys are the names that the page expects.
    pub fn to_dictionary_value(
        &self,
        positions: &dyn UniquePositionDebugString,
        times: &dyn TimeDebugString,
    ) -> Dict {
        let mut dict = Dict::new();
        dict.insert(
            "SPECIFICS".to_string(),
            entity_specifics_to_value(&self.specifics, positions),
        );
        dict.insert("ID".to_string(), Value::String(self.id.clone()));
        // The value of a client tag hash is its base64 text, which is ASCII.
        // Other bytes would be out of contract, since base::Value needs UTF-8.
        dict.insert(
            "CLIENT_TAG_HASH".to_string(),
            Value::String(String::from_utf8_lossy(self.client_tag_hash.value()).into_owned()),
        );
        dict.insert(
            "ORIGINATOR_CACHE_GUID".to_string(),
            Value::String(self.originator_cache_guid.clone()),
        );
        dict.insert(
            "ORIGINATOR_CLIENT_ITEM_ID".to_string(),
            Value::String(self.originator_client_item_id.clone()),
        );
        dict.insert(
            "SERVER_DEFINED_UNIQUE_TAG".to_string(),
            Value::String(self.server_defined_unique_tag.clone()),
        );
        // "NON_UNIQUE_NAME" is used in sync-internals to identify the node title.
        dict.insert(
            "NON_UNIQUE_NAME".to_string(),
            Value::String(self.name.clone()),
        );
        dict.insert("NAME".to_string(), Value::String(self.name.clone()));
        // "PARENT_ID" is used in sync-internals to build the node tree.
        dict.insert(
            "PARENT_ID".to_string(),
            Value::String(self.legacy_parent_id.clone()),
        );
        dict.insert(
            "CTIME".to_string(),
            Value::String(times.get_time_debug_string(self.creation_time)),
        );
        dict.insert(
            "MTIME".to_string(),
            Value::String(times.get_time_debug_string(self.modification_time)),
        );
        dict.insert(
            "RECIPIENT_PUBLIC_KEY".to_string(),
            cross_user_sharing_public_key_to_value(&self.recipient_public_key, positions),
        );
        if let Some(metadata) = &self.collaboration_metadata {
            dict.insert(
                "COLLABORATION_ID".to_string(),
                Value::String(metadata.collaboration_id().value().to_string()),
            );
            dict.insert(
                "CREATED_BY".to_string(),
                Value::String(metadata.created_by().to_string()),
            );
            dict.insert(
                "LAST_UPDATED_BY".to_string(),
                Value::String(metadata.last_updated_by().to_string()),
            );
        }
        dict
    }

    /// `is_deleted()`: true if the entity has no specifics, which means that it
    /// represents a deletion. C++ checks `ByteSizeLong() == 0`, and this encodes
    /// the specifics to get the same answer.
    pub fn is_deleted(&self) -> bool {
        self.specifics.encode().is_empty()
    }
}

/// `PrintTo(const EntityData&, std::ostream*)`: the text that gtest prints for
/// an entity. The specifics are pretty-printed JSON, and `positions` formats the
/// unique positions in them.
pub fn print_to(entity_data: &EntityData, positions: &dyn UniquePositionDebugString) -> String {
    let mut json = String::new();
    write_pretty_json(
        &entity_specifics_to_value(&entity_data.specifics, positions),
        0,
        &mut json,
    );
    // `JSONWriter::WriteWithOptions` ends the output with a line break when the
    // pretty-print option is set.
    json.push('\n');
    let mut text = format!(
        "{{ id: '{}', client_tag_hash: '{}', originator_cache_guid: '{}', originator_client_item_id: '{}', server_defined_unique_tag: '{}', specifics: {}",
        entity_data.id,
        String::from_utf8_lossy(entity_data.client_tag_hash.value()),
        entity_data.originator_cache_guid,
        entity_data.originator_client_item_id,
        entity_data.server_defined_unique_tag,
        json,
    );
    if let Some(metadata) = &entity_data.collaboration_metadata {
        text.push_str(&format!(
            ", collaboration_metadata: {{ collaboration_id: '{}', created_by: '{}', last_updated_by: '{}'}}",
            metadata.collaboration_id().value(),
            metadata.created_by(),
            metadata.last_updated_by(),
        ));
    }
    if let Some(attachment) = &entity_data.attachment_metadata {
        text.push_str(&format!(", attachment_metadata: {attachment}"));
    }
    text.push('}');
    text
}

/// `base::JSONWriter` with `OPTIONS_PRETTY_PRINT`: lines end with `\n`, and
/// nested dictionaries are indented by three spaces per level. Lists are written
/// on one line, as C++ does.
fn write_pretty_json(value: &Value, depth: usize, out: &mut String) {
    match value {
        Value::Dict(dict) => {
            out.push('{');
            out.push('\n');
            for (index, (key, member)) in dict.iter().enumerate() {
                if index > 0 {
                    out.push_str(",\n");
                }
                push_indent(depth + 1, out);
                push_escaped_json_string(key, out);
                out.push_str(": ");
                write_pretty_json(member, depth + 1, out);
            }
            if !dict.is_empty() {
                out.push('\n');
            }
            push_indent(depth, out);
            out.push('}');
        }
        Value::List(items) => {
            out.push_str("[ ");
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                write_pretty_json(item, depth, out);
            }
            out.push_str(" ]");
        }
        Value::String(text) => push_escaped_json_string(text, out),
        other => out.push_str(&other.to_json()),
    }
}

/// Three spaces per depth, as `JSONWriter::IndentLine` writes them.
fn push_indent(depth: usize, out: &mut String) {
    for _ in 0..depth {
        out.push_str("   ");
    }
}

/// `EscapeJSONString` with the quotes: `<` and the two line separators are
/// written as `\uXXXX`, and the other control characters below 32 too.
fn push_escaped_json_string(text: &str, out: &mut String) {
    out.push('"');
    for character in text.chars() {
        match character {
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '<' => out.push_str("\\u003C"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            c if (c as u32) < 32 => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use components_sync_base_2::data_type::{add_default_field_value, DataType};

    use super::*;

    #[test]
    fn is_deleted() {
        let mut data = EntityData::new();
        assert!(data.is_deleted());
        add_default_field_value(DataType::Bookmarks, &mut data.specifics);
        assert!(!data.is_deleted());
    }

    /// Positions are not used by an entity without specifics.
    struct NoPositions;

    impl UniquePositionDebugString for NoPositions {
        fn to_debug_string(
            &self,
            _proto: &chromium_proto::components::sync::protocol::unique_position::UniquePosition,
        ) -> String {
            String::new()
        }
    }

    #[test]
    fn print_to_ends_pretty_json_with_line_break() {
        // The pretty-printed empty dictionary is "{\n}", and the top level of
        // `JSONWriter::WriteWithOptions` adds a line break after it.
        let data = EntityData::new();
        let text = print_to(&data, &NoPositions);
        assert!(text.ends_with("specifics: {\n}\n}"), "{text}");
    }
}
