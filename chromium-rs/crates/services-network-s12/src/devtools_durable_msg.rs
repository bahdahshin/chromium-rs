// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/devtools_durable_msg.h` and `.cc`: a message
//! that DevTools keeps while it is being received, and the decoding of its
//! bytes when it is sent out.
//!
//! The C++ `DevtoolsDurableMessage` is owned by a `unique_ptr`, and its
//! `AddBytes` may delete it, because the accounting delegate can evict it.
//! Here the owner holds the only strong `Rc<RefCell<..>>`. Everyone else
//! holds the `Weak` from [`DevtoolsDurableMessage::get_weak_ptr`]. A
//! `Weak` that `add_bytes` upgrades is the only other strong reference
//! during the call, so when the delegate drops the owner's reference, the
//! message is seen as evicted and the bytes are not added. The C++ destructor
//! runs when the last reference goes, which is the same point.
//!
//! The C++ `net::FilterSourceStream::CreateDecodingSourceStream` uses the
//! built-in brotli, gzip and zstd decoders. These are third-party libraries,
//! so the decoders are the `DecodingSourceStreamFactory` that the caller
//! passes to [`DevtoolsDurableMessage::retrieve`].

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_mojom::mojo::public::mojom::base::big_buffer::BigBuffer;
use net_base_s2::net_error_list::{ERR_FAILED, ERR_IO_PENDING};
use net_base_s4::io_buffer::{FillOnceIOBuffer, GrowableIOBuffer, IOBuffer};
use net_dns_s2::filter::filter_source_stream::{
    create_decoding_source_stream, DecodingSourceStreamFactory,
};
use net_http_s1::source_stream_type::SourceStreamType;
use net_url_request_s3::source_stream::SourceStream;
use services_network_s1::devtools_durable_msg_accounting_delegate::DevtoolsDurableMessageAccountingDelegate;

/// The smallest initial capacity of the decoding buffer, `4096` in C++.
const MIN_DECODE_CAPACITY: usize = 4096;

/// `DevtoolsDurableMessage`.
///
/// Create one with [`DevtoolsDurableMessage::new`], which returns the owning
/// `Rc`.
pub struct DevtoolsDurableMessage<'a> {
    bytes: Vec<u8>,
    is_complete: bool,
    request_id: String,
    client_decoding_types: Vec<SourceStreamType>,
    accounting_delegate:
        &'a dyn DevtoolsDurableMessageAccountingDelegate<DevtoolsDurableMessage<'a>>,
    weak_self: Weak<RefCell<DevtoolsDurableMessage<'a>>>,
}

