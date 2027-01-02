// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/devtools/device/adb/adb_client_socket.{h,cc}`.
//!
//! The C++ objects delete themselves when their last callback runs. Here each
//! object is an `Rc<RefCell<AdbClientSocket>>`. A socket operation that is
//! pending holds a strong reference until its callback runs, and the last
//! callback drops it. Callbacks never run while the `RefCell` is borrowed.
//!
//! The TCP socket is made by an [`AdbSocketFactory`], because the crate has no
//! platform TCP socket. The C++ constructor passes no network handle and no
//! resolver, and the factory gets the same address list.

use std::cell::RefCell;
use std::rc::Rc;

use net_base_s1::ip_address::IPAddress;
use net_base_s2::net_error_list::{
    ERR_CONNECTION_CLOSED, ERR_FAILED, ERR_INVALID_ARGUMENT, ERR_IO_PENDING, ERR_MSG_TOO_BIG,
    ERR_SOCKET_NOT_CONNECTED, OK,
};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::address_list::AddressList;
use net_base_s4::io_buffer::{FillOnceIOBuffer, IOBuffer, StringIOBuffer};
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};
use net_socket_s1::stream_socket::StreamSocket;

/// `kBufferSize`: the size of each read.
const K_BUFFER_SIZE: usize = 16 * 1024;
/// `kOkayResponse`.
const K_OKAY_RESPONSE: &[u8] = b"OKAY";
/// `kLocalhost`.
const K_LOCALHOST: &str = "127.0.0.1";

/// The traffic annotation of the ADB commands.
const TRAFFIC_ANNOTATION: NetworkTrafficAnnotationTag =
    define_network_traffic_annotation(StringLiteralToHash::new("adb_client_socket"), "");

/// Gets the net error (or `OK`) and the response bytes of one command.
/// Response data is bytes, not text, so it is a `Vec<u8>`.
pub type CommandCallback = Box<dyn FnOnce(i32, Vec<u8>)>;

/// Gets the result and the connected socket. The socket is `None` on error.
pub type SocketCallback = Box<dyn FnOnce(i32, Option<Box<dyn StreamSocket>>)>;

/// Makes the TCP client socket of the ADB client. It replaces
/// `new net::TCPClientSocket(...)` of the C++ code. The socket is not
/// connected yet.
pub trait AdbSocketFactory {
    /// Creates a TCP client socket for `address_list`. It connects later, with
    /// [`StreamSocket::connect`].
    fn create_tcp_client_socket(&self, address_list: AddressList) -> Box<dyn StreamSocket>;
}

/// What the socket is for. The top-level callback is kept here, as in C++.
enum Flow {
    /// `AdbTransportSocket`: connects to a device and gives its socket.
    Transport {
        serial: String,
        socket_name: String,
        callback: Option<SocketCallback>,
    },
    /// `AdbQuerySocket`: sends each query in turn and gives the last response.
    Query {
        queries: Vec<String>,
        current_query: usize,
        callback: Option<CommandCallback>,
    },
}

/// The state of `AdbClientSocket` and of its two subclasses.
pub struct AdbClientSocket {
    /// `socket_`: the socket to the local ADB server.
    socket: Option<Box<dyn StreamSocket>>,
    /// `connect_callback_`.
    connect_callback: Option<CompletionOnceCallback>,
    /// `host_`.
    host: String,
    /// `port_`. The C++ type is `int`, and it is cut to 16 bits when used.
    port: i32,
    factory: Rc<dyn AdbSocketFactory>,
    flow: Flow,
}

/// `base::SplitOnceCallback`. The socket keeps one half, and the caller keeps
/// the other for a result that comes back at once.
struct SplitOnce<T>(Rc<RefCell<Option<T>>>);

impl<T> SplitOnce<T> {
    fn new(value: T) -> Self {
        Self(Rc::new(RefCell::new(Some(value))))
    }

    fn handle(&self) -> Self {
        Self(Rc::clone(&self.0))
    }

    fn take(&self) -> Option<T> {
        self.0.borrow_mut().take()
    }
}

