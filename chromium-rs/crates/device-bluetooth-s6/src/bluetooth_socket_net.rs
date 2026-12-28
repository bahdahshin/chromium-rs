// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/bluetooth_socket_net.{h,cc}`.
//!
//! A Bluetooth socket that is a TCP socket on the socket thread. The C++ posts
//! each operation to the socket thread, and posts the result back to the UI
//! task runner. Here both are [`TaskQueue`]s, and the operations are posted
//! with the object held by an `Rc`. The C++ `this` is a `Weak` in this port,
//! see [`BluetoothSocketNet::me`].
//!
//! The TCP socket is the [`TcpSocket`] trait of `net-socket-s2`. The C++
//! `ResetTCPSocket` creates the socket through `net::TCPSocket::Create`. Here
//! the caller passes the factory, see [`BluetoothSocketNet::reset_tcp_socket`].

use std::cell::{Ref, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use device_bluetooth_s1::bluetooth_socket::{
    ErrorCompletionCallback, ErrorReason, ReceiveCompletionCallback,
    ReceiveErrorCompletionCallback, SendCompletionCallback,
};
use device_bluetooth_s1::bluetooth_socket_thread::BluetoothSocketThread;
use net_base_s2::net_error_list::{
    ERR_CONNECTION_CLOSED, ERR_CONNECTION_RESET, ERR_IO_PENDING, OK,
};
use net_base_s2::net_errors::error_to_string;
use net_base_s4::io_buffer::{IOBuffer, IOBufferWithSize};
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};
use net_socket_s2::tcp_socket::{TcpSocket, TcpSocketFactory};

/// `kSocketNotConnected`.
const SOCKET_NOT_CONNECTED: &str = "Socket is not connected.";

/// The traffic annotation of the writes, `net::DefineNetworkTrafficAnnotation("bluetooth_socket", ...)`.
fn traffic_annotation() -> NetworkTrafficAnnotationTag {
    define_network_traffic_annotation(StringLiteralToHash::new("bluetooth_socket"), "")
}

/// A completion callback that runs at most once. The socket passes it to the
/// TCP socket, and runs it itself when the TCP socket finishes at once.
/// `base::SplitOnceCallback` does the same in C++.
type SplitSlot = Rc<RefCell<Option<Box<dyn FnOnce(i32)>>>>;

/// Runs the callback in `slot`, if it has not run yet.
fn run_split_slot(slot: &SplitSlot, result: i32) {
    let callback = slot.borrow_mut().take();
    if let Some(callback) = callback {
        callback(result);
    }
}

/// `BluetoothSocketNet::WriteRequest`.
struct WriteRequest {
    /// `buffer`.
    buffer: Rc<dyn IOBuffer>,
    /// `buffer_size`.
    buffer_size: i32,
    /// `success_callback`. It is taken when the request is started, as C++
    /// moves it out.
    success_callback: Option<SendCompletionCallback>,
    /// `error_callback`. It is taken when the request is started.
    error_callback: Option<ErrorCompletionCallback>,
}

impl WriteRequest {
    /// The constructor. The C++ default constructor is not needed: the fields
    /// are set when the request is made.
    fn new(
        buffer: Rc<dyn IOBuffer>,
        buffer_size: i32,
        success_callback: SendCompletionCallback,
        error_callback: ErrorCompletionCallback,
    ) -> Self {
        Self {
            buffer,
            buffer_size,
            success_callback: Some(success_callback),
            error_callback: Some(error_callback),
        }
    }
}

/// `device::BluetoothSocketNet`.
pub struct BluetoothSocketNet {
    /// `ui_task_runner_`.
    ui_task_runner: TaskQueue,
    /// `socket_thread_`.
    socket_thread: Rc<BluetoothSocketThread>,
    /// `tcp_socket_`.
    tcp_socket: RefCell<Option<Box<dyn TcpSocket>>>,
    /// `read_buffer_`: the buffer of the read in progress.
    read_buffer: RefCell<Option<Rc<IOBufferWithSize>>>,
    /// `write_queue_`.
    write_queue: RefCell<VecDeque<WriteRequest>>,
    /// `pending_write_request_`.
    pending_write_request: RefCell<Option<WriteRequest>>,
    /// The object itself, for the operations that run later.
    me: Weak<BluetoothSocketNet>,
}

