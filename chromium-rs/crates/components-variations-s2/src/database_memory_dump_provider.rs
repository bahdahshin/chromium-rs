// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sql/database_memory_dump_provider.{h,cc}`.
//!
//! The SQLite calls are the trait [`SqliteDb`], which the caller supplies. The
//! tracing calls are the trait [`ProcessMemoryDump`], since `base/trace_event`
//! is not in the workspace.

use std::sync::{Arc, Mutex, MutexGuard};

/// `MemoryAllocatorDump::kNameSize`.
pub const NAME_SIZE: &str = "size";
/// `MemoryAllocatorDump::kUnitsBytes`.
pub const UNITS_BYTES: &str = "bytes";

/// `SQLITE_OK`.
const SQLITE_OK: i32 = 0;

/// The `base::trace_event::MemoryDumpLevelOfDetail` values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryDumpLevelOfDetail {
    Background,
    Light,
    Detailed,
}

/// The `base::trace_event::MemoryDumpArgs` that `OnMemoryDump` reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryDumpArgs {
    pub level_of_detail: MemoryDumpLevelOfDetail,
}

/// The `base::trace_event::ProcessMemoryDump` and `MemoryAllocatorDump` calls
/// that this file makes. `Guid` is what `MemoryAllocatorDump::guid()` gives.
pub trait ProcessMemoryDump {
    type Guid: Copy;

    /// `CreateAllocatorDump(name)`.
    fn create_allocator_dump(&mut self, name: &str) -> Self::Guid;

    /// `MemoryAllocatorDump::AddScalar(name, units, value)` on `dump`.
    fn add_scalar(&mut self, dump: Self::Guid, name: &str, units: &str, value: u64);

    /// `AddSuballocation(guid, target_node_name)`.
    fn add_suballocation(&mut self, dump: Self::Guid, target_node_name: &str);
}

/// The `sqlite3_db_status` options that this file reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DbStatusOp {
    /// `SQLITE_DBSTATUS_CACHE_USED`.
    CacheUsed,
    /// `SQLITE_DBSTATUS_SCHEMA_USED`.
    SchemaUsed,
    /// `SQLITE_DBSTATUS_STMT_USED`.
    StmtUsed,
}

/// A SQLite connection, as the calls of this file see it.
pub trait SqliteDb: Send + Sync {
    /// `sqlite3_db_status(db, op, &current, &high_watermark, 0)`. Returns the
    /// result code and the current value. The high watermark is not read, and
    /// the flag that resets it is zero.
    fn db_status(&self, op: DbStatusOp) -> (i32, i32);
}

/// The memory use that `GetDbMemoryUsage` reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct MemoryUsageResult {
    is_valid: bool,
    cache_size: i32,
    schema_size: i32,
    statement_size: i32,
}

impl MemoryUsageResult {
    /// The sum that is reported as `size`. In C++ this is `int` arithmetic,
    /// which overflows, so it wraps here.
    fn total(&self) -> i32 {
        self.cache_size
            .wrapping_add(self.schema_size)
            .wrapping_add(self.statement_size)
    }
}

/// Reports the memory use of one SQLite connection in memory dumps.
///
/// The connection is not owned by this type. The C++ keeps a raw pointer that
/// the owner clears with [`DatabaseMemoryDumpProvider::reset_database`]. Here
/// the owner passes an `Arc`, and `reset_database` drops it.
#[derive(Debug)]
pub struct DatabaseMemoryDumpProvider {
    /// Guards the connection, so that it is not reset while the stats are read.
    db: Mutex<Option<Arc<dyn SqliteDb>>>,
    connection_name: String,
}

impl std::fmt::Debug for dyn SqliteDb {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SqliteDb")
    }
}

impl DatabaseMemoryDumpProvider {
    pub fn new(db: Arc<dyn SqliteDb>, name: &str) -> Self {
        Self {
            db: Mutex::new(Some(db)),
            connection_name: name.to_string(),
        }
    }

    /// Clears the connection. After this, the provider reports no memory use.
    pub fn reset_database(&self) {
        *self.lock_db() = None;
    }

