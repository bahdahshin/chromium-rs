// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of `remoting/host` (slice s16).
//!
//! ## State
//!
//! This crate has not been accepted, because the text direction of the
//! disconnect window is not ported, and the two Linux clipboards have not been
//! compared with the C++.
//!
//! ## C++ files covered
//!
//! - `remoting/host/action_message_handler.{h,cc}`
//! - `remoting/host/agent_integration_configurator_linux.{h,cc}`
//! - `remoting/host/desktop_resizer_proxy.{h,cc}`
//! - `remoting/host/disconnect_window_base.{h,cc}`, except that the locale step
//!   of the email formatting in `DisconnectWindowBase::Start` is missing (see
//!   below)
//! - `remoting/host/file_transfer/buffered_file_writer.{h,cc}`
//! - `remoting/host/linux/clipboard_gnome.{h,cc}`
//! - `remoting/host/linux/clipboard_portal.{h,cc}`
//! - `remoting/host/linux/gnome_desktop_display_info_monitor.{h,cc}`
//! - `remoting/host/linux/screen_saver_inhibitor.{h,cc}`
//! - `remoting/host/persistent_display_layout_manager.{h,cc}`
//!
//! ## Not ported
//!
//! - `DisconnectWindowBase::Start` (`remoting/host/disconnect_window_base.cc`):
//!   the email is recorded, formatted and collapsed as `FormatEmailForDisplay`
//!   does, and the terminator of `base::i18n::SanitizeUserSuppliedString` is
//!   added. The last step of that function, `AdjustStringForLocaleDirection`,
//!   is missing. It needs `IsRTL()` of the locale and the ICU bidi classes
//!   (strong right-to-left characters), and no crate of the tree has them.
//!   `new()` and `start()` cannot take them without changing their signatures.
//!
//! ## Tests not ported
//!
//! None of the C++ unit tests of this slice is left out. The tests of
//! `agent_integration_configurator_linux_unittest.cc`,
//! `disconnect_window_base_unittest.cc` and
//! `file_transfer/buffered_file_writer_unittest.cc` are ported in the
//! `tests.rs` modules. The clipboard classes have no C++ unit tests.
//!
//! ## Differences from the C++
//!
//! - Work that the C++ posts to a background task runner runs on the calling
//!   thread in the agent integration configurator, and before the call returns.
//!   The callback is then called before the call returns.
//! - `access(X_OK)` in the agent integration configurator is approximated by
//!   the execute bits in the file's metadata: the binary counts as supported
//!   if any execute bit is set. `access` also checks the owner, group and
//!   other bits against the user that runs the process, and root may get
//!   `access` for a directory without any execute bit. The port refuses such
//!   a directory, so the two can differ.
//! - The persistent display layout manager runs its file I/O on the given
//!   `TaskQueue`, and its write delay is a delayed task of that queue.
//! - The file writer of `BufferedFileWriter` must run each callback after the
//!   call that started the operation has returned. The C++ writers post their
//!   callbacks, and the port borrows the writer during its calls.
//! - `DisconnectWindowBase` takes the `TaskQueue` of its timers in `new`. The
//!   C++ takes the current sequence. A `DisconnectWindowBase` is a shared
//!   handle, and dropping the last handle stops both timers. The C++
//!   `OnCooldownExpired` virtual method is the hook of
//!   `set_on_cooldown_expired`. Its default does nothing, as in C++.
//! - The `DisconnectWindowBase` anchor is kept per thread, not per process.
//! - `DisconnectSession` with the default reason is `disconnect_session`, and
//!   the overload with an error code is `disconnect_session_with_error`.
//! - `GnomeDesktopDisplayInfoMonitor` cannot implement the
//!   `DesktopDisplayInfoMonitor` trait, because the trait returns a reference
//!   into the monitor. It offers `with_latest_display_info` instead.
//! - The `ScreenSaverInhibitor` sends `UnInhibit` with a copy of the connection
//!   kept by the reply callback. The C++ binds `connection_` to the callback in
//!   the same way.
//! - The agent integration configurator tests give the configurator the
//!   directory of the binary, where the C++ moves `base::DIR_EXE`. The
//!   configurator built by `create()` looks in the directory of the running
//!   executable, as the C++ does.
//! - Log lines go to standard error. There is no `HOST_LOG` macro.
//! - Threading checks (`SEQUENCE_CHECKER`) are not ported: the objects are
//!   used on one thread.
//! - `ClipboardGnome` and `ClipboardPortal` take a `ClipboardEnvironment`. It
//!   watches the file descriptors of the transfers, as the C++ does with the
//!   current sequence's `FileDescriptorWatcher`, and it reads the `h` of a
//!   D-Bus reply, which `gvariant_ref` does not have yet. The caller supplies
//!   it. The D-Bus callbacks keep a weak pointer to the state, and a callback
//!   that runs after the clipboard is dropped does nothing.
//! - The client stub of each clipboard is taken out of its slot while it runs,
//!   so that the stub can use the clipboard again.
//! - `ClipboardPortal::inject_clipboard_event` is called on the shared state by
//!   the client proxies, which hold a weak pointer. The reads of the portal are
//!   cancelled with a counter, as the C++ invalidates its read weak pointers.

pub mod action_message_handler;
pub mod agent_integration_configurator_linux;
pub mod desktop_resizer_proxy;
pub mod disconnect_window_base;
pub mod file_transfer;
pub mod linux;
pub mod persistent_display_layout_manager;
