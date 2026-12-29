// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of the files of the device-bluetooth-s11 slice.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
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
//! - `device/bluetooth/floss/floss_manager_client.h`, `.cc`:
//!   [`floss_manager_client`]. Complete. The D-Bus calls are the trait
//!   [`floss_manager_client::ManagerBus`], and the object manager and the
//!   exported callbacks are the traits there too.
//! - `chrome/updater/out_of_process_unzipper.h`, `.cc`:
//!   [`out_of_process_unzipper`]. Complete. The process launch, the Mojo worker,
//!   the file handles and the in-process extraction are the traits
//!   [`out_of_process_unzipper::UnzipWorkerHost`] and
//!   [`out_of_process_unzipper::UnzipWorkerRemote`].
//!
//! ## Not ported
//!
//! - Logging (`LOG`, `VLOG`, `DVLOG`, `BLUETOOTH_LOG`) in
//!   `floss_manager_client.cc` and `out_of_process_unzipper.cc` is left out.
//!   Errors that the C++ logs are handled as in C++, except that nothing is
//!   written.
//! - `device/bluetooth/floss/floss_manager_client.h`: the `dbus::PropertySet`
//!   that `CreateProperties` returns is [`floss_manager_client::EmptyPropertySet`],
//!   which holds only the interface name. The C++ set has no properties and
//!   a callback that does nothing.
//!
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
//! - `device/bluetooth/floss/floss_manager_client_unittest.cc`: all 8 `TEST_F`
//!   tests are ported in `floss_manager_client_tests.rs`. The D-Bus mock of the
//!   fixture is the `FakeBus` of `floss_manager_client_tests.rs`, which answers each
//!   call by its member name. `SetFlossEnabledRetries` is compiled only for
//!   ChromeOS in C++, and runs here with `is_chromeos` set.
//! - `chrome/updater/out_of_process_unzipper_unittest.cc`: both `TEST_F` tests
//!   are ported in `out_of_process_unzipper_tests.rs`. The C++ tests start the
//!   real updater as the worker. The port uses an in-memory file system and a
//!   fake worker, so the failures are the same, but no process is started.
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
//! - `floss_manager_client`: the C++ class is created with `Create()` and owned
//!   by a `unique_ptr`. [`floss_manager_client::FlossManagerClient::create`]
//!   returns an `Rc`, because the callbacks hold weak references to it. The
//!   platform facts (`IS_CHROMEOS`, the feature list, the hardware model name)
//!   are the fields of `PlatformConfig`, not global state.
//! - `floss_manager_client`: the exported callback manager of the C++ code is
//!   the trait [`floss_manager_client::ExportedCallbacks`] and the bus method
//!   `export_callbacks`. Argument parsing is `handle_exported_call`: the bus
//!   passes the arguments it read, and an argument list of the wrong shape
//!   gets the `InvalidParameters` error reply.
//! - `floss_manager_client`: `ExportCallback`'s completion runs synchronously
//!   once `export_callbacks` returns true. The C++ barrier runs on the D-Bus
//!   thread later.
//! - `floss_manager_client`: the observers are held as `Rc<dyn Observer>` in an
//!   [`chromium_base::observers::ObserverList`]. A notification calls each
//!   observer that is alive, with a snapshot of the adapter maps where the
//!   C++ loops over the live maps.
//! - `floss_manager_client`: `base::WeakPtr` callbacks are closures that
//!   upgrade a `Weak` to the client, and do nothing once it is gone. The
//!   retries and the adapter-enabled timeout are posted to the [`TaskQueue`]
//!   that `create` takes.
//! - `out_of_process_unzipper`: `DecodeXz` posts its start to the given
//!   [`TaskQueue`] instead of a new thread-pool sequence. The cancellation
//!   posts to the same queue, so it runs on the same thread.
//! - `out_of_process_unzipper`: the output file is deleted at once when the
//!   decode fails. The C++ posts the delete to the thread pool.
//! - `out_of_process_unzipper`: `zip::Unzip` is [`out_of_process_unzipper::UnzipWorkerHost::unzip_in_process`].
//!   Symbolic links are preserved on POSIX systems, as `IS_POSIX` selects in C++.

pub mod conversions;
pub mod file_conductor;
pub mod file_system;
pub mod floss_manager_client;
pub mod out_of_process_unzipper;
pub mod socket;
pub mod tag_main;

#[cfg(test)]
mod file_conductor_tests;
#[cfg(test)]
mod floss_manager_client_tests;
#[cfg(test)]
mod out_of_process_unzipper_tests;
#[cfg(test)]
mod socket_tests;
