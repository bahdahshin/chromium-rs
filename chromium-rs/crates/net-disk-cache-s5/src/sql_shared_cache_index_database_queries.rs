// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/sql/sql_shared_cache_index_database_queries.h`.
//!
//! The SQL statements are the same strings as in the C++.

/// `disk_cache_sql_queries::internal`: the statements.
pub mod internal {
    /// `kSharedCacheIndexDatabaseCreateStoragesTable`.
    pub const SHARED_CACHE_INDEX_DATABASE_CREATE_STORAGES_TABLE: &str = "CREATE TABLE storages(\
        db_id INTEGER NOT NULL PRIMARY KEY AUTOINCREMENT,\
        isolation_key TEXT NOT NULL)";

    /// `kSharedCacheIndexDatabaseCreateUniqueIndex`.
    pub const SHARED_CACHE_INDEX_DATABASE_CREATE_UNIQUE_INDEX: &str =
        "CREATE UNIQUE INDEX unique_index ON storages(isolation_key)";

    /// `kSharedCacheIndexDatabaseSelectDbIdByIsolationKey`.
    pub const SHARED_CACHE_INDEX_DATABASE_SELECT_DB_ID_BY_ISOLATION_KEY: &str =
        "SELECT db_id FROM storages WHERE isolation_key = ?";

    /// `kSharedCacheIndexDatabaseSelectIsolationKeyByDbId`.
    pub const SHARED_CACHE_INDEX_DATABASE_SELECT_ISOLATION_KEY_BY_DB_ID: &str =
        "SELECT isolation_key FROM storages WHERE db_id = ?";

    /// `kSharedCacheIndexDatabaseInsertStorage`.
    pub const SHARED_CACHE_INDEX_DATABASE_INSERT_STORAGE: &str =
        "INSERT INTO storages(isolation_key) VALUES(?)";

    /// `kSharedCacheIndexDatabaseDeleteStorage`.
    pub const SHARED_CACHE_INDEX_DATABASE_DELETE_STORAGE: &str =
        "DELETE FROM storages WHERE db_id = ?";
}

/// `SharedCacheIndexDatabaseQuery`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SharedCacheIndexDatabaseQuery {
    CreateStoragesTable,
    CreateUniqueIndex,
    SelectDbIdByIsolationKey,
    SelectIsolationKeyByDbId,
    InsertStorage,
    DeleteStorage,
}

impl SharedCacheIndexDatabaseQuery {
    /// `kMaxValue`: the last query.
    pub const MAX_VALUE: SharedCacheIndexDatabaseQuery =
        SharedCacheIndexDatabaseQuery::DeleteStorage;
}

/// `GetSharedCacheIndexDatabaseQuery`: the statement of `query`.
pub fn get_shared_cache_index_database_query(query: SharedCacheIndexDatabaseQuery) -> &'static str {
    match query {
        SharedCacheIndexDatabaseQuery::CreateStoragesTable => {
            internal::SHARED_CACHE_INDEX_DATABASE_CREATE_STORAGES_TABLE
        }
        SharedCacheIndexDatabaseQuery::CreateUniqueIndex => {
            internal::SHARED_CACHE_INDEX_DATABASE_CREATE_UNIQUE_INDEX
        }
        SharedCacheIndexDatabaseQuery::SelectDbIdByIsolationKey => {
            internal::SHARED_CACHE_INDEX_DATABASE_SELECT_DB_ID_BY_ISOLATION_KEY
        }
        SharedCacheIndexDatabaseQuery::SelectIsolationKeyByDbId => {
            internal::SHARED_CACHE_INDEX_DATABASE_SELECT_ISOLATION_KEY_BY_DB_ID
        }
        SharedCacheIndexDatabaseQuery::InsertStorage => {
            internal::SHARED_CACHE_INDEX_DATABASE_INSERT_STORAGE
        }
        SharedCacheIndexDatabaseQuery::DeleteStorage => {
            internal::SHARED_CACHE_INDEX_DATABASE_DELETE_STORAGE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_query_has_a_statement() {
        let all = [
            SharedCacheIndexDatabaseQuery::CreateStoragesTable,
            SharedCacheIndexDatabaseQuery::CreateUniqueIndex,
            SharedCacheIndexDatabaseQuery::SelectDbIdByIsolationKey,
            SharedCacheIndexDatabaseQuery::SelectIsolationKeyByDbId,
            SharedCacheIndexDatabaseQuery::InsertStorage,
            SharedCacheIndexDatabaseQuery::DeleteStorage,
        ];
        for query in all {
            assert!(!get_shared_cache_index_database_query(query).is_empty());
        }
        assert_eq!(
            SharedCacheIndexDatabaseQuery::DeleteStorage,
            SharedCacheIndexDatabaseQuery::MAX_VALUE
        );
    }
}
