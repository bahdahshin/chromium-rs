// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of Chromium's `net/network_error_logging` and of three files of
//! `net/base` that go with it.
//!
//! ## C++ files covered
//!
//! - `net/network_error_logging/network_error_logging_service.h` and `.cc` as
//!   [`network_error_logging_service`].
//! - `net/base/reconnect_notifier.h` and `.cc` as [`reconnect_notifier`].
//! - `net/base/scheduler/task_runner.h` and `.cc` as [`task_runner`].
//!
//! ## Not ported
//!
//! Every function of the covered files is ported. The debug log line (`DVLOG`)
//! is left out, because it has no effect on the results.
//!
//! ## Tests not ported
//!
//! All tests of `net/network_error_logging/network_error_logging_service_unittest.cc`
//! are ported to `network_error_logging_service_tests`, and all six tests of
//! `net/base/port_util_unittest.cc` are ported to `port_util_tests`, which
//! test `net_http_s8::port_util`. Each test of the network error logging
//! service runs with and without a persistent store, as the C++ does with
//! `testing::Bool()`. `net/base/reconnect_notifier.cc` and
//! `net/base/scheduler/task_runner.cc` have no unit tests in C++.
//!
//! ## Differences from the C++
//!
//! - `NetworkErrorLoggingService::Create` takes the public suffix list, the
//!   feature list and the histograms explicitly. The C++ reads the global
//!   registry and feature state.
//! - The persistent store methods take `&self`, since the store keeps its own
//!   state. This lets the store call back into the service while it is used.
//! - Tasks that wait for the store are run with no `RefCell` borrow held, so
//!   a callback can call the service again.
//! - Wildcard policies are kept in key order. The C++ orders them by pointer,
//!   which is not defined.
//! - The C++ observer destructor removes the observer from the list. Here an
//!   observer that has been dropped is skipped when notifications are sent.
//! - `quic::kPingTimeoutSecs` is not available, so the value 15 is a constant
//!   of `reconnect_notifier`.
//! - The `NETWORK_ERROR_LOGGING` feature is declared in the `features` module
//!   of `network_error_logging_service`. The C++ declares it in
//!   `services/network/public/cpp/features.cc`.
//! - Task runners are kept per thread, since there are no global task runners
//!   in this crate. `thread_local` replaces the C++ global.
//! - A JSON header is rejected when its nesting depth is four or more, which
//!   is the limit of the C++ `JSONReader`.
//! - `DCHECK` is a `debug_assert!`. `CHECK` is an `assert!` with a `# Panics`
//!   note in the function that has it.

pub mod network_error_logging_service;
pub mod reconnect_notifier;
pub mod task_runner;

#[cfg(test)]
mod network_error_logging_service_tests;

#[cfg(test)]
mod port_util_tests;