impl<'a> DevtoolsDurableMessage<'a> {
    /// The C++ constructor. The returned `Rc` is the owner of the message.
    pub fn new(
        request_id: String,
        accounting_delegate: &'a dyn DevtoolsDurableMessageAccountingDelegate<
            DevtoolsDurableMessage<'a>,
        >,
    ) -> Rc<RefCell<DevtoolsDurableMessage<'a>>> {
        Rc::new_cyclic(|weak| {
            RefCell::new(DevtoolsDurableMessage {
                bytes: Vec::new(),
                is_complete: false,
                request_id,
                client_decoding_types: Vec::new(),
                accounting_delegate,
                weak_self: weak.clone(),
            })
        })
    }

    /// `is_complete()`.
    pub fn is_complete(&self) -> bool {
        self.is_complete
    }

    /// `request_id()`.
    pub fn request_id(&self) -> &str {
        &self.request_id
    }

    /// `size()`: the number of bytes stored so far.
    pub fn size(&self) -> usize {
        self.bytes.len()
    }

    /// `GetWeakPtr()`.
    pub fn get_weak_ptr(&self) -> Weak<RefCell<DevtoolsDurableMessage<'a>>> {
        self.weak_self.clone()
    }

    /// `set_client_decoding_types()`.
    pub fn set_client_decoding_types(&mut self, types: Vec<SourceStreamType>) {
        self.client_decoding_types = types;
    }

    /// `get_client_decoding_types_for_testing()`.
    pub fn get_client_decoding_types_for_testing(&self) -> &[SourceStreamType] {
        &self.client_decoding_types
    }

    /// `AddBytes(bytes)`: appends `bytes`. The accounting delegate is told
    /// first, and it may evict the message: the owner then drops its
    /// reference, and the bytes are not added.
    ///
    /// # Panics
    ///
    /// Panics if the message is complete, as the C++ `CHECK` does. Also
    /// panics if a `Weak` of a message whose owner was dropped is passed, as
    /// no caller can have that.
    pub fn add_bytes(this: &Weak<RefCell<DevtoolsDurableMessage<'a>>>, bytes: &[u8]) {
        let Some(message) = this.upgrade() else {
            panic!("the message has no owner");
        };
        {
            let mut guard = message.borrow_mut();
            assert!(!guard.is_complete, "AddBytes after MarkComplete");
            let delegate = guard.accounting_delegate;
            let chunk_size = i64::try_from(bytes.len()).unwrap_or(i64::MAX);
            delegate.will_add_bytes(&mut guard, chunk_size);
        }
        // If the owner dropped its reference, `message` is the only strong
        // reference left. Returning then drops the message.
        if Rc::strong_count(&message) == 1 {
            return;
        }
        message.borrow_mut().bytes.extend_from_slice(bytes);
    }

    /// `MarkComplete()`: no more bytes are added, and the spare capacity is
    /// released.
    pub fn mark_complete(&mut self) {
        self.is_complete = true;
        self.bytes.shrink_to_fit();
    }

    /// `Retrieve()`: the message's bytes, decoded with the client decoding
    /// types if there are any.
    ///
    /// # Panics
    ///
    /// Panics if the message is not complete, as the C++ `CHECK` does. Also
    /// panics if `factory` cannot make a decoding stream for the types, and
    /// if a read of the decoding stream fails with `ERR_IO_PENDING`.
    pub fn retrieve(&self, factory: &dyn DecodingSourceStreamFactory) -> BigBuffer {
        assert!(self.is_complete, "Retrieve before MarkComplete");
        if self.client_decoding_types.is_empty() {
            return BigBuffer::Bytes(self.bytes.clone());
        }

        // Stored data needs to be decoded before shipping out.
        let encoded_stream = Box::new(DurableMessageEncodedSourceStream::new(self.bytes.clone()));
        let Some(mut decoding_stream) =
            create_decoding_source_stream(encoded_stream, &self.client_decoding_types, factory)
        else {
            panic!("no decoding stream for the client decoding types");
        };

        let mut decode_buffer = GrowableIOBuffer::new();
        // Use the stored bytes length as the initial capacity, since
        // decompression will typically expand the payload.
        let initial = self.bytes.len().max(MIN_DECODE_CAPACITY);
        decode_buffer.set_capacity(i32::try_from(initial).unwrap_or(i32::MAX));
        while decoding_stream.may_have_more_bytes() {
            if decode_buffer.remaining_capacity() == 0 {
                let doubled = decode_buffer.capacity().saturating_mul(2);
                decode_buffer.set_capacity(doubled);
            }
            let remaining = decode_buffer.remaining_capacity();
            let dest = Rc::new(FillOnceIOBuffer::new(
                usize::try_from(remaining).unwrap_or(0),
            ));
            let result = decoding_stream.read(
                Rc::clone(&dest) as Rc<dyn IOBuffer>,
                remaining,
                Box::new(|_| {}),
            );
            if result > 0 {
                // Copy the decoded bytes into the buffer and consume them.
                let count = usize::try_from(result).unwrap_or(0);
                let decoded = dest.span().get(..count).unwrap_or(&[]);
                let target = decode_buffer.span_mut().get_mut(..count).unwrap_or(&mut []);
                target.copy_from_slice(decoded);
                decode_buffer.did_consume(result);
            } else {
                assert_ne!(
                    result, ERR_IO_PENDING,
                    "an asynchronous decoder is not supported"
                );
            }
        }
        BigBuffer::Bytes(decode_buffer.span_before_offset().to_vec())
    }
}

impl Drop for DevtoolsDurableMessage<'_> {
    /// The C++ destructor: the delegate is told that the bytes go away, and
    /// then that the message is destroyed.
    fn drop(&mut self) {
        let delegate = self.accounting_delegate;
        delegate.will_remove_bytes(self);
        delegate.will_destroy_message(self);
    }
}

/// `DurableMessageEncodedSourceStream`: a source stream that gives out the
/// stored, still encoded, bytes. The C++ stream keeps a `raw_span` of the
/// message's bytes. The Rust stream owns a copy, because a boxed
/// `SourceStream` cannot borrow.
struct DurableMessageEncodedSourceStream {
    encoded_bytes: Vec<u8>,
    offset: usize,
}

impl DurableMessageEncodedSourceStream {
    fn new(encoded_bytes: Vec<u8>) -> Self {
        Self {
            encoded_bytes,
            offset: 0,
        }
    }

    fn remaining(&self) -> &[u8] {
        self.encoded_bytes.get(self.offset..).unwrap_or(&[])
    }
}

impl SourceStream for DurableMessageEncodedSourceStream {
    fn stream_type(&self) -> SourceStreamType {
        SourceStreamType::None
    }

