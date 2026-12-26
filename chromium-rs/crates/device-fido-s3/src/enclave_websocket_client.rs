// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/enclave/enclave_websocket_client.h` and `.cc`: the WebSocket
//! connection to the passkey enclave service. It sends one message at a time,
//! and reassembles the response from the frames that the network service
//! delivers through a data pipe.
//!
//! The Mojo parts are the trait [`EnclaveWebSocketTransport`], which the caller
//! implements with the `NetworkContext`, the WebSocket and the data pipe
//! watcher. The C++ handshake and client receivers are bound by the caller,
//! which calls the methods `on_failure`, `on_connection_established`,
//! `on_data_frame`, `on_drop_channel` and `on_closing_handshake` of this type,
//! and `on_mojo_pipe_disconnect` when a pipe disconnects. The data pipe
//! watcher calls `read_from_data_pipe`.
//!
//! The UMA histograms are recorded into a [`Histograms`] that the caller passes
//! in, so that tests can check them.
//!
//! The response callback must not call back into the client. The C++ allows
//! this, because the callback may delete the client. Here the caller owns the
//! client and drops it after the callback.

use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_mojom::bindings::{
    DataPipeConsumer, DataPipeError, DataPipeProducer, PendingReceiver, PendingRemote,
};
use chromium_mojom::services::network::public::mojom::network_context::{
    kWebSocketOptionBlockAllCookies, kWebSocketOptionMaximumPriority, NetworkContext,
};
use chromium_mojom::services::network::public::mojom::websocket::{
    WebSocket, WebSocketClient, WebSocketMessageType,
};
use device_fido_s1::network_context_factory::NetworkContextFactory;
use net_http_s1::http_request_headers::AUTHORIZATION;
use url_s2::gurl::GURL;

/// `kEnclaveSendCookiesSwitch`: the command line switch that lets the
/// connection send cookies.
pub const ENCLAVE_SEND_COOKIES_SWITCH: &str = "enclave-send-cookies";
/// `kEnclaveWebSocketProtocol`.
pub const ENCLAVE_WEB_SOCKET_PROTOCOL: &str = "cloudauthenticator";
/// `kMaxIncomingMessageSize`: the largest response that is accepted.
pub const MAX_INCOMING_MESSAGE_SIZE: usize = 1 << 20;

/// `EnclaveWebSocketClient::SocketStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SocketStatus {
    Ok,
    Error,
    SocketClosed,
}

/// `EnclaveWebSocketClient::OnResponseCallback`.
pub type OnResponseCallback = Box<dyn FnMut(SocketStatus, Vec<u8>)>;

/// The arguments of `CreateWebSocket()` that the client chooses. The other
/// arguments are fixed by the C++ code: no storage access, an internal
/// request isolation info for the origin of the service URL, the browser as
/// the originating process, the default client security state, no Mojo
/// observers or header client, the no-op network restrictions id, and an
/// unknown target address space and network. The caller passes them on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebSocketRequest {
    pub url: GURL,
    pub requested_protocols: Vec<String>,
    /// `Authorization` and, if there is one, `Reauthentication`.
    pub additional_headers: Vec<(String, String)>,
    /// `kWebSocketOptionMaximumPriority`, and `kWebSocketOptionBlockAllCookies`
    /// unless cookies are sent.
    pub options: u32,
}

/// The Mojo operations that the client needs. See the module documentation.
pub trait EnclaveWebSocketTransport {
    /// `network_context_factory_.Run()->CreateWebSocket(...)`. `context` is
    /// `None` where the factory returns a null pointer.
    fn create_web_socket(
        &self,
        context: Option<Rc<dyn NetworkContext>>,
        request: &WebSocketRequest,
    );

    /// `websocket_.Bind(socket)`.
    fn bind_websocket(&self, socket: PendingRemote<dyn WebSocket>);

    /// `client_receiver_.Bind(client_receiver)`.
    fn bind_client_receiver(&self, client_receiver: PendingReceiver<dyn WebSocketClient>);

    /// `readable_watcher_.Watch(...)`, for the readable signal. Returns whether
    /// it succeeded.
    fn watch_readable(&self) -> bool;

    /// `readable_watcher_.ArmOrNotify()`.
    fn arm_or_notify_readable(&self);

    /// `websocket_->SendMessage(BINARY, data_len)`.
    fn send_binary_message(&self, data_len: u64);

    /// `websocket_->StartReceiving()`.
    fn start_receiving(&self);

    /// `client_receiver_.Pause()`.
    fn pause_client_receiver(&self);

    /// `client_receiver_.Resume()`.
    fn resume_client_receiver(&self);

    /// `client_receiver_.reset()`.
    fn reset_client_receiver(&self);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Initialized,
    Connecting,
    Open,
    Disconnected,
}

