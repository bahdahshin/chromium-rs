// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of Chromium's `chrome/updater`, for Linux and ChromeOS.
//!
//! ## State
//!
//! This crate has not been accepted, because not every file was compared with
//! the C++.
//!
//! ## C++ files covered
//!
//! - `action_handler.h`: [`action_handler`].
//! - `updater_scope.h`: [`updater_scope`].
//! - `activity.h`, `activity.cc`: [`activity`].
//! - `activity_impl.h`: [`activity_impl`].
//! - `activity_impl_util_posix.h`: [`activity_impl_util_posix`].
//! - `activity_impl_posix.cc`: [`activity_impl_posix`].
//! - `app/app_install_progress.h`: [`app::app_install_progress`].
//! - `constants.h`, `constants_prod.cc`: [`constants`].
//! - `enum_traits.h`: [`enum_traits`].
//! - `external_constants.h`, `external_constants.cc`: [`external_constants`].
//! - `net/fallback_net_fetcher.h`, `net/fallback_net_fetcher.cc`:
//!   [`net::fallback_net_fetcher`].
//! - `policy/manager.h`, `policy/manager.cc`: [`policy::manager`].
//! - `policy/platform_policy_manager.h`, `.cc`: [`policy::platform_policy_manager`].
//! - `update_service_internal.h`: [`update_service_internal`].
//! - `ipc/update_service_internal_proxy_impl.h`:
//!   [`ipc::update_service_internal_proxy_impl`].
//! - `update_service_internal_impl_inactive.h`, `.cc`:
//!   [`update_service_internal_impl_inactive`].
//! - `usage_stats_permissions.h`, `usage_stats_permissions_linux.cc`:
//!   [`usage_stats_permissions`].
//! - `util/progress_sampler.h`, `util/progress_sampler.cc`: [`util::progress_sampler`].
//!
//! ## Not ported
//!
//! - `change_owners_task.h`: `MakeChangeOwnersTask` takes a `PersistedData`,
//!   which no crate has. Its implementation is in other files.
//! - `ipc/ipc_names.h`, `ipc/ipc_security.h`: the server names and the endpoint
//!   options are Mojo named-channel types, which no crate has. The
//!   `IsConnectionTrusted` and `CreateServerEndpointOptions` functions are
//!   declared here and implemented elsewhere.
//! - `ipc/ipc_support.h`, `ipc/ipc_support.cc`: `ScopedIPCSupportWrapper` runs
//!   a Mojo IO thread and the Mojo core, which no crate has.
//! - `posix/setup.h`: `Setup`, `UninstallCandidate`, `PromoteCandidate` and
//!   `Uninstall` are implemented in `setup_linux.cc`, which is not in this
//!   crate.
//! - `external_constants.h`: `CreateExternalConstants` is implemented in other
//!   files. `CrxVerifierFormat` is left out of the trait, because
//!   `crx_file::VerifierFormat` has no crate.
//! - `net/chunk_queue.h`, `net/download_stream_writer.h`: these are
//!   Objective-C (`NSData`, `NSURLSessionTask`) and only built on Apple systems.
//! - `activity_impl_util_linux.cc`: the functions that `activity_impl_util_posix.h`
//!   declares are the [`activity_impl_util_posix::ActivityUtilPosix`] trait,
//!   which the caller supplies.
//! - Windows and macOS code: `MakeActionHandler` on Windows, the Windows and
//!   macOS usage stats functions, the Windows and macOS constants, and the
//!   macOS and Windows policy managers.
//!
//! ## Tests not ported
//!
//! - `activity_impl_posix_unittest.cc`: `GetActiveFileTest`, which tests
//!   `GetActiveFile` from `activity_impl_util_linux.cc`. That file is not in this
//!   crate.
//! - `usage_stats_permissions_unittest.cc`: all tests except `LinuxAlwaysFalse`
//!   are for macOS or Windows. `LinuxAlwaysFalse` is ported with
//!   `UpdaterScope::User`, instead of `GetUpdaterScopeForTesting()`, which is
//!   not in this crate. Both give the same result on Linux.
//!
//! ## Differences from the C++
//!
//! - The C++ `ActivityDataService` reads the active files on the thread pool,
//!   and runs the callback later on the caller's sequence. Here the files are
//!   read and the callback runs before the method returns.
//! - `ProgressSampler::AddSample` reads the wall clock as `base::Time::Now()`
//!   does. The private overload takes the timestamp.
//! - `base::PathIsWritable` (`access(W_OK)`) is approximated by opening the
//!   file for writing without truncating it. `ClearActiveBit` uses
//!   `symlink_metadata` and `remove_file` on the full path, not `fstatat` and
//!   `unlinkat` on an open directory.
//! - `ExternalConstants`, `PolicyManagerInterface` and `UpdateServiceInternal`
//!   are traits. C++ reference counting is replaced by `Rc`.
//! - The C++ `DCHECK_CALLED_ON_VALID_SEQUENCE` checks are left out.
//! - `std::u16string` text is a Rust `String`.
//! - `base::Version` is [`components_update_client_s1::version::Version`].
//! - `UpdateServiceInternalImplInactive` posts its callbacks to a `TaskQueue`
//!   that the caller passes in, because Rust has no current task runner.
//! - `CHECK` in `ProgressSampler::ProgressSampler` and `UpdatesSuppressedTimes::contains`
//!   is an `assert!`, and is documented under "# Panics".

pub mod action_handler;
pub mod activity;
pub mod activity_impl;
pub mod activity_impl_posix;
pub mod activity_impl_util_posix;
pub mod app;
pub mod constants;
pub mod enum_traits;
pub mod external_constants;
pub mod ipc;
pub mod net;
pub mod policy;
pub mod update_service_internal;
pub mod update_service_internal_impl_inactive;
pub mod updater_scope;
pub mod usage_stats_permissions;
pub mod util;
