// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the files of Chromium that this slice covers.
//!
//! ## State
//!
//! This crate has not been accepted, because `webrtc_connection_to_host` is
//! not ported, and most files have not been compared with the C++.
//!
//! ## Files ported
//!
//! - `sql/sql_memory_dump_provider.{h,cc}`: [`sql_memory_dump_provider`], with
//!   `GetInstance` as [`sql_memory_dump_provider::get_instance`].
//! - `remoting/client/cli/logging_audio_stream_consumer.{h,cc}`:
//!   [`logging_audio_stream_consumer`].
//! - `remoting/protocol/client_event_dispatcher.{h,cc}`:
//!   [`client_event_dispatcher`].
//! - `remoting/protocol/host_event_dispatcher.{h,cc}`: [`host_event_dispatcher`].
//! - `remoting/protocol/ice_config_fetcher_cloud.{h,cc}`:
//!   [`ice_config_fetcher_cloud`].
//! - `remoting/protocol/stream_packet_socket.{h,cc}`: [`stream_packet_socket`].
//!   The `webrtc::AsyncPacketSocket` interface is the trait
//!   [`stream_packet_socket::AsyncPacketSocket`] of this crate.
//! - `remoting/protocol/webrtc_video_renderer_adapter.{h,cc}`:
//!   [`webrtc_video_renderer_adapter`].
//! - `remoting/signaling/ftl_message_channel_strategy.{h,cc}`:
//!   [`ftl_message_channel_strategy`].
//!
//! ## Not ported
//!
//! - `remoting/protocol/webrtc_connection_to_host.{h,cc}`: not in this crate
//!   yet. Its constructor needs an environment for `WebrtcTransport::new` (the
//!   WebRTC library and the primitives), which `ConnectionToHost::connect` does
//!   not take. `Session::set_transport` takes a `Weak<RefCell<Transport>>`, and
//!   the stub setters of `ClientControlDispatcher` take `Rc`, where the
//!   `ConnectionToHost` trait passes `Weak`. The audio adapter is
//!   `WebrtcAudioSinkAdapter` of `chromeos-ash-s31`.
//!
//! ## Tests not ported
//!
//! - `sql/sql_memory_dump_provider_unittest.cc` `OnMemoryDump`: ported with the
//!   fake [`sql_memory_dump_provider::SqliteStatus`] in place of the real
//!   SQLite database that the C++ test opens.
//! - `remoting/protocol/stream_packet_socket_unittest.cc`: all 27 `TEST_F`
//!   cases are ported in `stream_packet_socket/tests.rs`, with a fake
//!   `StreamSocket` in place of the gmock mock. The C++ `ReadyToSendCounter`
//!   checks run as in a non-component build. The C++ test
//!   `ReadCallbackDestroyingSocketStopsProcessing` destroys the socket inside
//!   its own callback. A Rust caller cannot drop the handle that a notification
//!   runs under, so the Rust test closes the socket there instead, and checks
//!   that processing stops and no further packet is delivered.
//! - `remoting/protocol/webrtc_video_renderer_adapter_unittest.cc`: all 7
//!   `TEST_F` cases are ported in `webrtc_video_renderer_adapter/tests.rs`.
//!   The fixture's `FakeVideoRenderer` and `ScopedParallelConversionCpuCapForTesting`
//!   are written for the tests or taken from `remoting-codec-s1`. The expected
//!   values come from the test's own `Libyuv`, not from libyuv.
//! - `remoting/signaling/ftl_message_channel_strategy_unittest.cc`: 11
//!   `TEST_F` cases are not ported: `TestStartReceivingMessages_StoppedImmediately`,
//!   `TestStartReceivingMessages_NotAuthenticated`,
//!   `TestStartReceivingMessages_StreamStarted`,
//!   `TestStartReceivingMessages_RecoverableStreamError`,
//!   `TestStartReceivingMessages_MultipleCalls`, `StreamsTwoMessages`,
//!   `ReceivedOnePong_OnSignalingActiveTwice`, `NoPongWithinTimeout_ResetsStream`,
//!   `ServerClosesStream_ResetsStream`, `TimeoutIncreasesToMaximum`, and
//!   `StartStreamFailsWithUnRecoverableErrorAndRetry_TimeoutApplied`. They drive
//!   `MessageChannel`, the reconnect state machine. `message_channel.cc` is
//!   partly ported in `remoting-signaling-4`, and no Rust type `MessageChannel`
//!   exists yet, so the tests cannot run the strategy through it. The 7 `#[test]`
//!   cases of `ftl_message_channel_strategy.rs` test the strategy alone, and
//!   they are not these 11 tests.
//!
//! ## Differences from the C++
//!
//! - `stream_packet_socket`: the socket is a handle to shared state, and its
//!   notifications go to one [`stream_packet_socket::AsyncPacketSocketListener`].
//!   The C++ signals are many. The notifications run after the call that
//!   produced them, outside any borrow of the state.
//! - `stream_packet_socket`: `GetLocalAddress` and `GetRemoteAddress` return
//!   `None` where the C++ returns an empty address. The sent-packet and the
//!   received-packet notifications carry a send time and an arrival time of 0,
//!   where the C++ reads the clock. The socket is not bound to a sequence: it
//!   runs on the thread that calls it. The close notification is posted to the
//!   `TaskQueue` that `StreamPacketSocket::new` takes.
//! - `stream_packet_socket`: the `errno` values are the Linux values. The
//!   WebRTC option values and the TLS and STUN option bits come from the trait
//!   [`stream_packet_socket::PacketSocketOptionValues`].
//! - `stream_packet_socket`: the read buffer is a `Vec`, and each read fills a
//!   fresh `FillOnceIOBuffer` sized to the room left in it, which is the same
//!   sequence of read sizes as the C++ growable buffer.
//! - `webrtc_video_renderer_adapter`: the adapter is an `Rc` that the track
//!   holds a `Weak` to, and the renderer is a `Weak<RefCell<R>>`, where the C++
//!   holds raw pointers. A frame is dropped when the renderer is gone.
//! - `webrtc_video_renderer_adapter`: the constructor takes the `TaskQueue` of
//!   the adapter and the [`Libyuv`](remoting_codec_s1::libyuv::Libyuv) that the
//!   conversion uses, since there is no thread-pool or libyuv crate in the tree.
//!   Each adapter has one worker thread, which runs its conversions in order
//!   as the C++ sequenced task runner does. The results return to the queue of
//!   the adapter through a `RemotePoster`.
//! - `webrtc_video_renderer_adapter`: `on_frame` posts to the queue of the
//!   adapter, so it must run on that queue's thread. The C++ `OnFrame` may run
//!   on the WebRTC thread.
//! - `webrtc_video_renderer_adapter`: the frame that the renderer draws is a
//!   wrapper that reports the whole frame as updated. The trait `DesktopFrame`
//!   of `remoting-codec-s1` has no mutable updated region.
//! - `webrtc_video_renderer_adapter`: tracing is not ported, so the trace flow
//!   ids are computed (`make_trace_flow_id`) but nothing is traced.
//! - `webrtc_video_renderer_adapter`: a failed `CHECK` on the worker thread ends
//!   that thread, not the process, and the frames after it are not converted.
//! - `webrtc_video_renderer_adapter`: `ScopedParallelConversionCpuCapForTesting`
//!   is thread-local, so the worker does not see the cap that a test sets.
//! - `webrtc_video_renderer_adapter`: `SetVideoStatsChannel` opens the new
//!   statistics channel before it stores the dispatcher, where the C++ stores
//!   it first.
//! - `LOG(ERROR)`, `LOG(WARNING)` and `CLIENT_LOG` write to standard error.
//!   `VLOG` messages are not written. The host dispatcher takes its warning log
//!   as a closure, so its tests can read the warnings.
//! - `base::TimeTicks::Now()` and `base::Time::Now()` are
//!   [`system_clock::SystemClock`]. Its ticks count from the first read in the
//!   process, not from boot. Dispatchers and the fetcher take a
//!   `chromium_base::time::Clock`, so that tests can move time.
//! - `sqlite3_status64` is the trait [`sql_memory_dump_provider::SqliteStatus`].
//!   `SqlMemoryDumpProvider::GetInstance` is
//!   [`sql_memory_dump_provider::get_instance`], which keeps one provider per
//!   thread, not one for the process: the first call on a thread takes the
//!   SQLite library that it is given.
//! - The ICE fetcher calls the cloud service through the trait
//!   [`ice_config_fetcher_cloud::GenerateIceConfigService`]. Its tests use a fake
//!   service, so the HTTP request itself is not exercised. A response without a
//!   body, and a max bitrate that does not fit in an `int`, give the error
//!   result. The C++ reads the response without a check, and stops the process
//!   for the bitrate.
//! - The ICE fetcher's callbacks do not run after the fetcher is dropped, as
//!   the C++ weak pointers do. A token getter that is already gone gives the
//!   error result.
//! - The FTL strategy's `create_channel` panics when `initialize` has not been
//!   called, where the C++ runs a null callback, which is a failed CHECK. Its
//!   `on_channel_active` callback does nothing when it is not set, where the C++
//!   runs a null callback.
//! - The host dispatcher keeps the input stub as a `Weak`. Messages received
//!   after the stub is dropped are dropped, as they are when no stub is set.

pub mod client_event_dispatcher;
pub mod ftl_message_channel_strategy;
pub mod host_event_dispatcher;
pub mod ice_config_fetcher_cloud;
pub mod logging_audio_stream_consumer;
pub mod sql_memory_dump_provider;
pub mod stream_packet_socket;
pub mod system_clock;
pub mod webrtc_video_renderer_adapter;

#[cfg(test)]
mod test_support;
