// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `WebTransport`: one WebTransport session in the NetworkService. It owns the
//! streams and the Datagram scheduler, and it reports the connection's events
//! to the renderer.
//!
//! The QUIC session, the net client and the Mojo interfaces are traits, and
//! the caller supplies them. The C++ runs posted tasks through the sequence
//! task runner. Here the session queues them, and the caller runs them with
//! `run_posted_task()`, in the order they were queued.
//!
//! The session does not call back into itself. Every callback that the C++
//! would run after a state change is returned or run once the state is
//! consistent.

use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

use chromium_base::time::{Time, TimeDelta, TimeTicks};
use chromium_mojom::bindings::{self, DataPipeConsumer, DataPipeProducer};
use chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint;
use chromium_mojom::services::network::public::mojom::web_transport::{
    WebTransportClient as MojoClient, WebTransportCloseInfo, WebTransportError,
    WebTransportHandshakeClient as MojoHandshakeClient, WebTransportReceiveStreamStats,
    WebTransportSendStreamStats, WebTransportStats, WebTransportStreamPriority,
};

use crate::datagram::{
    to_stream_priority, CreateWritableError, DatagramScheduler, DatagramSession, DatagramStatus,
    Outcome, StreamPriority, WritableId,
};
use crate::quic::{NetWebTransportClient, SessionStats, WebTransportSession};
use crate::stream::Stream;
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;

/// `kMaxFinalReceiveStreamStatsEntries`.
const MAX_FINAL_RECEIVE_STREAM_STATS_ENTRIES: usize = 512;

/// The size of each data pipe that a stream creates. The C++ uses 256 KiB.
const STREAM_DATA_PIPE_CAPACITY: usize = 256 * 1024;

/// `base::TruncateUTF8ToByteSize()` for a close reason.
const MAX_CLOSE_REASON_BYTES: usize = 1024;

/// A callback that completes one Datagram. The scheduler returns it when it is
/// finished, and the caller runs it.
pub type DatagramCallback = Box<dyn FnOnce(bool)>;

/// What `AcceptBidirectionalStream()` receives: the stream ID, the readable
/// pipe for the renderer, and the writable pipe for the renderer.
pub type BidirectionalStreamAcceptance = Box<dyn FnOnce(u32, DataPipeConsumer, DataPipeProducer)>;

/// What `AcceptUnidirectionalStream()` receives: the stream ID and the readable
/// pipe for the renderer.
pub type UnidirectionalStreamAcceptance = Box<dyn FnOnce(u32, DataPipeConsumer)>;

/// A task that the session runs later. The C++ posts these to the current
/// sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PostedTask {
    Receive(u32),
    Send(u32),
    Dispose(u32),
    MaybeSendDatagrams,
    DisposeSession,
}

/// The state that streams need from their session. It is kept apart from the
/// stream table, so that a stream can use it while the table is borrowed.
pub(crate) struct Shared {
    pub(crate) closing: bool,
    pub(crate) torn_down: bool,
    pub(crate) transport: Rc<dyn NetWebTransportClient>,
    pub(crate) client: Option<Rc<dyn MojoClient>>,
    pub(crate) final_receive_stream_stats: FinalStatsCache,
    posted: VecDeque<PostedTask>,
}

impl Shared {
    pub(crate) fn post(&mut self, task: PostedTask) {
        self.posted.push_back(task);
    }

    /// `TakeSendStreamStats()`: reads the final send stats and unregisters the
    /// stream from the connection.
    pub(crate) fn take_send_stream_stats(
        &mut self,
        stream_id: u32,
    ) -> Option<WebTransportSendStreamStats> {
        let stats = self.transport.get_send_stream_stats(stream_id);
        self.transport.unregister_send_stream(stream_id);
        stats
    }

    pub(crate) fn put_final_receive_stream_stats(&mut self, stream_id: u32, bytes_received: u64) {
        self.final_receive_stream_stats
            .put(stream_id, bytes_received);
    }

    /// Each `client_->...` call of a stream. A client that is gone gets no call.
    pub(crate) fn client_on_incoming_stream_closed(
        &self,
        stream_id: u32,
        fin_received: bool,
        bytes_received: u64,
    ) {
        if let Some(client) = &self.client {
            client.on_incoming_stream_closed(stream_id, fin_received, bytes_received);
        }
    }

