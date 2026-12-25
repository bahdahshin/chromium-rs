// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/webdata/common/web_database.h` and `.cc`: the SQLite database
//! behind the web data service, with its tables and migrations.
//!
//! The SQLite connection is supplied by the caller through [`WebSqlConnection`],
//! which extends [`Database`] with the parts of `sql::Database` and
//! `sql::MetaTable` that this file uses but that the trait does not have.

use crate::web_database_table::WebDatabaseTable;
use chromium_base::metrics::Histograms;
use components_services_s1::os_crypt_async::common::encryptor::Encryptor;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use third_party_api::sql::Database;

/// `WebDatabase::kCurrentVersionNumber`.
pub const CURRENT_VERSION_NUMBER: i32 = 163;
/// `WebDatabase::kDeprecatedVersionNumber`.
pub const DEPRECATED_VERSION_NUMBER: i32 = 82;
/// The compatible version number of this database (`kCompatibleVersionNumber`).
const COMPATIBLE_VERSION_NUMBER: i32 = 162;
/// `WebDatabase::kInMemoryPath`.
pub const IN_MEMORY_PATH: &str = ":memory";

/// The histogram of the result of each initialization.
pub const INIT_RESULT_HISTOGRAM: &str = "WebDatabase.InitResult";
/// The histogram of migrations that failed.
pub const FAILED_MIGRATION_HISTOGRAM: &str = "WebDatabase.FailedMigrationToVersion";
/// The histogram of migrations that succeeded.
pub const SUCCEEDED_MIGRATION_HISTOGRAM: &str = "WebDatabase.SucceededMigrationToVersion";

/// The options that C++ `WebDatabase()` gives to `sql::Database`, and the two
/// features that change how transactions and the connection work. The caller
/// applies the connection options when it opens the connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WebDatabaseOptions {
    /// `kSqlScopedTransactionWebDatabase`: use [`Transaction`] instead of the
    /// deprecated begin and commit calls.
    pub use_scoped_transaction: bool,
    /// `kSqlWALModeOnWebDatabase`, passed to `set_wal_mode`.
    pub wal_mode: bool,
    /// `set_page_size(2048)`: the database holds little data, so the page is small.
    pub page_size: i32,
    /// `set_cache_size(32)`: a small cache, since access is infrequent.
    pub cache_size: i32,
}

impl Default for WebDatabaseOptions {
    /// Both features are disabled by default, as in C++.
    fn default() -> Self {
        Self {
            use_scoped_transaction: false,
            wal_mode: false,
            page_size: 2048,
            cache_size: 32,
        }
    }
}

/// `WebDatabase::InitResult`. The values are the ones of the histogram.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InitResult {
    Success = 0,
    CouldNotOpen = 1,
    CouldNotRazeIncompatibleVersion = 3,
    FailedToBeginInitTransaction = 4,
    MetaTableInitFailed = 5,
    MigrationError = 7,
    FailedToCreateTable = 8,
    FailedToCommitInitTransaction = 9,
}

/// `WebDatabase::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    CommitNotNeeded,
    CommitNeeded,
}

/// The result of `sql::InitStatus`. This code returns only `INIT_OK` and
/// `INIT_FAILURE`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InitStatus {
    /// `INIT_OK`.
    Ok,
    /// `INIT_FAILURE`.
    Failure,
}

/// The parts of `sql::Database` and `sql::MetaTable` that [`WebDatabase`] uses
/// beyond [`Database`]. Implemented by the caller's connection.
pub trait WebSqlConnection: Database {
    /// `set_error_callback`. The callback gets the extended error code.
    fn set_error_callback(&self, callback: Rc<dyn Fn(i32)>);
    /// `Open(path)`. Returns whether the connection was opened.
    fn open(&self, path: &Path) -> bool;
    /// `OpenInMemory()`.
    fn open_in_memory(&self) -> bool;
    /// `sql::MetaTable::RazeIfIncompatible(db, lowest_supported_version,
    /// current_version)`. Returns false when it failed (`kFailed`).
    fn raze_if_incompatible(&self, lowest_supported_version: i32, current_version: i32) -> bool;
    /// `MetaTable::Init(db, version, compatible_version)`.
    fn meta_table_init(&self, version: i32, compatible_version: i32) -> bool;
    /// `GetDiagnosticInfo(extended_error, statement)`.
    fn get_diagnostic_info(&self, extended_error: i32, statement: Option<&str>) -> String;
    /// `HasActiveTransactions()`.
    fn has_active_transactions(&self) -> bool;
}