/// `EnclaveWebSocketClient`.
pub struct EnclaveWebSocketClient {
    transport: Rc<dyn EnclaveWebSocketTransport>,
    state: State,
    service_url: GURL,
    access_token: String,
    reauthentication_token: Option<String>,
    network_context_factory: NetworkContextFactory,
    on_response: OnResponseCallback,
    histograms: Histograms,
    send_cookies: bool,
    /// `pending_read_data_`: a partial message that is being reassembled. Its
    /// length is the size that the frames announced.
    pending_read_data: Vec<u8>,
    /// `pending_read_data_index_`: the number of valid bytes of
    /// `pending_read_data`.
    pending_read_data_index: usize,
    /// `pending_read_finished_`: true when `on_data_frame` was called with
    /// `finish`, so that the whole message has arrived.
    pending_read_finished: bool,
    /// `pending_write_data_`: a message that waits until the socket is open.
    pending_write_data: Option<Vec<u8>>,
    websocket_bound: bool,
    readable: Option<DataPipeConsumer>,
    writable: Option<DataPipeProducer>,
}

impl EnclaveWebSocketClient {
    /// `EnclaveWebSocketClient::EnclaveWebSocketClient()`. `send_cookies` is
    /// whether the command line has `--enclave-send-cookies`. C++ reads that
    /// switch when it connects. Here it is read once, when the client is made.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        transport: Rc<dyn EnclaveWebSocketTransport>,
        service_url: GURL,
        access_token: String,
        reauthentication_token: Option<String>,
        network_context_factory: NetworkContextFactory,
        on_response: OnResponseCallback,
        histograms: Histograms,
        send_cookies: bool,
    ) -> Self {
        Self {
            transport,
            state: State::Initialized,
            service_url,
            access_token,
            reauthentication_token,
            network_context_factory,
            on_response,
            histograms,
            send_cookies,
            pending_read_data: Vec::new(),
            pending_read_data_index: 0,
            pending_read_finished: false,
            pending_write_data: None,
            websocket_bound: false,
            readable: None,
            writable: None,
        }
    }

    /// `EnclaveWebSocketClient::Write()`. Sends a message to the service. The
    /// response goes to the callback.
    pub fn write(&mut self, data: &[u8]) {
        if self.state == State::Disconnected
            || u64::try_from(data.len()).is_ok_and(|len| len > u64::from(u32::MAX))
        {
            // FIDO_LOG(ERROR) "Invalid WebSocket write."
            self.close_pipe(SocketStatus::Error);
            return;
        }
        if self.state == State::Initialized {
            self.connect();
        }
        if self.state != State::Open {
            self.pending_write_data = Some(data.to_vec());
            return;
        }
        self.internal_write(data);
    }

    /// `EnclaveWebSocketClient::Connect()`.
    fn connect(&mut self) {
        // A disconnect handler is used so that the request can be completed in
        // the event of an unexpected disconnection from the network service.
        // The caller binds it.
        self.state = State::Connecting;
        let mut additional_headers = vec![(
            String::from_utf8_lossy(AUTHORIZATION).into_owned(),
            format!("Bearer {}", self.access_token),
        )];
        if let Some(reauthentication_token) = &self.reauthentication_token {
            additional_headers.push((
                "Reauthentication".to_owned(),
                reauthentication_token.clone(),
            ));
        }
        let mut options = kWebSocketOptionMaximumPriority;
        if !self.send_cookies {
            options |= kWebSocketOptionBlockAllCookies;
        }
        let request = WebSocketRequest {
            url: self.service_url.clone(),
            requested_protocols: vec![ENCLAVE_WEB_SOCKET_PROTOCOL.to_owned()],
            additional_headers,
            options,
        };
        let context = (self.network_context_factory)();
        self.transport.create_web_socket(context, &request);
    }

    /// `EnclaveWebSocketClient::InternalWrite()`.
    fn internal_write(&mut self, data: &[u8]) {
        assert!(self.state == State::Open);
        self.transport
            .send_binary_message(u64::try_from(data.len()).unwrap_or(u64::MAX));
        let written = match &self.writable {
            Some(writable) => write_all_data(writable, data),
            None => false,
        };
        if !written {
            // FIDO_LOG(ERROR) "Failed to write to WebSocket."
            self.close_pipe(SocketStatus::Error);
        }
    }

    /// `EnclaveWebSocketClient::OnOpeningHandshakeStarted()`. Only checks the
    /// sequence in C++, so this does nothing here.
    pub fn on_opening_handshake_started(&mut self) {}

    /// `EnclaveWebSocketClient::OnFailure()`.
    pub fn on_failure(&mut self, message: &str, net_error: i32, response_code: i32) {
        // FIDO_LOG(ERROR) "Enclave service connection failed" with the message.
        let sample = if response_code > 0 {
            response_code
        } else {
            net_error
        };
        self.histograms.record(
            "WebAuthentication.Enclave.HttpStatusOrNetError",
            i64::from(sample),
        );
        let _ = message;
        self.close_pipe(SocketStatus::Error);
    }

    /// `EnclaveWebSocketClient::OnConnectionEstablished()`. The response
    /// headers are not used.
    pub fn on_connection_established(
        &mut self,
        socket: PendingRemote<dyn WebSocket>,
        client_receiver: PendingReceiver<dyn WebSocketClient>,
        readable: DataPipeConsumer,
        writable: DataPipeProducer,
    ) {
        assert!(!self.websocket_bound);
        assert!(self.state == State::Connecting);
        // The same order as the C++: the socket, the readable pipe and its
        // watcher, the writable pipe, then the client receiver.
        self.transport.bind_websocket(socket);
        self.websocket_bound = true;
        self.readable = Some(readable);
        assert!(self.transport.watch_readable());
        self.writable = Some(writable);
        self.transport.bind_client_receiver(client_receiver);
        // The caller turns the handshake disconnect handler into a no-op, and
        // the client disconnect handler into `on_mojo_pipe_disconnect`.
        self.transport.start_receiving();
        self.state = State::Open;
        if let Some(write_data) = self.pending_write_data.take() {
            self.internal_write(&write_data);
        }
    }

    /// `EnclaveWebSocketClient::OnDataFrame()`. The data is read later from
    /// the data pipe. `data_len` is the length of the frame.
    pub fn on_data_frame(
        &mut self,
        finish: bool,
        message_type: WebSocketMessageType,
        data_len: u64,
    ) {
        assert!(self.state == State::Open);
        assert_eq!(self.pending_read_data_index, self.pending_read_data.len());
        assert!(!self.pending_read_finished);
        if data_len == 0 {
            if finish {
                self.process_completed_response();
            }
            return;
        }
        let old_size = self.pending_read_data_index;
        // The length comes from the network, so it is checked before it
        // decides how much memory is used.
        let new_size = u64::try_from(old_size)
            .ok()
            .and_then(|old| old.checked_add(data_len));
        let valid_type = matches!(
            message_type,
            WebSocketMessageType::BINARY | WebSocketMessageType::CONTINUATION
        );
        let new_size = match new_size {
            Some(new_size)
                if valid_type
                    && data_len <= u64::from(u32::MAX)
                    && new_size <= MAX_INCOMING_MESSAGE_SIZE as u64 =>
            {
                new_size as usize
            }
            _ => {
                // FIDO_LOG(ERROR) "Invalid WebSocket frame".
                self.close_pipe(SocketStatus::Error);
                return;
            }
        };
        self.pending_read_data.resize(new_size, 0);
        self.pending_read_finished = finish;
        self.transport.pause_client_receiver();
        self.read_from_data_pipe();
    }

    /// `EnclaveWebSocketClient::OnDropChannel()`.
    pub fn on_drop_channel(&mut self, was_clean: bool, code: u16, reason: &str) {
        let _ = (was_clean, reason);
        assert!(self.state == State::Open || self.state == State::Connecting);
        self.histograms.record(
            "WebAuthentication.Enclave.WebSocketCloseCode",
            i64::from(code),
        );
        self.close_pipe(SocketStatus::SocketClosed);
    }

    /// `EnclaveWebSocketClient::OnClosingHandshake()`.
    pub fn on_closing_handshake(&mut self) {}

    /// `EnclaveWebSocketClient::ReadFromDataPipe()`. The data pipe watcher
    /// calls this when the pipe is readable.
    pub fn read_from_data_pipe(&mut self) {
        assert!(self.pending_read_data_index < self.pending_read_data.len());
        let want = self.pending_read_data.len() - self.pending_read_data_index;
        let result = match &self.readable {
            Some(readable) => readable.read(want),
            None => Err(DataPipeError::Closed),
        };
        match result {
            Ok(chunk) => {
                let end = self.pending_read_data_index + chunk.len();
                // `chunk` holds at most `want` bytes, so `end` is in range.
                if let Some(dest) = self
                    .pending_read_data
                    .get_mut(self.pending_read_data_index..end)
                {
                    dest.copy_from_slice(&chunk);
                }
                self.pending_read_data_index = end;
                if self.pending_read_data_index < self.pending_read_data.len() {
                    self.transport.arm_or_notify_readable();
                } else {
                    self.transport.resume_client_receiver();
                    if self.pending_read_finished {
                        self.process_completed_response();
                    }
                }
            }
            Err(DataPipeError::ShouldWait) => self.transport.arm_or_notify_readable(),
            Err(DataPipeError::Closed) => {
                // FIDO_LOG(ERROR) "Reading WebSocket frame failed".
                self.close_pipe(SocketStatus::Error);
            }
        }
    }

    /// `EnclaveWebSocketClient::ProcessCompletedResponse()`.
    fn process_completed_response(&mut self) {
        let pending_read_data = std::mem::take(&mut self.pending_read_data);
        self.pending_read_data_index = 0;
        self.pending_read_finished = false;
        (self.on_response)(SocketStatus::Ok, pending_read_data);
    }

    /// `EnclaveWebSocketClient::ClosePipe()`.
    fn close_pipe(&mut self, status: SocketStatus) {
        if self.state == State::Disconnected {
            return;
        }
        self.state = State::Disconnected;
        self.transport.reset_client_receiver();
        self.pending_write_data = None;
        self.pending_read_data_index = 0;
        self.pending_read_finished = false;
        self.pending_read_data.clear();
        (self.on_response)(status, Vec::new());
    }

    /// `EnclaveWebSocketClient::OnMojoPipeDisconnect()`. The caller calls this
    /// when a Mojo pipe disconnects.
    pub fn on_mojo_pipe_disconnect(&mut self) {
        self.close_pipe(SocketStatus::SocketClosed);
    }
}