impl BluetoothSocketNet {
    /// The constructor. It activates the socket thread, as the C++ does.
    /// The C++ constructor is protected, for subclasses that are not in this
    /// slice.
    pub fn new(ui_task_runner: TaskQueue, socket_thread: Rc<BluetoothSocketThread>) -> Rc<Self> {
        socket_thread.on_socket_activate();
        Rc::new_cyclic(|me| Self {
            ui_task_runner,
            socket_thread,
            tcp_socket: RefCell::new(None),
            read_buffer: RefCell::new(None),
            write_queue: RefCell::new(VecDeque::new()),
            pending_write_request: RefCell::new(None),
            me: me.clone(),
        })
    }

    /// The object as an `Rc`. It is `None` only while the object is dropped,
    /// when no operation can be called.
    fn me(&self) -> Option<Rc<Self>> {
        self.me.upgrade()
    }

    /// `ui_task_runner()`.
    pub fn ui_task_runner(&self) -> TaskQueue {
        self.ui_task_runner.clone()
    }

    /// `socket_thread()`.
    pub fn socket_thread(&self) -> Rc<BluetoothSocketThread> {
        self.socket_thread.clone()
    }

    /// `tcp_socket()`: the TCP socket, if there is one.
    pub fn tcp_socket(&self) -> Ref<'_, Option<Box<dyn TcpSocket>>> {
        self.tcp_socket.borrow()
    }

    /// `ResetTCPSocket()`: makes a new TCP socket with the factory.
    pub fn reset_tcp_socket(&self, factory: &dyn TcpSocketFactory) {
        let socket = factory.create(
            None,
            None,
            &net_log_s1::net_log_source::NetLogSource::default(),
        );
        *self.tcp_socket.borrow_mut() = Some(socket);
    }

    /// `SetTCPSocket()`.
    pub fn set_tcp_socket(&self, tcp_socket: Box<dyn TcpSocket>) {
        *self.tcp_socket.borrow_mut() = Some(tcp_socket);
    }

    /// `ResetData()`. The C++ default does nothing, and subclasses override
    /// it. The subclasses are not in this slice.
    fn reset_data(&self) {}

    /// Posts `task` to the socket thread. The socket thread is active while
    /// the socket lives, so the queue is there. If it were not, the task would
    /// be dropped, as its callbacks are.
    fn post_to_socket_thread(&self, task: impl FnOnce() + 'static) {
        match self.socket_thread.task_runner() {
            Some(task_runner) => {
                task_runner.post(task);
            }
            None => {
                debug_assert!(false, "the socket thread has no task runner");
            }
        }
    }

    /// `DoDisconnect(callback)`: runs on the socket thread.
    fn do_disconnect(&self, callback: Box<dyn FnOnce()>) {
        // Closing the TCP socket releases the pending reads and writes. The
        // socket is taken out first, so that no borrow is held while it closes.
        let tcp_socket = self.tcp_socket.borrow_mut().take();
        if let Some(mut tcp_socket) = tcp_socket {
            tcp_socket.close();
            drop(tcp_socket);
        }

        // Closing the TCP socket above released all the pending Send and
        // Receive operations, so the state of those operations is released too.
        *self.read_buffer.borrow_mut() = None;
        let old_queue = std::mem::take(&mut *self.write_queue.borrow_mut());
        drop(old_queue);

        self.reset_data();
        callback();
    }

    /// `DoReceive`: runs on the socket thread.
    fn do_receive(
        &self,
        buffer_size: i32,
        success_callback: ReceiveCompletionCallback,
        error_callback: ReceiveErrorCompletionCallback,
    ) {
        if self.tcp_socket.borrow().is_none() {
            error_callback(ErrorReason::Disconnected, SOCKET_NOT_CONNECTED);
            return;
        }

        // Only one pending read at a time.
        if self.read_buffer.borrow().is_some() {
            error_callback(ErrorReason::IoPending, &error_to_string(ERR_IO_PENDING));
            return;
        }

        let Some(me) = self.me() else {
            return;
        };
        let completion: Box<dyn FnOnce(i32)> = Box::new(move |read_result| {
            me.on_socket_read_complete(success_callback, error_callback, read_result);
        });
        let slot: SplitSlot = Rc::new(RefCell::new(Some(completion)));

        // C++ reads buffer->size() bytes. A negative size is not valid in C++,
        // which DCHECKs it. Here it gives an empty buffer, and the read is
        // asked for the same empty length.
        let read_len = buffer_size.max(0);
        let buffer = Rc::new(IOBufferWithSize::new(
            usize::try_from(read_len).unwrap_or(0),
        ));
        let read_result = {
            let mut tcp_socket = self.tcp_socket.borrow_mut();
            let Some(tcp_socket) = tcp_socket.as_mut() else {
                return;
            };
            let read_slot = slot.clone();
            tcp_socket.read(
                buffer.clone(),
                read_len,
                Box::new(move |result| run_split_slot(&read_slot, result)),
            )
        };
        *self.read_buffer.borrow_mut() = Some(buffer);

        // Read() does not run the callback if there is no pending I/O.
        if read_result != ERR_IO_PENDING {
            run_split_slot(&slot, read_result);
        }
    }

    /// `OnSocketReadComplete`: runs on the socket thread.
    fn on_socket_read_complete(
        &self,
        success_callback: ReceiveCompletionCallback,
        error_callback: ReceiveErrorCompletionCallback,
        read_result: i32,
    ) {
        let buffer = self.read_buffer.borrow_mut().take();

        if read_result > 0 {
            // The read buffer is always set when the read completes. The
            // fallback is an empty buffer.
            let buffer: Rc<dyn IOBuffer> = match buffer {
                Some(buffer) => buffer,
                None => Rc::new(IOBufferWithSize::new(0)),
            };
            success_callback(read_result, buffer);
        } else if read_result == OK
            || read_result == ERR_CONNECTION_CLOSED
            || read_result == ERR_CONNECTION_RESET
        {
            error_callback(ErrorReason::Disconnected, &error_to_string(read_result));
        } else {
            error_callback(ErrorReason::SystemError, &error_to_string(read_result));
        }
    }

    /// `DoSend`: runs on the socket thread.
    fn do_send(
        &self,
        buffer: Rc<dyn IOBuffer>,
        buffer_size: i32,
        success_callback: SendCompletionCallback,
        error_callback: ErrorCompletionCallback,
    ) {
        if self.tcp_socket.borrow().is_none() {
            error_callback(SOCKET_NOT_CONNECTED);
            return;
        }

        let request = WriteRequest::new(buffer, buffer_size, success_callback, error_callback);
        let queue_len = {
            let mut write_queue = self.write_queue.borrow_mut();
            write_queue.push_back(request);
            write_queue.len()
        };
        if queue_len == 1 {
            self.send_front_write_request();
        }
    }

    /// `SendFrontWriteRequest`: runs on the socket thread.
    fn send_front_write_request(&self) {
        if self.tcp_socket.borrow().is_none() {
            return;
        }

        // A write request can be pending while this runs, when a Send() queued
        // its own run of this function. Then the pending request reports its
        // result, and that calls this function again. Only one request runs at
        // a time, as in C++.
        if self.pending_write_request.borrow().is_some() {
            return;
        }

        let next = self.write_queue.borrow_mut().pop_front();
        let Some(mut request) = next else {
            return;
        };

        let buffer = request.buffer.clone();
        let buffer_size = request.buffer_size;
        let success_callback = request.success_callback.take();
        let error_callback = request.error_callback.take();
        *self.pending_write_request.borrow_mut() = Some(request);

        let (Some(success_callback), Some(error_callback)) = (success_callback, error_callback)
        else {
            return;
        };
        let Some(me) = self.me() else {
            return;
        };
        let completion: Box<dyn FnOnce(i32)> = Box::new(move |send_result| {
            me.on_socket_write_complete(success_callback, error_callback, send_result);
        });
        let slot: SplitSlot = Rc::new(RefCell::new(Some(completion)));

        let send_result = {
            let mut tcp_socket = self.tcp_socket.borrow_mut();
            let Some(tcp_socket) = tcp_socket.as_mut() else {
                return;
            };
            let write_slot = slot.clone();
            tcp_socket.write(
                buffer,
                buffer_size,
                Box::new(move |result| run_split_slot(&write_slot, result)),
                &traffic_annotation(),
            )
        };

        // Write() does not run the callback if there is no pending I/O.
        if send_result != ERR_IO_PENDING {
            run_split_slot(&slot, send_result);
        }
    }

    /// `OnSocketWriteComplete`: runs on the socket thread.
    fn on_socket_write_complete(
        &self,
        success_callback: SendCompletionCallback,
        error_callback: ErrorCompletionCallback,
        send_result: i32,
    ) {
        // The pending request is released before the callbacks run.
        let finished = self.pending_write_request.borrow_mut().take();
        drop(finished);

        if send_result >= OK {
            success_callback(send_result);
        } else {
            error_callback(&error_to_string(send_result));
        }

        // Do not run the next request here, to avoid a deep recursion. It runs
        // as a new task, as in C++.
        if let Some(me) = self.me() {
            self.post_to_socket_thread(move || me.send_front_write_request());
        }
    }

    /// `PostReceiveCompletion(callback, io_buffer_size, io_buffer)`: posts the
    /// result to the UI task runner.
    fn post_receive_completion(
        ui_task_runner: &TaskQueue,
        callback: ReceiveCompletionCallback,
        io_buffer_size: i32,
        io_buffer: Rc<dyn IOBuffer>,
    ) {
        ui_task_runner.post(move || callback(io_buffer_size, io_buffer));
    }
}

