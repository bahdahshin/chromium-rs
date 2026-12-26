// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/wifi_direct_socket.{h,cc}`.
//!
//! The `net::StreamSocket` that the streams read and write is the
//! [`StreamSocket`] trait here: its two synchronous calls, `read` and `write`,
//! which fill or take a byte slice and return the byte count or a negative
//! net error. The callbacks of the C++ calls are not needed, because the
//! calls return their result.
//!
//! The buffers are the `IOBufferWithSize` and `DrainableIOBuffer` of
//! `net-base-s4`, and the write data is a `StringIOBuffer`.
//!
//! The `Exception` values of this file are [`SocketException`]. The
//! `Exception` of `chrome-services-s1` has only `Success` and `Io`, so it has
//! no `kFailed`, which this file returns. Because of that, the streams do not
//! implement the `InputStream` and `OutputStream` traits of `chrome-services-s1`.
//!
//! The task runner of the C++ is not ported: the calls run on the calling
//! thread, and the socket is closed there. The `handle_` of the C++ is an
//! [`OwnedFd`], which is the platform handle on Linux and ChromeOS.
//!
//! A negative result, which includes `ERR_IO_PENDING`, is a failure. The C++
//! waits for the callback in the pending case, and this port has no callback
//! to wait for.
//! `LOG` and `CHECK` on the task runner are not ported.

use std::cell::RefCell;
use std::os::fd::OwnedFd;
use std::rc::Rc;

use chrome_services_s1::sharing::nearby::platform::ByteArray;
use chromium_base::metrics::Histograms;
use net_base_s4::io_buffer::{DrainableIOBuffer, IOBuffer, IOBufferWithSize, StringIOBuffer};

/// `UMA_HISTOGRAM_BOOLEAN("Nearby.Connections.WifiDirect.Socket.Read.Result")`.
pub const READ_RESULT_METRIC_NAME: &str = "Nearby.Connections.WifiDirect.Socket.Read.Result";
/// `UMA_HISTOGRAM_BOOLEAN("Nearby.Connections.WifiDirect.Socket.Write.Result")`.
pub const WRITE_RESULT_METRIC_NAME: &str = "Nearby.Connections.WifiDirect.Socket.Write.Result";

/// `Exception` as this file returns it: `kSuccess` and `kFailed`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SocketException {
    /// `kSuccess`.
    Success,
    /// `kFailed`.
    Failed,
}

impl SocketException {
    /// `Exception::Ok()`.
    pub fn ok(self) -> bool {
        self == SocketException::Success
    }
}

/// The part of `net::StreamSocket` that the streams call: `Read` and `Write`,
/// which are synchronous here. Each returns the byte count, or a negative net
/// error.
pub trait StreamSocket {
    /// `Read`. Reads into `buffer`, whose length is the `buf_len` of the C++.
    fn read(&mut self, buffer: &mut [u8]) -> i32;

    /// `Write`. Writes `buffer`, whose length is the `buf_len` of the C++.
    fn write(&mut self, buffer: &[u8]) -> i32;
}

/// `ReadFromSocket` and `OnRead`: the result of one read. A negative result is
/// `kFailed`, and any other result is the byte count.
fn on_read(result: i32) -> Result<i32, SocketException> {
    if result < 0 {
        Err(SocketException::Failed)
    } else {
        Ok(result)
    }
}

/// `SocketInputStream`. It does not own the socket.
pub struct SocketInputStream {
    /// `stream_socket_`: `None` once the stream is closed.
    stream_socket: Option<Rc<RefCell<dyn StreamSocket>>>,
    histograms: Histograms,
}

impl SocketInputStream {
    /// `SocketInputStream::SocketInputStream`.
    pub fn new(stream_socket: Rc<RefCell<dyn StreamSocket>>, histograms: Histograms) -> Self {
        Self {
            stream_socket: Some(stream_socket),
            histograms,
        }
    }

    /// `Read`. A negative `size` is read as zero bytes.
    pub fn read(&mut self, size: i64) -> Result<ByteArray, SocketException> {
        let mut response_buffer = IOBufferWithSize::new(usize::try_from(size).unwrap_or(0));
        let outcome = self.read_from_socket(response_buffer.span_mut());
        self.histograms
            .record(READ_RESULT_METRIC_NAME, i64::from(outcome.is_ok()));
        let bytes_read = usize::try_from(outcome?).unwrap_or(0);
        Ok(response_buffer.first(bytes_read).to_vec())
    }

    /// `Close`: the stream forgets the socket. It does not close the socket.
    pub fn close(&mut self) -> SocketException {
        self.stream_socket = None;
        SocketException::Success
    }

    /// `ReadFromSocket`, with `OnRead` for the result. A closed stream fails.
    fn read_from_socket(&mut self, buffer: &mut [u8]) -> Result<i32, SocketException> {
        let Some(stream_socket) = self.stream_socket.as_ref() else {
            return Err(SocketException::Failed);
        };
        let result = stream_socket.borrow_mut().read(buffer);
        on_read(result)
    }
}

