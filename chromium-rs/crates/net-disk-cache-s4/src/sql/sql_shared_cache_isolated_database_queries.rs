// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/sql/sql_shared_cache_isolated_database_queries.h`:
//! the SQL text of the queries of the isolated database of a shared cache.

/// `internal::kSharedCacheIsolatedCreateResourcesTable`. Creates the resources
/// table.
pub const SHARED_CACHE_ISOLATED_CREATE_RESOURCES_TABLE: &str = "CREATE TABLE resources (\
hash INTEGER NOT NULL,\
url TEXT NOT NULL,\
headers BLOB NOT NULL,\
body BLOB NOT NULL,\
is_ready INTEGER NOT NULL)";

/// `internal::kSharedCacheIsolatedCreateResourcesTableIndex`.
pub const SHARED_CACHE_ISOLATED_CREATE_RESOURCES_TABLE_INDEX: &str =
    "CREATE INDEX index_resources_hash ON resources(hash) WHERE is_ready = 1";

/// `internal::kSharedCacheIsolatedInsertResource`.
pub const SHARED_CACHE_ISOLATED_INSERT_RESOURCE: &str =
    "INSERT INTO resources (hash, url, headers, body, is_ready) VALUES (?, ?, ?, ?, ?)";

/// `internal::kSharedCacheIsolatedSetResourceReady`.
pub const SHARED_CACHE_ISOLATED_SET_RESOURCE_READY: &str =
    "UPDATE resources SET is_ready = 1 WHERE rowid = ?";

/// `internal::kSharedCacheIsolatedSelectUrlAndReadyByRowId`.
pub const SHARED_CACHE_ISOLATED_SELECT_URL_AND_READY_BY_ROW_ID: &str =
    "SELECT url, is_ready FROM resources WHERE rowid = ?";

/// `internal::kSharedCacheIsolatedReaderSelectResource`.
pub const SHARED_CACHE_ISOLATED_READER_SELECT_RESOURCE: &str =
    "SELECT rowid FROM resources WHERE hash = ? AND url = ? AND is_ready = 1";

/// `internal::kSharedCacheIsolatedDeleteResourceByRowId`.
pub const SHARED_CACHE_ISOLATED_DELETE_RESOURCE_BY_ROW_ID: &str =
    "DELETE FROM resources WHERE rowid = ?";

/// `internal::kSharedCacheIsolatedSelectRowidLimit1`.
pub const SHARED_CACHE_ISOLATED_SELECT_ROWID_LIMIT_1: &str = "SELECT rowid FROM resources LIMIT 1";

/// `internal::kSharedCacheIsolatedSelectHashes`.
pub const SHARED_CACHE_ISOLATED_SELECT_HASHES: &str =
    "SELECT hash FROM resources WHERE is_ready = 1";

/// `SharedCacheIsolatedDatabaseQuery`: the queries of the isolated database.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SharedCacheIsolatedDatabaseQuery {
    CreateResourcesTable = 0,
    CreateResourcesTableIndex = 1,
    InsertResource = 2,
    SetResourceReady = 3,
    SelectUrlAndReadyByRowId = 4,
    ReaderSelectResource = 5,
    DeleteResourceByRowId = 6,
    SelectRowidLimit1 = 7,
    SelectHashes = 8,
}

impl SharedCacheIsolatedDatabaseQuery {
    /// `kMaxValue`: the last value of the enum.
    pub const MAX_VALUE: SharedCacheIsolatedDatabaseQuery = Self::SelectHashes;
}

/// `GetSharedCacheIsolatedDatabaseQuery(query)`: the SQL text of `query`.
pub fn get_shared_cache_isolated_database_query(
    query: SharedCacheIsolatedDatabaseQuery,
) -> &'static str {
    match query {
        SharedCacheIsolatedDatabaseQuery::CreateResourcesTable => {
            SHARED_CACHE_ISOLATED_CREATE_RESOURCES_TABLE
        }
        SharedCacheIsolatedDatabaseQuery::CreateResourcesTableIndex => {
            SHARED_CACHE_ISOLATED_CREATE_RESOURCES_TABLE_INDEX
        }
        SharedCacheIsolatedDatabaseQuery::InsertResource => SHARED_CACHE_ISOLATED_INSERT_RESOURCE,
        SharedCacheIsolatedDatabaseQuery::SetResourceReady => {
            SHARED_CACHE_ISOLATED_SET_RESOURCE_READY
        }
        SharedCacheIsolatedDatabaseQuery::SelectUrlAndReadyByRowId => {
            SHARED_CACHE_ISOLATED_SELECT_URL_AND_READY_BY_ROW_ID
        }
        SharedCacheIsolatedDatabaseQuery::ReaderSelectResource => {
            SHARED_CACHE_ISOLATED_READER_SELECT_RESOURCE
        }
        SharedCacheIsolatedDatabaseQuery::DeleteResourceByRowId => {
            SHARED_CACHE_ISOLATED_DELETE_RESOURCE_BY_ROW_ID
        }
        SharedCacheIsolatedDatabaseQuery::SelectRowidLimit1 => {
            SHARED_CACHE_ISOLATED_SELECT_ROWID_LIMIT_1
        }
        SharedCacheIsolatedDatabaseQuery::SelectHashes => SHARED_CACHE_ISOLATED_SELECT_HASHES,
    }
}

#[cfg(test)]
mod tests {
    use super::{get_shared_cache_isolated_database_query, SharedCacheIsolatedDatabaseQuery};

    // The C++ test also checks the query plan that SQLite gives for each query,
    // which needs a SQLite engine; that part is not ported (see lib.rs). This
    // checks that every query of the enum has a text, and that the enum has as
    // many values as the test expects.
    #[test]
    fn all_queries_have_text() {
        const ALL: [SharedCacheIsolatedDatabaseQuery; 9] = [
            SharedCacheIsolatedDatabaseQuery::CreateResourcesTable,
            SharedCacheIsolatedDatabaseQuery::CreateResourcesTableIndex,
            SharedCacheIsolatedDatabaseQuery::InsertResource,
            SharedCacheIsolatedDatabaseQuery::SetResourceReady,
            SharedCacheIsolatedDatabaseQuery::SelectUrlAndReadyByRowId,
            SharedCacheIsolatedDatabaseQuery::ReaderSelectResource,
            SharedCacheIsolatedDatabaseQuery::DeleteResourceByRowId,
            SharedCacheIsolatedDatabaseQuery::SelectRowidLimit1,
            SharedCacheIsolatedDatabaseQuery::SelectHashes,
        ];
        assert_eq!(
            SharedCacheIsolatedDatabaseQuery::MAX_VALUE as usize + 1,
            ALL.len()
        );
        for query in ALL {
            assert!(!get_shared_cache_isolated_database_query(query).is_empty());
        }
    }

    #[test]
    fn schema_and_index_queries_are_create_statements() {
        assert!(get_shared_cache_isolated_database_query(
            SharedCacheIsolatedDatabaseQuery::CreateResourcesTable
        )
        .starts_with("CREATE TABLE resources ("));
        assert!(get_shared_cache_isolated_database_query(
            SharedCacheIsolatedDatabaseQuery::CreateResourcesTableIndex
        )
        .starts_with("CREATE INDEX index_resources_hash"));
    }
}
