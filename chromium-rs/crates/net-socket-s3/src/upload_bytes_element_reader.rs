// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/upload_bytes_element_reader.h` and
//! `net/base/upload_bytes_element_reader.cc`.
//!
//! `UploadBytesElementReader` reads a byte slice that the caller keeps alive.
//! `UploadOwnedBytesElementReader` takes its bytes, so it is the same reader
//! over a `Vec<u8>`.

use net_base_s2::net_error_list::{Error, OK};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::upload_element_reader::UploadElementReader;

/// Reads the bytes of a slice that the caller owns and keeps alive.
#[derive(Debug)]
pub struct UploadBytesElementReader<B> {
    bytes_storage: B,
    offset: usize,
}

impl<'a> UploadBytesElementReader<&'a [u8]> {
    /// Creates a reader over `bytes`. The bytes are not copied.
    pub fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes_storage: bytes,
            offset: 0,
        }
    }

    /// The bytes that this reader reads.
    pub fn bytes(&self) -> &[u8] {
        self.bytes_storage
    }
}

/// A reader that owns its bytes, as `UploadOwnedBytesElementReader` does.
pub type UploadOwnedBytesElementReader = UploadBytesElementReader<Vec<u8>>;

impl UploadBytesElementReader<Vec<u8>> {
    /// Creates a reader that takes the bytes out of `data`. `data` is left
    /// empty, as the C++ constructor clears it.
    pub fn new_owned(data: &mut Vec<u8>) -> Self {
        Self {
            bytes_storage: std::mem::take(data),
            offset: 0,
        }
    }

    /// Creates a reader with a copy of `string`.
    pub fn create_with_string(string: &[u8]) -> Self {
        Self {
            bytes_storage: string.to_vec(),
            offset: 0,
        }
    }

    /// The bytes that this reader reads.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes_storage
    }
}

impl<B: AsRef<[u8]>> UploadBytesElementReader<B> {
    fn bytes_ref(&self) -> &[u8] {
        self.bytes_storage.as_ref()
    }
}

impl<B: AsRef<[u8]>> UploadElementReader for UploadBytesElementReader<B> {
    fn init(&mut self, _callback: CompletionOnceCallback) -> Error {
        self.offset = 0;
        OK
    }

    fn get_content_length(&self) -> u64 {
        self.bytes_ref().len() as u64
    }

    fn bytes_remaining(&self) -> u64 {
        // `offset` never passes the end, so this does not underflow.
        (self.bytes_ref().len() - self.offset) as u64
    }

    fn is_in_memory(&self) -> bool {
        true
    }

    /// Copies up to `buf.len()` bytes into `buf`, and returns their number.
    /// The reader never returns `ERR_IO_PENDING`, and the callback is not run.
    fn read(&mut self, buf: &mut [u8], _callback: CompletionOnceCallback) -> Error {
        let remaining = self.bytes_ref().len() - self.offset;
        let count = remaining.min(buf.len());
        let bytes = self.bytes_ref();
        let Some(source) = bytes.get(self.offset..self.offset + count) else {
            return 0;
        };
        if let Some(destination) = buf.get_mut(..count) {
            destination.copy_from_slice(source);
        }
        self.offset += count;
        // `count` fits in `i32` when it is at most the length of a buffer
        // that the caller sizes with `i32`.
        i32::try_from(count).unwrap_or(i32::MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    fn noop_callback() -> CompletionOnceCallback {
        Box::new(|_| {})
    }

    fn setup() -> Vec<u8> {
        b"123abc".to_vec()
    }

    #[test]
    fn read_partially() {
        let bytes = setup();
        let mut reader = UploadBytesElementReader::new(&bytes);
        assert_eq!(OK, reader.init(noop_callback()));
        assert_eq!(6, reader.get_content_length());
        assert_eq!(6, reader.bytes_remaining());
        assert!(reader.is_in_memory());

        let mut buf = vec![0_u8; bytes.len() / 2];
        let size = buf.len();
        assert_eq!(size as i32, reader.read(&mut buf, noop_callback()));
        assert_eq!(6 - size as u64, reader.bytes_remaining());
        assert_eq!(&bytes[..size], buf.as_slice());
    }

    #[test]
    fn read_all() {
        let bytes = setup();
        let mut reader = UploadBytesElementReader::new(&bytes);
        assert_eq!(OK, reader.init(noop_callback()));
        let mut buf = vec![0_u8; bytes.len()];
        assert_eq!(6, reader.read(&mut buf, noop_callback()));
        assert_eq!(0, reader.bytes_remaining());
        assert_eq!(bytes, buf);
        // Try to read again.
        assert_eq!(0, reader.read(&mut buf, noop_callback()));
    }

    #[test]
    fn read_too_much() {
        let bytes = setup();
        let mut reader = UploadBytesElementReader::new(&bytes);
        assert_eq!(OK, reader.init(noop_callback()));
        let mut buf = vec![0_u8; bytes.len() * 2];
        assert_eq!(6, reader.read(&mut buf, noop_callback()));
        assert_eq!(0, reader.bytes_remaining());
        assert_eq!(bytes, buf[..bytes.len()].to_vec());
    }

    #[test]
    fn multiple_init() {
        let bytes = setup();
        let mut reader = UploadBytesElementReader::new(&bytes);
        assert_eq!(OK, reader.init(noop_callback()));
        let mut buf = vec![0_u8; bytes.len()];
        assert_eq!(6, reader.read(&mut buf, noop_callback()));
        assert_eq!(0, reader.bytes_remaining());
        assert_eq!(bytes, buf);

        // Call init() again to reset the state.
        assert_eq!(OK, reader.init(noop_callback()));
        assert_eq!(6, reader.get_content_length());
        assert_eq!(6, reader.bytes_remaining());

        // Read again.
        let mut buf2 = vec![0_u8; bytes.len()];
        assert_eq!(6, reader.read(&mut buf2, noop_callback()));
        assert_eq!(0, reader.bytes_remaining());
        assert_eq!(bytes, buf2);
    }

    #[test]
    fn owned_reader_takes_the_bytes() {
        let mut data = b"owned".to_vec();
        let mut reader = UploadOwnedBytesElementReader::new_owned(&mut data);
        assert!(data.is_empty());
        assert_eq!(b"owned", reader.bytes());
        assert_eq!(OK, reader.init(noop_callback()));
        let mut buf = [0_u8; 8];
        assert_eq!(5, reader.read(&mut buf, noop_callback()));
        assert_eq!(b"owned", &buf[..5]);
        assert_eq!(0, reader.bytes_remaining());
    }

    #[test]
    fn create_with_string_copies_non_utf8_bytes() {
        let source = [0xff_u8, 0x00, b'a'];
        let mut reader = UploadOwnedBytesElementReader::create_with_string(&source);
        assert_eq!(OK, reader.init(noop_callback()));
        assert_eq!(3, reader.get_content_length());
        let mut buf = [0_u8; 3];
        assert_eq!(3, reader.read(&mut buf, noop_callback()));
        assert_eq!(source, buf);
    }

    #[test]
    fn callback_is_not_run() {
        let bytes = setup();
        let ran = Rc::new(Cell::new(false));
        let flag = Rc::clone(&ran);
        let mut reader = UploadBytesElementReader::new(&bytes);
        let mut buf = [0_u8; 2];
        reader.read(
            &mut buf,
            Box::new(move |_| {
                flag.set(true);
            }),
        );
        assert!(!ran.get());
    }
}