    /// `MemoryDumpProvider::OnMemoryDump`. At the light level this does nothing
    /// and returns true. Returns false if the connection is gone.
    pub fn on_memory_dump<P: ProcessMemoryDump>(&self, args: MemoryDumpArgs, pmd: &mut P) -> bool {
        if args.level_of_detail == MemoryDumpLevelOfDetail::Light {
            return true;
        }

        let memory_usage = self.get_db_memory_usage();
        if !memory_usage.is_valid {
            return false;
        }

        let dump = pmd.create_allocator_dump(&self.format_dump_name());
        pmd.add_scalar(dump, NAME_SIZE, UNITS_BYTES, memory_usage.total() as u64);
        pmd.add_scalar(
            dump,
            "cache_size",
            UNITS_BYTES,
            memory_usage.cache_size as u64,
        );
        pmd.add_scalar(
            dump,
            "schema_size",
            UNITS_BYTES,
            memory_usage.schema_size as u64,
        );
        pmd.add_scalar(
            dump,
            "statement_size",
            UNITS_BYTES,
            memory_usage.statement_size as u64,
        );
        true
    }

    /// Reports the memory use into `pmd` under `dump_name`. The owner calls this
    /// when it is asked to report. Returns false if the connection is gone.
    pub fn report_memory_usage<P: ProcessMemoryDump>(&self, pmd: &mut P, dump_name: &str) -> bool {
        let memory_usage = self.get_db_memory_usage();
        if !memory_usage.is_valid {
            return false;
        }

        let dump = pmd.create_allocator_dump(dump_name);
        pmd.add_scalar(dump, NAME_SIZE, UNITS_BYTES, memory_usage.total() as u64);
        pmd.add_suballocation(dump, &self.format_dump_name());
        true
    }

    fn lock_db(&self) -> MutexGuard<'_, Option<Arc<dyn SqliteDb>>> {
        // The guarded value is only replaced, never left half-written, so a
        // poisoned lock is still safe to use.
        match self.db.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    fn get_db_memory_usage(&self) -> MemoryUsageResult {
        let mut result = MemoryUsageResult::default();

        // The lock is held here, so that the connection is not reset while the
        // stats are collected.
        let guard = self.lock_db();
        let Some(db) = guard.as_ref() else {
            debug_assert!(!result.is_valid);
            return result;
        };

        // The calls below read the high watermark too, which is not kept. The
        // C++ checks the shared cache size under DCHECK, which is left out.
        let (code, cache_size) = db.db_status(DbStatusOp::CacheUsed);
        debug_assert_eq!(
            code, SQLITE_OK,
            "sqlite3_db_status(SQLITE_DBSTATUS_CACHE_USED) failed"
        );
        result.cache_size = cache_size;

        let (code, schema_size) = db.db_status(DbStatusOp::SchemaUsed);
        debug_assert_eq!(
            code, SQLITE_OK,
            "sqlite3_db_status(SQLITE_DBSTATUS_SCHEMA_USED) failed"
        );
        result.schema_size = schema_size;

        let (code, statement_size) = db.db_status(DbStatusOp::StmtUsed);
        debug_assert_eq!(
            code, SQLITE_OK,
            "sqlite3_db_status(SQLITE_DBSTATUS_STMT_USED) failed"
        );
        result.statement_size = statement_size;

        result.is_valid = true;
        result
    }

