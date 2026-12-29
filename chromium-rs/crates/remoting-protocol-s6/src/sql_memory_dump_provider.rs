// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sql/sql_memory_dump_provider.{h,cc}`.
//!
//! The C++ class asks SQLite for its memory use and reports it to the
//! memory-dump tracing. SQLite is a third-party library that no crate of this
//! tree binds, so the `sqlite3_status64` call is the trait [`SqliteStatus`].
//! The memory dump is the trait [`ProcessMemoryDump`], which takes the calls
//! that `OnMemoryDump` makes.

use sql_s1::sqlite_result_code::to_sqlite_result_code;
use sql_s1::sqlite_result_code_values::SqliteResultCode;
use std::cell::RefCell;
use std::rc::Rc;

/// `SQLITE_STATUS_MEMORY_USED` and `SQLITE_STATUS_MALLOC_COUNT`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SqliteStatusOp {
    /// `SQLITE_STATUS_MEMORY_USED`.
    MemoryUsed,
    /// `SQLITE_STATUS_MALLOC_COUNT`.
    MallocCount,
}

/// The result of `sqlite3_status64`: the SQLite result code, the current value
/// and the high-water mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SqliteStatusResult {
    /// The raw SQLite result code, as `sqlite3_status64` returns it.
    pub result_code: i32,
    /// The current value of the status (`*pCurrent`).
    pub current: i64,
    /// The high-water mark of the status (`*pHighwater`).
    pub high_water: i64,
}

/// The part of the SQLite library that the memory dump uses.
pub trait SqliteStatus {
    /// `sqlite3_status64(op, &current, &high_water, reset_flag)`.
    fn status64(&self, op: SqliteStatusOp, reset: bool) -> SqliteStatusResult;
}

impl<T: SqliteStatus + ?Sized> SqliteStatus for Box<T> {
    fn status64(&self, op: SqliteStatusOp, reset: bool) -> SqliteStatusResult {
        (**self).status64(op, reset)
    }
}

/// The provider that [`get_instance`] returns: its SQLite library is boxed, so
/// that the provider does not depend on the library's type.
pub type InstanceProvider = SqlMemoryDumpProvider<Box<dyn SqliteStatus>>;

thread_local! {
    static INSTANCE: RefCell<Option<Rc<InstanceProvider>>> = const { RefCell::new(None) };
}

/// `SqlMemoryDumpProvider::GetInstance`. Returns the provider of the current
/// thread. The first call on a thread creates it with the SQLite library that
/// `make_sqlite` returns; later calls on that thread return the same provider,
/// and `make_sqlite` is not called again.
///
/// The C++ singleton is one for the whole process. Here each thread has its
/// own, because the SQLite library is a trait object supplied by the caller.
pub fn get_instance(make_sqlite: impl FnOnce() -> Box<dyn SqliteStatus>) -> Rc<InstanceProvider> {
    let existing = INSTANCE.with(|slot| slot.borrow().clone());
    if let Some(provider) = existing {
        return provider;
    }
    let provider = Rc::new(SqlMemoryDumpProvider::new(make_sqlite()));
    INSTANCE.with(|slot| *slot.borrow_mut() = Some(Rc::clone(&provider)));
    provider
}

/// The unit names of `base::trace_event::MemoryAllocatorDump`.
pub const K_NAME_SIZE: &str = "size";
/// `MemoryAllocatorDump::kUnitsBytes`.
pub const K_UNITS_BYTES: &str = "bytes";
/// `MemoryAllocatorDump::kUnitsObjects`.
pub const K_UNITS_OBJECTS: &str = "objects";

/// The `ProcessMemoryDump` calls that `OnMemoryDump` makes.
pub trait ProcessMemoryDump {
    /// `pmd->CreateAllocatorDump(name)`. The new dump is named `name`.
    fn create_allocator_dump(&mut self, name: &str);
    /// `dump->AddScalar(name, units, value)` on the dump named `dump_name`.
    fn add_scalar(&mut self, dump_name: &str, scalar_name: &str, units: &str, value: i64);
    /// `pmd->AddSuballocation(dump->guid(), pool_name)` for the dump named
    /// `dump_name`.
    fn add_suballocation(&mut self, dump_name: &str, pool_name: &str);
}

/// The arguments of `OnMemoryDump` that the port uses. The level of detail is
/// not used by this provider.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MemoryDumpArgs;

