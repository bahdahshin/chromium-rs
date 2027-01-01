// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/shared_dictionary/shared_dictionary_header_checker_source_stream.h`
//! and `.cc`.
//!
//! The stream reads the header of a compressed body that uses a shared
//! dictionary. The header is a signature and the SHA-256 hash of the
//! dictionary. When the header is wrong, every read fails. When it is right,
//! the reads go to the upstream stream.
//!
//! The state is shared, as in the C++ where callbacks point to the stream. The
//! callbacks of the upstream stream hold a `Weak`, and the upstream never calls
//! back inside the call that starts the read.
//!
//! The UMA histograms are recorded through a [`Histograms`] handle that the
//! caller passes, in place of the global `UmaHistogramEnumeration`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_mojom::services::network::public::mojom::hash_value::SHA256HashValue;
use net_base_s2::net_error_list::{
    ERR_IO_PENDING, ERR_UNEXPECTED, ERR_UNEXPECTED_CONTENT_DICTIONARY_HEADER, OK,
};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::io_buffer::{FillOnceIOBuffer, GrowableIOBuffer, IOBuffer};
use net_http_s1::source_stream_type::SourceStreamType;
use net_url_request_s3::source_stream::SourceStream;

/// `kCompressionTypeBrotliSignature`.
const BROTLI_SIGNATURE: [u8; 4] = [0xff, 0x44, 0x43, 0x42];

/// `kCompressionTypeZstdSignature`.
const ZSTD_SIGNATURE: [u8; 8] = [0x5e, 0x2a, 0x4d, 0x18, 0x20, 0x00, 0x00, 0x00];

/// The size of a SHA-256 hash, `kCompressionDictionaryHashSize`.
const COMPRESSION_DICTIONARY_HASH_SIZE: usize = 32;

/// The kind of compressed body, which sets the signature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    DictionaryCompressedBrotli,
    DictionaryCompressedZstd,
}

/// Why a header is not valid. The values are persisted to logs, so they are
/// not renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum HeaderValidationFailureReason {
    EmptyHeader = 0,
    IncompleteHeader = 1,
    SignatureMismatch = 2,
    DictionaryHashMismatch = 3,
}

impl HeaderValidationFailureReason {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::DictionaryHashMismatch;
}

impl Type {
    /// The size of the signature for this type.
    fn signature_size(self) -> usize {
        self.expected_signature().len()
    }

    /// The size of the header: the signature and the hash.
    fn header_size(self) -> usize {
        self.signature_size() + COMPRESSION_DICTIONARY_HASH_SIZE
    }

    /// The signature that the header starts with.
    fn expected_signature(self) -> &'static [u8] {
        match self {
            Self::DictionaryCompressedBrotli => &BROTLI_SIGNATURE,
            Self::DictionaryCompressedZstd => &ZSTD_SIGNATURE,
        }
    }

    /// The name of the UMA histogram for this type.
    fn histogram_name(self) -> &'static str {
        match self {
            Self::DictionaryCompressedBrotli => {
                "Net.SharedDictionary.HeaderValidationFailureReason.Dcb"
            }
            Self::DictionaryCompressedZstd => {
                "Net.SharedDictionary.HeaderValidationFailureReason.Dcz"
            }
        }
    }
}

/// A read that the caller started while the header was still being read.
struct PendingRead {
    dest: Rc<dyn IOBuffer>,
    buffer_size: i32,
}

/// The state that the callbacks share.
struct Inner {
    upstream: Box<dyn SourceStream>,
    type_: Type,
    dictionary_hash: SHA256HashValue,
    /// The header that is read. Taken when the check completes.
    head_read_buffer: Option<GrowableIOBuffer>,
    /// The result of the header check. `ERR_IO_PENDING` until it is known.
    header_check_result: i32,
    /// The buffer of the read of the header that is pending. It receives the
    /// bytes of the read, which are copied into `head_read_buffer`.
    pending_header_fill: Option<Rc<FillOnceIOBuffer>>,
    pending_read: Option<PendingRead>,
    pending_callback: Option<CompletionOnceCallback>,
    histograms: Histograms,
}

/// A source stream that checks the header of the body before it passes the
/// bytes on.
pub struct SharedDictionaryHeaderCheckerSourceStream {
    inner: Rc<RefCell<Inner>>,
}