    /// `sqlite/<name>_connection/0x<address>`, where the address is this
    /// provider's, in upper-case hex.
    fn format_dump_name(&self) -> String {
        let name = if self.connection_name.is_empty() {
            "Unknown"
        } else {
            self.connection_name.as_str()
        };
        let address = self as *const Self as usize;
        format!("sqlite/{name}_connection/0x{address:X}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A connection whose `db_status` values are fixed.
    struct FakeDb {
        cache: (i32, i32),
        schema: (i32, i32),
        stmt: (i32, i32),
    }

    impl SqliteDb for FakeDb {
        fn db_status(&self, op: DbStatusOp) -> (i32, i32) {
            match op {
                DbStatusOp::CacheUsed => self.cache,
                DbStatusOp::SchemaUsed => self.schema,
                DbStatusOp::StmtUsed => self.stmt,
            }
        }
    }

    fn fake_db(cache: i32, schema: i32, stmt: i32) -> Arc<dyn SqliteDb> {
        Arc::new(FakeDb {
            cache: (SQLITE_OK, cache),
            schema: (SQLITE_OK, schema),
            stmt: (SQLITE_OK, stmt),
        })
    }

    /// Records each call, so that tests can check them.
    #[derive(Default)]
    struct FakePmd {
        dumps: Vec<String>,
        scalars: Vec<(String, String, String, u64)>,
        suballocations: Vec<(usize, String)>,
    }

    impl ProcessMemoryDump for FakePmd {
        type Guid = usize;

        fn create_allocator_dump(&mut self, name: &str) -> usize {
            self.dumps.push(name.to_string());
            self.dumps.len() - 1
        }

        fn add_scalar(&mut self, dump: usize, name: &str, units: &str, value: u64) {
            self.scalars
                .push((dump.to_string(), name.to_string(), units.to_string(), value));
        }

        fn add_suballocation(&mut self, dump: usize, target: &str) {
            self.suballocations.push((dump, target.to_string()));
        }
    }

    #[test]
    fn light_level_reports_nothing_and_succeeds() {
        let provider = DatabaseMemoryDumpProvider::new(fake_db(1, 2, 3), "test");
        let mut pmd = FakePmd::default();
        let args = MemoryDumpArgs {
            level_of_detail: MemoryDumpLevelOfDetail::Light,
        };
        assert!(provider.on_memory_dump(args, &mut pmd));
        assert!(pmd.dumps.is_empty());
        assert!(pmd.scalars.is_empty());
    }

    #[test]
    fn detailed_level_reports_sizes() {
        let provider = DatabaseMemoryDumpProvider::new(fake_db(10, 20, 30), "history");
        let mut pmd = FakePmd::default();
        let args = MemoryDumpArgs {
            level_of_detail: MemoryDumpLevelOfDetail::Detailed,
        };
        assert!(provider.on_memory_dump(args, &mut pmd));
        assert_eq!(pmd.dumps, vec![provider.format_dump_name()]);
        let expected = [
            ("0", "size", "bytes", 60),
            ("0", "cache_size", "bytes", 10),
            ("0", "schema_size", "bytes", 20),
            ("0", "statement_size", "bytes", 30),
        ];
        let got: Vec<(&str, &str, &str, u64)> = pmd
            .scalars
            .iter()
            .map(|(d, n, u, v)| (d.as_str(), n.as_str(), u.as_str(), *v))
            .collect();
        assert_eq!(got, expected);
    }

    #[test]
    fn negative_values_wrap_as_in_c() {
        // An `int` of -1 converts to uint64 as all ones, as it does in C++.
        let provider = DatabaseMemoryDumpProvider::new(fake_db(-1, 0, 0), "");
        let mut pmd = FakePmd::default();
        assert!(provider.report_memory_usage(&mut pmd, "dump"));
        assert_eq!(pmd.scalars.len(), 1);
        assert_eq!(pmd.scalars[0].3, u64::MAX);
    }

    #[test]
    fn empty_name_is_unknown() {
        let provider = DatabaseMemoryDumpProvider::new(fake_db(0, 0, 0), "");
        assert!(provider
            .format_dump_name()
            .starts_with("sqlite/Unknown_connection/0x"));
    }

    #[test]
    fn report_memory_usage_adds_suballocation() {
        let provider = DatabaseMemoryDumpProvider::new(fake_db(1, 2, 3), "x");
        let mut pmd = FakePmd::default();
        assert!(provider.report_memory_usage(&mut pmd, "my_dump"));
        assert_eq!(pmd.dumps, vec!["my_dump".to_string()]);
        assert_eq!(
            pmd.scalars,
            vec![("0".into(), "size".into(), "bytes".into(), 6)]
        );
        assert_eq!(pmd.suballocations, vec![(0, provider.format_dump_name())]);
    }

    #[test]
    fn reset_database_stops_reporting() {
        let provider = DatabaseMemoryDumpProvider::new(fake_db(1, 1, 1), "x");
        provider.reset_database();
        let mut pmd = FakePmd::default();
        let args = MemoryDumpArgs {
            level_of_detail: MemoryDumpLevelOfDetail::Detailed,
        };
        assert!(!provider.on_memory_dump(args, &mut pmd));
        assert!(!provider.report_memory_usage(&mut pmd, "dump"));
        assert!(pmd.dumps.is_empty());
    }
}
