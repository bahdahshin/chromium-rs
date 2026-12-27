// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/cable/websocket_adapter.{h,cc}`: the WebSocket to the
//! caBLE tunnel server, and the callbacks that report on it.
//!
//! The C++ receives Mojo callbacks and reads a Mojo data pipe. Here the Mojo
//! handles are behind [`TunnelPipes`], which the caller implements. The logic
//! of the adapter is all here: the message framing, the size limits, the
//! routing ID and the signal header, and the order in which the callbacks run.
//! The adapter holds its callbacks in `Rc`s and takes them out before it runs
//! them, so a callback may call back into the adapter.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::strings::hex_decode;
use chromium_mojom::services::network::public::mojom::websocket::{
    WebSocketHandshakeResponse, WebSocketMessageType,
};
use device_fido_cable_3::constants::{
    CABLE_ROUTING_ID_HEADER, CABLE_SIGNAL_CONNECTION_HEADER, CABLE_WEBSOCKET_PROTOCOL,
    ROUTING_ID_SIZE,
};
use device_fido_s1::features::WEBAUTHN_HYBRID_USE_FRAME_NETWORK_CONTEXT;
use net_base_s1::registry_controlled_domain::RuleList;
use net_base_s4::isolation_info::IsolationInfo;
use net_http_s1::http_status_code::HttpStatusCode;
use url_parse_s1::Url;

/// `kMaxIncomingMessageSize`: the largest message from the WebSocket. It is far
/// larger than any plausible CTAP2 message. It exists so that a runaway server
/// cannot use all memory.
pub const MAX_INCOMING_MESSAGE_SIZE: usize = 1 << 20;

/// The name of the histogram that records the failures of the tunnel server.
pub const TUNNEL_SERVER_ERROR_HISTOGRAM: &str = "WebAuthentication.CableV2.TunnelServerError";

/// `GetTunnelIsolationInfo`: the isolation info of a caBLE tunnel WebSocket.
///
/// The C++ reads the global feature list. Here the caller passes it in.
pub fn get_tunnel_isolation_info(features: &FeatureList) -> IsolationInfo {
    if !features.is_enabled(&WEBAUTHN_HYBRID_USE_FRAME_NETWORK_CONTEXT) {
        return IsolationInfo::new_empty();
    }
    IsolationInfo::create_transient(&Url::default(), &RuleList::default(), None)
}

/// `WebSocketAdapter::Result`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TunnelResult {
    Ok,
    Failed,
    /// The contact ID is permanently inactive. Its pairing data should be
    /// dropped.
    Gone,
}

/// `WebSocketAdapter::ConnectSignalSupport`. The tunnel server sends a single
/// zero byte when the peer connects. This happens only for contact connections.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectSignalSupport {
    No,
    Yes,
}

/// `TunnelReadyCallback`: called once, with the result, the routing ID if there
/// is one, and whether the connect signal is supported.
pub type TunnelReadyCallback =
    Box<dyn FnOnce(TunnelResult, Option<[u8; ROUTING_ID_SIZE]>, ConnectSignalSupport)>;

/// `TunnelDataCallback`: called with each message, or with `None` when the
/// connection is closed.
pub type TunnelDataCallback = Rc<dyn Fn(Option<&[u8]>)>;

/// The result of reading from the data pipe, as `MojoResult` gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PipeRead {
    /// `MOJO_RESULT_OK`, with this many bytes read.
    Read(usize),
    /// `MOJO_RESULT_SHOULD_WAIT`.
    ShouldWait,
    /// Any other result. It is the `MojoResult` value.
    Failed(i32),
}

/// The Mojo handles of one connection, as the adapter uses them. The caller
/// binds the handles and implements this trait over them.
pub trait TunnelPipes {
    /// `socket_remote_->SendMessage(type, data_len)`.
    fn send_message(&self, message_type: WebSocketMessageType, data_len: u64);

    /// `socket_remote_->StartReceiving()`.
    fn start_receiving(&self);

    /// `write_pipe_->WriteAllData(data)`. Returns whether it was `MOJO_RESULT_OK`.
    fn write_all(&self, data: &[u8]) -> bool;

