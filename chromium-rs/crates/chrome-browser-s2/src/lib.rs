// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of small files of Chromium's `chrome/browser/ash`: the ARC
//! system model and stat collector, the ARC trace events, the TPM challenge
//! result, the file suggestion types, the guest OS VM types, and the editor
//! metrics enums.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `chrome/browser/ash/arc/tracing/arc_system_model.h` and `.cc`, in
//!   [`arc_system_model`].
//! - `chrome/browser/ash/arc/tracing/arc_system_stat_collector.h` and `.cc`, in
//!   [`arc_system_stat_collector`].
//! - `chrome/browser/ash/arc/tracing/arc_tracing_event.h` and `.cc`, in
//!   [`arc_tracing_event`].
//! - `chrome/browser/ash/attestation/tpm_challenge_key_result.h` and `.cc`, in
//!   [`tpm_challenge_key_result`].
//! - `chrome/browser/ash/file_suggest/file_suggest_util.h` and `.cc`, in
//!   [`file_suggest_util`].
//! - `chrome/browser/ash/guest_os/public/types.h` and `.cc`, in
//!   [`guest_os_types`].
//! - `chrome/browser/ash/input_method/editor_metrics_enums.h`, in
//!   [`editor_metrics_enums`].
//!
//! The CPU events, value events and the value event trimmer that the model
//! uses are in `chrome-browser-s1`.
//!
//! ## Not ported
//!
//! - The protocol buffer enums `vm_tools::apps::VmType` and
//!   `vm_tools::concierge::VmInfo_VmType` are not in the source tree. The
//!   enums in [`guest_os_types`] have the names that the C++ uses, and no wire
//!   numbers. No crate has the `.proto` files.
//! - The values of the `TRACE_EVENT_PHASE_*` letters are not compared with
//!   `base/trace_event/common/trace_event_common.h`, which is not in the source
//!   tree.
//! - `LOG` and `VLOG` messages are not written.
//! - The repeating timer and the sequenced background task runner of
//!   `ArcSystemStatCollector` are not in this crate. See the differences below.
//! - The C++ `ARCH_CPU_ARM_FAMILY` check is the Rust target architecture, `arm`
//!   or `aarch64`.
//!
//! ## Tests not ported
//!
//! No test is left out. Every `TEST` and `TEST_F` of the three unit test files
//! is ported:
//!
//! - `arc_system_model_unittest.cc`: `ArcSystemModelTest.TrimByTimestampCPU`,
//!   `TrimByTimestampMemory` and `CloseRange` are
//!   `arc_system_model::tests::trim_by_timestamp_cpu`,
//!   `trim_by_timestamp_memory` and `close_range`.
//! - `arc_system_stat_collector_unittest.cc`:
//!   `ArcSystemStatCollectorTest.Parse` is
//!   `arc_system_stat_collector::tests::parse`, and `Serialize` is
//!   `arc_system_stat_collector::tests::serialize`. The C++ reads the test data
//!   files of `arc_overview_tracing`, which are not in the source tree. The
//!   test writes the same values as inline text, and the expected values are
//!   the ones of the C++ test.
//! - `tpm_challenge_key_result_unittest.cc`: `TpmChallengeKeyResultTest.*`
//!   (`MakeChallengeResponse`, `MakePublicKey`, `MakeSuccess`, `MakeError` and
//!   `OperatorEqual`) are the tests of [`tpm_challenge_key_result`].
//!
//! The other files have no unit test file in the C++ tree. Their tests were
//! written from the C++ code.
//!
//! ## Differences from the C++
//!
//! - Background work and timers: the C++ reads the system stat files on a
//!   sequenced background task runner, and a repeating timer calls
//!   `ScheduleSystemStatUpdate` every 10 ms. Here the owner calls
//!   [`arc_system_stat_collector::ArcSystemStatCollector::schedule_system_stat_update`]
//!   at that interval, and the read runs on the calling thread. The context is
//!   handed over in the same way. `Start` reads the initial files on the
//!   calling thread, and `Flush` asserts that the collector is stopped, as the
//!   C++ `CHECK` does for the timer.
//! - The time of a read comes from a [`chromium_base::time::Clock`] that the
//!   owner passes in, instead of `TimeTicks::Now()`.
//! - The stat files are read with `std::fs`, and `ParseStatFile` takes any
//!   reader that can seek. It reads at most 127 bytes in one read, and the data
//!   is read as if it ended with a NUL byte. A field that runs past the end of
//!   the data stops at the end. The digits use wrapping arithmetic.
//! - `ArcSystemStatCollector::start` gives one sample when the maximum interval
//!   gives no positive sample count. `load_from_value` returns false for a root
//!   that is not a dictionary.
//! - The `Flush` of `ArcSystemStatCollector` keeps the trimmers of the C++ as
//!   plain state, because the trimmer of `chrome-browser-s1` holds the list for
//!   its whole life. The trimmers are flushed after the sort, in the order that
//!   C++ destroys them, so the last trimmed events come at the end of the list.
//! - The sort of `Flush` is stable. Events with the same timestamp keep their
//!   order, where `std::sort` does not say.
//! - The CPU temperature path is found once, with a `OnceLock`. A path that is
//!   not UTF-8 is skipped.
//! - `ArcSystemStatCollector::serialize` returns the value, not a
//!   `std::unique_ptr`. `serialize_to_json` pretty prints with two spaces, as
//!   the C++ `OPTIONS_PRETTY_PRINT` does.
//! - `ArcTracingEvent::get_phase` returns the byte of the phase. A phase that
//!   is not exactly one byte long gives 0, as in C++. `set_phase` stores a byte
//!   above 127 as the character of that code point, in UTF-8, so such a phase
//!   reads back as 0 because it is two bytes long.
//! - `ArcTracingEvent::to_string_repr` is the C++ `ToString`. The `%f` format
//!   writes `nan` and `inf` as C does.
//! - `TpmChallengeKeyResult` keeps the keys and the responses as `Vec<u8>`.
//!   `get_error_message` returns `None` for a success result, where the C++ hits
//!   `NOTREACHED`. `make_error` asserts that the code is not success, as the
//!   `CHECK_NE` does. `Display` writes the dictionary as compact JSON, with the
//!   keys sorted.
//! - `FileSuggestData` keeps the C++ `std::string` fields as `Vec<u8>`, and the
//!   `std::u16string` prediction reason as `Vec<u16>`. The id is the prefix
//!   followed by the bytes of the path.
//! - `LaunchArg::Arg` holds bytes, as the C++ `std::string` does.
//! - `EditorStates` and the other enums keep the numbers of the C++ enums as
//!   discriminants. The `kMaxValue` enumerators are the associated constants
//!   `MAX_VALUE`.

pub mod arc_system_model;
pub mod arc_system_stat_collector;
pub mod arc_tracing_event;
pub mod editor_metrics_enums;
pub mod file_suggest_util;
pub mod guest_os_types;
pub mod tpm_challenge_key_result;
