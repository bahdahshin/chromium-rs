// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium's `remoting/protocol` and
//! `remoting/codec` that take the host side of a session: input and clipboard
//! filters, the interfaces of the connection and session, the ICE
//! configuration and the coordinate converter.
//!
//! ## Covered C++ files
//!
//! Ported: `remoting/protocol/{audio_stream.h, auth_util.{h,cc},
//! clipboard_echo_filter.{h,cc}, clipboard_filter.{h,cc},
//! clipboard_thread_proxy.{h,cc}, coordinate_converter.{h,cc},
//! credentials_type.h, data_channel_manager.{h,cc}, frame_consumer.h,
//! ice_config.{h,cc}, input_event_timestamps.{h,cc}, input_filter.{h,cc},
//! observing_input_filter.{h,cc}, pairing_registry.{h,cc},
//! port_allocator_factory.{h,cc}, session_manager.h, session_observer.h,
//! session_options_provider.h, video_stream.h}` and
//! `remoting/codec/encoder_bitrate_filter.{h,cc}`.
//! `PORTED.tsv` says what became of each function.
//!
//! ## Not ported
//!
//! - `remoting/protocol/connection_to_client.h`: `ConnectionToClient::GetWeakPtr`.
//!   A trait object cannot return a weak pointer to itself, so the owner of the
//!   connection makes it with `Rc::downgrade`. The other functions of the
//!   interface are traits in [`connection_to_client`].
//! - Logging calls, including the JSON dump of an ICE config that has errors,
//!   and the `VLOG` calls of the registry and the data channel manager.
//! - The `PostTask` hook of `PairingRegistry`, which the C++ tests override. The
//!   task runners are a trait, so a test runner plays that role.
//!
//! ## Tests not ported
//!
//! The other unit tests are ported, with the same inputs and expected values
//! where the C++ allows it:
//!
//! - `codec/encoder_bitrate_filter_unittest.cc` (7 tests).
//! - `protocol/input_filter_unittest.cc` (3 tests). The touch event test is added.
//! - `protocol/clipboard_filter_unittest.cc` (7 tests).
//! - `protocol/clipboard_echo_filter_unittest.cc` (3 tests). The mock stubs log
//!   into one shared list, so the order of the calls is checked as `InSequence`
//!   does in C++.
//! - `protocol/clipboard_thread_proxy_unittest.cc` (3 tests). The thread pool
//!   is replaced by a fake task runner that queues tasks and runs them when the
//!   test says so. The stub is dropped instead of invalidating its weak pointers.
//! - `protocol/coordinate_converter_unittest.cc` (4 tests).
//! - `protocol/data_channel_manager_unittest.cc` (3 tests). The C++ tests use
//!   `FakeMessagePipe` and `NamedMessagePipeHandler`, which are not ported. The
//!   tests use a plain pipe type that records the channel name and the pipe, and
//!   check the same registrations and dispatch. The asynchronous-pipe variant of
//!   each of these three tests is not ported. The manager only moves the pipe
//!   box and does not read it, so both variants take the same path here, and the
//!   pipe type that delivers messages asynchronously is not ported.
//! - `protocol/pairing_registry_unittest.cc` (6 tests). The registry is ported,
//!   with the synchronous and the queued task runners of the tests. The queued
//!   test checks that the requests run in order. The mock delegate keeps the
//!   pairings in a map, as the C++ mock does.
//! - `protocol/ice_config_unittest.cc` (7 tests). The clock is a fixed
//!   `TestClock`, so the expiration time is checked exactly, where the C++ allows
//!   for 20 seconds of drift.
//!
//! ## Differences from the C++
//!
//! - Stubs and handlers that the caller owns are held as [`std::rc::Weak`]
//!   pointers, as in the other ports of this slice. A stub that is not set is
//!   `None`. The C++ `raw_ptr` is not a pointer that keeps anything alive.
//! - `PairingRegistry::new` takes the caller's task runner, the clock and the
//!   random number generator as arguments. The C++ constructor reads the current
//!   task runner and `base::Time::Now()`, and `crypto::RandBytes`, which are not
//!   available here. The callbacks take `Box<dyn FnOnce(..)>` and the delegate
//!   returns the pairings as a list of dictionaries.
//! - [`clipboard_echo_filter::ClipboardEchoFilter`] hands out two shared
//!   `Rc<RefCell<_>>` stubs instead of two owned members. Each getter returns the
//!   same object.
//! - Event timestamps sources are `Rc` and use a `Cell`, not a thread-safe
//!   reference count.
//! - The C++ `base::Location` and `SourceLocation` arguments are
//!   `remoting_base_s2::source_location::SourceLocation`.
//! - `webrtc` is not ported. Its types are replaced by the types of
//!   [`ice_config`] (`SocketAddress`, `RelayServerConfig`, `ProtocolType`),
//!   by `i64` for `webrtc::ScreenId`, and by `(i32, i32)` for
//!   `webrtc::DesktopSize` and `webrtc::DesktopVector`.
//! - `IceConfig::parse` takes the clock that gives the current time. The C++
//!   reads `base::Time::Now()`.
//! - The `ICE server` field `maxRateKbps` is read as a 64-bit number in the
//!   protocol message. A value outside the range of `i32` saturates.
//! - `base::Uuid` and the random number generator are not in `chromium-base`.
//!   [`pairing_registry::Pairing::create`] takes a clock and a
//!   `third_party_api::crypto::SecureRandom`. The version 4 UUID is made from the
//!   random bytes in little-endian order, which is random either way.
//! - The encoder bitrate filter computes the change threshold in 64 bits, and
//!   the frame minimum with 64-bit intermediate values that are truncated to
//!   `i32`. The coordinate converter adds the monitor origin with saturation.
//! - Logging (`LOG`, `VLOG`) is not ported.
//! - `DCHECK` is `debug_assert!`, and `CHECK` is `assert!` with a `# Panics`
//!   note.

pub mod audio_stream;
pub mod auth_util;
pub mod clipboard_echo_filter;
pub mod clipboard_filter;
pub mod clipboard_thread_proxy;
pub mod codec;
pub mod connection_to_client;
pub mod coordinate_converter;
pub mod credentials_type;
pub mod data_channel_manager;
pub mod frame_consumer;
pub mod ice_config;
pub mod input_event_timestamps;
pub mod input_filter;
pub mod observing_input_filter;
pub mod pairing_registry;
pub mod port_allocator_factory;
pub mod session_manager;
pub mod session_observer;
pub mod session_options_provider;
pub mod video_stream;
