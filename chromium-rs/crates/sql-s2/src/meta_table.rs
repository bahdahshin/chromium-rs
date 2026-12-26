// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sql/meta_table.{h,cc}`.
//!
//! The `meta` table holds key and value pairs, for the version numbers of a
//! database. [`MetaTable`] keeps the database it works on, as the C++ pointer
//! does. The C++ `Database*` is an `Rc<dyn DatabaseHost>` here.

use std::rc::Rc;

use sql_s1::sql_from_here;

use crate::database::DatabaseHost;
use crate::statement::Statement;
use crate::transaction::Transaction;

/// `sql::RazeIfIncompatibleResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RazeIfIncompatibleResult {
    Compatible = 0,
    RazedSuccessfully = 1,
    Failed = 2,
}

const VERSION_KEY: &str = "version";
const COMPATIBLE_VERSION_KEY: &str = "last_compatible_version";
const MMAP_STATUS_KEY: &str = "mmap_status";

/// A value that [`MetaTable`] can store: strings, `int64_t` and `int`.
pub trait MetaValue: Sized {
    /// Binds the value to parameter 1 of the insert statement.
    fn bind_to(&self, statement: &mut Statement);
    /// Reads column 0 of the select statement.
    fn read_from(statement: &mut Statement) -> Self;
}

/// `std::string`. The bytes are stored as they are.
impl MetaValue for Vec<u8> {
    fn bind_to(&self, statement: &mut Statement) {
        statement.bind_string(1, self);
    }
    fn read_from(statement: &mut Statement) -> Self {
        statement.column_string(0)
    }
}

/// `int64_t`.
impl MetaValue for i64 {
    fn bind_to(&self, statement: &mut Statement) {
        statement.bind_int64(1, *self);
    }
    fn read_from(statement: &mut Statement) -> Self {
        statement.column_int64(0)
    }
}

/// `int`. It is stored as an `int64_t`, and read back with the low 32 bits, as
/// C++ does when it assigns `ColumnInt64` to an `int`.
impl MetaValue for i32 {
    fn bind_to(&self, statement: &mut Statement) {
        statement.bind_int64(1, i64::from(*self));
    }
    fn read_from(statement: &mut Statement) -> Self {
        statement.column_int64(0) as i32
    }
}

/// `PrepareSetStatement`: the insert statement, with `key` bound. Returns false
/// when the statement cannot be made.
fn prepare_set_statement(
    key: &str,
    db: &dyn DatabaseHost,
    insert_statement: &mut Statement,
) -> bool {
    insert_statement.assign(db.get_cached_statement(
        sql_from_here!(),
        "INSERT OR REPLACE INTO meta(key,value) VALUES(?,?)",
    ));
    if !insert_statement.is_valid() {
        return false;
    }
    insert_statement.bind_string(0, key.as_bytes());
    true
}

/// `PrepareGetStatement`: the select statement, with `key` bound and stepped to
/// the row. Returns whether there is a row.
fn prepare_get_statement(
    key: &str,
    db: &dyn DatabaseHost,
    select_statement: &mut Statement,
) -> bool {
    select_statement
        .assign(db.get_cached_statement(sql_from_here!(), "SELECT value FROM meta WHERE key=?"));
    if !select_statement.is_valid() {
        return false;
    }
    select_statement.bind_string(0, key.as_bytes());
    select_statement.step()
}

/// `sql::MetaTable`.
#[derive(Default)]
pub struct MetaTable {
    /// `db_`: empty until [`MetaTable::init`] or [`MetaTable::with_database`].
    db: Option<Rc<dyn DatabaseHost>>,
}

impl MetaTable {
    /// `kMmapFailure`.
    pub const MMAP_FAILURE: i64 = -2;
    /// `kMmapSuccess`.
    pub const MMAP_SUCCESS: i64 = -1;
    /// `kNoLowestSupportedVersion`.
    pub const NO_LOWEST_SUPPORTED_VERSION: i32 = 0;

    /// `MetaTable()`: a table with no database. [`MetaTable::init`] sets one.
    pub fn new() -> Self {
        Self::default()
    }

    /// `MetaTable(Database&)`, which the C++ protected constructor uses.
    pub(crate) fn with_database(db: Rc<dyn DatabaseHost>) -> Self {
        Self { db: Some(db) }
    }

    /// The database, or `None` when there is none. C++ `DCHECK(db_)` before each
    /// use; without one, the port returns failure.
    fn database(&self) -> Option<Rc<dyn DatabaseHost>> {
        let db = self.db.clone();
        debug_assert!(db.is_some(), "MetaTable used without a database");
        db
    }

