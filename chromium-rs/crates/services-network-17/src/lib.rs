// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Partial port of Chromium's `services/network/web_transport.cc` and
//! `services/network/web_transport.h`, the NetworkService side of WebTransport.
//!
//! - `datagram`: the Datagram scheduler. It holds the queue limits, the choice
//!   of the next writable to send, the round-robin between send groups, the
//!   expiry of queued Datagrams, and the rules for a writable that goes away.
//! - `quic`: the QUICHE and net-layer parts that the session calls, as traits
//!   (`WebTransportSession`, `WebTransportStream`, `NetWebTransportClient`)
//!   and plain types. The caller supplies the QUIC connection.
//! - `stream`: `WebTransport::Stream`, which moves bytes between a QUIC stream
//!   and the Mojo data pipes.
//! - `session`: `WebTransport` itself: the stream table, the handshake and
//!   close state, the Datagram glue, and the statistics.
//!
//! ## State
//!
//! This crate has not been accepted, because most of the WebTransport class is
//! not ported.
//!
//! ## Not ported
//!
//! - `WebTransport::NetworkConditionsUpdated()`. It needs the throttling
//!   controller, which no crate has.
//! - `WebTransport::OnLocalNetworkAccessCheck()`. It needs the Local Network
//!   Access checker and the URL loader observer.
//! - `ToTimeDelta()`. It converts `absl::Duration`, which no crate has. The
//!   QUIC adapter that the caller writes reports a `TimeDelta` already.
//! - The Mojo bindings. The renderer's `WebTransport` receiver, the
//!   `DatagramWritable` receivers, the handshake and client remotes, and their
//!   disconnect handlers are the caller's. Where the C++ binds or resets a
//!   pipe, the Rust method takes the same call from the caller: see
//!   `WebTransport::on_connected()`, `complete_connection()`,
//!   `create_datagram_writable()`, `receiver_disconnected()` and
//!   `handshake_client_disconnected()`.
//! - `DatagramWritable`'s Mojo methods (`SendDatagram`, `SetPriority`,
//!   `Close`) and the `DatagramWritable` constructors that bind a receiver.
//!   The session has the logic they call: `queue_datagram`,
//!   `set_writable_priority` and `on_datagram_writable_disconnected`.
//! - Mojo watchers (`mojo::SimpleWatcher`). `Stream::OnReadable()` and
//!   `Stream::OnWritable()` have no equivalent here, because the session runs
//!   `send()` and `receive()` as posted tasks instead.
//! - The `StreamVisitor` object. QUIC calls the session's `on_stream_*`
//!   methods instead.
//!
//! ## Tests not ported
//!
//! The `WebTransportTest` cases run a real QUIC connection and Mojo pipes. None
//! of them is ported. These are the C++ test names that are not ported:
//! `ConnectSuccessfully`, `OfflineNetworkConditionsRejectNewConnection`,
//! `OfflineNetworkConditionsFailPendingHandshake`,
//! `OfflineNetworkConditionsFailEstablishedConnection`,
//! `OfflineNetworkConditionsKeepOtherProfileConnection`,
//! `OfflineNetworkConditionsKeepNonMatchingConnection`,
//! `ConnectWithCustomProtocol`, `ConnectHandles404`, `ConnectToBannedPort`,
//! `ConnectLNAPermissionDenied`, `ConnectLNAPermissionGranted`, `SendDatagram`,
//! `ExportKeyingMaterial`, `ExportKeyingMaterialRejectsInvalidParameters`,
//! `SendToolargeDatagram`, `EchoOnUnidirectionalStreams`,
//! `SendStreamStatsUnavailableAfterLocalAbort`,
//! `StopSendingDeliversFinalSendStreamStats`, `SetStreamPriority`,
//! `SessionDraining`, `CreateBidirectionalStreamAfterHttp3GoAway`,
//! `PendingDrainingDispatchOnConnection`, `DeleteClientWithStreamsOpen`,
//! `DISABLED_EchoOnBidirectionalStream`, `Stats`, `ReceiveStreamStats`,
//! `ReceiveStreamStatsAfterDataPipeClosed`, `DisposeWithNullSession`,
//! `TabCloseCleanShutdown`, `ExplicitConnectionClose`,
//! `AllowsBenignAdditionalHeader`, `StripsSetCookieResponseHeader`,
//! `StripsSetCookie2ResponseHeader`, `AllowsBenignResponseHeader`,
//! `WithValidFingerprint`, `WithInvalidFingerprint` and
//! `DisconnectedInFlightDatagramWritablePreservesCallbackOrder`.
//!
//! The scheduler tests of the C++ fixture are ported in `datagram`, with the
//! same inputs and expected values, against a fake session. They are
//! `SendDatagramsInPriorityOrder`, `SendDatagramsRoundRobin`,
//! `ReprioritizeQueuedDatagramWritable`, `ReassignQueuedDatagramWritableToSendGroup`,
//! `DatagramWritableExpirationUpdatesStats`, `DatagramWritableQueueLimit`,
//! `DatagramWritableByteLimit`, `DisconnectedDatagramWritableResumesBlockedPump`,
//! `BlockedWritableDoesNotSpinExpirationTimer`, `DatagramWritableLimitClosesExcessWritables`
//! (for the limit only) and `SessionCloseClosesDatagramWritables` (for the state
//! only). The Rust test `disconnected_in_flight_datagram_writable_preserves_callback_order`
//! in `datagram` checks the same callback order as the C++ test
//! `DisconnectedInFlightDatagramWritablePreservesCallbackOrder`, against the
//! scheduler, not against a connection. The scheduler tests use the scheduler
//! directly, not the Mojo pipes.
//!
//! `session_tests` has the same kind of tests against fake QUIC and Mojo
//! objects. They were written from the C++ code and have no C++ test of the
//! same name, except where listed: `constructor_connects_the_transport`,
//! `outgoing_stream_forwards_pipe_data_and_fin`,
//! `incoming_stream_forwards_bytes_and_fin_to_the_pipe`,
//! `closed_pipe_keeps_the_final_receive_count`, `close_truncates_the_reason_and_is_not_repeated`,
//! `tear_down_posts_dispose_and_skips_the_close`, `send_datagram_completes_after_the_pump`,
//! `send_datagram_after_close_fails_at_once`, `stats_add_the_expired_count_saturating`,
//! `stats_are_reported_through_get_stats`, `truncate_keeps_whole_characters`,
//! `final_stats_cache_evicts_the_oldest_entry`, `create_parameters_maps_the_request`
//! and `set_stream_priority_reaches_the_quic_stream`.
//!
//! ## Differences from the C++
//!
//! - Callbacks are never run inside the scheduler or the session. The
//!   scheduler returns the finished callbacks, and the session runs them after
//!   its state is consistent. Posted tasks (`PostedTask`) are queued and run by
//!   `WebTransport::run_posted_task()`, in order.
//! - The data pipes have no two-phase read or write. A stream reads a chunk of
//!   at most 64 KiB into a buffer, and keeps the bytes until the other side
//!   accepts them. The bytes are never lost. The byte counts are the same as in
//!   the C++.
//! - `TimeTicks::Now()` and `base::Time::Now()` are parameters (`now`,
//!   `now_wall`) of the methods that read them.
//! - The CHECKs on a missing QUIC session in `create_stream()`,
//!   `on_incoming_bidirectional_stream_available()` and
//!   `on_incoming_unidirectional_stream_available()` do not crash. The request
//!   is refused, or the loop stops. Callers only reach these with a session.
//! - `on_closed()` passes default stats when there is no session. The
//!   generated Rust signature of `WebTransportClient::OnClosed` has no nullable
//!   `final_stats`.
//! - `OnConnected()` filters `Set-Cookie` and `Set-Cookie2` with
//!   `net_http_s1::HttpResponseHeaders`. The header parser's time and
//!   Content-Type helpers answer with empty results, since removing a header
//!   does not use them.
//! - `~WebTransport()` sets `torn_down` first, as the C++ does. Streams are
//!   then dropped without a reset.
//! - The stream-visitor destructor, the stream `Dispose()` and the expiration
//!   timer are the session's `on_stream_destroyed()`, `run_posted_task()` and
//!   `on_expiration_timer()`.
//! - The send-in-progress and processed-during-send flags of the C++ are not
//!   kept. QUICHE is not re-entrant here: the session returns the result of
//!   `send_or_queue_datagram()` to the scheduler, and an `on_datagram_processed()`
//!   call from inside it is not expected.
//! - Send groups and send orders are `u64` and `i64`. The mojom uses `uint32?`
//!   for the group and `int64` for the order. A missing group becomes `0`, as in
//!   the C++.
//! - C++ `base::TimeDelta::Max() / 2` is written as `i64::MAX / 2` microseconds.

pub mod datagram;
pub mod quic;
pub mod session;
#[cfg(test)]
mod session_tests;
mod stream;
