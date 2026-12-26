// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The QUIC and net-layer parts that `WebTransport` calls, as traits and plain
//! types.
//!
//! `WebTransport` works with `net::WebTransportClient`, the QUICHE
//! `webtransport::Session` and `quic::WebTransportStream`. No crate ports
//! those classes yet, so this module declares only the methods the session
//! calls. The implementation is supplied by the caller, which owns the QUIC
//! connection.
//!
//! All methods take `&self`. The owner of the connection is single-threaded,
//! so an implementation keeps its state in `Cell` or `RefCell`.

use std::rc::Rc;

use chromium_base::time::TimeDelta;
use chromium_mojom::services::network::public::mojom::http_request_headers::HttpRequestHeaderKeyValuePair;
use chromium_mojom::services::network::public::mojom::web_transport::{
    WebTransportCertificateFingerprint, WebTransportCloseInfo, WebTransportCongestionControl,
    WebTransportSendStreamStats,
};

use crate::datagram::{DatagramStatus, StreamPriority};

/// `webtransport::SessionStats`, restricted to the fields that the
/// NetworkService reports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SessionStats {
    pub min_rtt: TimeDelta,
    pub smoothed_rtt: TimeDelta,
    pub rtt_variation: TimeDelta,
    pub estimated_send_rate_bps: u64,
    /// `datagram_stats.expired_outgoing`.
    pub datagrams_expired_outgoing: u64,
    /// `datagram_stats.lost_outgoing`.
    pub datagrams_lost_outgoing: u64,
}

/// The result of one `quic::WebTransportStream::Read()`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReadResult {
    pub bytes_read: usize,
    pub fin: bool,
}

/// `net::WebTransportParameters::CongestionControlHint`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CongestionControlHint {
    #[default]
    Default,
    Throughput,
    LowLatency,
}

/// `quic::CertificateFingerprint`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CertificateFingerprint {
    pub algorithm: String,
    pub fingerprint: String,
}

/// `net::WebTransportParameters`, as `CreateParameters()` fills it in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WebTransportParameters {
    pub enable_web_transport_http3: bool,
    pub application_protocols: Vec<String>,
    pub congestion_control_hint: CongestionControlHint,
    pub anticipated_concurrent_incoming_unidirectional_streams: Option<u16>,
    pub anticipated_concurrent_incoming_bidirectional_streams: Option<u16>,
    pub server_certificate_fingerprints: Vec<CertificateFingerprint>,
    pub additional_headers: Vec<HttpRequestHeaderKeyValuePair>,
}

/// `quic::WebTransportStream`. Methods that change the stream take `&self`, and
/// the implementation keeps its state in cells.
pub trait WebTransportStream {
    fn stream_id(&self) -> u32;
    /// True when the stream can take more data now.
    fn can_write(&self) -> bool;
    /// Writes the data to the stream. False when it cannot be written now.
    fn write(&self, data: &[u8]) -> bool;
    /// Marks the end of the write side. False when the FIN cannot be sent yet.
    fn send_fin(&self) -> bool;
    /// Bytes that can be read now, without the FIN.
    fn readable_bytes(&self) -> usize;
    /// Reads into `buffer`. An empty buffer only reports the FIN.
    fn read(&self, buffer: &mut [u8]) -> ReadResult;
    fn set_priority(&self, priority: StreamPriority);
    fn reset_with_user_code(&self, code: u32);
    fn reset_due_to_internal_error(&self);
    fn send_stop_sending(&self, code: u32);
    /// Resets the stream when its owner drops it without finishing.
    fn maybe_reset_due_to_stream_object_gone(&self);
}

/// `webtransport::Session`, as `WebTransport` uses it.
pub trait WebTransportSession {
    fn can_open_next_outgoing_bidirectional_stream(&self) -> bool;
    fn open_outgoing_bidirectional_stream(&self) -> Option<Rc<dyn WebTransportStream>>;
    fn can_open_next_outgoing_unidirectional_stream(&self) -> bool;
    fn open_outgoing_unidirectional_stream(&self) -> Option<Rc<dyn WebTransportStream>>;
    fn accept_incoming_bidirectional_stream(&self) -> Option<Rc<dyn WebTransportStream>>;
    fn accept_incoming_unidirectional_stream(&self) -> Option<Rc<dyn WebTransportStream>>;
    fn get_session_stats(&self) -> SessionStats;
    /// `SendOrQueueDatagram()`.
    fn send_or_queue_datagram(&self, data: &[u8]) -> DatagramStatus;
    fn set_datagram_max_time_in_queue(&self, duration: TimeDelta);
    /// The subprotocol that the server selected, if any.
    fn get_negotiated_subprotocol(&self) -> Option<String>;
}

/// `net::WebTransportClient`, the object that owns the connection and its
/// session.
pub trait NetWebTransportClient {
    fn connect(&self);
    /// The session, once the connection exists. `None` before that, and after
    /// the connection is gone.
    fn session(&self) -> Option<Rc<dyn WebTransportSession>>;
    fn close(&self, close_info: Option<WebTransportCloseInfo>);
    /// `ExportKeyingMaterial()`. `None` when the export fails.
    fn export_keying_material(
        &self,
        label: &[u8],
        context: &[u8],
        output_length: u32,
    ) -> Option<Vec<u8>>;
    fn get_max_datagram_size(&self) -> Option<u64>;
    fn register_send_stream(&self, stream_id: u32);
    fn unregister_send_stream(&self, stream_id: u32);
    fn get_send_stream_stats(&self, stream_id: u32) -> Option<WebTransportSendStreamStats>;
}

/// `CreateParameters()`: builds the parameters for the net layer from the
/// renderer's request.
pub fn create_parameters(
    fingerprints: &[WebTransportCertificateFingerprint],
    application_protocols: Vec<String>,
    congestion_control: WebTransportCongestionControl,
    anticipated_concurrent_incoming_unidirectional_streams: Option<u16>,
    anticipated_concurrent_incoming_bidirectional_streams: Option<u16>,
    additional_headers: Vec<HttpRequestHeaderKeyValuePair>,
) -> WebTransportParameters {
    use WebTransportCongestionControl as Cc;
    let congestion_control_hint = match congestion_control {
        Cc::kDefault => CongestionControlHint::Default,
        Cc::kThroughput => CongestionControlHint::Throughput,
        Cc::kLowLatency => CongestionControlHint::LowLatency,
    };
    WebTransportParameters {
        enable_web_transport_http3: true,
        application_protocols,
        congestion_control_hint,
        anticipated_concurrent_incoming_unidirectional_streams,
        anticipated_concurrent_incoming_bidirectional_streams,
        server_certificate_fingerprints: fingerprints
            .iter()
            .map(|fingerprint| CertificateFingerprint {
                algorithm: fingerprint.algorithm.clone(),
                fingerprint: fingerprint.fingerprint.clone(),
            })
            .collect(),
        additional_headers,
    }
}
