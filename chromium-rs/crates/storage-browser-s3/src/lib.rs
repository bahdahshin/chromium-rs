// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's storage/browser/file_system,
//! storage/browser/quota, remoting/protocol and the webrtc audio source adapter.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `storage/browser/file_system/copy_or_move_hook_delegate_composite.h` and `.cc`
//! - `storage/browser/file_system/sandbox_origin_database.h` and `.cc`
//! - `storage/browser/quota/storage_policy_observer.h` and `.cc`
//! - `remoting/protocol/display_size.h` and `.cc`
//! - `remoting/protocol/validating_authenticator.h` and `.cc`
//! - `remoting/protocol/webrtc_audio_source_adapter.h` and `.cc`
//!
//! The port covers the files above, and their unit tests except the one named
//! below. The remaining slice files, `remoting/protocol/negotiating_client_authenticator`
//! and `remoting/protocol/pairing_client_authenticator`, are not ported.
//! Their unit tests do not exist in the C++ slice.
//!
//! ## Not ported
//!
//! - `remoting/protocol/pairing_client_authenticator.h` and `.cc`: the PIN is
//!   fetched asynchronously in C++, through `fetch_secret_callback`. The
//!   `CreateSpakeAuthenticatorWithPin` of `remoting-protocol-s4`'s
//!   `PairingAuthenticatorBase` is synchronous, and
//!   `set_spake2_authenticator` is `pub(crate)` there, so the client cannot
//!   supply its authenticator or wait for the PIN. Every function of the file
//!   is missing for that reason.
//! - `remoting/protocol/negotiating_client_authenticator.h` and `.cc`: its
//!   constructor registers the PAIRED method, which creates a
//!   `PairingClientAuthenticator`. That class is missing as above, so the file
//!   is not ported. The SHARED_SECRET method is not ported either, because the
//!   file is not ported as a whole.
//! - `storage/browser/file_system/sandbox_origin_database.cc`: the log lines and
//!   the `DumpWithoutCrashing` call are not ported. See the module documentation.
//!
//! ## Tests not ported
//!
//! - `DatabaseRecoveryForMissingDBFileTest` in `sandbox_origin_database_unittest.cc`:
//!   it deletes one LevelDB file of the database on disk, for each file type, and
//!   checks LevelDB's own repair. The LevelDB `Status` of `components-leveldb-proto-s1`
//!   has no method or errno, so an I/O error from opening a missing MANIFEST or
//!   CURRENT file cannot be told from other I/O errors, and the port does not
//!   repair that case. A fake would need to decide the outcome for each file type,
//!   so the test would check the fake, not the port.
//! - `DatabaseRecoveryTest` in the same file is ported with a fake repair, see
//!   `sandbox_origin_database/tests.rs`. The fake repair stands in for LevelDB's
//!   repair: it loses the last write, as the C++ test does by corrupting the last
//!   log record.
//!
//! ## Differences from the C++
//!
//! - `CopyOrMoveHookDelegateComposite::create_or_add` takes a [`Parent`]
//!   instead of a `unique_ptr`, because a trait object cannot be downcast.
//!   A composite parent keeps its delegates, as in C++.
//! - Task queues of one thread replace the IO thread of
//!   `StoragePolicyObserver`. See the module documentation.
//! - `SandboxOriginDatabase` always takes its LevelDB environment from the
//!   caller. The C++ default environment is not reachable from this crate.
//! - `WebrtcAudioSourceAdapter` keeps its sinks as weak references, and
//!   notifies from a snapshot of them.
//! - `ValidatingAuthenticator::implementing_authenticator` returns the wrapper,
//!   and its session policies are a copy. See the module documentation.
//! - The `DELETE_ON_CORRUPTION` option of `SandboxOriginDatabase` is not
//!   ported. The C++ callers in this slice do not pass it.
//! - `DisplaySize::from_pixels` saturates out-of-range float conversions, and turns
//!   NaN into zero.
//! - `SandboxOriginDatabase` reports a stored origin that is not valid UTF-8 as a
//!   failed listing, because `OriginRecord` holds a `String`.
//! - `RepairableEnv::repair` takes no `reuse_logs` option: the port's `Options`
//!   does not have that field, so the environment of the caller decides it.
//! - `ValidatingAuthenticator::implementing_authenticator` returns the wrapper. See
//!   the module documentation of `validating_authenticator`.

pub mod copy_or_move_hook_delegate_composite;
pub mod display_size;
pub mod sandbox_origin_database;
pub mod storage_policy_observer;
pub mod validating_authenticator;
pub mod webrtc_audio_source_adapter;

pub use copy_or_move_hook_delegate_composite::{CopyOrMoveHookDelegateComposite, Parent};
