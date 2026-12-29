// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/filter/fuzzed_source_stream.h` and
//! `net/filter/fuzzed_source_stream.cc`.
//!
//! [`FuzzedSourceStream`] is a [`SourceStream`] for tests. Each `read` asks a
//! [`FuzzedDataProvider`] whether the read is synchronous, how many bytes it
//! gives, and what it returns when it gives none.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use net_base_s2::net_error_list::{ERR_CONTENT_DECODING_FAILED, ERR_FAILED, ERR_IO_PENDING, OK};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::io_buffer::IOBuffer;
use net_http_s1::source_stream_type::SourceStreamType;
use net_url_request_s3::source_stream::SourceStream;

/// The common net error codes that a [`SourceStream`] returns when a fuzzed
/// read gives no data. C++ `kReadErrors`.
const READ_ERRORS: [i32; 3] = [OK, ERR_FAILED, ERR_CONTENT_DECODING_FAILED];

/// The part of `FuzzedDataProvider` (libFuzzer's `<fuzzer/FuzzedDataProvider.h>`)
/// that this stream uses. The header is not in the source tree, so the caller
/// supplies the provider.
pub trait FuzzedDataProvider {
    /// `ConsumeBool()`.
    fn consume_bool(&mut self) -> bool;

    /// `ConsumeIntegralInRange<int>(min, max)`. The result is in `min..=max`.
    fn consume_integral_in_range(&mut self, min: i32, max: i32) -> i32;

    /// `ConsumeBytesAsString(max_length)`. It returns at most `max_length`
    /// bytes, and fewer when the input is used up. The bytes may be any value.
    fn consume_bytes_as_string(&mut self, max_length: usize) -> Vec<u8>;

    /// `PickValueInArray(values)`. It returns one of `values`.
    fn pick_value_in_array(&mut self, values: &[i32]) -> i32;
}

/// The state that the posted read completion shares with the stream. In C++
/// the completion holds `this` as an unretained pointer. Here the completion
/// holds this state, so the stream may move.
#[derive(Default)]
struct SharedState {
    /// `read_pending_`: whether there is a pending Read().
    read_pending: Cell<bool>,
    /// `end_returned_`: the last result returned by Read() is an error or 0.
    end_returned: Cell<bool>,
}

/// A [`SourceStream`] that gives what a [`FuzzedDataProvider`] chooses. C++
/// `FuzzedSourceStream`.
pub struct FuzzedSourceStream {
    /// The queue that runs the asynchronous completions. C++ uses the current
    /// default task runner.
    queue: &'static TaskQueue,
    /// `data_provider_`. It must outlive the stream.
    data_provider: Rc<RefCell<dyn FuzzedDataProvider>>,
    state: Rc<SharedState>,
}

impl FuzzedSourceStream {
    /// `FuzzedSourceStream(data_provider)`. The stream's type is
    /// [`SourceStreamType::None`].
    pub fn new(
        queue: &'static TaskQueue,
        data_provider: Rc<RefCell<dyn FuzzedDataProvider>>,
    ) -> Self {
        Self {
            queue,
            data_provider,
            state: Rc::new(SharedState::default()),
        }
    }

    /// Stores what a read got into `buf`, and returns the result of the read
    /// after that. A result above zero is a copy of `data`. If the buffer does
    /// not take the data, the read fails with `ERR_FAILED`, because a Rust
    /// [`IOBuffer`] may refuse a write that C++ would make.
    fn deliver(state: &SharedState, buf: &dyn IOBuffer, data: &[u8], result: i32) -> i32 {
        let result = if result > 0 && !buf.fill(data) {
            ERR_FAILED
        } else {
            result
        };
        if result <= 0 {
            state.end_returned.set(true);
        }
        result
    }
}

impl Drop for FuzzedSourceStream {
    /// `~FuzzedSourceStream()`: `DCHECK(!read_pending_)`.
    fn drop(&mut self) {
        debug_assert!(!self.state.read_pending.get());
    }
}

impl SourceStream for FuzzedSourceStream {
    fn stream_type(&self) -> SourceStreamType {
        SourceStreamType::None
    }

    /// `Read()`. The result is either the count of bytes, or `ERR_IO_PENDING`
    /// with `callback` called later.
    fn read(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
    ) -> i32 {
        debug_assert!(!self.state.read_pending.get());
        debug_assert!(!self.state.end_returned.get());
        debug_assert!(0 <= buf_len);

        let (sync, data, result) = {
            let mut provider = self.data_provider.borrow_mut();
            let sync = provider.consume_bool();
            let max = provider.consume_integral_in_range(0, buf_len);
            let len = usize::try_from(max).unwrap_or(0);
            let data = provider.consume_bytes_as_string(len);
            let mut result = i32::try_from(data.len()).unwrap_or(i32::MAX);
            if result <= 0 {
                result = provider.pick_value_in_array(&READ_ERRORS);
            }
            (sync, data, result)
        };

        if sync {
            return Self::deliver(&self.state, &*buf, &data, result);
        }

        self.state.read_pending.set(true);
        let state = Rc::clone(&self.state);
        self.queue.post(move || {
            // `OnReadComplete()`.
            debug_assert!(state.read_pending.get());
            let result = FuzzedSourceStream::deliver(&state, &*buf, &data, result);
            state.read_pending.set(false);
            callback(result);
        });
        ERR_IO_PENDING
    }

