// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/webdata/common/web_database_table.h` and `.cc`: the base of the
//! tables of the web database.
//!
//! The connection and the meta table are shared with the web database, so
//! both are held as `Rc`. `sql::MetaTable` works through the same connection
//! here, because the [`Database`] trait has its version number methods.

use components_services_s1::os_crypt_async::common::encryptor::Encryptor;
use std::any::{Any, TypeId};
use std::rc::Rc;
use std::sync::Arc;
use third_party_api::sql::Database;

/// `WebDatabaseTable::TypeKey`: identifies the type of a table.
pub type TypeKey = TypeId;

/// The state that every table holds: `db_`, `meta_table_` and `encryptor_`.
#[derive(Default)]
pub struct WebDatabaseTableBase {
    db: Option<Rc<dyn Database>>,
    meta_table: Option<Rc<dyn Database>>,
    encryptor: Option<Arc<Encryptor>>,
}

impl WebDatabaseTableBase {
    /// `WebDatabaseTable()`: no connection, as in C++.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Init(db, meta_table, encryptor)`.
    pub fn init(
        &mut self,
        db: Rc<dyn Database>,
        meta_table: Rc<dyn Database>,
        encryptor: Option<Arc<Encryptor>>,
    ) {
        self.db = Some(db);
        self.meta_table = Some(meta_table);
        self.encryptor = encryptor;
    }

    /// `Shutdown()`: forgets the connection and the encryptor.
    pub fn shutdown(&mut self) {
        self.db = None;
        self.meta_table = None;
        self.encryptor = None;
    }

    /// `db()`. `None` before `Init` and after `Shutdown`.
    pub fn db(&self) -> Option<&dyn Database> {
        self.db.as_deref()
    }

    /// `meta_table()`. `None` before `Init` and after `Shutdown`.
    pub fn meta_table(&self) -> Option<&dyn Database> {
        self.meta_table.as_deref()
    }

    /// `encryptor()`.
    pub fn encryptor(&self) -> Option<&Encryptor> {
        self.encryptor.as_deref()
    }
}

/// `WebDatabaseTable`: a table of the web database. Each table is a type that
/// holds a [`WebDatabaseTableBase`].
///
/// A `&mut dyn WebDatabaseTable` can be turned into a `&mut dyn Any`, and from
/// there back into the type of the table, as `FromWebDatabase` of each C++
/// table does with a cast.
pub trait WebDatabaseTable: Any {
    /// `GetTypeKey()`.
    fn get_type_key(&self) -> TypeKey;

    /// The shared state of the table.
    fn base(&self) -> &WebDatabaseTableBase;

    /// The shared state of the table, to be changed by `init` and `shutdown`.
    fn base_mut(&mut self) -> &mut WebDatabaseTableBase;

    /// `CreateTablesIfNecessary()`.
    fn create_tables_if_necessary(&mut self) -> bool;

    /// `MigrateToVersion(version, update_compatible_version)`.
    fn migrate_to_version(&mut self, version: i32, update_compatible_version: &mut bool) -> bool;

    /// `Init(db, meta_table, encryptor)`, on the table's shared state.
    fn init(
        &mut self,
        db: Rc<dyn Database>,
        meta_table: Rc<dyn Database>,
        encryptor: Option<Arc<Encryptor>>,
    ) {
        self.base_mut().init(db, meta_table, encryptor);
    }

    /// `Shutdown()`, on the table's shared state.
    fn shutdown(&mut self) {
        self.base_mut().shutdown();
    }
}
