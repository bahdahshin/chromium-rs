// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/services/sharing/nearby/platform`.
//!
//! The Nearby Connections API types that these files use are not in any
//! crate. The two below are the ones the ported files need. They are stand-ins
//! with the same fields as `nearby::Exception` and `nearby::Uuid`.

pub mod ble_v2_remote_peripheral;
pub mod ble_v2_server_socket;
pub mod bluetooth_utils;
pub mod condition_variable;
pub mod input_file;
pub mod mutex;
pub mod nearby_platform_metrics;

/// `nearby::Exception`. The files in this port return `kSuccess` and `kIo`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exception {
    /// `kSuccess`.
    Success,
    /// `kIo`.
    Io,
}

/// `nearby::ByteArray`.
pub type ByteArray = Vec<u8>;

/// `nearby::InputStream`. An `ExceptionOr` is a `Result`.
pub trait InputStream {
    fn read(&self, size: i64) -> Result<ByteArray, Exception>;
    fn close(&self) -> Exception;

    /// `InputStream::ReadExactly`, which the files here do not override: it
    /// reads until `size` bytes are read, and fails with the exception of
    /// `read`, or with `Io` when `read` gives no bytes.
    fn read_exactly(&self, size: i64) -> Result<ByteArray, Exception> {
        let wanted = usize::try_from(size).unwrap_or(0);
        let mut data = ByteArray::new();
        while data.len() < wanted {
            let chunk = self.read(i64::try_from(wanted - data.len()).unwrap_or(i64::MAX))?;
            if chunk.is_empty() {
                return Err(Exception::Io);
            }
            data.extend_from_slice(&chunk);
        }
        Ok(data)
    }
}

/// `nearby::OutputStream`.
pub trait OutputStream {
    fn write(&self, data: &ByteArray) -> Exception;
    fn flush(&self) -> Exception;
    fn close(&self) -> Exception;
}

/// `api::ble_v2::BleSocket`.
pub trait BleSocket {
    fn get_input_stream(&self) -> &dyn InputStream;
    fn get_output_stream(&self) -> &dyn OutputStream;
    fn close(&self) -> Exception;
    /// Takes `&mut self` because the C++ method stores the peripheral it makes.
    fn get_remote_peripheral_id(&mut self) -> u64;
}

/// `nearby::Uuid`: a 128-bit UUID as two 64-bit halves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Uuid {
    pub most_sig_bits: u64,
    pub least_sig_bits: u64,
}