/// `mojo::ScopedDataPipeProducerHandle::WriteAllData()`. The C++ waits until
/// all the data is written. A single thread cannot wait, so a pipe that is full
/// fails here, which closes the connection as the C++ does on any failure.
fn write_all_data(writable: &DataPipeProducer, mut data: &[u8]) -> bool {
    while !data.is_empty() {
        match writable.write(data) {
            Ok(written) if written > 0 => {
                data = data.get(written..).unwrap_or_default();
            }
            _ => return false,
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// Records the calls to the transport.
    #[derive(Default)]
    struct FakeTransport {
        calls: RefCell<Vec<&'static str>>,
    }

    impl EnclaveWebSocketTransport for FakeTransport {
        fn create_web_socket(
            &self,
            _context: Option<Rc<dyn NetworkContext>>,
            _request: &WebSocketRequest,
        ) {
            self.calls.borrow_mut().push("create_web_socket");
        }

        fn bind_websocket(&self, _socket: PendingRemote<dyn WebSocket>) {
            self.calls.borrow_mut().push("bind_websocket");
        }

        fn bind_client_receiver(&self, _client_receiver: PendingReceiver<dyn WebSocketClient>) {
            self.calls.borrow_mut().push("bind_client_receiver");
        }

        fn watch_readable(&self) -> bool {
            true
        }

        fn arm_or_notify_readable(&self) {
            self.calls.borrow_mut().push("arm");
        }

        fn send_binary_message(&self, _data_len: u64) {
            self.calls.borrow_mut().push("send");
        }

        fn start_receiving(&self) {
            self.calls.borrow_mut().push("start_receiving");
        }

        fn pause_client_receiver(&self) {
            self.calls.borrow_mut().push("pause");
        }

        fn resume_client_receiver(&self) {
            self.calls.borrow_mut().push("resume");
        }

        fn reset_client_receiver(&self) {
            self.calls.borrow_mut().push("reset");
        }
    }

    fn make_client(histograms: Histograms) -> (EnclaveWebSocketClient, Rc<FakeTransport>) {
        let transport = Rc::new(FakeTransport::default());
        let no_context: NetworkContextFactory = Rc::new(|| None);
        let client = EnclaveWebSocketClient::new(
            transport.clone(),
            url_parse_s1::gurl("https://example.com"),
            "access_token".to_owned(),
            None,
            no_context,
            Box::new(|_, _| {}),
            histograms,
            false,
        );
        (client, transport)
    }

    #[test]
    fn on_drop_channel_logs_histogram() {
        let histograms = Histograms::default();
        let (mut client, _transport) = make_client(histograms.clone());
        client.write(&[1, 2, 3]);
        client.on_drop_channel(true, 1000, "Normal Closure");
        assert_eq!(
            vec![1000],
            histograms.samples("WebAuthentication.Enclave.WebSocketCloseCode")
        );
    }

    #[test]
    fn on_failure_logs_histogram() {
        let histograms = Histograms::default();
        let (mut client, _transport) = make_client(histograms.clone());
        client.on_failure("Failed to connect", -105, 0);
        assert_eq!(
            vec![-105],
            histograms.samples("WebAuthentication.Enclave.HttpStatusOrNetError")
        );
        client.on_failure("Forbidden", 0, 403);
        assert_eq!(
            1,
            histograms.count("WebAuthentication.Enclave.HttpStatusOrNetError", 403)
        );
    }
}