    pub(crate) fn client_on_outgoing_stream_closed(
        &self,
        stream_id: u32,
        final_stats: Option<WebTransportSendStreamStats>,
    ) {
        if let Some(client) = &self.client {
            client.on_outgoing_stream_closed(stream_id, final_stats);
        }
    }

    pub(crate) fn client_on_outgoing_stream_stats_finalized(
        &self,
        stream_id: u32,
        final_stats: Option<WebTransportSendStreamStats>,
    ) {
        if let Some(client) = &self.client {
            client.on_outgoing_stream_stats_finalized(stream_id, final_stats);
        }
    }

    pub(crate) fn client_on_received_stop_sending(
        &self,
        stream_id: u32,
        error_code: u32,
        final_stats: Option<WebTransportSendStreamStats>,
    ) {
        if let Some(client) = &self.client {
            client.on_received_stop_sending(stream_id, error_code, final_stats);
        }
    }

    pub(crate) fn client_on_received_reset_stream(
        &self,
        stream_id: u32,
        error_code: u32,
        bytes_received: u64,
    ) {
        if let Some(client) = &self.client {
            client.on_received_reset_stream(stream_id, error_code, bytes_received);
        }
    }
}

/// `base::LRUCache<uint32_t, uint64_t>` as the session uses it: `put()` moves
/// the entry to the front and drops the oldest entry past the capacity, and
/// `peek()` does not change the order.
#[derive(Debug)]
pub(crate) struct FinalStatsCache {
    capacity: usize,
    // The most recent entry is first.
    entries: VecDeque<(u32, u64)>,
}

impl FinalStatsCache {
    pub(crate) fn new(capacity: usize) -> Self {
        Self {
            capacity,
            entries: VecDeque::new(),
        }
    }

    pub(crate) fn put(&mut self, key: u32, value: u64) {
        if let Some(index) = self.entries.iter().position(|(k, _)| *k == key) {
            self.entries.remove(index);
        }
        self.entries.push_front((key, value));
        while self.entries.len() > self.capacity {
            self.entries.pop_back();
        }
    }

    pub(crate) fn peek(&self, key: u32) -> Option<u64> {
        self.entries
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, value)| *value)
    }

    pub(crate) fn erase(&mut self, key: u32) {
        if let Some(index) = self.entries.iter().position(|(k, _)| *k == key) {
            self.entries.remove(index);
        }
    }
}

/// `WebTransportClient`'s OnConnectionEstablished() arguments, which the caller
/// passes to the handshake client.
#[derive(Debug, PartialEq, Eq)]
pub struct ConnectionEstablished {
    /// The response headers, without Set-Cookie and Set-Cookie2.
    pub response_headers: Vec<u8>,
    pub selected_application_protocol: Option<String>,
    pub initial_stats: WebTransportStats,
    pub max_datagram_size: Option<u32>,
}

/// `StatsToMojom()`.
pub fn stats_to_mojom(
    stats: SessionStats,
    timestamp: Time,
    expired_pending_datagram_count: u64,
) -> WebTransportStats {
    WebTransportStats {
        timestamp,
        min_rtt: stats.min_rtt,
        smoothed_rtt: stats.smoothed_rtt,
        rtt_variation: stats.rtt_variation,
        estimated_send_rate_bps: stats.estimated_send_rate_bps,
        // base::ClampAdd(): the sum saturates.
        datagrams_expired_outgoing: stats
            .datagrams_expired_outgoing
            .saturating_add(expired_pending_datagram_count),
        datagrams_lost_outgoing: stats.datagrams_lost_outgoing,
    }
}

/// Adapts a QUIC session to the scheduler's `DatagramSession`.
struct SessionAdapter<'a>(&'a dyn WebTransportSession);

impl DatagramSession for SessionAdapter<'_> {
    fn send_or_queue_datagram(&mut self, data: &[u8]) -> DatagramStatus {
        self.0.send_or_queue_datagram(data)
    }
}

/// One WebTransport session.
pub struct WebTransport {
    shared: Shared,
    streams: BTreeMap<u32, Stream>,
    handshake_client: Option<Rc<dyn MojoHandshakeClient>>,
    bidirectional_acceptances: VecDeque<BidirectionalStreamAcceptance>,
    unidirectional_acceptances: VecDeque<UnidirectionalStreamAcceptance>,
    datagrams: DatagramScheduler<DatagramCallback>,
    draining_received: bool,
    // The absolute time at which the expiration timer fires. None when the
    // timer is stopped.
    expiration_deadline: Option<TimeTicks>,
    disposed: bool,
}