/// `AdbClientSocket::AdbQuery`. Sends the `|`-separated `query` and gives the
/// response of the last query. Queries that are empty are skipped.
pub fn adb_query(
    factory: Rc<dyn AdbSocketFactory>,
    port: i32,
    query: &str,
    callback: CommandCallback,
) {
    let queries: Vec<String> = query
        .split('|')
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect();
    let is_empty = queries.is_empty();
    let this = new_socket(
        factory,
        port,
        Flow::Query {
            queries,
            current_query: 0,
            callback: Some(callback),
        },
    );
    if is_empty {
        check_net_result_or_die(&this, ERR_INVALID_ARGUMENT);
        return;
    }
    let rc = Rc::clone(&this);
    connect(&this, Box::new(move |result| query_send_next(&rc, result)));
}

/// `AdbClientSocket::TransportQuery`. Connects to the device `serial` and opens
/// `socket_name` on it. The callback gets the connected socket.
pub fn transport_query(
    factory: Rc<dyn AdbSocketFactory>,
    port: i32,
    serial: &str,
    socket_name: &str,
    callback: SocketCallback,
) {
    let this = new_socket(
        factory,
        port,
        Flow::Transport {
            serial: serial.to_string(),
            socket_name: socket_name.to_string(),
            callback: Some(callback),
        },
    );
    let rc = Rc::clone(&this);
    connect(
        &this,
        Box::new(move |result| transport_on_connected(&rc, result)),
    );
}

/// `EncodeMessage`: four upper case hex digits of the length, then the message.
///
/// # Panics
///
/// Panics if the message is longer than `0xffff` bytes, as the C++ `CHECK` does.
fn encode_message(message: &str) -> Vec<u8> {
    let length = message.len();
    assert!(length <= 0xffff, "ADB message is too long");
    let mut result = format!("{length:04X}").into_bytes();
    result.extend_from_slice(message.as_bytes());
    result
}

