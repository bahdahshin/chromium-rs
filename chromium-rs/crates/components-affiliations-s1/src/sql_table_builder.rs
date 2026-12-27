// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/affiliations/core/browser/sql_table_builder.{h,cc}`.
//!
//! The C++ `sql::Database*` is an `&Rc<dyn DatabaseHost>` here, and the
//! `sql::Statement` and `sql::Transaction` are the types of `sql-s2`.
//!
//! The C++ `DCHECK`s are `debug_assert!`s. The C++ `base::RepeatingCallback`
//! is an optional `Fn`.

use std::collections::BTreeSet;
use std::rc::Rc;

use sql_s2::database::DatabaseHost;
use sql_s2::statement::Statement;
use sql_s2::transaction::Transaction;

/// `SQLTableBuilder::kInvalidVersion`: "no version", and also the value of
/// `max_version` for a column or index that is still present.
pub const INVALID_VERSION: u32 = u32::MAX;

/// The `base::RepeatingCallback<bool(sql::Database*, unsigned)>` that
/// `migrate_from` runs after each step. It gets the database and the version
/// reached, and returns false to abort the migration.
pub type PostMigrationStepCallback<'a> = dyn Fn(&Rc<dyn DatabaseHost>, u32) -> bool + 'a;

/// `SQLTableBuilder::Column`: one column across all versions.
#[derive(Clone, Debug, PartialEq)]
struct Column {
    name: String,
    /// The C++ member `type`.
    column_type: String,
    /// If not empty, the column is a foreign key to the primary key of
    /// `parent_table`.
    parent_table: String,
    /// Whether this column is the table's PRIMARY KEY.
    is_primary_key: bool,
    /// Whether this column is part of the table's UNIQUE constraint.
    part_of_unique_key: bool,
    /// The first version this column is part of.
    min_version: u32,
    /// The last version this column is part of. `INVALID_VERSION` means it is
    /// part of all versions since `min_version`.
    max_version: u32,
    /// Set for the added column of a rename: it gets the data of its
    /// predecessor. Otherwise the column is filled with the default on creation.
    gets_previous_data: bool,
}

/// `SQLTableBuilder::Index`: one index across all versions.
#[derive(Clone, Debug, PartialEq)]
struct Index {
    name: String,
    /// The names of the columns the index is built from.
    columns: Vec<String>,
    /// The first version this index is part of.
    min_version: u32,
    /// The last version this index is part of. `INVALID_VERSION` means it is
    /// part of all versions since `min_version`.
    max_version: u32,
}

/// `affiliations::SQLTableBuilder`: represents the versioned evolution of a
/// SQLite table, and generates the statements that create and migrate it.
///
/// Usage: describe the versions with the `add_*`, `rename_column`,
/// `drop_column` and `add_index` methods, and seal each version with
/// `seal_version`. Then `migrate_from` moves an existing table to the latest
/// sealed version, and `create_table` creates a new one.
#[derive(Debug)]
pub struct SQLTableBuilder {
    /// Last sealed version, `INVALID_VERSION` means "none".
    sealed_version: u32,
    /// Columns of the table, across all versions.
    columns: Vec<Column>,
    /// Indices of the table, across all versions.
    indices: Vec<Index>,
    /// The name of the table.
    table_name: String,
}

/// Appends `name` to `list_of_names`, separating items with ", ".
fn append(name: &str, list_of_names: &mut String) {
    if list_of_names.is_empty() {
        list_of_names.push_str(name);
    } else {
        list_of_names.push_str(", ");
        list_of_names.push_str(name);
    }
}

/// Returns true iff the foreign keys can be safely re-enabled on the database.
/// Each violation is written to the error output, as `LOG(ERROR)` does.
fn check_foreign_key_constraints(db: &Rc<dyn DatabaseHost>) -> bool {
    let mut stmt = Statement::from_ref(db.get_unique_statement("PRAGMA foreign_key_check"));
    let mut ret = true;
    while stmt.step() {
        ret = false;
        let columns: Vec<String> = (0..4)
            .map(|i| String::from_utf8_lossy(&stmt.column_string_view(i)).into_owned())
            .collect();
        eprintln!(
            "Foreign key violation {}, {}, {}, {}",
            columns[0], columns[1], columns[2], columns[3]
        );
    }
    ret
}

/// The suffix of a column definition: a primary key, or a foreign key to
/// `parent_table`.
fn compute_column_suffix(is_primary_key: bool, parent_table: &str) -> String {
    debug_assert!(!is_primary_key || parent_table.is_empty());
    if is_primary_key {
        return " PRIMARY KEY AUTOINCREMENT".to_string();
    }
    let mut suffix = String::new();
    if !parent_table.is_empty() {
        debug_assert!(!is_primary_key);
        suffix += " REFERENCES ";
        suffix += parent_table;
        suffix += " ON UPDATE CASCADE ON DELETE CASCADE DEFERRABLE INITIALLY DEFERRED";
    }
    suffix
}

impl SQLTableBuilder {
    /// `SQLTableBuilder(const std::string& table_name)`: creates the builder
    /// for an arbitrary table name.
    pub fn new(table_name: &str) -> Self {
        Self {
            sealed_version: INVALID_VERSION,
            columns: Vec::new(),
            indices: Vec::new(),
            table_name: table_name.to_string(),
        }
    }

    /// `AddColumn`: adds a column with `name` and `type` to the table
    /// description. `name` must not have been added to the table in this
    /// version before.
    pub fn add_column(&mut self, name: &str, column_type: &str) {
        debug_assert!(self.find_last_column_by_name(name).is_none());
        self.columns.push(Column {
            name: name.to_string(),
            column_type: column_type.to_string(),
            parent_table: String::new(),
            is_primary_key: false,
            part_of_unique_key: false,
            min_version: self.sealed_version.wrapping_add(1),
            max_version: INVALID_VERSION,
            gets_previous_data: false,
        });
    }

    /// `AddPrimaryKeyColumn`: as `add_column`, but also adds the column to the
    /// primary key. The column is `INTEGER` and AUTO INCREMENT. It can be
    /// called only once.
    pub fn add_primary_key_column(&mut self, name: &str) {
        debug_assert!(self.columns.iter().all(|column| !column.is_primary_key));
        self.add_column(name, "INTEGER");
        if let Some(last) = self.columns.last_mut() {
            last.is_primary_key = true;
        }
    }