/// `sql::SqlMemoryDumpProvider`: reports the memory that SQLite uses.
pub struct SqlMemoryDumpProvider<S: SqliteStatus> {
    sqlite: S,
}

impl<S: SqliteStatus> SqlMemoryDumpProvider<S> {
    /// Creates a provider that reads the status of `sqlite`.
    pub fn new(sqlite: S) -> Self {
        Self { sqlite }
    }

    /// `SqlMemoryDumpProvider::GetMemoryUse`. Returns the memory used by SQLite,
    /// in bytes. When `high_water` is `Some`, the high-water mark is stored in
    /// it, and the mark is reset afterwards.
    pub fn get_memory_use(&self, high_water: Option<&mut i64>) -> i64 {
        let reset = high_water.is_some();
        let status = self.sqlite.status64(SqliteStatusOp::MemoryUsed, reset);
        let result_code = to_sqlite_result_code(status.result_code);
        debug_assert_eq!(
            result_code,
            SqliteResultCode::OK,
            "sqlite3_status64(STATUS_MEMORY_USED) failed"
        );
        if let Some(high_water) = high_water {
            *high_water = status.high_water;
        }
        status.current
    }

    /// `SqlMemoryDumpProvider::OnMemoryDump`. `system_allocator_pool_name` is
    /// `MemoryDumpManager::GetInstance()->system_allocator_pool_name()`, or
    /// `None` when the manager has no such name. Always returns true.
    pub fn on_memory_dump(
        &self,
        _args: &MemoryDumpArgs,
        pmd: &mut dyn ProcessMemoryDump,
        system_allocator_pool_name: Option<&str>,
    ) -> bool {
        let mut memory_high_water = 0i64;
        let memory_used = self.get_memory_use(Some(&mut memory_high_water));

        let dump_name = "sqlite";
        pmd.create_allocator_dump(dump_name);
        pmd.add_scalar(dump_name, K_NAME_SIZE, K_UNITS_BYTES, memory_used);
        pmd.add_scalar(
            dump_name,
            "malloc_high_wmark_size",
            K_UNITS_BYTES,
            memory_high_water,
        );

        let malloc = self.sqlite.status64(SqliteStatusOp::MallocCount, false);
        let malloc_result = to_sqlite_result_code(malloc.result_code);
        debug_assert_eq!(
            malloc_result,
            SqliteResultCode::OK,
            "sqlite3_status64(SQLITE_STATUS_MALLOC_COUNT) failed"
        );
        pmd.add_scalar(dump_name, "malloc_count", K_UNITS_OBJECTS, malloc.current);

        if let Some(pool) = system_allocator_pool_name {
            pmd.add_suballocation(dump_name, pool);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// A SQLite library with fixed status values. It records the reset flags
    /// that it was called with.
    struct FakeSqlite {
        memory_used: i64,
        memory_high_water: i64,
        malloc_count: i64,
        result_code: i32,
        reset_flags: RefCell<Vec<bool>>,
        malloc_calls: Cell<u32>,
    }

    impl FakeSqlite {
        fn new(memory_used: i64, memory_high_water: i64, malloc_count: i64) -> Self {
            Self {
                memory_used,
                memory_high_water,
                malloc_count,
                result_code: 0,
                reset_flags: RefCell::new(Vec::new()),
                malloc_calls: Cell::new(0),
            }
        }
    }

    impl SqliteStatus for FakeSqlite {
        fn status64(&self, op: SqliteStatusOp, reset: bool) -> SqliteStatusResult {
            match op {
                SqliteStatusOp::MemoryUsed => {
                    self.reset_flags.borrow_mut().push(reset);
                    SqliteStatusResult {
                        result_code: self.result_code,
                        current: self.memory_used,
                        high_water: self.memory_high_water,
                    }
                }
                SqliteStatusOp::MallocCount => {
                    self.malloc_calls.set(self.malloc_calls.get() + 1);
                    SqliteStatusResult {
                        result_code: self.result_code,
                        current: self.malloc_count,
                        high_water: -1,
                    }
                }
            }
        }
    }

    /// A memory dump that records what it was given.
    #[derive(Default)]
    struct FakeDump {
        allocator_dumps: Vec<String>,
        scalars: Vec<(String, String, String, i64)>,
        suballocations: Vec<(String, String)>,
    }

    impl ProcessMemoryDump for FakeDump {
        fn create_allocator_dump(&mut self, name: &str) {
            self.allocator_dumps.push(name.to_string());
        }
        fn add_scalar(&mut self, dump_name: &str, scalar_name: &str, units: &str, value: i64) {
            self.scalars.push((
                dump_name.to_string(),
                scalar_name.to_string(),
                units.to_string(),
                value,
            ));
        }
        fn add_suballocation(&mut self, dump_name: &str, pool_name: &str) {
            self.suballocations
                .push((dump_name.to_string(), pool_name.to_string()));
        }
    }

    #[test]
    fn get_memory_use_without_high_water_does_not_reset() {
        let provider = SqlMemoryDumpProvider::new(FakeSqlite::new(4096, 8192, 7));
        assert_eq!(provider.get_memory_use(None), 4096);
        assert_eq!(provider.sqlite.reset_flags.borrow().as_slice(), &[false]);
    }

    #[test]
    fn get_memory_use_with_high_water_stores_it_and_resets() {
        let provider = SqlMemoryDumpProvider::new(FakeSqlite::new(4096, 8192, 7));
        let mut high_water = -5;
        assert_eq!(provider.get_memory_use(Some(&mut high_water)), 4096);
        assert_eq!(high_water, 8192);
        assert_eq!(provider.sqlite.reset_flags.borrow().as_slice(), &[true]);
    }

    #[test]
    fn on_memory_dump_creates_the_sqlite_dump() {
        let provider = SqlMemoryDumpProvider::new(FakeSqlite::new(1000, 2000, 42));
        let mut pmd = FakeDump::default();
        assert!(provider.on_memory_dump(&MemoryDumpArgs, &mut pmd, None));
        assert_eq!(pmd.allocator_dumps, vec!["sqlite".to_string()]);
        assert_eq!(
            pmd.scalars,
            vec![
                (
                    "sqlite".to_string(),
                    "size".to_string(),
                    "bytes".to_string(),
                    1000
                ),
                (
                    "sqlite".to_string(),
                    "malloc_high_wmark_size".to_string(),
                    "bytes".to_string(),
                    2000
                ),
                (
                    "sqlite".to_string(),
                    "malloc_count".to_string(),
                    "objects".to_string(),
                    42
                ),
            ]
        );
        assert!(pmd.suballocations.is_empty());
        assert_eq!(provider.sqlite.malloc_calls.get(), 1);
    }

    #[test]
    fn on_memory_dump_adds_suballocation_for_system_allocator_pool() {
        let provider = SqlMemoryDumpProvider::new(FakeSqlite::new(1, 2, 3));
        let mut pmd = FakeDump::default();
        assert!(provider.on_memory_dump(&MemoryDumpArgs, &mut pmd, Some("partition_alloc")));
        assert_eq!(
            pmd.suballocations,
            vec![("sqlite".to_string(), "partition_alloc".to_string())]
        );
    }

    #[test]
    fn on_memory_dump_reports_zero_memory_use() {
        let provider = SqlMemoryDumpProvider::new(FakeSqlite::new(0, 0, 0));
        let mut pmd = FakeDump::default();
        assert!(provider.on_memory_dump(&MemoryDumpArgs, &mut pmd, None));
        assert_eq!(pmd.scalars[0].3, 0);
        assert_eq!(pmd.scalars[2].3, 0);
    }

    /// `SQLMemoryDumpProviderTest.OnMemoryDump`. The C++ test opens a database
    /// and dumps the process singleton. Here the SQLite library is the fake, and
    /// the test checks that the singleton creates the "sqlite" dump.
    /// The singleton is per thread, and this is the only test that calls
    /// `get_instance`, so the test does not depend on the order of the tests.
    #[test]
    fn get_instance_on_memory_dump_creates_sqlite_dump() {
        let provider = get_instance(|| Box::new(FakeSqlite::new(512, 1024, 3)));
        let mut pmd = FakeDump::default();
        assert!(provider.on_memory_dump(&MemoryDumpArgs, &mut pmd, None));
        assert!(pmd.allocator_dumps.iter().any(|name| name == "sqlite"));

        // A second call returns the same provider and keeps the first library.
        let second = get_instance(|| Box::new(FakeSqlite::new(100, 200, 300)));
        assert!(Rc::ptr_eq(&provider, &second));
        assert_eq!(second.get_memory_use(None), 512);
    }
}