    /// `read_pipe_->ReadData(MOJO_READ_DATA_FLAG_NONE, buffer, ...)`.
    fn read_data(&self, buffer: &mut [u8]) -> PipeRead;

    /// `read_pipe_watcher_.ArmOrNotify()`: asks for a call of
    /// [`WebSocketAdapter::on_data_pipe_ready`] when the pipe is readable.
    fn arm_read_watcher(&self);

    /// `client_receiver_.Pause()`: stops the calls of `OnDataFrame` until the
    /// frame is read.
    fn pause_client_receiver(&self);

    /// `client_receiver_.Resume()`.
    fn resume_client_receiver(&self);

    /// `client_receiver_.reset()`.
    fn reset_client_receiver(&self);
}

/// The connection state of the adapter. Each field is what the C++ member of
/// the same name holds.
struct State {
    closed: bool,
    /// `pending_message_`: a partial message that is being reassembled.
    pending_message: Vec<u8>,
    /// `pending_message_i_`: the number of valid bytes of `pending_message`.
    pending_message_i: usize,
    /// `pending_message_finished_`: whether `pending_message` is the full size
    /// of an application frame, to be passed up once it is filled.
    pending_message_finished: bool,
    on_tunnel_ready: Option<TunnelReadyCallback>,
    on_tunnel_data: TunnelDataCallback,
    /// The Mojo handles, once the connection is established.
    pipes: Option<Rc<dyn TunnelPipes>>,
    /// The sparse histograms that the C++ records to UMA.
    histograms: Histograms,
}

/// `WebSocketAdapter`: turns the callbacks of the tunnel WebSocket into
/// callbacks of its own.
pub struct WebSocketAdapter {
    state: RefCell<State>,
}

impl WebSocketAdapter {
    /// Creates an adapter. `on_tunnel_ready` is called once, when the WebSocket
    /// is connected or has failed. `on_tunnel_data` is called with each message
    /// after the connection, and with `None` when it is closed.
    pub fn new(on_tunnel_ready: TunnelReadyCallback, on_tunnel_data: TunnelDataCallback) -> Self {
        Self {
            state: RefCell::new(State {
                closed: false,
                pending_message: Vec::new(),
                pending_message_i: 0,
                pending_message_finished: false,
                on_tunnel_ready: Some(on_tunnel_ready),
                on_tunnel_data,
                pipes: None,
                histograms: Histograms::default(),
            }),
        }
    }

    /// The histograms that this adapter records to. The C++ records to the
    /// global UMA system; each adapter here has its own set.
    pub fn histograms(&self) -> Histograms {
        self.state.borrow().histograms.clone()
    }

    /// `Write`: sends `data` as one binary message. It fails when the adapter
    /// is closed, when the data is too large for a 32-bit length, or when the
    /// write pipe does not take all of it.
    pub fn write(&self, data: &[u8]) -> bool {
        let (closed, pipes) = {
            let state = self.state.borrow();
            (state.closed, state.pipes.clone())
        };
        if closed || data.len() > u32::MAX as usize {
            return false;
        }
        let Some(pipes) = pipes else {
            // Nothing is written before the connection is established.
            debug_assert!(false, "Write before the connection is established");
            return false;
        };
        pipes.send_message(WebSocketMessageType::BINARY, data.len() as u64);
        pipes.write_all(data)
    }

    /// `Reparent`: replaces the data callback. Valid only once the tunnel is
    /// established.
    pub fn reparent(&self, on_tunnel_data: TunnelDataCallback) {
        let mut state = self.state.borrow_mut();
        debug_assert!(state.on_tunnel_ready.is_none());
        state.on_tunnel_data = on_tunnel_data;
    }

    /// `OnOpeningHandshakeStarted`: nothing to do.
    pub fn on_opening_handshake_started(&self) {}