    /// `AddColumnToUniqueKey`: as `add_column`, but also adds the column to the
    /// unique key of the table.
    pub fn add_column_to_unique_key(&mut self, name: &str, column_type: &str) {
        self.add_column(name, column_type);
        if let Some(last) = self.columns.last_mut() {
            last.part_of_unique_key = true;
        }
    }

    /// `AddColumnToUniqueKey` with a foreign key: as above, and the column
    /// references `parent_table`. An implicit index named `index_name` is
    /// created on it.
    pub fn add_column_to_unique_key_with_parent(
        &mut self,
        name: &str,
        column_type: &str,
        parent_table: &str,
        index_name: &str,
    ) {
        self.add_column_to_unique_key(name, column_type);
        let column_name = match self.columns.last_mut() {
            Some(last) => {
                last.parent_table = parent_table.to_string();
                last.name.clone()
            }
            None => return,
        };
        self.add_index(index_name, vec![column_name]);
    }

    /// `RenameColumn`: renames column `old_name` to `new_name`. `new_name` must
    /// not exist already, `old_name` must have been added in the past, and no
    /// index in this version may reference `old_name`.
    pub fn rename_column(&mut self, old_name: &str, new_name: &str) {
        let Some(old_index) = self.find_last_column_by_name(old_name) else {
            debug_assert!(false, "RenameColumn: no column {old_name}");
            return;
        };
        if old_name == new_name {
            // The easy case.
            return;
        }
        debug_assert!(self.find_last_column_by_name(new_name).is_none());
        // Check there is no index in the current version that references
        // `old_name`.
        debug_assert!(!self.indices.iter().any(|index| {
            index.max_version == INVALID_VERSION && index.columns.iter().any(|c| c == old_name)
        }));
        // Migrating a foreign key can be supported, but the index on it is to
        // be updated.
        debug_assert!(self.columns[old_index].parent_table.is_empty());

        if self.sealed_version != INVALID_VERSION
            && self.columns[old_index].min_version <= self.sealed_version
        {
            // This column exists in the last sealed version. Therefore it cannot
            // be just replaced: it is kept, for generating the migration code.
            let old = &self.columns[old_index];
            let new_column = Column {
                name: new_name.to_string(),
                column_type: old.column_type.clone(),
                parent_table: old.parent_table.clone(),
                is_primary_key: old.is_primary_key,
                part_of_unique_key: old.part_of_unique_key,
                min_version: self.sealed_version.wrapping_add(1),
                max_version: INVALID_VERSION,
                gets_previous_data: true,
            };
            let sealed = self.sealed_version;
            self.columns[old_index].max_version = sealed;
            // The new column goes right after the old one.
            self.columns.insert(old_index + 1, new_column);
        } else {
            // This column was just introduced in the currently unsealed version.
            // To rename it, it is enough to modify its entry.
            self.columns[old_index].name = new_name.to_string();
        }
    }

    /// `DropColumn`: removes column `name`. `name` must have been added in the
    /// past, and no index in this version may reference it.
    pub fn drop_column(&mut self, name: &str) {
        let Some(column_index) = self.find_last_column_by_name(name) else {
            debug_assert!(false, "DropColumn: no column {name}");
            return;
        };
        // Check there is no index in the current version that references `name`.
        debug_assert!(!self.indices.iter().any(|index| {
            index.max_version == INVALID_VERSION && index.columns.iter().any(|c| c == name)
        }));

        if self.sealed_version != INVALID_VERSION
            && self.columns[column_index].min_version <= self.sealed_version
        {
            // This column exists in the last sealed version. Therefore it cannot
            // be just deleted: it is kept, for generating the migration code.
            self.columns[column_index].max_version = self.sealed_version;
        } else {
            // This column was just introduced in the currently unsealed version.
            // It can be erased.
            self.columns.remove(column_index);
        }
    }

    /// `AddIndex`: adds an index named `name` on `columns` to the table
    /// description. `name` must not have been added before. `columns` must be
    /// non-empty and unique, and each must exist in the current version.
    pub fn add_index(&mut self, name: &str, columns: Vec<String>) {
        debug_assert!(!columns.is_empty());
        // Check if all entries of `columns` are unique.
        debug_assert_eq!(columns.iter().collect::<BTreeSet<_>>().len(), columns.len());
        // `name` must not have been added before.
        debug_assert!(self.find_last_index_by_name(name).is_none());
        // Check that all referenced columns are present in the last version. The
        // last version need not be sealed.
        debug_assert!(columns.iter().all(|column_name| {
            self.columns
                .iter()
                .any(|col| col.name == *column_name && col.max_version == INVALID_VERSION)
        }));
        self.indices.push(Index {
            name: name.to_string(),
            columns,
            min_version: self.sealed_version.wrapping_add(1),
            max_version: INVALID_VERSION,
        });
    }

    /// `SealVersion`: increments the version counter and marks the current
    /// state of the table as that version. Returns the sealed version.
    pub fn seal_version(&mut self) -> u32 {
        self.sealed_version = self.sealed_version.wrapping_add(1);
        self.sealed_version
    }

    /// `MigrateFrom`: assuming that `db` has the table in the state of version
    /// `old_version`, migrates it to the current version, which must be sealed.
    /// Returns true on success.
    ///
    /// `post_migration_step_callback` runs after each migration step, with the
    /// database and the version reached. Returning false aborts the migration.
    pub fn migrate_from(
        &self,
        old_version: u32,
        db: &Rc<dyn DatabaseHost>,
        post_migration_step_callback: Option<&PostMigrationStepCallback<'_>>,
    ) -> bool {
        let mut version = old_version;
        while version < self.sealed_version {
            if !self.migrate_to_next_from(version, db) {
                return false;
            }
            if let Some(callback) = post_migration_step_callback {
                if !callback(db, version.wrapping_add(1)) {
                    return false;
                }
            }
            version += 1;
        }
        true
    }

