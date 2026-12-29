// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the chrome-services slice 7: `base/json/string_escape`,
//! `chrome/services/file_util`, `chrome/services/readaloud` (prefetch and
//! synthesis response parsing), `chrome/services/sharing/nearby/platform`
//! (Wi-Fi Direct sockets and medium), and `chrome/updater` (inactive update
//! service and wake-all app).
//!
//! Modules:
//! - `base::json::string_escape`: `base/json/string_escape.{h,cc}`
//! - `file_util::single_file_tar_file_extractor`:
//!   `chrome/services/file_util/single_file_tar_file_extractor.{h,cc}`
//! - `readaloud::prefetch`: `chrome/services/readaloud/prefetch/`
//! - `readaloud::synthesis_response_parser`:
//!   `chrome/services/readaloud/synthesis_response_parser.{h,cc}`
//! - `sharing::nearby::platform`: `wifi_direct_medium` and
//!   `wifi_direct_server_socket`
//! - `updater::app::app_wakeall` and
//!   `updater::update_service_impl_inactive`
//!
//! The per-function mapping is in `PORTED.tsv`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `LOG`, `VLOG`, `VPLOG` and `DLOG` calls. The C++ logs are not ported.
//! - `SEQUENCE_CHECKER` and `DCHECK_CALLED_ON_VALID_SEQUENCE`. The Rust code
//!   runs on one thread and does not check sequences.
//! - Mojo bindings, `mojo::Receiver`, `mojo::Remote` and `PendingRemote`. The
//!   remote interfaces are traits that the mojo layer implements.
//! - `base::ThreadPool`, `base::SequenceBound` and `base::WeakPtr`. Work that
//!   the C++ posts to another sequence runs on the calling thread, or on a
//!   `chromium_base::task::TaskQueue`.
//! - ICU `CBU8_NEXT` and `U16_NEXT` as C library calls. Their behaviour is
//!   emulated in `base::json::string_escape`.
//! - Platform code for Windows and Mac, which the preprocessor excludes on
//!   Linux.
//! - The nearby connections `Exception` type's `kFailed` value, which the
//!   nearby header does not define in this tree.
//!
//! ## Tests not ported
//!
//! Every C++ test of `wifi_direct_medium_unittest.cc` (19 tests) and
//! `wifi_direct_server_socket_unittest.cc` (15 tests) is ported, in the
//! `#[cfg(test)]` modules of `wifi_direct_medium.rs` and
//! `wifi_direct_server_socket.rs`. The C++ fixtures use mock mojo remotes and
//! real `net` sockets. The Rust tests use fakes of the remotes, in
//! `wifi_direct_server_socket::test_support` and in the medium's test module.
//! The medium's fake network accepts a connection on the endpoints that a test
//! puts in it, in place of a listening socket. The random ports of the C++
//! tests are fixed ports here, because the fakes do not bind.
//!
//! Some C++ tests depend on threads and task-runner order: a pending accept
//! that a concurrent close cancels, or a socket destroyed off its task runner.
//! The Rust calls are synchronous and run on the calling thread, and the
//! socket holds `Rc`s, so these tests are sequential equivalents. Each one
//! checks the same result in the order that the C++ test's task queue gives:
//! `Close_WhileAccepting`, `Close_WhileAccepting_WaitsForSocketCleanup`,
//! `Accept_WaitsForQueuedDoAcceptAfterClose`,
//! `Accept_UnblocksOnFirewallHoleDisconnect`,
//! `Close_OnSocketTaskRunner`, `Destroy_OnTaskRunner_...`,
//! `Destroy_OffTaskRunner_...`, `Accept_ConnectionAfterAccept`.
//!
//! The other C++ tests are ported as `#[cfg(test)]` modules in the same files.
//! `single_file_tar_file_extractor_unittest.cc` uses `.tar` fixtures that are
//! not in this tree, so its tests build the archives in memory.
//!
//! ## Differences from the C++
//!
//! - `mojo_base::BigBuffer` shared memory is replaced by `&[u8]`. The mojo
//!   layer maps the shared memory before calling the parser.
//! - `base::File` is the `file_util::single_file_tar_file_extractor::ExtractorFile`
//!   trait. `base::File::Close()` is `close`.
//! - `WifiDirectServerSocket::Close` returns `bool` (`true` for success).
//!   The C++ returns a nearby `Exception`.
//! - `PrefetchManager` uses `Rc<RefCell<PlaybackTimeline>>`. Its weak pointer
//!   is a `Weak<()>` token that `reset_session` replaces, which matches the
//!   invalidation of `base::WeakPtrFactory`.
//! - Histograms use `chromium_base::metrics::Histograms` (`record` with an
//!   `i64`), so the sample counts can be checked in the tests.
//! - `CalculateMonotonicTimingBounds` uses saturating adds, so a start time
//!   near the top of the `i64` range gives the largest end time.
//! - Callbacks are `Box<dyn FnOnce>` (run once) or `Box<dyn FnMut>` (run many
//!   times). The C++ `base::OnceCallback` and `base::RepeatingCallback` map to
//!   these.

pub mod base;
pub mod file_util;
pub mod readaloud;
pub mod sharing;
pub mod updater;
