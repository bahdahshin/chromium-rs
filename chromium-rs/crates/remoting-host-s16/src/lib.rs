// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of `remoting/host` (slice s16).
//!
//! ## State
//!
//! This crate has not been accepted, because the two Linux clipboards and a
//! part of the disconnect window are not ported, and two test files have not
//! been compared with the C++ in full.
//!
//! ## C++ files covered
//!
//! - `remoting/host/action_message_handler.{h,cc}`
//! - `remoting/host/agent_integration_configurator_linux.{h,cc}`
//! - `remoting/host/desktop_resizer_proxy.{h,cc}`
//! - `remoting/host/disconnect_window_base.{h,cc}`, except that the email
//!   formatting of `DisconnectWindowBase::Start` is partly missing (see below)
//! - `remoting/host/file_transfer/buffered_file_writer.{h,cc}`
//! - `remoting/host/linux/gnome_desktop_display_info_monitor.{h,cc}`
//! - `remoting/host/linux/screen_saver_inhibitor.{h,cc}`
//! - `remoting/host/persistent_display_layout_manager.{h,cc}`
//!
//! ## Not ported
//!
//! - `remoting/host/linux/clipboard_gnome.{h,cc}`: not ported yet. The
//!   `ClipboardGnome` class is missing. Its dependencies, the `Clipboard`
//!   trait (`remoting-host-s2`), `portal_utils` (`remoting-host-s9`) and
//!   `GDBusFdList` (`remoting-host-s15`), are in the tree.
//! - `remoting/host/linux/clipboard_portal.{h,cc}`: not ported yet. The
//!   `ClipboardPortal` class and its `ClientProxy` are missing. The same
//!   dependencies as `clipboard_gnome` are in the tree.
//! - `DisconnectWindowBase::Start` (`remoting/host/disconnect_window_base.cc`):
//!   the `HostWindow::start` method records the session, the JID and the
//!   email, but the email is not formatted as the C++
//!   `FormatEmailForDisplay` does. That function also calls
//!   `base::CollapseWhitespace` and `base::i18n::SanitizeUserSuppliedString`,
//!   which are not ported. The sanitizer needs the ICU bidi character
//!   classes, and no crate of the tree has them. The `formatted_email` method
//!   returns the email elided to 36 UTF-16 units, without the whitespace
//!   collapse and the sanitizing.
//!
//! ## Tests not ported
//!
//! None of the C++ unit tests of this slice is left out. The tests of
//! `agent_integration_configurator_linux_unittest.cc`,
//! `disconnect_window_base_unittest.cc` and
//! `file_transfer/buffered_file_writer_unittest.cc` are ported in the
//! `tests.rs` modules.
//!
//! ## Differences from the C++
//!
//! - Work that the C++ posts to a background task runner runs on the calling
//!   thread in the agent integration configurator, and before the call returns.
//!   The callback is then called before the call returns.
//! - `access(X_OK)` in the agent integration configurator is approximated by
//!   the execute bits in the file's metadata.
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

pub mod action_message_handler;
pub mod agent_integration_configurator_linux;
pub mod desktop_resizer_proxy;
pub mod disconnect_window_base;
pub mod file_transfer;
pub mod linux;
pub mod persistent_display_layout_manager;
