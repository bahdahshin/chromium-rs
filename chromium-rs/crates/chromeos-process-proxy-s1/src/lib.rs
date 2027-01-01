// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium's `chromeos/process_proxy`,
//! `chromeos/printing` and `chromeos/ash/services/secure_channel` that are in
//! this slice:
//!
//! - `chromeos/process_proxy/process_output_watcher.{h,cc}`
//! - `chromeos/process_proxy/process_proxy.{h,cc}`
//! - `chromeos/process_proxy/process_proxy_registry.{h,cc}`
//! - `chromeos/printing/cups_printer_status.{h,cc}`
//! - `chromeos/printing/printer_error_codes.{h,cc}`
//! - `chromeos/printing/usb_printer_id.{h,cc}`
//! - `chromeos/ash/services/secure_channel/device_to_device_responder_operations.{h,cc}`
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `ProcessProxyRegistry::GetTaskRunner`: the registry is owned by one thread
//!   and no sequenced task runner is created for it.
//! - `ProcessOutputWatcher::GetWeakPtr`: the watcher is not posted to another
//!   thread, so no weak pointer is needed to reach it.
//! - The operating system calls of `ProcessProxy` are not made in this crate.
//!   Creating the pseudo-terminal pair, and launching the process with its
//!   standard streams on the slave end, are the methods of [`process_proxy::ProcessSystem`].
//!   The `termios` setting (`IUTF8`) of the slave end is the job of that
//!   system, and so are `grantpt`, `unlockpt`, `ptsname` and `dup`.
//! - `kSystemInDevMode` comes from `cros_system_api`, which is not in the
//!   source tree. [`process_proxy::ProcessSystem::system_in_dev_mode`] gives the
//!   answer instead.
//! - The `LOG(WARNING)` and `DPLOG` messages of the watcher and the proxy are
//!   not written. They are diagnostics only.
//!
//! ## Tests not ported
//!
//! - `chromeos/process_proxy/process_output_watcher_unittest.cc`: all of its
//!   tests are `DISABLED_` on Linux. The ported tests in
//!   `process_output_watcher.rs` use the same cases, with an in-memory
//!   descriptor instead of a pipe and a thread.
//! - `chromeos/process_proxy/process_proxy_unittest.cc`,
//!   `ProcessProxyTest.DISABLED_RegistryNotifiedOnProcessExit`: `DISABLED_` on
//!   Linux. `ProcessProxyTest.RegistryTest` is ported with a fake system whose
//!   pseudo-terminal echoes what is written, as the terminal and `cat` do.
//!   `RegistryTest` runs `cat` in C++, which the fake stands in for.
//! - `chromeos/printing/cups_printer_status_unittest.cc` and
//!   `chromeos/printing/usb_printer_id_unittest.cc`: ported in full.
//! - The C++ has no unit test file for `device_to_device_responder_operations`.
//!   Its tests here are written from the C++ logic. They use a fake delegate
//!   that checks the scheme, key, associated data and metadata of every layer.
//!
//! ## Differences from the C++
//!
//! - The output of a process is bytes (`Vec<u8>`), as read from the descriptor.
//!   The USB Device ID is bytes too, so its keys and values are `Vec<u8>`.
//! - The C++ runs the output callbacks on a task runner, and the writes on a
//!   thread pool. Here the watcher calls the proxy callback when it reads, and
//!   the registry queues what the callbacks report. [`process_proxy_registry::ProcessProxyRegistry::poll`]
//!   reads the ready output and runs the queued callbacks, in order. A write
//!   runs on the calling thread, and its callback runs before `write` returns.
//! - `ProcessProxyRegistry::Get()` is a thread-local instance, given by
//!   [`process_proxy_registry::ProcessProxyRegistry::get_with`].
//! - `ProcessProxyRegistry::EnsureWatcherThreadStarted` records that the watcher
//!   is on. No thread is started.
//! - The watcher is armed by its owner: it reports whether it is watching, and
//!   the owner calls it when the descriptor is readable.
//! - `ConvertToSystemPID` takes the number at the start of the id, as
//!   `base::StringToInt` does for a string that stops at `-`. It saturates at
//!   the limits of `i32`.
//! - `device_to_device_responder_operations` takes the crypto primitives as an
//!   argument, for `SessionKeys`. The ukey2 and securemessage messages are not
//!   in the source tree: the `ResponderHello`, `InitiatorHello` and
//!   `DeviceToDeviceMessage` fields are read and written with the field numbers
//!   of `device_to_device_messages.proto`, and a nested `GenericPublicKey` is
//!   checked only for well-formed protocol buffer wire format. The serialized
//!   `ResponderHello` is placed in the decryption key id one byte per character,
//!   because the delegate of `chromeos-ash-s17` keeps that field as text.
//! - `CupsPrinterStatus::new` takes the time as an argument, in place of
//!   `base::Time::Now()`.

pub mod cups_printer_status;
pub mod device_to_device_responder_operations;
pub mod printer_error_codes;
pub mod process_output_watcher;
pub mod process_proxy;
pub mod process_proxy_registry;
pub mod usb_printer_id;
