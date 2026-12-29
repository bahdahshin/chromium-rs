// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the session and its streams, against fake QUIC and Mojo objects.
//! The C++ `WebTransportTest` cases run a real QUIC connection, so they are
//! not ported. These tests cover the same logic one step at a time.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::time::{Time, TimeDelta, TimeTicks};
use chromium_mojom::bindings::{self, DataPipeConsumer};
use chromium_mojom::services::network::public::mojom::http_request_headers::HttpRequestHeaderKeyValuePair;
use chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint;
use chromium_mojom::services::network::public::mojom::web_transport::{
    WebTransportCertificateFingerprint, WebTransportClient as MojoClient, WebTransportCloseInfo,
    WebTransportCongestionControl, WebTransportError,
    WebTransportHandshakeClient as MojoHandshakeClient, WebTransportSendStreamStats,
    WebTransportStats, WebTransportStreamPriority,
};

use crate::datagram::{DatagramStatus, StreamPriority};
use crate::quic::{
    create_parameters, CongestionControlHint, NetWebTransportClient, ReadResult, SessionStats,
    WebTransportSession, WebTransportStream,
};
use crate::session::{stats_to_mojom, truncate_utf8_to_byte_size, FinalStatsCache, WebTransport};

/// A QUIC stream whose state the test sets and reads.
struct FakeStream {
    id: u32,
    incoming: RefCell<VecDeque<u8>>,
    incoming_fin: Cell<bool>,
    can_write: Cell<bool>,
    written: RefCell<Vec<u8>>,
    fin_sent: Cell<bool>,
    reset_code: Cell<Option<u32>>,
    stop_sending_code: Cell<Option<u32>>,
    priority: Cell<Option<StreamPriority>>,
}

impl FakeStream {
    fn new(id: u32) -> Rc<Self> {
        Rc::new(Self {
            id,
            incoming: RefCell::new(VecDeque::new()),
            incoming_fin: Cell::new(false),
            can_write: Cell::new(true),
            written: RefCell::new(Vec::new()),
            fin_sent: Cell::new(false),
            reset_code: Cell::new(None),
            stop_sending_code: Cell::new(None),
            priority: Cell::new(None),
        })
    }
}

impl WebTransportStream for FakeStream {
    fn stream_id(&self) -> u32 {
        self.id
    }

    fn can_write(&self) -> bool {
        self.can_write.get()
    }

    fn write(&self, data: &[u8]) -> bool {
        if !self.can_write.get() {
            return false;
        }
        self.written.borrow_mut().extend_from_slice(data);
        true
    }

    fn send_fin(&self) -> bool {
        self.fin_sent.set(true);
        true
    }

    fn readable_bytes(&self) -> usize {
        self.incoming.borrow().len()
    }

    fn read(&self, buffer: &mut [u8]) -> ReadResult {
        let mut incoming = self.incoming.borrow_mut();
        let bytes_read = buffer.len().min(incoming.len());
        for slot in buffer.iter_mut().take(bytes_read) {
            *slot = incoming.pop_front().unwrap_or(0);
        }
        ReadResult {
            bytes_read,
            fin: incoming.is_empty() && self.incoming_fin.get(),
        }
    }

    fn set_priority(&self, priority: StreamPriority) {
        self.priority.set(Some(priority));
    }

    fn reset_with_user_code(&self, code: u32) {
        self.reset_code.set(Some(code));
    }

    fn reset_due_to_internal_error(&self) {}

    fn send_stop_sending(&self, code: u32) {
        self.stop_sending_code.set(Some(code));
    }

    fn maybe_reset_due_to_stream_object_gone(&self) {}
}

/// A QUIC session. Streams are created on demand, and the test queues the
/// incoming ones.
#[derive(Default)]
struct FakeSession {
    next_id: Cell<u32>,
    accept_bidi: RefCell<VecDeque<Rc<FakeStream>>>,
    accept_uni: RefCell<VecDeque<Rc<FakeStream>>>,
    opened: RefCell<Vec<Rc<FakeStream>>>,
    datagram_status: Cell<Option<DatagramStatus>>,
    datagrams: RefCell<Vec<Vec<u8>>>,
    max_time_in_queue: Cell<Option<TimeDelta>>,
    stats: Cell<SessionStats>,
}

