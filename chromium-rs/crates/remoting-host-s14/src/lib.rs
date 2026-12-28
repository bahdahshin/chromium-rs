// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the Linux terminal session files of `remoting/host`, and of the
//! instance identity token of `remoting/base`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `remoting/host/linux/unicode_to_keysym.{h,cc}`: [`linux::unicode_to_keysym`].
//! - `remoting/host/terminal_session_manager.{h,cc}`: [`terminal_session_manager`].
//! - `remoting/host/terminal_session_linux.cc`: [`terminal_session_linux`].
//! - `remoting/base/instance_identity_token.{h,cc}`: [`instance_identity_token`].
//!
//! `remoting/host/terminal_session.h` is ported in `remoting-host-s10`, and
//! `remoting/host/terminal_error.h` in `remoting-host-s6`.
//!
//! ## Not ported
//!
//! - `remoting/host/fake_terminal_session.{h,cc}` is not in any slice. Its
//!   fake is in the tests of `terminal_session_manager`, and in the tests of
//!   `terminal_session_linux`, which take the fake operating system.
//! - Log output (`LOG`, `PLOG`, `HOST_LOG`) and `DCHECK_CALLED_ON_VALID_SEQUENCE`.
//! - The operating system calls of `terminal_session_linux.cc`: pseudo-terminals,
//!   `fork()`, `exec()`, `ioctl()`, `tcsetattr()`, and the file descriptor
//!   watcher. They are the methods of [`terminal_session_linux::TerminalOs`],
//!   which the caller supplies. No `libc` is used.
//! - `terminal_session_null.cc`, which is for platforms without terminal sessions
//!   (`IsSupported()` is false there).
//! - `base::DictValue::DebugString()`, which is the text of `operator<<` on an
//!   instance identity token. The text here is compact JSON with sorted keys.
//!
//! ## Tests not ported
//!
//! - All the `TEST` of `remoting/host/linux/unicode_to_keysym_unittest.cc` and
//!   `remoting/host/terminal_session_manager_unittest.cc` are ported.
//! - No C++ test calls `InstanceIdentityToken::Create` directly. The tests of
//!   `remoting/base/instance_identity_token_getter_impl_unittest.cc` reach it
//!   through the getter, whose `.cc` is in no slice. No C++ test covers
//!   `terminal_session_linux.cc`, so the tests of that file and of
//!   `instance_identity_token.cc` here are written from the C++ code.
//!
//! ## Differences from the C++
//!
//! - The keysym values of `XK_*` come from `/usr/include/X11/keysymdef.h`, which
//!   is a system header. Chromium's copy is not in the source tree, so the values
//!   were not compared with it.
//! - [`terminal_session_manager::TerminalSessionManager`] takes a platform and a
//!   task queue. The C++ takes none, and uses the thread pool.
//! - A session that calls back into its manager during its own `start()`: the
//!   manager queues the operations on that session, and runs them when `start()`
//!   returns. See the module documentation.
//! - The blocking work of the Linux session runs on the task queue of the
//!   platform. Errors name the C++ file.
//! - `InstanceIdentityToken::create` takes bytes, since a C++ `string_view` may
//!   hold any bytes. Non-UTF-8 input is rejected, as the JSON parser would.

pub mod instance_identity_token;
pub mod linux;
pub mod terminal_session_linux;
pub mod terminal_session_manager;