/// `sql::Transaction`: begins a transaction, which is rolled back when this is
/// dropped unless it was committed.
pub struct Transaction<'a> {
    db: &'a dyn Database,
    open: bool,
}

impl<'a> Transaction<'a> {
    /// `Transaction(db)`. Not begun yet.
    pub fn new(db: &'a dyn Database) -> Self {
        Self { db, open: false }
    }

    /// `Begin()`.
    pub fn begin(&mut self) -> bool {
        self.open = self.db.begin_transaction();
        self.open
    }

    /// `Commit()`.
    pub fn commit(&mut self) -> bool {
        if !self.open {
            return false;
        }
        self.open = false;
        self.db.commit_transaction()
    }
}

impl Drop for Transaction<'_> {
    fn drop(&mut self) {
        if self.open {
            self.db.rollback_transaction();
        }
    }
}

/// `WebDatabase`.
pub struct WebDatabase {
    db: Rc<dyn WebSqlConnection>,
    options: WebDatabaseOptions,
    histograms: Histograms,
    /// The tables, in the order they were added.
    tables: Vec<Box<dyn WebDatabaseTable>>,
}

/// `LogInitResult`.
fn log_init_result(histograms: &Histograms, result: InitResult) {
    histograms.record(INIT_RESULT_HISTOGRAM, result as i64);
}

/// `ChangeVersion(meta_table, version_num, update_compatible_version_num)`.
fn change_version(
    db: &dyn Database,
    version_num: i32,
    update_compatible_version_num: bool,
) -> bool {
    db.set_version_number(version_num)
        && (!update_compatible_version_num
            || db.set_compatible_version_number(version_num.min(COMPATIBLE_VERSION_NUMBER)))
}

impl WebDatabase {
    /// `WebDatabase()`. `connection` is the connection that C++ creates as
    /// `sql::Database`.
    pub fn new(
        connection: Rc<dyn WebSqlConnection>,
        options: WebDatabaseOptions,
        histograms: Histograms,
    ) -> Self {
        Self {
            db: connection,
            options,
            histograms,
            tables: Vec::new(),
        }
    }

    /// `AddTable(table)`. A table with the same type key replaces the old one.
    pub fn add_table(&mut self, table: Box<dyn WebDatabaseTable>) {
        let key = table.get_type_key();
        match self.tables.iter().position(|t| t.get_type_key() == key) {
            Some(index) => {
                if let Some(slot) = self.tables.get_mut(index) {
                    *slot = table;
                }
            }
            None => self.tables.push(table),
        }
    }

    /// `GetTable(key)`.
    ///
    /// # Panics
    ///
    /// Panics if no table has `key`, as the C++ `CHECK` does.
    pub fn get_table(
        &mut self,
        key: crate::web_database_table::TypeKey,
    ) -> &mut dyn WebDatabaseTable {
        let index = self.tables.iter().position(|t| t.get_type_key() == key);
        match index.and_then(|index| self.tables.get_mut(index)) {
            Some(table) => table.as_mut(),
            None => panic!("GetTable: no table with this type key"),
        }
    }

    /// `set_error_callback`.
    pub fn set_error_callback(&self, error_callback: Rc<dyn Fn(i32)>) {
        self.db.set_error_callback(error_callback);
    }

