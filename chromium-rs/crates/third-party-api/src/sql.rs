// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A trait for the SQLite database behind Chromium's `sql/`.
//!
//! Neither SQLite nor `sql/` is ported. The caller supplies a [`Database`].
//! Parameters and columns are numbered from 0, as in `sql::Statement`.

/// A value of a parameter or column.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Value {
    #[default]
    Null,
    Integer(i64),
    Float(f64),
    Text(String),
    Blob(Vec<u8>),
}

impl Value {
    /// `ColumnInt64`. Other types give 0; SQLite would convert them.
    pub fn as_i64(&self) -> i64 {
        match self {
            Self::Integer(n) => *n,
            _ => 0,
        }
    }
    /// `ColumnBool`.
    pub fn as_bool(&self) -> bool {
        self.as_i64() != 0
    }
    /// `ColumnString`. Other types give an empty string.
    pub fn as_str(&self) -> &str {
        match self {
            Self::Text(text) => text,
            _ => "",
        }
    }
    /// `ColumnBlob`, which also reads text.
    pub fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Blob(bytes) => bytes,
            Self::Text(text) => text.as_bytes(),
            _ => &[],
        }
    }
}

/// `sql::Database`, with the parts of `sql::Statement`, `sql::Transaction` and
/// `sql::MetaTable` that need the database.
///
/// Methods take `&self`, because C++ uses one connection from several objects.
pub trait Database {
    /// `is_open`.
    fn is_open(&self) -> bool;
    /// `Execute`: one or more statements without parameters. Returns whether
    /// they all ran.
    fn execute(&self, sql: &str) -> bool;
    /// Whether `sql` can be prepared: `Statement::is_valid`.
    fn is_valid(&self, sql: &str) -> bool;
    /// A statement that returns nothing: binds the parameters, then `Run`.
    /// Returns whether it ran.
    fn run(&self, sql: &str, parameters: &[Value]) -> bool;
    /// A query: binds the parameters and calls `row` for each row until it
    /// returns false. Returns whether there was no error, as `Succeeded` does.
    fn query(&self, sql: &str, parameters: &[Value], row: &mut dyn FnMut(&[Value]) -> bool)
        -> bool;
    /// `DoesTableExist`.
    fn does_table_exist(&self, name: &str) -> bool;
    /// `DoesColumnExist`.
    fn does_column_exist(&self, table: &str, column: &str) -> bool;
    /// `GetLastChangeCount`.
    fn last_change_count(&self) -> i64;
    /// `Transaction::Begin`. Transactions can be nested, as in C++.
    fn begin_transaction(&self) -> bool;
    /// `Transaction::Commit`.
    fn commit_transaction(&self) -> bool;
    /// `Transaction::Rollback`, also what the destructor of one that was not
    /// committed does.
    fn rollback_transaction(&self);
    /// `RazeAndPoison`: deletes all data. The database cannot be used afterwards.
    fn raze_and_poison(&self) -> bool;
    /// `Close`.
    fn close(&self);
    /// `MetaTable::GetVersionNumber`: 0 if there is none.
    fn version_number(&self) -> i32;
    /// `MetaTable::SetVersionNumber`.
    fn set_version_number(&self, version: i32) -> bool;
    /// `MetaTable::GetCompatibleVersionNumber`.
    fn compatible_version_number(&self) -> i32;
    /// `MetaTable::SetCompatibleVersionNumber`.
    fn set_compatible_version_number(&self, version: i32) -> bool;
}
