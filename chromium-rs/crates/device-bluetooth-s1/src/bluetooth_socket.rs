// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/bluetooth_socket.h` and `.cc`.

use std::rc::Rc;

use net_base_s4::io_buffer::IOBuffer;

use crate::not_in_slice::BluetoothDevice;

/// `BluetoothSocket::ErrorReason`.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ErrorReason {
    SystemError = 0,
    IoPending = 1,
    Disconnected = 2,
}

impl ErrorReason {
    /// `BluetoothSocket::ErrorReason::kMaxValue`, which is `kDisconnected`.
    pub const MAX_VALUE: ErrorReason = ErrorReason::Disconnected;
}

/// `BluetoothSocket::SendCompletionCallback`: gets the number of bytes sent.
pub type SendCompletionCallback = Box<dyn FnOnce(i32)>;

/// `BluetoothSocket::ReceiveCompletionCallback`: gets the byte count and the buffer.
pub type ReceiveCompletionCallback = Box<dyn FnOnce(i32, Rc<dyn IOBuffer>)>;

/// `BluetoothSocket::AcceptCompletionCallback`.
pub type AcceptCompletionCallback = Box<dyn FnOnce(&dyn BluetoothDevice, Rc<dyn BluetoothSocket>)>;

/// `BluetoothSocket::ErrorCompletionCallback`.
pub type ErrorCompletionCallback = Box<dyn FnOnce(&str)>;

/// `BluetoothSocket::ReceiveErrorCompletionCallback`.
pub type ReceiveErrorCompletionCallback = Box<dyn FnOnce(ErrorReason, &str)>;

/// `BluetoothSocket`: a socket to a Bluetooth device. The C++ class is shared
/// with `base::RefCountedThreadSafe`, which is `Rc` here.
pub trait BluetoothSocket {
    /// `Disconnect(success_callback)`.
    fn disconnect(&self, success_callback: Box<dyn FnOnce()>);

    /// `Receive(buffer_size, success_callback, error_callback)`.
    fn receive(
        &self,
        buffer_size: i32,
        success_callback: ReceiveCompletionCallback,
        error_callback: ReceiveErrorCompletionCallback,
    );

    /// `Send(buffer, buffer_size, success_callback, error_callback)`.
    fn send(
        &self,
        buffer: Rc<dyn IOBuffer>,
        buffer_size: i32,
        success_callback: SendCompletionCallback,
        error_callback: ErrorCompletionCallback,
    );

    /// `Accept(success_callback, error_callback)`.
    fn accept(
        &self,
        success_callback: AcceptCompletionCallback,
        error_callback: ErrorCompletionCallback,
    );
}
