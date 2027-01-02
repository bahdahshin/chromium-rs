// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/printing/ppd_line_reader.h` and `.cc`: reads a PPD file line by
//! line, from plain or gzip-compressed contents.
//!
//! Differences from the C++:
//! - `Create` takes a copy of `contents`. The C++ reader borrows the string, and
//!   the Rust reader owns its bytes, so it has no lifetime.
//! - Lines and the remaining content are `Vec<u8>`, not `std::string`. A PPD is
//!   often ISO-Latin-1, which is not always valid UTF-8.
//! - The gzip decoder is the [`GzipSourceStreamEnv::inflate_factory`] of the
//!   caller, so `Create` takes the [`GzipSourceStreamEnv`]. The C++ code makes
//!   its own zlib stream.
//! - The C++ `LOG(FATAL)` for an asynchronous read panics here, as the
//!   string source never completes asynchronously.

use std::rc::Rc;

use chrome_updater_s3::net::filter::gzip_header::GZipHeader;
use net_base_s2::net_error_list::{ERR_FAILED, ERR_INVALID_ARGUMENT, OK};
use net_base_s4::io_buffer::{FillOnceIOBuffer, IOBuffer};
use net_http_s1::source_stream_type::SourceStreamType;
use net_http_s11::gzip_source_stream::{GzipSourceStream, GzipSourceStreamEnv};
use net_url_request_s3::source_stream::SourceStream;

/// `kPPDMagicNumberString`: the start of every PPD file.
const PPD_MAGIC_NUMBER_STRING: &[u8] = b"*PPD-Adobe:";

/// Chunk size of reads from the underlying source stream.
const READ_BUF_CAPACITY: usize = 1024;

fn is_newline(c: u8) -> bool {
    c == b'\n' || c == b'\r'
}

/// `chromeos::PpdLineReader`.
pub trait PpdLineReader {
    /// Gets the contents of the next non-empty line into `line`. Returns true
    /// on success, and false if there was nothing left to read or an error
    /// occurred. Lines longer than the max line length are skipped. To tell
    /// the end of input from an error, use [`PpdLineReader::error`].
    fn next_line(&mut self, line: &mut Vec<u8>) -> bool;

    /// Returns everything from the current position to the end of the PPD, or
    /// to the first error. The content is not checked. To tell the end of input
    /// from an error, use [`PpdLineReader::error`].
    fn remaining_content(&mut self) -> Vec<u8>;

    /// Whether an error occurred while reading.
    fn error(&self) -> bool;
}

/// `PpdLineReader::Create(contents, max_line_length)`. `contents` may or may
/// not be gzip-compressed.
pub fn create(
    contents: &[u8],
    max_line_length: usize,
    env: GzipSourceStreamEnv,
) -> Box<dyn PpdLineReader> {
    Box::new(PpdLineReaderImpl::new(contents, max_line_length, env))
}

/// `PpdLineReader::ContainsMagicNumber(contents, max_line_length)`: whether the
/// first line of `contents` is the PPD magic number.
pub fn contains_magic_number(
    contents: &[u8],
    max_line_length: usize,
    env: GzipSourceStreamEnv,
) -> bool {
    let mut reader = create(contents, max_line_length, env);
    let mut line = Vec::new();
    reader.next_line(&mut line) && line.starts_with(PPD_MAGIC_NUMBER_STRING)
}

/// `StringSourceStream`: a source stream over a copy of the contents. It reads
/// synchronously, so it never uses the callback.
struct StringSourceStream {
    src: Vec<u8>,
    read_ofs: usize,
}

impl SourceStream for StringSourceStream {
    fn stream_type(&self) -> SourceStreamType {
        SourceStreamType::Unknown
    }

    fn read(
        &mut self,
        dest_buffer: Rc<dyn IOBuffer>,
        buffer_size: i32,
        _callback: Box<dyn FnOnce(i32)>,
    ) -> i32 {
        let Ok(buffer_size) = usize::try_from(buffer_size) else {
            return ERR_INVALID_ARGUMENT;
        };
        if !self.may_have_more_bytes() {
            return OK;
        }
        let read_size = (self.src.len() - self.read_ofs).min(buffer_size);
        let chunk = &self.src[self.read_ofs..self.read_ofs + read_size];
        if !dest_buffer.fill(chunk) {
            return ERR_FAILED;
        }
        self.read_ofs += read_size;
        i32::try_from(read_size).unwrap_or(ERR_FAILED)
    }

    fn description(&self) -> String {
        String::new()
    }

