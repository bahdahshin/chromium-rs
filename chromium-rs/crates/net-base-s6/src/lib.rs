// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `net/base` and `dbus` directories (slice
//! `net-base-s6`).
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `net/base/bssl_refcounted.h` and `net/base/bssl_refcounted.cc`: the
//!   handle [`bssl_refcounted::BsslRefcounted`]. The BoringSSL reference
//!   count is the trait [`bssl_refcounted::BsslUpRef`].
//! - `net/base/interval.h`: [`interval::Interval`], complete. Its unit tests,
//!   `net/base/interval_test.cc` (5 tests), are ported in `interval_test.rs`.
//! - `dbus/dbus_result.h` and `dbus/dbus_result.cc`: [`dbus_result`],
//!   complete.
//! - `net/base/net_string_util.h`: the constant [`net_string_util::CHARSET_LATIN1`]
//!   and the trait [`net_string_util::NetStringUtil`]. The functions are
//!   declared here and defined in `net_string_util.cc`, which is in no slice.
//! - `net/base/prioritized_task_runner.h` and
//!   `net/base/prioritized_task_runner.cc`, complete:
//!   [`prioritized_task_runner::PrioritizedTaskRunner`]. Its 8 tests,
//!   `net/base/prioritized_task_runner_unittest.cc`, are ported in
//!   `prioritized_task_runner_test.rs`.
//! - `net/base/is_potentially_trustworthy.h` and
//!   `net/base/is_potentially_trustworthy.cc`, complete:
//!   [`is_potentially_trustworthy`], with [`is_potentially_trustworthy::SecureOriginAllowlist`].
//!   Its 2 tests, `net/base/is_potentially_trustworthy_unittest.cc`, are
//!   ported in `is_potentially_trustworthy_test.rs`.
//! - `dbus/values_util.h` and `dbus/values_util.cc`, complete: [`values_util`],
//!   with [`values_util::pop_data_as_value`],
//!   [`values_util::append_basic_type_value_data`],
//!   [`values_util::append_basic_type_value_data_as_variant`],
//!   [`values_util::append_value_data`] and
//!   [`values_util::append_value_data_as_variant`]. Its 17 tests,
//!   `dbus/values_util_unittest.cc`, are ported in `values_util_test.rs`. They
//!   run on `libdbus_fake.rs`, a test-only libdbus that is private to this
//!   crate. Only its argument calls are real: its header calls store what they
//!   are given, and its name checks accept any non-empty name.
//! - `net/base/filename_util.h` and `net/base/filename_util.cc`, for POSIX:
//!   [`filename_util`], with [`filename_util::file_path_to_file_url`],
//!   [`filename_util::file_url_to_file_path`] and
//!   [`filename_util::generate_safe_file_name`]. Five declarations of the
//!   header are not ported, see below. The test
//!   `FilenameUtilTest.FileURLConversion` of
//!   `net/base/filename_util_unittest.cc` is ported in `filename_util_test.rs`.
//!
//! ## Not ported
//!
//! - `net/base/filename_util.h`: `GetSuggestedFilename`, the two overloads of
//!   `GenerateFileName`, `IsSafePortablePathComponent` and
//!   `IsSafePortableRelativePath` are defined in `net/base/filename_util_icu.cc`,
//!   which is in no slice. They are not here.
//! - `base::FilePath` (`base/files/file_path.h`) is in no crate. The module
//!   `file_path` has the POSIX form only: the bytes of the path, with `new`,
//!   `value` and `is_empty`. The other methods of the class are not here.
//! - The Windows branches of `FilePathToFileURL`, `FileURLToFilePath` and
//!   `GenerateSafeFileName` are not ported.
//!
//! ## Tests not ported
//!
//! The C++ unit tests of `net/base/filename_util_unittest.cc` that are not
//! ported run functions that are not in this crate:
//!
//! - `IsSafePortablePathComponent` and `IsSafePortableRelativePath` run
//!   functions defined in `net/base/filename_util_icu.cc`, which is in no slice.
//! - `GenerateFileName` runs the function of the same name in
//!   `net/base/filename_util_icu.cc`, which is in no slice.
//! - `GenerateSafeFileName` checks the names that `EnsureSafeExtension` gives.
//!   It is defined in `net/base/filename_util_internal.cc`, which is in no
//!   slice. A stand-in for it would prove nothing.
//! - `GenerateFileName_Assumptions` calls `GetPreferredExtensionForMimeType`,
//!   defined in `net/base/mime_util.cc`, which no crate has.
//!
//! `net/base/net_string_util_unittest.cc` (4 tests of `ToUpperUsingLocale`:
//! `ToUpperEmpty`, `ToUpperSingleChar`, `ToUpperSimple`, `ToUpperAlreadyUpper`)
//! is not ported: the function is defined in `net/base/net_string_util_icu.cc`,
//! which is in no slice, so the trait has no implementation to run.
//!
//! ## Differences from the C++
//!
//! - `BsslRefcounted<T>` takes its reference count from the trait
//!   `BsslUpRef`. The explicit instantiations for `SSL_ECH_KEYS` and
//!   `CRYPTO_BUFFER` are left to the caller, who implements the trait for
//!   those types. An empty handle is not counted, and the trait is not called
//!   for it.
//! - `Interval` has `less` for the C++ `operator<`. It is not a `PartialOrd`,
//!   because the C++ comparator is not consistent with `==` for empty
//!   intervals.
//! - The `DBusResult` error names are the libdbus `DBUS_ERROR_*` values, typed
//!   from the libdbus convention. `dbus-protocol.h` is not in the source tree,
//!   so they were not compared with it. `DBusResult` is defined here, and a
//!   copy exists in `device-fido-s3`.
//! - `GetResult` is generic over the libdbus binding. A null response is `None`.
//! - `PrioritizedTaskRunner` takes its sequences from the trait `ThreadPool`,
//!   and the reply sequence is `ThreadPool::current_default`. The C++
//!   `base::TaskTraits` belong to the thread pool implementation. The job heap
//!   is a `BinaryHeap`, not `std::push_heap`. The two give the same order
//!   until the 32-bit posting counter wraps. After that the C++ comparator is
//!   not consistent, and the order may differ. `from_here` is a `&'static str`.
//!   `post_task_and_reply_with_result` needs `R: Default`, as the C++ result
//!   is value-initialized.
//! - The prioritized tests run on a deterministic scheduler on the test
//!   thread, not on a real thread pool. A blocked sequence is paused. The
//!   random priorities of `OrderSamePriorityByPostOrder` come from a fixed
//!   linear congruential generator, not `base::RandIntInclusive`.
//! - The secure origin allowlist is process-wide, with `OnceLock`, as the
//!   C++ `NoDestructor` is. The URL parser, IDNA and the public suffix list
//!   come in through the trait `TrustworthyDeps`. The process command line is
//!   set with `set_process_command_line`, and read once on first use, as the
//!   C++ reads `CommandLine::ForCurrentProcess()`.
//! - The ChromeOS entry `*.linux.test` is always added, as the ChromeOS side of
//!   the C++ does. A Linux-only build would not add it.
//! - An allowlist pattern that the registry lookup cannot answer for is
//!   rejected. The C++ `.value()` would CHECK-fail.
//! - The LOG(ERROR) lines are left out.
//! - The C++ `base::TrimWhitespace` is replaced by Rust `str::trim`, which
//!   trims the Unicode White_Space set.
//! - `values_util`: `Value` has no binary type, so the `BlobStorage` cases of
//!   the C++ visitors have no counterpart. `base::ValueView` is `&Value`, and
//!   the C++ `base::Value()` of an error, or of no type, is `Value::Null`.
//! - `values_util`: `BYTE`, `INT16` and `UINT16` become `Value::Int`. `UINT32`,
//!   `INT64` and `UINT64` become `Value::Double`, as in the C++.
//! - `values_util`: for `UNIX_FD` and `DICT_ENTRY` the C++ `PopDataAsValue` has
//!   `NOTREACHED()`, which ends the process. The Rust returns `Value::Null`, the
//!   result of an error, without moving the reader.
//! - `values_util`: a double that is not finite becomes 0.0, as in the
//!   constructor of `base::Value`.
//! - `values_util`: the DLOG messages are not logged. The helper
//!   `IsExactlyRepresentableByDouble` is only used by the tests, because the
//!   warning that calls it is not logged.
//! - `values_util`: a dictionary key that is a double is written by
//!   `double_key_text`, which gives the text of `base::WriteJson` for a double:
//!   the `double_conversion` shortest form, with `e+`/`e-` exponents outside
//!   `1e-6 <= |x| < 1e12`, and `.0` when there is no `.`, `e` or `E`. A NaN or
//!   an infinity gives `0.0`, because the Chromium converter has no symbols for
//!   them and `NumberToString` then returns the empty string. The shortest
//!   digits come from Rust's `{:e}` formatting. The text was derived by reading
//!   `double_conversion` and `json_writer.cc`, and it was not run against the
//!   C++.
//! - `values_util`: `MessageWriter::append_string` panics on a Unicode
//!   noncharacter, as the C++ `CHECK` does.
//! - `filename_util`: a POSIX `FilePath` holds bytes, so invalid UTF-8 is kept
//!   through `file_url_to_file_path` and back through `file_path_to_file_url`.
//! - `filename_util`: `GenerateSafeFileName` takes the trait `SafeExtension`
//!   for the C++ `EnsureSafeExtension`, and the MIME type as bytes.

pub mod bssl_refcounted;
pub mod dbus_result;
pub mod file_path;
pub mod filename_util;
pub mod interval;
pub mod is_potentially_trustworthy;
pub mod net_string_util;
pub mod prioritized_task_runner;
pub mod values_util;

#[cfg(test)]
mod is_potentially_trustworthy_test;
#[cfg(test)]
mod prioritized_task_runner_test;

#[cfg(test)]
mod filename_util_test;
#[cfg(test)]
mod interval_test;
#[cfg(test)]
mod libdbus_fake;
#[cfg(test)]
mod values_util_test;