    /// `Description()`: an empty string.
    fn description(&self) -> String {
        String::new()
    }

    /// `MayHaveMoreBytes()`: true until a read has returned an error or 0.
    fn may_have_more_bytes(&self) -> bool {
        !self.state.end_returned.get()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use chromium_base::task::TaskQueue;
    use net_base_s4::io_buffer::{FillOnceIOBuffer, VectorIOBuffer};

    /// A provider that returns the scripted values, in order.
    struct Scripted {
        bools: Vec<bool>,
        ints: Vec<i32>,
        bytes: Vec<u8>,
        picks: Vec<i32>,
    }

    impl FuzzedDataProvider for Scripted {
        fn consume_bool(&mut self) -> bool {
            self.bools.remove(0)
        }
        fn consume_integral_in_range(&mut self, min: i32, max: i32) -> i32 {
            self.ints.remove(0).clamp(min, max)
        }
        fn consume_bytes_as_string(&mut self, max_length: usize) -> Vec<u8> {
            let n = max_length.min(self.bytes.len());
            self.bytes.drain(..n).collect()
        }
        fn pick_value_in_array(&mut self, values: &[i32]) -> i32 {
            let index = self.picks.remove(0);
            values[usize::try_from(index).unwrap_or(0) % values.len()]
        }
    }

    fn leaked_queue() -> &'static TaskQueue {
        Box::leak(Box::new(TaskQueue::default()))
    }

    #[test]
    fn synchronous_read_copies_data() {
        let queue = leaked_queue();
        let provider = Rc::new(RefCell::new(Scripted {
            bools: vec![true],
            ints: vec![4],
            bytes: b"abcdefgh".to_vec(),
            picks: vec![],
        }));
        let mut stream = FuzzedSourceStream::new(queue, provider);
        let buf: Rc<dyn IOBuffer> = Rc::new(FillOnceIOBuffer::new(16));
        let result = stream.read(Rc::clone(&buf), 16, Box::new(|_| panic!("not called")));
        assert_eq!(result, 4);
        assert_eq!(&buf.span()[..4], b"abcd");
        assert!(stream.may_have_more_bytes());
    }

    #[test]
    fn synchronous_empty_read_ends_stream_with_error_code() {
        let queue = leaked_queue();
        let provider = Rc::new(RefCell::new(Scripted {
            bools: vec![true],
            ints: vec![0],
            bytes: vec![],
            picks: vec![2],
        }));
        let mut stream = FuzzedSourceStream::new(queue, provider);
        let buf: Rc<dyn IOBuffer> = Rc::new(VectorIOBuffer::new(vec![0; 8]));
        let result = stream.read(buf, 8, Box::new(|_| panic!("not called")));
        assert_eq!(result, ERR_CONTENT_DECODING_FAILED);
        assert!(!stream.may_have_more_bytes());
    }

    #[test]
    fn asynchronous_read_completes_later_with_data() {
        let queue = leaked_queue();
        let provider = Rc::new(RefCell::new(Scripted {
            bools: vec![false],
            ints: vec![3],
            bytes: b"xyz".to_vec(),
            picks: vec![],
        }));
        let mut stream = FuzzedSourceStream::new(queue, provider);
        let buf = Rc::new(FillOnceIOBuffer::new(8));
        let shared: Rc<dyn IOBuffer> = buf.clone();
        let outcome = Rc::new(Cell::new(None));
        let seen = Rc::clone(&outcome);
        let result = stream.read(shared, 8, Box::new(move |rv| seen.set(Some(rv))));
        assert_eq!(result, ERR_IO_PENDING);
        assert_eq!(outcome.get(), None);
        assert!(stream.may_have_more_bytes());
        queue.run_until_idle();
        assert_eq!(outcome.get(), Some(3));
        assert_eq!(&buf.span()[..3], b"xyz");
        assert!(stream.may_have_more_bytes());
    }

    #[test]
    fn asynchronous_empty_read_ends_stream() {
        let queue = leaked_queue();
        let provider = Rc::new(RefCell::new(Scripted {
            bools: vec![false],
            ints: vec![5],
            bytes: vec![],
            picks: vec![1],
        }));
        let mut stream = FuzzedSourceStream::new(queue, provider);
        let buf: Rc<dyn IOBuffer> = Rc::new(FillOnceIOBuffer::new(8));
        let outcome = Rc::new(Cell::new(None));
        let seen = Rc::clone(&outcome);
        let result = stream.read(buf, 8, Box::new(move |rv| seen.set(Some(rv))));
        assert_eq!(result, ERR_IO_PENDING);
        queue.run_until_idle();
        assert_eq!(outcome.get(), Some(ERR_FAILED));
        assert!(!stream.may_have_more_bytes());
    }

    #[test]
    fn stream_type_and_description() {
        let queue = leaked_queue();
        let provider = Rc::new(RefCell::new(Scripted {
            bools: vec![],
            ints: vec![],
            bytes: vec![],
            picks: vec![],
        }));
        let stream = FuzzedSourceStream::new(queue, provider);
        assert_eq!(stream.stream_type(), SourceStreamType::None);
        assert_eq!(stream.description(), "");
        assert!(stream.may_have_more_bytes());
    }
}
