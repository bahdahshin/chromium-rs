// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the Chromium files `components/zucchini/address_translator.{h,cc}`,
//! `components/zucchini/buffer_sink.{h,cc}`,
//! `components/zucchini/element_detection.{h,cc}`,
//! `components/zucchini/mapped_file.{h,cc}` and
//! `components/policy/core/common/policy_logger.{h,cc}`.
//!
//! The modules are [`address_translator`], [`buffer_sink`], [`element_detection`],
//! [`mapped_file`] and [`policy_logger`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The concrete disassemblers (`disassembler_elf`, `disassembler_win32`,
//!   `disassembler_dex`, `disassembler_ztf` and `disassembler_no_op`) are in no
//!   slice. [`element_detection::Disassemblers`] is the trait that the caller
//!   implements in their place. The functions that choose among them keep their
//!   logic: the detection order, the minimum program size and the version
//!   lookup.
//! - The Windows branch of `mapped_file.cc` (delete on close, which is a Windows
//!   file handle feature) is left out. The `keep()` of that branch returns true,
//!   as it does on Linux.
//! - The gzip functions of `compression_utils`. gzip is in no crate, so
//!   [`policy_logger::Gzip`] is a trait that the caller implements.
//! - `version_info::GetLastChange()` is generated at build time and is in no
//!   crate. [`policy_logger::PolicyLogger::set_last_change`] gives its value.
//! - `ash::GetChannel()`, from `chromeos/ash/components/channel/channel_info.h`,
//!   is in no crate. The ChromeOS rule of `IsPolicyLoggingEnabled()` takes the
//!   channel as a parameter.
//! - Writing to the logging system. `LOG`, `VLOG` and `DLOG` are written to
//!   standard error by [`policy_logger::LogHelper::stream_log`], without the
//!   logging system's settings. `CHECK_IS_TEST()` and `LOG(WARNING)` in
//!   `EnableLogCompression()` are left out.
//! - `GetLogSeverityInt()` and `StreamLog()` are ported, but the logging system
//!   is not.
//! - The timestamps of new logs are whole seconds. `policy_logger` drops the
//!   microseconds of `base::Time::now()`, while the C++ keeps them in memory.
//!
//! ## Tests not ported
//!
//! - The part of `ElementDetectionVersionTest.GetSupportedDisassemblers` in
//!   `element_detection_unittest.cc` that checks the concrete list of
//!   disassemblers and their versions for each build flag. Those classes are in
//!   no slice, so the list that this crate receives from the caller cannot be
//!   checked against them. The rules that hold for any list (no repeated type,
//!   no empty name, a valid version, and an invalid version for an unknown type)
//!   are ported as `supported_disassemblers_list_rules`.
//! - `ElementFinderOversizedImageTest.RejectsOversizedImage` with the sizes
//!   `1 << 32` and `(1 << 32) + 4096`, in `element_detection_unittest.cc`. Safe
//!   Rust can make such a slice only by allocating it, and an allocation that
//!   fails aborts the process. The C++ reserves address space, and skips the
//!   test when it cannot. The first size, `kOffsetBound + 1`, is ported as
//!   `element_finder_rejects_oversized_image`.
//!
//! All other tests of the C++ files are ported: 12 in `address_translator`, 3 in
//! `buffer_sink`, 2 in `mapped_file` and 6 in `policy_logger`, and the 6 TEST
//! and TEST_F tests of `element_detection`. The `ElementFinderScansAtOffsetBound`
//! test uses a zeroed `Vec` of `kOffsetBound` bytes, which the OS maps lazily.
//!
//! ## Differences from the C++
//!
//! - [`mapped_file`] reads the whole file into memory, since `std` has no memory
//!   mapping. A [`mapped_file::MappedFileWriter`] writes its region to the file
//!   when it is dropped and kept, not at once.
//! - [`policy_logger::PolicyLogger`] is one logger per thread, held in a
//!   thread-local singleton. The C++ has one process-wide logger. Its compression
//!   tasks run on the task queue that the caller gives. A callback of
//!   `get_as_list` and `get_as_mojo_list` runs as a task on that queue, after
//!   the read. The C++ runs its reply on the sequence that asked.
//! - Timestamp text is in UTC. The C++ uses the local time zone.
//! - `Log` holds `String`s. A serialized log whose text is not UTF-8 ends the
//!   read. The C++ keeps the bytes.
//! - `RecordPerformanceMetrics()` uses the size of the Rust `Log` for
//!   `sizeof(Log)`.
//! - `Address translator`: `Initialize()` uses stable sorts. Where the C++ uses
//!   `std::ranges::sort`, the order of equal keys is not specified there, and
//!   matters only for units with an empty offset range that start at the same
//!   offset. The default value of `fake_offset_begin` is 0, where the C++ leaves
//!   it unset.
//! - `ElementFinder::new` takes the detector as a boxed function. `CHECK` in
//!   `GetNext()` is an `assert!`, with a `# Panics` note.
//! - `MappedFileReader` and `MappedFileWriter` take `Option<std::fs::File>` for a
//!   `base::File` that is not valid.

pub mod address_translator;
pub mod buffer_sink;
pub mod element_detection;
pub mod mapped_file;
pub mod policy_logger;