    /// `OnFailure`: the handshake failed. A `410 Gone` response means that the
    /// contact ID is inactive, so the tunnel is reported as `Gone`. Any other
    /// failure is reported when the pipe disconnects.
    pub fn on_failure(&self, net_error: i32, response_code: i32) {
        let sample = if response_code > 0 {
            response_code
        } else {
            net_error
        };
        self.state
            .borrow()
            .histograms
            .record(TUNNEL_SERVER_ERROR_HISTOGRAM, i64::from(sample));

        if response_code != HttpStatusCode::HTTP_GONE.0 {
            // The callback will be cleaned up when the pipe disconnects.
            return;
        }

        // This contact ID has been marked as inactive. The pairing information
        // for this device should be dropped.
        let callback = self.state.borrow_mut().on_tunnel_ready.take();
        if let Some(callback) = callback {
            callback(TunnelResult::Gone, None, ConnectSignalSupport::No);
            // `self` may be invalid now.
        }
    }

    /// `OnConnectionEstablished`: the handshake succeeded. `pipes` are the
    /// bound handles of the connection, and `response` is the handshake
    /// response. Nothing is kept if the protocol or a routing ID is wrong.
    pub fn on_connection_established(
        &self,
        pipes: Rc<dyn TunnelPipes>,
        response: &WebSocketHandshakeResponse,
    ) {
        if response.selected_protocol != CABLE_WEBSOCKET_PROTOCOL {
            // "Tunnel server didn't select cable protocol".
            return;
        }

        let mut routing_id: Option<[u8; ROUTING_ID_SIZE]> = None;
        let mut connect_signal_support = ConnectSignalSupport::No;
        for header in &response.headers {
            if header.name.eq_ignore_ascii_case(CABLE_ROUTING_ID_HEADER) {
                if routing_id.is_some() {
                    return;
                }
                match decode_routing_id(&header.value) {
                    Some(id) => routing_id = Some(id),
                    None => return,
                }
            }
            if header
                .name
                .eq_ignore_ascii_case(CABLE_SIGNAL_CONNECTION_HEADER)
            {
                connect_signal_support = ConnectSignalSupport::Yes;
            }
        }

        {
            let mut state = self.state.borrow_mut();
            state.pipes = Some(Rc::clone(&pipes));
        }
        pipes.start_receiving();

        let callback = self.state.borrow_mut().on_tunnel_ready.take();
        if let Some(callback) = callback {
            callback(TunnelResult::Ok, routing_id, connect_signal_support);
            // `self` may be invalid now.
        }
    }

    /// `OnDataFrame`: the start of a frame of `data_len` bytes. The frame is
    /// read from the data pipe, and passed up when it is complete and `fin` is
    /// set. A frame must be binary or a continuation, and must fit in the
    /// message limit. Otherwise the adapter closes.
    pub fn on_data_frame(&self, fin: bool, message_type: WebSocketMessageType, data_len: u64) {
        let pipes = {
            let state = self.state.borrow();
            debug_assert_eq!(state.pending_message_i, state.pending_message.len());
            debug_assert!(!state.pending_message_finished);
            state.pipes.clone()
        };

        if data_len == 0 {
            if fin {
                self.flush_pending_message();
            }
            return;
        }

        let old_size = self.state.borrow().pending_message.len() as u64;
        let new_size = old_size.wrapping_add(data_len);
        if (message_type != WebSocketMessageType::BINARY
            && message_type != WebSocketMessageType::CONTINUATION)
            || data_len > u64::from(u32::MAX)
            || new_size < old_size
            || new_size > MAX_INCOMING_MESSAGE_SIZE as u64
        {
            // "invalid WebSocket frame".
            self.close();
            return;
        }

        // The network process sends `OnDataFrame` before it writes to the data
        // pipe, so the bytes are not necessarily there yet. The watcher waits
        // for them when they are not.
        {
            let mut state = self.state.borrow_mut();
            state.pending_message.resize(new_size as usize, 0);
            state.pending_message_finished = fin;
        }
        // Further frames are held back until this one has been read. The
        // network process has written `data_len` bytes before it calls this, so
        // the bytes are coming.
        if let Some(pipes) = pipes {
            pipes.pause_client_receiver();
        }
        self.on_data_pipe_ready();
    }

