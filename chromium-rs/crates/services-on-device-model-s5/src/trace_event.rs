// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts of `base/trace_event` that the memory instrumentation mojom
//! traits read and write: `memory_dump_request_args.h`,
//! `memory_allocator_dump_guid.{h,cc}`, `memory_allocator_dump.{h,cc}` and
//! `process_memory_dump.{h,cc}`.
//!
//! The classes here hold the members and the methods that the traits and their
//! unit tests use. The rest of `ProcessMemoryDump` (black-hole dumps, the
//! allowlist, shared-memory edges, `MoveFrom`, the trace output) is not ported.
//!
//! The string form of a GUID is hashed with SHA-256 through a
//! [`crypto_s1::primitives::Primitives`] implementation that the caller passes
//! in, as with the other hashes of this crate.

use std::cell::Cell;
use std::collections::BTreeMap;

use chromium_base::token::UnguessableToken;
use crypto_s1::primitives::Primitives;

/// `base::trace_event::MemoryDumpType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MemoryDumpType {
    #[default]
    PeriodicInterval,
    ExplicitlyTriggered,
    SummaryOnly,
}

/// `base::trace_event::MemoryDumpLevelOfDetail`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MemoryDumpLevelOfDetail {
    Background,
    #[default]
    Light,
    Detailed,
}

/// `base::trace_event::MemoryDumpDeterminism`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MemoryDumpDeterminism {
    #[default]
    None,
    ForceGc,
}

/// `base::trace_event::MemoryDumpArgs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryDumpArgs {
    pub level_of_detail: MemoryDumpLevelOfDetail,
    pub determinism: MemoryDumpDeterminism,
}

impl MemoryDumpArgs {
    /// `MemoryDumpArgs{level_of_detail}`: the determinism is the default.
    pub fn new(level_of_detail: MemoryDumpLevelOfDetail) -> Self {
        Self {
            level_of_detail,
            determinism: MemoryDumpDeterminism::None,
        }
    }
}

/// `base::trace_event::MemoryDumpRequestArgs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryDumpRequestArgs {
    pub dump_guid: u64,
    pub dump_type: MemoryDumpType,
    pub level_of_detail: MemoryDumpLevelOfDetail,
    pub determinism: MemoryDumpDeterminism,
}

impl MemoryDumpRequestArgs {
    /// The C++ aggregate `{dump_guid, dump_type, level_of_detail}`, where the
    /// determinism is value-initialized to `kNone`.
    pub fn new(
        dump_guid: u64,
        dump_type: MemoryDumpType,
        level_of_detail: MemoryDumpLevelOfDetail,
    ) -> Self {
        Self {
            dump_guid,
            dump_type,
            level_of_detail,
            determinism: MemoryDumpDeterminism::None,
        }
    }
}

/// `base::trace_event::MemoryAllocatorDumpGuid`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MemoryAllocatorDumpGuid(u64);

impl MemoryAllocatorDumpGuid {
    /// `MemoryAllocatorDumpGuid(uint64_t)`.
    pub fn new(guid: u64) -> Self {
        Self(guid)
    }

    /// `MemoryAllocatorDumpGuid(const std::string&)`: the first eight bytes of
    /// the SHA-256 digest of `guid_str`, read as a little-endian integer.
    pub fn from_string(primitives: &dyn Primitives, guid_str: &str) -> Self {
        let digest = crypto_s1::hash::sha256(primitives, guid_str.as_bytes());
        let mut first = [0u8; 8];
        first.copy_from_slice(&digest[..8]);
        Self(u64::from_le_bytes(first))
    }

    /// `ToUint64()`.
    pub fn to_uint64(self) -> u64 {
        self.0
    }

    /// `ToString()`: the value in lower-case hexadecimal, without a prefix.
    pub fn to_string_hex(self) -> String {
        format!("{:x}", self.0)
    }
}

/// `MemoryAllocatorDump::Entry::value`: the `kUint64` or `kString` member.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntryValue {
    Uint64(u64),
    String(String),
}

/// `MemoryAllocatorDump::Entry`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub units: String,
    pub value: EntryValue,
}

impl Entry {
    /// `Entry(name, units, uint64_t)`.
    pub fn new_uint64(name: &str, units: &str, value: u64) -> Self {
        Self {
            name: name.to_owned(),
            units: units.to_owned(),
            value: EntryValue::Uint64(value),
        }
    }

    /// `Entry(name, units, std::string)`.
    pub fn new_string(name: &str, units: &str, value: &str) -> Self {
        Self {
            name: name.to_owned(),
            units: units.to_owned(),
            value: EntryValue::String(value.to_owned()),
        }
    }
}

/// `base::trace_event::MemoryAllocatorDump`.
#[derive(Debug)]
pub struct MemoryAllocatorDump {
    absolute_name: String,
    guid: MemoryAllocatorDumpGuid,
    level_of_detail: MemoryDumpLevelOfDetail,
    flags: u32,
    entries: Vec<Entry>,
    // Lazy, for GetSizeInternal(): once read, the value is kept.
    cached_size: Cell<Option<u64>>,
}