impl Drop for WebTransport {
    fn drop(&mut self) {
        // ~WebTransport(): every callback is ignored while the session is
        // destroyed, so the streams do not reset themselves on the way out.
        self.shared.torn_down = true;
    }
}

impl WebTransport {
    /// The constructor. The caller builds `transport` with
    /// `quic::create_parameters()` and the net layer. The session connects it.
    pub fn new(
        transport: Rc<dyn NetWebTransportClient>,
        handshake_client: Rc<dyn MojoHandshakeClient>,
    ) -> Self {
        transport.connect();
        Self {
            shared: Shared {
                closing: false,
                torn_down: false,
                transport,
                client: None,
                final_receive_stream_stats: FinalStatsCache::new(
                    MAX_FINAL_RECEIVE_STREAM_STATS_ENTRIES,
                ),
                posted: VecDeque::new(),
            },
            streams: BTreeMap::new(),
            handshake_client: Some(handshake_client),
            bidirectional_acceptances: VecDeque::new(),
            unidirectional_acceptances: VecDeque::new(),
            datagrams: DatagramScheduler::new(),
            draining_received: false,
            expiration_deadline: None,
            disposed: false,
        }
    }

    /// `RegisterSendStream()`.
    pub fn register_send_stream(&self, stream_id: u32) {
        self.shared.transport.register_send_stream(stream_id);
    }

    /// `torn_down()`.
    pub fn torn_down(&self) -> bool {
        self.shared.torn_down
    }

    /// True once `dispose()` has run. The owner drops the session then.
    pub fn is_disposed(&self) -> bool {
        self.disposed
    }

    /// `HasFinalReceiveStreamStatsForTesting()`.
    pub fn has_final_receive_stream_stats_for_testing(&self, stream_id: u32) -> bool {
        self.shared
            .final_receive_stream_stats
            .peek(stream_id)
            .is_some()
    }

    /// Runs the next posted task. False when none is queued.
    pub fn run_posted_task(&mut self, now: TimeTicks) -> bool {
        let Some(task) = self.shared.posted.pop_front() else {
            return false;
        };
        match task {
            PostedTask::Receive(id) => {
                if let Some(stream) = self.streams.get_mut(&id) {
                    stream.receive(&mut self.shared);
                }
            }
            PostedTask::Send(id) => {
                if let Some(stream) = self.streams.get_mut(&id) {
                    stream.send();
                }
            }
            PostedTask::Dispose(id) => {
                // Stream::Dispose(): erasing the stream runs its destructor.
                if let Some(stream) = self.streams.remove(&id) {
                    stream.drop_stream(&self.shared);
                }
            }
            PostedTask::MaybeSendDatagrams => self.maybe_send_datagrams(now),
            PostedTask::DisposeSession => self.dispose(),
        }
        true
    }

    /// `Dispose()`: the session is about to be deleted. It sends a close frame
    /// when the connection is still up, and then it is marked as disposed. The
    /// owner removes the session from its table and drops it.
    pub fn dispose(&mut self) {
        if !self.shared.torn_down && self.shared.transport.session().is_some() {
            self.shared.transport.close(None);
        }
        self.disposed = true;
    }

    /// The handshake client's pipe disconnected. This is the C++ disconnect
    /// handler, which runs Dispose().
    pub fn handshake_client_disconnected(&mut self) {
        self.dispose();
    }

    /// The renderer's WebTransport pipe disconnected. This is the C++ disconnect
    /// handler of `receiver_`, which runs Dispose().
    pub fn receiver_disconnected(&mut self) {
        self.dispose();
    }

    /// The `WebTransportClientVisitor` side: OnBeforeConnect().
    pub fn on_before_connect(&mut self, server_address: IPEndPoint) {
        if self.shared.torn_down || self.shared.closing {
            return;
        }
        // The server address is not handed to the renderer.
        if let Some(handshake) = &self.handshake_client {
            handshake.on_before_connect(server_address);
        }
    }

