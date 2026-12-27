// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `net/base` and `dbus` directories (slice
//! `net-base-s6`).
//!
//! ## State
//!
//! This crate has not been accepted, because `filename_util` and `values_util`
//! for D-Bus are not ported.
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
//!
//! ## Not ported
//!
//! - `net/base/filename_util.h` and `net/base/filename_util.cc`. Not ported in
//!   this pass. The header also declares `GetSuggestedFilename`,
//!   `GenerateFileName`, `IsSafePortablePathComponent` and
//!   `IsSafePortableRelativePath`, which are defined in
//!   `net/base/filename_util_icu.cc` and `net/base/filename_util_internal.cc`.
//!   Neither file is in a slice.
//! - `dbus/values_util.h` and `dbus/values_util.cc`. Not ported in this pass.
//!
//! ## Tests not ported
//!
//! The C++ unit tests of the two files above are not ported:
//!
//! - `dbus/values_util_unittest.cc` (not ported with `values_util.cc`)
//! - `net/base/filename_util_unittest.cc` (6 tests, not ported with
//!   `filename_util.cc`)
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

pub mod bssl_refcounted;
pub mod dbus_result;
pub mod interval;
pub mod is_potentially_trustworthy;
pub mod net_string_util;
pub mod prioritized_task_runner;

#[cfg(test)]
mod is_potentially_trustworthy_test;
#[cfg(test)]
mod prioritized_task_runner_test;

#[cfg(test)]
mod interval_test;
