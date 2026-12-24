// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tunnel WebSocket, from `websocket_adapter.cc`, without Mojo.
//!
//! The C++ receives Mojo callbacks and reads a Mojo data pipe. Here, the Mojo
//! side is gone. The caller passes in what the callbacks say, and reads the
//! data pipe through `ReadPipe`. The state machine returns `AdapterEvent`s
//! where the C++ ran callbacks.
//!
//! Not ported: the Mojo bindings, the socket and watcher handles, the
//! `net::IsolationInfo` choice, the metrics and logs, and `Reparent`. The
//! caller routes events itself, so it needs no re-parenting.

use crate::constants::{
    CABLE_ROUTING_ID_HEADER, CABLE_SIGNAL_CONNECTION_HEADER, CABLE_WEBSOCKET_PROTOCOL,
    ROUTING_ID_SIZE,
};
use chromium_base::strings::hex_decode;

/// `kMaxIncomingMessageSize`: the largest message from the WebSocket. It is
/// far larger than any plausible CTAP2 message, and exists so that a runaway
/// server cannot use all memory.
pub const MAX_INCOMING_MESSAGE_SIZE: usize = 1 << 20;

/// The HTTP status that marks a contact ID as permanently gone.
const HTTP_GONE: i32 = 410;

/// `WebSocketAdapter::Result`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TunnelResult {
    Ok,
    Failed,
    /// The contact ID is permanently inactive. Its pairing data should be
    /// dropped.
    Gone,
}

/// `ConnectSignalSupport`. The server sends a single zero byte when the peer
/// connects, which only happens for contact connections.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectSignalSupport {
    No,
    Yes,
}

/// `network::mojom::WebSocketMessageType`, for the types this slice checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebSocketMessageType {
    Continuation,
    Text,
    Binary,
}

/// A header on the handshake response.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    pub name: String,
    pub value: String,
}

/// What the tunnel server says about the connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConnectionInfo {
    pub routing_id: Option<[u8; ROUTING_ID_SIZE]>,
    pub connect_signal: ConnectSignalSupport,
}

/// Why `on_connection_established` refuses a response.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionError {
    /// The server did not select the caBLE subprotocol.
    UnexpectedProtocol,
    /// The routing ID header is repeated, or is not hex of the right length.
    InvalidRoutingId,
}

/// Parses an accepted connection, as `OnConnectionEstablished` does before it
/// reports the tunnel as ready.
pub fn parse_connection_established(
    selected_protocol: &str,
    headers: &[Header],
) -> Result<ConnectionInfo, ConnectionError> {
    if selected_protocol != CABLE_WEBSOCKET_PROTOCOL {
        return Err(ConnectionError::UnexpectedProtocol);
    }

    let mut routing_id = None;
    let mut connect_signal = ConnectSignalSupport::No;
    for header in headers {
        if header.name.eq_ignore_ascii_case(CABLE_ROUTING_ID_HEADER) {
            // A second routing ID header is an error, as is one that is not
            // hex of exactly three bytes.
            if routing_id.is_some() {
                return Err(ConnectionError::InvalidRoutingId);
            }
            let bytes = hex_decode(&header.value).ok_or(ConnectionError::InvalidRoutingId)?;
            let parsed: [u8; ROUTING_ID_SIZE] = bytes
                .try_into()
                .map_err(|_| ConnectionError::InvalidRoutingId)?;
            routing_id = Some(parsed);
        }
        if header
            .name
            .eq_ignore_ascii_case(CABLE_SIGNAL_CONNECTION_HEADER)
        {
            connect_signal = ConnectSignalSupport::Yes;
        }
    }
    Ok(ConnectionInfo {
        routing_id,
        connect_signal,
    })
}

/// The data pipe that the network service writes message bytes to.
pub trait ReadPipe {
    /// `ReadData`. Reads into `buf` and returns how many bytes were read.
    fn read(&mut self, buf: &mut [u8]) -> PipeRead;
}

