// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! IDs of loopback server entities.
//!
//! Port of the ID functions of `LoopbackServerEntity` in
//! loopback_server_entity.cc. An ID has the form `<field>_<inner>` or, for a
//! migrated entity, `<field>_@<version>_<inner>`, where `<field>` is the
//! EntitySpecifics field number of the data type.

use chromium_base::strings::string_to_int;
use components_sync_base_2::data_type::{
    data_type_to_protocol_root_tag, get_data_type_from_specifics_field_number,
    get_specifics_field_number_from_data_type, DataType,
};

/// The separator used when formatting IDs (`kIdSeparator` in the C++ code).
///
/// The underscore does not conflict with the special characters of base64,
/// which is also used in the construction of some IDs.
const ID_SEPARATOR: &str = "_";

/// Splits an ID at the separator, as `base::SplitStringPiece` does with
/// `KEEP_WHITESPACE` and `SPLIT_WANT_NONEMPTY`. Empty parts are dropped.
fn tokens(id: &str) -> Vec<&str> {
    id.split(ID_SEPARATOR)
        .filter(|token| !token.is_empty())
        .collect()
}

/// `LoopbackServerEntity::CreateId`. A migration version of 0 or less gives
/// an unversioned ID.
///
/// Returns `None` if `data_type` is not a protocol type. The C++ code CHECKs
/// that here.
pub fn create_id(data_type: DataType, inner_id: &str, migration_version: i32) -> Option<String> {
    let field_number = get_specifics_field_number_from_data_type(data_type)?;
    if migration_version > 0 {
        Some(format!(
            "{field_number}{ID_SEPARATOR}@{migration_version}{ID_SEPARATOR}{inner_id}"
        ))
    } else {
        Some(format!("{field_number}{ID_SEPARATOR}{inner_id}"))
    }
}

/// `LoopbackServerEntity::GetTopLevelId`: the ID of the top level node of
/// `data_type`. Returns `None` if `data_type` has no protocol root tag.
pub fn top_level_id(data_type: DataType, migration_version: i32) -> Option<String> {
    let root_tag = data_type_to_protocol_root_tag(data_type)?;
    create_id(data_type, &root_tag, migration_version)
}

/// `LoopbackServerEntity::GetDataTypeFromId`. Returns `UNSPECIFIED` if the ID
/// has fewer than two parts or its first part is not a field number of a data
/// type.
pub fn data_type_from_id(id: &str) -> DataType {
    let parts = tokens(id);
    if parts.len() < 2 {
        return DataType::Unspecified;
    }
    match string_to_int::<i32>(parts[0]) {
        Some(field_number) => get_data_type_from_specifics_field_number(field_number),
        None => DataType::Unspecified,
    }
}

/// `LoopbackServerEntity::GetInnerIdFromId`. Returns an empty string if the ID
/// has fewer than two parts.
pub fn inner_id_from_id(id: &str) -> String {
    let parts = tokens(id);
    match parts.len() {
        0 | 1 => String::new(),
        2 => parts[1].to_string(),
        _ => {
            // A versioned ID has its inner ID from `parts[2]`. An unversioned
            // ID can have underscores inside the inner ID, so it starts at
            // `parts[1]`.
            let start = if parts[1].starts_with('@') { 2 } else { 1 };
            parts[start..].join(ID_SEPARATOR)
        }
    }
}

/// `LoopbackServerEntity::GetMigrationVersionFromId`. Returns 0 if the ID is
/// malformed or unversioned.
pub fn migration_version_from_id(id: &str) -> i32 {
    let parts = tokens(id);
    if parts.len() < 3 {
        return 0;
    }
    if let Some(version_text) = parts[1].strip_prefix('@') {
        if let Some(version) = string_to_int::<i32>(version_text) {
            return version;
        }
    }
    0
}

/// The ID part of `LoopbackServerEntity::MigrateToNewVersionForTesting`: the
/// ID of an entity with `old_id` moved to `new_version`.
pub fn migrate_id(data_type: DataType, old_id: &str, new_version: i32) -> Option<String> {
    create_id(data_type, &inner_id_from_id(old_id), new_version)
}

