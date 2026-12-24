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

/// Separates the parts of an ID (`kIdSeparator` in the C++ code).
const ID_SEPARATOR: &str = "_";

/// Maps sync data types to protocol field numbers and root tags.
///
/// The C++ code calls the global helpers GetSpecificsFieldNumberFromDataType,
/// GetDataTypeFromSpecificsFieldNumber and DataTypeToProtocolRootTag. The
/// caller supplies them through this trait, so that the ID logic does not
/// depend on the generated protocol code.
pub trait DataTypeMapping {
    /// The data type. Must be able to represent UNSPECIFIED.
    type DataType: Copy + PartialEq;

    /// The UNSPECIFIED data type.
    fn unspecified(&self) -> Self::DataType;

    /// The EntitySpecifics field number of `data_type`.
    fn field_number(&self, data_type: Self::DataType) -> i32;

    /// The data type for an EntitySpecifics field number. Returns
    /// `unspecified()` for numbers that do not name a data type.
    fn data_type_from_field_number(&self, field_number: i32) -> Self::DataType;

    /// The protocol root tag of `data_type`.
    fn root_tag(&self, data_type: Self::DataType) -> String;
}

/// Splits an ID at the separator, as `base::SplitStringPiece` does with
/// `SPLIT_WANT_NONEMPTY` and `KEEP_WHITESPACE`. Empty parts are dropped.
fn tokens(id: &str) -> Vec<&str> {
    id.split(ID_SEPARATOR)
        .filter(|token| !token.is_empty())
        .collect()
}

/// `LoopbackServerEntity::CreateId`. A migration version of 0 or less gives
/// an unversioned ID.
pub fn create_id<M: DataTypeMapping>(
    mapping: &M,
    data_type: M::DataType,
    inner_id: &str,
    migration_version: i32,
) -> String {
    let field_number = mapping.field_number(data_type);
    if migration_version > 0 {
        format!("{field_number}{ID_SEPARATOR}@{migration_version}{ID_SEPARATOR}{inner_id}")
    } else {
        format!("{field_number}{ID_SEPARATOR}{inner_id}")
    }
}

/// `LoopbackServerEntity::GetTopLevelId`: the ID of the top level node of
/// `data_type`.
pub fn top_level_id<M: DataTypeMapping>(
    mapping: &M,
    data_type: M::DataType,
    migration_version: i32,
) -> String {
    let root_tag = mapping.root_tag(data_type);
    create_id(mapping, data_type, &root_tag, migration_version)
}

/// `LoopbackServerEntity::GetDataTypeFromId`. Returns `unspecified()` if the
/// ID has fewer than two parts or its first part is not a field number of a
/// data type.
pub fn data_type_from_id<M: DataTypeMapping>(mapping: &M, id: &str) -> M::DataType {
    match tokens(id).as_slice() {
        [first, _, ..] => match string_to_int::<i32>(first) {
            Some(field_number) => mapping.data_type_from_field_number(field_number),
            None => mapping.unspecified(),
        },
        _ => mapping.unspecified(),
    }
}

/// `LoopbackServerEntity::GetInnerIdFromId`. Returns the empty string if the
/// ID has fewer than two parts.
///
/// An ID with exactly two parts has the inner ID as its second part, even if
/// that part starts with `@`. A longer ID whose second part starts with `@`
/// is versioned, and the inner ID is everything after the version. Otherwise
/// the inner ID is everything after the first part, so underscores inside it
/// are kept.
pub fn inner_id_from_id(id: &str) -> String {
    let parts = tokens(id);
    match parts.as_slice() {
        [_, inner] => (*inner).to_string(),
        [_, second, rest @ ..] => {
            if second.starts_with('@') {
                rest.join(ID_SEPARATOR)
            } else {
                let mut inner = vec![*second];
                inner.extend_from_slice(rest);
                inner.join(ID_SEPARATOR)
            }
        }
        _ => String::new(),
    }
}

/// `LoopbackServerEntity::GetMigrationVersionFromId`. Returns 0 if the ID has
/// fewer than three parts, or if its second part is not `@` followed by an
/// integer.
pub fn migration_version_from_id(id: &str) -> i32 {
    match tokens(id).as_slice() {
        [_, second, _, ..] => match second.strip_prefix('@') {
            Some(digits) => string_to_int::<i32>(digits).unwrap_or(0),
            None => 0,
        },
        _ => 0,
    }
}

