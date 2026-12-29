// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/resource_coordinator/public/cpp/memory_instrumentation/memory_instrumentation_mojom_traits.{h,cc}.
//!
//! Each C++ `StructTraits` getter is a field here or a method that computes
//! its value. The C++ `Read` is `from_mojom`. The mojom form is `to_mojom`,
//! which the generated C++ code builds with the getters. The mojom types are
//! generated Rust structs, so the enum conversions cannot fail, and the
//! `Read` functions that return false in C++ have nothing to fail on here.
//!
//! The mojom `RawProcessMemoryDump` has no determinism member. The C++ getter
//! `determinism()` is therefore not part of the mojom form, and `from_mojom`
//! leaves the determinism at its default, as the C++ `Read` leaves it.

use chromium_base::token::UnguessableToken;
use chromium_mojom::services::resource_coordinator::public::mojom::memory_instrumentation::memory_instrumentation as wire;

use crate::trace_event::{
    Entry, EntryValue, MemoryAllocatorDump, MemoryAllocatorDumpEdge, MemoryAllocatorDumpGuid,
    MemoryDumpArgs, MemoryDumpDeterminism, MemoryDumpLevelOfDetail, MemoryDumpRequestArgs,
    MemoryDumpType, ProcessMemoryDump,
};

/// `EnumTraits<DumpType, MemoryDumpType>`.
impl MemoryDumpType {
    /// `ToMojom`.
    pub fn to_mojom(self) -> wire::DumpType {
        match self {
            MemoryDumpType::PeriodicInterval => wire::DumpType::PERIODIC_INTERVAL,
            MemoryDumpType::ExplicitlyTriggered => wire::DumpType::EXPLICITLY_TRIGGERED,
            MemoryDumpType::SummaryOnly => wire::DumpType::SUMMARY_ONLY,
        }
    }

    /// `FromMojom`.
    pub fn from_mojom(input: wire::DumpType) -> MemoryDumpType {
        match input {
            wire::DumpType::PERIODIC_INTERVAL => MemoryDumpType::PeriodicInterval,
            wire::DumpType::EXPLICITLY_TRIGGERED => MemoryDumpType::ExplicitlyTriggered,
            wire::DumpType::SUMMARY_ONLY => MemoryDumpType::SummaryOnly,
        }
    }
}

/// `EnumTraits<LevelOfDetail, MemoryDumpLevelOfDetail>`.
impl MemoryDumpLevelOfDetail {
    /// `ToMojom`.
    pub fn to_mojom(self) -> wire::LevelOfDetail {
        match self {
            MemoryDumpLevelOfDetail::Background => wire::LevelOfDetail::BACKGROUND,
            MemoryDumpLevelOfDetail::Light => wire::LevelOfDetail::LIGHT,
            MemoryDumpLevelOfDetail::Detailed => wire::LevelOfDetail::DETAILED,
        }
    }

    /// `FromMojom`.
    pub fn from_mojom(input: wire::LevelOfDetail) -> MemoryDumpLevelOfDetail {
        match input {
            wire::LevelOfDetail::BACKGROUND => MemoryDumpLevelOfDetail::Background,
            wire::LevelOfDetail::LIGHT => MemoryDumpLevelOfDetail::Light,
            wire::LevelOfDetail::DETAILED => MemoryDumpLevelOfDetail::Detailed,
        }
    }
}

/// `EnumTraits<Determinism, MemoryDumpDeterminism>`.
impl MemoryDumpDeterminism {
    /// `ToMojom`.
    pub fn to_mojom(self) -> wire::Determinism {
        match self {
            MemoryDumpDeterminism::None => wire::Determinism::NONE,
            MemoryDumpDeterminism::ForceGc => wire::Determinism::FORCE_GC,
        }
    }

    /// `FromMojom`.
    pub fn from_mojom(input: wire::Determinism) -> MemoryDumpDeterminism {
        match input {
            wire::Determinism::NONE => MemoryDumpDeterminism::None,
            wire::Determinism::FORCE_GC => MemoryDumpDeterminism::ForceGc,
        }
    }
}

/// `StructTraits<RequestArgsDataView, MemoryDumpRequestArgs>`.
impl MemoryDumpRequestArgs {
    /// The getters `dump_guid`, `dump_type`, `level_of_detail` and
    /// `determinism`, as the mojom form.
    pub fn to_mojom(&self) -> wire::RequestArgs {
        wire::RequestArgs {
            dump_guid: self.dump_guid,
            dump_type: self.dump_type.to_mojom(),
            level_of_detail: self.level_of_detail.to_mojom(),
            determinism: self.determinism.to_mojom(),
        }
    }

    /// `Read`.
    pub fn from_mojom(input: wire::RequestArgs) -> MemoryDumpRequestArgs {
        MemoryDumpRequestArgs {
            dump_guid: input.dump_guid,
            dump_type: MemoryDumpType::from_mojom(input.dump_type),
            level_of_detail: MemoryDumpLevelOfDetail::from_mojom(input.level_of_detail),
            determinism: MemoryDumpDeterminism::from_mojom(input.determinism),
        }
    }
}

/// `StructTraits<RawAllocatorDumpEdgeDataView, MemoryAllocatorDumpEdge>`.
impl MemoryAllocatorDumpEdge {
    /// The getters `source_id`, `target_id`, `importance` and `overridable`.
    pub fn to_mojom(&self) -> wire::RawAllocatorDumpEdge {
        wire::RawAllocatorDumpEdge {
            source_id: self.source.to_uint64(),
            target_id: self.target.to_uint64(),
            importance: self.importance,
            overridable: self.overridable,
        }
    }