    /// `CreateTable`: if `db` already has the table, does nothing and returns
    /// true. Otherwise creates the table in the state of the current version,
    /// which must be sealed. Returns true on success. `add_column_to_unique_key`
    /// must have been called before the first use, unless there is a primary key.
    pub fn create_table(&self, db: &Rc<dyn DatabaseHost>) -> bool {
        debug_assert!(self.is_version_last_and_sealed(self.sealed_version));
        if db.does_table_exist(&self.table_name) {
            return true;
        }

        let constraints = self.compute_constraints(self.sealed_version);
        debug_assert!(
            !constraints.is_empty() || self.columns.iter().any(|column| column.is_primary_key)
        );

        // Names and types of the current columns.
        let mut names = String::new();
        for column in &self.columns {
            if self.is_column_in_last_version(column) {
                let suffix = compute_column_suffix(column.is_primary_key, &column.parent_table);
                append(
                    &format!("{} {}{}", column.name, column.column_type, suffix),
                    &mut names,
                );
            }
        }

        // The CREATE INDEX statements for the current indices.
        let mut create_index_sqls: Vec<String> = Vec::new();
        for index in &self.indices {
            if self.is_index_in_last_version(index) {
                create_index_sqls.push(format!(
                    "CREATE INDEX {} ON {} ({})",
                    index.name,
                    self.table_name,
                    index.columns.join(", ")
                ));
            }
        }

        let create_table_statement = if constraints.is_empty() {
            format!("CREATE TABLE {} ({})", self.table_name, names)
        } else {
            format!(
                "CREATE TABLE {} ({}, {})",
                self.table_name, names, constraints
            )
        };

        let mut transaction = Transaction::new(db);
        transaction.begin()
            && db.execute(&create_table_statement)
            && create_index_sqls.iter().all(|sql| db.execute(sql))
            && transaction.commit()
    }

    /// `ListAllColumnNames`: the comma-separated names of all columns of the
    /// last version. The last version must be sealed.
    pub fn list_all_column_names(&self) -> String {
        debug_assert!(self.is_version_last_and_sealed(self.sealed_version));
        let mut result = String::new();
        for column in &self.columns {
            if self.is_column_in_last_version(column) {
                append(&column.name, &mut result);
            }
        }
        result
    }

    /// `ListAllNonuniqueKeyNames`: as `list_all_column_names`, but only for the
    /// columns that are part of neither the PRIMARY KEY nor the UNIQUE
    /// constraint, and each name is followed by " = ?".
    pub fn list_all_nonunique_key_names(&self) -> String {
        debug_assert!(self.is_version_last_and_sealed(self.sealed_version));
        let mut result = String::new();
        for column in &self.columns {
            if self.is_column_in_last_version(column)
                && !(column.is_primary_key || column.part_of_unique_key)
            {
                append(&format!("{}=?", column.name), &mut result);
            }
        }
        result
    }

    /// `ListAllUniqueKeyNames`: the unique key names without the primary key,
    /// separated by " AND ", each followed by "=?".
    pub fn list_all_unique_key_names(&self) -> String {
        debug_assert!(self.is_version_last_and_sealed(self.sealed_version));
        let mut result = String::new();
        for column in &self.columns {
            if self.is_column_in_last_version(column) && column.part_of_unique_key {
                if !result.is_empty() {
                    result += " AND ";
                }
                result += &column.name;
                result += "=?";
            }
        }
        result
    }

    /// `AllPrimaryKeyNames`: the names of all PRIMARY KEY columns of the last
    /// version. The last version must be sealed. There is at most one.
    pub fn all_primary_key_names(&self) -> Vec<&str> {
        debug_assert!(self.is_version_last_and_sealed(self.sealed_version));
        let result: Vec<&str> = self
            .columns
            .iter()
            .filter(|column| self.is_column_in_last_version(column) && column.is_primary_key)
            .map(|column| column.name.as_str())
            .collect();
        debug_assert!(result.len() < 2);
        result
    }

    /// `NumberOfColumns`: the number of columns of the last version. The last
    /// version must be sealed.
    pub fn number_of_columns(&self) -> usize {
        debug_assert!(self.is_version_last_and_sealed(self.sealed_version));
        self.columns
            .iter()
            .filter(|column| self.is_column_in_last_version(column))
            .count()
    }

    /// `TableName`: the name of the table.
    pub fn table_name(&self) -> String {
        self.table_name.clone()
    }

    /// `ComputeConstraints`: the SQL table constraints for `version`.
    fn compute_constraints(&self, version: u32) -> String {
        let mut unique_key = String::new();
        for column in &self.columns {
            // Ignore dropped columns.
            if column.max_version < version {
                continue;
            }
            // Ignore columns from future versions.
            if column.min_version > version {
                continue;
            }
            if column.part_of_unique_key {
                append(&column.name, &mut unique_key);
            }
        }
        let mut constraints = String::new();
        if !unique_key.is_empty() {
            append(&format!("UNIQUE ({unique_key})"), &mut constraints);
        }
        constraints
    }

