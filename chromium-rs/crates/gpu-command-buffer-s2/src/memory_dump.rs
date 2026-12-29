// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `base/trace_event/process_memory_dump.h` and
//! `memory_allocator_dump.h` that the memory dump functions of this slice use.
//!
//! The tracing library is not in the workspace, so the caller supplies an
//! implementation of [`ProcessMemoryDump`]. This file is not a C++ file of the
//! slice: it only gives the calls that `OnMemoryDump` makes a Rust shape.

use chromium_base::token::Token;
use gpu_command_buffer_s1::buffer::MemoryAllocatorDumpGuid;

/// `MemoryDumpArgs::level_of_detail`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MemoryDumpLevelOfDetail {
    /// `kBackground`.
    Background,
    /// `kLight`.
    #[default]
    Light,
    /// `kDetailed`.
    Detailed,
}

/// `base::trace_event::MemoryDumpArgs`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MemoryDumpArgs {
    /// `level_of_detail`.
    pub level_of_detail: MemoryDumpLevelOfDetail,
}

/// `MemoryAllocatorDump::kNameSize`.
pub const NAME_SIZE: &str = "size";
/// `MemoryAllocatorDump::kUnitsBytes`.
pub const UNITS_BYTES: &str = "bytes";

/// The methods of `base::trace_event::ProcessMemoryDump` that the GPU client
/// uses. A dump is named by its GUID, which is what `dump->guid()` gives.
pub trait ProcessMemoryDump {
    /// `CreateAllocatorDump(name)`: returns the GUID of the new dump.
    fn create_allocator_dump(&mut self, name: &str) -> MemoryAllocatorDumpGuid;

    /// `MemoryAllocatorDump::AddScalar(name, units, value)` on the dump with
    /// GUID `dump`.
    fn add_scalar(&mut self, dump: MemoryAllocatorDumpGuid, name: &str, units: &str, value: u64);

    /// `CreateSharedMemoryOwnershipEdge(from, shared_memory_guid, importance)`.
    fn create_shared_memory_ownership_edge(
        &mut self,
        from: MemoryAllocatorDumpGuid,
        shared_memory_guid: Token,
        importance: i32,
    );

    /// `CreateSharedGlobalAllocatorDump(guid)`.
    fn create_shared_global_allocator_dump(&mut self, guid: MemoryAllocatorDumpGuid);

    /// `AddOwnershipEdge(from, to, importance)`.
    fn add_ownership_edge(
        &mut self,
        from: MemoryAllocatorDumpGuid,
        to: MemoryAllocatorDumpGuid,
        importance: i32,
    );
}