impl WebTransportSession for FakeSession {
    fn can_open_next_outgoing_bidirectional_stream(&self) -> bool {
        true
    }

    fn open_outgoing_bidirectional_stream(&self) -> Option<Rc<dyn WebTransportStream>> {
        let id = self.next_id.get();
        self.next_id.set(id + 4);
        let stream = FakeStream::new(id);
        self.opened.borrow_mut().push(stream.clone());
        Some(stream)
    }

    fn can_open_next_outgoing_unidirectional_stream(&self) -> bool {
        true
    }

    fn open_outgoing_unidirectional_stream(&self) -> Option<Rc<dyn WebTransportStream>> {
        let id = self.next_id.get();
        self.next_id.set(id + 4);
        let stream = FakeStream::new(id);
        self.opened.borrow_mut().push(stream.clone());
        Some(stream)
    }

    fn accept_incoming_bidirectional_stream(&self) -> Option<Rc<dyn WebTransportStream>> {
        let stream = self.accept_bidi.borrow_mut().pop_front()?;
        Some(stream)
    }

    fn accept_incoming_unidirectional_stream(&self) -> Option<Rc<dyn WebTransportStream>> {
        let stream = self.accept_uni.borrow_mut().pop_front()?;
        Some(stream)
    }

    fn get_session_stats(&self) -> SessionStats {
        self.stats.get()
    }

    fn send_or_queue_datagram(&self, data: &[u8]) -> DatagramStatus {
        self.datagrams.borrow_mut().push(data.to_vec());
        self.datagram_status
            .get()
            .unwrap_or(DatagramStatus::Success)
    }

    fn set_datagram_max_time_in_queue(&self, duration: TimeDelta) {
        self.max_time_in_queue.set(Some(duration));
    }

    fn get_negotiated_subprotocol(&self) -> Option<String> {
        Some("chat".to_string())
    }
}

/// The net client. It owns the fake session.
#[derive(Default)]
struct FakeNetClient {
    session: RefCell<Option<Rc<FakeSession>>>,
    connects: Cell<u32>,
    closes: RefCell<Vec<Option<WebTransportCloseInfo>>>,
    registered: RefCell<Vec<u32>>,
    unregistered: RefCell<Vec<u32>>,
}

impl NetWebTransportClient for FakeNetClient {
    fn connect(&self) {
        self.connects.set(self.connects.get() + 1);
    }

    fn session(&self) -> Option<Rc<dyn WebTransportSession>> {
        let session = self.session.borrow().clone()?;
        Some(session)
    }

    fn close(&self, close_info: Option<WebTransportCloseInfo>) {
        self.closes.borrow_mut().push(close_info);
    }

    fn export_keying_material(
        &self,
        _label: &[u8],
        _context: &[u8],
        output_length: u32,
    ) -> Option<Vec<u8>> {
        Some(vec![0; output_length as usize])
    }

    fn get_max_datagram_size(&self) -> Option<u64> {
        Some(1200)
    }

    fn register_send_stream(&self, stream_id: u32) {
        self.registered.borrow_mut().push(stream_id);
    }

    fn unregister_send_stream(&self, stream_id: u32) {
        self.unregistered.borrow_mut().push(stream_id);
    }

    fn get_send_stream_stats(&self, _stream_id: u32) -> Option<WebTransportSendStreamStats> {
        Some(WebTransportSendStreamStats {
            bytes_sent: 0,
            bytes_acknowledged: 0,
        })
    }
}

/// The renderer's WebTransportClient. It records what it was told.
#[derive(Default)]
struct FakeClient {
    log: RefCell<Vec<String>>,
}

impl MojoClient for FakeClient {
    fn on_datagram_received(&self, data: Vec<u8>) {
        self.log
            .borrow_mut()
            .push(format!("datagram({})", data.len()));
    }

    fn on_incoming_stream_closed(&self, stream_id: u32, fin_received: bool, bytes_received: u64) {
        self.log.borrow_mut().push(format!(
            "incoming_closed({stream_id},{fin_received},{bytes_received})"
        ));
    }