    /// `DoesTableExist`.
    pub fn does_table_exist(db: &dyn DatabaseHost) -> bool {
        db.does_table_exist("meta")
    }

    /// `DeleteTableForTesting`.
    pub fn delete_table_for_testing(db: &dyn DatabaseHost) -> bool {
        db.execute("DROP TABLE IF EXISTS meta")
    }

    /// `GetMmapStatus`: writes the status to `status`, and returns whether the
    /// read succeeded. The status is 0 when there is no row.
    pub fn get_mmap_status(db: &dyn DatabaseHost, status: &mut i64) -> bool {
        let mut select = Statement::new();
        if !prepare_get_statement(MMAP_STATUS_KEY, db, &mut select) {
            *status = 0;
            return true;
        }
        *status = select.column_int64(0);
        select.succeeded()
    }

    /// `SetMmapStatus`.
    pub fn set_mmap_status(db: &dyn DatabaseHost, status: i64) -> bool {
        debug_assert!(status == Self::MMAP_FAILURE || status == Self::MMAP_SUCCESS || status >= 0);
        let mut insert = Statement::new();
        if !prepare_set_statement(MMAP_STATUS_KEY, db, &mut insert) {
            return false;
        }
        insert.bind_int64(1, status);
        insert.run()
    }

    /// `RazeIfIncompatible`: deletes all the data of `db` if its version is too
    /// new for `current_version`, or too old for `lowest_supported_version`.
    #[must_use]
    pub fn raze_if_incompatible(
        db: &dyn DatabaseHost,
        lowest_supported_version: i32,
        current_version: i32,
    ) -> RazeIfIncompatibleResult {
        if !Self::does_table_exist(db) {
            return RazeIfIncompatibleResult::Compatible;
        }

        let mut select = Statement::new();
        if !prepare_get_statement(VERSION_KEY, db, &mut select) {
            return RazeIfIncompatibleResult::Failed;
        }
        let on_disk_schema_version = select.column_int64(0);

        if !prepare_get_statement(COMPATIBLE_VERSION_KEY, db, &mut select) {
            return RazeIfIncompatibleResult::Failed;
        }
        let on_disk_compatible_version = i64::from(select.column_int(0));

        // Clear potential automatic transaction for Raze().
        select.clear();

        let lowest_is_too_new = lowest_supported_version != Self::NO_LOWEST_SUPPORTED_VERSION
            && i64::from(lowest_supported_version) > on_disk_schema_version;
        if lowest_is_too_new || i64::from(current_version) < on_disk_compatible_version {
            return if db.raze() {
                RazeIfIncompatibleResult::RazedSuccessfully
            } else {
                RazeIfIncompatibleResult::Failed
            };
        }
        RazeIfIncompatibleResult::Compatible
    }

    /// `Init`: creates the table, with the version numbers, if it does not exist.
    /// Sets the database of this table.
    #[must_use]
    pub fn init(
        &mut self,
        db: &Rc<dyn DatabaseHost>,
        version: i32,
        compatible_version: i32,
    ) -> bool {
        debug_assert!(self.db.is_none());
        self.db = Some(db.clone());
        debug_assert!(version > 0);
        debug_assert!(compatible_version > 0);

        let mut transaction = Transaction::new(db);
        if !transaction.begin() {
            return false;
        }

        if !Self::does_table_exist(db.as_ref()) {
            if !db.execute(
                "CREATE TABLE meta(key LONGVARCHAR NOT NULL UNIQUE PRIMARY KEY, value LONGVARCHAR)",
            ) {
                return false;
            }
            if !Self::set_mmap_status(db.as_ref(), Self::MMAP_SUCCESS) {
                return false;
            }
            if !self.set_version_number(version)
                || !self.set_compatible_version_number(compatible_version)
            {
                return false;
            }
        }
        transaction.commit()
    }

    /// `Reset`: forgets the database.
    pub fn reset(&mut self) {
        self.db = None;
    }

    /// `SetVersionNumber`.
    #[must_use]
    pub fn set_version_number(&self, version: i32) -> bool {
        debug_assert!(version > 0);
        self.set_value(VERSION_KEY, i64::from(version))
    }

    /// `GetVersionNumber`: 0 when there is no version.
    pub fn get_version_number(&self) -> i32 {
        match self.get_value::<i64>(VERSION_KEY) {
            Some(version) => version as i32,
            None => 0,
        }
    }

