// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/socket.h` and `.cc`: the Mojo socket that copies bytes
//! between a `BluetoothSocket` and two data pipes.
//!
//! The data pipes and their `SimpleWatcher`s are not in `chromium-mojom`: that
//! crate has no two-phase `BeginWriteData`, `EndWriteData`, `BeginReadData`
//! and `EndReadData`, and no watcher. The caller supplies them through
//! [`ReceiveStream`] and [`SendStream`]. Everything else is ported here.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use device_bluetooth_s1::bluetooth_socket::{BluetoothSocket, ErrorReason};
use net_base_s4::io_buffer::{IOBuffer, VectorIOBuffer};

/// The results of a pipe operation that [`Socket`] checks. These are the
/// `MojoResult` values of the C++ code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PipeResult {
    /// `MOJO_RESULT_OK`.
    Ok,
    /// `MOJO_RESULT_SHOULD_WAIT`.
    ShouldWait,
    /// Any other result, such as `MOJO_RESULT_FAILED_PRECONDITION` when the
    /// other end is closed.
    Failed,
}

/// The producer end of the receive pipe with its `SimpleWatcher`, that is
/// `Socket::receive_stream_` and `Socket::receive_stream_watcher_`.
pub trait ReceiveStream {
    /// `SimpleWatcher::Watch(handle, WRITABLE | PEER_CLOSED, callback)`. The
    /// callback gets the result of each notification.
    fn watch_writable(&self, callback: Box<dyn Fn(PipeResult)>);
    /// `SimpleWatcher::ArmOrNotify()`. Like the C++ watcher, this does not run
    /// the callback during the call.
    fn arm_or_notify(&self);
    /// `SimpleWatcher::Cancel()` followed by `ScopedDataPipeProducerHandle::reset()`.
    fn release(&self);
    /// `BeginWriteData(kNoSizeHint, NONE)`: the size of the writable area.
    fn begin_write_data(&self) -> Result<usize, PipeResult>;
    /// Copies `data` into the area of the last `begin_write_data`, and commits
    /// it. `EndWriteData(n)` is this call with the first `n` bytes.
    fn end_write_data(&self, data: &[u8]);
}

/// The consumer end of the send pipe with its `SimpleWatcher`, that is
/// `Socket::send_stream_` and `Socket::send_stream_watcher_`.
pub trait SendStream {
    /// `SimpleWatcher::Watch(handle, READABLE | PEER_CLOSED, callback)`.
    fn watch_readable(&self, callback: Box<dyn Fn(PipeResult)>);
    /// `SimpleWatcher::ArmOrNotify()`.
    fn arm_or_notify(&self);
    /// `SimpleWatcher::Cancel()` followed by `ScopedDataPipeConsumerHandle::reset()`.
    fn release(&self);
    /// `BeginReadData(NONE)`: the bytes that can be read, without consuming them.
    fn begin_read_data(&self) -> Result<Vec<u8>, PipeResult>;
    /// `EndReadData(n)`: consumes the first `n` bytes.
    fn end_read_data(&self, num_bytes: u32);
}

/// `bluetooth::Socket`: it implements the Mojo `Socket` interface for one
/// `BluetoothSocket`. Constructing it starts the receive and send loops. Once
/// it is dropped, the `BluetoothSocket` is disconnected and kept alive until
/// the disconnect completes.
pub struct Socket {
    bluetooth_socket: Rc<dyn BluetoothSocket>,
    receive_stream: RefCell<Option<Box<dyn ReceiveStream>>>,
    send_stream: RefCell<Option<Box<dyn SendStream>>>,
    weak: Weak<Socket>,
}

