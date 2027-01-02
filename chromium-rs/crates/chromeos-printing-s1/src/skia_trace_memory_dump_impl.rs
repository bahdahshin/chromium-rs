// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `skia/ext/skia_trace_memory_dump_impl.h` and `.cc`.
//!
//! `SkiaTraceMemoryDumpImpl` writes the memory dumps of Skia into a
//! memory-infra `ProcessMemoryDump`. chromium-base leaves tracing out, so the
//! tracing objects are the traits of this module, and the caller supplies them.
//! Skia's interface `SkTraceMemoryDump` is not in the tree, so its overrides
//! are inherent methods with the same names.

use crate::sk_discardable_memory_chrome::SkDiscardableMemoryChrome;

/// The backing type that Skia may name: `"malloc"`.
const MALLOC_BACKING_TYPE: &str = "malloc";

/// `base::trace_event::MemoryDumpLevelOfDetail`, the part that this file reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MemoryDumpLevelOfDetail {
    /// `kBackground`.
    Background,
    /// `kLight`.
    Light,
    /// `kDetailed`.
    #[default]
    Detailed,
}

/// `SkTraceMemoryDump::LevelOfDetail`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LevelOfDetail {
    /// `kLight_LevelOfDetail`.
    Light,
    /// `kObjectsBreakdowns_LevelOfDetail`.
    ObjectsBreakdowns,
}

/// `base::trace_event::MemoryAllocatorDump`: the calls that this file makes.
pub trait MemoryAllocatorDump {
    /// `AddScalar(name, units, value)`.
    fn add_scalar(&mut self, name: &str, units: &str, value: u64);

    /// `AddString(name, units, value)`.
    fn add_string(&mut self, name: &str, units: &str, value: &str);

    /// `guid()`.
    fn guid(&self) -> u64;
}

/// `base::trace_event::ProcessMemoryDump`: the calls that this file makes.
pub trait ProcessMemoryDump {
    /// `GetOrCreateAllocatorDump(name)`: the dump called `name`, created if it
    /// does not exist yet.
    fn get_or_create_allocator_dump(&mut self, name: &str) -> &mut dyn MemoryAllocatorDump;

    /// `GetAllocatorDump(name)` is not null.
    fn has_allocator_dump(&self, name: &str) -> bool;

    /// `AddSuballocation(guid, name)`.
    fn add_suballocation(&mut self, guid: u64, name: &str);
}

/// `base::trace_event::MemoryDumpManager`: the part that this file reads.
pub trait MemoryDumpManager {
    /// `system_allocator_pool_name()`: the name of the pool of the system
    /// allocator, if there is one.
    fn system_allocator_pool_name(&self) -> Option<&str>;
}

/// Writes the dumps of Skia into a [`ProcessMemoryDump`].
///
/// The object must not outlive the dump call, since the process memory dump is
/// valid only during it.
pub struct SkiaTraceMemoryDumpImpl<'a> {
    dump_name_prefix: String,
    process_memory_dump: &'a mut dyn ProcessMemoryDump,
    manager: &'a dyn MemoryDumpManager,
    request_level: LevelOfDetail,
}

impl<'a> SkiaTraceMemoryDumpImpl<'a> {
    /// The constructor without a prefix: the prefix is the empty string.
    pub fn new(
        level_of_detail: MemoryDumpLevelOfDetail,
        process_memory_dump: &'a mut dyn ProcessMemoryDump,
        manager: &'a dyn MemoryDumpManager,
    ) -> Self {
        Self::with_dump_name_prefix("", level_of_detail, process_memory_dump, manager)
    }

    /// The constructor with a `dump_name_prefix`, which is added to the names
    /// of the dumps of discardable memory.
    pub fn with_dump_name_prefix(
        dump_name_prefix: &str,
        level_of_detail: MemoryDumpLevelOfDetail,
        process_memory_dump: &'a mut dyn ProcessMemoryDump,
        manager: &'a dyn MemoryDumpManager,
    ) -> Self {
        let request_level = if level_of_detail == MemoryDumpLevelOfDetail::Light {
            LevelOfDetail::Light
        } else {
            LevelOfDetail::ObjectsBreakdowns
        };
        Self {
            dump_name_prefix: dump_name_prefix.to_string(),
            process_memory_dump,
            manager,
            request_level,
        }
    }

