// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/webdata/autofill_table_util.{h,cc}`.
//!
//! The C++ `sql::Database` is the [`DatabaseHost`] trait of `sql-s2`, and the
//! `sql::` helpers are the functions of `components-signin-s5`.

use components_signin_s5::table_management_helpers as sql_helpers;
use sql_s2::database::DatabaseHost;
use sql_s2::statement::Statement;

/// `kMaxDataLengthForDatabase`: the max length of values stored in address and
/// payments related tables, in UTF-16 code units. The limit is not enforced for
/// autocomplete values.
pub const MAX_DATA_LENGTH_FOR_DATABASE: usize = 1024;

/// `SQLITE_ROW`: the result of a `step()` that produced a row.
const SQLITE_ROW: i32 = 100;

/// `Truncate(std::u16string_view data)`: truncates `data` to
/// [`MAX_DATA_LENGTH_FOR_DATABASE`] code units.
pub fn truncate(data: &[u16]) -> Vec<u16> {
    data.get(..MAX_DATA_LENGTH_FOR_DATABASE)
        .unwrap_or(data)
        .to_vec()
}

/// `CreateTableIfNotExists()`: creates the table unless it exists. Returns true
/// if the table now exists.
pub fn create_table_if_not_exists(
    db: &dyn DatabaseHost,
    table_name: &str,
    column_names_and_types: &[(&str, &str)],
    composite_primary_key: &[&str],
) -> bool {
    db.does_table_exist(table_name)
        || sql_helpers::create_table(
            db,
            table_name,
            column_names_and_types,
            composite_primary_key,
        )
}

/// Whether `actual`, the name that `PRAGMA table_info` gives for a column, is
/// `wanted`. SQLite compares column names without regard to ASCII case.
fn column_name_matches(actual: &[u8], wanted: &str) -> bool {
    actual.eq_ignore_ascii_case(wanted.as_bytes())
}

/// `DoesColumnExist()`: the `sql::Database` function of the same name, which
/// C++ calls with `const char*` parameters. The C++ asks SQLite for the column
/// metadata. `DatabaseHost` has no such call, so this reads `PRAGMA table_info`,
/// whose column 1 is the name of the column. A statement that is not valid has
/// no columns.
pub fn does_column_exist(db: &dyn DatabaseHost, table_name: &str, column_name: &str) -> bool {
    let statement = db.get_unique_statement(&format!("PRAGMA table_info({table_name})"));
    statement
        .with_stmt(|stmt| {
            while stmt.step() == SQLITE_ROW {
                if column_name_matches(&stmt.column_text(1), column_name) {
                    return true;
                }
            }
            false
        })
        .unwrap_or(false)
}

/// `AddColumnIfNotExists()`: adds the column unless it exists. Returns true if
/// the column is now part of the table.
pub fn add_column_if_not_exists(
    db: &dyn DatabaseHost,
    table_name: &str,
    column_name: &str,
    column_type: &str,
) -> bool {
    does_column_exist(db, table_name, column_name)
        || sql_helpers::add_column(db, table_name, column_name, column_type)
}

/// `DropColumnIfExists()`: drops the column if it exists. Returns true if the
/// column does not exist or was dropped successfully.
pub fn drop_column_if_exists(db: &dyn DatabaseHost, table_name: &str, column_name: &str) -> bool {
    !does_column_exist(db, table_name, column_name)
        || sql_helpers::drop_column(db, table_name, column_name)
}

/// `DropTableIfExists()`: returns true if the statement finishes successfully,
/// whether or not a table was dropped.
pub fn drop_table_if_exists(db: &dyn DatabaseHost, table_name: &str) -> bool {
    db.execute(&format!("DROP TABLE IF EXISTS {table_name}"))
}

/// `SelectByGuid()`: a select of `columns` from `table_name`, restricted to the
/// row with `guid`. `statement` is set up to read that row. Returns
/// `statement.is_valid() && statement.Step()`.
pub fn select_by_guid(
    db: &dyn DatabaseHost,
    statement: &mut Statement,
    table_name: &str,
    columns: &[&str],
    guid: &str,
) -> bool {
    sql_helpers::select_builder(db, statement, table_name, columns, "WHERE guid=?");
    statement.bind_string(0, guid.as_bytes());
    statement.is_valid() && statement.step()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn column_names_match_without_ascii_case() {
        assert!(column_name_matches(b"name", "name"));
        assert!(column_name_matches(b"Name", "nAME"));
        assert!(!column_name_matches(b"name", "nam"));
        assert!(!column_name_matches(b"name2", "name"));
        assert!(!column_name_matches(b"", "name"));
    }

    #[test]
    fn truncate_limits_code_units() {
        let long: Vec<u16> = vec![u16::from(b'a'); MAX_DATA_LENGTH_FOR_DATABASE + 5];
        assert_eq!(truncate(&long).len(), MAX_DATA_LENGTH_FOR_DATABASE);
        let short = [u16::from(b'x'), u16::from(b'y')];
        assert_eq!(truncate(&short), short.to_vec());
    }
}
