// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sqlite_proto/key_value_table.h` and `.cc`.
//!
//! The backend class helps perform database operations on a single table. The
//! table name is passed to the constructor. The schema is fixed: a TEXT column
//! `key` and a BLOB column `proto`. The class does not create or drop the table.
//!
//! Keys are stored as bytes, as the C++ `std::string` keys are. The messages are
//! stored with the wire format of [`chromium_proto::wire::Message`].

use std::collections::BTreeMap;
use std::marker::PhantomData;
use std::rc::{Rc, Weak};

use chromium_proto::wire::Message;
use sql_s2::database::DatabaseHost;
use sql_s2::statement::Statement;

/// `BindDataToStatement`: binds the key to parameter 1 and the serialized data
/// to parameter 2. The parameters of the statement are numbered from 0 here.
pub fn bind_data_to_statement<T: Message>(key: &[u8], data: &T, statement: &mut Statement) {
    statement.bind_string(0, key);
    statement.bind_blob(1, &data.encode());
}

/// `GetSelectAllSql`.
pub fn get_select_all_sql(table_name: &str) -> String {
    format!("SELECT * FROM {table_name}")
}

/// `GetReplaceSql`.
pub fn get_replace_sql(table_name: &str) -> String {
    format!("REPLACE INTO {table_name} (key, proto) VALUES (?,?)")
}

/// `GetDeleteSql`.
pub fn get_delete_sql(table_name: &str) -> String {
    format!("DELETE FROM {table_name} WHERE key=?")
}

/// `GetDeleteAllSql`.
pub fn get_delete_all_sql(table_name: &str) -> String {
    format!("DELETE FROM {table_name}")
}

/// `KeyValueTable<T>`: the operations on one key-value table. All methods take
/// the database that they run on. The caller runs them on its database
/// sequence.
pub struct KeyValueTable<T> {
    table_name: String,
    _data: PhantomData<fn() -> T>,
}

impl<T: Message> KeyValueTable<T> {
    /// `KeyValueTable(const std::string& table_name)`.
    pub fn new(table_name: &str) -> Self {
        Self {
            table_name: table_name.to_string(),
            _data: PhantomData,
        }
    }

    /// `AsWeakPtr()`: a weak handle to this table, which is null once the table
    /// is dropped. The table must be in an `Rc`.
    pub fn as_weak_ptr(self: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(self)
    }

    /// `GetAllData`. Adds the rows of the table to `data_map`, with a row
    /// replacing the entry of the same key. Returns false if reading failed. The
    /// rows read before the failure stay in `data_map`.
    pub fn get_all_data(&self, data_map: &mut BTreeMap<Vec<u8>, T>, db: &dyn DatabaseHost) -> bool {
        let mut reader =
            Statement::from_ref(db.get_unique_statement(&get_select_all_sql(&self.table_name)));
        if !reader.is_valid() {
            return false;
        }
        while reader.step() {
            let key = reader.column_string(0);
            let blob = reader.column_blob(1);
            // `ParseFromArray` clears the message and then parses into it. The
            // result of the parse is not checked, as in C++.
            let mut parsed = T::default();
            let _ = parsed.merge_partial(&blob);
            data_map.insert(key, parsed);
        }
        reader.succeeded()
    }

    /// `UpdateData`: stores `data` under `key`, replacing the row of that key.
    pub fn update_data(&self, key: &[u8], data: &T, db: &dyn DatabaseHost) {
        let mut inserter =
            Statement::from_ref(db.get_unique_statement(&get_replace_sql(&self.table_name)));
        bind_data_to_statement(key, data, &mut inserter);
        inserter.run();
    }

    /// `DeleteData`: deletes the rows of `keys`. A key without a row is a no-op.
    pub fn delete_data<K: AsRef<[u8]>>(&self, keys: &[K], db: &dyn DatabaseHost) {
        let mut deleter =
            Statement::from_ref(db.get_unique_statement(&get_delete_sql(&self.table_name)));
        for key in keys {
            deleter.bind_string(0, key.as_ref());
            deleter.run();
            deleter.reset(true);
        }
    }

    /// `DeleteAllData`: deletes every row of the table.
    pub fn delete_all_data(&self, db: &dyn DatabaseHost) {
        let mut deleter =
            Statement::from_ref(db.get_unique_statement(&get_delete_all_sql(&self.table_name)));
        deleter.run();
    }
}

#[cfg(test)]
#[path = "key_value_table_unittest.rs"]
mod unittest;