/// The result of one read from the data pipe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PipeRead {
    /// `MOJO_RESULT_OK`, with this many bytes read.
    Ok(usize),
    /// `MOJO_RESULT_SHOULD_WAIT`: wait for the pipe to become readable, then
    /// call `on_data_pipe_ready`.
    ShouldWait,
    /// Any other result: the connection is broken.
    Failed,
}

/// What the adapter reports to its owner, in the order the C++ would have run
/// the callbacks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AdapterEvent {
    /// `on_tunnel_ready`. Sent once. `Failed` and `Gone` have no routing ID.
    TunnelReady {
        result: TunnelResult,
        routing_id: Option<[u8; ROUTING_ID_SIZE]>,
        connect_signal: ConnectSignalSupport,
    },
    /// `on_tunnel_data` with a complete message.
    Message(Vec<u8>),
    /// `on_tunnel_data` with no message. The tunnel is closed.
    Closed,
    /// Frame delivery may resume. The C++ calls `client_receiver_.Resume()`.
    ResumeFrames,
}

/// The state machine behind `WebSocketAdapter`.
#[derive(Debug)]
pub struct WebSocketAdapter {
    closed: bool,
    /// True until `on_tunnel_ready` has been sent. The C++ moves the callback
    /// out, so it runs at most once.
    ready_pending: bool,
    /// A partly received message. Its length is the frame size. The bytes read
    /// so far are `pending_read`.
    pending_message: Vec<u8>,
    pending_read: usize,
    pending_finished: bool,
}

impl Default for WebSocketAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl WebSocketAdapter {
    /// A new adapter. `on_tunnel_ready` has not been sent.
    pub fn new() -> Self {
        Self {
            closed: false,
            ready_pending: true,
            pending_message: Vec::new(),
            pending_read: 0,
            pending_finished: false,
        }
    }

    /// Whether the tunnel is closed.
    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// The size check at the start of `Write`. The send itself is Mojo and is
    /// not ported. `Write` refuses when the tunnel is closed, or the data is
    /// over `u32::MAX` bytes.
    pub fn may_write(&self, len: usize) -> bool {
        !self.closed && u32::try_from(len).is_ok()
    }

    /// `OnConnectionEstablished`. Returns the events the C++ would have sent.
    /// On an error, the C++ returns without calling `on_tunnel_ready`, so this
    /// returns nothing. The ready callback then waits for the pipe to break.
    pub fn on_connection_established(
        &mut self,
        selected_protocol: &str,
        headers: &[Header],
    ) -> Vec<AdapterEvent> {
        let Ok(info) = parse_connection_established(selected_protocol, headers) else {
            return Vec::new();
        };
        // The C++ runs the callback here without checking it. Here the event
        // is only sent while the callback is still pending.
        if !std::mem::replace(&mut self.ready_pending, false) {
            return Vec::new();
        }
        vec![AdapterEvent::TunnelReady {
            result: TunnelResult::Ok,
            routing_id: info.routing_id,
            connect_signal: info.connect_signal,
        }]
    }

    /// `OnFailure`. Only HTTP 410 Gone does anything. Other failures wait
    /// for the pipe to disconnect.
    pub fn on_failure(&mut self, response_code: i32) -> Vec<AdapterEvent> {
        if response_code != HTTP_GONE {
            return Vec::new();
        }
        self.take_ready(TunnelResult::Gone)
    }

    /// `OnMojoPipeDisconnect`. Before the tunnel is ready, this is a failure.
    /// After, it closes the tunnel.
    pub fn on_mojo_pipe_disconnect(&mut self) -> Vec<AdapterEvent> {
        if self.ready_pending {
            return self.take_ready(TunnelResult::Failed);
        }
        self.close()
    }

    /// `OnDropChannel` and `OnClosingHandshake`. A dropped channel closes the
    /// tunnel. A closing handshake does nothing.
    pub fn on_drop_channel(&mut self) -> Vec<AdapterEvent> {
        self.close()
    }

