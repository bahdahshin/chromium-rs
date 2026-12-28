// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the files of `remoting/base` in this slice:
//! `cloud_service_client`, `directory_service_client` and the Crashpad database
//! of `crash/`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! The files of this slice are ported in full, except the items below.
//!
//! - `crash/crashpad_database_posix.cc`: `SystemCredentialSyscalls`,
//!   `GetSystemCredentialSyscalls` and `internal::SetSupplementaryGroups`. They
//!   call `getgroups`, `setgroups`, `setegid` and `seteuid`, which `std` cannot
//!   call. The credential code takes them as the trait `CredentialSyscalls`,
//!   which the caller supplies.
//! - `crash/crashpad_database_manager.cc` and `crashpad_database_posix.cc`:
//!   the Crashpad library (`third_party/crashpad`) is not in the source tree.
//!   Its `CrashReportDatabase` and `Settings` are the traits in
//!   `crash/crashpad_report_database.rs`, which the embedder implements.
//! - The Linux file `crash/crashpad_database_linux.cc` is in no slice. Its
//!   `ResolveCrashpadDatabasePath` is the path resolver that the caller passes to
//!   `PosixCrashpadDatabasePlatform`. Its `GetCurrentProcessThreadCount`,
//!   `ThreadCountFromProcTaskLinkCount` and `RewritePlatformAncestorPath` are
//!   ported in `crash/crashpad_database_posix::internal`.
//!
//! ## Tests not ported
//!
//! The tests of `crash/crashpad_database_manager_unittest.cc` are ported in
//! `crash/crashpad_database_manager_tests.rs`, except these two.
//!
//! - `GetCrashpadDatabasePathIsNonEmpty` and
//!   `GetCrashpadDatabasePathWithoutCreating` check the path that the Linux
//!   resolver returns. That resolver is in `crashpad_database_linux.cc`, which
//!   is in no slice, and it calls `getuid()`, which `std` cannot call. The port
//!   takes the resolver as a parameter, so a test with a fake resolver would
//!   check nothing of the Linux logic.
//!
//! The other tests differ from the C++ in these ways.
//!
//! - The database is the fake of the test module, not Crashpad's. Its layout
//!   is the one that `IsInitializedCrashpadDatabase` checks. Reports are added
//!   with `add_report`, in place of `PrepareNewCrashReport`,
//!   `GetReportForUploading` and `RecordUploadComplete`.
//! - The credential switch of `InitializeWithoutCreatingDoesNotCreateDirectory`
//!   and of the prepare test uses the fake syscalls, with the process's real
//!   effective IDs read from `/proc/self/status`.
//! - `IsSingleThreadedChecksProcessThreads` starts a thread, so that the
//!   process has two threads whatever the test runner does.
//! - The parameterized tests (`TrustedCrashpadDatabaseOwnerAndModeTest`,
//!   `IsSingleThreadCountTest` and `ProcTaskLinkCountTest`) run all their cases
//!   in one test function each, with the case name in the assertion messages.
//!
//! ## Differences from the C++
//!
//! - The C++ constructors and functions take `OAuthTokenGetter*`, a
//!   `SequencedTaskRunner` and the build version. Here they take a `Weak` token
//!   getter, a [`chromium_base::task::TaskQueue`] and a `version` string. The
//!   directory client also takes `cpu_type`, the value of
//!   `base::SysInfo::OperatingSystemArchitecture()`, which has no port.
//! - Traffic annotations keep their unique names. The text of their `semantics`
//!   and `policy` blocks is not copied.
//! - `LOG` and `PLOG` are left out, since logging is not ported.
//! - `CrashpadDatabaseManager` takes its logger, its platform hooks and the
//!   Crashpad library as references, since the C++ free functions reach them
//!   through globals. Its default arguments are passed explicitly as
//!   `FilePath::new()`.
//! - The cached database path is per thread, not per process.
//! - The Crashpad `OperationStatus` values are numbers, as the C++ logs print
//!   them. The success value `0` is assumed, since Crashpad's header is not in
//!   the tree and the values were not compared with it.
//! - `base::File::ErrorToString` has no port, so the directory-creation error
//!   prints the `std::io::Error` text.
//! - `std::sort` is not stable; the port's sort is.
//! - `base::Time::Now()` and `UTCExplode` are computed here, from the system
//!   clock and the civil calendar.
//! - Directory names and file paths in log messages are written with
//!   replacement characters if they are not UTF-8, since `Logger` takes `&str`.
//! - Credential switching is done with the `CredentialSyscalls` the caller
//!   gives, not with the process's own credentials. Because of this, the
//!   credential tests use the fake syscalls of the test module.

pub mod cloud_service_client;
pub mod crash;
pub mod directory_service_client;
