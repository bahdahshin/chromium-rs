// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the crash reporter files of Chromium's `components/crash`, for
//! Linux and ChromeOS, and of the JavaScript error reporting in
//! `components/crash/content/browser/error_reporting`.
//!
//! ## State
//!
//! The code of every file that Linux and ChromeOS build was compared with the
//! C++. The test modules were checked for their C++ test names and expected
//! values, not line by line.
//!
//! ## Files covered
//!
//! - `components/crash/content/browser/error_reporting/error_reporting_util.{h,cc}`
//! - `components/crash/content/browser/error_reporting/javascript_error_report.{h,cc}`
//! - `components/crash/content/browser/error_reporting/js_error_report_processor.{h,cc}`
//! - `components/crash/core/app/chrome_crashpad_handler.cc`
//! - `components/crash/core/app/crash_reporter_client.{h,cc}`
//! - `components/crash/core/app/crash_switches.{h,cc}`
//! - `components/crash/core/app/shared_memory_user_stream_args.{h,cc}`
//! - `components/crash/core/app/shared_memory_user_stream_data_source.{h,cc}`
//! - `components/crash/core/common/crash_key.{h,cc}`
//! - `components/crash/core/common/crash_key_base_support.{h,cc}`
//! - `components/crash/core/common/crash_key_breakpad.cc`
//! - `components/crash/core/common/crash_key_crashpad.cc`
//! - `components/crash/core/common/crash_key_internal.h`
//! - `components/crash/core/common/crash_key_rust_shim.{h,cc}`
//! - `components/crash/core/common/shared_memory_user_stream.h`
//! - `components/crash/core/common/shared_memory_user_stream_reader.{h,cc}`
//!
//! Headers that only declare things (`crash_export.h`, the `(file)` rows of
//! `PORTED.tsv`) have no code of their own. Their constants and types are in the
//! modules above.
//!
//! ## Not ported
//!
//! - `minidump_with_crashpad_info.{h,cc}`: Windows only (`dbghelp.h`).
//! - `shared_memory_user_stream_mach_port.{h,cc}`: macOS only (Mach ports).
//! - `crash_key_stubs.cc`: Fuchsia only (the crash key stubs).
//! - `crash_export.h`: the export macros. Rust has no need for them.
//! - The Windows, Android and Apple parts of `crash_reporter_client`,
//!   `crash_switches` and `shared_memory_user_stream_args`.
//! - The `static_assert`s of `crash_key_rust_shim.cc` on the layout of
//!   `crashpad::Annotation`. The Rust crash keys do not share that layout.
//! - The C++ official build branch of `CrashKeyBaseSupport::OutputCrashKeysToStream`.
//! - Crashpad itself. `CrashpadHandlerMain` is passed in by the embedder, and so
//!   are `crashpad::AnnotationList`, `UserStreamDataSource` and the mapping of
//!   shared memory.
//!
//! ## Tests not ported
//!
//! - `shared_memory_user_stream_mach_port_unittest.cc`: macOS only.
//! - `shared_memory_user_stream_args_unittest.cc`, `DuplicateHandleInArg`: the
//!   helper duplicates the descriptor with `dup()`, which the port does not call.
//!   The five tests of the file are ported with fake handles. `ExtractIgnoresNullptrArgs`
//!   passes a null `argv`, which a slice cannot hold: only the empty list is tested.
//!   `ExtractIgnoresValidButNonSharedMemoryFd` also checks that the rejected descriptor
//!   is closed. The port cannot check that, because the closing is done by the
//!   `SharedMemoryHandles` implementation.