    /// `SetCompatibleVersionNumber`.
    #[must_use]
    pub fn set_compatible_version_number(&self, version: i32) -> bool {
        debug_assert!(version > 0);
        self.set_value(COMPATIBLE_VERSION_KEY, i64::from(version))
    }

    /// `GetCompatibleVersionNumber`: 0 when there is none.
    pub fn get_compatible_version_number(&self) -> i32 {
        self.get_value::<i32>(COMPATIBLE_VERSION_KEY).unwrap_or(0)
    }

    /// `SetValue`: stores `value` under `key`. Returns whether the insert ran.
    /// As in C++, the result of preparing the statement is not checked; the
    /// insert then fails.
    pub fn set_value<V: MetaValue>(&self, key: &str, value: V) -> bool {
        let Some(db) = self.database() else {
            return false;
        };
        let mut insert = Statement::new();
        let _ = prepare_set_statement(key, db.as_ref(), &mut insert);
        value.bind_to(&mut insert);
        insert.run()
    }

    /// `GetValue`: the value under `key`, or `None` when there is no such key.
    pub fn get_value<V: MetaValue>(&self, key: &str) -> Option<V> {
        let db = self.database()?;
        let mut select = Statement::new();
        if !prepare_get_statement(key, db.as_ref(), &mut select) {
            return None;
        }
        Some(V::read_from(&mut select))
    }

    /// `DeleteKey`: removes `key`. Returns whether the delete ran.
    pub fn delete_key(&self, key: &str) -> bool {
        let Some(db) = self.database() else {
            return false;
        };
        let mut delete_statement =
            Statement::from_ref(db.get_unique_statement("DELETE FROM meta WHERE key=?"));
        delete_statement.bind_string(0, key.as_bytes());
        delete_statement.run()
    }
}

/// `sql::InitializedMetaTable`: a [`MetaTable`] whose database is already set,
/// so that [`MetaTable::init`] is not available.
pub struct InitializedMetaTable(MetaTable);

impl InitializedMetaTable {
    /// `InitializedMetaTable(Database&)`.
    pub fn new(db: Rc<dyn DatabaseHost>) -> Self {
        Self(MetaTable::with_database(db))
    }

    /// `Reset`.
    pub fn reset(&mut self) {
        self.0.reset();
    }

    /// `SetVersionNumber`.
    #[must_use]
    pub fn set_version_number(&self, version: i32) -> bool {
        self.0.set_version_number(version)
    }

    /// `GetVersionNumber`.
    pub fn get_version_number(&self) -> i32 {
        self.0.get_version_number()
    }

    /// `SetCompatibleVersionNumber`.
    #[must_use]
    pub fn set_compatible_version_number(&self, version: i32) -> bool {
        self.0.set_compatible_version_number(version)
    }

    /// `GetCompatibleVersionNumber`.
    pub fn get_compatible_version_number(&self) -> i32 {
        self.0.get_compatible_version_number()
    }

    /// `SetValue`.
    pub fn set_value<V: MetaValue>(&self, key: &str, value: V) -> bool {
        self.0.set_value(key, value)
    }

    /// `GetValue`.
    pub fn get_value<V: MetaValue>(&self, key: &str) -> Option<V> {
        self.0.get_value(key)
    }

    /// `DeleteKey`.
    pub fn delete_key(&self, key: &str) -> bool {
        self.0.delete_key(key)
    }
}

/// The tests of `sql/meta_table_unittest.cc` that the scripted database of
/// [`crate::fake_database`] can decide. They run the meta table statements,
/// the init transaction, and the raze decision of this crate. The tests that
/// need `sql::Database` itself are named in `lib.rs`.
#[cfg(test)]
mod fake_db_tests {
    use super::*;
    use crate::fake_database::FakeDatabase;

    fn open() -> (Rc<FakeDatabase>, Rc<dyn DatabaseHost>) {
        let fake = FakeDatabase::new();
        let host: Rc<dyn DatabaseHost> = fake.clone();
        (fake, host)
    }

    #[test]
    fn does_table_exist() {
        let (_fake, host) = open();
        assert!(!MetaTable::does_table_exist(host.as_ref()));
        {
            let mut meta_table = MetaTable::new();
            assert!(meta_table.init(&host, 1, 1));
        }
        assert!(MetaTable::does_table_exist(host.as_ref()));
    }

    #[test]
    fn delete_table_for_testing() {
        let (_fake, host) = open();
        let mut meta_table = MetaTable::new();
        assert!(meta_table.init(&host, 1, 1));
        assert!(MetaTable::delete_table_for_testing(host.as_ref()));
        assert!(!MetaTable::does_table_exist(host.as_ref()));
    }

