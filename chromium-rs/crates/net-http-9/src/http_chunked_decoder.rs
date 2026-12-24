// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_chunked_decoder.{h,cc}`, the C++ code path only.
//!
//! The C++ class has a second implementation in Rust behind a feature flag.
//! That implementation is not part of this crate. The algorithm here is the
//! C++ one.

/// The longest chunk line that is buffered between calls to
/// [`HttpChunkedDecoder::filter_buf`]. Longer lines are an error, unless the
/// whole line is in one buffer. (`kMaxLineBufLen`)
pub const MAX_LINE_BUF_LEN: usize = 16384;

/// `ERR_INVALID_CHUNKED_ENCODING` from `net/base/net_error_list.h`.
pub const ERR_INVALID_CHUNKED_ENCODING: i32 = -321;

/// The input is not valid chunked encoding. The C++ code returns
/// `ERR_INVALID_CHUNKED_ENCODING` in this case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidChunkedEncoding;

/// Decodes a body sent with the chunked transfer coding (RFC 7230 section
/// 4.1). Trailers are read and ignored.
///
/// The decoder is fed the body in pieces. It removes the chunk markers in
/// place and reports how much decoded data is at the front of each buffer.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct HttpChunkedDecoder {
    // The number of bytes left in the current chunk.
    chunk_remaining: u64,
    // A partial chunk-size or CRLF line from an earlier call.
    line_buf: Vec<u8>,
    // True while waiting for the CRLF that ends a chunk's data.
    chunk_terminator_remaining: bool,
    // Set when the last chunk (size 0) has been read.
    reached_last_chunk: bool,
    // Set when the CRLF after the trailers has been read.
    reached_eof: bool,
    // Bytes that came after the final CRLF. The C++ type is `int`.
    bytes_after_eof: usize,
}

impl HttpChunkedDecoder {
    /// Creates a decoder at the start of a chunked body.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns true once the final CRLF has been read.
    pub fn reached_eof(&self) -> bool {
        self.reached_eof
    }

    /// Returns the number of bytes after the final CRLF.
    pub fn bytes_after_eof(&self) -> usize {
        self.bytes_after_eof
    }

    /// Removes chunk markers from `buf` in place and returns the length of the
    /// decoded data at the front of `buf`. Call [`Self::reached_eof`] afterwards
    /// to see whether the body ended.
    ///
    /// On error, `buf` may have been partly rewritten, and the decoder state
    /// is not meaningful any more.
    pub fn filter_buf(&mut self, buf: &mut [u8]) -> Result<usize, InvalidChunkedEncoding> {
        // `start` is the first unread byte. Decoded data is written at the same
        // position, so the output is `buf[..start]` when the loop ends.
        let mut start = 0;
        let mut end = buf.len();
        while start < end {
            if self.chunk_remaining > 0 {
                let available = end - start;
                let num = usize::try_from(self.chunk_remaining)
                    .unwrap_or(usize::MAX)
                    .min(available);
                // `num` is at most `chunk_remaining`, so this cannot underflow.
                self.chunk_remaining -= num as u64;
                start += num;

                // After each chunk's data there should be a CRLF.
                if self.chunk_remaining == 0 {
                    self.chunk_terminator_remaining = true;
                }
                continue;
            } else if self.reached_eof {
                self.bytes_after_eof += end - start;
                break; // Done!
            }

            let Some(unread) = buf.get(start..end) else {
                break;
            };
            let consumed = self.scan_for_chunk_remaining(unread)?;

            // Move the unread rest down to the write position.
            buf.copy_within(start + consumed..end, start);
            end -= consumed;
        }
        Ok(start)
    }

