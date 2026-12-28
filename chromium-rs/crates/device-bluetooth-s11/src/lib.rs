// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of the files of the device-bluetooth-s11 slice.
//!
//! ## State
//!
//! This crate has not been accepted, because the Floss manager client and the
//! out-of-process unzipper are not ported, with 10 of their C++ tests.
//!
//! ## C++ files covered
//!
//! - `chrome/services/sharing/public/cpp/conversions.h`, `.cc`:
//!   [`conversions`]. Complete. The C++ has no unit tests for this file; the
//!   tests here check each case of the switch statements.
//! - `chrome/installer/util/file_conductor.h`, `.cc`: [`file_conductor`]. The
//!   logic is complete, on top of the [`file_system::FileSystem`] trait, which
//!   stands in for the Win32 calls. The C++ file is only compiled for Windows,
//!   and no Windows backend is in this crate.
//! - `device/bluetooth/socket.h`, `.cc`: [`socket`]. Complete, on top of the
//!   pipe traits described below.
//! - `chrome/updater/tools/tag_main.cc`: [`tag_main`]. Complete, on top of
//!   [`tag_main::TagFileOps`].
//!
//! ## Not ported
//!
//! - `device/bluetooth/floss/floss_manager_client.h`, `.cc`: not ported. The
//!   Floss D-Bus client, its callbacks and its observer are not written yet.
//! - `chrome/updater/out_of_process_unzipper.h`, `.cc`: not ported. It needs
//!   the process launch and the Mojo invitation. The `unzip::mojom::Unzipper`
//!   interface is in `chromium-mojom`.

//! ## Tests not ported
//!
//! - `chrome/installer/util/file_conductor_unittest.cc`: all 28 `TEST_P` tests
//!   are ported, each for the three variants of the fixture (one volume, the
//!   backup on a second volume, the destination on a second volume). They run
//!   on an in-memory file system, which models open files that block a delete
//!   or a rename, copies across volumes, and the error codes of the conductor.
//!   The helper `GetOtherVolume`, which asks Windows for the volumes, is not
//!   ported: the second volume is a path prefix in the fake.
//! - `device/bluetooth/socket_unittest.cc`: all 8 `TEST_F` tests are ported in
//!   `socket_tests.rs`, with the fixture's watchers replaced by a fake that
//!   runs the callbacks when the test calls `pump`.
//! - `device/bluetooth/floss/floss_manager_client_unittest.cc`: not ported,
//!   because `floss_manager_client` is not ported.
//! - `chrome/updater/out_of_process_unzipper_unittest.cc`: not ported, because
//!   `out_of_process_unzipper` is not ported.
//!
//! ## Differences from the C++
//!
//! - `socket`: the Mojo data pipes and their `SimpleWatcher`s are the traits
//!   [`socket::ReceiveStream`] and [`socket::SendStream`]. `chromium-mojom` has
//!   no two-phase `BeginWriteData` and `EndWriteData`, and no watcher. The
//!   caller supplies them. `BeginWriteData` returns a size, and the copy and
//!   `EndWriteData` are one `end_write_data` call with the bytes to commit.
//!   Also `base::checked_cast<int>` and the copy-size CHECK of the C++ clamp
//!   instead of crashing. The `DLOG(ERROR)` calls are not logged. A negative
//!   byte count from `BluetoothSocket` is taken as zero bytes. The tests use
//!   a fixed pipe size of 4096 bytes, not the default capacity of the pipe.
//! - `tag_main`: the file operations of `tagging::` are the trait
//!   [`tag_main::TagFileOps`]. Output and exit codes are returned, not written
//!   to the process. `main` is [`tag_main::main_entry`], which returns the exit
//!   code for the caller to use.
//! - `file_conductor`: the Win32 error codes are the variants of
//!   [`file_system::FsError`]. The conductor logs nothing, since the logging
//!   of the C++ is not ported. A path is absolute by `Path::is_absolute`, the
//!   same check as `FilePath::IsAbsolute` on the platform the trait is used on.
//! - `file_conductor`: the directory listing is read in full before the first
//!   entry is processed. The C++ enumerator reads lazily, so an entry that an
//!   operation adds to or removes from the directory during the walk is not
//!   seen here.
//! - `file_conductor`: the static `Undo` helpers of the C++ are the match arms
//!   of [`file_conductor::FileConductor::undo`].
//! - The in-memory file system of the tests returns `AlreadyExists` where
//!   Windows returns `ERROR_FILE_EXISTS` for `CopyFile`. The conductor treats
//!   both as a transient failure, so the results are the same.

pub mod conversions;
pub mod file_conductor;
pub mod file_system;
pub mod socket;
pub mod tag_main;

#[cfg(test)]
mod file_conductor_tests;
#[cfg(test)]
mod socket_tests;