    /// OnConnected(). The caller builds the reply to the handshake client from
    /// the result, binds the client pipe, and calls `complete_connection()`.
    /// `response_headers` is the raw header block after
    /// `remove_set_cookie_headers()`.
    pub fn on_connected(
        &mut self,
        response_headers: &[u8],
        now_wall: Time,
    ) -> Option<ConnectionEstablished> {
        if self.shared.torn_down || self.shared.closing {
            return None;
        }
        let session = self.shared.transport.session()?;
        let max_datagram_size = self
            .shared
            .transport
            .get_max_datagram_size()
            .map(|size| u32::try_from(size).unwrap_or(u32::MAX));
        let stats = stats_to_mojom(
            session.get_session_stats(),
            now_wall,
            self.datagrams.expired_pending_datagram_count(),
        );
        Some(ConnectionEstablished {
            response_headers: remove_set_cookie_headers(response_headers),
            selected_application_protocol: session.get_negotiated_subprotocol(),
            initial_stats: stats,
            max_datagram_size,
        })
    }

    /// The end of OnConnected(): the handshake reply has been sent and the
    /// client pipe is bound. The handshake client is released, and a drain
    /// signal that arrived earlier is sent now.
    pub fn complete_connection(&mut self, client: Rc<dyn MojoClient>) {
        self.handshake_client = None;
        self.shared.client = Some(client);
        if self.draining_received {
            if let Some(client) = &self.shared.client {
                client.on_draining();
            }
        }
    }

    /// OnConnectionFailed(): the handshake failed, and the session is torn down.
    pub fn on_connection_failed(&mut self, error: WebTransportError) {
        if self.shared.torn_down || self.shared.closing {
            return;
        }
        if let Some(handshake) = &self.handshake_client {
            handshake.on_handshake_failed(Some(error));
        }
        self.tear_down();
    }

    /// OnClosed(). `final_stats` is None when there is no session.
    pub fn on_closed(&mut self, close_info: Option<WebTransportCloseInfo>, now_wall: Time) {
        if self.shared.torn_down {
            return;
        }
        if self.shared.closing {
            self.shared.closing = false;
        } else {
            let final_stats = self.shared.transport.session().map(|session| {
                stats_to_mojom(
                    session.get_session_stats(),
                    now_wall,
                    self.datagrams.expired_pending_datagram_count(),
                )
            });
            if let Some(client) = &self.shared.client {
                client.on_closed(close_info, final_stats.unwrap_or_default());
            }
        }
        self.tear_down();
    }

    /// OnError(): the connection failed after it was established.
    pub fn on_error(&mut self) {
        if self.shared.torn_down {
            return;
        }
        if self.shared.closing {
            self.shared.closing = false;
        }
        self.tear_down();
    }

    /// OnDraining(): the server asked the session to finish.
    pub fn on_draining(&mut self) {
        if self.shared.torn_down || self.shared.closing || self.draining_received {
            return;
        }
        self.draining_received = true;
        if let Some(client) = &self.shared.client {
            client.on_draining();
        }
    }

    /// OnDatagramReceived().
    pub fn on_datagram_received(&mut self, datagram: &[u8]) {
        if self.shared.torn_down || self.shared.closing {
            return;
        }
        if let Some(client) = &self.shared.client {
            client.on_datagram_received(datagram.to_vec());
        }
    }

    /// OnCanCreateNewOutgoingBidirectionalStream(). The C++ has no body yet.
    pub fn on_can_create_new_outgoing_bidirectional_stream(&mut self) {}

    /// OnCanCreateNewOutgoingUnidirectionalStream(). The C++ has no body yet.
    pub fn on_can_create_new_outgoing_unidirectional_stream(&mut self) {}

    /// OnStreamCanRead(): QUIC has data for stream `id`. The read runs as a
    /// posted task, as the C++ visitor does.
    pub fn on_stream_can_read(&mut self, stream_id: u32) {
        self.shared.post(PostedTask::Receive(stream_id));
    }

    /// OnStreamCanWrite(): QUIC can take more data for stream `id`.
    pub fn on_stream_can_write(&mut self, stream_id: u32) {
        self.shared.post(PostedTask::Send(stream_id));
    }

    /// OnResetStreamReceived() of the stream `id`.
    pub fn on_stream_reset_received(&mut self, stream_id: u32, error_code: u32) {
        if let Some(stream) = self.streams.get_mut(&stream_id) {
            stream.on_reset_stream_received(&mut self.shared, error_code);
        }
    }