    /// The process memory dump that the object writes into.
    pub fn process_memory_dump(&mut self) -> &mut dyn ProcessMemoryDump {
        &mut *self.process_memory_dump
    }

    /// `dumpNumericValue`.
    pub fn dump_numeric_value(
        &mut self,
        dump_name: &str,
        value_name: &str,
        units: &str,
        value: u64,
    ) {
        self.process_memory_dump
            .get_or_create_allocator_dump(dump_name)
            .add_scalar(value_name, units, value);
    }

    /// `dumpStringValue`. The units are the empty string.
    pub fn dump_string_value(&mut self, dump_name: &str, value_name: &str, value: &str) {
        self.process_memory_dump
            .get_or_create_allocator_dump(dump_name)
            .add_string(value_name, "", value);
    }

    /// `setMemoryBacking`. Only the `"malloc"` backing is accepted, and the
    /// dump is attached to the system allocator pool when there is one.
    ///
    /// # Panics
    ///
    /// Panics on any other backing type, as the C++ `NOTREACHED()` ends the
    /// process.
    pub fn set_memory_backing(
        &mut self,
        dump_name: &str,
        backing_type: &str,
        _backing_object_id: &str,
    ) {
        if backing_type != MALLOC_BACKING_TYPE {
            unreachable!("setMemoryBacking: unknown backing type {backing_type}");
        }
        let pool_name = self
            .manager
            .system_allocator_pool_name()
            .map(str::to_string);
        let guid = self
            .process_memory_dump
            .get_or_create_allocator_dump(dump_name)
            .guid();
        if let Some(pool_name) = pool_name {
            self.process_memory_dump.add_suballocation(guid, &pool_name);
        }
    }

    /// `setDiscardableMemoryBacking`. The dump of the memory is created under
    /// the prefix and the name.
    pub fn set_discardable_memory_backing(
        &mut self,
        dump_name: &str,
        discardable_memory: &SkDiscardableMemoryChrome,
    ) {
        let name = format!("{}{}", self.dump_name_prefix, dump_name);
        debug_assert!(!self.process_memory_dump.has_allocator_dump(&name));
        let created =
            discardable_memory.create_memory_allocator_dump(&name, &mut *self.process_memory_dump);
        debug_assert!(created);
    }

    /// `getRequestedDetails`.
    pub fn get_requested_details(&self) -> LevelOfDetail {
        self.request_level
    }

    /// `shouldDumpWrappedObjects`: always false, since Chrome dumps the objects
    /// that it imports into Skia.
    pub fn should_dump_wrapped_objects(&self) -> bool {
        false
    }

    /// `dumpWrappedState`.
    ///
    /// # Panics
    ///
    /// Always panics, as the C++ `NOTREACHED()` ends the process.
    pub fn dump_wrapped_state(&mut self, _dump_name: &str, _wrapped: bool) {
        unreachable!("dumpWrappedState is not expected");
    }

    /// `shouldDumpUnbudgetedObjects`: always true. Skia only uses this on
    /// Graphite, which must dump the unbudgeted images and surfaces.
    pub fn should_dump_unbudgeted_objects(&self) -> bool {
        true
    }

