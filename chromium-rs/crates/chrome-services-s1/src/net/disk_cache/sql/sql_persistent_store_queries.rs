// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/sql/sql_persistent_store_queries.h`.
//!
//! The SQL strings are the ones of the header, with its comments removed and
//! its adjacent literals joined. The names are the C++ names in Rust style: the
//! `k` prefix is dropped, and each word is in capitals.
//!
//! `GetQuery` returns `&str`, not `base::cstring_view`, so the strings are
//! not checked for NUL bytes at run time. The header has none.

/// `disk_cache_sql_queries::internal`: the query strings.
mod internal {
    pub const INIT_SCHEMA_CREATE_TABLE_RESOURCES_SHARED_CACHE_DISABLED: &str = "CREATE TABLE resources(res_id INTEGER NOT NULL PRIMARY KEY AUTOINCREMENT,last_used INTEGER NOT NULL,hints INTEGER NOT NULL,body_end INTEGER NOT NULL,bytes_usage INTEGER NOT NULL,doomed INTEGER NOT NULL,check_sum INTEGER NOT NULL,cache_key_hash INTEGER NOT NULL,cache_key TEXT NOT NULL,head BLOB)";
    pub const INIT_SCHEMA_CREATE_TABLE_RESOURCES_SHARED_CACHE_ENABLED: &str = "CREATE TABLE resources(res_id INTEGER NOT NULL PRIMARY KEY AUTOINCREMENT,last_used INTEGER NOT NULL,hints INTEGER NOT NULL,body_end INTEGER NOT NULL,bytes_usage INTEGER NOT NULL,doomed INTEGER NOT NULL,check_sum INTEGER NOT NULL,cache_key_hash INTEGER NOT NULL,cache_key TEXT NOT NULL,head BLOB,shared_cache_db_id INTEGER NOT NULL,shared_cache_row_id INTEGER NOT NULL)";
    pub const INIT_SCHEMA_CREATE_TABLE_BLOBS: &str = "CREATE TABLE blobs(blob_id INTEGER NOT NULL PRIMARY KEY AUTOINCREMENT,res_id INTEGER NOT NULL,start INTEGER NOT NULL,end INTEGER NOT NULL,check_sum INTEGER NOT NULL,blob BLOB NOT NULL)";
    pub const INDEX_RESOURCES_CACHE_KEY_HASH_DOOMED: &str =
        "CREATE INDEX index_resources_cache_key_hash_doomed ON resources(cache_key_hash, doomed)";
    pub const INDEX_LIVE_RESOURCES_LAST_USED: &str = "CREATE INDEX index_live_resources_last_used_bytes_usage ON resources(last_used, bytes_usage) WHERE doomed=0";
    pub const INDEX_LIVE_RESOURCES_HINTS: &str =
        "CREATE INDEX index_live_resources_hints ON resources(hints) WHERE hints!=0 AND doomed=0";
    pub const INDEX_BLOBS_RES_ID_START: &str =
        "CREATE UNIQUE INDEX index_blobs_res_id_start ON blobs(res_id, start)";
    pub const OPEN_ENTRY_SELECT_LIVE_RESOURCES_SHARED_CACHE_DISABLED: &str = "SELECT res_id,last_used,body_end,check_sum,head FROM resources WHERE cache_key_hash=? AND cache_key=? AND doomed=0 ORDER BY res_id DESC";
    pub const OPEN_ENTRY_SELECT_LIVE_RESOURCES_SHARED_CACHE_ENABLED: &str = "SELECT res_id,last_used,body_end,check_sum,head,shared_cache_db_id,shared_cache_row_id FROM resources WHERE cache_key_hash=? AND cache_key=? AND doomed=0 ORDER BY res_id DESC";
    pub const CREATE_ENTRY_INSERT_INTO_RESOURCES_SHARED_CACHE_DISABLED: &str = "INSERT INTO resources(last_used,hints,body_end,bytes_usage,doomed,check_sum,cache_key_hash,cache_key) VALUES(?,0,?,?,?,?,?,?) RETURNING res_id";
    pub const CREATE_ENTRY_INSERT_INTO_RESOURCES_SHARED_CACHE_ENABLED: &str = "INSERT INTO resources(last_used,hints,body_end,bytes_usage,doomed,check_sum,cache_key_hash,cache_key,shared_cache_db_id,shared_cache_row_id) VALUES(?,0,?,?,?,?,?,?,0,0) RETURNING res_id";
    pub const DOOM_ENTRY_MARK_DOOMED_RESOURCES: &str = "UPDATE resources SET doomed=1 WHERE res_id=? AND cache_key=? AND doomed=0 RETURNING bytes_usage";
    pub const DELETE_DOOMED_ENTRY_DELETE_FROM_RESOURCES_SHARED_CACHE_DISABLED: &str =
        "DELETE FROM resources WHERE res_id=? AND doomed=1";
    pub const DELETE_DOOMED_ENTRY_DELETE_FROM_RESOURCES_SHARED_CACHE_ENABLED: &str = "DELETE FROM resources WHERE res_id=? AND doomed=1 RETURNING shared_cache_db_id,shared_cache_row_id";
    pub const DELETE_LIVE_ENTRY_DELETE_FROM_RESOURCES_SHARED_CACHE_DISABLED: &str = "DELETE FROM resources WHERE cache_key_hash=? AND cache_key=? AND doomed=0 RETURNING res_id,bytes_usage";
    pub const DELETE_LIVE_ENTRY_DELETE_FROM_RESOURCES_SHARED_CACHE_ENABLED: &str = "DELETE FROM resources WHERE cache_key_hash=? AND cache_key=? AND doomed=0 RETURNING res_id,bytes_usage,shared_cache_db_id,shared_cache_row_id";
    pub const DELETE_ALL_ENTRIES_DELETE_FROM_RESOURCES: &str = "DELETE FROM resources";
    pub const DELETE_ALL_ENTRIES_DELETE_FROM_BLOBS: &str = "DELETE FROM blobs";
    pub const DELETE_LIVE_ENTRIES_BETWEEN_SELECT_LIVE_RESOURCES: &str =
        "SELECT res_id,bytes_usage FROM resources WHERE last_used>=? AND last_used<? AND doomed=0";
    pub const DELETE_RESOURCE_BY_RES_IDS_DELETE_FROM_RESOURCES_SHARED_CACHE_DISABLED: &str =
        "DELETE FROM resources WHERE res_id=?";
    pub const DELETE_RESOURCE_BY_RES_IDS_DELETE_FROM_RESOURCES_SHARED_CACHE_ENABLED: &str =
        "DELETE FROM resources WHERE res_id=? RETURNING shared_cache_db_id, shared_cache_row_id";
    pub const DELETE_RESOURCE_BY_RES_ID_RETURN_HASH_SHARED_CACHE_DISABLED: &str =
        "DELETE FROM resources WHERE res_id=? RETURNING cache_key_hash";
    pub const DELETE_RESOURCE_BY_RES_ID_RETURN_HASH_SHARED_CACHE_ENABLED: &str = "DELETE FROM resources WHERE res_id=? RETURNING cache_key_hash, shared_cache_db_id, shared_cache_row_id";
    pub const DELETE_LIVE_RESOURCE_BY_RES_ID_RETURN_USAGE_AND_HASH_SHARED_CACHE_DISABLED: &str =
        "DELETE FROM resources WHERE res_id=? AND doomed=0 RETURNING bytes_usage, cache_key_hash";
    pub const DELETE_LIVE_RESOURCE_BY_RES_ID_RETURN_USAGE_AND_HASH_SHARED_CACHE_ENABLED: &str = "DELETE FROM resources WHERE res_id=? AND doomed=0 RETURNING bytes_usage, cache_key_hash, shared_cache_db_id, shared_cache_row_id";
    pub const UPDATE_ENTRY_LAST_USED_BY_KEY_UPDATE_RESOURCE_LAST_USED: &str = "UPDATE resources SET last_used=? WHERE cache_key_hash=? AND cache_key=? AND doomed=0 RETURNING res_id";
    pub const INSERT_INTO_RESOURCES_SHARED_CACHE_DISABLED: &str = "INSERT INTO resources(last_used,hints,body_end,bytes_usage,doomed,check_sum,cache_key_hash,cache_key,head) VALUES(?,?,?,?,?,?,?,?,?) RETURNING res_id";
    pub const INSERT_INTO_RESOURCES_SHARED_CACHE_ENABLED: &str = "INSERT INTO resources(last_used,hints,body_end,bytes_usage,doomed,check_sum,cache_key_hash,cache_key,head,shared_cache_db_id,shared_cache_row_id) VALUES(?,?,?,?,?,?,?,?,?,0,0) RETURNING res_id";
    pub const UPDATE_LAST_USED: &str =
        "UPDATE resources SET last_used=? WHERE res_id=? AND doomed=0 RETURNING 1";
    pub const UPDATE_LAST_USED_HEADER: &str = "UPDATE resources SET last_used=?, bytes_usage=bytes_usage+?, check_sum=?, head=? WHERE res_id=? AND doomed=0 RETURNING bytes_usage";
    pub const UPDATE_LAST_USED_HEADER_HINTS: &str = "UPDATE resources SET last_used=?, hints=?, bytes_usage=bytes_usage+?, check_sum=?, head=? WHERE res_id=? AND doomed=0 RETURNING bytes_usage";
    pub const UPDATE_LAST_USED_HINTS: &str =
        "UPDATE resources SET last_used=?, hints=? WHERE res_id=? AND doomed=0 RETURNING 1";
    pub const UPDATE_LAST_USED_BODY: &str = "UPDATE resources SET last_used=?, body_end=body_end+?, bytes_usage=bytes_usage+? WHERE res_id=? AND doomed=0 RETURNING bytes_usage,body_end";
    pub const UPDATE_LAST_USED_BODY_HINTS: &str = "UPDATE resources SET last_used=?, hints=?, body_end=body_end+?, bytes_usage=bytes_usage+? WHERE res_id=? AND doomed=0 RETURNING bytes_usage,body_end";
    pub const UPDATE_LAST_USED_BODY_HEADER: &str = "UPDATE resources SET last_used=?, body_end=body_end+?, bytes_usage=bytes_usage+?, check_sum=?, head=? WHERE res_id=? AND doomed=0 RETURNING bytes_usage, body_end";
    pub const UPDATE_LAST_USED_BODY_HEADER_HINTS: &str = "UPDATE resources SET last_used=?, hints=?, body_end=body_end+?, bytes_usage=bytes_usage+?, check_sum=?, head=? WHERE res_id=? AND doomed=0 RETURNING bytes_usage, body_end";
    pub const WRITE_ENTRY_DATA_UPDATE_RESOURCE: &str = "UPDATE resources SET body_end=body_end+?, bytes_usage=bytes_usage+? WHERE res_id=? RETURNING body_end,doomed,bytes_usage,last_used";
    pub const MOVE_BLOBS_TO_SHARED_CACHE_UPDATE_RESOURCE: &str = "UPDATE resources SET shared_cache_db_id=?, shared_cache_row_id=? WHERE res_id=? AND doomed=0 RETURNING 1";
    pub const TRIM_OVERLAPPING_BLOBS_DELETE_CONTAINED: &str =
        "DELETE FROM blobs WHERE res_id=? AND start>=? AND end<=? RETURNING start,end";
    pub const TRIM_OVERLAPPING_BLOBS_SELECT_OVERLAPPING: &str =
        "SELECT blob_id,start,end,check_sum,blob FROM blobs WHERE res_id=? AND start<? AND end>?";
    pub const TRUNCATE_BLOBS_AFTER_DELETE_AFTER: &str =
        "DELETE FROM blobs WHERE res_id=? AND start>=? RETURNING start,end";
    pub const INSERT_NEW_BLOB_INSERT_INTO_BLOBS: &str =
        "INSERT INTO blobs(res_id,start,end,check_sum,blob) VALUES(?,?,?,?,?)";
    pub const DELETE_BLOB_BY_ID_DELETE_FROM_BLOBS: &str =
        "DELETE FROM blobs WHERE blob_id=? RETURNING start,end";
    pub const DELETE_BLOBS_BY_RES_ID_DELETE_FROM_BLOBS: &str = "DELETE FROM blobs WHERE res_id=?";
    pub const READ_ENTRY_DATA_SELECT_OVERLAPPING: &str = "SELECT start,end,check_sum,blob FROM blobs WHERE res_id=? AND start<? AND end>? ORDER BY start";
    pub const GET_ENTRY_AVAILABLE_RANGE_SELECT_OVERLAPPING: &str =
        "SELECT start,end FROM blobs WHERE res_id=? AND start<? AND end>? ORDER BY start";
    pub const CALCULATE_SIZE_OF_ENTRIES_BETWEEN_SELECT_LIVE_RESOURCES: &str =
        "SELECT bytes_usage FROM resources WHERE last_used>=? AND last_used<? AND doomed=0";
    pub const OPEN_NEXT_ENTRY_SELECT_LIVE_RESOURCES_SHARED_CACHE_DISABLED: &str = "SELECT res_id,last_used,body_end,check_sum,cache_key,head FROM resources WHERE res_id<? AND doomed=0 ORDER BY res_id DESC";
    pub const OPEN_NEXT_ENTRY_SELECT_LIVE_RESOURCES_SHARED_CACHE_ENABLED: &str = "SELECT res_id,last_used,body_end,check_sum,cache_key,head,shared_cache_db_id,shared_cache_row_id FROM resources WHERE res_id<? AND doomed=0 ORDER BY res_id DESC";
    pub const START_EVICTION_SELECT_LIVE_RESOURCES: &str =
        "SELECT res_id,bytes_usage, last_used FROM resources WHERE doomed=0 ORDER BY last_used";
    pub const CALCULATE_RESOURCE_ENTRY_COUNT_SELECT_COUNT_FROM_LIVE_RESOURCES: &str =
        "SELECT COUNT(*) FROM resources WHERE doomed=0";
    pub const CALCULATE_TOTAL_SIZE_SELECT_TOTAL_SIZE_FROM_LIVE_RESOURCES: &str =
        "SELECT SUM(bytes_usage) FROM resources WHERE doomed=0";
    pub const LOAD_IN_MEMORY_INDEX_SELECT_CACHE_KEY_HASH_FROM_LIVE_RESOURCES: &str =
        "SELECT res_id, cache_key_hash, doomed FROM resources ORDER BY cache_key_hash";
    pub const LOAD_IN_MEMORY_INDEX_SELECT_HINTS_FROM_LIVE_RESOURCES: &str =
        "SELECT res_id, hints FROM resources WHERE hints!=0 AND doomed=0";
}