    /// `MigrateToNextFrom`: assuming that `db` has the table in the state of
    /// `old_version`, migrates it to `old_version + 1`.
    fn migrate_to_next_from(&self, old_version: u32, db: &Rc<dyn DatabaseHost>) -> bool {
        debug_assert!(old_version < self.sealed_version);
        debug_assert!(self.is_version_last_and_sealed(self.sealed_version));

        // Names of columns from the old version whose values are copied. Only
        // the names, without types.
        let mut old_names_of_existing_columns_without_types = String::new();
        // Names of columns in the new version, except for the added ones.
        let mut new_names_of_existing_columns = String::new();
        // The same, without types.
        let mut new_names_of_existing_columns_without_types = String::new();
        // Names of the added columns.
        let mut names_of_new_columns_list: Vec<String> = Vec::new();
        // A temporary table is needed if columns are dropped or renamed, because
        // one SQLite command cannot do that.
        let mut needs_temp_table = false;
        let mut has_primary_key = false;

        let mut i = 0;
        while i < self.columns.len() {
            let column = &self.columns[i];
            if column.max_version == old_version {
                // This column was deleted after `old_version`. It can have two
                // reasons:
                needs_temp_table = true;
                let next_column = self.columns.get(i + 1);
                if let Some(next_column) = next_column.filter(|next| next.gets_previous_data) {
                    // (1) The column is being renamed.
                    debug_assert_eq!(column.column_type, next_column.column_type);
                    debug_assert_eq!(column.parent_table, next_column.parent_table);
                    debug_assert_ne!(column.name, next_column.name);
                    append(
                        &column.name,
                        &mut old_names_of_existing_columns_without_types,
                    );
                    append(
                        &format!("{} {}", next_column.name, next_column.column_type),
                        &mut new_names_of_existing_columns,
                    );
                    append(
                        &next_column.name,
                        &mut new_names_of_existing_columns_without_types,
                    );
                    // Skip next_column: it is handled here.
                    i += 1;
                } else {
                    // (2) The column is being dropped.
                }
            } else if column.min_version == old_version.wrapping_add(1) {
                // This column was added after `old_version`.
                if column.is_primary_key || column.part_of_unique_key {
                    needs_temp_table = true;
                }
                if column.is_primary_key {
                    has_primary_key = true;
                }
                let suffix = compute_column_suffix(column.is_primary_key, &column.parent_table);
                names_of_new_columns_list
                    .push(format!("{} {}{}", column.name, column.column_type, suffix));
            } else if column.min_version <= old_version
                && (column.max_version == INVALID_VERSION || column.max_version > old_version)
            {
                if column.is_primary_key {
                    has_primary_key = true;
                }
                let suffix = compute_column_suffix(column.is_primary_key, &column.parent_table);
                // This column stays.
                append(
                    &column.name,
                    &mut old_names_of_existing_columns_without_types,
                );
                append(
                    &format!("{} {}{}", column.name, column.column_type, suffix),
                    &mut new_names_of_existing_columns,
                );
                append(
                    &column.name,
                    &mut new_names_of_existing_columns_without_types,
                );
            }
            i += 1;
        }

        if old_names_of_existing_columns_without_types.is_empty() {
            // The table did not exist in this version, so there is nothing to
            // migrate.
            return true;
        }

        if needs_temp_table {
            // Following the instructions from
            // https://www.sqlite.org/lang_altertable.html#otheralter, this works
            // around the fact that SQLite cannot drop or rename columns. A new
            // table is built with the new column names, the data of all but the
            // dropped columns is copied into it, and it is renamed to the
            // current one.
            let constraints = self.compute_constraints(old_version.wrapping_add(1));
            debug_assert!(has_primary_key || !constraints.is_empty());
            let temp_table_name = format!("temp_{}", self.table_name);

            let mut names_of_all_columns = new_names_of_existing_columns.clone();
            for new_column in &names_of_new_columns_list {
                append(new_column, &mut names_of_all_columns);
            }

            if !db.execute("PRAGMA foreign_keys = OFF") {
                return false;
            }

            let create_table_statement = if constraints.is_empty() {
                format!("CREATE TABLE {temp_table_name} ({names_of_all_columns})")
            } else {
                format!("CREATE TABLE {temp_table_name} ({names_of_all_columns}, {constraints})")
            };

            let mut transaction = Transaction::new(db);
            if !(transaction.begin()
                && db.execute(&create_table_statement)
                && db.execute(&format!(
                    "INSERT OR REPLACE INTO {} ({}) SELECT {} FROM {}",
                    temp_table_name,
                    new_names_of_existing_columns_without_types,
                    old_names_of_existing_columns_without_types,
                    self.table_name
                ))
                && db.execute(&format!("DROP TABLE {}", self.table_name))
                && db.execute(&format!(
                    "ALTER TABLE {} RENAME TO {}",
                    temp_table_name, self.table_name
                ))
                && check_foreign_key_constraints(db)
                && transaction.commit()
                && db.execute("PRAGMA foreign_keys = ON"))
            {
                return false;
            }
        } else if !names_of_new_columns_list.is_empty() {
            // No new table was created, so the new columns are added here.
            let mut transaction = Transaction::new(db);
            if !(transaction.begin()
                && names_of_new_columns_list.iter().all(|name| {
                    db.execute(&format!(
                        "ALTER TABLE {} ADD COLUMN {}",
                        self.table_name, name
                    ))
                })
                && transaction.commit())
            {
                return false;
            }
        }

        self.migrate_indices_to_next_from(old_version, db)
    }

    /// `MigrateIndicesToNextFrom`: moves the indices of `db` to the state of
    /// `old_version + 1`.
    fn migrate_indices_to_next_from(&self, old_version: u32, db: &Rc<dyn DatabaseHost>) -> bool {
        debug_assert!(old_version < self.sealed_version);
        debug_assert!(self.is_version_last_and_sealed(self.sealed_version));

        let mut transaction = Transaction::new(db);
        if !transaction.begin() {
            return false;
        }
        for index in &self.indices {
            let sql = if index.max_version <= old_version {
                // The index is not supposed to exist in the new version.
                format!("DROP INDEX IF EXISTS {}", index.name)
            } else if index.min_version <= old_version.wrapping_add(1) {
                // The index is supposed to exist in the new version.
                format!(
                    "CREATE INDEX IF NOT EXISTS {} ON {} ({})",
                    index.name,
                    self.table_name,
                    index.columns.join(", ")
                )
            } else {
                continue;
            };
            if !db.execute(&sql) {
                return false;
            }
        }
        transaction.commit()
    }

    /// `FindLastColumnByName`: the position in `columns` of the last column
    /// called `name`, if there is one.
    fn find_last_column_by_name(&self, name: &str) -> Option<usize> {
        self.columns.iter().rposition(|column| column.name == name)
    }

    /// `FindLastIndexByName`: the position in `indices` of the last index called
    /// `name`, if there is one.
    fn find_last_index_by_name(&self, name: &str) -> Option<usize> {
        self.indices.iter().rposition(|index| index.name == name)
    }

    /// `IsVersionLastAndSealed`: whether the last version is `version` and it
    /// was sealed, with no table modification after the seal.
    fn is_version_last_and_sealed(&self, version: u32) -> bool {
        // Are all columns and indices added before the sealed version
        // (min_version <= sealed) and not deleted in the sealed version
        // (max_version != sealed)?
        let sealed = self.sealed_version;
        let is_last_sealed =
            |min_version: u32, max_version: u32| min_version <= sealed && max_version != sealed;
        sealed == version
            && self
                .columns
                .iter()
                .all(|column| is_last_sealed(column.min_version, column.max_version))
            && self
                .indices
                .iter()
                .all(|index| is_last_sealed(index.min_version, index.max_version))
    }