//! ## Differences from the C++
//!
//! - The C++ selects the Crashpad or the Breakpad crash key at build time. Here
//!   `crash_key::CrashKeyString<N>` is the Crashpad annotation, which Linux uses.
//!   The Breakpad chunked key is `crash_key_breakpad::CrashKeyStringBreakpad<N>`.
//! - Third-party and platform types are traits, which the embedder supplies:
//!   the Breakpad `NonAllocatingMap` (`crash_key_internal`), Crashpad's
//!   `AnnotationList` (`crash_key_crashpad`), the file descriptor calls
//!   (`shared_memory_user_stream_args`), and the user stream data source and the
//!   mapping (`shared_memory_user_stream_data_source`).
//! - Global state is per thread (the storage, the annotation list, the base crash
//!   key implementation, and the default error report processor). The rules of
//!   this port require it, so that tests can run in parallel. The crash reporter
//!   client is one process-wide value, as in C++.
//! - The C++ `GetCrashKeyStorage()` creates the Breakpad storage on first use. Here
//!   the embedder must install it with
//!   `crash_key_breakpad::install_crash_key_storage()`. Until then, `set` and
//!   `clear` do nothing, `is_set` stays false and `get_crash_key_value` returns an
//!   empty value.
//! - Crash keys are not registered when they are created. Call
//!   `crash_key_rust_shim::register_annotation()` with a `static` key, or let
//!   `crash_key_base_support` register the keys it allocates.
//! - Strings of the C++ `std::string` type are `Vec<u8>` when they come from
//!   outside, and paths are `PathBuf`. `base::ReadOnlySharedMemoryRegion` is
//!   `chromium_base::shared_memory::UnsafeSharedMemoryRegion`, which has no
//!   read-only mode.
//! - `shared_memory_user_stream_reader` reads the native-endian `u32` fields of
//!   the region without atomic loads, because safe Rust has none on a byte slice.
//!   The generation checks are kept.
//! - The browser context of `JsErrorReportProcessor::send_error_report()` is a
//!   `&dyn Any`, so this crate does not depend on the content crates.
//! - `FormatStackTrace()` takes the addresses, because chromium-base has no stack
//!   trace. The C++ test of `SetCrashKeyStringToStackTrace()` with the live
//!   stack is ported with given addresses.
//! - The default upload URL is empty: the port is built with Chromium branding.
//! - `base::debug::CrashKeyString` and its functions (`AllocateCrashKeyString`,
//!   `SetCrashKeyString`) are defined in `crash_key_base_support`, because
//!   chromium-base leaves crash keys out.
//! - `register_annotation()` skips an annotation that is already in the list. The
//!   C++ `AnnotationList::Add()` does not check for it. The port keeps each
//!   annotation in the list once.
//! - `crash_switches::CRASH_LOOP_BEFORE` is defined on every platform. In C++ it
//!   exists only on ChromeOS. `CRASHPAD_HANDLER_PID` is defined on every platform,
//!   where C++ defines it on Linux and ChromeOS.
//! - While a Breakpad storage operation runs, a crash key that is set, cleared or
//!   read from inside it does nothing (`get_crash_key_value` gives an empty
//!   value). C++ would call the storage again. The port does not panic on the
//!   `RefCell`.
//! - The C++ `crashpad::AnnotationList::Register()` creates the list. Here the
//!   embedder installs the list with `crash_key_crashpad::install_annotation_list()`,
//!   and `initialize_crash_keys()` only registers an installed list. Without an
//!   installed list, the crash keys have no list to join.
//! - `CrashReporterClient::get_user_stream_shared_memory_regions()` returns
//!   `chromium_base::shared_memory::UnsafeSharedMemoryRegion` values, and
//!   `get_sanitization_information()` has `Option<Vec<Vec<u8>>>` for the allowed
//!   annotations and `Option<usize>` for `target_module`, where C++ uses
//!   `const char* const*` and `void*`. `get_crash_reporter_client()` returns
//!   `None` where C++ DCHECKs that a client is set and returns null.

pub mod chrome_crashpad_handler;
pub mod crash_key;
pub mod crash_key_base_support;
pub mod crash_key_breakpad;
pub mod crash_key_crashpad;
pub mod crash_key_internal;
pub mod crash_key_rust_shim;
pub mod crash_reporter_client;
pub mod crash_switches;
pub mod error_reporting_util;
pub mod javascript_error_report;
pub mod js_error_report_processor;
pub mod shared_memory_user_stream;
pub mod shared_memory_user_stream_args;
pub mod shared_memory_user_stream_data_source;
pub mod shared_memory_user_stream_reader;