    /// `OnDataFrame`. Starts a frame of `data_len` bytes. Bytes are read from
    /// `pipe`, now or when it becomes readable. The caller must not deliver
    /// another frame until `ResumeFrames` is sent.
    pub fn on_data_frame<P: ReadPipe>(
        &mut self,
        pipe: &mut P,
        finish: bool,
        message_type: WebSocketMessageType,
        data_len: u64,
    ) -> Vec<AdapterEvent> {
        if self.closed {
            return Vec::new();
        }
        if data_len == 0 {
            // An empty frame carries no bytes. It only ends a message.
            return if finish { self.flush() } else { Vec::new() };
        }

        let old_size = self.pending_message.len();
        let new_size = usize::try_from(data_len)
            .ok()
            .and_then(|len| old_size.checked_add(len));
        let valid_type = matches!(
            message_type,
            WebSocketMessageType::Binary | WebSocketMessageType::Continuation
        );
        let Some(new_size) = new_size.filter(|&size| {
            valid_type && u32::try_from(data_len).is_ok() && size <= MAX_INCOMING_MESSAGE_SIZE
        }) else {
            return self.close();
        };

        self.pending_message.resize(new_size, 0);
        self.pending_finished = finish;
        self.on_data_pipe_ready_inner(pipe)
    }

    /// `OnDataPipeReady`. Called when the pipe is readable again after
    /// `PipeRead::ShouldWait`.
    pub fn on_data_pipe_ready<P: ReadPipe>(&mut self, pipe: &mut P) -> Vec<AdapterEvent> {
        if self.closed {
            return Vec::new();
        }
        self.on_data_pipe_ready_inner(pipe)
    }

    fn on_data_pipe_ready_inner<P: ReadPipe>(&mut self, pipe: &mut P) -> Vec<AdapterEvent> {
        let Some(buf) = self.pending_message.get_mut(self.pending_read..) else {
            return self.close();
        };
        match pipe.read(buf) {
            PipeRead::Ok(read) => {
                self.pending_read = self.pending_read.saturating_add(read);
                if self.pending_read < self.pending_message.len() {
                    // Wait for more bytes. The caller will call
                    // `on_data_pipe_ready` again.
                    return Vec::new();
                }
                let mut events = vec![AdapterEvent::ResumeFrames];
                if self.pending_finished {
                    events.extend(self.flush());
                }
                events
            }
            PipeRead::ShouldWait => Vec::new(),
            PipeRead::Failed => self.close(),
        }
    }

    /// `FlushPendingMessage`: sends the message and clears the buffer.
    fn flush(&mut self) -> Vec<AdapterEvent> {
        let message = std::mem::take(&mut self.pending_message);
        self.pending_read = 0;
        self.pending_finished = false;
        vec![AdapterEvent::Message(message)]
    }

    /// `Close`. Marks the tunnel closed and reports it once.
    fn close(&mut self) -> Vec<AdapterEvent> {
        if self.closed {
            return Vec::new();
        }
        self.closed = true;
        vec![AdapterEvent::Closed]
    }