    /// `IsColumnInLastVersion`: whether `column` is present in the last version.
    /// The last version must be sealed.
    fn is_column_in_last_version(&self, column: &Column) -> bool {
        debug_assert!(self.is_version_last_and_sealed(self.sealed_version));
        column.min_version <= self.sealed_version
            && (column.max_version == INVALID_VERSION || column.max_version >= self.sealed_version)
    }

    /// `IsIndexInLastVersion`: whether `index` is present in the last version.
    /// The last version must be sealed.
    fn is_index_in_last_version(&self, index: &Index) -> bool {
        debug_assert!(self.is_version_last_and_sealed(self.sealed_version));
        index.min_version <= self.sealed_version
            && (index.max_version == INVALID_VERSION || index.max_version >= self.sealed_version)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeSet as Set;

    use chromium_base::time::TimeDelta;
    use sql_s1::sqlite_result_code_values::SqliteErrorCode;
    use sql_s1::statement_id::StatementId;
    use sql_s2::database::{SqliteStatement, StatementRef};

    /// A database that records the statements it is asked to run, and knows
    /// which tables exist. It is not SQLite: it stores no rows and no schema,
    /// so the tests here check the SQL text that the builder generates, and
    /// not the result in the database.
    #[derive(Default)]
    struct RecordingDatabase {
        executed: RefCell<Vec<String>>,
        tables: RefCell<Set<String>>,
    }

    /// A prepared statement with no rows: its first `step` is `SQLITE_DONE`.
    /// It is what `PRAGMA foreign_key_check` returns on a database with no
    /// violations.
    struct NoRowsStatement;

    /// `SQLITE_DONE`.
    const SQLITE_DONE: i32 = 101;

    impl SqliteStatement for NoRowsStatement {
        fn sql(&self) -> String {
            "PRAGMA foreign_key_check".to_string()
        }

        fn expanded_sql(&self) -> String {
            self.sql()
        }

        fn bind_parameter_count(&self) -> i32 {
            0
        }

        fn column_count(&self) -> i32 {
            4
        }

        fn data_count(&self) -> i32 {
            0
        }

        fn bind_null(&mut self, _index: i32) -> i32 {
            0
        }

        fn bind_int64(&mut self, _index: i32, _value: i64) -> i32 {
            0
        }

        fn bind_double(&mut self, _index: i32, _value: f64) -> i32 {
            0
        }

        fn bind_text(&mut self, _index: i32, _value: &[u8]) -> i32 {
            0
        }

        fn bind_blob(&mut self, _index: i32, _value: &[u8]) -> i32 {
            0
        }

        fn bind_zeroblob(&mut self, _index: i32, _size: i32) -> i32 {
            0
        }

        fn step(&mut self) -> i32 {
            SQLITE_DONE
        }

        fn reset(&mut self) -> i32 {
            0
        }

        fn clear_bindings(&mut self) -> i32 {
            0
        }

        fn column_type(&self, _column: i32) -> i32 {
            0
        }

        fn column_int64(&self, _column: i32) -> i64 {
            0
        }

        fn column_double(&self, _column: i32) -> f64 {
            0.0
        }

        fn column_text(&self, _column: i32) -> Vec<u8> {
            Vec::new()
        }

        fn column_blob(&self, _column: i32) -> Vec<u8> {
            Vec::new()
        }

        fn vm_steps(&mut self, _reset: bool) -> i32 {
            0
        }
    }

    impl DatabaseHost for RecordingDatabase {
        fn is_open(&self) -> bool {
            true
        }

        fn get_cached_statement(&self, _id: StatementId, _sql: &str) -> StatementRef {
            StatementRef::new(None, Some(Box::new(NoRowsStatement)), true)
        }

        fn get_unique_statement(&self, _sql: &str) -> StatementRef {
            StatementRef::new(None, Some(Box::new(NoRowsStatement)), true)
        }

        fn execute(&self, sql: &str) -> bool {
            self.executed.borrow_mut().push(sql.to_string());
            true
        }

        fn does_table_exist(&self, name: &str) -> bool {
            self.tables.borrow().contains(name)
        }

        fn raze(&self) -> bool {
            true
        }

        fn begin_transaction(&self) -> bool {
            true
        }

        fn commit_transaction(&self) -> bool {
            true
        }

        fn rollback_transaction(&self) {}

        fn on_sqlite_error(&self, _error_code: SqliteErrorCode, _statement: Option<&str>) {}

        fn release_cache_memory_if_needed(&self, _implicit_change_performed: bool) {}

        fn histogram_tag(&self) -> &str {
            ""
        }

        fn record_timing_histogram(&self, _name_prefix: &str, _elapsed: TimeDelta) {}

        fn uma_histogram_counts_10000(&self, _name: &str, _sample: i32) {}
    }

    fn as_host(db: &Rc<RecordingDatabase>) -> Rc<dyn DatabaseHost> {
        let host: Rc<dyn DatabaseHost> = db.clone();
        host
    }

    /// The fixture of the C++ `SQLTableBuilderTest`: a table with the
    /// `signon_realm` column in its unique key.
    fn fixture_builder() -> SQLTableBuilder {
        let mut builder = SQLTableBuilder::new("my_logins_table");
        builder.add_column_to_unique_key("signon_realm", "VARCHAR NOT NULL");
        builder
    }

    #[test]
    fn create_table_writes_the_columns_and_the_unique_key() {
        let mut builder = SQLTableBuilder::new("logins");
        builder.add_primary_key_column("id");
        builder.add_column("name", "VARCHAR");
        assert_eq!(builder.seal_version(), 0);
        let db = Rc::new(RecordingDatabase::default());
        assert!(builder.create_table(&as_host(&db)));
        assert_eq!(
            *db.executed.borrow(),
            vec!["CREATE TABLE logins (id INTEGER PRIMARY KEY AUTOINCREMENT, name VARCHAR)"]
        );
    }

    #[test]
    fn create_table_does_nothing_if_the_table_exists() {
        let mut builder = fixture_builder();
        builder.seal_version();
        let db = Rc::new(RecordingDatabase::default());
        db.tables.borrow_mut().insert("my_logins_table".to_string());
        assert!(builder.create_table(&as_host(&db)));
        assert!(db.executed.borrow().is_empty());
    }

    #[test]
    fn create_table_adds_indices_after_the_table() {
        let mut builder = SQLTableBuilder::new("t");
        builder.add_column_to_unique_key("a", "INTEGER");
        builder.add_index("t_a", vec!["a".to_string()]);
        builder.seal_version();
        let db = Rc::new(RecordingDatabase::default());
        assert!(builder.create_table(&as_host(&db)));
        assert_eq!(
            *db.executed.borrow(),
            vec![
                "CREATE TABLE t (a INTEGER, UNIQUE (a))".to_string(),
                "CREATE INDEX t_a ON t (a)".to_string(),
            ]
        );
    }

    #[test]
    fn migrate_adds_a_column_with_alter_table() {
        let mut builder = SQLTableBuilder::new("t");
        builder.add_column("a", "INTEGER");
        assert_eq!(builder.seal_version(), 0);
        builder.add_column("b", "TEXT");
        assert_eq!(builder.seal_version(), 1);
        let db = Rc::new(RecordingDatabase::default());
        assert!(builder.migrate_from(0, &as_host(&db), None));
        assert_eq!(
            *db.executed.borrow(),
            vec!["ALTER TABLE t ADD COLUMN b TEXT".to_string()]
        );
    }

    #[test]
    fn migrate_renames_a_column_through_a_temporary_table() {
        let mut builder = SQLTableBuilder::new("logins");
        builder.add_primary_key_column("id");
        builder.add_column("name", "VARCHAR");
        assert_eq!(builder.seal_version(), 0);
        builder.rename_column("name", "login");
        assert_eq!(builder.seal_version(), 1);
        let db = Rc::new(RecordingDatabase::default());
        assert!(builder.migrate_from(0, &as_host(&db), None));
        assert_eq!(
            *db.executed.borrow(),
            vec![
                "PRAGMA foreign_keys = OFF".to_string(),
                "CREATE TABLE temp_logins (id INTEGER PRIMARY KEY AUTOINCREMENT, login VARCHAR)"
                    .to_string(),
                "INSERT OR REPLACE INTO temp_logins (id, login) SELECT id, name FROM logins"
                    .to_string(),
                "DROP TABLE logins".to_string(),
                "ALTER TABLE temp_logins RENAME TO logins".to_string(),
                "PRAGMA foreign_keys = ON".to_string(),
            ]
        );
    }

    #[test]
    fn in_memory_queries_describe_the_last_version() {
        let mut builder = SQLTableBuilder::new("logins");
        builder.add_primary_key_column("id");
        builder.add_column("name", "VARCHAR");
        builder.add_column_to_unique_key("realm", "TEXT");
        builder.seal_version();
        assert_eq!(builder.list_all_column_names(), "id, name, realm");
        assert_eq!(builder.list_all_nonunique_key_names(), "name=?");
        assert_eq!(builder.list_all_unique_key_names(), "realm=?");
        assert_eq!(builder.all_primary_key_names(), vec!["id"]);
        assert_eq!(builder.number_of_columns(), 3);
        assert_eq!(builder.table_name(), "logins");
    }

    #[test]
    fn migrate_from_runs_the_callback_once_per_step() {
        let builder = {
            let mut builder = fixture_builder();
            assert_eq!(builder.seal_version(), 0);
            assert_eq!(builder.seal_version(), 1);
            builder
        };
        let calls = Cell::new(0);
        let callback = |db: &Rc<dyn DatabaseHost>, version: u32| {
            calls.set(calls.get() + 1);
            assert_eq!(version, 1);
            assert!(db.is_open());
            true
        };
        let db = Rc::new(RecordingDatabase::default());
        assert!(builder.migrate_from(0, &as_host(&db), Some(&callback)));
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn migrate_from_stops_when_the_callback_fails() {
        let builder = {
            let mut builder = fixture_builder();
            assert_eq!(builder.seal_version(), 0);
            assert_eq!(builder.seal_version(), 1);
            builder
        };
        let calls = Cell::new(0);
        let callback = |_db: &Rc<dyn DatabaseHost>, version: u32| {
            calls.set(calls.get() + 1);
            assert_eq!(version, 1);
            false
        };
        let db = Rc::new(RecordingDatabase::default());
        assert!(!builder.migrate_from(0, &as_host(&db), Some(&callback)));
        assert_eq!(calls.get(), 1);
    }

    /// The `CREATE TABLE` statement of `table` that `db` ran, if any. The C++
    /// tests ask a real database for its schema. Here the schema is the text
    /// that the builder generated, which is what `DoesColumnExist` and
    /// `IsColumnOfType` look at in SQLite.
    fn create_table_sql(db: &RecordingDatabase, table: &str) -> Option<String> {
        let prefix = format!("CREATE TABLE {table} (");
        db.executed
            .borrow()
            .iter()
            .find(|sql| sql.starts_with(&prefix))
            .cloned()
    }

    /// Whether `db` ran `sql`, as `DoesIndexExist` checks for an index.
    fn ran(db: &RecordingDatabase, sql: &str) -> bool {
        db.executed.borrow().iter().any(|executed| executed == sql)
    }

    /// The `SealVersion_0` case: a table with the unique key only.
    #[test]
    fn seal_version_0_creates_the_table_with_the_unique_key() {
        let mut builder = fixture_builder();
        assert_eq!(builder.seal_version(), 0);
        let db = Rc::new(RecordingDatabase::default());
        assert!(builder.migrate_from(0, &as_host(&db), None));
        assert!(builder.create_table(&as_host(&db)));
        assert_eq!(
            create_table_sql(&db, "my_logins_table").as_deref(),
            Some("CREATE TABLE my_logins_table (signon_realm VARCHAR NOT NULL, UNIQUE (signon_realm))")
        );
    }

    /// The `AddColumn` case.
    #[test]
    fn add_column_puts_the_column_in_the_table() {
        let mut builder = fixture_builder();
        builder.add_column("password_value", "BLOB");
        assert_eq!(builder.seal_version(), 0);
        let db = Rc::new(RecordingDatabase::default());
        assert!(builder.migrate_from(0, &as_host(&db), None));
        assert!(builder.create_table(&as_host(&db)));
        assert_eq!(
            create_table_sql(&db, "my_logins_table").as_deref(),
            Some(
                "CREATE TABLE my_logins_table (signon_realm VARCHAR NOT NULL, \
                 password_value BLOB, UNIQUE (signon_realm))"
            )
        );
    }

    /// The `AddIndex` case: the index is created after the table.
    #[test]
    fn add_index_creates_the_index() {
        let mut builder = fixture_builder();
        builder.add_index("my_logins_table_signon", vec!["signon_realm".to_string()]);
        assert_eq!(builder.seal_version(), 0);
        let db = Rc::new(RecordingDatabase::default());
        assert!(builder.migrate_from(0, &as_host(&db), None));
        assert!(builder.create_table(&as_host(&db)));
        assert!(create_table_sql(&db, "my_logins_table").is_some());
        assert!(ran(
            &db,
            "CREATE INDEX my_logins_table_signon ON my_logins_table (signon_realm)"
        ));
    }

    /// The `AddIndexOnMultipleColumns` case.
    #[test]
    fn add_index_on_multiple_columns_lists_both_columns() {
        let mut builder = fixture_builder();
        builder.add_column("column_1", "BLOB");
        builder.add_column("column_2", "BLOB");
        builder.add_index(
            "my_index",
            vec!["column_1".to_string(), "column_2".to_string()],
        );
        assert_eq!(builder.seal_version(), 0);
        let db = Rc::new(RecordingDatabase::default());
        assert!(builder.migrate_from(0, &as_host(&db), None));
        assert!(builder.create_table(&as_host(&db)));
        let table = create_table_sql(&db, "my_logins_table").expect("table");
        assert!(table.contains("column_1 BLOB"));
        assert!(table.contains("column_2 BLOB"));
        assert!(ran(
            &db,
            "CREATE INDEX my_index ON my_logins_table (column_1, column_2)"
        ));
    }

    /// The `RenameColumn_InSameVersion` case: the column is renamed before it
    /// is sealed, so it is just created with its new name.
    #[test]
    fn rename_column_in_the_same_version_creates_the_new_name() {
        let mut builder = fixture_builder();
        builder.add_column("old_name", "BLOB");
        builder.rename_column("old_name", "password_value");
        assert_eq!(builder.seal_version(), 0);
        let db = Rc::new(RecordingDatabase::default());
        assert!(builder.create_table(&as_host(&db)));
        let table = create_table_sql(&db, "my_logins_table").expect("table");
        assert!(!table.contains("old_name"));
        assert!(table.contains("password_value BLOB"));
    }

    /// The `RenameColumn_InNextVersion` case: the old column is kept in version
    /// 0 and is gone from version 1.
    #[test]
    fn rename_column_in_the_next_version_drops_the_old_name() {
        let mut builder = fixture_builder();
        builder.add_column("old_name", "BLOB");
        assert_eq!(builder.seal_version(), 0);
        builder.rename_column("old_name", "password_value");
        assert_eq!(builder.seal_version(), 1);
        let db = Rc::new(RecordingDatabase::default());
        assert!(builder.create_table(&as_host(&db)));
        assert_eq!(
            create_table_sql(&db, "my_logins_table").as_deref(),
            Some(
                "CREATE TABLE my_logins_table (signon_realm VARCHAR NOT NULL, \
                 password_value BLOB, UNIQUE (signon_realm))"
            )
        );
    }

    /// The `RenameColumn_SameNameInSameVersion` case: renaming a column to its
    /// own name changes nothing.
    #[test]
    fn rename_column_to_the_same_name_in_the_same_version_keeps_it() {
        let mut builder = fixture_builder();
        builder.add_column("name", "BLOB");
        builder.rename_column("name", "name");
        assert_eq!(builder.seal_version(), 0);
        let db = Rc::new(RecordingDatabase::default());
        assert!(builder.create_table(&as_host(&db)));
        let table = create_table_sql(&db, "my_logins_table").expect("table");
        assert!(table.contains("name BLOB"));
    }

    /// The `RenameColumn_SameNameInNextVersion` case.
    #[test]
    fn rename_column_to_the_same_name_in_the_next_version_keeps_it() {
        let mut builder = fixture_builder();
        builder.add_column("name", "BLOB");
        assert_eq!(builder.seal_version(), 0);
        builder.rename_column("name", "name");
        assert_eq!(builder.seal_version(), 1);
        let db = Rc::new(RecordingDatabase::default());
        assert!(builder.create_table(&as_host(&db)));
        let table = create_table_sql(&db, "my_logins_table").expect("table");
        assert!(table.contains("name BLOB"));
    }

    /// The `DropColumn_InSameVersion` case: a column added and dropped in the
    /// same unsealed version never reaches the table.
    #[test]
    fn drop_column_in_the_same_version_leaves_no_column() {
        let mut builder = fixture_builder();
        builder.add_column("password_value", "BLOB");
        builder.drop_column("password_value");
        assert_eq!(builder.seal_version(), 0);
        let db = Rc::new(RecordingDatabase::default());
        assert!(builder.create_table(&as_host(&db)));
        let table = create_table_sql(&db, "my_logins_table").expect("table");
        assert!(!table.contains("password_value"));
    }

    /// The `DropColumn_InNextVersion` case: the column is kept in version 0,
    /// and is gone from version 1.
    #[test]
    fn drop_column_in_the_next_version_leaves_no_column() {
        let mut builder = fixture_builder();
        builder.add_column("password_value", "BLOB");
        assert_eq!(builder.seal_version(), 0);
        builder.drop_column("password_value");
        assert_eq!(builder.seal_version(), 1);
        let db = Rc::new(RecordingDatabase::default());
        assert!(builder.create_table(&as_host(&db)));
        assert_eq!(
            create_table_sql(&db, "my_logins_table").as_deref(),
            Some("CREATE TABLE my_logins_table (signon_realm VARCHAR NOT NULL, UNIQUE (signon_realm))")
        );
    }

    /// The statements of a migration, as the `execute` calls of `db` in order.
    fn statements(list: &[&str]) -> Vec<String> {
        list.iter().map(|sql| sql.to_string()).collect()
    }

    /// The `MigrateFrom_AddPrimaryKey` case: a primary key added in version 1
    /// needs a temporary table, and the migration copies the rows through it.
    /// The C++ test checks the schema after the migration, which is the text
    /// of the statements here.
    #[test]
    fn migrate_from_adds_a_primary_key_through_a_temporary_table() {
        let mut builder = fixture_builder();
        builder.add_column_to_unique_key("uni", "VARCHAR NOT NULL");
        assert_eq!(builder.seal_version(), 0);
        let db = Rc::new(RecordingDatabase::default());
        assert!(builder.create_table(&as_host(&db)));
        builder.add_primary_key_column("pk_1");
        assert_eq!(builder.seal_version(), 1);
        db.executed.borrow_mut().clear();
        assert!(builder.migrate_from(0, &as_host(&db), None));
        assert_eq!(
            *db.executed.borrow(),
            statements(&[
                "PRAGMA foreign_keys = OFF",
                "CREATE TABLE temp_my_logins_table (signon_realm VARCHAR NOT NULL, uni VARCHAR NOT NULL, pk_1 INTEGER PRIMARY KEY AUTOINCREMENT, UNIQUE (signon_realm, uni))",
                "INSERT OR REPLACE INTO temp_my_logins_table (signon_realm, uni) SELECT signon_realm, uni FROM my_logins_table",
                "DROP TABLE my_logins_table",
                "ALTER TABLE temp_my_logins_table RENAME TO my_logins_table",
                "PRAGMA foreign_keys = ON",
            ])
        );
    }

    /// The `MigrateFrom_RenameAndAddColumns` case: a rename in version 1 and an
    /// addition in version 2, migrated in one call from version 0.
    #[test]
    fn migrate_from_renames_and_adds_columns() {
        let mut builder = fixture_builder();
        builder.add_primary_key_column("id");
        builder.add_column("old_name", "INTEGER");
        assert_eq!(builder.seal_version(), 0);
        let db = Rc::new(RecordingDatabase::default());
        assert!(builder.create_table(&as_host(&db)));
        builder.rename_column("old_name", "new_name");
        assert_eq!(builder.seal_version(), 1);
        builder.add_column("added", "VARCHAR");
        assert_eq!(builder.seal_version(), 2);
        db.executed.borrow_mut().clear();
        assert!(builder.migrate_from(0, &as_host(&db), None));
        assert_eq!(
            *db.executed.borrow(),
            statements(&[
                "PRAGMA foreign_keys = OFF",
                "CREATE TABLE temp_my_logins_table (signon_realm VARCHAR NOT NULL, id INTEGER PRIMARY KEY AUTOINCREMENT, new_name INTEGER, UNIQUE (signon_realm))",
                "INSERT OR REPLACE INTO temp_my_logins_table (signon_realm, id, new_name) SELECT signon_realm, id, old_name FROM my_logins_table",
                "DROP TABLE my_logins_table",
                "ALTER TABLE temp_my_logins_table RENAME TO my_logins_table",
                "PRAGMA foreign_keys = ON",
                "ALTER TABLE my_logins_table ADD COLUMN added VARCHAR",
            ])
        );
        assert_eq!(builder.number_of_columns(), 4);
        assert_eq!(
            builder.list_all_column_names(),
            "signon_realm, id, new_name, added"
        );
        assert_eq!(
            builder.list_all_nonunique_key_names(),
            "new_name=?, added=?"
        );
        assert_eq!(builder.list_all_unique_key_names(), "signon_realm=?");
        assert_eq!(builder.all_primary_key_names(), vec!["id"]);
    }

    /// The `MigrateFrom_RenameAndAddAndDropColumns` case: a rename, an addition
    /// and a drop in versions 1 to 3, migrated in one call from version 0.
    #[test]
    fn migrate_from_renames_adds_and_drops_columns() {
        let mut builder = fixture_builder();
        builder.add_primary_key_column("pk_1");
        builder.add_column_to_unique_key("uni", "VARCHAR NOT NULL");
        builder.add_column("old_name", "INTEGER");
        assert_eq!(builder.seal_version(), 0);
        let db = Rc::new(RecordingDatabase::default());
        assert!(builder.create_table(&as_host(&db)));
        builder.rename_column("old_name", "new_name");
        assert_eq!(builder.seal_version(), 1);
        builder.add_column("added", "VARCHAR");
        assert_eq!(builder.seal_version(), 2);
        builder.drop_column("added");
        assert_eq!(builder.seal_version(), 3);
        db.executed.borrow_mut().clear();
        assert!(builder.migrate_from(0, &as_host(&db), None));
        assert_eq!(
            *db.executed.borrow(),
            statements(&[
                "PRAGMA foreign_keys = OFF",
                "CREATE TABLE temp_my_logins_table (signon_realm VARCHAR NOT NULL, pk_1 INTEGER PRIMARY KEY AUTOINCREMENT, uni VARCHAR NOT NULL, new_name INTEGER, UNIQUE (signon_realm, uni))",
                "INSERT OR REPLACE INTO temp_my_logins_table (signon_realm, pk_1, uni, new_name) SELECT signon_realm, pk_1, uni, old_name FROM my_logins_table",
                "DROP TABLE my_logins_table",
                "ALTER TABLE temp_my_logins_table RENAME TO my_logins_table",
                "PRAGMA foreign_keys = ON",
                "ALTER TABLE my_logins_table ADD COLUMN added VARCHAR",
                "PRAGMA foreign_keys = OFF",
                "CREATE TABLE temp_my_logins_table (signon_realm VARCHAR NOT NULL, pk_1 INTEGER PRIMARY KEY AUTOINCREMENT, uni VARCHAR NOT NULL, new_name INTEGER, UNIQUE (signon_realm, uni))",
                "INSERT OR REPLACE INTO temp_my_logins_table (signon_realm, pk_1, uni, new_name) SELECT signon_realm, pk_1, uni, new_name FROM my_logins_table",
                "DROP TABLE my_logins_table",
                "ALTER TABLE temp_my_logins_table RENAME TO my_logins_table",
                "PRAGMA foreign_keys = ON",
            ])
        );
        assert_eq!(builder.number_of_columns(), 4);
        assert_eq!(
            builder.list_all_column_names(),
            "signon_realm, pk_1, uni, new_name"
        );
        assert_eq!(builder.list_all_nonunique_key_names(), "new_name=?");
        assert_eq!(
            builder.list_all_unique_key_names(),
            "signon_realm=? AND uni=?"
        );
        assert_eq!(builder.all_primary_key_names(), vec!["pk_1"]);
    }
}