/// `disk_cache_sql_queries::Query`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Query {
    InitSchemaCreateTableResources,
    InitSchemaCreateTableBlobs,
    IndexResourcesCacheKeyHashDoomed,
    IndexLiveResourcesLastUsed,
    IndexLiveResourcesHints,
    IndexBlobsResIdStart,
    OpenEntrySelectLiveResources,
    CreateEntryInsertIntoResources,
    DoomEntryMarkDoomedResources,
    DeleteDoomedEntryDeleteFromResources,
    DeleteLiveEntryDeleteFromResources,
    DeleteAllEntriesDeleteFromResources,
    DeleteAllEntriesDeleteFromBlobs,
    DeleteLiveEntriesBetweenSelectLiveResources,
    DeleteResourceByResIdsDeleteFromResources,
    DeleteResourceByResIdReturnHash,
    DeleteLiveResourceByResIdReturnUsageAndHash,
    UpdateEntryLastUsedByKeyUpdateResourceLastUsed,
    InsertIntoResources,
    UpdateLastUsed,
    UpdateLastUsedHeader,
    UpdateLastUsedHeaderHints,
    UpdateLastUsedHints,
    UpdateLastUsedBody,
    UpdateLastUsedBodyHints,
    UpdateLastUsedBodyHeader,
    UpdateLastUsedBodyHeaderHints,
    WriteEntryDataUpdateResource,
    MoveBlobsToSharedCacheUpdateResource,
    TrimOverlappingBlobsDeleteContained,
    TrimOverlappingBlobsSelectOverlapping,
    TruncateBlobsAfterDeleteAfter,
    InsertNewBlobInsertIntoBlobs,
    DeleteBlobByIdDeleteFromBlobs,
    DeleteBlobsByResIdDeleteFromBlobs,
    ReadEntryDataSelectOverlapping,
    GetEntryAvailableRangeSelectOverlapping,
    CalculateSizeOfEntriesBetweenSelectLiveResources,
    OpenNextEntrySelectLiveResources,
    StartEvictionSelectLiveResources,
    CalculateResourceEntryCountSelectCountFromLiveResources,
    CalculateTotalSizeSelectTotalSizeFromLiveResources,
    LoadInMemoryIndexSelectCacheKeyHashFromLiveResources,
    LoadInMemoryIndexSelectHintsFromLiveResources,
}

