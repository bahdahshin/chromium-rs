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
//! - `services/on_device_model/ml/on_device_model_executor.{h,cc}`, in
//!   [`on_device_model_executor`], with its submodule [`on_device_model_executor::session`].
//!
//! ## Tests ported
//!
//! - `memory_instrumentation_mojom_traits_unittest.cc`: all `TEST_F` cases,
//!   in [`memory_instrumentation_mojom_traits_tests`].
//! - The session classes of the executor have no C++ unit test file. Their
//!   tests in `on_device_model_executor/session/tests.rs` use a fake library:
//!   the order in which a session releases its responder, its context and its
//!   session, a generation that is rejected while tool responses are pending,
//!   and a client that cancels inside a chunk or inside the completion.
//!
//! ## Tests not ported
//!
//! - `services/on_device_model/ml/on_device_model_executor.cc` has no unit test
//!   file. Its helpers are tested in `on_device_model_executor::tests`.
//!
//! ## Not ported
//!
//! - The `TRACE_EVENT` calls of the executor and its sessions. The perfetto
//!   track identifiers (`perfetto_id`) are ported, but nothing traces with them.
//! - `base::HangWatcher::InvalidateActiveExpectations`, which has no counterpart.
//! - The `base/trace_event` classes are reduced to the members that the traits
//!   and their tests use (see [`trace_event`]). `MemoryAllocatorDump` and
//!   `ProcessMemoryDump` have no trace output, no proto output, no black-hole
//!   dumps, no allowlist for background dumps, no shared-memory ownership
//!   edges, and no `Move`.
//!
//! ## Differences from the C++
//!
//! - The executor's C++ `base::ThreadPool`, `SequencedTaskRunner::GetCurrentDefault()`
//!   and `base::ElapsedTimer` are an [`on_device_model_executor::ExecutorEnv`] with
//!   the task runners it names, and `std::time::Instant`. The UMA histograms are
//!   recorded as raw samples, without the bucket clamp of the UMA macros.
//! - The mojo `StreamingResponder`, `ContextClient` and `AsrStreamResponder`
//!   traits have no reset reason and no disconnect handler. A failed response
//!   drops the responder. A client that disconnects is reported with
//!   [`on_device_model_executor::session::SessionImpl::responder_disconnected`].
//! - A model path or sentencepiece path that is not UTF-8 fails the load with
//!   `kFailedToLoadLibrary`. The C++ passes the bytes on.
//! - `Schedule` posts to the thread pool of the executor that the context names.
//!   With no registered executor the task runs on the calling thread.
//! - A session created from an adaptation gets its own duplicate of the
//!   adaptation's weights file, through `MojoBoundary::duplicate_file`. A weights
//!   file that cannot be duplicated is treated as absent, as an invalid
//!   `base::File` is.
//! - A valid model file that cannot be duplicated fails the load with
//!   `kFailedToLoadLibrary`. `get_capabilities` gives no capabilities for such a
//!   file, rather than reporting it as missing.
//! - `BackendImpl::create_with_result` and `get_device_and_performance_info`
//!   return a load failure or default values when the library is missing.
//! - A mojom model-assets value with a file that cannot be read makes
//!   `create_with_result` return `kFailedToLoadLibrary`. The C++ mojom traits
//!   reject the whole message instead, and the pipe is closed.
//! - `ConstraintFactory::create` of `services-on-device-model-s4` takes no task
//!   runner, so the model task runner of the executor is not passed to it.
//! - A null `ChromeMLExecutionOutput` in the output callback is ignored.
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
pub mod on_device_model_executor;
pub mod trace_event;

#[cfg(test)]
mod memory_instrumentation_mojom_traits_tests;
