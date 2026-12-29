// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `chrome/installer/gcapi`,
//! `chrome/installer/setup`, `chrome/installer/util` and `components/zucchini`.
//! Most of the Windows installer code is not ported; see below.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files it covers
//!
//! - `chrome/installer/setup/component_interface.h`
//! - `components/zucchini/buffer_source.{h,cc}`
//! - `components/zucchini/disassembler.{h,cc}`
//! - `components/zucchini/io_utils.{h,cc}`
//! - `components/zucchini/patch_utils.h`
//! - `components/zucchini/suffix_array.h`
//!
//! ## Not ported
//!
//! - `chrome/installer/gcapi/google_update_util.{h,cc}` and
//!   `chrome/installer/util/unbuffered_file_writer.{h,cc}` and
//!   `chrome/installer/util/lzma_util.{h,cc}`: these files include `windows.h`
//!   and have no Linux branch. They read the Windows registry, or write files
//!   with Win32 handles and sector sizes. Nothing in them is ported.
//! - `chrome/installer/util/lzma_util.{h,cc}` also needs the 7-Zip archive
//!   reader, which is a third-party library that no crate provides.
//! - `chrome/installer/util/delete_old_versions.{h,cc}`: it needs
//!   `base::FileEnumerator`, Windows exclusive file locks
//!   (`FLAG_WIN_EXCLUSIVE_READ` and `FLAG_WIN_EXCLUSIVE_WRITE`) and the PE
//!   version information of executables. Nothing in it is ported.
//! - `installer::InstallerState` is not in any crate. `ComponentInterface`
//!   takes it as an associated type.
//!
//! ## Tests not ported
//!
//! - `chrome/installer/util/delete_old_versions_unittest.cc`: the 10 tests
//!   `DeleteOldExecutableWithoutMatchingDirectory`,
//!   `DeleteNewExecutablesWithoutMatchingDirectory`,
//!   `DeleteDirectoryWithoutMatchingExecutable`,
//!   `DeleteOldExecutableWithMatchingDirectory`,
//!   `DeleteNewExecutablesWithMatchingDirectory`,
//!   `DeleteNewExecutablesWithMatchingDirectoryAndOldExecutables`,
//!   `DeleteVersionWithExecutableInUse`,
//!   `DeleteVersionWithVersionDirectoryDllInUse`,
//!   `DeleteVersionWithVersionDirectoryExeInUse` and `TypicalAfterRenameState`
//!   are not ported. They test `delete_old_versions`, which is in the "Not
//!   ported" list above.
//! - `chrome/installer/util/lzma_util_unittest.cc`: the 6 tests
//!   `OpenArchiveTest`, `UnPackTest`, `UnPackArchiveTest`, `EmptyFile`,
//!   `OpenArchiveBufferTest` and `UnPackArchiveBufferTest` are not ported. They
//!   need the 7-Zip archive reader, which is not in any crate.
//! - `chrome/installer/util/unbuffered_file_writer_unittest.cc`: the 7 tests
//!   `EmptyFile`, `SmallFile`, `CommitChunks`, `VeryLarge` (compiled only for
//!   64-bit CPUs), `VeryLargeAllocationFails`, `FileExists` and
//!   `DeleteWithoutCommit` are not ported. They test `unbuffered_file_writer`,
//!   which is in the "Not ported" list above, and they use Win32 file handles.
//! - Every test of the zucchini files is ported: `buffer_source_unittest.cc`
//!   (20), `io_utils_unittest.cc` (7), `patch_utils_unittest.cc` (6) and
//!   `suffix_array_unittest.cc` (8).
//!
//! ## Differences from the C++
//!
//! - `BufferSource::GetPointer` and `GetArray` copy the values they read.
//!   Rust cannot give a pointer to unaligned data without `unsafe`.
//!   `GetArray` returns `None` where the C++ returns an empty span.
//! - `BufferSource` reads return `Option`, where the C++ returns a `bool` and
//!   writes to an out parameter.
//! - `suffix_array` returns the suffix array as a `Vec<usize>`, not written
//!   into an output iterator. Its internal recursion uses `usize`, not the
//!   size type of the caller. `MakeSuffixArray<Algorithm>` is not generic:
//!   `induced_suffix_sort` and `naive_suffix_sort` return what it returns for
//!   each algorithm. `SuffixLowerBound` returns an index, or `None` for an
//!   invalid suffix array.
//! - `io_utils` replaces the `std::ostream` and `std::istream` manipulators
//!   with `LimitedOutputStream`, `as_hex_u64` and `as_hex_i64`, `PrefixSep`,
//!   `eat_char`, `strict_uint` and `TextInput`. `LimitedOutputStream` returns
//!   the I/O error of the wrapped writer, which the C++ stream would only set
//!   a flag for.
//! - `DecodeVarUInt` and `DecodeVarInt` return the value and the length read,
//!   or `None`, where the C++ returns the length (0 on failure).
//! - `Disassembler` is a trait. `ReferenceGroup` holds boxed closures in place
//!   of member-function pointers. Each closure gets the disassembler as
//!   `&dyn Disassembler`. `ReferenceGroup` is not `Clone`, because boxed
//!   closures cannot be copied.
//!
pub mod buffer_source;
pub mod component_interface;
pub mod disassembler;
pub mod io_utils;
pub mod patch_utils;
pub mod suffix_array;