    /// Looks at `buf` for the next line and acts on it. Returns the number of
    /// bytes of `buf` that were used.
    ///
    /// If the line is not complete yet, all of `buf` is kept in `line_buf`.
    fn scan_for_chunk_remaining(&mut self, buf: &[u8]) -> Result<usize, InvalidChunkedEncoding> {
        let mut parts = buf.splitn(2, |&b| b == b'\n');
        let before_lf = parts.next().unwrap_or(&[]);
        if parts.next().is_none() {
            // No LF yet. Save the partial line and wait for more data.
            // Ignore a trailing CR.
            let piece = strip_trailing_cr(buf);
            if self.line_buf.len() + piece.len() > MAX_LINE_BUF_LEN {
                return Err(InvalidChunkedEncoding); // Chunked line length too long.
            }
            self.line_buf.extend_from_slice(piece);
            return Ok(buf.len());
        }

        let bytes_consumed = before_lf.len() + 1;
        let line = strip_trailing_cr(before_lf);

        // Make the line the full buffered line when there is a partial one.
        if self.line_buf.is_empty() {
            self.process_line(line)?;
        } else {
            if self.line_buf.len() + line.len() > MAX_LINE_BUF_LEN {
                return Err(InvalidChunkedEncoding); // Chunked line length too long.
            }
            // Take the buffer so that it can be read while `self` is changed.
            // On error it goes back, as the C++ code leaves it in place.
            let mut full = std::mem::take(&mut self.line_buf);
            full.extend_from_slice(line);
            if let Err(error) = self.process_line(&full) {
                self.line_buf = full;
                return Err(error);
            }
        }
        self.line_buf.clear();
        Ok(bytes_consumed)
    }

    /// Acts on one complete line (without its CRLF). `line` is the chunk-size
    /// line, the CRLF after a chunk's data, the terminating CRLF, or a trailer.
    fn process_line(&mut self, line: &[u8]) -> Result<(), InvalidChunkedEncoding> {
        if self.reached_last_chunk {
            if line.is_empty() {
                self.reached_eof = true;
            }
            // Otherwise this is a trailer line. Trailers are not used.
        } else if self.chunk_terminator_remaining {
            if !line.is_empty() {
                return Err(InvalidChunkedEncoding); // Chunk data not terminated properly.
            }
            self.chunk_terminator_remaining = false;
        } else if !line.is_empty() {
            // Ignore any chunk-extensions.
            let chunk_size_text = line.split(|&b| b == b';').next().unwrap_or(line);
            let chunk_size = parse_chunk_size(chunk_size_text).ok_or(InvalidChunkedEncoding)?;
            self.chunk_remaining = chunk_size;
            if chunk_size == 0 {
                self.reached_last_chunk = true;
            }
        } else {
            return Err(InvalidChunkedEncoding); // Missing chunk-size.
        }
        Ok(())
    }
}

/// Returns `line` without one trailing CR, if there is one.
fn strip_trailing_cr(line: &[u8]) -> &[u8] {
    match line.split_last() {
        Some((b'\r', rest)) => rest,
        _ => line,
    }
}