    fn on_outgoing_stream_closed(
        &self,
        stream_id: u32,
        _final_stats: Option<WebTransportSendStreamStats>,
    ) {
        self.log
            .borrow_mut()
            .push(format!("outgoing_closed({stream_id})"));
    }

    fn on_outgoing_stream_stats_finalized(
        &self,
        stream_id: u32,
        _final_stats: Option<WebTransportSendStreamStats>,
    ) {
        self.log
            .borrow_mut()
            .push(format!("outgoing_finalized({stream_id})"));
    }

    fn on_received_stop_sending(
        &self,
        stream_id: u32,
        stream_error_code: u32,
        _final_stats: Option<WebTransportSendStreamStats>,
    ) {
        self.log
            .borrow_mut()
            .push(format!("stop_sending({stream_id},{stream_error_code})"));
    }

    fn on_received_reset_stream(
        &self,
        stream_id: u32,
        stream_error_code: u32,
        bytes_received: u64,
    ) {
        self.log.borrow_mut().push(format!(
            "reset({stream_id},{stream_error_code},{bytes_received})"
        ));
    }

    fn on_closed(
        &self,
        close_info: Option<WebTransportCloseInfo>,
        _final_stats: WebTransportStats,
    ) {
        self.log
            .borrow_mut()
            .push(format!("closed({})", close_info.is_some()));
    }

    fn on_draining(&self) {
        self.log.borrow_mut().push("draining".to_string());
    }
}

struct FakeHandshake;

impl MojoHandshakeClient for FakeHandshake {
    fn on_before_connect(&self, _server_address: IPEndPoint) {}

    fn on_connection_established(
        &self,
        _transport: bindings::PendingRemote<
            dyn chromium_mojom::services::network::public::mojom::web_transport::WebTransport,
        >,
        _client: bindings::PendingReceiver<dyn MojoClient>,
        _response_headers: chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders,
        _selected_application_protocol: Option<String>,
        _initial_stats: WebTransportStats,
        _max_datagram_size: Option<u32>,
    ) {
    }

    fn on_handshake_failed(&self, _error: Option<WebTransportError>) {}
}

/// A session with a fake QUIC session and a connected renderer client.
struct Fixture {
    net: Rc<FakeNetClient>,
    quic: Rc<FakeSession>,
    client: Rc<FakeClient>,
    wt: WebTransport,
}

impl Fixture {
    fn new() -> Self {
        let quic = Rc::new(FakeSession::default());
        let net = Rc::new(FakeNetClient::default());
        *net.session.borrow_mut() = Some(quic.clone());
        let mut wt = WebTransport::new(net.clone(), Rc::new(FakeHandshake));
        let client = Rc::new(FakeClient::default());
        wt.complete_connection(client.clone());
        Self {
            net,
            quic,
            client,
            wt,
        }
    }

    /// Runs posted tasks until none is left.
    fn pump(&mut self) {
        while self.wt.run_posted_task(TimeTicks::default()) {}
    }
}

fn now() -> TimeTicks {
    TimeTicks::default()
}

#[test]
fn constructor_connects_the_transport() {
    let f = Fixture::new();
    assert_eq!(f.net.connects.get(), 1);
    assert!(!f.wt.torn_down());
}

#[test]
fn outgoing_stream_forwards_pipe_data_and_fin() {
    let mut f = Fixture::new();
    let (producer, consumer) = bindings::data_pipe(1024);
    let created = Rc::new(RefCell::new(None));
    let created_in = created.clone();
    f.wt.create_stream(consumer, None, None, move |ok, id| {
        *created_in.borrow_mut() = Some((ok, id));
    });
    let (ok, id) = created.borrow().unwrap_or((false, 0));
    assert!(ok);
    assert_eq!(id, 0);

    assert_eq!(producer.write(b"hello"), Ok(5));
    drop(producer);
    f.pump();
    let stream = f.quic.opened.borrow()[0].clone();
    assert_eq!(*stream.written.borrow(), b"hello".to_vec());
    // The pipe is closed, but the FIN waits for the renderer's SendFin().
    assert!(!stream.fin_sent.get());
    f.wt.send_fin(id);
    f.pump();
    assert!(stream.fin_sent.get());
}