    /// `OnDropChannel`: the server dropped the channel. The adapter closes.
    pub fn on_drop_channel(&self) {
        self.close();
    }

    /// `OnClosingHandshake`: nothing to do.
    pub fn on_closing_handshake(&self) {}

    /// `OnDataPipeReady`: reads as much of the pending frame as the data pipe
    /// has. Called by the watcher, and by `on_data_frame`.
    pub fn on_data_pipe_ready(&self) {
        let (pipes, mut buffer, start) = {
            let mut state = self.state.borrow_mut();
            debug_assert!(state.pending_message_i < state.pending_message.len());
            let buffer = std::mem::take(&mut state.pending_message);
            (state.pipes.clone(), buffer, state.pending_message_i)
        };
        let Some(pipes) = pipes else {
            // The data pipe exists only once the connection is established.
            self.state.borrow_mut().pending_message = buffer;
            return;
        };

        let Some(unread) = buffer.get_mut(start..) else {
            // The index is past the end of the frame, which cannot happen.
            self.state.borrow_mut().pending_message = buffer;
            self.close();
            return;
        };
        let result = pipes.read_data(unread);
        match result {
            PipeRead::Read(actually_read_bytes) => {
                let new_index = start + actually_read_bytes;
                self.state.borrow_mut().pending_message = buffer;
                {
                    let mut state = self.state.borrow_mut();
                    state.pending_message_i = new_index;
                    debug_assert!(new_index <= state.pending_message.len());
                }
                let (complete, finished) = {
                    let state = self.state.borrow();
                    (
                        state.pending_message_i >= state.pending_message.len(),
                        state.pending_message_finished,
                    )
                };
                if !complete {
                    pipes.arm_read_watcher();
                } else {
                    pipes.resume_client_receiver();
                    if finished {
                        self.flush_pending_message();
                    }
                }
            }
            PipeRead::ShouldWait => {
                self.state.borrow_mut().pending_message = buffer;
                pipes.arm_read_watcher();
            }
            PipeRead::Failed(_result) => {
                // "reading WebSocket frame failed".
                self.state.borrow_mut().pending_message = buffer;
                self.close();
            }
        }
    }

    /// `OnMojoPipeDisconnect`. Before the connection is established, this is a
    /// failure. After it, the connection is closed as if TLS had closed.
    pub fn on_mojo_pipe_disconnect(&self) {
        let callback = self.state.borrow_mut().on_tunnel_ready.take();
        if let Some(callback) = callback {
            callback(TunnelResult::Failed, None, ConnectSignalSupport::No);
            // `self` may be invalid now.
            return;
        }

        let closed = self.state.borrow().closed;
        if !closed {
            self.close();
        }
    }

    /// `Close`: marks the adapter closed, drops the client receiver, and tells
    /// the data callback that there is no more data.
    fn close(&self) {
        let (pipes, callback) = {
            let mut state = self.state.borrow_mut();
            debug_assert!(!state.closed);
            state.closed = true;
            (state.pipes.clone(), Rc::clone(&state.on_tunnel_data))
        };
        if let Some(pipes) = pipes {
            pipes.reset_client_receiver();
        }
        callback(None);
        // `self` may be invalid now.
    }

    /// `FlushPendingMessage`: passes the complete message up, and starts the
    /// next one.
    fn flush_pending_message(&self) {
        let (message, callback) = {
            let mut state = self.state.borrow_mut();
            let message = std::mem::take(&mut state.pending_message);
            state.pending_message_i = 0;
            state.pending_message_finished = false;
            (message, Rc::clone(&state.on_tunnel_data))
        };
        callback(Some(&message));
        // `self` may be invalid now.
    }
}

/// Decodes a routing ID header value: exactly `ROUTING_ID_SIZE` bytes of hex.
fn decode_routing_id(value: &str) -> Option<[u8; ROUTING_ID_SIZE]> {
    let bytes = hex_decode(value)?;
    let mut id = [0u8; ROUTING_ID_SIZE];
    if bytes.len() != ROUTING_ID_SIZE {
        return None;
    }
    id.copy_from_slice(&bytes);
    Some(id)
}
