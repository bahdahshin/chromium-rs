// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_store/password_notes_table.h`
//! and `.cc`.
//!
//! The C++ table holds a `sql::Database*`. Here it holds a `NotesDatabase`,
//! which is a `DatabaseHost` with the one accessor the table uses,
//! `GetLastChangeCount`. The iOS branch of `MigrateTable` is left out: it
//! moves keychain items to os_crypt_async, and only runs on Apple systems.

use std::collections::BTreeMap;

use components_autofill_s6::components::password_manager::core::browser::password_store::encrypt_decrypt_interface::{
    EncryptDecryptInterface, EncryptionResult,
};
use components_password_manager_s4::browser::password_form::{FormPrimaryKey, PasswordNote};
use sql_s1::sql_from_here;
use sql_s2::database::DatabaseHost;
use sql_s2::statement::Statement;

/// The `sql::Database` calls that the notes table makes: the `DatabaseHost`
/// calls, and `GetLastChangeCount`, which `DatabaseHost` does not have.
pub trait NotesDatabase: DatabaseHost {
    /// `Database::GetLastChangeCount`: the number of rows that the last
    /// statement changed.
    fn get_last_change_count(&self) -> i32;
}

/// `password_manager::PasswordNotesTable`: represents the `password_notes`
/// table in the Login Database.
///
/// The table holds references to the database and to the encryptor, which
/// must outlive it. `Init` sets them. Before `Init`, the table has neither,
/// and the methods that need them return `false` or no notes. `MigrateTable`
/// panics, as the C++ `CHECK` does.
#[derive(Default)]
pub struct PasswordNotesTable<'a> {
    db: Option<&'a dyn NotesDatabase>,
    encrypt_decrypt_interface: Option<&'a dyn EncryptDecryptInterface>,
}

/// The name of the table, `PasswordNotesTable::kTableName`.
pub const TABLE_NAME: &str = "password_notes";

/// Helper function to return a password notes map from the SQL statement.
/// Rows whose value does not decrypt are skipped.
fn statement_to_password_notes(
    s: &mut Statement,
    decryptor: &dyn EncryptDecryptInterface,
) -> BTreeMap<FormPrimaryKey, Vec<PasswordNote>> {
    let mut results: BTreeMap<FormPrimaryKey, Vec<PasswordNote>> = BTreeMap::new();
    while s.step() {
        let unique_display_name = s.column_string16(1);
        let encrypted_value = s.column_blob_as_string(2);
        let mut decrypted_value: Vec<u16> = Vec::new();
        if decryptor.decrypted_string(&encrypted_value, &mut decrypted_value)
            != EncryptionResult::Success
        {
            continue;
        }
        let date_created = s.column_time(3);
        let hide_by_default = s.column_bool(4);
        results
            .entry(FormPrimaryKey::new(s.column_int(0)))
            .or_default()
            .push(PasswordNote {
                unique_display_name,
                value: decrypted_value,
                date_created,
                hide_by_default,
            });
    }
    results
}

impl<'a> PasswordNotesTable<'a> {
    /// `Init`: sets `db` and the encryptor. Both must outlive the table.
    pub fn init(
        &mut self,
        db: &'a dyn NotesDatabase,
        encrypt_decrypt_interface: &'a dyn EncryptDecryptInterface,
    ) {
        self.db = Some(db);
        self.encrypt_decrypt_interface = Some(encrypt_decrypt_interface);
    }

    /// `MigrateTable`: migrates this table from `current_version` to the
    /// current version of the login database. On Linux there is nothing to
    /// migrate, so this only checks that the table exists.
    ///
    /// # Panics
    ///
    /// Panics if `init` was not called, or if the table does not exist, as
    /// the C++ `CHECK`s do.
    pub fn migrate_table(&self, _current_version: i32, _is_account_store: bool) -> bool {
        let db = self
            .db
            .unwrap_or_else(|| panic!("PasswordNotesTable::init was not called"));
        assert!(
            db.does_table_exist(TABLE_NAME),
            "the password_notes table does not exist"
        );
        true
    }

    /// `InsertOrReplace`: adds the note if it doesn't exist. If it does, it
    /// removes the previous entry and adds the new one.
    pub fn insert_or_replace(&self, parent_id: FormPrimaryKey, note: &PasswordNote) -> bool {
        let (Some(db), Some(encryptor)) = (self.db, self.encrypt_decrypt_interface) else {
            debug_assert!(false, "PasswordNotesTable::init was not called");
            return false;
        };
        let mut encrypted_value: Vec<u8> = Vec::new();
        if encryptor.encrypted_string(&note.value, &mut encrypted_value)
            != EncryptionResult::Success
        {
            return false;
        }
        let sql = format!(
            "INSERT OR REPLACE INTO {TABLE_NAME} (parent_id, key, value, \
             date_created, confidential) VALUES (?, ?, ?, ?, ?)"
        );
        let mut s = Statement::from_ref(db.get_cached_statement(sql_from_here!(), &sql));
        s.bind_int(0, parent_id.value());
        s.bind_string16(1, &note.unique_display_name);
        s.bind_string(2, &encrypted_value);
        s.bind_time(3, note.date_created);
        s.bind_bool(4, note.hide_by_default);
        s.run() && db.get_last_change_count() != 0
    }

    /// `RemovePasswordNotes`: removes the notes corresponding to `parent_id`.
    pub fn remove_password_notes(&self, parent_id: FormPrimaryKey) -> bool {
        let Some(db) = self.db else {
            debug_assert!(false, "PasswordNotesTable::init was not called");
            return false;
        };
        let sql = format!("DELETE FROM {TABLE_NAME} WHERE parent_id = ?");
        let mut s = Statement::from_ref(db.get_cached_statement(sql_from_here!(), &sql));
        s.bind_int(0, parent_id.value());
        s.run() && db.get_last_change_count() != 0
    }

    /// `GetPasswordNotes`: the notes in the database for `parent_id`. Empty if
    /// there are none, or if `init` was not called.
    pub fn get_password_notes(&self, parent_id: FormPrimaryKey) -> Vec<PasswordNote> {
        let (Some(db), Some(decryptor)) = (self.db, self.encrypt_decrypt_interface) else {
            debug_assert!(false, "PasswordNotesTable::init was not called");
            return Vec::new();
        };
        let sql = format!(
            "SELECT parent_id, key, value, date_created, confidential \
             FROM {TABLE_NAME} WHERE parent_id = ? "
        );
        let mut s = Statement::from_ref(db.get_cached_statement(sql_from_here!(), &sql));
        s.bind_int(0, parent_id.value());
        statement_to_password_notes(&mut s, decryptor)
            .remove(&parent_id)
            .unwrap_or_default()
    }

    /// `GetAllPasswordNotesForTest`: every note in the table, by parent id.
    pub fn get_all_password_notes_for_test(&self) -> BTreeMap<FormPrimaryKey, Vec<PasswordNote>> {
        let (Some(db), Some(decryptor)) = (self.db, self.encrypt_decrypt_interface) else {
            debug_assert!(false, "PasswordNotesTable::init was not called");
            return BTreeMap::new();
        };
        let sql =
            format!("SELECT parent_id, key, value, date_created, confidential FROM {TABLE_NAME}");
        let mut s = Statement::from_ref(db.get_cached_statement(sql_from_here!(), &sql));
        statement_to_password_notes(&mut s, decryptor)
    }
}