/// Converts a chunk-size to a number.
///
/// The C++ code is stricter than RFC 7230 here. It takes only hex digits,
/// with trailing spaces allowed. Signs and a `0x` prefix are rejected. The
/// value must fit in an `int64_t`.
fn parse_chunk_size(buf: &[u8]) -> Option<u64> {
    // Strip trailing spaces.
    let mut digits = buf;
    while let Some((b' ', rest)) = digits.split_last() {
        digits = rest;
    }
    // An empty value fails in the C++ hex parser, so it fails here too.
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    let mut value: u64 = 0;
    for &digit in digits {
        let digit_value = char::from(digit).to_digit(16)?;
        value = value.checked_mul(16)?.checked_add(u64::from(digit_value))?;
    }
    // The C++ value is an int64_t, so it must not be larger than the maximum.
    if value > i64::MAX.unsigned_abs() {
        return None;
    }
    Some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_test(
        inputs: &[&[u8]],
        expected_output: &[u8],
        expected_eof: bool,
        bytes_after_eof: usize,
    ) {
        let mut decoder = HttpChunkedDecoder::new();
        assert!(!decoder.reached_eof());
        let mut result = Vec::new();
        for input in inputs {
            // filter_buf() modifies the input, so copy it.
            let mut copy = input.to_vec();
            let n = decoder.filter_buf(&mut copy).expect("no error");
            result.extend_from_slice(&copy[..n]);
        }
        assert_eq!(expected_output, result.as_slice());
        assert_eq!(expected_eof, decoder.reached_eof());
        assert_eq!(bytes_after_eof, decoder.bytes_after_eof());
    }

    fn run_test_until_failure(inputs: &[&[u8]], fail_index: usize) {
        let mut decoder = HttpChunkedDecoder::new();
        assert!(!decoder.reached_eof());
        for (i, input) in inputs.iter().enumerate() {
            let mut copy = input.to_vec();
            if decoder.filter_buf(&mut copy).is_err() {
                assert_eq!(fail_index, i);
                return;
            }
        }
        panic!("should have failed on the {fail_index} iteration of the loop");
    }

    #[test]
    fn basic() {
        run_test(&[b"B\r\nhello hello\r\n0\r\n\r\n"], b"hello hello", true, 0);
    }

    #[test]
    fn one_chunk() {
        run_test(&[b"5\r\nhello\r\n"], b"hello", false, 0);
    }

    #[test]
    fn typical() {
        run_test(
            &[
                b"5\r\nhello\r\n",
                b"1\r\n \r\n",
                b"5\r\nworld\r\n",
                b"0\r\n\r\n",
            ],
            b"hello world",
            true,
            0,
        );
    }

    #[test]
    fn incremental() {
        run_test(
            &[
                b"5", b"\r", b"\n", b"hello", b"\r", b"\n", b"0", b"\r", b"\n", b"\r", b"\n",
            ],
            b"hello",
            true,
            0,
        );
    }

    #[test]
    fn incremental2() {
        run_test(
            &[b"5\r", b"\n", b"hello\r", b"\n", b"0\r", b"\n\r", b"\n"],
            b"hello",
            true,
            0,
        );
    }

    #[test]
    fn lf_instead_of_crlf() {
        run_test(
            &[b"5\nhello\n", b"1\n \n", b"5\nworld\n", b"0\n\n"],
            b"hello world",
            true,
            0,
        );
    }

    #[test]
    fn extensions() {
        run_test(
            &[b"5;x=0\r\nhello\r\n", b"0;y=\"2 \"\r\n\r\n"],
            b"hello",
            true,
            0,
        );
    }

    #[test]
    fn trailers() {
        run_test(
            &[
                b"5\r\nhello\r\n",
                b"0\r\n",
                b"Foo: 1\r\n",
                b"Bar: 2\r\n",
                b"\r\n",
            ],
            b"hello",
            true,
            0,
        );
    }

    #[test]
    fn trailers_unfinished() {
        run_test(
            &[b"5\r\nhello\r\n", b"0\r\n", b"Foo: 1\r\n"],
            b"hello",
            false,
            0,
        );
    }

    #[test]
    fn invalid_chunk_size_too_big() {
        // This chunked body is not terminated. Decoding fails because the
        // chunk-size is larger than an int64_t.
        run_test_until_failure(&[b"48469410265455838241\r\nhello\r\n", b"0\r\n\r\n"], 0);
    }

    #[test]
    fn invalid_chunk_size_0x() {
        run_test_until_failure(&[b"0x5\r\nhello\r\n", b"0\r\n\r\n"], 0);
    }

    #[test]
    fn chunk_size_trailing_space() {
        run_test(&[b"5      \r\nhello\r\n", b"0\r\n\r\n"], b"hello", true, 0);
    }

    #[test]
    fn invalid_chunk_size_trailing_tab() {
        run_test_until_failure(&[b"5\t\r\nhello\r\n", b"0\r\n\r\n"], 0);
    }

    #[test]
    fn invalid_chunk_size_trailing_form_feed() {
        run_test_until_failure(&[b"5\x0c\r\nhello\r\n", b"0\r\n\r\n"], 0);
    }

    #[test]
    fn invalid_chunk_size_trailing_vertical_tab() {
        run_test_until_failure(&[b"5\x0b\r\nhello\r\n", b"0\r\n\r\n"], 0);
    }

    #[test]
    fn invalid_chunk_size_trailing_non_hex_digit() {
        run_test_until_failure(&[b"5H\r\nhello\r\n", b"0\r\n\r\n"], 0);
    }

    #[test]
    fn invalid_chunk_size_leading_space() {
        run_test_until_failure(&[b" 5\r\nhello\r\n", b"0\r\n\r\n"], 0);
    }

    #[test]
    fn invalid_leading_separator() {
        run_test_until_failure(&[b"\r\n5\r\nhello\r\n", b"0\r\n\r\n"], 0);
    }

    #[test]
    fn invalid_chunk_size_no_separator() {
        run_test_until_failure(&[b"5\r\nhello", b"1\r\n \r\n", b"0\r\n\r\n"], 1);
    }

    #[test]
    fn invalid_chunk_size_negative() {
        run_test_until_failure(&[b"8\r\n12345678\r\n-5\r\nhello\r\n", b"0\r\n\r\n"], 0);
    }

    #[test]
    fn invalid_chunk_size_plus() {
        run_test_until_failure(&[b"+5\r\nhello\r\n", b"0\r\n\r\n"], 0);
    }

    #[test]
    fn invalid_consecutive_crlfs() {
        run_test_until_failure(&[b"5\r\nhello\r\n", b"\r\n\r\n\r\n\r\n", b"0\r\n\r\n"], 1);
    }

    #[test]
    fn really_big_chunks() {
        // Bytes sent through the decoder per loop iteration.
        const WRITTEN_BYTES_PER_ITERATION: usize = 0x10000;
        // Chunk lengths to test. Each is a multiple of WRITTEN_BYTES_PER_ITERATION.
        // One overflows a signed 32-bit int, the other an unsigned one.
        let chunk_lengths: [u64; 2] = [0x0c0000000, 0x100000000];
        for chunk_length in chunk_lengths {
            let mut decoder = HttpChunkedDecoder::new();
            assert!(!decoder.reached_eof());

            // Feed just the header to the decoder.
            let chunk_header = format!("{chunk_length:x}\r\n");
            let mut header = chunk_header.into_bytes();
            assert_eq!(Ok(0), decoder.filter_buf(&mut header));
            assert!(!decoder.reached_eof());

            // A repeating pattern. It has no chunk lengths, so it is never moved.
            let data: Vec<u8> = (0..WRITTEN_BYTES_PER_ITERATION).map(|i| i as u8).collect();
            let mut piece = data.clone();

            let mut total_written: u64 = 0;
            while total_written < chunk_length {
                assert_eq!(
                    Ok(WRITTEN_BYTES_PER_ITERATION),
                    decoder.filter_buf(&mut piece)
                );
                assert!(!decoder.reached_eof());
                total_written += WRITTEN_BYTES_PER_ITERATION as u64;
            }

            // The chunk terminator and the final chunk.
            let mut final_chunk = *b"\r\n0\r\n\r\n";
            assert_eq!(Ok(0), decoder.filter_buf(&mut final_chunk));
            assert!(decoder.reached_eof());

            // The data had no chunk headers, so it was not modified.
            assert_eq!(data, piece);
        }
    }

    #[test]
    fn excessive_chunk_len() {
        // The smallest number that does not fit in an int64_t.
        run_test_until_failure(&[b"8000000000000000\r\nhello\r\n"], 0);
    }

    #[test]
    fn excessive_chunk_len2() {
        // The smallest number that does not fit in a uint64_t.
        run_test_until_failure(&[b"10000000000000000\r\nhello\r\n"], 0);
    }

    #[test]
    fn basic_extra_data() {
        run_test(&[b"5\r\nhello\r\n0\r\n\r\nextra bytes"], b"hello", true, 11);
    }

    #[test]
    fn incremental_extra_data() {
        run_test(
            &[
                b"5",
                b"\r",
                b"\n",
                b"hello",
                b"\r",
                b"\n",
                b"0",
                b"\r",
                b"\n",
                b"\r",
                b"\nextra bytes",
            ],
            b"hello",
            true,
            11,
        );
    }

    #[test]
    fn multiple_extra_data_blocks() {
        run_test(
            &[b"5\r\nhello\r\n0\r\n\r\nextra", b" bytes"],
            b"hello",
            true,
            11,
        );
    }

    #[test]
    fn long_chunk_length_line() {
        let big_chunk = vec![b'0'; MAX_LINE_BUF_LEN];
        run_test_until_failure(&[&big_chunk, b"5"], 1);
    }

    #[test]
    fn long_length_length_line() {
        let big_chunk = vec![b'0'; MAX_LINE_BUF_LEN];
        run_test_until_failure(&[b"5;", &big_chunk], 1);
    }

    #[test]
    fn long_chunk_length_line_bypass() {
        let part1 = vec![b'A'; MAX_LINE_BUF_LEN - 1];
        run_test_until_failure(&[&part1, b"BC\n"], 1);
    }

    #[test]
    fn long_extension_in_single_buffer() {
        let mut input = b"5;".to_vec();
        input.extend(vec![b'a'; MAX_LINE_BUF_LEN + 1]);
        input.extend_from_slice(b"\r\nhello\r\n0\r\n\r\n");
        run_test(&[&input], b"hello", true, 0);
    }
}
