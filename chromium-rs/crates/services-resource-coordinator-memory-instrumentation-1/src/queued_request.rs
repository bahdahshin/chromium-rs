// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts of `queued_request.{h,cc}` that do not hold mojom, callback or
//! `ProcessMemoryDump` state: the request arguments, the pending response key,
//! and the rules that turn the arguments into a memory map option and a list
//! of OS dump flags.
//!
//! The `QueuedRequest` struct itself keeps a callback, the responses and the
//! outcome, and is not ported. See the crate documentation.

use crate::graph::ProcessId;
use crate::memory_dump_map_converter::LevelOfDetail;

/// `base::trace_event::MemoryDumpType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryDumpType {
    PeriodicInterval,
    ExplicitlyTriggered,
    /// Calculate just the summary, and do not add it to the trace.
    SummaryOnly,
}

/// `base::trace_event::MemoryDumpDeterminism`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryDumpDeterminism {
    None,
    ForceGc,
}

/// `base::trace_event::MemoryDumpRequestArgs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryDumpRequestArgs {
    pub dump_guid: u64,
    pub dump_type: MemoryDumpType,
    pub level_of_detail: LevelOfDetail,
    pub determinism: MemoryDumpDeterminism,
}

/// The arguments of a queued request. C++ `QueuedRequest::Args`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Args {
    pub dump_type: MemoryDumpType,
    pub level_of_detail: LevelOfDetail,
    pub determinism: MemoryDumpDeterminism,
    pub allocator_dump_names: Vec<String>,
    pub add_to_trace: bool,
    pub pid: ProcessId,
    /// If true, no MemoryDumpProviders are queried. Only `pid` matters then.
    pub memory_footprint_only: bool,
}

/// The type of a response that a request is waiting for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PendingResponseType {
    ChromeDump,
    OsDump,
}

/// A response that a request is waiting for. Ordered by pid, then type, as
/// C++ `std::tie(process_id, type)` orders them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PendingResponse {
    pub process_id: ProcessId,
    pub response_type: PendingResponseType,
}

/// `mojom::MemoryMapOption`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryMapOption {
    None,
    Modules,
    Full,
}

/// `mojom::MemDumpFlags`. The discriminants match the mojom values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum MemDumpFlag {
    /// On Linux, populate `mappings_count` of `RawOSMemDump`.
    CountMappings = 0,
    /// On Linux, populate `pss_kb` and `swap_pss_kb`.
    Pss = 1,
    /// On Android, populate `native_library_pages_bitmap`.
    PagesBitmap = 2,
}

/// The flags of `OSMetrics::MemDumpFlagSet::All()`, in ascending order. The
/// set runs from the first mojom value to `kMaxValue`, which is the last one.
const ALL_MEM_DUMP_FLAGS: [MemDumpFlag; 3] = [
    MemDumpFlag::CountMappings,
    MemDumpFlag::Pss,
    MemDumpFlag::PagesBitmap,
];

/// The request's `RequestArgs`, with the guid of the dump.
pub fn request_args(args: &Args, dump_guid: u64) -> MemoryDumpRequestArgs {
    MemoryDumpRequestArgs {
        dump_guid,
        dump_type: args.dump_type,
        level_of_detail: args.level_of_detail,
        determinism: args.determinism,
    }
}

/// The map option for the request: the full map at detailed level of detail,
/// and none otherwise.
pub fn memory_map_option(args: &Args) -> MemoryMapOption {
    if args.level_of_detail == LevelOfDetail::Detailed {
        MemoryMapOption::Full
    } else {
        MemoryMapOption::None
    }
}

/// The OS dump flags for the request. With memory footprint only, there are
/// none.
pub fn memory_dump_flags(args: &Args) -> Vec<MemDumpFlag> {
    if args.memory_footprint_only {
        Vec::new()
    } else {
        ALL_MEM_DUMP_FLAGS.to_vec()
    }
}

/// True if the request only asks for summaries.
pub fn should_return_summaries(args: &Args) -> bool {
    args.dump_type == MemoryDumpType::SummaryOnly
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(level_of_detail: LevelOfDetail, memory_footprint_only: bool) -> Args {
        Args {
            dump_type: MemoryDumpType::ExplicitlyTriggered,
            level_of_detail,
            determinism: MemoryDumpDeterminism::None,
            allocator_dump_names: Vec::new(),
            add_to_trace: true,
            pid: 42,
            memory_footprint_only,
        }
    }

    #[test]
    fn map_option_is_full_only_when_detailed() {
        assert_eq!(
            memory_map_option(&args(LevelOfDetail::Detailed, false)),
            MemoryMapOption::Full
        );
        assert_eq!(
            memory_map_option(&args(LevelOfDetail::Light, false)),
            MemoryMapOption::None
        );
        assert_eq!(
            memory_map_option(&args(LevelOfDetail::Background, false)),
            MemoryMapOption::None
        );
    }

    #[test]
    fn dump_flags_are_all_unless_footprint_only() {
        assert_eq!(
            memory_dump_flags(&args(LevelOfDetail::Detailed, false)),
            vec![
                MemDumpFlag::CountMappings,
                MemDumpFlag::Pss,
                MemDumpFlag::PagesBitmap
            ]
        );
        assert!(memory_dump_flags(&args(LevelOfDetail::Detailed, true)).is_empty());
    }

    #[test]
    fn summaries_only_for_summary_dump_type() {
        let mut summary = args(LevelOfDetail::Light, false);
        summary.dump_type = MemoryDumpType::SummaryOnly;
        assert!(should_return_summaries(&summary));
        assert!(!should_return_summaries(&args(LevelOfDetail::Light, false)));
    }

    #[test]
    fn request_args_copy_the_fields() {
        let mut request = args(LevelOfDetail::Light, false);
        request.determinism = MemoryDumpDeterminism::ForceGc;
        let copied = request_args(&request, 7);
        assert_eq!(copied.dump_guid, 7);
        assert_eq!(copied.dump_type, MemoryDumpType::ExplicitlyTriggered);
        assert_eq!(copied.level_of_detail, LevelOfDetail::Light);
        assert_eq!(copied.determinism, MemoryDumpDeterminism::ForceGc);
    }

    #[test]
    fn pending_response_orders_by_pid_then_type() {
        let chrome_1 = PendingResponse {
            process_id: 1,
            response_type: PendingResponseType::ChromeDump,
        };
        let os_1 = PendingResponse {
            process_id: 1,
            response_type: PendingResponseType::OsDump,
        };
        let chrome_2 = PendingResponse {
            process_id: 2,
            response_type: PendingResponseType::ChromeDump,
        };
        assert!(chrome_1 < os_1);
        assert!(os_1 < chrome_2);
    }
}