    #[test]
    fn raze_if_incompatible_preserves_databases_without_metadata() {
        let (_fake, host) = open();
        assert!(host.execute("CREATE TABLE data(id INTEGER PRIMARY KEY)"));
        assert!(host.does_table_exist("data"));
        // The table should not have been cleared, since the database does not have a
        // metadata table.
        assert_eq!(
            MetaTable::raze_if_incompatible(host.as_ref(), 1, 1),
            RazeIfIncompatibleResult::Compatible
        );
        assert!(host.does_table_exist("data"));
    }

    #[test]
    fn raze_if_incompatible_razes_incompatibly_old_tables() {
        let (_fake, host) = open();
        let written_version = 1;
        let compatible_version = 1;
        {
            let mut meta_table = MetaTable::new();
            assert!(meta_table.init(&host, written_version, compatible_version));
            assert!(host.execute("CREATE TABLE data(id INTEGER PRIMARY KEY)"));
            assert!(host.does_table_exist("data"));
        }
        // The least version compatible with the written database is greater
        // than the current version, so the table is razed.
        assert_eq!(
            MetaTable::raze_if_incompatible(
                host.as_ref(),
                written_version + 1,
                written_version + 1
            ),
            RazeIfIncompatibleResult::RazedSuccessfully
        );
        assert!(!host.does_table_exist("data"));
    }

    #[test]
    fn raze_if_incompatible_razes_incompatibly_new_tables() {
        let (_fake, host) = open();
        let compatible_version = 2;
        let written_version = 3;
        {
            let mut meta_table = MetaTable::new();
            assert!(meta_table.init(&host, written_version, compatible_version));
            assert!(host.execute("CREATE TABLE data(id INTEGER PRIMARY KEY)"));
            assert!(host.does_table_exist("data"));
        }
        assert_eq!(
            MetaTable::raze_if_incompatible(
                host.as_ref(),
                MetaTable::NO_LOWEST_SUPPORTED_VERSION,
                compatible_version - 1
            ),
            RazeIfIncompatibleResult::RazedSuccessfully
        );
        assert!(!host.does_table_exist("data"));
    }

    #[test]
    fn raze_if_incompatible_does_not_raze_when_it_should_not() {
        let (_fake, host) = open();
        let version = 2;
        {
            let mut meta_table = MetaTable::new();
            assert!(meta_table.init(&host, version, version - 1));
            assert!(host.execute("CREATE TABLE data(id INTEGER PRIMARY KEY)"));
            assert!(host.does_table_exist("data"));
        }
        assert_eq!(
            MetaTable::raze_if_incompatible(host.as_ref(), version, version),
            RazeIfIncompatibleResult::Compatible
        );
        assert!(
            host.does_table_exist("data"),
            "Table should still exist if the database version is exactly right."
        );
        assert_eq!(
            MetaTable::raze_if_incompatible(host.as_ref(), version - 1, version),
            RazeIfIncompatibleResult::Compatible
        );
        assert!(
            host.does_table_exist("data"),
            "... or if the lower bound is less than the actual version"
        );
        assert_eq!(
            MetaTable::raze_if_incompatible(
                host.as_ref(),
                MetaTable::NO_LOWEST_SUPPORTED_VERSION,
                version
            ),
            RazeIfIncompatibleResult::Compatible
        );
        assert!(
            host.does_table_exist("data"),
            "... or if the lower bound is not set"
        );
        assert_eq!(
            MetaTable::raze_if_incompatible(
                host.as_ref(),
                MetaTable::NO_LOWEST_SUPPORTED_VERSION,
                version - 1
            ),
            RazeIfIncompatibleResult::Compatible
        );
        assert!(
            host.does_table_exist("data"),
            "... even if the current version exactly matches the written \
             database's least compatible version."
        );
    }