#[cfg(test)]
mod tests {
    use super::*;

    // The EntitySpecifics field numbers of the types used below.
    const BOOKMARK_FIELD: i32 = 32904;
    const PREFERENCE_FIELD: i32 = 37702;

    #[test]
    fn bookmark_field_number_is_as_in_protocol() {
        assert_eq!(
            get_specifics_field_number_from_data_type(DataType::Bookmarks),
            Some(BOOKMARK_FIELD)
        );
        assert_eq!(
            get_specifics_field_number_from_data_type(DataType::Preferences),
            Some(PREFERENCE_FIELD)
        );
    }

    #[test]
    fn create_id_unversioned() {
        assert_eq!(
            create_id(DataType::Bookmarks, "abc", 0).as_deref(),
            Some("32904_abc")
        );
        assert_eq!(
            create_id(DataType::Bookmarks, "abc", -3).as_deref(),
            Some("32904_abc")
        );
    }

    #[test]
    fn create_id_versioned() {
        assert_eq!(
            create_id(DataType::Bookmarks, "abc", 2).as_deref(),
            Some("32904_@2_abc")
        );
    }

    #[test]
    fn create_id_keeps_inner_id_unchanged() {
        assert_eq!(
            create_id(DataType::Preferences, "x_y__z", 0).as_deref(),
            Some("37702_x_y__z")
        );
    }

    #[test]
    fn create_id_without_field_number_is_none() {
        assert_eq!(create_id(DataType::Unspecified, "abc", 0), None);
    }

    #[test]
    fn top_level_id_uses_root_tag() {
        assert_eq!(
            top_level_id(DataType::Bookmarks, 0).as_deref(),
            Some("32904_google_chrome_bookmarks")
        );
        assert_eq!(
            top_level_id(DataType::Bookmarks, 1).as_deref(),
            Some("32904_@1_google_chrome_bookmarks")
        );
    }

    #[test]
    fn data_type_from_id_cases() {
        assert_eq!(data_type_from_id("32904_abc"), DataType::Bookmarks);
        assert_eq!(data_type_from_id("32904_@3_abc"), DataType::Bookmarks);
        assert_eq!(data_type_from_id("37702_abc"), DataType::Preferences);
        assert_eq!(data_type_from_id("32904"), DataType::Unspecified);
        assert_eq!(data_type_from_id(""), DataType::Unspecified);
        assert_eq!(data_type_from_id("abc_32904"), DataType::Unspecified);
        assert_eq!(data_type_from_id("1_abc"), DataType::Unspecified);
    }

    #[test]
    fn inner_id_from_id_cases() {
        assert_eq!(inner_id_from_id(""), "");
        assert_eq!(inner_id_from_id("32904"), "");
        assert_eq!(inner_id_from_id("32904_abc"), "abc");
        assert_eq!(inner_id_from_id("32904_@2_abc"), "abc");
        assert_eq!(inner_id_from_id("32904_@2_a_b"), "a_b");
        assert_eq!(inner_id_from_id("32904_a_b"), "a_b");
        assert_eq!(inner_id_from_id("32904__a"), "a");
    }

    #[test]
    fn migration_version_from_id_cases() {
        assert_eq!(migration_version_from_id(""), 0);
        assert_eq!(migration_version_from_id("32904_abc"), 0);
        assert_eq!(migration_version_from_id("32904_abc_def"), 0);
        assert_eq!(migration_version_from_id("32904_@2_abc"), 2);
        assert_eq!(migration_version_from_id("32904_@x_abc"), 0);
        assert_eq!(migration_version_from_id("32904_@_abc"), 0);
    }

    #[test]
    fn migrate_id_keeps_inner_id() {
        assert_eq!(
            migrate_id(DataType::Bookmarks, "32904_@1_abc", 4).as_deref(),
            Some("32904_@4_abc")
        );
        assert_eq!(
            migrate_id(DataType::Bookmarks, "32904_abc", 0).as_deref(),
            Some("32904_abc")
        );
    }
}
