// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of slice 15 of Chromium's GPU command buffer code.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! These files are ported completely, with their logic:
//!
//! - `gpu/command_buffer/service/transfer_buffer_manager.h` and `.cc`
//! - `gpu/command_buffer/service/command_buffer_direct.h` and `.cc`
//! - `gpu/command_buffer/client/command_buffer_direct_locked.h` and `.cc`
//! - `gpu/command_buffer/service/single_task_sequence.h` (an interface, no `.cc`)
//! - `gpu/command_buffer/service/scheduler_sequence.h` and `.cc`
//!
//! ## Not ported
//!
//! These files are not ported yet, so they do not count as ported:
//!
//! - `gpu/command_buffer/service/dawn_service_memory_transfer_service.h` and `.cc`:
//!   the Dawn wire server (`gpu-command-buffer-s3`) and the memory handle
//!   (`gpu-command-buffer-s1`) are ported, but the WebGPU shared buffer memory
//!   calls it needs are in no crate.
//! - `gpu/command_buffer/service/passthrough_program_cache.h` and `.cc`: the
//!   `ProgramCache` base is ported (`gpu-command-buffer-s10`), but the memory
//!   coordinator (`base::MemoryConsumer`) and the EGL blob cache callbacks are
//!   in no crate.
//! - `content/browser/indexed_db/file_stream_reader_to_data_pipe.h` and `.cc`:
//!   `SimpleWatcher` is ported (`chromeos-ash-s19`), but net's file stream
//!   reader and `NetToMojoPendingBuffer` are in no crate.
//! - `content/browser/indexed_db/instance/blob_reader.h` and `.cc`: it needs
//!   `file_stream_reader_to_data_pipe`, which is not ported yet.
//! - `content/browser/indexed_db/instance/sqlite/blob_writer.h` and `.cc`: not
//!   ported in this run.
//!
//! ## Tests not ported
//!
//! The tests of the files above are not ported, because the classes they test
//! are not ported (see "Not ported"):
//!
//! - `gpu/command_buffer/service/passthrough_program_cache_unittest.cc`: all 8
//!   tests (`LoadProgram`, `BlobSet`, `Eviction`, `Clear`, `OverwriteOnNewSave`,
//!   `Trim`, `MemoryPressure`, `MemoryPressureStateful`).
//! - `content/browser/indexed_db/file_stream_reader_to_data_pipe_unittest.cc`: all
//!   14 tests.
//! - `content/browser/indexed_db/instance/blob_reader_unittest.cc`: all 3 tests.
//!
//! The 10 tests of `transfer_buffer_manager_unittest.cc` are in the
//! `transfer_buffer_manager` module. `command_buffer_direct_locked` has two
//! tests of its own, and the C++ has none for it.
//!
//! ## Differences from the C++
//!
//! - `TransferBufferManager` registers itself as a memory dump provider in C++.
//!   `base::trace_event::MemoryDumpManager` is not in the workspace, so the
//!   caller registers the provider. `on_memory_dump` takes the digest for the
//!   GUIDs of buffers that have no shared memory.
//! - `CommandBufferDirect` gives its service a small client, which does what the
//!   C++ methods do. The handler is an `Rc<RefCell<dyn AsyncAPIInterface>>`.
//!   A handler that calls `flush` again while it runs panics.
//! - `CommandBufferDirectLocked` holds a `CommandBufferDirect` instead of
//!   inheriting it. Its `ordering_barrier` calls its own `flush`, as the C++
//!   virtual call does.
//! - `SchedulerSequence` holds an `Arc<Scheduler>`. `ScopedAllowScheduleGpuTask`
//!   is public, since the viz friend classes are not in the workspace, and the
//!   check is a `debug_assert!`.
//! - `NOTIMPLEMENTED()` in `CommandBufferDirect` prints a message in C++. Here
//!   those methods do nothing.

#![forbid(unsafe_code)]

pub mod command_buffer_direct;
pub mod command_buffer_direct_locked;
pub mod scheduler_sequence;
pub mod single_task_sequence;
pub mod transfer_buffer_manager;