    /// `Init(db_name, encryptor)`.
    ///
    /// `CHECK_IS_TEST()`, which C++ runs when there is no encryptor, is not
    /// ported: it only stops production code from running without one.
    pub fn init(&mut self, db_name: &Path, encryptor: Option<Arc<Encryptor>>) -> InitStatus {
        let opened = if db_name == Path::new(IN_MEMORY_PATH) {
            self.db.open_in_memory()
        } else {
            self.db.open(db_name)
        };
        if !opened {
            log_init_result(&self.histograms, InitResult::CouldNotOpen);
            return InitStatus::Failure;
        }
        if !self
            .db
            .raze_if_incompatible(DEPRECATED_VERSION_NUMBER + 1, CURRENT_VERSION_NUMBER)
        {
            log_init_result(
                &self.histograms,
                InitResult::CouldNotRazeIncompatibleVersion,
            );
            return InitStatus::Failure;
        }
        let db = Rc::clone(&self.db);
        let mut transaction = Transaction::new(db.as_ref());
        if !transaction.begin() {
            log_init_result(&self.histograms, InitResult::FailedToBeginInitTransaction);
            return InitStatus::Failure;
        }
        if !db.meta_table_init(CURRENT_VERSION_NUMBER, COMPATIBLE_VERSION_NUMBER) {
            log_init_result(&self.histograms, InitResult::MetaTableInitFailed);
            return InitStatus::Failure;
        }
        let meta_table: Rc<dyn Database> = Rc::clone(&self.db) as Rc<dyn Database>;
        for table in &mut self.tables {
            table.init(
                Rc::clone(&self.db) as Rc<dyn Database>,
                Rc::clone(&meta_table),
                encryptor.clone(),
            );
        }
        let migration_status = self.migrate_old_versions_as_needed();
        if migration_status != InitStatus::Ok {
            return migration_status;
        }
        for table in &mut self.tables {
            if !table.create_tables_if_necessary() {
                log_init_result(&self.histograms, InitResult::FailedToCreateTable);
                return InitStatus::Failure;
            }
        }
        if !transaction.commit() {
            log_init_result(&self.histograms, InitResult::FailedToCommitInitTransaction);
            return InitStatus::Failure;
        }
        log_init_result(&self.histograms, InitResult::Success);
        InitStatus::Ok
    }

    /// `FailedMigrationTo`: records the failure and returns the status.
    fn failed_migration_to(&self, version_num: i32) -> InitStatus {
        self.histograms
            .record(FAILED_MIGRATION_HISTOGRAM, i64::from(version_num));
        log_init_result(&self.histograms, InitResult::MigrationError);
        InitStatus::Failure
    }

    /// `MigrateOldVersionsAsNeeded`.
    fn migrate_old_versions_as_needed(&mut self) -> InitStatus {
        let db = Rc::clone(&self.db);
        let meta: &dyn Database = db.as_ref();
        let current_version = meta.version_number().max(meta.compatible_version_number());
        if current_version > meta.version_number() && !change_version(meta, current_version, false)
        {
            return self.failed_migration_to(current_version);
        }
        debug_assert!(current_version > DEPRECATED_VERSION_NUMBER);
        for next_version in (current_version + 1)..=CURRENT_VERSION_NUMBER {
            let mut update_compatible_version = false;
            if !self.migrate_to_version(next_version, &mut update_compatible_version)
                || !change_version(meta, next_version, update_compatible_version)
            {
                return self.failed_migration_to(next_version);
            }
            for table in &mut self.tables {
                update_compatible_version = false;
                if !table.migrate_to_version(next_version, &mut update_compatible_version)
                    || !change_version(meta, next_version, update_compatible_version)
                {
                    return self.failed_migration_to(next_version);
                }
            }
            self.histograms
                .record(SUCCEEDED_MIGRATION_HISTOGRAM, i64::from(next_version));
        }
        InitStatus::Ok
    }