impl BluetoothSocketNet {
    /// `Disconnect(success_callback)`.
    pub fn disconnect(&self, success_callback: Box<dyn FnOnce()>) {
        let Some(me) = self.me() else {
            return;
        };
        let ui_task_runner = self.ui_task_runner.clone();
        let posted: Box<dyn FnOnce()> = Box::new(move || {
            ui_task_runner.post(success_callback);
        });
        self.post_to_socket_thread(move || me.do_disconnect(posted));
    }

    /// `Receive(buffer_size, success_callback, error_callback)`.
    pub fn receive(
        &self,
        buffer_size: i32,
        success_callback: ReceiveCompletionCallback,
        error_callback: ReceiveErrorCompletionCallback,
    ) {
        let Some(me) = self.me() else {
            return;
        };
        let ui_task_runner = self.ui_task_runner.clone();
        let ui_for_error = self.ui_task_runner.clone();
        // PostReceiveCompletion and PostReceiveErrorCompletion post the results
        // back to the UI task runner.
        let posted_success: ReceiveCompletionCallback = Box::new(move |size, buffer| {
            Self::post_receive_completion(&ui_task_runner, success_callback, size, buffer);
        });
        let posted_error: ReceiveErrorCompletionCallback = Box::new(move |reason, message| {
            let message = message.to_owned();
            ui_for_error.post(move || error_callback(reason, &message));
        });
        self.post_to_socket_thread(move || {
            me.do_receive(buffer_size, posted_success, posted_error);
        });
    }

