// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the files of Chromium that this slice covers.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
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
//! - `remoting/protocol/webrtc_connection_to_host.{h,cc}`:
//!   [`webrtc_connection_to_host`]. The WebRTC transport is the trait
//!   [`webrtc_connection_to_host::WebrtcTransportHandle`], which
//!   `WebrtcTransport` of `remoting-protocol-s5` implements.
//! - `remoting/signaling/ftl_message_channel_strategy.{h,cc}`:
//!   [`ftl_message_channel_strategy`].
//! - `remoting/signaling/message_channel.{h,cc}`: [`message_channel`]. The
//!   channel uses the backoff of `net::BackoffEntry` with the policy of
//!   `FtlServicesContext::GetBackoffPolicy()`, and the timers of
//!   `chromium_base::task::TaskQueue`.
//!
//! ## Not ported
//!
//! No function that a C++ file of this crate defines is left out. The
//! `OnFrameRendered()` method of `webrtc_connection_to_host` is only declared
//! in the header, and is not ported (see Differences).
//!
//! ## Tests not ported
//!
//! - `remoting/protocol/webrtc_connection_to_host.cc` has no unit test in the C++
//!   tree. The tests in `webrtc_connection_to_host/tests.rs` are written for
//!   its states, its two channels, a failed channel, the media streams and the
//!   session, with a fake transport and a fake session.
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
//!   that processing stops and that the second complete packet of the read is
//!   not delivered. The C++ final check `EXPECT_EQ(socket_, nullptr)` is not
//!   ported, since the Rust socket is not destroyed there.
//! - `remoting/protocol/webrtc_video_renderer_adapter_unittest.cc`: all 7
//!   `TEST_F` cases are ported in `webrtc_video_renderer_adapter/tests.rs`.
//!   The fixture's `FakeVideoRenderer` is written for the tests, and the cap of
//!   the parallel conversion is `ScopedParallelConversionCpuCapForTesting` of
//!   `remoting-codec-s1`, applied on the worker thread through the adapter's
//!   `set_parallel_cpu_cap_for_testing`. The expected values come from the
//!   test's own `Libyuv`, not from libyuv.
//! - `remoting/signaling/ftl_message_channel_strategy_unittest.cc`: all 11
//!   `TEST_F` cases are ported in `ftl_message_channel_strategy/channel_tests.rs`,
//!   with the [`message_channel`] of this crate. The stream opener is a fake
//!   that posts each open to the mock-time queue, as the C++ `StartStream`
//!   does. The 7 other `#[test]` cases of `ftl_message_channel_strategy.rs`
//!   test the strategy alone.
//!
//! ## Differences from the C++
//!
//! - `MessageChannel` shares its state through `Rc`, and its timers are tasks
//!   of the `TaskQueue`. A strategy must not run a callback from inside
//!   `create_channel()`, because the channel borrows the strategy while it
//!   runs.
//! - `webrtc_connection_to_host`: `OnFrameRendered()` is declared in the header
//!   and has no definition in the `.cc`, so it is not ported.
//! - `webrtc_connection_to_host`: the constructor takes the WebRTC library, the
//!   primitives, the `TaskQueue`, the `Libyuv` and the `disable-authentication`
//!   switch, since the C++ takes them from globals. Each `connect()` builds the
//!   `WebrtcTransportEnvironment` from them. The C++ `ThreadWrapper::current()`
//!   is not needed.
//! - `webrtc_connection_to_host`: the stubs and the renderer are held as
//!   `Weak`, as the trait `ConnectionToHost` gives them. The control channel
//!   gets a stub that forwards to the one it was given at its creation, as the
//!   C++ raw pointer does.
//! - `webrtc_connection_to_host`: `host_stub()` is a stub that does nothing
//!   until the control channel exists. The C++ returns a null pointer then.
//! - `webrtc_connection_to_host`: `Disconnect()` with no session does nothing.
//!   While the session closes, the session is taken out of the connection, so
//!   a `Failed` state change reports the error that `Disconnect()` was given.
//! - `webrtc_connection_to_host`: when the transport gives no outgoing channel,
//!   the event dispatcher is not started. The C++ passes the null pipe on.
//! - `webrtc_connection_to_host`: `error_` is not stored. Only the callback
//!   reads the error, and it is given with the state.
//! - `webrtc_connection_to_host`: `SetVideoDecoderFactoryForTesting` panics if a
//!   transport exists, as the C++ `CHECK` does.
//! - `webrtc_connection_to_host`: `LOG(WARNING)` and `LOG(ERROR)` write to
//!   standard error, as elsewhere in this crate.
//!
//! - `stream_packet_socket`: the socket is a handle to shared state, and its
//!   notifications go to one [`stream_packet_socket::AsyncPacketSocketListener`].
//!   The C++ signals are many. The notifications run after the call that
//!   produced them, outside any borrow of the state.
//! - `stream_packet_socket`: `GetLocalAddress` and `GetRemoteAddress` return
//!   `None` where the C++ returns an empty address. The sent-packet and the
//!   received-packet notifications carry the time of the process clock
//!   ([`system_clock::SystemClock`]) in milliseconds and microseconds, where
//!   the C++ reads `webrtc::TimeMillis()` and `webrtc::TimeMicros()`. The
//!   socket is not bound to a sequence: it runs on the thread that calls it.
//!   The close notification is posted to the `TaskQueue` that
//!   `StreamPacketSocket::new` takes.
//! - `stream_packet_socket`: `init_client_tcp` returns false for an address
//!   that is neither IPv4 nor IPv6, as `webrtc::SocketAddressToIPEndPoint`
//!   does. `send()` tells whether its own packet is unsent from the state of
//!   that packet, so a packet that is written before a later close is counted
//!   as sent.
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
//! - `webrtc_video_renderer_adapter`: the C++ null check of
//!   `GetFrameStatsConsumer()` is not in the Rust. The trait
//!   `VideoRenderer::get_frame_stats_consumer` of `remoting-protocol-s2` returns
//!   a consumer, so a renderer without one returns a consumer that does nothing.
//! - `webrtc_video_renderer_adapter`: the `done` callback of `DrawFrame()` posts
//!   `FrameRendered()` to the queue of the adapter, instead of running it inside
//!   the consumer's call. The renderer is borrowed during that call.
//! - `webrtc_video_renderer_adapter`: a failed `CHECK` on the worker thread ends
//!   that thread, not the process, and the frames after it are not converted.
//! - `webrtc_video_renderer_adapter`: the C++ global cap of the parallel
//!   conversion is not set on the test thread. Each adapter has its own cap
//!   (`set_parallel_cpu_cap_for_testing`, 0 for none), which the worker thread
//!   applies to each conversion with `ScopedParallelConversionCpuCapForTesting`,
//!   since the codec keeps the cap per thread.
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
//!   result.
//! - The ICE fetcher's callbacks do not run after the fetcher is dropped, as
//!   the C++ weak pointers do. A token getter that is already gone gives the
//!   error result.
//! - The FTL strategy's `create_channel` panics when `initialize` has not been
//!   called. Its `on_channel_active` callback does nothing when it is not set.
//! - The host dispatcher keeps the input stub as a `Weak`. Messages received
//!   after the stub is dropped are dropped, as they are when no stub is set.

pub mod client_event_dispatcher;
pub mod ftl_message_channel_strategy;
pub mod host_event_dispatcher;
pub mod ice_config_fetcher_cloud;
pub mod logging_audio_stream_consumer;
pub mod message_channel;
pub mod sql_memory_dump_provider;
pub mod stream_packet_socket;
pub mod system_clock;
pub mod webrtc_connection_to_host;
pub mod webrtc_video_renderer_adapter;

#[cfg(test)]
mod test_support;