#[test]
fn incoming_stream_forwards_bytes_and_fin_to_the_pipe() {
    let mut f = Fixture::new();
    let stream = FakeStream::new(3);
    stream.incoming.borrow_mut().extend(b"abc".iter().copied());
    stream.incoming_fin.set(true);
    f.quic.accept_uni.borrow_mut().push_back(stream);

    let readable: Rc<RefCell<Option<(u32, DataPipeConsumer)>>> = Rc::new(RefCell::new(None));
    let readable_in = readable.clone();
    f.wt.accept_unidirectional_stream(Box::new(move |id, consumer| {
        *readable_in.borrow_mut() = Some((id, consumer));
    }));
    f.pump();

    let (id, consumer) = readable
        .borrow_mut()
        .take()
        .unwrap_or_else(|| (0, bindings::data_pipe(1).1));
    assert_eq!(id, 3);
    assert_eq!(consumer.read(10), Ok(b"abc".to_vec()));
    assert_eq!(
        f.client.log.borrow().as_slice(),
        ["incoming_closed(3,true,3)"]
    );
}

#[test]
fn closed_pipe_keeps_the_final_receive_count() {
    let mut f = Fixture::new();
    let stream = FakeStream::new(7);
    stream.incoming.borrow_mut().extend(b"xyz".iter().copied());
    f.quic.accept_uni.borrow_mut().push_back(stream);

    let readable: Rc<RefCell<Option<DataPipeConsumer>>> = Rc::new(RefCell::new(None));
    let readable_in = readable.clone();
    f.wt.accept_unidirectional_stream(Box::new(move |_id, consumer| {
        *readable_in.borrow_mut() = Some(consumer);
    }));
    // The renderer drops its read end, so the data cannot be delivered.
    drop(readable.borrow_mut().take());
    f.pump();

    assert!(f.wt.has_final_receive_stream_stats_for_testing(7));
    let result = Rc::new(RefCell::new(None));
    let result_in = result.clone();
    f.wt.get_receive_stream_stats(7, move |stats| {
        *result_in.borrow_mut() = stats.map(|s| s.bytes_received);
    });
    assert_eq!(*result.borrow(), Some(3));

    f.wt.stop_sending(7, 9);
    assert!(!f.wt.has_final_receive_stream_stats_for_testing(7));
    assert!(f.client.log.borrow().is_empty());
}

#[test]
fn close_truncates_the_reason_and_is_not_repeated() {
    let mut f = Fixture::new();
    let reason = "a".repeat(1025);
    f.wt.close(Some(WebTransportCloseInfo { code: 5, reason }));
    f.wt.close(None);

    let closes = f.net.closes.borrow();
    assert_eq!(closes.len(), 1);
    let info = closes[0].clone().unwrap_or_default();
    assert_eq!(info.code, 5);
    assert_eq!(info.reason.len(), 1024);
}

#[test]
fn tear_down_posts_dispose_and_skips_the_close() {
    let mut f = Fixture::new();
    f.wt.on_error();
    assert!(f.wt.torn_down());
    assert!(!f.wt.is_disposed());
    f.pump();
    assert!(f.wt.is_disposed());
    assert!(f.net.closes.borrow().is_empty());
}

#[test]
fn send_datagram_completes_after_the_pump() {
    let mut f = Fixture::new();
    let sent = Rc::new(Cell::new(None));
    let sent_in = sent.clone();
    f.wt.send_datagram(b"ping", Box::new(move |ok| sent_in.set(Some(ok))), now());
    assert_eq!(sent.get(), None);
    f.pump();
    assert_eq!(sent.get(), Some(true));
    assert_eq!(f.quic.datagrams.borrow().as_slice(), [b"ping".to_vec()]);
}

#[test]
fn send_datagram_after_close_fails_at_once() {
    let mut f = Fixture::new();
    f.wt.close(None);
    let sent = Rc::new(Cell::new(None));
    let sent_in = sent.clone();
    f.wt.send_datagram(b"late", Box::new(move |ok| sent_in.set(Some(ok))), now());
    assert_eq!(sent.get(), Some(false));
}

