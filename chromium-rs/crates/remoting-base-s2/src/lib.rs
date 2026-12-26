// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the second slice of Chromium's `remoting/base` and of the
//! headers of `remoting/protocol` that go with it.
//!
//! Covered C++ files:
//!
//! - `remoting/base/result.h`, `remoting/base/session_options.{h,cc}`,
//!   `remoting/base/source_location.{h,cc}`. These are in [`result`],
//!   [`session_options`] and [`source_location`].
//! - `remoting/protocol/`: `audio_sample_info.h`, `audio_source.h`,
//!   `capability_names.h`, `client_stub.h`, `clipboard_stub.h`,
//!   `coordinate_conversion.{h,cc}`, `cursor_shape_stub.h`,
//!   `desktop_capturer.{h,cc}`, `errors.h`, `file_transfer_helpers.{h,cc}`,
//!   `host_stub.h`, `ice_config_fetcher.h`, `input_stub.h`,
//!   `keyboard_layout_stub.h`, `message_pipe.h`, `microphone_stub.h`,
//!   `mouse_cursor_monitor.h`, `network_settings.{h,cc}`,
//!   `peer_connection_controls.h`, `session.h`, `transport.{h,cc}`. These are
//!   in [`protocol`], one module per file.
//!
//! ## Not ported
//!
//! - `remoting/base/source_location.h`: the friend declaration for the Mojo
//!   struct traits. Mojo is not used by this crate.
//! - `remoting/base/session_options.{h,cc}`: the Mac and Windows options
//!   (`Enable-Sck-Capturer` and `Allow-Dxgi-Capturer`) and their fields. The
//!   Linux option `Terminate-Local-Session` is ported.
//! - `remoting/base/session_options.cc`, `source_location.cc`: the log messages
//!   (`LOG(WARNING)`). Logging is not ported.
//! - `remoting/protocol/ice_config_fetcher.h`: the type `IceConfig`, which is
//!   in `remoting/protocol/ice_config.h`. It is a type parameter.
//! - `remoting/protocol/desktop_capturer.h`, `mouse_cursor_monitor.h`,
//!   `coordinate_conversion.{h,cc}`: the webrtc types (`DesktopCapturer`
//!   callbacks, `SharedMemoryFactory`, `MouseCursor`, `ScreenId`, `DesktopSize`,
//!   `DesktopVector`). They are associated types, type parameters or plain
//!   integers and pairs.
//! - `remoting/protocol/message_pipe.h`: `CompoundBuffer`
//!   (`remoting/base/compound_buffer.h`), which is a type parameter.
//! - `remoting/protocol/session.h`: the `Authenticator` and `SessionPlugin`
//!   classes, which are associated types.
//! - `remoting/protocol/transport.h`: `JingleTransportInfo`
//!   (`remoting/signaling`), which is the associated type `TransportInfo`.
//!
//! ## Tests not ported
//!
//! All 55 `TEST` cases of the four unit test files are ported:
//! `result_unittest.cc` (33), `session_options_unittest.cc` (7),
//! `source_location_unittest.cc` (9) and `network_settings_unittest.cc` (6).
//! Some of them are changed as follows.
//!
//! - `Result` tests that check the moved-from object cannot do so in Rust. A
//!   moved-from value cannot be used. These tests check the moved-to value.
//! - `Result` tests with `std::wstring` use `String`, since Rust has no wide
//!   strings for this purpose.
//! - `Result` tests with a `float` error are changed to an `i16` or `f64`
//!   error, which converts to the result's error type through `Into`.
//! - The C++ `static_assert`s that a type is not default constructible, not
//!   copyable and not copy assignable are checked by the compiler through the
//!   trait bounds of the impls. Only their positive forms are checked at run
//!   time.
//!
//! ## Differences from the C++
//!
//! - [`result::Result`] holds one value of either type. `from_success` and
//!   `from_error` replace the tags. `success` and `error` (and their `_mut`
//!   forms, and `Deref`, which is `operator*` and `operator->`) panic when the
//!   result has the other state. `convert` replaces the implicit conversions
//!   between `Result` types, and goes through `Into`. Visitors are closures.
//! - The success and error types of `and_then` and `or_else` are converted with
//!   `Into`, which does not convert `float` to `int`.
//! - [`source_location::SourceLocation`] keeps its names as
//!   `Cow<'static, str>`. A backing store is a location with owned names. The
//!   copy of a location with a backing store has new names, and a move keeps
//!   them. Assigning a location replaces both its names and its backing store.
//! - [`source_location_here!`] is `FROM_HERE`. It takes the function name from
//!   the enclosing Rust function, which is in snake case.
//! - `remoting_base_s1::loggable::Location` has no function name. Converting it
//!   with `From` gives a location with an empty function name, which is not
//!   null.
//! - [`session_options::SessionOptions`] has `Option` fields, and `parse` takes a
//!   `chromium_base::value::Dict`. The keys are written in the order of the C++
//!   maps, so the `Display` output is the same.
//! - The `errors` module re-exports the error codes of `remoting-base-s1`.
//! - [`protocol::file_transfer_helpers::make_file_transfer_error`] takes
//!   anything that converts to a [`source_location::SourceLocation`]. The line
//!   number is a `uint32` in the message, as in C++, so a line of -1 becomes
//!   `u32::MAX`.
//! - [`protocol::file_transfer_helpers::file_transfer_error_to_string`] is the
//!   `operator<<` for `FileTransfer_Error`. The orphan rule keeps `Display` out
//!   of this crate.
//! - The stub and observer traits take `&mut self` for the calls that the C++
//!   interfaces make on objects that the caller owns. Callbacks are
//!   `Rc<dyn Fn(..)>` when they are called many times (`PacketCapturedCallback`
//!   and the transport-info callback), and `Box<dyn FnOnce(..)>` when they are
//!   called once (`IceConfigFetcher` and `MessagePipe::send`).
//! - Pointers that the caller keeps alive and that the object only refers to
//!   are `Weak` pointers: the event handler of a session or a message pipe,
//!   the transport and the plugins of a session. Traits that the object calls
//!   through such a pointer take `&self` (`MessagePipeEventHandler`,
//!   `SessionEventHandler`), so they can be shared.
//! - [`protocol::desktop_capturer::DesktopCapturer::start`] and
//!   [`protocol::mouse_cursor_monitor::MouseCursorMonitor::init`] take ownership
//!   of the callback. The C++ classes keep a pointer that the caller owns.
//! - [`protocol::session::Session::jid`] takes `&self`. The C++ method is not
//!   const, but it only reads the JID.
//! - [`protocol::message_pipe::MessageLite`] is a trait that every
//!   `chromium_proto::wire::Message` implements. It is object safe, so `send`
//!   takes any message.
//! - [`protocol::network_settings::NetworkSettings`] has `with_flags` and
//!   `from_session_policies` in place of the C++ constructors. The defaults are
//!   the same. `NAT_TRAVERSAL_*` are associated constants with `u32` values.
//! - Logging (`LOG`, `DCHECK`) is not ported. A `DCHECK` is a `debug_assert!`,
//!   and a `CHECK` is an `assert!` with a `# Panics` section.

pub mod protocol;
pub mod result;
pub mod session_options;
pub mod source_location;