/// `base::HexStringToInt`. One `-` or `+` may come first, then `0x` or `0X` if
/// more than two characters follow it, then hex digits. Whitespace before the
/// sign makes the input invalid. Returns `None` for invalid input, and for a
/// value that does not fit in `i32`.
fn hex_string_to_int(input: &[u8]) -> Option<i32> {
    let is_space = |byte: u8| matches!(byte, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r');
    let skipped = input.iter().take_while(|&&byte| is_space(byte)).count();
    let leading_space = skipped > 0;
    let mut rest = input.get(skipped..).unwrap_or_default();
    let mut negative = false;
    if let Some((&first, tail)) = rest.split_first() {
        if first == b'-' {
            negative = true;
            rest = tail;
        } else if first == b'+' {
            rest = tail;
        }
    }
    if leading_space {
        return None;
    }
    if rest.len() > 2 && (rest.starts_with(b"0x") || rest.starts_with(b"0X")) {
        rest = rest.get(2..).unwrap_or_default();
    }
    if rest.is_empty() {
        return None;
    }
    let mut value: i64 = 0;
    for &byte in rest {
        let digit = i64::from(char::from(byte).to_digit(16)?);
        value = value.checked_mul(16)?.checked_add(digit)?;
        if value > i64::from(i32::MAX) + 1 {
            return None;
        }
    }
    let signed = if negative { -value } else { value };
    i32::try_from(signed).ok()
}

fn new_socket(
    factory: Rc<dyn AdbSocketFactory>,
    port: i32,
    flow: Flow,
) -> Rc<RefCell<AdbClientSocket>> {
    Rc::new(RefCell::new(AdbClientSocket {
        socket: None,
        connect_callback: None,
        host: K_LOCALHOST.to_string(),
        port,
        factory,
        flow,
    }))
}

/// `AdbClientSocket::Connect`. Calls `callback` at once if the address is not
/// valid or if the socket does not return `ERR_IO_PENDING`.
fn connect(this: &Rc<RefCell<AdbClientSocket>>, callback: CompletionOnceCallback) {
    let mut ip_address = IPAddress::default();
    let host = this.borrow().host.clone();
    if !ip_address.assign_from_ip_literal(&host) {
        callback(ERR_FAILED);
        return;
    }
    let result = {
        let mut me = this.borrow_mut();
        let addresses = AddressList::create_from_ip_address(&ip_address, me.port as u16);
        let socket = me.factory.create_tcp_client_socket(addresses);
        me.socket = Some(socket);
        me.connect_callback = Some(callback);
        let rc = Rc::clone(this);
        let connect_callback: CompletionOnceCallback =
            Box::new(move |result| run_connect_callback(&rc, result));
        match me.socket.as_mut() {
            Some(socket) => socket.connect(connect_callback),
            None => ERR_SOCKET_NOT_CONNECTED,
        }
    };
    if result != ERR_IO_PENDING {
        run_connect_callback(this, result);
    }
}

/// `AdbClientSocket::RunConnectCallback`.
fn run_connect_callback(this: &Rc<RefCell<AdbClientSocket>>, result: i32) {
    let callback = this.borrow_mut().connect_callback.take();
    if let Some(callback) = callback {
        callback(result);
    }
}

/// Starts a write on the socket. Returns the result, which is `ERR_IO_PENDING`
/// if the socket will call back later.
fn socket_write(
    this: &Rc<RefCell<AdbClientSocket>>,
    buffer: Rc<dyn IOBuffer>,
    size: i32,
    callback: CompletionOnceCallback,
) -> i32 {
    let mut me = this.borrow_mut();
    match me.socket.as_mut() {
        Some(socket) => socket.write(buffer, size, callback, &TRAFFIC_ANNOTATION),
        None => ERR_SOCKET_NOT_CONNECTED,
    }
}

/// Starts a read on the socket. See [`socket_write`].
fn socket_read(
    this: &Rc<RefCell<AdbClientSocket>>,
    buffer: Rc<dyn IOBuffer>,
    size: i32,
    callback: CompletionOnceCallback,
) -> i32 {
    let mut me = this.borrow_mut();
    match me.socket.as_mut() {
        Some(socket) => socket.read(buffer, size, callback),
        None => ERR_SOCKET_NOT_CONNECTED,
    }
}

/// `AdbClientSocket::SendCommand`: writes the length-prefixed `command`, then
/// reads the response with `read_response`.
fn send_command(
    this: &Rc<RefCell<AdbClientSocket>>,
    command: &str,
    is_void: bool,
    callback: CommandCallback,
) {
    let request: Rc<dyn IOBuffer> = Rc::new(StringIOBuffer::new(encode_message(command)));
    let size = request.size();
    let split = SplitOnce::new(callback);
    let handle = split.handle();
    let rc = Rc::clone(this);
    let write_callback: CompletionOnceCallback = Box::new(move |result| {
        if let Some(callback) = handle.take() {
            read_response(&rc, callback, is_void, result);
        }
    });
    let result = socket_write(this, request, size, write_callback);
    if result != ERR_IO_PENDING {
        if let Some(callback) = split.take() {
            read_response(this, callback, is_void, result);
        }
    }
}

/// `AdbClientSocket::ReadResponse`.
fn read_response(
    this: &Rc<RefCell<AdbClientSocket>>,
    callback: CommandCallback,
    is_void: bool,
    result: i32,
) {
    if result < 0 {
        callback(result, b"IO error".to_vec());
        return;
    }
    let buffer = Rc::new(FillOnceIOBuffer::new(K_BUFFER_SIZE));
    let split = SplitOnce::new(callback);
    let handle = split.handle();
    let rc = Rc::clone(this);
    let header_buffer = Rc::clone(&buffer);
    let read_callback: CompletionOnceCallback = Box::new(move |result| {
        if let Some(callback) = handle.take() {
            on_response_header(&rc, callback, is_void, header_buffer, result);
        }
    });
    let read_result = socket_read(
        this,
        Rc::clone(&buffer) as Rc<dyn IOBuffer>,
        K_BUFFER_SIZE as i32,
        read_callback,
    );
    if read_result != ERR_IO_PENDING {
        if let Some(callback) = split.take() {
            on_response_header(this, callback, is_void, buffer, read_result);
        }
    }
}

/// `AdbClientSocket::OnResponseHeader`: checks the `OKAY` status.
fn on_response_header(
    this: &Rc<RefCell<AdbClientSocket>>,
    callback: CommandCallback,
    is_void: bool,
    buffer: Rc<FillOnceIOBuffer>,
    result: i32,
) {
    if result <= 0 {
        let error = if result == 0 {
            ERR_CONNECTION_CLOSED
        } else {
            result
        };
        callback(error, b"IO error".to_vec());
        return;
    }
    let data = buffer.first(result as usize).to_vec();
    if result < 4 {
        let mut message = b"Response is too short: ".to_vec();
        message.extend_from_slice(&data);
        callback(ERR_FAILED, message);
        return;
    }
    if !data.starts_with(K_OKAY_RESPONSE) {
        callback(ERR_FAILED, data);
        return;
    }
    // Trim OKAY.
    let rest = data.get(4..).unwrap_or_default().to_vec();
    if is_void {
        callback(OK, rest);
    } else {
        on_response_data(this, callback, rest, buffer, -1, 0);
    }
}

/// `AdbClientSocket::OnResponseData`. `bytes_left` is -1 until the four hex
/// digits of the length have been read. `result` is the number of bytes that
/// the last read put into `buffer`.
fn on_response_data(
    this: &Rc<RefCell<AdbClientSocket>>,
    callback: CommandCallback,
    response: Vec<u8>,
    buffer: Rc<FillOnceIOBuffer>,
    bytes_left: i32,
    result: i32,
) {
    if result < 0 {
        callback(result, b"IO error".to_vec());
        return;
    }
    let mut new_response = response;
    new_response.extend_from_slice(buffer.first(result as usize));

    let mut bytes_left = bytes_left;
    if bytes_left == -1 {
        // First read the response header.
        if let Some(payload_length) = new_response.get(..4).and_then(hex_string_to_int) {
            new_response = new_response.get(4..).unwrap_or_default().to_vec();
            // The C++ subtraction is done in size_t and then stored in an int.
            // The wrapping cast does the same.
            let length = i64::try_from(new_response.len()).unwrap_or(i64::MAX);
            bytes_left = (i64::from(payload_length) - length) as i32;
        }
    } else {
        bytes_left = bytes_left.wrapping_sub(result);
    }

    if bytes_left == 0 {
        callback(OK, new_response);
        return;
    }

    // Read the tail.
    let next_buffer = Rc::new(FillOnceIOBuffer::new(K_BUFFER_SIZE));
    let split = SplitOnce::new((callback, new_response));
    let handle = split.handle();
    let rc = Rc::clone(this);
    let read_buffer = Rc::clone(&next_buffer);
    let read_callback: CompletionOnceCallback = Box::new(move |result| {
        if let Some((callback, response)) = handle.take() {
            on_response_data(&rc, callback, response, read_buffer, bytes_left, result);
        }
    });
    let read_result = socket_read(
        this,
        Rc::clone(&next_buffer) as Rc<dyn IOBuffer>,
        K_BUFFER_SIZE as i32,
        read_callback,
    );
    if read_result > 0 {
        if let Some((callback, response)) = split.take() {
            on_response_data(
                this,
                callback,
                response,
                next_buffer,
                bytes_left,
                read_result,
            );
        }
    } else if read_result != ERR_IO_PENDING {
        if let Some((callback, response)) = split.take() {
            callback(OK, response);
        }
    }
}

/// `AdbClientSocket::CheckNetResultOrDie`, for the top-level callback. If
/// `result` is an error, gives it to the callback and returns false.
fn check_net_result_or_die(this: &Rc<RefCell<AdbClientSocket>>, result: i32) -> bool {
    if result >= 0 {
        return true;
    }
    let finish: Option<Box<dyn FnOnce()>> = {
        let mut me = this.borrow_mut();
        match &mut me.flow {
            Flow::Transport { callback, .. } => callback
                .take()
                .map(|callback| -> Box<dyn FnOnce()> { Box::new(move || callback(result, None)) }),
            Flow::Query { callback, .. } => callback.take().map(|callback| -> Box<dyn FnOnce()> {
                Box::new(move || callback(result, Vec::new()))
            }),
        }
    };
    if let Some(finish) = finish {
        finish();
    }
    false
}

/// `AdbTransportSocket::OnConnected`.
fn transport_on_connected(this: &Rc<RefCell<AdbClientSocket>>, result: i32) {
    if !check_net_result_or_die(this, result) {
        return;
    }
    let serial = match &this.borrow().flow {
        Flow::Transport { serial, .. } => serial.clone(),
        Flow::Query { .. } => String::new(),
    };
    // StringPrintf with `serial.c_str()` stops at the first NUL byte.
    let serial = serial.split('\0').next().unwrap_or_default();
    let command = format!("host:transport:{serial}");
    let rc = Rc::clone(this);
    send_command(
        this,
        &command,
        true,
        Box::new(move |result: i32, _response: Vec<u8>| {
            transport_send_local_abstract(&rc, result);
        }),
    );
}

/// `AdbTransportSocket::SendLocalAbstract`.
fn transport_send_local_abstract(this: &Rc<RefCell<AdbClientSocket>>, result: i32) {
    if !check_net_result_or_die(this, result) {
        return;
    }
    let socket_name = match &this.borrow().flow {
        Flow::Transport { socket_name, .. } => socket_name.clone(),
        Flow::Query { .. } => String::new(),
    };
    let rc = Rc::clone(this);
    send_command(
        this,
        &socket_name,
        true,
        Box::new(move |result: i32, _response: Vec<u8>| {
            transport_on_socket_available(&rc, result);
        }),
    );
}

/// `AdbTransportSocket::OnSocketAvailable`: gives the socket to the callback.
fn transport_on_socket_available(this: &Rc<RefCell<AdbClientSocket>>, result: i32) {
    if !check_net_result_or_die(this, result) {
        return;
    }
    let (callback, socket) = {
        let mut me = this.borrow_mut();
        let callback = match &mut me.flow {
            Flow::Transport { callback, .. } => callback.take(),
            Flow::Query { .. } => None,
        };
        (callback, me.socket.take())
    };
    if let Some(callback) = callback {
        callback(OK, socket);
    }
}

/// `AdbQuerySocket::SendNextQuery`.
fn query_send_next(this: &Rc<RefCell<AdbClientSocket>>, result: i32) {
    if !check_net_result_or_die(this, result) {
        return;
    }
    let (query, is_void) = match &this.borrow().flow {
        Flow::Query {
            queries,
            current_query,
            ..
        } => (
            queries.get(*current_query).cloned().unwrap_or_default(),
            *current_query + 1 < queries.len(),
        ),
        Flow::Transport { .. } => (String::new(), false),
    };
    if query.len() > 0xFFFF {
        check_net_result_or_die(this, ERR_MSG_TOO_BIG);
        return;
    }
    let rc = Rc::clone(this);
    send_command(
        this,
        &query,
        is_void,
        Box::new(move |result: i32, response: Vec<u8>| {
            query_on_response(&rc, result, response);
        }),
    );
}

/// `AdbQuerySocket::OnResponse`.
fn query_on_response(this: &Rc<RefCell<AdbClientSocket>>, result: i32, response: Vec<u8>) {
    let more = match &mut this.borrow_mut().flow {
        Flow::Query {
            queries,
            current_query,
            ..
        } => {
            *current_query += 1;
            *current_query < queries.len()
        }
        Flow::Transport { .. } => false,
    };
    if more {
        query_send_next(this, result);
        return;
    }
    let callback = match &mut this.borrow_mut().flow {
        Flow::Query { callback, .. } => callback.take(),
        Flow::Transport { .. } => None,
    };
    if let Some(callback) = callback {
        callback(result, response);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s2::ip_endpoint::IPEndPoint;
    use net_base_s2::net_error_list::ERR_CONNECTION_RESET;
    use net_extras_s1::net_log_with_source::NetLogWithSource;
    use net_socket_s1::socket::{Socket, SocketBase};
    use net_socket_s1::socket_tag::SocketTag;
    use net_socket_s1::stream_socket::BeforeConnectCallback;
    use net_ssl_s1::next_proto::NextProto;
    use net_ssl_s1::ssl_info::SSLInfo;
    use std::collections::VecDeque;

    /// One scripted answer of the fake socket to a read.
    #[derive(Clone)]
    enum Step {
        /// The bytes come back at once.
        Data(Vec<u8>),
        /// A net error, or 0 for the end of the data.
        Result(i32),
        /// The bytes come back when the test calls `complete_pending`.
        Pending(Vec<u8>),
    }

    #[derive(Default)]
    struct FakeState {
        written: Vec<u8>,
        reads: VecDeque<Step>,
        pending: Option<(Rc<dyn IOBuffer>, CompletionOnceCallback, Vec<u8>)>,
        connects: usize,
    }

    struct FakeSocket {
        state: Rc<RefCell<FakeState>>,
        base: SocketBase,
        net_log: NetLogWithSource<'static>,
    }

    impl Socket for FakeSocket {
        fn base(&self) -> &SocketBase {
            &self.base
        }

        fn base_mut(&mut self) -> &mut SocketBase {
            &mut self.base
        }

        fn read(
            &mut self,
            buf: Rc<dyn IOBuffer>,
            _buf_len: i32,
            callback: CompletionOnceCallback,
        ) -> i32 {
            let step = self.state.borrow_mut().reads.pop_front();
            match step {
                None => 0,
                Some(Step::Result(result)) => result,
                Some(Step::Data(bytes)) => {
                    let len = i32::try_from(bytes.len()).unwrap_or(i32::MAX);
                    buf.fill(&bytes);
                    len
                }
                Some(Step::Pending(bytes)) => {
                    self.state.borrow_mut().pending = Some((buf, callback, bytes));
                    ERR_IO_PENDING
                }
            }
        }

        fn write(
            &mut self,
            buf: Rc<dyn IOBuffer>,
            buf_len: i32,
            _callback: CompletionOnceCallback,
            _traffic_annotation: &NetworkTrafficAnnotationTag,
        ) -> i32 {
            self.state
                .borrow_mut()
                .written
                .extend_from_slice(buf.first(buf_len as usize));
            buf_len
        }

        fn set_receive_buffer_size(&mut self, _size: i32) -> i32 {
            OK
        }

        fn set_send_buffer_size(&mut self, _size: i32) -> i32 {
            OK
        }
    }

    impl StreamSocket for FakeSocket {
        fn set_before_connect_callback(&mut self, _callback: BeforeConnectCallback) {}

        fn connect(&mut self, _callback: CompletionOnceCallback) -> i32 {
            self.state.borrow_mut().connects += 1;
            OK
        }

        fn disconnect(&mut self) {}

        fn is_connected(&self) -> bool {
            true
        }

        fn is_connected_and_idle(&self) -> bool {
            true
        }

        fn get_peer_address(&self) -> Result<IPEndPoint, i32> {
            Err(ERR_SOCKET_NOT_CONNECTED)
        }

        fn get_local_address(&self) -> Result<IPEndPoint, i32> {
            Err(ERR_SOCKET_NOT_CONNECTED)
        }

        fn net_log(&self) -> &NetLogWithSource<'_> {
            &self.net_log
        }

        fn was_ever_used(&self) -> bool {
            true
        }

        fn get_negotiated_protocol(&self) -> NextProto {
            NextProto::ProtoUnknown
        }

        fn get_ssl_info(&self) -> Option<SSLInfo> {
            None
        }

        fn get_total_received_bytes(&self) -> i64 {
            0
        }

        fn apply_socket_tag(&mut self, _tag: &SocketTag) {}
    }

    struct FakeFactory {
        state: Rc<RefCell<FakeState>>,
    }

    impl AdbSocketFactory for FakeFactory {
        fn create_tcp_client_socket(&self, _address_list: AddressList) -> Box<dyn StreamSocket> {
            Box::new(FakeSocket {
                state: Rc::clone(&self.state),
                base: SocketBase::new(),
                net_log: NetLogWithSource::default(),
            })
        }
    }

    fn factory_with(reads: Vec<Step>) -> (Rc<dyn AdbSocketFactory>, Rc<RefCell<FakeState>>) {
        let state = Rc::new(RefCell::new(FakeState {
            reads: reads.into_iter().collect(),
            ..FakeState::default()
        }));
        let factory: Rc<dyn AdbSocketFactory> = Rc::new(FakeFactory {
            state: Rc::clone(&state),
        });
        (factory, state)
    }

    type Answer = Rc<RefCell<Option<(i32, Vec<u8>)>>>;

    fn command_sink() -> (CommandCallback, Answer) {
        let answer: Answer = Rc::new(RefCell::new(None));
        let inner = Rc::clone(&answer);
        let callback: CommandCallback = Box::new(move |result, response| {
            *inner.borrow_mut() = Some((result, response));
        });
        (callback, answer)
    }

    #[test]
    fn encode_message_uses_four_upper_case_hex_digits() {
        assert_eq!(b"000Chost:version".to_vec(), encode_message("host:version"));
        assert_eq!(b"0000".to_vec(), encode_message(""));
        let long = "a".repeat(0xff);
        let encoded = encode_message(&long);
        assert_eq!(b"00FF".to_vec(), encoded[..4].to_vec());
        assert_eq!(0xff + 4, encoded.len());
    }

    #[test]
    #[should_panic]
    fn encode_message_checks_the_length() {
        let too_long = "a".repeat(0x10000);
        let _ = encode_message(&too_long);
    }

    #[test]
    fn hex_string_to_int_follows_base_rules() {
        assert_eq!(Some(16), hex_string_to_int(b"0010"));
        assert_eq!(Some(255), hex_string_to_int(b"00ff"));
        assert_eq!(Some(255), hex_string_to_int(b"00FF"));
        assert_eq!(Some(65535), hex_string_to_int(b"ffff"));
        assert_eq!(Some(-1), hex_string_to_int(b"-001"));
        assert_eq!(Some(1), hex_string_to_int(b"+001"));
        assert_eq!(Some(31), hex_string_to_int(b"0x1f"));
        assert_eq!(Some(31), hex_string_to_int(b"0X1F"));
        assert_eq!(None, hex_string_to_int(b" 001"));
        assert_eq!(None, hex_string_to_int(b"0x"));
        assert_eq!(None, hex_string_to_int(b""));
        assert_eq!(None, hex_string_to_int(b"-"));
        assert_eq!(None, hex_string_to_int(b"zz01"));
        assert_eq!(None, hex_string_to_int(b"\x00001"));
    }

    #[test]
    fn query_with_no_queries_fails_with_invalid_argument() {
        let (factory, state) = factory_with(Vec::new());
        let (callback, answer) = command_sink();
        adb_query(factory, 5037, "||", callback);
        assert_eq!(Some((ERR_INVALID_ARGUMENT, Vec::new())), *answer.borrow());
        assert_eq!(0, state.borrow().connects);
    }

    #[test]
    fn query_reads_a_length_prefixed_response() {
        let (factory, state) = factory_with(vec![Step::Data(b"OKAY0005hello".to_vec())]);
        let (callback, answer) = command_sink();
        adb_query(factory, 5037, "host:version", callback);
        assert_eq!(Some((OK, b"hello".to_vec())), *answer.borrow());
        assert_eq!(b"000Chost:version".to_vec(), state.borrow().written);
    }

    #[test]
    fn query_reads_the_tail_of_a_payload() {
        let (factory, _state) = factory_with(vec![
            Step::Data(b"OKAY0005he".to_vec()),
            Step::Data(b"llo".to_vec()),
        ]);
        let (callback, answer) = command_sink();
        adb_query(factory, 5037, "host:version", callback);
        assert_eq!(Some((OK, b"hello".to_vec())), *answer.borrow());
    }

    #[test]
    fn query_with_pending_read_gets_the_data_later() {
        let (factory, state) = factory_with(vec![Step::Pending(b"OKAY0002ok".to_vec())]);
        let (callback, answer) = command_sink();
        adb_query(factory, 5037, "host:version", callback);
        assert_eq!(None, *answer.borrow());
        let pending = state.borrow_mut().pending.take();
        if let Some((buffer, callback, bytes)) = pending {
            let len = i32::try_from(bytes.len()).unwrap_or(i32::MAX);
            buffer.fill(&bytes);
            callback(len);
        }
        assert_eq!(Some((OK, b"ok".to_vec())), *answer.borrow());
    }

    #[test]
    fn void_queries_send_each_query_and_keep_the_last_response() {
        let (factory, state) = factory_with(vec![
            Step::Data(b"OKAY".to_vec()),
            Step::Data(b"OKAY0002xy".to_vec()),
        ]);
        let (callback, answer) = command_sink();
        adb_query(factory, 5037, "a||b", callback);
        assert_eq!(Some((OK, b"xy".to_vec())), *answer.borrow());
        assert_eq!(b"0001a0001b".to_vec(), state.borrow().written);
    }

    #[test]
    fn status_other_than_okay_fails_with_the_data() {
        let (factory, _state) = factory_with(vec![Step::Data(b"FAIL0003bad".to_vec())]);
        let (callback, answer) = command_sink();
        adb_query(factory, 5037, "host:version", callback);
        assert_eq!(
            Some((ERR_FAILED, b"FAIL0003bad".to_vec())),
            *answer.borrow()
        );
    }

    #[test]
    fn short_response_fails() {
        let (factory, _state) = factory_with(vec![Step::Data(b"OK".to_vec())]);
        let (callback, answer) = command_sink();
        adb_query(factory, 5037, "host:version", callback);
        assert_eq!(
            Some((ERR_FAILED, b"Response is too short: OK".to_vec())),
            *answer.borrow()
        );
    }

    #[test]
    fn end_of_data_before_the_header_is_connection_closed() {
        let (factory, _state) = factory_with(Vec::new());
        let (callback, answer) = command_sink();
        adb_query(factory, 5037, "host:version", callback);
        assert_eq!(
            Some((ERR_CONNECTION_CLOSED, b"IO error".to_vec())),
            *answer.borrow()
        );
    }

    #[test]
    fn read_error_is_reported_as_io_error() {
        let (factory, _state) = factory_with(vec![Step::Result(ERR_CONNECTION_RESET)]);
        let (callback, answer) = command_sink();
        adb_query(factory, 5037, "host:version", callback);
        assert_eq!(
            Some((ERR_CONNECTION_RESET, b"IO error".to_vec())),
            *answer.borrow()
        );
    }

    #[test]
    fn query_longer_than_the_limit_is_rejected_before_sending() {
        let (factory, state) = factory_with(Vec::new());
        let (callback, answer) = command_sink();
        let query = "x".repeat(0x10000);
        adb_query(factory, 5037, &query, callback);
        assert_eq!(Some((ERR_MSG_TOO_BIG, Vec::new())), *answer.borrow());
        assert!(state.borrow().written.is_empty());
    }

    #[test]
    fn transport_query_opens_the_socket_and_gives_it_back() {
        let (factory, state) = factory_with(vec![
            Step::Data(b"OKAY".to_vec()),
            Step::Data(b"OKAY".to_vec()),
        ]);
        let answer: Rc<RefCell<Option<(i32, bool)>>> = Rc::new(RefCell::new(None));
        let inner = Rc::clone(&answer);
        transport_query(
            factory,
            5037,
            "emulator-5554",
            "localabstract:chrome_devtools_remote",
            Box::new(move |result, socket| {
                *inner.borrow_mut() = Some((result, socket.is_some()));
            }),
        );
        assert_eq!(Some((OK, true)), *answer.borrow());
        let written = String::from_utf8(state.borrow().written.clone()).unwrap_or_default();
        assert!(written.starts_with("001Chost:transport:emulator-5554"));
        assert!(written.ends_with("localabstract:chrome_devtools_remote"));
        assert_eq!(1, state.borrow().connects);
    }

    #[test]
    fn transport_query_fails_when_the_device_refuses() {
        let (factory, _state) = factory_with(vec![Step::Data(b"FAIL0003bad".to_vec())]);
        let answer: Rc<RefCell<Option<(i32, bool)>>> = Rc::new(RefCell::new(None));
        let inner = Rc::clone(&answer);
        transport_query(
            factory,
            5037,
            "emulator-5554",
            "shell",
            Box::new(move |result, socket| {
                *inner.borrow_mut() = Some((result, socket.is_some()));
            }),
        );
        assert_eq!(Some((ERR_FAILED, false)), *answer.borrow());
    }
}
