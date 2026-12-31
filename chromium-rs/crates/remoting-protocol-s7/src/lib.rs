// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files of Chromium, in `remoting/`:
//!
//! - `protocol/chromium_socket_factory.{h,cc}`: [`chromium_socket_factory`].
//! - `protocol/chromium_port_allocator_factory.{h,cc}`:
//!   [`chromium_port_allocator_factory`].
//! - `protocol/fractional_input_filter.{h,cc}`: [`fractional_input_filter`].
//! - `proto/logging_service.{h,cc}`: [`logging_service`].
//! - `client/cli/logging_frame_consumer.{h,cc}`: [`logging_frame_consumer`].
//! - `base/instance_identity_token_getter_impl.{h,cc}`:
//!   [`instance_identity_token_getter_impl`].
//! - `signaling/corp_message_channel_strategy.{h,cc}`:
//!   [`corp_message_channel_strategy`].
//! - `host/linux/gnome_action_executor.{h,cc}`: [`gnome_action_executor`].
//! - `host/linux/gnome_lock_state_tracker.{h,cc}`:
//!   [`gnome_lock_state_tracker`].
//! - `host/linux/pipewire_desktop_capturer.{h,cc}`:
//!   [`pipewire_desktop_capturer`].
//! - `host/linux/portal_display_info_loader.{h,cc}`:
//!   [`portal_display_info_loader`].
//! - `host/webrtc_mouse_cursor_monitor_adaptor.{h,cc}`:
//!   [`webrtc_mouse_cursor_monitor_adaptor`].
//!
//! `webrtc_time` is a stand-in for `rtc_base/time_utils.h`, which the ports
//! of the socket factory and the port allocator need. It is not a C++ file.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `protocol/chromium_socket_factory.{h,cc}`: the webrtc
//!   `CreateUdpSocket` argument `env` is left out. The C++ ignores it.
//!   `CreateServerTcpSocket` returns `None`, because the C++ returns
//!   `NOTIMPLEMENTED`.

//! ## Tests not ported
//!
//! No C++ test of this slice is left out.
//!
//! The C++ tests of the files above are ported: 8 tests of
//! `chromium_socket_factory_unittest.cc`, 9 tests of
//! `instance_identity_token_getter_impl_unittest.cc` (the 16 cases of
//! `InvalidJwtReturnsEmptyToken` run in one test; `SingleRequestWithCustomMetadataServer`
//! runs the real `ComputeEngineServiceClient` over a URL loader fake), 13 tests
//! of `corp_message_channel_strategy_unittest.cc`, 1 test of
//! `gnome_lock_state_tracker_unittest.cc` (over a fake D-Bus bus, not a
//! session bus), 6 tests of `pipewire_desktop_capturer_unittest.cc` (over a
//! fake capture stream), plus `fractional_input_filter` (7 tests) and
//! `webrtc_mouse_cursor_monitor_adaptor` (6 tests).
//! `chromium_port_allocator_factory.cc` has no C++ unit tests.
//!
//! ## Differences from the C++
//!
//! - Logging (`HOST_LOG`, `CLIENT_LOG`, `LOG`) is left out of the ports.
//! - `ChromiumPacketSocketFactory` takes a `SocketBackend`, which supplies the
//!   UDP socket, the TCP factory, the task queue, the random source and the
//!   DNS resolver. The C++ creates them from the webrtc objects.
//! - The packet socket state of `chromium_socket_factory` has `Bound`, which
//!   `remoting-protocol-s6` does not have. The C++ `StreamPacketSocket` has
//!   the state `STATE_BOUND`, and the port keeps its own
//!   `AsyncPacketSocket` trait for it.
//! - `ChromiumPortAllocatorFactory` ignores the session options, the webrtc
//!   network manager and the socket factory. The `PortAllocator` of
//!   `chromeos-ash-s31` takes only the ICE config source.
//! - `FractionalInputFilter` keeps no `video_layout_` or `fallback_geometry_`
//!   fields. The C++ header declares them, but the C++ source never reads them.
//! - `ReportSessionDisconnectedRequestStruct::new` sets `error_code` to
//!   `ErrorCode::Ok`. The C++ default constructor leaves it without a value.
//! - `LoggingFrameConsumer` allocates a `LoggingDesktopFrame` that owns its
//!   pixels, with four bytes per pixel and no padding, in place of
//!   `webrtc::BasicDesktopFrame`. A negative size is taken as zero.
//! - `GnomeActionExecutor` ignores the reply of the `Lock` call, because the
//!   C++ only logs a failure.
//! - `PortalDisplayInfoLoader` takes the stream manager by reference. Its
//!   `get_weak_ptr()` returns a `Weak<()>` that stops upgrading when the
//!   loader is dropped, in place of `base::WeakPtr`. A stream without an
//!   initial rect starts at the origin with an empty size. A width or height
//!   that is negative is taken as zero.
//! - `WebrtcMouseCursorMonitorAdaptor` runs its capture timer as a task of a
//!   `TaskQueue`. A capture that restarts the timer does not repeat the old
//!   timer. The adaptor takes the `TaskQueue` as a parameter, and the caller
//!   runs it.
//! - The webrtc `Mode` has only `ShapeAndPosition`, the one mode that the
//!   adaptor uses.
//! - `GnomeLockStateTracker` takes its D-Bus calls as the trait
//!   `GnomeSessionBus`. `GDBusConnectionRef` implements it, which is the
//!   production path. Its errors are dropped, and the states keep their values.
//! - `PipewireDesktopCapturer` takes a `Weak<RefCell<S>>` to its capture
//!   stream. The stream is borrowed for each call, so a frame callback that
//!   runs inside a stream call and calls the capturer again panics.
//! - The destructor of `PipewireDesktopCapturer` passes a
//!   `NoSharedMemoryFactory` to the stream, where the C++ passes `nullptr`.
//! - `GetLastFrameTraceId` uses `next_perfetto_frame_trace_id()` of
//!   `remoting-codec-s1`, a process-wide counter.
//! - `SingleRequestWithCustomMetadataServer` sets `GCE_METADATA_HOST` in the
//!   process environment, as the C++ test does. It is the only test of this
//!   crate that makes a real `ComputeEngineServiceClient`, and it removes the
//!   variable after the client is made.
//!
//! The files that are ported completely are `fractional_input_filter`,
//! `logging_service`, `logging_frame_consumer`, `gnome_action_executor`,
//! `gnome_lock_state_tracker`, `pipewire_desktop_capturer`,
//! `webrtc_mouse_cursor_monitor_adaptor`, `chromium_port_allocator_factory`,
//! `instance_identity_token_getter_impl` and
//! `corp_message_channel_strategy`. `chromium_socket_factory` is complete
//! except for the documented item above.

pub mod chromium_port_allocator_factory;
pub mod chromium_socket_factory;
pub mod corp_message_channel_strategy;
pub mod fractional_input_filter;
pub mod gnome_action_executor;
pub mod gnome_lock_state_tracker;
pub mod instance_identity_token_getter_impl;
pub mod logging_frame_consumer;
pub mod logging_service;
pub mod pipewire_desktop_capturer;
pub mod portal_display_info_loader;
pub mod webrtc_mouse_cursor_monitor_adaptor;
pub mod webrtc_time;
