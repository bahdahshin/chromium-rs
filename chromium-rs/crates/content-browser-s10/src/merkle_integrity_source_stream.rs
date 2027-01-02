// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/loader/merkle_integrity_source_stream.{h,cc}`.
//!
//! The C++ class `MerkleIntegritySourceStream` is a `net::FilterSourceStream`
//! whose filter checks the MI-SHA256 records of a response body. Here the
//! filter is [`MerkleIntegritySourceStream`], which implements
//! [`FilterSourceStreamImpl`], and [`create_source_stream`] builds the
//! `FilterSourceStream` around it.
//!
//! The hash comes from `crypto_s1::primitives::Primitives`, which the caller
//! supplies.
//!
//! The C++ writes decoded bytes straight into the caller's output buffer. Here
//! the bytes are written to a scratch buffer first and then stored with
//! `IOBuffer::fill`, which the `FilterSourceStream` contract requires, since a
//! shared output buffer can be filled only once.

use std::borrow::Cow;
use std::rc::Rc;

use chromium_base::strings::base64_decode;
use crypto_s1::hash::{HashKind, Hasher};
use crypto_s1::primitives::Primitives;
use net_base_s2::net_error_list::{Error, ERR_CONTENT_DECODING_FAILED, ERR_UNEXPECTED};
use net_base_s4::io_buffer::IOBuffer;
use net_dns_s2::filter::filter_source_stream::{FilterSourceStream, FilterSourceStreamImpl};
use net_http_s1::source_stream_type::SourceStreamType;
use net_url_request_s3::source_stream::SourceStream;

/// `kMaxRecordSize`.
const MAX_RECORD_SIZE: u64 = 16 * 1024;

/// `kMiSha256Header`.
const MI_SHA256_HEADER: &[u8] = b"mi-sha256-03=";

/// `crypto::hash::kSha256Size`.
const SHA256_SIZE: usize = 32;

/// `CopyClamped`: copies as much of `input` as fits in `output`, advancing
/// both. Returns the number of bytes copied.
fn copy_clamped(input: &mut &[u8], output: &mut &mut [u8]) -> usize {
    let size = output.len().min(input.len());
    let out = std::mem::take(output);
    let (head, tail) = out.split_at_mut(size);
    head.copy_from_slice(&input[..size]);
    *output = tail;
    *input = &input[size..];
    size
}

/// The filter of `MerkleIntegritySourceStream`: checks and strips the records
/// of an MI-SHA256 body.
pub struct MerkleIntegritySourceStream {
    primitives: Rc<dyn Primitives>,
    /// The partial input block, if the previous input buffer was too small.
    partial_input: Vec<u8>,
    /// The partial output block, if the previous output buffer was too small.
    partial_output: Vec<u8>,
    /// The index of `partial_output` that has not been returned yet.
    partial_output_offset: usize,
    /// SHA-256 hash for the next record, if `final_record_done` is false.
    next_proof: [u8; SHA256_SIZE],
    record_size: usize,
    failed: bool,
    /// Whether the final record has been processed.
    final_record_done: bool,
}

/// `MerkleIntegritySourceStream::MerkleIntegritySourceStream` together with the
/// base `FilterSourceStream` of kind `kNone`. `digest_header_value` is the
/// `Digest` header value; `upstream` is the body stream.
///
/// A header that is not `mi-sha256-03=` followed by a base64 SHA-256 digest
/// makes every read fail with `ERR_CONTENT_DECODING_FAILED`.
pub fn create_source_stream(
    digest_header_value: &[u8],
    upstream: Box<dyn SourceStream>,
    primitives: Rc<dyn Primitives>,
) -> FilterSourceStream {
    let mut filter = MerkleIntegritySourceStream {
        primitives,
        partial_input: Vec::new(),
        partial_output: Vec::new(),
        partial_output_offset: 0,
        next_proof: [0; SHA256_SIZE],
        record_size: 0,
        failed: false,
        final_record_done: false,
    };
    let rest = digest_header_value.strip_prefix(MI_SHA256_HEADER);
    let decoded = rest
        .and_then(|rest| std::str::from_utf8(rest).ok())
        .and_then(base64_decode);
    match decoded {
        Some(next_proof) if next_proof.len() == SHA256_SIZE => {
            filter.next_proof.copy_from_slice(&next_proof);
        }
        _ => filter.failed = true,
    }
    FilterSourceStream::new(SourceStreamType::None, upstream, Box::new(filter))
}

impl MerkleIntegritySourceStream {
    /// `FilterDataImpl`: processes as many bytes of `input` as are available
    /// or fit in `output`. Both are advanced past the bytes consumed or
    /// written. Returns true if all input processed, possibly none, was valid.
    fn filter_data_impl(
        &mut self,
        output: &mut &mut [u8],
        input: &mut &[u8],
        upstream_eof_reached: bool,
    ) -> bool {
        // Process the record size in front, if we haven't yet.
        if self.record_size == 0 {
            let Some(bytes) = self.consume_bytes(input, 8) else {
                if !upstream_eof_reached {
                    return true; // Wait for more data later.
                }
                if self.partial_input.is_empty() {
                    // As a special case, the encoding of an empty payload is
                    // itself an empty message (i.e. it omits the initial
                    // record size), and its integrity proof is SHA-256("\0").
                    self.final_record_done = true;
                    return self.process_record(&[], true, output);
                }
                return false;
            };
            let mut size_bytes = [0u8; 8];
            size_bytes.copy_from_slice(&bytes[..8]);
            let record_size = u64::from_be_bytes(size_bytes);
            if record_size == 0 {
                return false;
            }
            if record_size > MAX_RECORD_SIZE {
                return false;
            }
            let Ok(record_size) = usize::try_from(record_size) else {
                return false;
            };
            self.record_size = record_size;
        }

        // Clear any previous output before continuing.
        if !self.copy_partial_output(output) {
            assert!(output.is_empty());
            return true;
        }

        // Process records until we're done or there's no more room in `output`.
        while !output.is_empty() && !self.final_record_done {
            let record_len = self.record_size + SHA256_SIZE;
            let record: Cow<'_, [u8]> = match self.consume_bytes(input, record_len) {
                Some(record) => record,
                None => {
                    assert!(input.is_empty());
                    if !upstream_eof_reached {
                        return true; // Wait for more data later.
                    }
                    // The final record is shorter and does not contain a hash.
                    // Process all remaining input as the final record.
                    if self.partial_input.is_empty() || self.partial_input.len() > self.record_size
                    {
                        return false;
                    }
                    self.final_record_done = true;
                    Cow::Owned(self.partial_input.clone())
                }
            };
            let is_final = self.final_record_done;
            if !self.process_record(&record, is_final, output) {
                return false;
            }
        }