    /// OnStopSendingReceived() of the stream `id`.
    pub fn on_stream_stop_sending_received(&mut self, stream_id: u32, error_code: u32) {
        if let Some(stream) = self.streams.get_mut(&stream_id) {
            stream.on_stop_sending_received(&mut self.shared, error_code);
        }
    }

    /// OnWriteSideInDataRecvdState() of the stream `id`.
    pub fn on_stream_write_side_in_data_recvd_state(&mut self, stream_id: u32) {
        if let Some(stream) = self.streams.get_mut(&stream_id) {
            stream.on_write_side_in_data_recvd_state(&mut self.shared);
        }
    }

    /// The QUIC object of stream `id` is destroyed. This is the visitor's
    /// destructor.
    pub fn on_stream_destroyed(&mut self, stream_id: u32) {
        if let Some(stream) = self.streams.get_mut(&stream_id) {
            stream.on_quic_stream_destroyed(&mut self.shared);
        }
    }

    /// `OnIncomingBidirectionalStreamAvailable()`.
    pub fn on_incoming_bidirectional_stream_available(&mut self) {
        if self.shared.torn_down || self.shared.closing {
            return;
        }
        while !self.bidirectional_acceptances.is_empty() {
            let Some(session) = self.shared.transport.session() else {
                return;
            };
            let Some(stream) = session.accept_incoming_bidirectional_stream() else {
                return;
            };
            let Some(acceptance) = self.bidirectional_acceptances.pop_front() else {
                return;
            };
            let (writable_for_outgoing, readable_for_outgoing) =
                bindings::data_pipe(STREAM_DATA_PIPE_CAPACITY);
            let (writable_for_incoming, readable_for_incoming) =
                bindings::data_pipe(STREAM_DATA_PIPE_CAPACITY);
            let id = stream.stream_id();
            let mut stream =
                Stream::new_bidirectional(id, stream, readable_for_outgoing, writable_for_incoming);
            stream.init(&mut self.shared);
            self.streams.insert(id, stream);
            acceptance(id, readable_for_incoming, writable_for_outgoing);
        }
    }

    /// `OnIncomingUnidirectionalStreamAvailable()`.
    pub fn on_incoming_unidirectional_stream_available(&mut self) {
        if self.shared.torn_down || self.shared.closing {
            return;
        }
        while !self.unidirectional_acceptances.is_empty() {
            let Some(session) = self.shared.transport.session() else {
                return;
            };
            let Some(stream) = session.accept_incoming_unidirectional_stream() else {
                return;
            };
            let Some(acceptance) = self.unidirectional_acceptances.pop_front() else {
                return;
            };
            let (writable_for_incoming, readable_for_incoming) =
                bindings::data_pipe(STREAM_DATA_PIPE_CAPACITY);
            let id = stream.stream_id();
            let mut stream = Stream::new_incoming(id, stream, writable_for_incoming);
            stream.init(&mut self.shared);
            self.streams.insert(id, stream);
            acceptance(id, readable_for_incoming);
        }
    }

    /// `SendDatagram()`: the legacy path, which uses the default priority.
    pub fn send_datagram(&mut self, data: &[u8], callback: DatagramCallback, now: TimeTicks) {
        if self.shared.torn_down || self.shared.closing {
            callback(false);
            return;
        }
        match self.datagrams.queue_legacy_datagram(data, callback, now) {
            Ok(outcome) => self.apply(outcome, now),
            Err(callback) => callback(false),
        }
    }

    /// `CreateDatagramWritable()`: creates a writable in the scheduler. The
    /// caller binds the Mojo receiver. On `LimitReached` the caller closes the
    /// new pipe with the rejection reason.
    pub fn create_datagram_writable(
        &mut self,
        priority: &WebTransportStreamPriority,
    ) -> Result<WritableId, CreateWritableError> {
        if self.shared.torn_down || self.shared.closing {
            return Err(CreateWritableError::Closed);
        }
        self.datagrams.create_writable(to_stream_priority(priority))
    }

    /// `WebTransport::DatagramWritable::SendDatagram()`.
    pub fn queue_datagram(
        &mut self,
        writable: WritableId,
        data: &[u8],
        callback: DatagramCallback,
        now: TimeTicks,
    ) {
        match self.datagrams.queue_datagram(writable, data, callback, now) {
            Ok(outcome) => self.apply(outcome, now),
            Err(callback) => callback(false),
        }
    }

