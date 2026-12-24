// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Partial port of Chromium's `services/network/web_transport.cc` and
//! `services/network/web_transport.h`, the NetworkService side of WebTransport.
//!
//! Only the Datagram scheduler is ported, in `datagram`. It holds the queue
//! limits, the choice of the next writable to send, the round-robin between
//! send groups, the expiry of queued Datagrams, and the rules for a writable
//! that goes away. It has no Mojo, QUIC or network code of its own. The caller
//! supplies the QUIC session when it runs a pump, and runs the callbacks that
//! the scheduler returns.
//!
//! ## Not ported
//!
//! - `WebTransport` itself, including connection setup, the handshake, the
//!   stream table, stream stats and close handling. Each of these works
//!   directly with Mojo pipes (`mojo::Receiver`, `mojo::Remote`, data pipes)
//!   and with QUICHE (`webtransport::Session`, `quic::WebTransportStream`).
//!   Porting them needs those layers first.
//! - `WebTransport::Stream` (bidirectional and unidirectional streams, the
//!   data-pipe pumping, FIN and reset handling). It is tied to Mojo data pipes
//!   and QUICHE stream visitors.
//! - `CreateParameters()` and the congestion-control mapping. They build
//!   `net::WebTransportParameters` for the net layer.
//! - Filtering of response headers in `OnConnected()`. It uses
//!   `net::HttpResponseHeaders`.
//! - `final_receive_stream_stats_` (the bounded LRU of final receive stats).
//!   It is only read and written by stream code, which is not ported.
//! - `OnLocalNetworkAccessCheck()`. It uses the Local Network Access checker
//!   and the URL loader observer.
//! - `ExportKeyingMaterial()`, which needs the net layer.
//! - The Mojo disconnect reason sent to a renderer when a writable is refused
//!   or the session closes. The scheduler reports the cause, and the caller
//!   closes the pipe with the reason.
//! - The re-entrant `OnDatagramProcessed()` call that QUICHE can make from
//!   inside `SendOrQueueDatagram()`. See "Differences" below.
//!
//! ## Tests not ported
//!
//! The `WebTransportTest` tests use a real QUIC connection and Mojo pipes, so
//! they are not ported. The following scheduler tests are ported in
//! `datagram`, with the same inputs and expected values, against a fake
//! session:
//!
//! - `SendDatagramsInPriorityOrder`
//! - `SendDatagramsRoundRobin`
//! - `ReprioritizeQueuedDatagramWritable`
//! - `ReassignQueuedDatagramWritableToSendGroup`
//! - `DatagramWritableExpirationUpdatesStats`
//! - `DatagramWritableQueueLimit`
//! - `DatagramWritableByteLimit`
//! - `DisconnectedDatagramWritableResumesBlockedPump`
//! - `BlockedWritableDoesNotSpinExpirationTimer`
//! - `DatagramWritableLimitClosesExcessWritables`, for the limit only
//! - `SessionCloseClosesDatagramWritables`, for the state only
//!
//! That is 11 of the 12 C++ scheduler tests. `SendDatagram` is the twelfth,
//! and it is not ported. The test `disconnected_in_flight_datagram_writable_preserves_callback_order`
//! in `datagram` has no C++ test of that name. It checks the callback order of
//! an in-flight Datagram, and it is an addition, not a port.
//!
//! The rest are not ported, including `SendDatagram`,
//! `SendToolargeDatagram`, `ExportKeyingMaterial*`, the LNA tests, the
//! stream tests, the stats tests, the header tests and the custom
//! certificate tests. `DISABLED_EchoOnBidirectionalStream` is not ported
//! either.
//!
//! Tests in `datagram` also cover the default expiration rule and the
//! clamping of the renderer's expiration duration. Neither has a C++ test
//! here; both are derived from the C++ code.
//!
//! ## Differences from the C++
//!
//! - Callbacks are never run inside the scheduler. Each call returns the
//!   callbacks that are finished, with the value to run them with, and the
//!   caller runs them. That removes the re-entrancy guards of the C++.
//! - `SendOrQueueDatagram()` returns its result. QUICHE can instead call
//!   `OnDatagramProcessed()` synchronously from inside that call. Here, the
//!   same result is given as the return value, and the blocked case is kept.
//! - The posting of the pump task and the expiration timer are the caller's
//!   job. The scheduler reports whether to post, and the delay for the timer.
//! - The C++ `CHECK` calls on queue accounting are not panics here. The
//!   counts use saturating arithmetic. The caller only controls the data, and
//!   the invariants hold on every path that reaches them.
//! - The send-in-progress flag is not kept. It only guarded the re-entrant
//!   callback that this port does not have.
//! - Send groups and send orders are `u64` and `i64`. The mojom uses
//!   `uint32?` for the group and `int64` for the order. The group is widened
//!   to `u64` to match QUICHE's `webtransport::StreamPriority`, and a missing
//!   group becomes `0`, as in the C++.
//! - C++ `base::TimeDelta::Max() / 2` is written as `i64::MAX / 2`
//!   microseconds.

pub mod datagram;