impl Socket {
    /// `Socket::Socket`. The streams are watched at once, and both loops start.
    /// The loops start after the `Rc` exists, so that a `BluetoothSocket` that
    /// calls back during `Receive()` or `Send()` reaches this object, as the
    /// C++ `WeakPtr` does.
    pub fn new(
        bluetooth_socket: Rc<dyn BluetoothSocket>,
        receive_stream: Box<dyn ReceiveStream>,
        send_stream: Box<dyn SendStream>,
    ) -> Rc<Self> {
        let socket = Rc::new_cyclic(|weak| {
            let socket = Socket {
                bluetooth_socket,
                receive_stream: RefCell::new(Some(receive_stream)),
                send_stream: RefCell::new(Some(send_stream)),
                weak: weak.clone(),
            };
            let weak_receive = weak.clone();
            if let Some(stream) = socket.receive_stream.borrow().as_ref() {
                stream.watch_writable(Box::new(move |result| {
                    if let Some(s) = weak_receive.upgrade() {
                        s.on_receive_stream_writable(result);
                    }
                }));
            }
            let weak_send = weak.clone();
            if let Some(stream) = socket.send_stream.borrow().as_ref() {
                stream.watch_readable(Box::new(move |result| {
                    if let Some(s) = weak_send.upgrade() {
                        s.on_send_stream_readable(result);
                    }
                }));
            }
            socket
        });
        socket.receive_more();
        socket.send_more();
        socket
    }

    /// `Socket::Disconnect` (the `mojom::Socket` method). The callback runs
    /// when the `BluetoothSocket` has disconnected; the socket reference is
    /// released after it.
    pub fn disconnect(&self, callback: Box<dyn FnOnce()>) {
        let held = self.bluetooth_socket.clone();
        self.bluetooth_socket.disconnect(Box::new(move || {
            callback();
            drop(held);
        }));
    }

    /// `Socket::OnReceiveStreamWritable`.
    fn on_receive_stream_writable(&self, result: PipeResult) {
        debug_assert!(self.receive_stream.borrow().is_some());
        if result == PipeResult::Ok {
            self.receive_more();
            return;
        }
        self.shutdown_receive();
    }

    /// `Socket::ShutdownReceive`.
    fn shutdown_receive(&self) {
        let stream = self.receive_stream.borrow_mut().take();
        if let Some(stream) = stream {
            stream.release();
        }
    }

    /// `Socket::ReceiveMore`: asks the `BluetoothSocket` for as much data as
    /// the pipe can take.
    fn receive_more(&self) {
        let pending = {
            let stream = self.receive_stream.borrow();
            let Some(stream) = stream.as_ref() else {
                debug_assert!(false, "ReceiveMore without a receive stream");
                return;
            };
            stream.begin_write_data()
        };
        let size = match pending {
            Ok(size) => size,
            Err(PipeResult::ShouldWait) => {
                if let Some(stream) = self.receive_stream.borrow().as_ref() {
                    stream.arm_or_notify();
                }
                return;
            }
            Err(_) => {
                self.shutdown_receive();
                return;
            }
        };
        // `base::checked_cast<int>` CHECKs here. This port clamps instead.
        let buffer_size = i32::try_from(size).unwrap_or(i32::MAX);
        let weak_success = self.weak.clone();
        let weak_error = self.weak.clone();
        self.bluetooth_socket.receive(
            buffer_size,
            Box::new(move |num_bytes: i32, io_buffer: Rc<dyn IOBuffer>| {
                if let Some(s) = weak_success.upgrade() {
                    s.on_bluetooth_socket_receive(size, num_bytes, io_buffer);
                }
            }),
            Box::new(move |reason: ErrorReason, error_message: &str| {
                if let Some(s) = weak_error.upgrade() {
                    s.on_bluetooth_socket_receive_error(reason, error_message);
                }
            }),
        );
    }