    fn may_have_more_bytes(&self) -> bool {
        self.read_ofs < self.src.len()
    }
}

/// `PpdLineReaderImpl`.
struct PpdLineReaderImpl {
    /// Any lines longer than this are silently discarded.
    max_line_length: usize,
    /// The bytes of the last chunk read. `read_ofs` is the offset of the next
    /// byte in it. Together they are `read_buf_size_` and `read_ofs_`.
    chunk: Vec<u8>,
    read_ofs: usize,
    /// Whether the end of the source stream was reached.
    eof: bool,
    /// Whether a read failed.
    error: bool,
    /// The input: the gzip stream or the string stream. `None` if the gzip
    /// stream could not be made, which reads as a failed stream.
    input: Option<Box<dyn SourceStream>>,
}

impl PpdLineReaderImpl {
    fn new(contents: &[u8], max_line_length: usize, env: GzipSourceStreamEnv) -> Self {
        let upstream: Box<dyn SourceStream> = Box::new(StringSourceStream {
            src: contents.to_vec(),
            read_ofs: 0,
        });
        let input: Option<Box<dyn SourceStream>> = if GZipHeader::has_gzip_header(contents) {
            GzipSourceStream::create(upstream, SourceStreamType::Gzip, env)
                .map(|stream| Box::new(stream) as Box<dyn SourceStream>)
        } else {
            Some(upstream)
        };
        Self {
            max_line_length,
            chunk: Vec::new(),
            read_ofs: 0,
            eof: false,
            error: false,
            input,
        }
    }

    /// `ReadNextChunk()`: reads the next chunk of the input. Does nothing after
    /// the end of the input.
    fn read_next_chunk(&mut self) {
        if self.eof() {
            return;
        }
        self.read_ofs = 0;
        let Some(input) = self.input.as_mut() else {
            self.eof = true;
            self.error = true;
            self.chunk.clear();
            return;
        };
        // The stream fills this buffer, and never calls back: the C++ code
        // reports an asynchronous read as a fatal error.
        let buffer = Rc::new(FillOnceIOBuffer::new(READ_BUF_CAPACITY));
        let capacity = i32::try_from(READ_BUF_CAPACITY).unwrap_or(0);
        let result = input.read(
            buffer.clone(),
            capacity,
            Box::new(|_| panic!("Unexpected async read")),
        );
        match usize::try_from(result) {
            Ok(size) if size > 0 => {
                let span = buffer.span();
                self.chunk = span.get(..size).unwrap_or(span).to_vec();
            }
            _ => {
                self.eof = true;
                self.error = result < 0;
                self.chunk.clear();
            }
        }
    }

    /// `Eof()`: whether the end of the input was reached.
    fn eof(&self) -> bool {
        self.eof
    }

    /// `NextChar()`: consumes and returns the next byte. At the end of the input
    /// it returns 0 and sets `eof`, so check [`Self::eof`] before using the
    /// result.
    fn next_char(&mut self) -> u8 {
        if self.read_ofs == self.chunk.len() {
            self.read_next_chunk();
            if self.chunk.is_empty() {
                return 0;
            }
        }
        let byte = self.chunk.get(self.read_ofs).copied().unwrap_or(0);
        self.read_ofs += 1;
        byte
    }

    /// `SkipToNextLine()`: skips input up to and including the next newline.
    /// Returns false if the end of the input comes first.
    fn skip_to_next_line(&mut self) -> bool {
        loop {
            let c = self.next_char();
            if self.eof() {
                return false;
            }
            if is_newline(c) {
                return true;
            }
        }
    }
}

impl PpdLineReader for PpdLineReaderImpl {
    fn next_line(&mut self, line: &mut Vec<u8>) -> bool {
        // The outer loop retries: if a line is too long, the next one is read
        // after the next newline.
        loop {
            line.clear();
            while line.len() <= self.max_line_length {
                let c = self.next_char();
                if self.eof() {
                    return !line.is_empty();
                }
                if is_newline(c) {
                    return true;
                }
                line.push(c);
            }
            // The line is too long: skip the rest of it and try again.
            if !self.skip_to_next_line() {
                return false;
            }
        }
    }

    fn remaining_content(&mut self) -> Vec<u8> {
        let mut content = self.chunk.get(self.read_ofs..).unwrap_or_default().to_vec();
        self.read_next_chunk();
        while !self.chunk.is_empty() {
            content.extend_from_slice(&self.chunk);
            self.read_next_chunk();
        }
        content
    }

    fn error(&self) -> bool {
        self.error
    }
}

#[cfg(test)]
mod tests;