/// `SocketOutputStream`. It does not own the socket.
pub struct SocketOutputStream {
    /// `stream_socket_`: `None` once the stream is closed.
    stream_socket: Option<Rc<RefCell<dyn StreamSocket>>>,
    histograms: Histograms,
}

impl SocketOutputStream {
    /// `SocketOutputStream::SocketOutputStream`.
    pub fn new(stream_socket: Rc<RefCell<dyn StreamSocket>>, histograms: Histograms) -> Self {
        Self {
            stream_socket: Some(stream_socket),
            histograms,
        }
    }

    /// `Write`: writes all of `data`, or fails.
    pub fn write(&mut self, data: &ByteArray) -> SocketException {
        let buffer = Rc::new(StringIOBuffer::new(data.clone()));
        let mut response_buffer = DrainableIOBuffer::new(buffer, data.len());
        let output = self.write_to_socket(&mut response_buffer);
        self.histograms
            .record(WRITE_RESULT_METRIC_NAME, i64::from(output.ok()));
        output
    }

    /// `Flush`: nothing is buffered, so it succeeds.
    pub fn flush(&mut self) -> SocketException {
        SocketException::Success
    }

    /// `Close`: the stream forgets the socket. It does not close the socket.
    pub fn close(&mut self) -> SocketException {
        self.stream_socket = None;
        SocketException::Success
    }

    /// `WriteToSocket` with `OnWrite`. Each write consumes the bytes it wrote,
    /// and the loop goes on until none remain. A write that writes no bytes,
    /// or a negative result, fails.
    fn write_to_socket(&mut self, buf: &mut DrainableIOBuffer) -> SocketException {
        loop {
            let Some(stream_socket) = self.stream_socket.as_ref() else {
                return SocketException::Failed;
            };
            let result = stream_socket.borrow_mut().write(buf.span());
            if result < 0 {
                return SocketException::Failed;
            }
            buf.did_consume(result);
            if buf.bytes_remaining() == 0 {
                return SocketException::Success;
            }
            if result == 0 {
                return SocketException::Failed;
            }
        }
    }
}

/// `WifiDirectSocket`: a socket that the streams share. Close it on the same
/// thread that made it, since the socket is not `Send`.
pub struct WifiDirectSocket {
    /// `handle_`: the platform handle, which is released by `Close`.
    handle: Option<OwnedFd>,
    /// `stream_socket_`: the socket, until it is closed.
    stream_socket: Option<Rc<RefCell<dyn StreamSocket>>>,
    input_stream: SocketInputStream,
    output_stream: SocketOutputStream,
}

impl WifiDirectSocket {
    /// `WifiDirectSocket::WifiDirectSocket` without a platform handle.
    pub fn new(stream_socket: Rc<RefCell<dyn StreamSocket>>, histograms: Histograms) -> Self {
        Self {
            handle: None,
            input_stream: SocketInputStream::new(Rc::clone(&stream_socket), histograms.clone()),
            output_stream: SocketOutputStream::new(Rc::clone(&stream_socket), histograms),
            stream_socket: Some(stream_socket),
        }
    }

    /// `WifiDirectSocket::WifiDirectSocket` with a platform handle.
    pub fn with_handle(
        handle: OwnedFd,
        stream_socket: Rc<RefCell<dyn StreamSocket>>,
        histograms: Histograms,
    ) -> Self {
        let mut socket = Self::new(stream_socket, histograms);
        socket.handle = Some(handle);
        socket
    }

    /// `GetInputStream`.
    pub fn get_input_stream(&mut self) -> &mut SocketInputStream {
        &mut self.input_stream
    }

    /// `GetOutputStream`.
    pub fn get_output_stream(&mut self) -> &mut SocketOutputStream {
        &mut self.output_stream
    }

    /// `Close`. The first call closes the socket. A later call fails, since
    /// the socket is gone.
    pub fn close(&mut self) -> SocketException {
        // Releases the platform handle.
        self.handle = None;

        if self.stream_socket.is_none() {
            return SocketException::Failed;
        }

        // The streams forget the socket before it is closed.
        self.input_stream.close();
        self.output_stream.close();

        self.close_socket();
        SocketException::Success
    }

    /// `CloseSocket`: destroys the socket. The C++ runs this on the task
    /// runner of the socket; here it runs on the calling thread.
    fn close_socket(&mut self) {
        self.stream_socket = None;
    }
}

