// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/native_messaging/native_messaging_writer.{h,cc}`.
//!
//! `base::File` is a `std::fs::File` here. The message length is written in
//! the platform's native byte order, as in the C++.

use std::fs::File;
use std::io::Write;

use chromium_base::value::Value;

/// `MessageLengthType`.
type MessageLengthType = u32;

/// `kMaximumMessageSize`: the longest body that the writer accepts.
const MAXIMUM_MESSAGE_SIZE: usize = 1024 * 1024;

/// Writes length-prefixed JSON messages to a Native Messaging client.
#[derive(Debug)]
pub struct NativeMessagingWriter {
    write_stream: File,
    fail: bool,
}

impl NativeMessagingWriter {
    /// Takes ownership of `file`.
    pub fn new(file: File) -> Self {
        Self {
            write_stream: file,
            fail: false,
        }
    }

    /// Sends `message` to the Native Messaging client. Returns true if all of
    /// the header and the body were written.
    ///
    /// # Panics
    ///
    /// Panics if the serialized message is longer than 1 MiB, as the C++
    /// `CHECK_LE` does.
    pub fn write_message(&mut self, message: &Value) -> bool {
        if self.fail {
            return false;
        }
        let message_json = message.to_json();
        assert!(
            message_json.len() <= MAXIMUM_MESSAGE_SIZE,
            "native messaging message too large"
        );
        // The length always fits, since the size is at most 1 MiB.
        let Ok(message_length) = MessageLengthType::try_from(message_json.len()) else {
            return false;
        };
        let stream = &mut self.write_stream;
        if stream.write_all(&message_length.to_ne_bytes()).is_err() {
            self.fail = true;
            return false;
        }
        if stream.write_all(message_json.as_bytes()).is_err() {
            self.fail = true;
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use chromium_base::value::{Dict, Value};

    use super::*;

    fn make_pipe() -> (File, File) {
        let (reader, writer) = std::io::pipe().unwrap_or_else(|e| panic!("pipe: {e}"));
        // A pipe end becomes a std::fs::File through its file descriptor.
        (
            File::from(std::os::fd::OwnedFd::from(reader)),
            File::from(std::os::fd::OwnedFd::from(writer)),
        )
    }

    fn parse_dict(bytes: &[u8]) -> Value {
        Value::from_json(std::str::from_utf8(bytes).unwrap_or_else(|e| panic!("utf8: {e}")))
            .unwrap_or_else(|| panic!("json"))
    }

    fn read_message(read_file: &mut File) -> Option<Vec<u8>> {
        let mut header = [0u8; 4];
        if read_file.read_exact(&mut header).is_err() {
            return None;
        }
        let length = u32::from_ne_bytes(header) as usize;
        let mut body = vec![0u8; length];
        read_file.read_exact(&mut body).ok()?;
        Some(body)
    }

    #[test]
    fn good_message() {
        let (mut read_file, write_file) = make_pipe();
        let mut writer = NativeMessagingWriter::new(write_file);
        let mut dict = Dict::new();
        dict.insert("foo".to_string(), Value::Int(42));
        let message = Value::Dict(dict.clone());
        assert!(writer.write_message(&message));

        let body = read_message(&mut read_file).unwrap_or_else(|| panic!("message"));
        assert_eq!(parse_dict(&body), Value::Dict(dict));

        // No extra data: the read hits end of file.
        drop(writer);
        let mut eof_buffer = [0u8; 1];
        assert_eq!(read_file.read(&mut eof_buffer).unwrap_or(0), 0);
    }

    #[test]
    fn second_message() {
        let (mut read_file, write_file) = make_pipe();
        let mut writer = NativeMessagingWriter::new(write_file);
        let mut dict = Dict::new();
        dict.insert("foo".to_string(), Value::Int(42));
        let messages = [Value::Dict(Dict::new()), Value::Dict(dict)];
        assert!(writer.write_message(&messages[0]));
        assert!(writer.write_message(&messages[1]));
        drop(writer);

        for message in &messages {
            let body = read_message(&mut read_file).unwrap_or_else(|| panic!("message"));
            assert_eq!(&parse_dict(&body), message);
        }
        assert!(read_message(&mut read_file).is_none());
    }

    #[test]
    fn failed_write() {
        let (read_file, write_file) = make_pipe();
        // Close the read end so that writing fails immediately.
        drop(read_file);
        let mut writer = NativeMessagingWriter::new(write_file);
        assert!(!writer.write_message(&Value::Dict(Dict::new())));
    }

    #[test]
    fn corrupt_stream_stays_failed() {
        let (read_file, write_file) = make_pipe();
        drop(read_file);
        let mut writer = NativeMessagingWriter::new(write_file);
        assert!(!writer.write_message(&Value::Dict(Dict::new())));
        assert!(!writer.write_message(&Value::Dict(Dict::new())));
    }
}
