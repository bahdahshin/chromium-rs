// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of `remoting/host` in Chromium.
//!
//! The C++ files covered in full:
//!
//! - `remoting/host/mouse_shape_pump.{h,cc}`, in [`mouse_shape_pump`]
//! - `remoting/host/native_messaging/log_message_handler.{h,cc}`, in [`native_messaging::log_message_handler`]
//! - `remoting/host/pairing_registry_delegate_linux.{h,cc}`, in [`pairing_registry_delegate_linux`]
//! - `remoting/host/security_key/security_key_ipc_constants.{h,cc}`, in [`security_key::security_key_ipc_constants`]
//! - `remoting/host/terminal_error.{h,cc}`, in [`terminal_error`]
//! - `remoting/host/webauthn/desktop_session_type_util.{h,cc}`, in [`webauthn::desktop_session_type_util`]
//! - `remoting/host/webauthn/remote_webauthn_delegated_state_change_notifier.{h,cc}`, in [`webauthn::remote_webauthn_delegated_state_change_notifier`]
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! These C++ files are not ported, and their functions are marked `missing` in
//! `PORTED.tsv`:
//!
//! - `remoting/host/worker_process_launcher.{h,cc}`: it needs a
//!   trait for its delegate, which starts the process and opens the IPC channel.
//! - `remoting/host/setup/daemon_controller_linux.cc`: `DaemonController::Create`
//!   and `DaemonController::SetHostTypeForSetup`. They choose the Linux platform
//!   delegate from the host type, and the host types and the Linux delegates are
//!   not ported. The rest of `remoting/host/setup/daemon_controller.{h,cc}` is
//!   ported in [`setup::daemon_controller`]. The `Create` of the C++ file
//!   `daemon_controller.cc` is only for ChromeOS, where it is `NOTREACHED`, and
//!   is not ported either.
//! - `remoting/host/video_memory_utils.{h,cc}`: it needs a trait for the shared
//!   memory of webrtc.
//! - `remoting/host/mojo_video_capturer.{h,cc}`: it needs a trait for the desktop
//!   capturer of webrtc.
//!
//! Logging is not ported, so the `LOG` and `DCHECK` calls of the C++ files are
//! left out, except the checks that are `assert!`s in the Rust code, which are
//! named under "# Panics".
//!
//! ## Tests not ported
//!
//! The tests of `worker_process_launcher_unittest.cc` are not ported, because
//! `worker_process_launcher` is not ported: `Start`, `StartAndConnect`,
//! `Restart`, `DropIpcChannel`, `PermanentError`, `Crash`, `CrashAnyway`,
//! `CrashNoAutoRelaunch`, `LaunchTimeout` and `LaunchTimeoutNoAutoRelaunch`.
//!
//! Every test of the other unit test files is ported:
//! `mouse_shape_pump_unittest.cc`, `pairing_registry_delegate_linux_unittest.cc`
//! and `terminal_error_unittest.cc`.
//!
//! ## Differences from the C++
//!
//! - `MouseShapePump` shares its cursor shape stub through `Rc<RefCell<dyn
//!   CursorShapeStub>>`, instead of a raw pointer. The stub must not be borrowed
//!   while the pump sends a cursor. The monitor owns its callback, which holds
//!   the shared state of the pump.
//! - `MouseShapePump` has no counterpart of the C++ check for a null cursor,
//!   because `MouseCursorCallback::on_mouse_cursor` takes a `Box`, which cannot
//!   be null.
//! - If the pixel buffer of a cursor image is shorter than its height and stride
//!   need, the rows that are missing are left out of the cursor data.
//! - `webrtc::MouseCursor` is the trait [`mouse_shape_pump::MouseCursorData`],
//!   because webrtc is not ported.
//! - `LogMessageHandler` does not register itself with the logging system. The
//!   caller forwards each message to `LogMessageHandler::on_log_message`. The
//!   caller thread is a trait, `CallerTaskRunner`.
//! - The message text that the log handler sends is decoded from UTF-8 with
//!   replacement characters. The `base::Value` strings are UTF-8. A message
//!   start past the end of the text gives an empty message.
//! - `PairingRegistryDelegateLinux` is given its registry path and its
//!   unprivileged-file flag directly. Its delegate methods work on files with
//!   `std::fs`. Names of files that are not UTF-8 are left out of `load_all`.
//!   A file that is a directory is not a pairing file.
//! - Pairing files are written atomically through a temporary file with a
//!   unique name, created with mode 0600, then renamed. `delete` and `delete_all`
//!   count a file that does not exist as deleted, as `base::DeleteFile` does.
//! - Pairing files are parsed with the Chromium JSON extensions (comments and
//!   the other options of `JSON_PARSE_CHROMIUM_EXTENSIONS`), as
//!   `JSONFileValueDeserializer` does by default.
//! - `PairingRegistryDelegateLinux` reports the read errors that matter for the
//!   unprivileged fallback: an unreadable file, and a file that does not exist.
//!   On POSIX, `JSONFileValueDeserializer` never reports access denied, so that
//!   code is not in the Rust.
//! - Two tests of `pairing_registry_delegate_linux_unittest.cc`,
//!   `LoadUnprivilegedFallback` and `LoadAllWithUnprivilegedFallback`, make the
//!   privileged file unreadable with a directory of that name instead of mode
//!   0000. The test process runs as root, which can read a file of any mode. The
//!   expected values are the same.
//! - `get_desktop_session_type` reads the environment once and keeps the answer
//!   for the process, as the C++ static does. It is `Unspecified` on systems that
//!   are not Linux.
//! - `terminal_error` gives the text of a system error code with the standard
//!   library, in the form that `logging::SystemErrorCodeToString` has on POSIX:
//!   the `strerror` message, then the number in parentheses.
//! - `DaemonController` has no thread of its own. Its delegate runs on a
//!   [`TaskQueue`](chromium_base::task::TaskQueue) that stands for the background
//!   thread, which the host runs. The public methods must be called on the
//!   caller queue. Its callbacks are `Box<dyn FnOnce>`, and the consent is copied
//!   instead of passed by const reference.
//! - A result that the delegate reports is always posted to the caller queue, so
//!   the caller's callback never runs inside the delegate call. The C++ runs it
//!   at once when the delegate is already on the caller thread, which the port
//!   cannot tell apart.
//! - `DaemonController::check_permission` runs the caller's callback after the
//!   delegate call returns, if the delegate called it during that call. So the
//!   callback may call the controller.
//! - The `DCHECK`s that the public methods make on the caller thread are left
//!   out, since every call of the port is on the caller queue.

pub mod mouse_shape_pump;
pub mod native_messaging;
pub mod pairing_registry_delegate_linux;
pub mod security_key;
pub mod setup;
pub mod terminal_error;
pub mod webauthn;