impl MemoryAllocatorDump {
    /// `Flags::kDefault`.
    pub const DEFAULT: u32 = 0;
    /// `Flags::kWeak`.
    pub const WEAK: u32 = 1 << 0;

    /// `MemoryAllocatorDump(absolute_name, level_of_detail, guid)`. The C++
    /// DCHECKs on the name are not checked here, because the name can come
    /// from a renderer.
    pub fn new(
        absolute_name: &str,
        level_of_detail: MemoryDumpLevelOfDetail,
        guid: MemoryAllocatorDumpGuid,
    ) -> Self {
        Self {
            absolute_name: absolute_name.to_owned(),
            guid,
            level_of_detail,
            flags: Self::DEFAULT,
            entries: Vec::new(),
            cached_size: Cell::new(None),
        }
    }

    /// `absolute_name()`.
    pub fn absolute_name(&self) -> &str {
        &self.absolute_name
    }

    /// `guid()`.
    pub fn guid(&self) -> MemoryAllocatorDumpGuid {
        self.guid
    }

    /// `level_of_detail()`.
    pub fn level_of_detail(&self) -> MemoryDumpLevelOfDetail {
        self.level_of_detail
    }

    /// `flags()`.
    pub fn flags(&self) -> u32 {
        self.flags
    }

    /// `set_flags(flags)`: sets the bits of `flags`.
    pub fn set_flags(&mut self, flags: u32) {
        self.flags |= flags;
    }

    /// `clear_flags(flags)`: clears the bits of `flags`.
    pub fn clear_flags(&mut self, flags: u32) {
        self.flags &= !flags;
    }

    /// `entries()`, in the order they were added.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// `mutable_entries_for_serialization()`: the entries as they are stored.
    pub fn entries_for_serialization_mut(&mut self) -> &mut Vec<Entry> {
        &mut self.entries
    }

    /// `AddScalar(name, units, value)`.
    pub fn add_scalar(&mut self, name: &str, units: &str, value: u64) {
        self.entries.push(Entry::new_uint64(name, units, value));
    }

    /// `AddString(name, units, value)`. `NOTREACHED()` in background mode.
    ///
    /// # Panics
    ///
    /// Panics if the level of detail is `Background`, as the C++ NOTREACHED does.
    pub fn add_string(&mut self, name: &str, units: &str, value: &str) {
        assert!(
            self.level_of_detail != MemoryDumpLevelOfDetail::Background,
            "AddString is not allowed in background mode"
        );
        self.entries.push(Entry::new_string(name, units, value));
    }

    /// `GetSizeInternal()`: the first `size` entry in bytes, or 0. The value is
    /// cached after it is found, as in C++. The name is compared up to its
    /// first NUL byte, as `strcmp` does.
    pub fn get_size_internal(&self) -> u64 {
        if let Some(cached) = self.cached_size.get() {
            return cached;
        }
        for entry in &self.entries {
            if let EntryValue::Uint64(value) = entry.value {
                if entry.units == "bytes" && entry.name.split('\0').next() == Some("size") {
                    self.cached_size.set(Some(value));
                    return value;
                }
            }
        }
        0
    }
}

/// `ProcessMemoryDump::MemoryAllocatorDumpEdge`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryAllocatorDumpEdge {
    pub source: MemoryAllocatorDumpGuid,
    pub target: MemoryAllocatorDumpGuid,
    pub importance: i32,
    pub overridable: bool,
}

/// `base::trace_event::ProcessMemoryDump`, with the members listed in the
/// module documentation.
#[derive(Debug)]
pub struct ProcessMemoryDump {
    process_token: UnguessableToken,
    dump_args: MemoryDumpArgs,
    // Keyed by the absolute name, in the order of std::map<std::string, ...>.
    allocator_dumps: BTreeMap<String, MemoryAllocatorDump>,
    // Keyed by the source GUID, in the order of std::map<Guid, Edge>.
    allocator_dumps_edges: BTreeMap<MemoryAllocatorDumpGuid, MemoryAllocatorDumpEdge>,
}

impl ProcessMemoryDump {
    /// `ProcessMemoryDump(dump_args)`. The process token is passed in, and is
    /// used to derive the GUIDs of [`Self::create_allocator_dump`].
    pub fn new(dump_args: MemoryDumpArgs, process_token: UnguessableToken) -> Self {
        Self {
            process_token,
            dump_args,
            allocator_dumps: BTreeMap::new(),
            allocator_dumps_edges: BTreeMap::new(),
        }
    }

    /// `dump_args()`.
    pub fn dump_args(&self) -> MemoryDumpArgs {
        self.dump_args
    }

    /// `allocator_dumps()`, by absolute name.
    pub fn allocator_dumps(&self) -> &BTreeMap<String, MemoryAllocatorDump> {
        &self.allocator_dumps
    }

    /// `allocator_dumps_edges()`, by source GUID.
    pub fn allocator_dumps_edges(
        &self,
    ) -> &BTreeMap<MemoryAllocatorDumpGuid, MemoryAllocatorDumpEdge> {
        &self.allocator_dumps_edges
    }