/// `Query::kMaxValue`.
pub const QUERY_MAX_VALUE: Query = Query::LoadInMemoryIndexSelectHintsFromLiveResources;

/// `GetQuery(query, shared_cache_enabled)`.
pub fn get_query(query: Query, shared_cache_enabled: bool) -> &'static str {
    match query {
        Query::InitSchemaCreateTableResources => {
            if shared_cache_enabled {
                internal::INIT_SCHEMA_CREATE_TABLE_RESOURCES_SHARED_CACHE_ENABLED
            } else {
                internal::INIT_SCHEMA_CREATE_TABLE_RESOURCES_SHARED_CACHE_DISABLED
            }
        }
        Query::InitSchemaCreateTableBlobs => internal::INIT_SCHEMA_CREATE_TABLE_BLOBS,
        Query::IndexResourcesCacheKeyHashDoomed => internal::INDEX_RESOURCES_CACHE_KEY_HASH_DOOMED,
        Query::IndexLiveResourcesLastUsed => internal::INDEX_LIVE_RESOURCES_LAST_USED,
        Query::IndexLiveResourcesHints => internal::INDEX_LIVE_RESOURCES_HINTS,
        Query::IndexBlobsResIdStart => internal::INDEX_BLOBS_RES_ID_START,
        Query::OpenEntrySelectLiveResources => {
            if shared_cache_enabled {
                internal::OPEN_ENTRY_SELECT_LIVE_RESOURCES_SHARED_CACHE_ENABLED
            } else {
                internal::OPEN_ENTRY_SELECT_LIVE_RESOURCES_SHARED_CACHE_DISABLED
            }
        }
        Query::CreateEntryInsertIntoResources => {
            if shared_cache_enabled {
                internal::CREATE_ENTRY_INSERT_INTO_RESOURCES_SHARED_CACHE_ENABLED
            } else {
                internal::CREATE_ENTRY_INSERT_INTO_RESOURCES_SHARED_CACHE_DISABLED
            }
        }
        Query::DoomEntryMarkDoomedResources => internal::DOOM_ENTRY_MARK_DOOMED_RESOURCES,
        Query::DeleteDoomedEntryDeleteFromResources => {
            if shared_cache_enabled {
                internal::DELETE_DOOMED_ENTRY_DELETE_FROM_RESOURCES_SHARED_CACHE_ENABLED
            } else {
                internal::DELETE_DOOMED_ENTRY_DELETE_FROM_RESOURCES_SHARED_CACHE_DISABLED
            }
        }
        Query::DeleteLiveEntryDeleteFromResources => {
            if shared_cache_enabled {
                internal::DELETE_LIVE_ENTRY_DELETE_FROM_RESOURCES_SHARED_CACHE_ENABLED
            } else {
                internal::DELETE_LIVE_ENTRY_DELETE_FROM_RESOURCES_SHARED_CACHE_DISABLED
            }
        }
        Query::DeleteAllEntriesDeleteFromResources => {
            internal::DELETE_ALL_ENTRIES_DELETE_FROM_RESOURCES
        }
        Query::DeleteAllEntriesDeleteFromBlobs => internal::DELETE_ALL_ENTRIES_DELETE_FROM_BLOBS,
        Query::DeleteLiveEntriesBetweenSelectLiveResources => {
            internal::DELETE_LIVE_ENTRIES_BETWEEN_SELECT_LIVE_RESOURCES
        }
        Query::DeleteResourceByResIdsDeleteFromResources => {
            if shared_cache_enabled {
                internal::DELETE_RESOURCE_BY_RES_IDS_DELETE_FROM_RESOURCES_SHARED_CACHE_ENABLED
            } else {
                internal::DELETE_RESOURCE_BY_RES_IDS_DELETE_FROM_RESOURCES_SHARED_CACHE_DISABLED
            }
        }
        Query::DeleteResourceByResIdReturnHash => {
            if shared_cache_enabled {
                internal::DELETE_RESOURCE_BY_RES_ID_RETURN_HASH_SHARED_CACHE_ENABLED
            } else {
                internal::DELETE_RESOURCE_BY_RES_ID_RETURN_HASH_SHARED_CACHE_DISABLED
            }
        }
        Query::DeleteLiveResourceByResIdReturnUsageAndHash => {
            if shared_cache_enabled {
                internal::DELETE_LIVE_RESOURCE_BY_RES_ID_RETURN_USAGE_AND_HASH_SHARED_CACHE_ENABLED
            } else {
                internal::DELETE_LIVE_RESOURCE_BY_RES_ID_RETURN_USAGE_AND_HASH_SHARED_CACHE_DISABLED
            }
        }
        Query::UpdateEntryLastUsedByKeyUpdateResourceLastUsed => {
            internal::UPDATE_ENTRY_LAST_USED_BY_KEY_UPDATE_RESOURCE_LAST_USED
        }
        Query::InsertIntoResources => {
            if shared_cache_enabled {
                internal::INSERT_INTO_RESOURCES_SHARED_CACHE_ENABLED
            } else {
                internal::INSERT_INTO_RESOURCES_SHARED_CACHE_DISABLED
            }
        }
        Query::UpdateLastUsed => internal::UPDATE_LAST_USED,
        Query::UpdateLastUsedHeader => internal::UPDATE_LAST_USED_HEADER,
        Query::UpdateLastUsedHeaderHints => internal::UPDATE_LAST_USED_HEADER_HINTS,
        Query::UpdateLastUsedHints => internal::UPDATE_LAST_USED_HINTS,
        Query::UpdateLastUsedBody => internal::UPDATE_LAST_USED_BODY,
        Query::UpdateLastUsedBodyHints => internal::UPDATE_LAST_USED_BODY_HINTS,
        Query::UpdateLastUsedBodyHeader => internal::UPDATE_LAST_USED_BODY_HEADER,
        Query::UpdateLastUsedBodyHeaderHints => internal::UPDATE_LAST_USED_BODY_HEADER_HINTS,
        Query::WriteEntryDataUpdateResource => internal::WRITE_ENTRY_DATA_UPDATE_RESOURCE,
        Query::MoveBlobsToSharedCacheUpdateResource => {
            internal::MOVE_BLOBS_TO_SHARED_CACHE_UPDATE_RESOURCE
        }
        Query::TrimOverlappingBlobsDeleteContained => {
            internal::TRIM_OVERLAPPING_BLOBS_DELETE_CONTAINED
        }
        Query::TrimOverlappingBlobsSelectOverlapping => {
            internal::TRIM_OVERLAPPING_BLOBS_SELECT_OVERLAPPING
        }
        Query::TruncateBlobsAfterDeleteAfter => internal::TRUNCATE_BLOBS_AFTER_DELETE_AFTER,
        Query::InsertNewBlobInsertIntoBlobs => internal::INSERT_NEW_BLOB_INSERT_INTO_BLOBS,
        Query::DeleteBlobByIdDeleteFromBlobs => internal::DELETE_BLOB_BY_ID_DELETE_FROM_BLOBS,
        Query::DeleteBlobsByResIdDeleteFromBlobs => {
            internal::DELETE_BLOBS_BY_RES_ID_DELETE_FROM_BLOBS
        }
        Query::ReadEntryDataSelectOverlapping => internal::READ_ENTRY_DATA_SELECT_OVERLAPPING,
        Query::GetEntryAvailableRangeSelectOverlapping => {
            internal::GET_ENTRY_AVAILABLE_RANGE_SELECT_OVERLAPPING
        }
        Query::CalculateSizeOfEntriesBetweenSelectLiveResources => {
            internal::CALCULATE_SIZE_OF_ENTRIES_BETWEEN_SELECT_LIVE_RESOURCES
        }
        Query::OpenNextEntrySelectLiveResources => {
            if shared_cache_enabled {
                internal::OPEN_NEXT_ENTRY_SELECT_LIVE_RESOURCES_SHARED_CACHE_ENABLED
            } else {
                internal::OPEN_NEXT_ENTRY_SELECT_LIVE_RESOURCES_SHARED_CACHE_DISABLED
            }
        }
        Query::StartEvictionSelectLiveResources => internal::START_EVICTION_SELECT_LIVE_RESOURCES,
        Query::CalculateResourceEntryCountSelectCountFromLiveResources => {
            internal::CALCULATE_RESOURCE_ENTRY_COUNT_SELECT_COUNT_FROM_LIVE_RESOURCES
        }
        Query::CalculateTotalSizeSelectTotalSizeFromLiveResources => {
            internal::CALCULATE_TOTAL_SIZE_SELECT_TOTAL_SIZE_FROM_LIVE_RESOURCES
        }
        Query::LoadInMemoryIndexSelectCacheKeyHashFromLiveResources => {
            internal::LOAD_IN_MEMORY_INDEX_SELECT_CACHE_KEY_HASH_FROM_LIVE_RESOURCES
        }
        Query::LoadInMemoryIndexSelectHintsFromLiveResources => {
            internal::LOAD_IN_MEMORY_INDEX_SELECT_HINTS_FROM_LIVE_RESOURCES
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_query_has_a_string() {
        for query in [
            Query::InitSchemaCreateTableResources,
            Query::InitSchemaCreateTableBlobs,
            Query::IndexResourcesCacheKeyHashDoomed,
            Query::IndexLiveResourcesLastUsed,
            Query::IndexLiveResourcesHints,
            Query::IndexBlobsResIdStart,
            Query::OpenEntrySelectLiveResources,
            Query::CreateEntryInsertIntoResources,
            Query::DoomEntryMarkDoomedResources,
            Query::DeleteDoomedEntryDeleteFromResources,
            Query::DeleteLiveEntryDeleteFromResources,
            Query::DeleteAllEntriesDeleteFromResources,
            Query::DeleteAllEntriesDeleteFromBlobs,
            Query::DeleteLiveEntriesBetweenSelectLiveResources,
            Query::DeleteResourceByResIdsDeleteFromResources,
            Query::DeleteResourceByResIdReturnHash,
            Query::DeleteLiveResourceByResIdReturnUsageAndHash,
            Query::UpdateEntryLastUsedByKeyUpdateResourceLastUsed,
            Query::InsertIntoResources,
            Query::UpdateLastUsed,
            Query::UpdateLastUsedHeader,
            Query::UpdateLastUsedHeaderHints,
            Query::UpdateLastUsedHints,
            Query::UpdateLastUsedBody,
            Query::UpdateLastUsedBodyHints,
            Query::UpdateLastUsedBodyHeader,
            Query::UpdateLastUsedBodyHeaderHints,
            Query::WriteEntryDataUpdateResource,
            Query::MoveBlobsToSharedCacheUpdateResource,
            Query::TrimOverlappingBlobsDeleteContained,
            Query::TrimOverlappingBlobsSelectOverlapping,
            Query::TruncateBlobsAfterDeleteAfter,
            Query::InsertNewBlobInsertIntoBlobs,
            Query::DeleteBlobByIdDeleteFromBlobs,
            Query::DeleteBlobsByResIdDeleteFromBlobs,
            Query::ReadEntryDataSelectOverlapping,
            Query::GetEntryAvailableRangeSelectOverlapping,
            Query::CalculateSizeOfEntriesBetweenSelectLiveResources,
            Query::OpenNextEntrySelectLiveResources,
            Query::StartEvictionSelectLiveResources,
            Query::CalculateResourceEntryCountSelectCountFromLiveResources,
            Query::CalculateTotalSizeSelectTotalSizeFromLiveResources,
            Query::LoadInMemoryIndexSelectCacheKeyHashFromLiveResources,
            Query::LoadInMemoryIndexSelectHintsFromLiveResources,
        ] {
            for shared in [false, true] {
                assert!(!get_query(query, shared).is_empty());
            }
        }
    }

    #[test]
    fn shared_cache_changes_only_the_queries_that_depend_on_it() {
        let shared_only = [
            Query::InitSchemaCreateTableResources,
            Query::OpenEntrySelectLiveResources,
            Query::CreateEntryInsertIntoResources,
            Query::DeleteDoomedEntryDeleteFromResources,
            Query::DeleteLiveEntryDeleteFromResources,
            Query::DeleteResourceByResIdsDeleteFromResources,
            Query::DeleteResourceByResIdReturnHash,
            Query::DeleteLiveResourceByResIdReturnUsageAndHash,
            Query::InsertIntoResources,
            Query::OpenNextEntrySelectLiveResources,
        ];
        for query in shared_only {
            assert_ne!(get_query(query, false), get_query(query, true));
        }
    }

    #[test]
    fn schema_and_plan_queries_cover_every_query_once() {
        // kSchemaAndIndexQueries of the C++ test.
        let schema = [
            Query::InitSchemaCreateTableResources,
            Query::InitSchemaCreateTableBlobs,
            Query::IndexResourcesCacheKeyHashDoomed,
            Query::IndexLiveResourcesLastUsed,
            Query::IndexLiveResourcesHints,
            Query::IndexBlobsResIdStart,
        ];
        // The keys of kAllQueriesAndPlans of the C++ test. Their plans need
        // SQLite's EXPLAIN QUERY PLAN, which is not ported.
        let planned = [
            Query::OpenEntrySelectLiveResources,
            Query::CreateEntryInsertIntoResources,
            Query::DoomEntryMarkDoomedResources,
            Query::DeleteDoomedEntryDeleteFromResources,
            Query::DeleteLiveEntryDeleteFromResources,
            Query::DeleteAllEntriesDeleteFromResources,
            Query::DeleteAllEntriesDeleteFromBlobs,
            Query::DeleteLiveEntriesBetweenSelectLiveResources,
            Query::DeleteResourceByResIdsDeleteFromResources,
            Query::DeleteResourceByResIdReturnHash,
            Query::DeleteLiveResourceByResIdReturnUsageAndHash,
            Query::UpdateEntryLastUsedByKeyUpdateResourceLastUsed,
            Query::InsertIntoResources,
            Query::UpdateLastUsed,
            Query::UpdateLastUsedHeader,
            Query::UpdateLastUsedHeaderHints,
            Query::UpdateLastUsedHints,
            Query::UpdateLastUsedBody,
            Query::UpdateLastUsedBodyHints,
            Query::UpdateLastUsedBodyHeader,
            Query::UpdateLastUsedBodyHeaderHints,
            Query::WriteEntryDataUpdateResource,
            Query::MoveBlobsToSharedCacheUpdateResource,
            Query::TrimOverlappingBlobsDeleteContained,
            Query::TrimOverlappingBlobsSelectOverlapping,
            Query::TruncateBlobsAfterDeleteAfter,
            Query::InsertNewBlobInsertIntoBlobs,
            Query::DeleteBlobByIdDeleteFromBlobs,
            Query::DeleteBlobsByResIdDeleteFromBlobs,
            Query::ReadEntryDataSelectOverlapping,
            Query::GetEntryAvailableRangeSelectOverlapping,
            Query::CalculateSizeOfEntriesBetweenSelectLiveResources,
            Query::OpenNextEntrySelectLiveResources,
            Query::StartEvictionSelectLiveResources,
            Query::CalculateResourceEntryCountSelectCountFromLiveResources,
            Query::CalculateTotalSizeSelectTotalSizeFromLiveResources,
            Query::LoadInMemoryIndexSelectCacheKeyHashFromLiveResources,
            Query::LoadInMemoryIndexSelectHintsFromLiveResources,
        ];
        // The C++ static_assert: the two groups add up to kMaxValue + 1.
        assert_eq!(schema.len(), 6);
        assert_eq!(planned.len(), 38);
        let all: std::collections::HashSet<Query> =
            schema.iter().chain(planned.iter()).copied().collect();
        assert_eq!(all.len(), 44);
        assert!(all.contains(&QUERY_MAX_VALUE));
        // Every query has a string in both modes.
        for query in all {
            for shared in [false, true] {
                assert!(!get_query(query, shared).is_empty());
            }
        }
    }
}