    /// `DatagramWritable::SetPriority()`.
    pub fn set_writable_priority(
        &mut self,
        writable: WritableId,
        priority: StreamPriority,
        now: TimeTicks,
    ) {
        if self.shared.torn_down || self.shared.closing {
            return;
        }
        let outcome = self.datagrams.set_priority(writable, priority);
        self.apply(outcome, now);
    }

    /// `OnDatagramWritableDisconnected()`: the renderer closed the writable's
    /// pipe. The caller has already closed the pipe.
    pub fn on_datagram_writable_disconnected(&mut self, writable: WritableId, now: TimeTicks) {
        let outcome = self.datagrams.writable_disconnected(writable);
        self.apply(outcome, now);
    }

    /// `OnDatagramProcessed()`: QUIC reports the result of a Datagram.
    pub fn on_datagram_processed(&mut self, success: bool, now: TimeTicks) {
        if self.shared.torn_down {
            return;
        }
        let outcome = self.datagrams.on_datagram_processed(success);
        self.apply(outcome, now);
    }

    /// `MaybeSendDatagrams()`: the pump. It hands Datagrams to the session.
    pub fn maybe_send_datagrams(&mut self, now: TimeTicks) {
        let session = self.shared.transport.session();
        let mut adapter = session.as_deref().map(SessionAdapter);
        let outcome = self.datagrams.maybe_send_datagrams(adapter.as_mut());
        self.apply(outcome, now);
    }

    /// `ExpirePendingDatagrams()`.
    pub fn expire_pending_datagrams(&mut self, now: TimeTicks) {
        if self.shared.torn_down || self.shared.closing {
            return;
        }
        let min_rtt = self.min_rtt();
        let outcome = self.datagrams.expire(now, min_rtt);
        self.apply(outcome, now);
    }

    /// The expiration timer fires when `now` reaches the deadline. The caller
    /// calls this when the timer is due.
    pub fn on_expiration_timer(&mut self, now: TimeTicks) {
        match self.expiration_deadline {
            Some(deadline) if deadline <= now => {
                self.expiration_deadline = None;
                self.expire_pending_datagrams(now);
            }
            _ => {}
        }
    }

    /// The absolute time at which the expiration timer should fire, or None
    /// when it is stopped.
    pub fn expiration_timer_deadline(&self) -> Option<TimeTicks> {
        self.expiration_deadline
    }

    /// `SetOutgoingDatagramExpirationDuration()`.
    pub fn set_outgoing_datagram_expiration_duration(
        &mut self,
        duration: TimeDelta,
        now: TimeTicks,
    ) {
        if self.shared.torn_down || self.shared.closing {
            return;
        }
        let Some(clamped) = self.datagrams.set_outgoing_expiration_duration(duration) else {
            return;
        };
        if let Some(session) = self.shared.transport.session() {
            session.set_datagram_max_time_in_queue(clamped);
        }
        self.reset_datagram_expiration_timer(now);
    }

    /// `ExpireNextDatagramForTesting()`.
    pub fn expire_next_datagram_for_testing(&mut self, index: usize, now: TimeTicks) {
        let min_rtt = self.min_rtt();
        if let Some(outcome) = self
            .datagrams
            .expire_next_datagram_for_testing(index, now, min_rtt)
        {
            self.apply(outcome, now);
        }
    }

    /// `MovePendingDatagramToInFlightForTesting()`.
    pub fn move_pending_datagram_to_in_flight_for_testing(&mut self, index: usize) {
        self.datagrams
            .move_pending_datagram_to_in_flight_for_testing(index);
    }

    /// `ExportKeyingMaterial()`.
    pub fn export_keying_material(
        &self,
        label: &[u8],
        context: &[u8],
        output_length: u32,
    ) -> Option<Vec<u8>> {
        if self.shared.torn_down || self.shared.closing {
            return None;
        }
        self.shared
            .transport
            .export_keying_material(label, context, output_length)
    }