    /// `GetAllocatorDump(name)`.
    pub fn get_allocator_dump(&self, absolute_name: &str) -> Option<&MemoryAllocatorDump> {
        self.allocator_dumps.get(absolute_name)
    }

    /// `CreateAllocatorDump(absolute_name)`: the GUID is derived from the
    /// process token and the name. The C++ `GetDumpId` formats the name with
    /// `c_str()`, so the GUID uses the name only up to its first NUL byte.
    pub fn create_allocator_dump(
        &mut self,
        absolute_name: &str,
        primitives: &dyn Primitives,
    ) -> &mut MemoryAllocatorDump {
        let name_for_guid = absolute_name.split('\0').next().unwrap_or_default();
        let guid = MemoryAllocatorDumpGuid::from_string(
            primitives,
            &format!("{}:{}", self.process_token, name_for_guid),
        );
        self.create_allocator_dump_with_guid(absolute_name, guid)
    }

    /// `CreateAllocatorDump(absolute_name, guid)`. If a dump has the same name,
    /// the existing dump is returned, as the C++ insertion does.
    pub fn create_allocator_dump_with_guid(
        &mut self,
        absolute_name: &str,
        guid: MemoryAllocatorDumpGuid,
    ) -> &mut MemoryAllocatorDump {
        let level_of_detail = self.dump_args.level_of_detail;
        self.allocator_dumps
            .entry(absolute_name.to_owned())
            .or_insert_with(|| MemoryAllocatorDump::new(absolute_name, level_of_detail, guid))
    }

    /// `GetSharedGlobalAllocatorDump(guid)`.
    pub fn get_shared_global_allocator_dump(
        &self,
        guid: MemoryAllocatorDumpGuid,
    ) -> Option<&MemoryAllocatorDump> {
        self.get_allocator_dump(&shared_global_allocator_dump_name(guid))
    }

    /// `CreateSharedGlobalAllocatorDump(guid)`. An existing dump loses its
    /// weak flag, because this call creates a non-weak dump.
    pub fn create_shared_global_allocator_dump(
        &mut self,
        guid: MemoryAllocatorDumpGuid,
    ) -> &mut MemoryAllocatorDump {
        let name = shared_global_allocator_dump_name(guid);
        let mad = self.create_allocator_dump_with_guid(&name, guid);
        mad.clear_flags(MemoryAllocatorDump::WEAK);
        mad
    }

    /// `CreateWeakSharedGlobalAllocatorDump(guid)`. An existing dump is
    /// returned unchanged. A new one is weak.
    pub fn create_weak_shared_global_allocator_dump(
        &mut self,
        guid: MemoryAllocatorDumpGuid,
    ) -> &mut MemoryAllocatorDump {
        let name = shared_global_allocator_dump_name(guid);
        let existed = self.allocator_dumps.contains_key(&name);
        let mad = self.create_allocator_dump_with_guid(&name, guid);
        if !existed {
            mad.set_flags(MemoryAllocatorDump::WEAK);
        }
        mad
    }

    /// `AddOwnershipEdge(source, target, importance)`. An edge from the same
    /// source is replaced, and keeps the larger importance.
    pub fn add_ownership_edge(
        &mut self,
        source: MemoryAllocatorDumpGuid,
        target: MemoryAllocatorDumpGuid,
        importance: i32,
    ) {
        let max_importance = match self.allocator_dumps_edges.get(&source) {
            Some(existing) => importance.max(existing.importance),
            None => importance,
        };
        self.allocator_dumps_edges.insert(
            source,
            MemoryAllocatorDumpEdge {
                source,
                target,
                importance: max_importance,
                overridable: false,
            },
        );
    }

    /// `GetAllEdgesForSerialization()`: the edges in the order of their sources.
    pub fn get_all_edges_for_serialization(&self) -> Vec<MemoryAllocatorDumpEdge> {
        self.allocator_dumps_edges.values().copied().collect()
    }

    /// `SetAllEdgesForSerialization(edges)`. The first edge of each source is
    /// kept, as `try_emplace` does.
    pub fn set_all_edges_for_serialization(&mut self, edges: &[MemoryAllocatorDumpEdge]) {
        for edge in edges {
            self.allocator_dumps_edges
                .entry(edge.source)
                .or_insert(*edge);
        }
    }

    /// `SetAllocatorDumpsForSerialization(dumps)`: adds each dump under its
    /// name. A dump whose name is taken is dropped, as the C++ insertion does.
    pub fn set_allocator_dumps_for_serialization(&mut self, dumps: Vec<MemoryAllocatorDump>) {
        for dump in dumps {
            self.allocator_dumps
                .entry(dump.absolute_name.clone())
                .or_insert(dump);
        }
    }
}

/// `GetSharedGlobalAllocatorDumpName(guid)`: `"global/" + guid.ToString()`.
pub fn shared_global_allocator_dump_name(guid: MemoryAllocatorDumpGuid) -> String {
    format!("global/{}", guid.to_string_hex())
}
