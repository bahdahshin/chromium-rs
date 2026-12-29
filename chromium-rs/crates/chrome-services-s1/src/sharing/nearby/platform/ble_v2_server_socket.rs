// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/ble_v2_server_socket.{h,cc}`.
//!
//! Most of the streams and sockets return fixed results: the C++ leaves them
//! unimplemented until BLE Weave exists. The port returns the same results.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use chromium_mojom::device::bluetooth::public::mojom::device::DeviceInfo;

use super::ble_v2_remote_peripheral::BleV2RemotePeripheral;
use super::condition_variable::ConditionVariable;
use super::mutex::Mutex;
use super::{BleSocket, ByteArray, Exception, InputStream, OutputStream};

/// `BleV2InputStream`.
#[derive(Debug, Default)]
pub struct BleV2InputStream;

impl InputStream for BleV2InputStream {
    fn read(&self, _size: i64) -> Result<ByteArray, Exception> {
        // Left deliberately unimplemented in the C++.
        Err(Exception::Io)
    }

    fn close(&self) -> Exception {
        Exception::Success
    }
}

/// `BleV2OutputStream`.
#[derive(Debug, Default)]
pub struct BleV2OutputStream;

impl OutputStream for BleV2OutputStream {
    fn write(&self, _data: &ByteArray) -> Exception {
        Exception::Io
    }

    fn flush(&self) -> Exception {
        Exception::Success
    }

    fn close(&self) -> Exception {
        Exception::Success
    }
}

/// `BleV2Socket`.
pub struct BleV2Socket {
    /// `input_stream_`.
    input_stream: Box<dyn InputStream>,
    /// `output_stream_`.
    output_stream: Box<dyn OutputStream>,
    /// `peripheral_`: set by `get_remote_peripheral_id`.
    peripheral: Option<BleV2RemotePeripheral>,
}

impl Default for BleV2Socket {
    fn default() -> Self {
        Self::new()
    }
}

impl BleV2Socket {
    /// `BleV2Socket()`.
    pub fn new() -> Self {
        Self {
            input_stream: Box::new(BleV2InputStream),
            output_stream: Box::new(BleV2OutputStream),
            peripheral: None,
        }
    }
}

impl BleSocket for BleV2Socket {
    fn get_input_stream(&self) -> &dyn InputStream {
        self.input_stream.as_ref()
    }

    fn get_output_stream(&self) -> &dyn OutputStream {
        self.output_stream.as_ref()
    }

    fn close(&self) -> Exception {
        // Left deliberately unimplemented in the C++.
        Exception::Success
    }

    fn get_remote_peripheral_id(&mut self) -> u64 {
        // The C++ builds the peripheral from an empty DeviceInfo. Its unique id
        // is then 0, because the empty address does not parse.
        let peripheral = BleV2RemotePeripheral::new(DeviceInfo::default());
        let unique_id = peripheral.get_unique_id();
        self.peripheral = Some(peripheral);
        unique_id
    }
}

/// `BleV2ServerSocket`.
pub struct BleV2ServerSocket {
    /// `condition_variable_`, which owns the shared `mutex_`.
    condition_variable: ConditionVariable<Arc<Mutex>>,
    /// `closed_`: set by `close`, read under the mutex.
    closed: AtomicBool,
}

impl Default for BleV2ServerSocket {
    fn default() -> Self {
        Self::new()
    }
}

impl BleV2ServerSocket {
    /// `BleV2ServerSocket()`.
    pub fn new() -> Self {
        let mutex = Arc::new(Mutex::new());
        Self {
            condition_variable: ConditionVariable::new(mutex),
            closed: AtomicBool::new(false),
        }
    }

    /// `Accept()`. Blocks the calling thread until `close` is called, and then
    /// returns no socket. Calls after `close` do not block.
    pub fn accept(&self) -> Option<Box<dyn BleSocket>> {
        let mutex = self.condition_variable.mutex();
        mutex.lock();
        // Sleep until close is called.
        while !self.closed.load(Ordering::SeqCst) {
            let _ = self.condition_variable.wait();
        }
        mutex.unlock();
        None
    }

    /// `Close()`. Wakes all blocked `accept` calls. A second call does nothing
    /// new.
    pub fn close(&self) -> Exception {
        let mutex = self.condition_variable.mutex();
        mutex.lock();
        self.closed.store(true, Ordering::SeqCst);
        self.condition_variable.notify();
        mutex.unlock();
        Exception::Success
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_stream_read() {
        let socket = BleV2Socket::new();
        assert_eq!(socket.get_input_stream().read(1), Err(Exception::Io));
    }

    #[test]
    fn input_stream_read_exactly() {
        let socket = BleV2Socket::new();
        assert_eq!(
            socket.get_input_stream().read_exactly(1),
            Err(Exception::Io)
        );
    }

    #[test]
    fn input_stream_close() {
        let socket = BleV2Socket::new();
        assert_eq!(socket.get_input_stream().close(), Exception::Success);
    }

    #[test]
    fn output_stream_write() {
        let socket = BleV2Socket::new();
        assert_eq!(
            socket.get_output_stream().write(&ByteArray::new()),
            Exception::Io
        );
    }

    #[test]
    fn output_stream_flush() {
        let socket = BleV2Socket::new();
        assert_eq!(socket.get_output_stream().flush(), Exception::Success);
    }

    #[test]
    fn output_stream_close() {
        let socket = BleV2Socket::new();
        assert_eq!(socket.get_output_stream().close(), Exception::Success);
    }

    #[test]
    fn socket_close() {
        let socket = BleV2Socket::new();
        assert_eq!(socket.close(), Exception::Success);
    }

    #[test]
    fn socket_get_remote_peripheral_id() {
        let mut socket = BleV2Socket::new();
        assert_eq!(socket.get_remote_peripheral_id(), 0);
    }

    #[test]
    fn server_socket_accept_and_close() {
        let server_socket = BleV2ServerSocket::new();
        std::thread::scope(|scope| {
            let accepting = scope.spawn(|| server_socket.accept().is_none());
            assert_eq!(server_socket.close(), Exception::Success);
            assert!(accepting.join().expect("accept thread"));
        });
    }

    #[test]
    fn server_socket_multiple_accept_and_close() {
        let server_socket = BleV2ServerSocket::new();
        std::thread::scope(|scope| {
            let accepting: Vec<_> = (0..3)
                .map(|_| scope.spawn(|| server_socket.accept().is_none()))
                .collect();
            for _ in 0..3 {
                assert_eq!(server_socket.close(), Exception::Success);
            }
            for handle in accepting {
                assert!(handle.join().expect("accept thread"));
            }
        });
    }

    #[test]
    fn server_socket_accept_does_not_block_after_close() {
        let server_socket = BleV2ServerSocket::new();
        assert_eq!(server_socket.close(), Exception::Success);
        assert!(server_socket.accept().is_none());
    }
}
