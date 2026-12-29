// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the Linux and WebAuthn parts of Chromium's `remoting/host`.
//!
//! # C++ files
//!
//! - `remoting/host/linux/dbus_interfaces/org_chromium_TestInterface.h`
//! - `remoting/host/linux/dbus_interfaces/org_freedesktop_ScreenSaver.h`
//! - `remoting/host/linux/gdbus_fd_list.h` and `gdbus_fd_list.cc`
//! - `remoting/host/linux/gnome_capture_stream_manager.h` and
//!   `gnome_capture_stream_manager.cc`
//! - `remoting/host/webauthn/remote_webauthn_message_handler.h` and
//!   `remote_webauthn_message_handler.cc`
//!
//! The ported files are in [`linux`] and [`webauthn`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `GDBusFdList::Handle` as a GVariant. The `gvariant::Mapping<Handle>`
//!   functions are missing: `remoting-host-s4` has no constructor or accessor
//!   for a GVariant of type `h`.
//! - `RemoteWebAuthnMessageHandler::OnReceiverDisconnected`. It only logs a
//!   VLOG line, and logging is not ported.
//! - The default screen-cast stream that the C++ `PipewireCaptureStream`
//!   constructor makes (`webrtc::SharedScreenCastStream::CreateDefault()`). It
//!   needs webrtc, which is not in the tree, so the caller supplies it through
//!   `GnomeCaptureStreamManager::new`.
//!
//! ## Tests not ported
//!
//! None. All 13 `TEST_F` cases of `remote_webauthn_message_handler_unittest.cc`
//! are in `webauthn::remote_webauthn_message_handler::tests` and they pass.
//!
//! ## Differences from the C++
//!
//! - `GDBusFdList::Insert` and `InsertDup` take an owned or borrowed descriptor
//!   and return a `Handle`. The C++ `Insert` keeps the descriptor and sets
//!   `FD_CLOEXEC` on it. Rust has no safe `fcntl` for that, so `insert` stores
//!   a `try_clone()` of the descriptor, which is close-on-exec by default.
//!   `insert_dup` does the same from a borrowed descriptor.
//! - `SparseFdList::Extract` returns `Option<OwnedFd>` instead of a raw
//!   descriptor, so the caller owns it and it is closed on drop.
//! - `GDBusFdList::into_gunix_fd_list` and `steal_from_gunix_fd_list` use
//!   `remoting-host-s9`'s `GDBusFdList` in place of `GUnixFDList`.
//! - The GNOME capture manager keeps its state in an `Rc<Inner>`. Its D-Bus and
//!   observer callbacks keep a `Weak<Inner>` in place of the C++ `WeakPtr`.
//! - Each stream is held as `Rc<RefCell<PipewireCaptureStream>>`, because the
//!   capture-stream trait takes `&mut self` and the trait gives out `Weak`
//!   pointers. The C++ `CaptureStream` is a plain pointer.
//! - The C++ `AddStreamRequest` has two optional fields, and exactly one is
//!   set. Here it is an enum, `StreamRequestKind`.
//! - A callback is removed from its map before it runs. In the C++ the entry is
//!   erased after the callback, so a callback that re-enters the handler can see
//!   the entry still there. This does not change the results of the tests.
//! - `GnomeCaptureStreamManager::Init` does not store the display config monitor.
//!   The C++ member `display_config_monitor_` is never assigned.
//! - When a Stop() call fails for a screen ID that has no stream, the C++
//!   `streams_[screen_id]` creates an entry with no stream. The port does not
//!   create the entry, so it has no stream to dereference later.
//! - `RemoveObserver` is done by dropping the `Subscription` that
//!   `add_observer` returns.
//! - LOG, VLOG and HOST_LOG calls are not ported.
//! - The C++ `DefaultScreenCastStream` is not ported. See "Not ported" above.

pub mod linux;
pub mod webauthn;
