// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of `gpu/command_buffer/service`.
//!
//! Ported files: `common_decoder.h`, `common_decoder.cc`, `error_state.h`,
//! `error_state.cc`, `shader_manager.h`, `shader_manager.cc`,
//! `program_cache.h` and `program_cache.cc`. Every function in them is in
//! `PORTED.tsv`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The LOG and DLOG messages of `shader_manager.cc` and `program_cache.cc`.
//!   The Rust code does not write them.
//! - The pointer-typed shared-memory accessors `GetSharedMemoryAs<T>` and
//!   `GetSharedMemoryAndSizeAs<T>`. They return a [`SharedMemoryRange`] or a
//!   copy instead of a raw pointer (see below).
//! - `angle::GetANGLECommitHash()` from `angle_version_info.h`. No crate
//!   provides it, so [`ProgramCacheBase::new`] takes the hash as a `Vec<u8>`.
//! - `GLES2Util` from `gles2_cmd_utils.h`. No crate provides it, so
//!   `error_state` takes it as the `Gles2Util` trait.
//! - The `ShaderTranslator` class. No crate provides a `Translate` method, so
//!   `shader_manager` takes it as the `ShaderTranslatorFor` trait.
//! - `base::FastHash`. It is seeded for each process, so no value is fixed.
//!   `HashHasher` uses the standard library hasher.
//! - The C++ `mocks.h` and `error_state_mock.h` fakes. The Rust tests write
//!   their own fakes.
//!
//! ## Tests not ported
//!
//! No C++ test in the eight ported files is left out. The 29 C++ tests are:
//!
//! - `common_decoder_unittest.cc`: all 15 `TEST`s are ported in
//!   `common_decoder/tests.rs`.
//! - `shader_manager_unittest.cc`: all 5 `TEST`s are ported in
//!   `shader_manager/tests.rs`. The C++ `DoCompile` test is split into
//!   `do_compile_success_copies_the_translation` (its success case) and
//!   `do_compile_translation_failure_records_the_log_only` (its failure case).
//!   Three more tests in that file cover the driver log, the ANGLE source and
//!   the NUL truncation. They use the `GlShaderApi` and `ShaderTranslatorFor`
//!   fakes.
//! - `program_cache_unittest.cc`: all 9 `TEST`s are ported in
//!   `program_cache/tests.rs`. The C++ fixture's backend is
//!   `NoBackendProgramCache`, which is ported as a struct with the same name.
//!
//! The Rust tests in `error_state/tests.rs` have no C++ counterpart in the
//! slice. The slice's file list has no `error_state_unittest.cc`, so those tests
//! are written from the C++ logic of `error_state.cc`.
//!
//! ## Differences from the C++
//!
//! - Command bytes are read as little-endian words. `word()` in
//!   `common_decoder.rs` is the reader.
//! - Shared memory is a [`SharedMemoryRange`] over the `Buffer` that the C++
//!   pointer points into. Typed accessors return copies (`Vec<T>`), because
//!   `Buffer` returns copies too.
//! - The alignment check of `GetSharedMemoryAsSpan` tests the offset in the
//!   buffer. The C++ tests the address of the data. The two give the same answer
//!   when the start of the buffer is aligned, as the start of shared memory is.
//! - Each `ProgramCache` implementor keeps its backend. The C++ base class
//!   calls virtual methods. The Rust trait has default methods for the shared
//!   logic and required methods for the backend.
//! - The C++ `LinkedProgramCacheSuccess` has two overloads. In Rust they are
//!   `linked_program_cache_success` and `linked_program_cache_success_hash`.
//! - The C++ `ScopedCacheUse` holds a callback under a lock. Rust stores it in
//!   a `Mutex<Option<..>>` in `ProgramCacheBase`, and `ScopedCacheUse` clears
//!   it on drop.
//! - `ClearRealGLErrors` reports an unhandled GL error with `panic!`, as the C++
//!   `NOTREACHED()` does.
//! - The Rust code has no `unsafe` and no `unwrap` outside tests.

pub mod common_decoder;
pub mod error_state;
pub mod program_cache;
pub mod shader_manager;