impl Drop for WifiDirectSocket {
    /// `~WifiDirectSocket`: closes the socket.
    fn drop(&mut self) {
        let _ = self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `FakeStreamSocket`.
    #[derive(Default)]
    struct FakeStreamSocket {
        write_data: Vec<u8>,
        data_to_read: Vec<u8>,
        read_error: Option<i32>,
    }

    impl StreamSocket for FakeStreamSocket {
        fn read(&mut self, buffer: &mut [u8]) -> i32 {
            if let Some(error) = self.read_error {
                return error;
            }
            let count = buffer.len().min(self.data_to_read.len());
            buffer[..count].copy_from_slice(&self.data_to_read[..count]);
            i32::try_from(count).unwrap_or(i32::MAX)
        }

        fn write(&mut self, buffer: &[u8]) -> i32 {
            self.write_data = buffer.to_vec();
            i32::try_from(buffer.len()).unwrap_or(i32::MAX)
        }
    }

    fn test_data() -> Vec<u8> {
        vec![0x01, 0x02, 0x03, 0x04]
    }

    fn fake_socket() -> Rc<RefCell<FakeStreamSocket>> {
        Rc::new(RefCell::new(FakeStreamSocket::default()))
    }

    fn as_dyn(socket: &Rc<RefCell<FakeStreamSocket>>) -> Rc<RefCell<dyn StreamSocket>> {
        Rc::clone(socket) as Rc<RefCell<dyn StreamSocket>>
    }

    #[test]
    fn close() {
        let socket = fake_socket();
        let mut wifi_direct_socket = WifiDirectSocket::new(as_dyn(&socket), Histograms::default());
        assert!(wifi_direct_socket.close().ok());
    }

    #[test]
    fn close_multiple_calls() {
        let socket = fake_socket();
        let mut wifi_direct_socket = WifiDirectSocket::new(as_dyn(&socket), Histograms::default());
        assert!(wifi_direct_socket.close().ok());
        assert!(!wifi_direct_socket.close().ok());
    }

    #[test]
    fn socket_input_stream_read() {
        let socket = fake_socket();
        socket.borrow_mut().data_to_read = test_data();
        let histograms = Histograms::default();
        let mut input_stream = SocketInputStream::new(as_dyn(&socket), histograms.clone());
        assert_eq!(histograms.total(READ_RESULT_METRIC_NAME), 0);

        let result = input_stream.read(test_data().len() as i64);
        assert_eq!(result, Ok(test_data()));
        assert_eq!(histograms.total(READ_RESULT_METRIC_NAME), 1);
        assert_eq!(histograms.count(READ_RESULT_METRIC_NAME, 1), 1);
    }

    #[test]
    fn socket_input_stream_read_error() {
        let socket = fake_socket();
        socket.borrow_mut().read_error = Some(net_base_s2::net_error_list::ERR_FAILED);
        let histograms = Histograms::default();
        let mut input_stream = SocketInputStream::new(as_dyn(&socket), histograms.clone());
        assert_eq!(histograms.total(READ_RESULT_METRIC_NAME), 0);

        let result = input_stream.read(1);
        assert_eq!(result, Err(SocketException::Failed));
        assert_eq!(histograms.total(READ_RESULT_METRIC_NAME), 1);
        assert_eq!(histograms.count(READ_RESULT_METRIC_NAME, 0), 1);
    }

    #[test]
    fn socket_input_stream_read_after_close() {
        let socket = fake_socket();
        socket.borrow_mut().data_to_read = test_data();
        let histograms = Histograms::default();
        let mut input_stream = SocketInputStream::new(as_dyn(&socket), histograms.clone());
        assert_eq!(histograms.total(READ_RESULT_METRIC_NAME), 0);

        input_stream.close();
        let result = input_stream.read(1);
        assert_eq!(result, Err(SocketException::Failed));
        assert_eq!(histograms.total(READ_RESULT_METRIC_NAME), 1);
        assert_eq!(histograms.count(READ_RESULT_METRIC_NAME, 0), 1);
    }

    #[test]
    fn socket_output_stream_write() {
        let socket = fake_socket();
        let histograms = Histograms::default();
        let mut output_stream = SocketOutputStream::new(as_dyn(&socket), histograms.clone());
        assert_eq!(histograms.total(WRITE_RESULT_METRIC_NAME), 0);

        let result = output_stream.write(&test_data());
        assert!(result.ok());
        assert_eq!(socket.borrow().write_data, test_data());
        assert_eq!(histograms.total(WRITE_RESULT_METRIC_NAME), 1);
        assert_eq!(histograms.count(WRITE_RESULT_METRIC_NAME, 1), 1);
    }

    #[test]
    fn socket_output_stream_write_after_close() {
        let socket = fake_socket();
        let histograms = Histograms::default();
        let mut output_stream = SocketOutputStream::new(as_dyn(&socket), histograms.clone());

        output_stream.close();
        let result = output_stream.write(&test_data());
        assert!(!result.ok());
        assert!(socket.borrow().write_data.is_empty());
        assert_eq!(histograms.total(WRITE_RESULT_METRIC_NAME), 1);
        assert_eq!(histograms.count(WRITE_RESULT_METRIC_NAME, 0), 1);
    }
}