#[test]
fn stats_add_the_expired_count_saturating() {
    let stats = SessionStats {
        datagrams_expired_outgoing: u64::MAX,
        ..SessionStats::default()
    };
    let mojom = stats_to_mojom(stats, Time::default(), 1);
    assert_eq!(mojom.datagrams_expired_outgoing, u64::MAX);
}

#[test]
fn stats_are_reported_through_get_stats() {
    let f = Fixture::new();
    f.quic.stats.set(SessionStats {
        datagrams_lost_outgoing: 4,
        estimated_send_rate_bps: 100,
        ..SessionStats::default()
    });
    let result = Rc::new(RefCell::new(None));
    let result_in = result.clone();
    f.wt.get_stats(Time::default(), move |stats| {
        *result_in.borrow_mut() = stats;
    });
    let stats = result.borrow_mut().take();
    assert_eq!(
        stats.map(|s| (s.datagrams_lost_outgoing, s.estimated_send_rate_bps)),
        Some((4, 100))
    );
}

#[test]
fn truncate_keeps_whole_characters() {
    assert_eq!(truncate_utf8_to_byte_size("ééé".to_string(), 3), "é");
    assert_eq!(truncate_utf8_to_byte_size("abc".to_string(), 3), "abc");
    assert_eq!(truncate_utf8_to_byte_size("abcd".to_string(), 3), "abc");
}

#[test]
fn final_stats_cache_evicts_the_oldest_entry() {
    let mut cache = FinalStatsCache::new(2);
    cache.put(1, 10);
    cache.put(2, 20);
    cache.put(3, 30);
    assert_eq!(cache.peek(1), None);
    assert_eq!(cache.peek(2), Some(20));
    cache.put(2, 21);
    cache.put(4, 40);
    assert_eq!(cache.peek(3), None);
    assert_eq!(cache.peek(2), Some(21));
    cache.erase(2);
    assert_eq!(cache.peek(2), None);
}

#[test]
fn create_parameters_maps_the_request() {
    let params = create_parameters(
        &[WebTransportCertificateFingerprint {
            algorithm: "sha-256".to_string(),
            fingerprint: "AA".to_string(),
        }],
        vec!["chat".to_string()],
        WebTransportCongestionControl::kThroughput,
        Some(3),
        None,
        vec![HttpRequestHeaderKeyValuePair {
            key: "X-Test".to_string(),
            value: b"1".to_vec(),
        }],
    );
    assert!(params.enable_web_transport_http3);
    assert_eq!(params.application_protocols, ["chat"]);
    assert_eq!(
        params.congestion_control_hint,
        CongestionControlHint::Throughput
    );
    assert_eq!(
        params.anticipated_concurrent_incoming_unidirectional_streams,
        Some(3)
    );
    assert_eq!(
        params.anticipated_concurrent_incoming_bidirectional_streams,
        None
    );
    assert_eq!(params.server_certificate_fingerprints.len(), 1);
    assert_eq!(
        params.server_certificate_fingerprints[0].algorithm,
        "sha-256"
    );
    assert_eq!(params.additional_headers.len(), 1);
}

#[test]
fn set_stream_priority_reaches_the_quic_stream() {
    let mut f = Fixture::new();
    let (_producer, consumer) = bindings::data_pipe(16);
    let created = Rc::new(Cell::new(0u32));
    let created_in = created.clone();
    f.wt.create_stream(
        consumer,
        None,
        Some(&WebTransportStreamPriority {
            send_group_id: Some(2),
            send_order: -1,
        }),
        move |_ok, id| created_in.set(id),
    );
    let stream = f.quic.opened.borrow()[0].clone();
    assert_eq!(
        stream.priority.get(),
        Some(StreamPriority {
            send_group_id: 2,
            send_order: -1
        })
    );
    f.wt.set_stream_priority(
        created.get(),
        &WebTransportStreamPriority {
            send_group_id: None,
            send_order: 5,
        },
    );
    assert_eq!(
        stream.priority.get(),
        Some(StreamPriority {
            send_group_id: 0,
            send_order: 5
        })
    );
}