    /// `CreateStream()`. `writable` is None for a unidirectional stream. The
    /// callback gets `(success, stream_id)`.
    pub fn create_stream(
        &mut self,
        readable: DataPipeConsumer,
        writable: Option<DataPipeProducer>,
        priority: Option<&WebTransportStreamPriority>,
        callback: impl FnOnce(bool, u32),
    ) {
        if self.handshake_client.is_some() {
            callback(false, 0);
            return;
        }
        let Some(session) = self.shared.transport.session() else {
            callback(false, 0);
            return;
        };
        let stream = if let Some(writable) = writable {
            if !session.can_open_next_outgoing_bidirectional_stream() {
                callback(false, 0);
                return;
            }
            let Some(stream) = session.open_outgoing_bidirectional_stream() else {
                callback(false, 0);
                return;
            };
            if let Some(priority) = priority {
                stream.set_priority(to_stream_priority(priority));
            }
            let id = stream.stream_id();
            let mut stream = Stream::new_bidirectional(id, stream, readable, writable);
            stream.init(&mut self.shared);
            (id, stream)
        } else {
            if !session.can_open_next_outgoing_unidirectional_stream() {
                callback(false, 0);
                return;
            }
            let Some(stream) = session.open_outgoing_unidirectional_stream() else {
                callback(false, 0);
                return;
            };
            if let Some(priority) = priority {
                stream.set_priority(to_stream_priority(priority));
            }
            let id = stream.stream_id();
            let mut stream = Stream::new_outgoing(id, stream, readable);
            stream.init(&mut self.shared);
            (id, stream)
        };
        let (id, stream) = stream;
        self.streams.insert(id, stream);
        callback(true, id);
    }

    /// `AcceptBidirectionalStream()`.
    pub fn accept_bidirectional_stream(&mut self, acceptance: BidirectionalStreamAcceptance) {
        self.bidirectional_acceptances.push_back(acceptance);
        self.on_incoming_bidirectional_stream_available();
    }

    /// `AcceptUnidirectionalStream()`.
    pub fn accept_unidirectional_stream(&mut self, acceptance: UnidirectionalStreamAcceptance) {
        self.unidirectional_acceptances.push_back(acceptance);
        self.on_incoming_unidirectional_stream_available();
    }

    /// `SendFin()`.
    pub fn send_fin(&mut self, stream_id: u32) {
        if let Some(stream) = self.streams.get_mut(&stream_id) {
            stream.notify_fin_from_client();
        }
    }

    /// `AbortStream()`. The callback gets the final send stats, or None.
    pub fn abort_stream(
        &mut self,
        stream_id: u32,
        code: u32,
        callback: impl FnOnce(Option<WebTransportSendStreamStats>),
    ) {
        let Some(stream) = self.streams.get_mut(&stream_id) else {
            callback(None);
            return;
        };
        callback(stream.abort(&mut self.shared, code));
    }

    /// `StopSending()`.
    pub fn stop_sending(&mut self, stream_id: u32, code: u32) {
        if let Some(stream) = self.streams.get_mut(&stream_id) {
            stream.stop_sending(&mut self.shared, code);
        }
        // Messages on the WebTransport pipe are ordered, so the saved snapshot
        // is no longer needed once this request arrives.
        self.shared.final_receive_stream_stats.erase(stream_id);
    }

    /// `SetStreamPriority()`.
    pub fn set_stream_priority(&mut self, stream_id: u32, priority: &WebTransportStreamPriority) {
        if let Some(stream) = self.streams.get(&stream_id) {
            stream.set_priority(to_stream_priority(priority));
        }
    }

    /// `GetStats()`. The callback gets None when there is no session.
    pub fn get_stats(&self, now_wall: Time, callback: impl FnOnce(Option<WebTransportStats>)) {
        let session = self.shared.transport.session();
        if self.shared.torn_down {
            callback(None);
            return;
        }
        let Some(session) = session else {
            callback(None);
            return;
        };
        let stats = session.get_session_stats();
        callback(Some(stats_to_mojom(
            stats,
            now_wall,
            self.datagrams.expired_pending_datagram_count(),
        )));
    }

    /// `GetReceiveStreamStats()`.
    pub fn get_receive_stream_stats(
        &self,
        stream_id: u32,
        callback: impl FnOnce(Option<WebTransportReceiveStreamStats>),
    ) {
        if self.shared.torn_down {
            callback(None);
            return;
        }
        // If the pipe closed first, use the saved snapshot. Otherwise, use the
        // stream's count now. Both are the count at the cancellation point.
        if let Some(bytes_received) = self.shared.final_receive_stream_stats.peek(stream_id) {
            callback(Some(WebTransportReceiveStreamStats { bytes_received }));
            return;
        }
        let Some(stream) = self.streams.get(&stream_id) else {
            callback(None);
            return;
        };
        callback(Some(WebTransportReceiveStreamStats {
            bytes_received: stream.bytes_received(),
        }));
    }