    /// Copies up to `buffer_size` of the remaining bytes into `dest_buffer`,
    /// and returns the count. Returns 0 at the end.
    ///
    /// # Panics
    ///
    /// Panics if `buffer_size` is negative, as the C++ `checked_cast` does.
    fn read(
        &mut self,
        dest_buffer: Rc<dyn IOBuffer>,
        buffer_size: i32,
        _callback: Box<dyn FnOnce(i32)>,
    ) -> i32 {
        let Ok(max) = usize::try_from(buffer_size) else {
            panic!("the buffer size is negative");
        };
        let consume = max.min(self.remaining().len());
        if consume == 0 {
            return 0;
        }
        let Some(chunk) = self.remaining().get(..consume) else {
            return ERR_FAILED;
        };
        // The bytes are handed over once. A buffer that cannot take them fails
        // the read, since the bytes must not be lost.
        if !dest_buffer.fill(chunk) {
            return ERR_FAILED;
        }
        self.offset += consume;
        i32::try_from(consume).unwrap_or(i32::MAX)
    }

    fn description(&self) -> String {
        "DurableMessageEncodedSourceStream".to_string()
    }

    fn may_have_more_bytes(&self) -> bool {
        !self.remaining().is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Records the calls that the accounting delegate gets, in order.
    #[derive(Default)]
    struct RecordingDelegate {
        calls: RefCell<Vec<String>>,
    }

    impl<'a> DevtoolsDurableMessageAccountingDelegate<DevtoolsDurableMessage<'a>>
        for RecordingDelegate
    {
        fn will_add_bytes(&self, _message: &mut DevtoolsDurableMessage<'a>, chunk_size: i64) {
            self.calls.borrow_mut().push(format!("add {chunk_size}"));
        }
        fn will_remove_bytes(&self, _message: &mut DevtoolsDurableMessage<'a>) {
            self.calls.borrow_mut().push("remove".to_string());
        }
        fn will_destroy_message(&self, _message: &mut DevtoolsDurableMessage<'a>) {
            self.calls.borrow_mut().push("destroy".to_string());
        }
    }

    /// A factory with no decoders: every type fails.
    struct NoDecoders;

    impl DecodingSourceStreamFactory for NoDecoders {
        fn create_brotli_source_stream(
            &self,
            _upstream: Box<dyn SourceStream>,
        ) -> Option<Box<dyn SourceStream>> {
            None
        }
        fn create_gzip_source_stream(
            &self,
            _upstream: Box<dyn SourceStream>,
            _stream_type: SourceStreamType,
        ) -> Option<Box<dyn SourceStream>> {
            None
        }
        fn create_zstd_source_stream(
            &self,
            _upstream: Box<dyn SourceStream>,
        ) -> Option<Box<dyn SourceStream>> {
            None
        }
    }

    /// A brotli "decoder" that passes the bytes through unchanged.
    struct PassThroughDecoders;

    impl DecodingSourceStreamFactory for PassThroughDecoders {
        fn create_brotli_source_stream(
            &self,
            upstream: Box<dyn SourceStream>,
        ) -> Option<Box<dyn SourceStream>> {
            Some(upstream)
        }
        fn create_gzip_source_stream(
            &self,
            _upstream: Box<dyn SourceStream>,
            _stream_type: SourceStreamType,
        ) -> Option<Box<dyn SourceStream>> {
            None
        }
        fn create_zstd_source_stream(
            &self,
            _upstream: Box<dyn SourceStream>,
        ) -> Option<Box<dyn SourceStream>> {
            None
        }
    }

    fn bytes_of(buffer: BigBuffer) -> Vec<u8> {
        match buffer {
            BigBuffer::Bytes(bytes) => bytes,
            _ => panic!("the message is not in bytes"),
        }
    }

    #[test]
    fn add_bytes_then_retrieve_without_decoding() {
        let delegate = RecordingDelegate::default();
        let owner = DevtoolsDurableMessage::new("request".to_string(), &delegate);
        let weak = owner.borrow().get_weak_ptr();

        DevtoolsDurableMessage::add_bytes(&weak, b"abc");
        DevtoolsDurableMessage::add_bytes(&weak, b"de");
        owner.borrow_mut().mark_complete();

        let message = owner.borrow();
        assert!(message.is_complete());
        assert_eq!(message.request_id(), "request");
        assert_eq!(message.size(), 5);
        assert_eq!(bytes_of(message.retrieve(&NoDecoders)), b"abcde".to_vec());
        assert_eq!(*delegate.calls.borrow(), vec!["add 3", "add 2"]);
    }

    #[test]
    fn dropping_the_owner_tells_the_delegate() {
        let delegate = RecordingDelegate::default();
        let owner = DevtoolsDurableMessage::new("request".to_string(), &delegate);
        let weak = owner.borrow().get_weak_ptr();
        DevtoolsDurableMessage::add_bytes(&weak, b"xy");

        drop(owner);

        assert!(weak.upgrade().is_none());
        assert_eq!(*delegate.calls.borrow(), vec!["add 2", "remove", "destroy"]);
    }

    #[test]
    fn retrieve_decodes_with_the_client_decoding_types() {
        let delegate = RecordingDelegate::default();
        let owner = DevtoolsDurableMessage::new("request".to_string(), &delegate);
        let weak = owner.borrow().get_weak_ptr();
        let payload = vec![7u8; 5000];
        DevtoolsDurableMessage::add_bytes(&weak, &payload);
        {
            let mut message = owner.borrow_mut();
            message.set_client_decoding_types(vec![SourceStreamType::Brotli]);
            message.mark_complete();
        }

        let message = owner.borrow();
        assert_eq!(
            message.get_client_decoding_types_for_testing(),
            &[SourceStreamType::Brotli]
        );
        assert_eq!(bytes_of(message.retrieve(&PassThroughDecoders)), payload);
    }

    #[test]
    fn encoded_stream_reads_in_pieces() {
        let mut stream = DurableMessageEncodedSourceStream::new(b"hello".to_vec());
        assert_eq!(stream.stream_type(), SourceStreamType::None);
        assert_eq!(stream.description(), "DurableMessageEncodedSourceStream");

        let first = Rc::new(FillOnceIOBuffer::new(2));
        assert_eq!(stream.read(first.clone(), 2, Box::new(|_| {})), 2);
        assert_eq!(first.first(2), b"he");
        assert!(stream.may_have_more_bytes());

        let rest = Rc::new(FillOnceIOBuffer::new(10));
        assert_eq!(stream.read(rest.clone(), 10, Box::new(|_| {})), 3);
        assert_eq!(rest.first(3), b"llo");
        assert!(!stream.may_have_more_bytes());

        let empty = Rc::new(FillOnceIOBuffer::new(4));
        assert_eq!(stream.read(empty, 4, Box::new(|_| {})), 0);
    }

    /// Evicts its message when bytes are added: the owner's reference is
    /// taken out of `slot`.
    #[derive(Default)]
    struct EvictingDelegate {
        slot: RefCell<Option<Rc<RefCell<DevtoolsDurableMessage<'static>>>>>,
        calls: RefCell<Vec<String>>,
    }

    impl DevtoolsDurableMessageAccountingDelegate<DevtoolsDurableMessage<'static>>
        for EvictingDelegate
    {
        fn will_add_bytes(&self, _message: &mut DevtoolsDurableMessage<'static>, chunk_size: i64) {
            self.calls.borrow_mut().push(format!("add {chunk_size}"));
            let evicted = self.slot.borrow_mut().take();
            drop(evicted);
        }
        fn will_remove_bytes(&self, _message: &mut DevtoolsDurableMessage<'static>) {
            self.calls.borrow_mut().push("remove".to_string());
        }
        fn will_destroy_message(&self, _message: &mut DevtoolsDurableMessage<'static>) {
            self.calls.borrow_mut().push("destroy".to_string());
        }
    }

    #[test]
    fn delegate_can_evict_the_message_during_add_bytes() {
        // Leaked, so that the message can have a 'static delegate.
        let delegate: &'static EvictingDelegate = Box::leak(Box::default());
        let owner = DevtoolsDurableMessage::new("request".to_string(), delegate);
        let weak = owner.borrow().get_weak_ptr();
        *delegate.slot.borrow_mut() = Some(owner);

        DevtoolsDurableMessage::add_bytes(&weak, b"zz");

        assert!(weak.upgrade().is_none());
        assert_eq!(*delegate.calls.borrow(), vec!["add 2", "remove", "destroy"]);
    }

    #[test]
    #[should_panic(expected = "AddBytes after MarkComplete")]
    fn add_bytes_after_complete_panics() {
        let delegate = RecordingDelegate::default();
        let owner = DevtoolsDurableMessage::new("request".to_string(), &delegate);
        let weak = owner.borrow().get_weak_ptr();
        owner.borrow_mut().mark_complete();

        DevtoolsDurableMessage::add_bytes(&weak, b"x");
    }

    #[test]
    #[should_panic(expected = "Retrieve before MarkComplete")]
    fn retrieve_before_complete_panics() {
        let delegate = RecordingDelegate::default();
        let owner = DevtoolsDurableMessage::new("request".to_string(), &delegate);
        let message = owner.borrow();

        let _ = message.retrieve(&NoDecoders);
    }
}