    #[test]
    fn version_number() {
        let (_fake, host) = open();
        // Compatibility versions one less than the main versions to make sure
        // the values aren't being crossed with each other.
        let version_first = 2;
        let compat_version_first = version_first - 1;
        let version_second = 4;
        let compat_version_second = version_second - 1;
        let version_third = 6;
        let compat_version_third = version_third - 1;
        // First Init() sets the version info as expected.
        {
            let mut meta_table = MetaTable::new();
            assert!(meta_table.init(&host, version_first, compat_version_first));
            assert_eq!(version_first, meta_table.get_version_number());
            assert_eq!(
                compat_version_first,
                meta_table.get_compatible_version_number()
            );
        }
        // Second Init() does not change the version info.
        {
            let mut meta_table = MetaTable::new();
            assert!(meta_table.init(&host, version_second, compat_version_second));
            assert_eq!(version_first, meta_table.get_version_number());
            assert_eq!(
                compat_version_first,
                meta_table.get_compatible_version_number()
            );
            assert!(meta_table.set_version_number(version_second));
            assert!(meta_table.set_compatible_version_number(compat_version_second));
        }
        // Version info from Set*() calls is seen.
        {
            let mut meta_table = MetaTable::new();
            assert!(meta_table.init(&host, version_third, compat_version_third));
            assert_eq!(version_second, meta_table.get_version_number());
            assert_eq!(
                compat_version_second,
                meta_table.get_compatible_version_number()
            );
        }
    }

    #[test]
    fn string_value() {
        let (_fake, host) = open();
        let key = "String Key";
        let first_value = b"First Value".to_vec();
        let second_value = b"Second Value".to_vec();
        // Initially, the value isn't there until set.
        {
            let mut meta_table = MetaTable::new();
            assert!(meta_table.init(&host, 1, 1));
            assert!(meta_table.get_value::<Vec<u8>>(key).is_none());
            assert!(meta_table.set_value(key, first_value.clone()));
            assert_eq!(
                meta_table.get_value::<Vec<u8>>(key),
                Some(first_value.clone())
            );
        }
        // Value is persistent across different instances.
        {
            let mut meta_table = MetaTable::new();
            assert!(meta_table.init(&host, 1, 1));
            assert_eq!(meta_table.get_value::<Vec<u8>>(key), Some(first_value));
            assert!(meta_table.set_value(key, second_value.clone()));
        }
        // Existing value was successfully changed.
        {
            let mut meta_table = MetaTable::new();
            assert!(meta_table.init(&host, 1, 1));
            assert_eq!(meta_table.get_value::<Vec<u8>>(key), Some(second_value));
        }
    }

    #[test]
    fn int_value() {
        let (_fake, host) = open();
        let key = "Int Key";
        let first_value: i32 = 17;
        let second_value: i32 = 23;
        {
            let mut meta_table = MetaTable::new();
            assert!(meta_table.init(&host, 1, 1));
            assert!(meta_table.get_value::<i32>(key).is_none());
            assert!(meta_table.set_value(key, first_value));
            assert_eq!(meta_table.get_value::<i32>(key), Some(first_value));
        }
        {
            let mut meta_table = MetaTable::new();
            assert!(meta_table.init(&host, 1, 1));
            assert_eq!(meta_table.get_value::<i32>(key), Some(first_value));
            assert!(meta_table.set_value(key, second_value));
        }
        {
            let mut meta_table = MetaTable::new();
            assert!(meta_table.init(&host, 1, 1));
            assert_eq!(meta_table.get_value::<i32>(key), Some(second_value));
        }
    }

    #[test]
    fn int64_value() {
        let (_fake, host) = open();
        let key = "Int Key";
        let first_value: i64 = 5_000_000_017;
        let second_value: i64 = 5_000_000_023;
        {
            let mut meta_table = MetaTable::new();
            assert!(meta_table.init(&host, 1, 1));
            assert!(meta_table.get_value::<i64>(key).is_none());
            assert!(meta_table.set_value(key, first_value));
            assert_eq!(meta_table.get_value::<i64>(key), Some(first_value));
        }
        {
            let mut meta_table = MetaTable::new();
            assert!(meta_table.init(&host, 1, 1));
            assert_eq!(meta_table.get_value::<i64>(key), Some(first_value));
            assert!(meta_table.set_value(key, second_value));
        }
        {
            let mut meta_table = MetaTable::new();
            assert!(meta_table.init(&host, 1, 1));
            assert_eq!(meta_table.get_value::<i64>(key), Some(second_value));
        }
    }

    #[test]
    fn delete_key() {
        let (_fake, host) = open();
        let key = "String Key";
        let value = b"String Value".to_vec();
        let mut meta_table = MetaTable::new();
        assert!(meta_table.init(&host, 1, 1));
        // Value isn't present.
        assert!(meta_table.get_value::<Vec<u8>>(key).is_none());
        // Now value is present.
        assert!(meta_table.set_value(key, value.clone()));
        assert_eq!(meta_table.get_value::<Vec<u8>>(key), Some(value));
        // After delete value isn't present.
        assert!(meta_table.delete_key(key));
        assert!(meta_table.get_value::<Vec<u8>>(key).is_none());
    }
}