    /// `Socket::OnBluetoothSocketReceive`: copies the received bytes into the
    /// pipe, then asks for more.
    fn on_bluetooth_socket_receive(
        &self,
        pending_size: usize,
        num_bytes_received: i32,
        io_buffer: Rc<dyn IOBuffer>,
    ) {
        debug_assert!(num_bytes_received > 0);
        {
            let stream = self.receive_stream.borrow();
            let Some(stream) = stream.as_ref() else {
                return;
            };
            let count = usize::try_from(num_bytes_received)
                .unwrap_or(0)
                .min(pending_size);
            stream.end_write_data(io_buffer.first(count));
        }
        self.receive_more();
    }

    /// `Socket::OnBluetoothSocketReceiveError`: commits nothing, then stops
    /// receiving.
    fn on_bluetooth_socket_receive_error(&self, _reason: ErrorReason, _error_message: &str) {
        {
            let stream = self.receive_stream.borrow();
            if let Some(stream) = stream.as_ref() {
                stream.end_write_data(&[]);
            }
        }
        self.shutdown_receive();
    }

    /// `Socket::OnSendStreamReadable`.
    fn on_send_stream_readable(&self, result: PipeResult) {
        debug_assert!(self.send_stream.borrow().is_some());
        if result == PipeResult::Ok {
            self.send_more();
        } else {
            self.shutdown_send();
        }
    }

    /// `Socket::ShutdownSend`.
    fn shutdown_send(&self) {
        let stream = self.send_stream.borrow_mut().take();
        if let Some(stream) = stream {
            stream.release();
        }
    }

    /// `Socket::SendMore`: sends what the pipe holds.
    fn send_more(&self) {
        let pending = {
            let stream = self.send_stream.borrow();
            let Some(stream) = stream.as_ref() else {
                debug_assert!(false, "SendMore without a send stream");
                return;
            };
            stream.begin_read_data()
        };
        let bytes = match pending {
            Ok(bytes) => bytes,
            Err(PipeResult::ShouldWait) => {
                if let Some(stream) = self.send_stream.borrow().as_ref() {
                    stream.arm_or_notify();
                }
                return;
            }
            Err(_) => {
                self.shutdown_send();
                return;
            }
        };
        let buffer_size = i32::try_from(bytes.len()).unwrap_or(i32::MAX);
        let io_buffer: Rc<dyn IOBuffer> = Rc::new(VectorIOBuffer::new(bytes));
        let weak_success = self.weak.clone();
        let weak_error = self.weak.clone();
        self.bluetooth_socket.send(
            io_buffer,
            buffer_size,
            Box::new(move |num_bytes_sent: i32| {
                if let Some(s) = weak_success.upgrade() {
                    s.on_bluetooth_socket_send(num_bytes_sent);
                }
            }),
            Box::new(move |error_message: &str| {
                if let Some(s) = weak_error.upgrade() {
                    s.on_bluetooth_socket_send_error(error_message);
                }
            }),
        );
    }

    /// `Socket::OnBluetoothSocketSend`: consumes the sent bytes, then sends more.
    fn on_bluetooth_socket_send(&self, num_bytes_sent: i32) {
        debug_assert!(num_bytes_sent >= 0);
        {
            let stream = self.send_stream.borrow();
            let Some(stream) = stream.as_ref() else {
                return;
            };
            stream.end_read_data(u32::try_from(num_bytes_sent).unwrap_or(0));
        }
        self.send_more();
    }

    /// `Socket::OnBluetoothSocketSendError`: consumes nothing, then stops sending.
    fn on_bluetooth_socket_send_error(&self, _error_message: &str) {
        {
            let stream = self.send_stream.borrow();
            if let Some(stream) = stream.as_ref() {
                stream.end_read_data(0);
            }
        }
        self.shutdown_send();
    }
}

impl Drop for Socket {
    /// `Socket::~Socket`. The `BluetoothSocket` is disconnected, and its
    /// reference is kept until the disconnect completes, as the C++ does.
    fn drop(&mut self) {
        self.shutdown_receive();
        self.shutdown_send();
        let held = self.bluetooth_socket.clone();
        self.bluetooth_socket
            .disconnect(Box::new(move || drop(held)));
    }
}