    /// `Send(buffer, buffer_size, success_callback, error_callback)`.
    pub fn send(
        &self,
        buffer: Rc<dyn IOBuffer>,
        buffer_size: i32,
        success_callback: SendCompletionCallback,
        error_callback: ErrorCompletionCallback,
    ) {
        let Some(me) = self.me() else {
            return;
        };
        let ui_for_success = self.ui_task_runner.clone();
        let ui_for_error = self.ui_task_runner.clone();
        // PostSendCompletion and PostErrorCompletion post the results back to
        // the UI task runner.
        let posted_success: SendCompletionCallback = Box::new(move |bytes_written| {
            ui_for_success.post(move || success_callback(bytes_written));
        });
        let posted_error: ErrorCompletionCallback = Box::new(move |message| {
            let message = message.to_owned();
            ui_for_error.post(move || error_callback(&message));
        });
        self.post_to_socket_thread(move || {
            me.do_send(buffer, buffer_size, posted_success, posted_error);
        });
    }
}

impl Drop for BluetoothSocketNet {
    /// `~BluetoothSocketNet()`: the TCP socket must be closed already. The
    /// socket thread is deactivated on the UI task runner.
    fn drop(&mut self) {
        debug_assert!(self.tcp_socket.get_mut().is_none());
        let socket_thread = self.socket_thread.clone();
        self.ui_task_runner
            .post(move || socket_thread.on_socket_deactivate());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use chromium_base::task::TaskQueue;
    use net_base_s2::address_family::AddressFamily;
    use net_base_s2::ip_endpoint::IPEndPoint;
    use net_base_s2::net_error_list::ERR_FAILED;
    use net_base_s3::completion_once_callback::CompletionOnceCallback;
    use net_base_s3::network_handle::NetworkHandle;
    use net_base_s4::address_list::AddressList;
    use net_extras_s1::net_log_with_source::NetLogWithSource;
    use net_socket_s1::socket_descriptor::SocketDescriptor;
    use net_socket_s1::socket_performance_watcher::SocketPerformanceWatcher;
    use net_socket_s1::socket_tag::SocketTag;
    use net_socket_s2::tcp_socket::{AcceptedTcpSocket, TcpAcceptCallback};

    /// A TCP socket whose reads complete at once with 0 bytes. It records the
    /// length that each read was given, and the size of its buffer.
    struct RecordingSocket {
        read_lengths: Rc<RefCell<Vec<(i32, i32)>>>,
    }

    impl TcpSocket for RecordingSocket {
        fn net_log(&self) -> NetLogWithSource<'static> {
            NetLogWithSource::default()
        }
        fn adopt_unconnected_socket(&mut self, _socket: SocketDescriptor) -> Result<(), i32> {
            Err(ERR_FAILED)
        }
        fn open(&mut self, _family: AddressFamily) -> Result<(), i32> {
            Err(ERR_FAILED)
        }
        fn is_valid(&self) -> bool {
            true
        }
        fn set_ipv6_only(&mut self, _ipv6_only: bool) -> Result<(), i32> {
            Err(ERR_FAILED)
        }
        fn set_default_options_for_server(&mut self) -> Result<(), i32> {
            Err(ERR_FAILED)
        }
        fn set_default_options_for_client(&mut self) {}
        fn bind(&mut self, _address: &IPEndPoint) -> Result<(), i32> {
            Err(ERR_FAILED)
        }
        fn bind_to_network(&mut self, _network: NetworkHandle) -> Result<(), i32> {
            Err(ERR_FAILED)
        }
        fn listen(&mut self, _backlog: i32) -> Result<(), i32> {
            Err(ERR_FAILED)
        }
        fn close(&mut self) {}
        fn get_local_address(&self) -> Result<IPEndPoint, i32> {
            Err(ERR_FAILED)
        }
        fn get_peer_address(&self) -> Result<IPEndPoint, i32> {
            Err(ERR_FAILED)
        }
        fn connect(&mut self, _endpoint: &IPEndPoint, _callback: CompletionOnceCallback) -> i32 {
            ERR_FAILED
        }
        fn is_connected(&self) -> bool {
            false
        }
        fn is_connected_and_idle(&self) -> bool {
            false
        }
        fn set_keep_alive(&mut self, _enable: bool, _delay: i32) -> bool {
            false
        }
        fn set_no_delay(&mut self, _no_delay: bool) -> bool {
            false
        }
        fn socket_performance_watcher(&mut self) -> Option<&mut dyn SocketPerformanceWatcher> {
            None
        }
        fn start_logging_multiple_connect_attempts(&mut self, _addresses: &AddressList) {}
        fn end_logging_multiple_connect_attempts(&mut self, _result: i32) {}
        fn read(
            &mut self,
            buf: Rc<dyn IOBuffer>,
            buf_len: i32,
            callback: CompletionOnceCallback,
        ) -> i32 {
            self.read_lengths.borrow_mut().push((buf_len, buf.size()));
            drop(callback);
            OK
        }
        fn read_if_ready(
            &mut self,
            _buf: Rc<dyn IOBuffer>,
            _buf_len: i32,
            _callback: CompletionOnceCallback,
        ) -> i32 {
            ERR_FAILED
        }
        fn cancel_read_if_ready(&mut self) -> i32 {
            OK
        }
        fn write(
            &mut self,
            _buf: Rc<dyn IOBuffer>,
            _buf_len: i32,
            _callback: CompletionOnceCallback,
            _traffic_annotation: &NetworkTrafficAnnotationTag,
        ) -> i32 {
            ERR_FAILED
        }
        fn set_receive_buffer_size(&mut self, _size: i32) -> i32 {
            ERR_FAILED
        }
        fn set_send_buffer_size(&mut self, _size: i32) -> i32 {
            ERR_FAILED
        }
        fn socket_descriptor_for_testing(&self) -> SocketDescriptor {
            -1
        }
        fn apply_socket_tag(&mut self, _tag: &SocketTag) {}
        fn accept(&mut self, _callback: TcpAcceptCallback) -> Result<AcceptedTcpSocket, i32> {
            Err(ERR_FAILED)
        }
        fn detach_from_thread(&mut self) {}
    }