/// The ID part of `LoopbackServerEntity::MigrateToNewVersionForTesting`.
///
/// Rebuilds `id` for `data_type` at `new_version`, keeping the inner ID. The
/// C++ method also resets the entity version to 1. That belongs to the entity
/// type, not to the ID, and is not part of this module.
pub fn migrate_id<M: DataTypeMapping>(
    mapping: &M,
    data_type: M::DataType,
    id: &str,
    new_version: i32,
) -> String {
    create_id(mapping, data_type, &inner_id_from_id(id), new_version)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Test mapping. The field numbers and root tags are chosen for these
    // tests. They are not the real protocol values.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum TestType {
        Unspecified,
        Bookmarks,
        Preferences,
    }

    struct TestMapping;

    impl DataTypeMapping for TestMapping {
        type DataType = TestType;

        fn unspecified(&self) -> TestType {
            TestType::Unspecified
        }

        fn field_number(&self, data_type: TestType) -> i32 {
            match data_type {
                TestType::Unspecified => 0,
                TestType::Bookmarks => 2,
                TestType::Preferences => 3,
            }
        }

        fn data_type_from_field_number(&self, field_number: i32) -> TestType {
            match field_number {
                2 => TestType::Bookmarks,
                3 => TestType::Preferences,
                _ => TestType::Unspecified,
            }
        }

        fn root_tag(&self, data_type: TestType) -> String {
            match data_type {
                TestType::Unspecified => String::new(),
                TestType::Bookmarks => "google_chrome_bookmarks".to_string(),
                TestType::Preferences => "google_chrome_preferences".to_string(),
            }
        }
    }

    #[test]
    fn create_id_unversioned() {
        assert_eq!(
            create_id(&TestMapping, TestType::Bookmarks, "abc", 0),
            "2_abc"
        );
        assert_eq!(
            create_id(&TestMapping, TestType::Bookmarks, "abc", -1),
            "2_abc"
        );
    }

    #[test]
    fn create_id_versioned() {
        assert_eq!(
            create_id(&TestMapping, TestType::Bookmarks, "abc", 3),
            "2_@3_abc"
        );
    }

    #[test]
    fn create_id_keeps_inner_id_unchanged() {
        assert_eq!(
            create_id(&TestMapping, TestType::Preferences, "a_b", 0),
            "3_a_b"
        );
        assert_eq!(create_id(&TestMapping, TestType::Preferences, "", 0), "3_");
    }

    #[test]
    fn top_level_id_uses_root_tag() {
        assert_eq!(
            top_level_id(&TestMapping, TestType::Preferences, 0),
            "3_google_chrome_preferences"
        );
        assert_eq!(
            top_level_id(&TestMapping, TestType::Bookmarks, 2),
            "2_@2_google_chrome_bookmarks"
        );
    }

    #[test]
    fn data_type_from_id_cases() {
        assert_eq!(
            data_type_from_id(&TestMapping, "2_abc"),
            TestType::Bookmarks
        );
        assert_eq!(
            data_type_from_id(&TestMapping, "2_@3_abc"),
            TestType::Bookmarks
        );
        assert_eq!(
            data_type_from_id(&TestMapping, "__2_abc"),
            TestType::Bookmarks
        );
        assert_eq!(
            data_type_from_id(&TestMapping, "9_abc"),
            TestType::Unspecified
        );
        assert_eq!(
            data_type_from_id(&TestMapping, "x_abc"),
            TestType::Unspecified
        );
        assert_eq!(
            data_type_from_id(&TestMapping, "abc"),
            TestType::Unspecified
        );
        assert_eq!(data_type_from_id(&TestMapping, "2"), TestType::Unspecified);
        assert_eq!(data_type_from_id(&TestMapping, ""), TestType::Unspecified);
    }

    #[test]
    fn inner_id_from_id_cases() {
        assert_eq!(inner_id_from_id("2_abc"), "abc");
        assert_eq!(inner_id_from_id("2_@3_abc"), "abc");
        assert_eq!(inner_id_from_id("2_a_b_c"), "a_b_c");
        assert_eq!(inner_id_from_id("2_@3_a_b"), "a_b");
        // Two parts: the second part is the inner ID, even if it starts with @.
        assert_eq!(inner_id_from_id("2_@3"), "@3");
        assert_eq!(inner_id_from_id("2"), "");
        assert_eq!(inner_id_from_id("2_"), "");
        assert_eq!(inner_id_from_id(""), "");
    }

    #[test]
    fn migration_version_from_id_cases() {
        assert_eq!(migration_version_from_id("2_@3_abc"), 3);
        assert_eq!(migration_version_from_id("2_@-1_abc"), -1);
        assert_eq!(migration_version_from_id("2_abc"), 0);
        assert_eq!(migration_version_from_id("2_abc_def"), 0);
        assert_eq!(migration_version_from_id("2_@x_abc"), 0);
        assert_eq!(migration_version_from_id("2_@3"), 0);
        assert_eq!(migration_version_from_id("2_@3_"), 0);
    }

    #[test]
    fn migrate_id_keeps_inner_id() {
        assert_eq!(
            migrate_id(&TestMapping, TestType::Bookmarks, "2_abc", 5),
            "2_@5_abc"
        );
        assert_eq!(
            migrate_id(&TestMapping, TestType::Bookmarks, "2_@3_a_b", 0),
            "2_a_b"
        );
        assert_eq!(
            migrate_id(&TestMapping, TestType::Preferences, "2_@3_a_b", 4),
            "3_@4_a_b"
        );
    }
}