    /// `GetSendStreamStats()`. One entry per requested ID, and all None once
    /// the session is torn down.
    pub fn get_send_stream_stats(
        &self,
        stream_ids: &[u32],
        callback: impl FnOnce(Vec<Option<WebTransportSendStreamStats>>),
    ) {
        if self.shared.torn_down {
            callback(vec![None; stream_ids.len()]);
            return;
        }
        let stats = stream_ids
            .iter()
            .map(|&id| self.shared.transport.get_send_stream_stats(id))
            .collect();
        callback(stats);
    }

    /// `Close()`: the renderer asked to close the session.
    pub fn close(&mut self, close_info: Option<WebTransportCloseInfo>) {
        if self.shared.torn_down || self.shared.closing {
            return;
        }
        self.shared.closing = true;
        self.handshake_client = None;
        self.shared.client = None;
        self.clear_datagram_state();
        let close_info = close_info.map(|info| WebTransportCloseInfo {
            code: info.code,
            reason: truncate_utf8_to_byte_size(info.reason, MAX_CLOSE_REASON_BYTES),
        });
        self.shared.transport.close(close_info);
    }

    // NetworkConditionsUpdated() is not ported here. It needs the throttling
    // controller, which no crate has. OnLocalNetworkAccessCheck() is not
    // ported either. It needs the Local Network Access checker and the URL
    // loader observer.

    /// `TearDown()`: the session is over. Its state is dropped, and the
    /// session is disposed on a later task.
    pub fn tear_down(&mut self) {
        self.shared.torn_down = true;
        self.handshake_client = None;
        self.shared.client = None;
        self.clear_datagram_state();
        self.shared.post(PostedTask::DisposeSession);
    }

    /// Runs the completions and the posted pump, in the order the C++ runs them.
    fn apply(&mut self, outcome: Outcome<DatagramCallback>, now: TimeTicks) {
        if outcome.post_pump {
            self.shared.post(PostedTask::MaybeSendDatagrams);
        }
        self.reset_datagram_expiration_timer(now);
        for completion in outcome.completions {
            (completion.callback)(completion.sent);
        }
    }

    fn reset_datagram_expiration_timer(&mut self, now: TimeTicks) {
        let min_rtt = self.min_rtt();
        self.expiration_deadline = self
            .datagrams
            .expiration_timer_delay(now, min_rtt)
            .map(|delay| now + delay);
    }

    fn min_rtt(&self) -> Option<TimeDelta> {
        self.shared
            .transport
            .session()
            .map(|session| session.get_session_stats().min_rtt)
    }

    fn clear_datagram_state(&mut self) {
        self.expiration_deadline = None;
        self.datagrams.clear();
    }
}

/// `base::TruncateUTF8ToByteSize()`: keeps at most `max` bytes, cut at a
/// character boundary.
pub(crate) fn truncate_utf8_to_byte_size(mut text: String, max: usize) -> String {
    if text.len() <= max {
        return text;
    }
    let mut end = max;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    text
}

/// The header deps that the parser of `HttpResponseHeaders` needs. Removing
/// a header does not read any of them, so they are answered with the empty
/// results.
struct NoHeaderDeps;

impl ResponseHeadersDeps for NoHeaderDeps {
    fn time_from_utc_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }

    fn time_from_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }

    fn parse_content_type(
        &self,
        _value: &[u8],
        mime_type: &mut Vec<u8>,
        charset: &mut Vec<u8>,
        had_charset: &mut bool,
    ) {
        mime_type.clear();
        charset.clear();
        *had_charset = false;
    }

    fn cache_control_immutable_enabled(&self) -> bool {
        false
    }

    fn record_enumeration(
        &self,
        _histogram: &str,
        _sample: HttpStatusCode,
        _boundary: HttpStatusCode,
    ) {
    }
}

/// `OnConnected()`'s filter: `MakeRefCounted<HttpResponseHeaders>(raw)`, then
/// `RemoveHeader("Set-Cookie")` and `RemoveHeader("Set-Cookie2")`.
fn remove_set_cookie_headers(raw: &[u8]) -> Vec<u8> {
    let mut headers = HttpResponseHeaders::new(&NoHeaderDeps, raw);
    headers.remove_header(b"Set-Cookie");
    headers.remove_header(b"Set-Cookie2");
    headers.raw_headers().to_vec()
}
