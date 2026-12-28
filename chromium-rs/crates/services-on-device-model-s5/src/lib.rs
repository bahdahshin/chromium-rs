// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of the slice `services-on-device-model-s5`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `services/resource_coordinator/public/cpp/memory_instrumentation/global_memory_dump.{h,cc}`,
//!   in [`global_memory_dump`].
//! - `services/resource_coordinator/public/cpp/memory_instrumentation/memory_instrumentation_mojom_traits.{h,cc}`,
//!   in [`memory_instrumentation_mojom_traits`].
//!
//! ## Tests ported
//!
//! - `memory_instrumentation_mojom_traits_unittest.cc`: all `TEST_F` cases,
//!   in [`memory_instrumentation_mojom_traits_tests`].
//!
//! ## Not ported
//!
//! - `services/on_device_model/ml/on_device_model_executor.{h,cc}`.
//! - The `base/trace_event` classes are reduced to the members that the traits
//!   and their tests use (see [`trace_event`]). `MemoryAllocatorDump` and
//!   `ProcessMemoryDump` have no trace output, no proto output, no black-hole
//!   dumps, no allowlist for background dumps, no shared-memory ownership
//!   edges, and no `Move`.
//!
//! ## Differences from the C++
//!
//! - The C++ tests serialize each value through a mojo message. The Rust tests
//!   call `to_mojom` and `from_mojom` directly.
//! - The mojom `RawProcessMemoryDump` has no determinism member, so the traits
//!   do not carry the determinism of the dump.
//! - `ProcessMemoryDump::from_mojom` takes the process token as a parameter.
//!   C++ uses a token that is created once per process.
//! - The C++ DCHECKs on the names of allocator dumps and on duplicate names
//!   are not checked. A duplicate name keeps the first dump, as in the release
//!   build of the C++.
//! - `GlobalMemoryDump::move_from` returns the owned dump rather than a
//!   `unique_ptr`. The process dumps keep the order of the mojom message, as the
//!   C++ `forward_list` does.
//! - The C++ `allocator_dumps` getter of the traits moves the dumps out of the
//!   process dump. `ProcessMemoryDump::to_mojom` copies them and leaves the
//!   process dump unchanged.
//! - The GUID that `CreateAllocatorDump(name)` derives uses the name only up to
//!   its first NUL byte, as the C++ `GetDumpId` does through `c_str()`.

pub mod global_memory_dump;
pub mod memory_instrumentation_mojom_traits;
pub mod trace_event;

#[cfg(test)]
mod memory_instrumentation_mojom_traits_tests;