impl SharedDictionaryHeaderCheckerSourceStream {
    /// Creates the stream over `upstream`, and starts reading the header.
    /// `histograms` receives the failure reasons.
    pub fn new(
        upstream: Box<dyn SourceStream>,
        type_: Type,
        dictionary_hash: SHA256HashValue,
        histograms: Histograms,
    ) -> Self {
        let mut head_read_buffer = GrowableIOBuffer::new();
        head_read_buffer.set_capacity(type_.header_size() as i32);
        let inner = Rc::new(RefCell::new(Inner {
            upstream,
            type_,
            dictionary_hash,
            head_read_buffer: Some(head_read_buffer),
            header_check_result: ERR_IO_PENDING,
            pending_header_fill: None,
            pending_read: None,
            pending_callback: None,
            histograms,
        }));
        read_header(&inner);
        Self { inner }
    }
}

impl SourceStream for SharedDictionaryHeaderCheckerSourceStream {
    fn stream_type(&self) -> SourceStreamType {
        SourceStreamType::None
    }

    fn read(
        &mut self,
        dest_buffer: Rc<dyn IOBuffer>,
        buffer_size: i32,
        callback: CompletionOnceCallback,
    ) -> i32 {
        let mut inner = self.inner.borrow_mut();
        let (rv, _unused_callback) = read_now(&mut inner, dest_buffer, buffer_size, callback);
        rv
    }

    fn description(&self) -> String {
        "SharedDictionaryHeaderCheckerSourceStream".to_string()
    }

    fn may_have_more_bytes(&self) -> bool {
        self.inner.borrow().upstream.may_have_more_bytes()
    }
}

/// `SharedDictionaryHeaderCheckerSourceStream::Read`.
///
/// Returns the result of the read, and the callback if it was not used. The
/// callback is used when the read goes to the upstream stream, or waits for the
/// header. Otherwise it is returned, and the caller runs it with the result.
fn read_now(
    inner: &mut Inner,
    dest_buffer: Rc<dyn IOBuffer>,
    buffer_size: i32,
    callback: CompletionOnceCallback,
) -> (i32, Option<CompletionOnceCallback>) {
    if inner.header_check_result == OK {
        // The upstream takes the callback, but a synchronous result leaves it
        // with the caller, as `SplitOnceCallback` does in C++. The slot is
        // shared between the two.
        let slot: Rc<RefCell<Option<CompletionOnceCallback>>> =
            Rc::new(RefCell::new(Some(callback)));
        let for_upstream = Rc::clone(&slot);
        let rv = inner.upstream.read(
            dest_buffer,
            buffer_size,
            Box::new(move |result| {
                let callback = for_upstream.borrow_mut().take();
                if let Some(callback) = callback {
                    callback(result);
                }
            }),
        );
        if rv == ERR_IO_PENDING {
            return (rv, None);
        }
        let callback = slot.borrow_mut().take();
        return (rv, callback);
    }
    if inner.header_check_result == ERR_IO_PENDING {
        // Still reading the header. The read waits for the check to complete.
        inner.pending_read = Some(PendingRead {
            dest: dest_buffer,
            buffer_size,
        });
        inner.pending_callback = Some(callback);
        return (ERR_IO_PENDING, None);
    }
    (inner.header_check_result, Some(callback))
}

/// `ReadHeader`: starts a read of the rest of the header. Runs the completion
/// at once when the read returns a result synchronously.
fn read_header(this: &Rc<RefCell<Inner>>) {
    let result = {
        let mut inner = this.borrow_mut();
        let remaining = match &inner.head_read_buffer {
            Some(head) => head.remaining_capacity(),
            None => return,
        };
        let fill = Rc::new(FillOnceIOBuffer::new(remaining.max(0) as usize));
        inner.pending_header_fill = Some(Rc::clone(&fill));
        let weak: Weak<RefCell<Inner>> = Rc::downgrade(this);
        let callback: CompletionOnceCallback = Box::new(move |result| {
            if let Some(this) = weak.upgrade() {
                on_read_completed(&this, result);
            }
        });
        let shared: Rc<dyn IOBuffer> = fill;
        inner.upstream.read(shared, remaining, callback)
    };
    if result != ERR_IO_PENDING {
        on_read_completed(this, result);
    }
}