    /// Sends `on_tunnel_ready` with `result`, if it has not been sent.
    fn take_ready(&mut self, result: TunnelResult) -> Vec<AdapterEvent> {
        if !std::mem::replace(&mut self.ready_pending, false) {
            return Vec::new();
        }
        vec![AdapterEvent::TunnelReady {
            result,
            routing_id: None,
            connect_signal: ConnectSignalSupport::No,
        }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pipe that holds bytes, and returns short reads on request.
    struct FakePipe {
        data: Vec<u8>,
        pos: usize,
        max_per_read: usize,
        fail: bool,
    }

    impl ReadPipe for FakePipe {
        fn read(&mut self, buf: &mut [u8]) -> PipeRead {
            if self.fail {
                return PipeRead::Failed;
            }
            let rest = self.data.get(self.pos..).unwrap_or_default();
            if rest.is_empty() {
                return PipeRead::ShouldWait;
            }
            let n = buf.len().min(rest.len()).min(self.max_per_read);
            if let (Some(dst), Some(src)) = (buf.get_mut(..n), rest.get(..n)) {
                dst.copy_from_slice(src);
            }
            self.pos += n;
            PipeRead::Ok(n)
        }
    }

    fn header(name: &str, value: &str) -> Header {
        Header {
            name: name.to_owned(),
            value: value.to_owned(),
        }
    }

    #[test]
    fn connection_headers_are_parsed_case_insensitively() {
        let headers = [
            header("x-cable-routing-id", "0A0B0C"),
            header("X-CABLE-SIGNAL-CONNECTION", "true"),
        ];
        let info = parse_connection_established("fido.cable", &headers);
        assert_eq!(
            info,
            Ok(ConnectionInfo {
                routing_id: Some([0x0a, 0x0b, 0x0c]),
                connect_signal: ConnectSignalSupport::Yes,
            })
        );
    }

    #[test]
    fn connection_rejects_wrong_protocol_and_bad_routing_ids() {
        assert_eq!(
            parse_connection_established("other", &[]),
            Err(ConnectionError::UnexpectedProtocol)
        );
        let repeated = [
            header(CABLE_ROUTING_ID_HEADER, "000102"),
            header(CABLE_ROUTING_ID_HEADER, "000102"),
        ];
        assert_eq!(
            parse_connection_established("fido.cable", &repeated),
            Err(ConnectionError::InvalidRoutingId)
        );
        let short = [header(CABLE_ROUTING_ID_HEADER, "0001")];
        assert_eq!(
            parse_connection_established("fido.cable", &short),
            Err(ConnectionError::InvalidRoutingId)
        );
    }

    #[test]
    fn a_rejected_connection_sends_no_ready_event() {
        let mut adapter = WebSocketAdapter::new();
        assert!(adapter.on_connection_established("other", &[]).is_empty());
        // The ready callback is still pending, so a pipe break fails it.
        assert_eq!(
            adapter.on_mojo_pipe_disconnect(),
            vec![AdapterEvent::TunnelReady {
                result: TunnelResult::Failed,
                routing_id: None,
                connect_signal: ConnectSignalSupport::No,
            }]
        );
    }

    #[test]
    fn ready_is_sent_once() {
        let mut adapter = WebSocketAdapter::new();
        let events = adapter.on_connection_established("fido.cable", &[]);
        assert_eq!(
            events,
            vec![AdapterEvent::TunnelReady {
                result: TunnelResult::Ok,
                routing_id: None,
                connect_signal: ConnectSignalSupport::No,
            }]
        );
        assert!(adapter
            .on_connection_established("fido.cable", &[])
            .is_empty());
        assert!(adapter.on_failure(HTTP_GONE).is_empty());
    }

    #[test]
    fn http_gone_marks_the_contact_gone_only_before_ready() {
        let mut adapter = WebSocketAdapter::new();
        assert!(adapter.on_failure(500).is_empty());
        assert_eq!(
            adapter.on_failure(HTTP_GONE),
            vec![AdapterEvent::TunnelReady {
                result: TunnelResult::Gone,
                routing_id: None,
                connect_signal: ConnectSignalSupport::No,
            }]
        );
    }

    #[test]
    fn a_pipe_break_after_ready_closes_the_tunnel_once() {
        let mut adapter = WebSocketAdapter::new();
        adapter.on_connection_established("fido.cable", &[]);
        assert_eq!(
            adapter.on_mojo_pipe_disconnect(),
            vec![AdapterEvent::Closed]
        );
        assert!(adapter.is_closed());
        assert!(adapter.on_mojo_pipe_disconnect().is_empty());
        assert!(!adapter.may_write(1));
    }

    #[test]
    fn a_message_is_reassembled_across_short_reads() {
        let mut adapter = WebSocketAdapter::new();
        adapter.on_connection_established("fido.cable", &[]);
        let mut pipe = FakePipe {
            data: vec![1, 2, 3, 4, 5],
            pos: 0,
            max_per_read: 2,
            fail: false,
        };
        // Frame 1 has 3 bytes, and is not the last frame of the message. The
        // first read gets 2 bytes, so the frame waits for the pipe.
        let events = adapter.on_data_frame(&mut pipe, false, WebSocketMessageType::Binary, 3);
        assert!(events.is_empty());
        let events = adapter.on_data_pipe_ready(&mut pipe);
        assert_eq!(events, vec![AdapterEvent::ResumeFrames]);
        // Frame 2 has 2 bytes, and ends the message.
        let events = adapter.on_data_frame(&mut pipe, true, WebSocketMessageType::Continuation, 2);
        assert_eq!(
            events,
            vec![
                AdapterEvent::ResumeFrames,
                AdapterEvent::Message(vec![1, 2, 3, 4, 5])
            ]
        );
    }

    #[test]
    fn a_frame_waits_for_the_pipe_when_it_has_no_bytes_yet() {
        let mut adapter = WebSocketAdapter::new();
        adapter.on_connection_established("fido.cable", &[]);
        let mut pipe = FakePipe {
            data: vec![],
            pos: 0,
            max_per_read: 8,
            fail: false,
        };
        assert!(adapter
            .on_data_frame(&mut pipe, true, WebSocketMessageType::Binary, 2)
            .is_empty());
        pipe.data = vec![7, 8];
        let events = adapter.on_data_pipe_ready(&mut pipe);
        assert_eq!(
            events,
            vec![
                AdapterEvent::ResumeFrames,
                AdapterEvent::Message(vec![7, 8])
            ]
        );
    }

    #[test]
    fn empty_frames_only_flush() {
        let mut adapter = WebSocketAdapter::new();
        adapter.on_connection_established("fido.cable", &[]);
        let mut pipe = FakePipe {
            data: vec![],
            pos: 0,
            max_per_read: 8,
            fail: false,
        };
        assert!(adapter
            .on_data_frame(&mut pipe, false, WebSocketMessageType::Binary, 0)
            .is_empty());
        assert_eq!(
            adapter.on_data_frame(&mut pipe, true, WebSocketMessageType::Binary, 0),
            vec![AdapterEvent::Message(vec![])]
        );
    }

    #[test]
    fn bad_frames_close_the_tunnel() {
        let mut adapter = WebSocketAdapter::new();
        adapter.on_connection_established("fido.cable", &[]);
        let mut pipe = FakePipe {
            data: vec![0; 4],
            pos: 0,
            max_per_read: 8,
            fail: false,
        };
        // A text frame is not allowed.
        assert_eq!(
            adapter.on_data_frame(&mut pipe, true, WebSocketMessageType::Text, 4),
            vec![AdapterEvent::Closed]
        );
        assert!(adapter.is_closed());
    }

    #[test]
    fn frames_over_the_size_limit_close_the_tunnel() {
        let mut adapter = WebSocketAdapter::new();
        adapter.on_connection_established("fido.cable", &[]);
        let mut pipe = FakePipe {
            data: vec![],
            pos: 0,
            max_per_read: 8,
            fail: false,
        };
        let too_big = (MAX_INCOMING_MESSAGE_SIZE + 1) as u64;
        assert_eq!(
            adapter.on_data_frame(&mut pipe, true, WebSocketMessageType::Binary, too_big),
            vec![AdapterEvent::Closed]
        );
    }

    #[test]
    fn a_failed_read_closes_the_tunnel() {
        let mut adapter = WebSocketAdapter::new();
        adapter.on_connection_established("fido.cable", &[]);
        let mut pipe = FakePipe {
            data: vec![],
            pos: 0,
            max_per_read: 8,
            fail: true,
        };
        assert_eq!(
            adapter.on_data_frame(&mut pipe, true, WebSocketMessageType::Binary, 1),
            vec![AdapterEvent::Closed]
        );
    }
}
