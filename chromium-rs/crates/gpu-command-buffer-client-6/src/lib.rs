// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Client side state of the GPU command buffer: the program info cache and
//! the query tracker.
//!
//! ## C++ files covered
//!
//! - `gpu/command_buffer/client/program_info_manager.h`
//! - `gpu/command_buffer/client/program_info_manager.cc`
//! - `gpu/command_buffer/client/query_tracker.h`
//! - `gpu/command_buffer/client/query_tracker.cc`
//!
//! Unit tests: `program_info_manager_unittest.cc` (19 tests) and
//! `query_tracker_unittest.cc` (9 tests).
//!
//! ## Not ported
//!
//! - `gpu/command_buffer/client/raster_cmd_helper.h` and `raster_cmd_helper.cc`.
//!   The class is a constructor that forwards to `CommandBufferHelper`, plus
//!   the generated command methods, which come from a code generator that is
//!   not part of this slice.
//! - The `GLES2Implementation` helpers that `ProgramInfoManager` calls for
//!   replies and fallbacks (`GetProgramInfoCHROMIUMHelper`,
//!   `GetActiveAttribHelper`, and the others). They are IPC code in
//!   `gles2_implementation.cc`, so they are the [`ProgramInfoGl`] trait here.
//! - `CommandBufferHelper` (the command ring buffer and its flushing). Only the
//!   methods that queries use are the [`CommandBufferHelper`] trait here.
//! - `MappedMemoryManager` (shared memory allocation and its fenced free
//!   lists). It is the [`MappedMemory`] trait here.
//! - `QueryTrackerClient` is a trait here, and the `GLES2Implementation` class
//!   that implements it is not ported.
//! - `GLSLArrayName` from `gpu/command_buffer/common/gles2_cmd_utils.cc` is
//!   outside this slice. It is copied into
//!   `program_info_manager/glsl_array_name.rs`, because the uniform lookups
//!   need it.
//! - The `QuerySync` and `DisjointValueSync` shared-memory layouts are defined
//!   outside this slice. Only the fields this crate uses are ported, as atomics.
//!
//! ## Tests not ported
//!
//! None of the 28 unit tests is left out. One test changes form: the C++
//! `EXPECT_CHECK_DEATH` in `GetUniformsivChecksES2MatchesES3Count` becomes a
//! check that the call returns false, because a Rust library does not stop the
//! process (see the next section).
//!
//! ## Differences from the C++
//!
//! - Replies are byte buffers and are parsed with bounds checks. Where the C++
//!   would stop the process (a CHECK on a span whose range is too long), the
//!   port leaves the cache unchanged and the next query asks the GPU again.
//!   This covers out-of-range offsets, a zero name length in a uniform block or
//!   varying, and a negative uniform size.
//! - DCHECKs are not ported. Several of them test data that comes from the GPU
//!   reply, and a panic is not the right response to that data.
//! - `GetUniformsiv` returns false when the ES 2 uniform count and the ES 3
//!   uniform count differ, where the C++ CHECK-fails. `GetActiveUniformBlockiv`
//!   and `GetUniformsiv` return false, or fall back to the GPU, when the
//!   caller's `params` slice is shorter than the result.
//! - Names and info logs are byte slices (`&[u8]`, `Vec<u8>`), not C strings.
//!   The caller gives the name without its NUL terminator, and the cache stores
//!   the bytes exactly as the GPU sent them.
//! - `FillNameAndLength` copies at most `name.len() - 1` bytes, as well as at
//!   most `bufsize - 1`. `length` reports the size of the copy.
//! - `GetUniformIndices` takes its count from `names.len()`, and returns false
//!   if `indices` is shorter.
//! - Feature flags are read from a [`FeatureList`] that the manager owns,
//!   instead of the global `base::FeatureList`.
//! - The manager's lock is a `std::sync::Mutex`, with the same release and
//!   reacquire around the GPU calls. A poisoned lock is used as it is.
//! - `QueryTracker::create_query` returns `None` when the id is already in use.
//!   The C++ DCHECKs that.
//! - `Query::check_results_available` leaves the result unchanged for a target
//!   that is not in the list. The C++ NOTREACHED()s for it.
//! - `QuerySyncManager::alloc` and `create_query` return `Option`, where the
//!   C++ uses an out parameter and a bool.
//! - The shared memory is an interface ([`MappedMemory`]), so the code that
//!   owns the blocks, and the GPU side that writes them, live outside this
//!   crate. The slots are `Arc<QuerySync>` with atomic fields.
//! - Calls that the C++ makes through pointers (`Query*` from `GetQuery`,
//!   `Bucket*` from `QueryInfo`) use ids instead. The tracker looks the
//!   query up by id on each call.
//! - The GL enum and type values are in [`gl`]. The OpenGL ES 3.0 values are
//!   from the Khronos registry, because the snapshot's headers do not define
//!   them. They are used only for comparison.

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]
#![cfg_attr(
    test,
    allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)
)]

pub mod gl;
pub mod program_info_manager;
pub mod query_tracker;

pub use chromium_base::feature::{Feature, FeatureList};