/// `OnReadCompleted`: the upstream read of the header finished.
fn on_read_completed(this: &Rc<RefCell<Inner>>, result: i32) {
    // The C++ CHECKs that this is not pending. The result comes from the
    // upstream, so it is reported as an error instead.
    let result = if result == ERR_IO_PENDING {
        ERR_UNEXPECTED
    } else {
        result
    };
    if result <= 0 {
        // OK means the stream is closed before reading header.
        let mut result = result;
        if result == OK {
            let (type_, histograms, empty) = {
                let inner = this.borrow();
                let empty = inner
                    .head_read_buffer
                    .as_ref()
                    .is_none_or(|head| head.offset() == 0);
                (inner.type_, inner.histograms.clone(), empty)
            };
            let reason = if empty {
                HeaderValidationFailureReason::EmptyHeader
            } else {
                HeaderValidationFailureReason::IncompleteHeader
            };
            record_header_validation_failure(&histograms, type_, reason);
            result = ERR_UNEXPECTED_CONTENT_DICTIONARY_HEADER;
        }
        header_check_completed(this, result);
        return;
    }

    let header_complete = {
        let mut inner = this.borrow_mut();
        let fill = inner.pending_header_fill.take();
        let Some(head) = inner.head_read_buffer.as_mut() else {
            return;
        };
        let count = usize::try_from(result).unwrap_or(0);
        let copied = match (&fill, head.span_mut().get_mut(..count)) {
            (Some(fill), Some(dest)) => match fill.span().get(..count) {
                Some(received) => {
                    dest.copy_from_slice(received);
                    true
                }
                None => false,
            },
            _ => false,
        };
        if !copied {
            drop(inner);
            header_check_completed(this, ERR_UNEXPECTED);
            return;
        }
        head.did_consume(result);
        head.remaining_capacity() == 0
    };
    if !header_complete {
        read_header(this);
        return;
    }

    let (type_, histograms, failure) = {
        let inner = this.borrow();
        let failure = inner
            .head_read_buffer
            .as_ref()
            .and_then(|head| check_header_buffer(head, inner.type_, &inner.dictionary_hash));
        (inner.type_, inner.histograms.clone(), failure)
    };
    match failure {
        Some(reason) => {
            record_header_validation_failure(&histograms, type_, reason);
            header_check_completed(this, ERR_UNEXPECTED_CONTENT_DICTIONARY_HEADER);
        }
        None => header_check_completed(this, OK),
    }
}

/// `CheckHeaderBuffer`: returns why the header is not valid, or `None`.
fn check_header_buffer(
    head: &GrowableIOBuffer,
    type_: Type,
    dictionary_hash: &SHA256HashValue,
) -> Option<HeaderValidationFailureReason> {
    // The C++ CHECKs that the header is complete.
    debug_assert_eq!(head.remaining_capacity(), 0);
    let everything = head.everything();
    let signature_size = type_.signature_size();
    let signature = everything.get(..signature_size).unwrap_or(&[]);
    if signature != type_.expected_signature() {
        return Some(HeaderValidationFailureReason::SignatureMismatch);
    }
    let hash = everything
        .get(signature_size..signature_size + COMPRESSION_DICTIONARY_HASH_SIZE)
        .unwrap_or(&[]);
    if hash != dictionary_hash.data.as_slice() {
        return Some(HeaderValidationFailureReason::DictionaryHashMismatch);
    }
    None
}

/// `RecordHeaderValidationFailure`.
fn record_header_validation_failure(
    histograms: &Histograms,
    type_: Type,
    reason: HeaderValidationFailureReason,
) {
    histograms.record(type_.histogram_name(), i64::from(reason as i32));
}

/// `HeaderCheckCompleted`: stores the result, and runs a read that was
/// waiting for it.
fn header_check_completed(this: &Rc<RefCell<Inner>>, header_check_result: i32) {
    let waiting = {
        let mut inner = this.borrow_mut();
        // The C++ CHECKs that the result was pending.
        debug_assert_eq!(inner.header_check_result, ERR_IO_PENDING);
        inner.header_check_result = header_check_result;
        inner.head_read_buffer = None;
        match (inner.pending_callback.take(), inner.pending_read.take()) {
            (Some(callback), Some(pending)) => Some((pending, callback)),
            _ => None,
        }
    };
    let Some((pending, callback)) = waiting else {
        return;
    };
    let (read_result, unused) = {
        let mut inner = this.borrow_mut();
        read_now(&mut inner, pending.dest, pending.buffer_size, callback)
    };
    // The callback is run outside the borrow, since it may call back in.
    if let Some(callback) = unused {
        callback(read_result);
    }
}

#[cfg(test)]
#[path = "shared_dictionary_header_checker_source_stream_tests.rs"]
mod tests;