    #[test]
    fn receive_reads_into_a_buffer_of_the_requested_size() {
        let socket_thread = BluetoothSocketThread::get();
        let ui = TaskQueue::default();
        let socket = BluetoothSocketNet::new(ui.clone(), socket_thread.clone());
        let read_lengths = Rc::new(RefCell::new(Vec::new()));
        socket.set_tcp_socket(Box::new(RecordingSocket {
            read_lengths: read_lengths.clone(),
        }));

        // A read with a 16 byte buffer, then one with a negative size, which
        // is an empty buffer. Both reads complete with 0 bytes, which is a
        // disconnect.
        let errors = Rc::new(RefCell::new(Vec::new()));
        for size in [16, -5] {
            let errors = errors.clone();
            socket.receive(
                size,
                Box::new(|_, _| {}),
                Box::new(move |reason, _message| errors.borrow_mut().push(reason)),
            );
        }

        let socket_queue = socket_thread
            .task_runner()
            .expect("the socket thread is started while a socket is active");
        socket_queue.run_until_idle();
        ui.run_until_idle();

        assert_eq!(*read_lengths.borrow(), vec![(16, 16), (0, 0)]);
        let errors = errors.borrow();
        assert_eq!(errors.len(), 2);
        assert!(errors
            .iter()
            .all(|reason| matches!(reason, ErrorReason::Disconnected)));
        drop(errors);

        // Disconnect, so that the TCP socket is released before the socket is
        // dropped.
        socket.disconnect(Box::new(|| {}));
        socket_queue.run_until_idle();
        ui.run_until_idle();
        assert!(socket.tcp_socket().is_none());
    }
}