    /// `Read`. The GUIDs are built from the 64-bit ids, as the C++ does.
    pub fn from_mojom(input: wire::RawAllocatorDumpEdge) -> MemoryAllocatorDumpEdge {
        MemoryAllocatorDumpEdge {
            source: MemoryAllocatorDumpGuid::new(input.source_id),
            target: MemoryAllocatorDumpGuid::new(input.target_id),
            importance: input.importance,
            overridable: input.overridable,
        }
    }
}

/// `StructTraits<RawAllocatorDumpEntryDataView, MemoryAllocatorDump::Entry>`,
/// with the `UnionTraits<RawAllocatorDumpEntryValueDataView, Entry>` of its
/// value.
impl Entry {
    /// The getters `name`, `units` and `value`, as the mojom form.
    pub fn to_mojom(&self) -> wire::RawAllocatorDumpEntry {
        let value = match &self.value {
            EntryValue::Uint64(value) => wire::RawAllocatorDumpEntryValue::ValueUint64(*value),
            EntryValue::String(value) => {
                wire::RawAllocatorDumpEntryValue::ValueString(value.clone())
            }
        };
        wire::RawAllocatorDumpEntry {
            name: self.name.clone(),
            units: self.units.clone(),
            value,
        }
    }

    /// `Read`.
    pub fn from_mojom(input: wire::RawAllocatorDumpEntry) -> Entry {
        let value = match input.value {
            wire::RawAllocatorDumpEntryValue::ValueUint64(value) => EntryValue::Uint64(value),
            wire::RawAllocatorDumpEntryValue::ValueString(value) => EntryValue::String(value),
        };
        Entry {
            name: input.name,
            units: input.units,
            value,
        }
    }
}

/// `StructTraits<RawAllocatorDumpDataView, std::unique_ptr<MemoryAllocatorDump>>`.
impl MemoryAllocatorDump {
    /// The getters `id`, `absolute_name`, `weak`, `level_of_detail` and
    /// `entries`, as the mojom form.
    pub fn to_mojom(&self) -> wire::RawAllocatorDump {
        wire::RawAllocatorDump {
            id: self.guid().to_uint64(),
            absolute_name: self.absolute_name().to_owned(),
            weak: self.flags() & MemoryAllocatorDump::WEAK != 0,
            level_of_detail: self.level_of_detail().to_mojom(),
            entries: self.entries().iter().map(Entry::to_mojom).collect(),
        }
    }

    /// `Read`. The dump has the `kWeak` flag if the mojom form is weak.
    pub fn from_mojom(input: wire::RawAllocatorDump) -> MemoryAllocatorDump {
        let level_of_detail = MemoryDumpLevelOfDetail::from_mojom(input.level_of_detail);
        let mut mad = MemoryAllocatorDump::new(
            &input.absolute_name,
            level_of_detail,
            MemoryAllocatorDumpGuid::new(input.id),
        );
        if input.weak {
            mad.set_flags(MemoryAllocatorDump::WEAK);
        }
        *mad.entries_for_serialization_mut() =
            input.entries.into_iter().map(Entry::from_mojom).collect();
        mad
    }
}

/// `StructTraits<RawProcessMemoryDumpDataView, std::unique_ptr<ProcessMemoryDump>>`.
impl ProcessMemoryDump {
    /// The getters `allocator_dump_edges`, `allocator_dumps` and
    /// `level_of_detail`, as the mojom form. The edges are in the order of
    /// their sources, and the dumps in the order of their names.
    pub fn to_mojom(&self) -> wire::RawProcessMemoryDump {
        wire::RawProcessMemoryDump {
            level_of_detail: self.dump_args().level_of_detail.to_mojom(),
            allocator_dump_edges: self
                .get_all_edges_for_serialization()
                .iter()
                .map(MemoryAllocatorDumpEdge::to_mojom)
                .collect(),
            allocator_dumps: self
                .allocator_dumps()
                .values()
                .map(MemoryAllocatorDump::to_mojom)
                .collect(),
        }
    }

    /// `determinism()`: the determinism of the dump arguments. The mojom form
    /// has no member for it, so `to_mojom` does not use it.
    pub fn determinism(&self) -> MemoryDumpDeterminism {
        self.dump_args().determinism
    }

    /// `Read`. The process token is the one the dump is created with, which in
    /// C++ is the token of the current process.
    pub fn from_mojom(
        input: wire::RawProcessMemoryDump,
        process_token: UnguessableToken,
    ) -> ProcessMemoryDump {
        let dump_args =
            MemoryDumpArgs::new(MemoryDumpLevelOfDetail::from_mojom(input.level_of_detail));
        let edges: Vec<MemoryAllocatorDumpEdge> = input
            .allocator_dump_edges
            .into_iter()
            .map(MemoryAllocatorDumpEdge::from_mojom)
            .collect();
        let dumps: Vec<MemoryAllocatorDump> = input
            .allocator_dumps
            .into_iter()
            .map(MemoryAllocatorDump::from_mojom)
            .collect();
        let mut pmd = ProcessMemoryDump::new(dump_args, process_token);
        pmd.set_allocator_dumps_for_serialization(dumps);
        pmd.set_all_edges_for_serialization(&edges);
        pmd
    }
}

/// `StructTraits<RawProcessMemoryDumpDataView, std::unique_ptr<ProcessMemoryDump>>::SetToNull`.
pub fn set_to_null(out: &mut Option<ProcessMemoryDump>) {
    *out = None;
}

/// `StructTraits<RawProcessMemoryDumpDataView, std::unique_ptr<ProcessMemoryDump>>::IsNull`.
pub fn is_null(pmd: &Option<ProcessMemoryDump>) -> bool {
    pmd.is_none()
}