    /// `dumpBudgetedState`: a string `budgeted` of `"1"` or `"0"`.
    pub fn dump_budgeted_state(&mut self, dump_name: &str, budgeted: bool) {
        self.process_memory_dump
            .get_or_create_allocator_dump(dump_name)
            .add_string("budgeted", "", if budgeted { "1" } else { "0" });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sk_discardable_memory_chrome::{
        create_chrome, DiscardableMemory, DiscardableMemoryAllocator,
    };
    use std::collections::BTreeMap;

    /// A fake dump. Its scalars and strings are kept by name.
    #[derive(Default)]
    struct FakeAllocatorDump {
        guid: u64,
        scalars: BTreeMap<String, (String, u64)>,
        strings: BTreeMap<String, (String, String)>,
    }

    impl MemoryAllocatorDump for FakeAllocatorDump {
        fn add_scalar(&mut self, name: &str, units: &str, value: u64) {
            self.scalars
                .insert(name.to_string(), (units.to_string(), value));
        }

        fn add_string(&mut self, name: &str, units: &str, value: &str) {
            self.strings
                .insert(name.to_string(), (units.to_string(), value.to_string()));
        }

        fn guid(&self) -> u64 {
            self.guid
        }
    }

    /// A fake process memory dump. Dumps are created in the order of calls.
    #[derive(Default)]
    struct FakeProcessMemoryDump {
        dumps: BTreeMap<String, FakeAllocatorDump>,
        suballocations: Vec<(u64, String)>,
    }

    impl ProcessMemoryDump for FakeProcessMemoryDump {
        fn get_or_create_allocator_dump(&mut self, name: &str) -> &mut dyn MemoryAllocatorDump {
            let next_guid = self.dumps.len() as u64 + 1;
            self.dumps
                .entry(name.to_string())
                .or_insert_with(|| FakeAllocatorDump {
                    guid: next_guid,
                    ..FakeAllocatorDump::default()
                })
        }

        fn has_allocator_dump(&self, name: &str) -> bool {
            self.dumps.contains_key(name)
        }

        fn add_suballocation(&mut self, guid: u64, name: &str) {
            self.suballocations.push((guid, name.to_string()));
        }
    }

    struct FakeManager {
        pool: Option<String>,
    }

    impl MemoryDumpManager for FakeManager {
        fn system_allocator_pool_name(&self) -> Option<&str> {
            self.pool.as_deref()
        }
    }

    #[test]
    fn numeric_and_string_values_are_written_to_the_named_dump() {
        let mut pmd = FakeProcessMemoryDump::default();
        let manager = FakeManager { pool: None };
        let mut dump =
            SkiaTraceMemoryDumpImpl::new(MemoryDumpLevelOfDetail::Detailed, &mut pmd, &manager);
        dump.dump_numeric_value("skia/cache", "size", "bytes", 42);
        dump.dump_string_value("skia/cache", "label", "text");
        let written = &pmd.dumps["skia/cache"];
        assert_eq!(written.scalars["size"], ("bytes".to_string(), 42));
        assert_eq!(
            written.strings["label"],
            ("".to_string(), "text".to_string())
        );
    }

    #[test]
    fn malloc_backing_is_attached_to_the_pool() {
        let mut pmd = FakeProcessMemoryDump::default();
        let manager = FakeManager {
            pool: Some("malloc/partitions".to_string()),
        };
        let mut dump =
            SkiaTraceMemoryDumpImpl::new(MemoryDumpLevelOfDetail::Light, &mut pmd, &manager);
        dump.set_memory_backing("skia/buffer", "malloc", "ignored-id");
        assert_eq!(
            pmd.suballocations,
            vec![(1, "malloc/partitions".to_string())]
        );
    }

    #[test]
    fn malloc_backing_without_a_pool_makes_only_the_dump() {
        let mut pmd = FakeProcessMemoryDump::default();
        let manager = FakeManager { pool: None };
        let mut dump =
            SkiaTraceMemoryDumpImpl::new(MemoryDumpLevelOfDetail::Light, &mut pmd, &manager);
        dump.set_memory_backing("skia/buffer", "malloc", "ignored-id");
        assert!(pmd.has_allocator_dump("skia/buffer"));
        assert!(pmd.suballocations.is_empty());
    }

    #[test]
    #[should_panic(expected = "unknown backing type")]
    fn other_backing_types_end_the_process() {
        let mut pmd = FakeProcessMemoryDump::default();
        let manager = FakeManager { pool: None };
        let mut dump =
            SkiaTraceMemoryDumpImpl::new(MemoryDumpLevelOfDetail::Light, &mut pmd, &manager);
        dump.set_memory_backing("skia/buffer", "gpu", "id");
    }

    #[test]
    fn level_of_detail_is_light_only_for_light_dumps() {
        let mut pmd = FakeProcessMemoryDump::default();
        let manager = FakeManager { pool: None };
        let light =
            SkiaTraceMemoryDumpImpl::new(MemoryDumpLevelOfDetail::Light, &mut pmd, &manager);
        assert_eq!(light.get_requested_details(), LevelOfDetail::Light);
        let background =
            SkiaTraceMemoryDumpImpl::new(MemoryDumpLevelOfDetail::Background, &mut pmd, &manager);
        assert_eq!(
            background.get_requested_details(),
            LevelOfDetail::ObjectsBreakdowns
        );
        let detailed =
            SkiaTraceMemoryDumpImpl::new(MemoryDumpLevelOfDetail::Detailed, &mut pmd, &manager);
        assert_eq!(
            detailed.get_requested_details(),
            LevelOfDetail::ObjectsBreakdowns
        );
    }

    #[test]
    fn flags_of_wrapped_and_unbudgeted_objects() {
        let mut pmd = FakeProcessMemoryDump::default();
        let manager = FakeManager { pool: None };
        let dump =
            SkiaTraceMemoryDumpImpl::new(MemoryDumpLevelOfDetail::Detailed, &mut pmd, &manager);
        assert!(!dump.should_dump_wrapped_objects());
        assert!(dump.should_dump_unbudgeted_objects());
    }

    #[test]
    #[should_panic(expected = "dumpWrappedState")]
    fn dump_wrapped_state_ends_the_process() {
        let mut pmd = FakeProcessMemoryDump::default();
        let manager = FakeManager { pool: None };
        let mut dump =
            SkiaTraceMemoryDumpImpl::new(MemoryDumpLevelOfDetail::Detailed, &mut pmd, &manager);
        dump.dump_wrapped_state("skia/x", true);
    }

    #[test]
    fn budgeted_state_is_a_string_of_one_or_zero() {
        let mut pmd = FakeProcessMemoryDump::default();
        let manager = FakeManager { pool: None };
        let mut dump =
            SkiaTraceMemoryDumpImpl::new(MemoryDumpLevelOfDetail::Detailed, &mut pmd, &manager);
        dump.dump_budgeted_state("skia/a", true);
        dump.dump_budgeted_state("skia/b", false);
        assert_eq!(
            pmd.dumps["skia/a"].strings["budgeted"],
            (String::new(), "1".to_string())
        );
        assert_eq!(
            pmd.dumps["skia/b"].strings["budgeted"],
            (String::new(), "0".to_string())
        );
    }

    /// A discardable memory that records the dump that it creates.
    struct FakeDiscardable {
        bytes: Vec<u8>,
    }

    impl DiscardableMemory for FakeDiscardable {
        fn lock(&mut self) -> bool {
            true
        }

        fn data(&mut self) -> Option<&mut [u8]> {
            Some(&mut self.bytes)
        }

        fn unlock(&mut self) {}

        fn create_memory_allocator_dump(
            &self,
            name: &str,
            pmd: &mut dyn ProcessMemoryDump,
        ) -> bool {
            pmd.get_or_create_allocator_dump(name);
            true
        }
    }

    struct FakeAllocator;

    impl DiscardableMemoryAllocator for FakeAllocator {
        fn allocate_locked_discardable_memory(&self, bytes: usize) -> Box<dyn DiscardableMemory> {
            Box::new(FakeDiscardable {
                bytes: vec![0; bytes],
            })
        }
    }

    #[test]
    fn discardable_backing_uses_the_prefix() {
        let mut pmd = FakeProcessMemoryDump::default();
        let manager = FakeManager { pool: None };
        let chrome = create_chrome(&FakeAllocator, 8);
        let mut dump = SkiaTraceMemoryDumpImpl::with_dump_name_prefix(
            "prefix/",
            MemoryDumpLevelOfDetail::Detailed,
            &mut pmd,
            &manager,
        );
        dump.set_discardable_memory_backing("cache", &chrome);
        assert!(pmd.has_allocator_dump("prefix/cache"));
        assert!(!pmd.has_allocator_dump("cache"));
    }
}