    /// `MigrateToVersion(version, update_compatible_version)`.
    fn migrate_to_version(&mut self, version: i32, update_compatible_version: &mut bool) -> bool {
        match version {
            58 => {
                *update_compatible_version = true;
                self.migrate_to_version58_drop_web_apps_and_intents()
            }
            79 => {
                *update_compatible_version = true;
                self.migrate_to_version79_drop_logins_table()
            }
            105 => {
                *update_compatible_version = true;
                self.migrate_to_version105_drop_ibans_table()
            }
            154 => {
                *update_compatible_version = true;
                self.migrate_to_version154_drop_plus_address_tables()
            }
            _ => true,
        }
    }

    /// `MigrateToVersion58DropWebAppsAndIntents`.
    fn migrate_to_version58_drop_web_apps_and_intents(&self) -> bool {
        let db = Rc::clone(&self.db);
        let mut transaction = Transaction::new(db.as_ref());
        transaction.begin()
            && db.execute("DROP TABLE IF EXISTS web_apps")
            && db.execute("DROP TABLE IF EXISTS web_app_icons")
            && db.execute("DROP TABLE IF EXISTS web_intents")
            && db.execute("DROP TABLE IF EXISTS web_intents_defaults")
            && transaction.commit()
    }

    /// `MigrateToVersion79DropLoginsTable`.
    fn migrate_to_version79_drop_logins_table(&self) -> bool {
        let db = Rc::clone(&self.db);
        let mut transaction = Transaction::new(db.as_ref());
        transaction.begin()
            && db.execute("DROP TABLE IF EXISTS ie7_logins")
            && db.execute("DROP TABLE IF EXISTS logins")
            && transaction.commit()
    }

    /// `MigrateToVersion105DropIbansTable`.
    fn migrate_to_version105_drop_ibans_table(&self) -> bool {
        self.db.execute("DROP TABLE IF EXISTS ibans")
    }

    /// `MigrateToVersion154DropPlusAddressTables`.
    fn migrate_to_version154_drop_plus_address_tables(&self) -> bool {
        let db = Rc::clone(&self.db);
        let mut transaction = Transaction::new(db.as_ref());
        transaction.begin()
            && db.execute("DROP TABLE IF EXISTS plus_addresses")
            && db.execute("DROP TABLE IF EXISTS plus_address_sync_model_type_state")
            && db.execute("DROP TABLE IF EXISTS plus_address_sync_entity_metadata")
            && transaction.commit()
    }

    /// `BeginTransaction()`: only without the scoped-transaction feature.
    pub fn begin_transaction(&self) {
        if !self.options.use_scoped_transaction {
            self.db.begin_transaction();
        }
    }

    /// `CommitTransaction()`: only without the scoped-transaction feature.
    pub fn commit_transaction(&self) {
        if !self.options.use_scoped_transaction {
            self.db.commit_transaction();
        }
    }

    /// `AcquireTransaction()`. With the scoped-transaction feature, begins a
    /// transaction; `None` if the feature is off or the transaction did not
    /// begin.
    ///
    /// # Panics
    ///
    /// Panics in debug builds if a transaction is already active, as the C++
    /// `DCHECK` does.
    pub fn acquire_transaction(&self) -> Option<Transaction<'_>> {
        if self.options.use_scoped_transaction {
            debug_assert!(!self.db.has_active_transactions());
            let mut transaction = Transaction::new(self.db.as_ref());
            if transaction.begin() {
                return Some(transaction);
            }
        }
        None
    }

    /// `GetDiagnosticInfo(extended_error, statement)`.
    pub fn get_diagnostic_info(&self, extended_error: i32, statement: Option<&str>) -> String {
        self.db.get_diagnostic_info(extended_error, statement)
    }

    /// `GetSQLConnection()`.
    pub fn get_sql_connection(&self) -> &dyn WebSqlConnection {
        self.db.as_ref()
    }
}

