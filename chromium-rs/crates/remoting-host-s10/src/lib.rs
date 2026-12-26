// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of Chromium's `remoting/host` files of slice 10: the portal
//! request helper and the D-Bus interfaces of Linux, the PIN hash, and the
//! terminal session interface.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `remoting/host/linux/dbus_interfaces/org_freedesktop_login1_Manager.h`,
//!   in [`linux::dbus_interfaces::org_freedesktop_login1_manager`]
//! - `remoting/host/linux/dbus_interfaces/org_freedesktop_login1_Session.h`,
//!   in [`linux::dbus_interfaces::org_freedesktop_login1_session`]
//! - `remoting/host/linux/dbus_interfaces/org_freedesktop_portal_Request.h`,
//!   in [`linux::dbus_interfaces::org_freedesktop_portal_request`]
//! - `remoting/host/linux/scoped_portal_request.h` and `.cc`, in
//!   [`linux::scoped_portal_request`]
//! - `remoting/host/pin_hash.h` and `.cc`, in [`pin_hash`]
//! - `remoting/host/terminal_session.h`, in [`terminal_session`]
//!
//! ## Not ported
//!
//! - `LOG` calls. The error of the `Close` call in `ScopedPortalRequest` is
//!   ignored, and the message of a failed request is returned to the callback
//!   without being logged.
//! - `TerminalSession::IsSupported`, `Create` and `GetPersistentTerminalIds`
//!   are not implemented for any system here. They are the methods of the
//!   trait `TerminalSessionPlatform`, which the system's file implements.
//! - The `TerminalSessionManager` class of `terminal_session_manager.h`. Only
//!   the three callback types that `terminal_session.h` uses are declared in
//!   [`terminal_session`].
//!
//! ## Tests not ported
//!
//! `remoting/host/pin_hash_unittest.cc` has two TESTs, `KnownHashValue` and
//! `VerifyHostPinHash`. Both are ported in [`pin_hash`], with
//! `crypto_s1::reference::ReferencePrimitives` for the HMAC.
//!
//! The C++ files that are in this crate have no other unit tests.
//!
//! ## Differences from the C++
//!
//! - `pin_hash` takes the HMAC implementation as a `&dyn Primitives` argument.
//!   The inputs are bytes (`&[u8]`), since the C++ `std::string_view` can hold
//!   any bytes. The hash that `MakeHostPinHash` returns is text, and the hash
//!   that `ParsePinHashFromConfig` writes is bytes.
//! - `VerifyHostPinHash` panics with "Failed to parse PIN hash." where the C++
//!   does `LOG(FATAL)`.
//! - `ScopedPortalRequest` runs its callbacks on the thread that owns it. It is
//!   single-threaded, and it holds its state in an `Rc`. The subscription keeps
//!   a `Weak` to the state, as the C++ `WeakPtr` does.
//! - The results of a failed portal request are shown with `Debug`, not with
//!   `g_variant_print`, since the port has no GVariant printer.
//! - The signal callback of `ScopedPortalRequest` ignores a signal whose
//!   arguments are not `(ua{sv})`, as the C++ conversion does.
//! - The `dbus_interfaces` headers are generated. Each C++ struct is a unit
//!   struct with associated constants, as in the other ports of these headers.

pub mod linux;
pub mod pin_hash;
pub mod terminal_session;
