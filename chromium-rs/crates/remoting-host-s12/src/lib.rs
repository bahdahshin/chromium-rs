// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of slice 12 of `remoting/host`, with its protocol and signaling
//! files.
//!
//! C++ files covered:
//! - `remoting/host/audio_injector.h`, and `audio_injector.cc` except `IsSupported` and `Create`.
//! - `remoting/host/chromoting_host_services_client.{h,cc}`, except the two default constructors, the
//!   server-name constructors and `ConnectToServer`.
//! - `remoting/host/keyboard_layout_monitor.{h,cc}`, except `KeyboardLayoutMonitor::Create`.
//! - `remoting/protocol/input_event_tracker.{h,cc}`.
//! - `remoting/protocol/transport_context.h`, and `transport_context.cc` except `ForTests`.
//! - `remoting/signaling/signal_strategy.h`, and `signal_strategy.cc` except `ParseStanzaXml`.
//! - `remoting/signaling/message_channel_strategy.h`.
//! - `remoting/signaling/registration_manager.h`.
//!
//! The C++ files `remoting/host/input_pipeline.{h,cc}`, `remoting/protocol/jingle_session_manager.{h,cc}`
//! and `remoting/protocol/webrtc_video_encoder_factory.{h,cc}` are not ported.
//!
//! ## State
//!
//! This crate has not been accepted, because `InputPipeline`,
//! `JingleSessionManager` and `WebrtcVideoEncoderFactory` are not ported, and
//! five files were not compared with the C++.
//!
//! ## Not ported
//! - `ChromotingHostServicesClient::ChromotingHostServicesClient()` and the two constructors that take server
//!   names, and `ConnectToServer`. They need the named IPC connection: `mojo::IncomingInvitation::Accept`
//!   and the endpoint of `named_mojo_ipc_server` are in no crate. The class itself is ported with the
//!   constructor that takes the environment and the connect callback, as the tests use it.
//! - `AudioInjector::IsSupported` and `AudioInjector::Create` (Linux: `PipewireAudioInjector`, in no crate).
//! - `KeyboardLayoutMonitor::Create`, which is defined in the platform files.
//! - `InputPipeline`: `RemoteInputFilter` and `FractionalInputFilter` are in no crate.
//! - `JingleSessionManager`: `JingleSession` and `IqSender` are in no crate.
//! - `WebrtcVideoEncoderFactory`: `webrtc::VideoEncoderFactory` and `WebrtcVideoEncoderWrapper` are in no crate.
//!   The C++ file is built only with `USE_H264_ENCODER`.
//! - `TransportContext::ForTests`: it needs the webrtc thread wrapper and the Chromium port allocator factory.
//! - `SignalStrategy::ParseStanzaXml`: it needs libjingle's XML element and the Jingle message converters.
//! - `JingleMessage` and `JingleMessageReply` are in no crate. `SignalStrategy` and `Listener` take
//!   them as associated types.
//!
//! ## Tests not ported
//! - `chromoting_host_services_client_unittest.cc`: the five connection tests are ported, with the
//!   fake server as a `ReceiverSet`: `ServerNotRunning_GetSessionServicesReturnsNull`,
//!   `NotInRemoteDesktopSession_GetSessionServicesReturnsNull` (Linux only, as in the C++),
//!   `CallGetSessionServicesTwice_SamePointerReturned`,
//!   `ServerClosesSessionHostReceiver_DisconnectHandlerCalled` and
//!   `ServerClosesSessionServicesReceiverAndClientReconnects`. `ParseAgentStatusArgs` is ported, with the
//!   same inputs and expected values. The C++ `RunLoop` waits are `run_until_idle` in the Rust tests.
//! - `input_event_tracker_unittest.cc`: all six tests are ported: `NothingToRelease`,
//!   `ReleaseAllKeys`, `TrackUsbKeyEvents`, `InvalidEventsNotTracked`, `ReleaseAllTouchPoints` and
//!   `ReleaseAllRemainingTouchPoints`. The gmock matchers are replaced by comparing the recorded
//!   events.
//!
//! ## Differences from the C++
//! - `InputEventTracker` holds its input stub as a `Weak<RefCell<dyn InputStub>>`, where the C++ holds a raw
//!   pointer. A missing or dead stub is a `debug_assert!`, as the C++ DCHECK, and nothing is sent.
//! - `InputEventTracker::release_all` copies the pressed keys before it injects the releases, and clears the set
//!   after the injections. This keeps the C++ order of the injections.
//! - The `DomCode` values in `dom_code.rs` are generated from `ui/events/keycodes/dom/dom_code_data.inc`. That table
//!   is not owned by this slice.
//! - `ChromotingHostServicesClient` takes `base::Environment` as a closure that answers `HasVar`, and the server
//!   connection as a closure that returns the pending remote. `GetSessionServices` returns one stable
//!   `SessionServicesSlot` that forwards calls to the bound remote, and drops them while it is unbound.
//! - `TransportContext` is used through an `Rc`, and its mutable state is in `Cell` and `RefCell` fields.
//!   Its socket factory is a type parameter. Its time comes from an injected `Clock`, because
//!   chromium-base has no global clock.
//! - `TransportContext` does not emit the `LOG` and `HOST_LOG` output. `format_ice_config` gives the text that
//!   `PrintIceConfig` logs. It prints the expiration time with `Debug`, and it prints the one host and port of a
//!   relay server, since `RelayServerConfig` here has one port.
//! - While the ICE config fetcher runs, it is taken out of the context. A callback that runs during that call
//!   and asks for a config then takes the path with no fetcher, and it is not counted as a new request.

pub mod audio_injector;
pub mod chromoting_host_services_client;
pub mod dom_code;
pub mod input_event_tracker;
pub mod keyboard_layout_monitor;
pub mod message_channel_strategy;
pub mod registration_manager;
pub mod signal_strategy;
pub mod transport_context;
