// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/webrtc_transport.{h,cc}`.
//!
//! The WebRTC library is in no crate, so the calls that the transport makes to
//! it are traits in [`webrtc_api`]. [`webrtc_transport`] holds the transport.
//! The unit tests use a fake library in `fake_webrtc`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `WebrtcTransport::RequestRtcStats()`, `OnStatsDelivered()`,
//!   `SetThreadJoinWatchdogForTests()` and
//!   `SetBeforeDisarmThreadJoinWatchdogCallbackForTests()` are declared in the
//!   header but have no definition in the `.cc`, so there is nothing to port.
//! - The `Scoped*` classes that the `.cc` defines are no-ops in the C++ and
//!   are not needed here.
//! - Logging (`LOG`, `VLOG`, `HOST_LOG`, `NOTIMPLEMENTED`) is not ported.
//!   Each place that logs has a comment with the message.
//! - The WebRTC library internals (thread wrapper, environment, factory
//!   creation details, audio processing) belong to the library binding.
//! - `TransportContext::ForTests` is in `remoting-host-s12` and is not ported
//!   there, so the tests use `TransportContext::new` with a fake factory.
//! - `FakeAuthenticator` from the C++ test is in no crate. The tests use a
//!   fixed key.
//! - `WebrtcVideoEncoderFactory` is not ported in `remoting-host-s12`. The
//!   transport takes the encoder factory as an option.
//!
//! ## Tests not ported
//!
//! None of the unit tests in `webrtc_transport_unittest.cc` is left out. The
//! `TEST_F` cases are in `webrtc_transport_tests`.
//!
//! ## Differences from the C++
//!
//! - The polling interval of the data-channel close is a thread-local value,
//!   not a process-global atomic.
//! - `ApplySessionOptions()` leaks each new `SessionOptions` value. A
//!   `&SessionOptions` that the port allocator reads must stay valid, and
//!   safe Rust has no other way to hand out such a reference.
//! - The peer connection observer holds a `Weak` to the transport state. The
//!   C++ uses a raw pointer, so an event after the transport is destroyed
//!   cannot reach freed memory.
//! - The `disable-authentication` switch is passed in as a value, because
//!   chromium-base has no global command line.
//! - `transport_protocol()` returns a `String`, not a reference.
//! - Calls to a peer connection that was never created are skipped.
//! - A session description that is neither an offer nor an answer closes the
//!   transport with `CHANNEL_CONNECTION_ERROR`. The library only creates offers
//!   and answers, so this does not happen in practice.
//! - The TURN bitrate cap in bits per second is computed with saturating
//!   multiplication, so a very large cap gives `i32::MAX`.

pub mod webrtc_api;
pub mod webrtc_transport;
pub mod webrtc_video_api;

#[cfg(test)]
mod fake_webrtc;

#[cfg(test)]
mod webrtc_transport_tests;