impl Drop for WebDatabase {
    fn drop(&mut self) {
        for table in &mut self.tables {
            table.shutdown();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::web_database_table::WebDatabaseTableBase;
    use std::cell::{Cell, RefCell};

    /// A connection that records the statements and keeps the version numbers.
    /// The `fail_*` flags make one step of `Init` fail, in place of the real
    /// file conditions that the C++ tests create.
    #[derive(Default)]
    struct FakeConnection {
        version: Cell<i32>,
        compatible_version: Cell<i32>,
        statements: RefCell<Vec<String>>,
        fail_raze: Cell<bool>,
        fail_meta_table_init: Cell<bool>,
        fail_commit: Cell<bool>,
    }

    impl Database for FakeConnection {
        fn is_open(&self) -> bool {
            true
        }
        fn execute(&self, sql: &str) -> bool {
            self.statements.borrow_mut().push(sql.to_owned());
            true
        }
        fn is_valid(&self, _sql: &str) -> bool {
            true
        }
        fn run(&self, _sql: &str, _parameters: &[third_party_api::sql::Value]) -> bool {
            true
        }
        fn query(
            &self,
            _sql: &str,
            _parameters: &[third_party_api::sql::Value],
            _row: &mut dyn FnMut(&[third_party_api::sql::Value]) -> bool,
        ) -> bool {
            true
        }
        fn does_table_exist(&self, _name: &str) -> bool {
            false
        }
        fn does_column_exist(&self, _table: &str, _column: &str) -> bool {
            false
        }
        fn last_change_count(&self) -> i64 {
            0
        }
        fn begin_transaction(&self) -> bool {
            true
        }
        fn commit_transaction(&self) -> bool {
            !self.fail_commit.get()
        }
        fn rollback_transaction(&self) {}
        fn raze_and_poison(&self) -> bool {
            true
        }
        fn close(&self) {}
        fn version_number(&self) -> i32 {
            self.version.get()
        }
        fn set_version_number(&self, version: i32) -> bool {
            self.version.set(version);
            true
        }
        fn compatible_version_number(&self) -> i32 {
            self.compatible_version.get()
        }
        fn set_compatible_version_number(&self, version: i32) -> bool {
            self.compatible_version.set(version);
            true
        }
    }

    impl WebSqlConnection for FakeConnection {
        fn set_error_callback(&self, _callback: Rc<dyn Fn(i32)>) {}
        fn open(&self, _path: &Path) -> bool {
            true
        }
        fn open_in_memory(&self) -> bool {
            true
        }
        fn raze_if_incompatible(&self, _lowest: i32, _current: i32) -> bool {
            !self.fail_raze.get()
        }
        fn meta_table_init(&self, version: i32, compatible_version: i32) -> bool {
            if self.fail_meta_table_init.get() {
                return false;
            }
            if self.version.get() == 0 {
                self.version.set(version);
                self.compatible_version.set(compatible_version);
            }
            true
        }
        fn get_diagnostic_info(&self, extended_error: i32, _statement: Option<&str>) -> String {
            format!("error {extended_error}")
        }
        fn has_active_transactions(&self) -> bool {
            false
        }
    }

    fn database(connection: &Rc<FakeConnection>, histograms: &Histograms) -> WebDatabase {
        let shared: Rc<dyn WebSqlConnection> = Rc::clone(connection) as Rc<dyn WebSqlConnection>;
        WebDatabase::new(shared, WebDatabaseOptions::default(), histograms.clone())
    }

    #[test]
    fn fresh_database_initializes_at_current_version() {
        let connection = Rc::new(FakeConnection::default());
        let histograms = Histograms::default();
        let mut db = database(&connection, &histograms);
        assert_eq!(InitStatus::Ok, db.init(Path::new(IN_MEMORY_PATH), None));
        assert_eq!(CURRENT_VERSION_NUMBER, connection.version.get());
        assert_eq!(
            COMPATIBLE_VERSION_NUMBER,
            connection.compatible_version.get()
        );
        assert_eq!(
            1,
            histograms.count(INIT_RESULT_HISTOGRAM, InitResult::Success as i64)
        );
        assert!(connection.statements.borrow().is_empty());
    }

    #[test]
    fn old_database_migrates_one_version_at_a_time() {
        let connection = Rc::new(FakeConnection::default());
        connection.version.set(100);
        connection.compatible_version.set(100);
        let histograms = Histograms::default();
        let mut db = database(&connection, &histograms);
        assert_eq!(InitStatus::Ok, db.init(Path::new("/unused"), None));
        assert_eq!(CURRENT_VERSION_NUMBER, connection.version.get());
        // Versions 105 and 154 change the compatible version, and later ones do not.
        assert_eq!(154, connection.compatible_version.get());
        assert_eq!(
            vec![
                "DROP TABLE IF EXISTS ibans".to_owned(),
                "DROP TABLE IF EXISTS plus_addresses".to_owned(),
                "DROP TABLE IF EXISTS plus_address_sync_model_type_state".to_owned(),
                "DROP TABLE IF EXISTS plus_address_sync_entity_metadata".to_owned(),
            ],
            *connection.statements.borrow()
        );
        let succeeded = histograms.total(SUCCEEDED_MIGRATION_HISTOGRAM);
        assert_eq!(
            usize::try_from(CURRENT_VERSION_NUMBER - 100).unwrap_or(0),
            succeeded
        );
    }

    #[test]
    fn migration_at_154_drops_plus_address_tables_and_sets_compatible_version() {
        let connection = Rc::new(FakeConnection::default());
        connection.version.set(150);
        connection.compatible_version.set(150);
        let histograms = Histograms::default();
        let mut db = database(&connection, &histograms);
        assert_eq!(InitStatus::Ok, db.init(Path::new("/unused"), None));
        let statements = connection.statements.borrow();
        assert!(statements.contains(&"DROP TABLE IF EXISTS plus_addresses".to_owned()));
        assert!(!statements.contains(&"DROP TABLE IF EXISTS ibans".to_owned()));
        assert_eq!(154, connection.compatible_version.get());
    }

    #[test]
    fn table_is_found_by_type_key_and_replaced() {
        struct Table(WebDatabaseTableBase);
        impl WebDatabaseTable for Table {
            fn get_type_key(&self) -> crate::web_database_table::TypeKey {
                std::any::TypeId::of::<Table>()
            }
            fn base(&self) -> &WebDatabaseTableBase {
                &self.0
            }
            fn base_mut(&mut self) -> &mut WebDatabaseTableBase {
                &mut self.0
            }
            fn create_tables_if_necessary(&mut self) -> bool {
                true
            }
            fn migrate_to_version(&mut self, _version: i32, _update: &mut bool) -> bool {
                true
            }
        }
        let connection = Rc::new(FakeConnection::default());
        let mut db = database(&connection, &Histograms::default());
        db.add_table(Box::new(Table(WebDatabaseTableBase::new())));
        db.add_table(Box::new(Table(WebDatabaseTableBase::new())));
        assert_eq!(1, db.tables.len());
        let _ = db.get_table(std::any::TypeId::of::<Table>());
    }

    /// A table whose create and migrate steps succeed or fail as set. The
    /// C++ tests use fake tables of the same kind.
    struct ScriptedTable {
        base: WebDatabaseTableBase,
        create_ok: bool,
        migrate_ok: bool,
    }

    impl WebDatabaseTable for ScriptedTable {
        fn get_type_key(&self) -> crate::web_database_table::TypeKey {
            std::any::TypeId::of::<ScriptedTable>()
        }
        fn base(&self) -> &WebDatabaseTableBase {
            &self.base
        }
        fn base_mut(&mut self) -> &mut WebDatabaseTableBase {
            &mut self.base
        }
        fn create_tables_if_necessary(&mut self) -> bool {
            self.create_ok
        }
        fn migrate_to_version(&mut self, _version: i32, _update: &mut bool) -> bool {
            self.migrate_ok
        }
    }

    fn scripted_table(create_ok: bool, migrate_ok: bool) -> Box<dyn WebDatabaseTable> {
        Box::new(ScriptedTable {
            base: WebDatabaseTableBase::new(),
            create_ok,
            migrate_ok,
        })
    }

    /// Runs `Init` on a fresh connection that fails at the step `setup` picks,
    /// and returns the status with the recorded init results.
    fn init_with(setup: impl FnOnce(&FakeConnection, &mut WebDatabase)) -> (InitStatus, Vec<i64>) {
        let connection = Rc::new(FakeConnection::default());
        let histograms = Histograms::default();
        let mut db = database(&connection, &histograms);
        setup(&connection, &mut db);
        let status = db.init(Path::new("/unused"), None);
        (status, histograms.samples(INIT_RESULT_HISTOGRAM))
    }

    #[test]
    fn default_options_match_the_cpp_constructor() {
        let options = WebDatabaseOptions::default();
        assert_eq!(2048, options.page_size);
        assert_eq!(32, options.cache_size);
        assert!(!options.wal_mode);
        assert!(!options.use_scoped_transaction);
    }

    #[test]
    fn init_failure_could_not_raze_incompatible_version() {
        // InitFailureCouldNotRazeIncompatibleVersion: the raze step fails.
        let (status, samples) = init_with(|connection, _| connection.fail_raze.set(true));
        assert_eq!(InitStatus::Failure, status);
        assert_eq!(
            vec![InitResult::CouldNotRazeIncompatibleVersion as i64],
            samples
        );
    }

    #[test]
    fn init_failure_meta_table_init_failed() {
        // InitFailureMetaTableInitFailed: the meta table cannot be set up.
        let (status, samples) =
            init_with(|connection, _| connection.fail_meta_table_init.set(true));
        assert_eq!(InitStatus::Failure, status);
        assert_eq!(vec![InitResult::MetaTableInitFailed as i64], samples);
    }

    #[test]
    fn init_failure_migration_error() {
        // InitFailureMigrationError: a database at the deprecated version plus
        // one needs migration, and the table fails to migrate to version 84.
        let connection = Rc::new(FakeConnection::default());
        connection.version.set(DEPRECATED_VERSION_NUMBER + 1);
        connection
            .compatible_version
            .set(DEPRECATED_VERSION_NUMBER + 1);
        let histograms = Histograms::default();
        let mut db = database(&connection, &histograms);
        db.add_table(scripted_table(true, false));
        assert_eq!(InitStatus::Failure, db.init(Path::new("/unused"), None));
        assert_eq!(
            vec![InitResult::MigrationError as i64],
            histograms.samples(INIT_RESULT_HISTOGRAM)
        );
        assert_eq!(
            vec![i64::from(DEPRECATED_VERSION_NUMBER + 2)],
            histograms.samples(FAILED_MIGRATION_HISTOGRAM)
        );
    }

    #[test]
    fn init_failure_failed_to_create_table() {
        // InitFailureFailedToCreateTable: a table cannot create its tables.
        let connection = Rc::new(FakeConnection::default());
        let histograms = Histograms::default();
        let mut db = database(&connection, &histograms);
        db.add_table(scripted_table(false, true));
        assert_eq!(InitStatus::Failure, db.init(Path::new("/unused"), None));
        assert_eq!(
            vec![InitResult::FailedToCreateTable as i64],
            histograms.samples(INIT_RESULT_HISTOGRAM)
        );
    }

    #[test]
    fn init_failure_failed_to_commit_init_transaction() {
        // InitFailureFailedToCommitInitTransaction: the commit at the end of
        // Init fails.
        let (status, samples) = init_with(|connection, _| connection.fail_commit.set(true));
        assert_eq!(InitStatus::Failure, status);
        assert_eq!(
            vec![InitResult::FailedToCommitInitTransaction as i64],
            samples
        );
    }
}