        if self.final_record_done {
            assert!(upstream_eof_reached);
            assert!(input.is_empty());
        }
        true
    }

    /// `CopyPartialOutput`: copies `partial_output` to `output`, as much as
    /// fits. Returns whether all of it was copied.
    fn copy_partial_output(&mut self, output: &mut &mut [u8]) -> bool {
        if self.partial_output_offset == self.partial_output.len() {
            return true;
        }
        let mut partial: &[u8] = &self.partial_output[self.partial_output_offset..];
        self.partial_output_offset += copy_clamped(&mut partial, output);
        if self.partial_output_offset < self.partial_output.len() {
            return false;
        }
        self.partial_output.clear();
        self.partial_output_offset = 0;
        true
    }

    /// `ConsumeBytes`: takes the next `len` bytes of `partial_input` and
    /// `input`. Returns them if there are enough, and `None` otherwise. In the
    /// `None` case all of `input` is moved to `partial_input`, and the next call
    /// must use the same `len`.
    fn consume_bytes<'a>(&mut self, input: &mut &'a [u8], len: usize) -> Option<Cow<'a, [u8]>> {
        // This comes from the requirement that, when ConsumeBytes returns false,
        // the next call must use the same `len`.
        assert!(self.partial_input.len() < len);

        // Return data directly from `input` if possible.
        if self.partial_input.is_empty() && input.len() >= len {
            let (head, tail) = input.split_at(len);
            *input = tail;
            return Some(Cow::Borrowed(head));
        }

        // Reassemble `len` bytes from `partial_input` and `input`.
        let to_copy = (len - self.partial_input.len()).min(input.len());
        self.partial_input.extend_from_slice(&input[..to_copy]);
        *input = &input[to_copy..];
        if self.partial_input.len() < len {
            return None;
        }
        Some(Cow::Owned(std::mem::take(&mut self.partial_input)))
    }

    /// `ProcessRecord`: checks the hash of a record and, if it is valid, writes
    /// the contents to `output`. What does not fit is kept in `partial_output`.
    fn process_record(&mut self, record: &[u8], is_final: bool, output: &mut &mut [u8]) -> bool {
        assert!(self.partial_output.is_empty());
        let mut record = record;

        // Check the hash.
        let mut hasher = Hasher::new(&*self.primitives, HashKind::Sha256);
        hasher.update(record);
        let type_byte: u8 = if is_final { 0 } else { 1 };
        hasher.update(&[type_byte]);
        let mut sha256 = [0u8; SHA256_SIZE];
        hasher.finish(&mut sha256);
        if sha256 != self.next_proof {
            return false;
        }

        if !is_final {
            // Split into data and a hash.
            let (Some(data), Some(hash)) = (
                record.get(..self.record_size),
                record.get(self.record_size..),
            ) else {
                return false;
            };
            assert_eq!(hash.len(), SHA256_SIZE);
            // Save the next proof.
            self.next_proof.copy_from_slice(hash);
            record = data;
        }

        // Copy whatever output there is room for.
        copy_clamped(&mut record, output);
        // If it didn't all fit, save the remaining in `partial_output`.
        assert!(record.is_empty() || output.is_empty());
        self.partial_output.extend_from_slice(record);
        true
    }
}

impl FilterSourceStreamImpl for MerkleIntegritySourceStream {
    /// `FilterData`. The output is written to a scratch buffer and then stored
    /// with `IOBuffer::fill`.
    fn filter_data(
        &mut self,
        output_buffer: &dyn IOBuffer,
        output_buffer_size: usize,
        input_buffer: &dyn IOBuffer,
        input_buffer_size: usize,
        consumed_bytes: &mut usize,
        upstream_eof_reached: bool,
    ) -> Result<usize, Error> {
        if self.failed {
            return Err(ERR_CONTENT_DECODING_FAILED);
        }

        let mut remaining_input: &[u8] = input_buffer.first(input_buffer_size);
        let mut scratch = vec![0u8; output_buffer_size];
        let mut remaining_output: &mut [u8] = &mut scratch;
        let ok = self.filter_data_impl(
            &mut remaining_output,
            &mut remaining_input,
            upstream_eof_reached,
        );
        let output_left = remaining_output.len();
        *consumed_bytes = input_buffer_size - remaining_input.len();
        if !ok {
            self.failed = true;
            return Err(ERR_CONTENT_DECODING_FAILED);
        }

        let written = output_buffer_size - output_left;
        if written > 0 && !output_buffer.fill(&scratch[..written]) {
            return Err(ERR_UNEXPECTED);
        }
        Ok(written)
    }

    /// `GetTypeAsString`.
    fn get_type_as_string(&self) -> String {
        "MI-SHA256".to_string()
    }
}
