// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/common/service_worker/race_network_request_read_buffer_manager.{h,cc}`.
//!
//! Mojo data pipes and `mojo::SimpleWatcher` are not in `chromium-mojom`
//! as a watcher, so the calls that this file makes on them are traits, which
//! the caller implements.

use chromium_base::feature::{FeatureList, FeatureParam};
use content_public_s1::content_features::SERVICE_WORKER_AUTO_PRELOAD;
use net_base_s4::io_buffer::{DrainableIOBuffer, IOBuffer, IOBufferWithSize};
use services_network_s7::loading_params::{
    get_data_pipe_default_allocation_size, DataPipeAllocationSize,
};
use std::rc::Rc;

/// The `MojoResult` codes that this file gets from data pipes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MojoResult {
    Ok,
    ShouldWait,
    FailedPrecondition,
    InvalidArgument,
}

/// The calls that this file makes on a data pipe consumer handle.
pub trait DataPipeConsumerHandle {
    /// `ReadData(MOJO_READ_DATA_FLAG_QUERY)`: the number of bytes that can be
    /// read now.
    fn query_size(&mut self) -> Result<usize, MojoResult>;

    /// `ReadData(MOJO_READ_DATA_FLAG_NONE)`: reads into `buffer`, and returns
    /// the number of bytes read.
    fn read(&mut self, buffer: &mut [u8]) -> Result<usize, MojoResult>;
}

/// The calls that this file makes on a `mojo::SimpleWatcher` that watches a
/// consumer handle for readable data or for the peer closing.
pub trait SimpleWatcher<C> {
    /// Watches `handle`. `callback` is called when it is readable or its peer
    /// is closed.
    fn watch(&mut self, handle: &C, callback: Box<dyn FnMut(MojoResult)>);

    /// Arms the watcher, or calls the callback at once if the handle is ready.
    fn arm_or_notify(&mut self);

    /// Stops watching.
    fn cancel(&mut self);

    fn is_watching(&self) -> bool;
}

/// Reads the body of a race network request from a data pipe, and keeps the
/// part of it that the caller has not consumed yet.
pub struct RaceNetworkRequestReadBufferManager<C, W> {
    consumer_handle: C,
    watcher: W,
    buffer: Option<DrainableIOBuffer>,
}

impl<C, W> RaceNetworkRequestReadBufferManager<C, W>
where
    C: DataPipeConsumerHandle,
    W: SimpleWatcher<C>,
{
    pub fn new(consumer_handle: C, watcher: W) -> Self {
        Self {
            consumer_handle,
            watcher,
            buffer: None,
        }
    }

    pub fn watch(&mut self, callback: impl FnMut(MojoResult) + 'static) {
        self.watcher
            .watch(&self.consumer_handle, Box::new(callback));
    }

    pub fn arm_or_notify(&mut self) {
        self.watcher.arm_or_notify();
    }

    pub fn cancel_watching(&mut self) {
        self.watcher.cancel();
    }

    pub fn is_watching(&self) -> bool {
        self.watcher.is_watching()
    }

    /// Reads the next block of data. Returns the result of the read, and the
    /// bytes that were read. The caller must call this only when the remaining
    /// buffer is empty.
    ///
    /// The read size comes from the `query_data_size` and `read_buffer_size`
    /// params of the service worker auto preload feature, in `features`.
    ///
    /// # Panics
    ///
    /// Panics if bytes remain, or if the size query fails.
    pub fn read_data(&mut self, features: &FeatureList) -> (MojoResult, &[u8]) {
        assert_eq!(self.bytes_remaining(), 0);

        let query_data_size = FeatureParam {
            feature: &SERVICE_WORKER_AUTO_PRELOAD,
            name: "query_data_size",
            default: false,
        }
        .get(features);

        let default_size =
            get_data_pipe_default_allocation_size(DataPipeAllocationSize::LargerSizeIfPossible);
        let num_bytes = if query_data_size {
            let queried = self.consumer_handle.query_size();
            let queried = match queried {
                Ok(num_bytes) => num_bytes,
                Err(result) => panic!("size query failed: {result:?}"),
            };
            // A size of zero gives an invalid argument on read, so a default
            // size is used instead.
            if queried == 0 {
                default_size as usize
            } else {
                queried
            }
        } else {
            let read_buffer_size = FeatureParam {
                feature: &SERVICE_WORKER_AUTO_PRELOAD,
                name: "read_buffer_size",
                default: default_size as i32,
            }
            .get(features);
            usize::try_from(read_buffer_size).unwrap_or(0)
        };

        let mut io_buffer = IOBufferWithSize::new(num_bytes);
        match self.consumer_handle.read(io_buffer.span_mut()) {
            Ok(bytes_read) => {
                self.buffer = Some(DrainableIOBuffer::new(Rc::new(io_buffer), bytes_read));
                (MojoResult::Ok, self.unconsumed_bytes())
            }
            Err(result) => (result, self.unconsumed_bytes()),
        }
    }

    /// The unconsumed bytes, or an empty slice if nothing was read yet.
    fn unconsumed_bytes(&self) -> &[u8] {
        match self.buffer.as_ref() {
            Some(buffer) => {
                let span = buffer.span();
                span.get(..self.bytes_remaining()).unwrap_or(span)
            }
            None => &[],
        }
    }

    /// Consumes `num_bytes_read` bytes of the buffer.
    ///
    /// # Panics
    ///
    /// Panics if no data has been read.
    pub fn consume_data(&mut self, num_bytes_read: usize) {
        let Some(buffer) = self.buffer.as_mut() else {
            panic!("no data has been read");
        };
        buffer.did_consume(i32::try_from(num_bytes_read).unwrap_or(i32::MAX));
    }

    /// The number of bytes that have not been consumed.
    pub fn bytes_remaining(&self) -> usize {
        self.buffer.as_ref().map_or(0, |buffer| {
            usize::try_from(buffer.bytes_remaining()).unwrap_or(0)
        })
    }

    /// The bytes that have not been consumed.
    ///
    /// # Panics
    ///
    /// Panics if no data has been read.
    pub fn remaining_buffer(&self) -> &[u8] {
        assert!(self.buffer.is_some(), "no data has been read");
        self.unconsumed_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;

    /// The bytes of a data pipe, shared by the fake consumer and the fake
    /// watcher.
    type Pipe = Rc<RefCell<VecDeque<u8>>>;

    struct FakeConsumer {
        pipe: Pipe,
    }

    impl DataPipeConsumerHandle for FakeConsumer {
        fn query_size(&mut self) -> Result<usize, MojoResult> {
            Ok(self.pipe.borrow().len())
        }

        fn read(&mut self, buffer: &mut [u8]) -> Result<usize, MojoResult> {
            let mut pipe = self.pipe.borrow_mut();
            if pipe.is_empty() {
                return Err(MojoResult::ShouldWait);
            }
            let count = buffer.len().min(pipe.len());
            for (slot, byte) in buffer.iter_mut().zip(pipe.drain(..count)) {
                *slot = byte;
            }
            Ok(count)
        }
    }

    struct FakeWatcher {
        pipe: Pipe,
        callback: Option<Box<dyn FnMut(MojoResult)>>,
    }

    impl SimpleWatcher<FakeConsumer> for FakeWatcher {
        fn watch(&mut self, _handle: &FakeConsumer, callback: Box<dyn FnMut(MojoResult)>) {
            self.callback = Some(callback);
        }

        fn arm_or_notify(&mut self) {
            let ready = !self.pipe.borrow().is_empty();
            if let Some(callback) = self.callback.as_mut() {
                if ready {
                    callback(MojoResult::Ok);
                }
            }
        }

        fn cancel(&mut self) {
            self.callback = None;
        }

        fn is_watching(&self) -> bool {
            self.callback.is_some()
        }
    }

    fn new_manager(pipe: &Pipe) -> RaceNetworkRequestReadBufferManager<FakeConsumer, FakeWatcher> {
        RaceNetworkRequestReadBufferManager::new(
            FakeConsumer { pipe: pipe.clone() },
            FakeWatcher {
                pipe: pipe.clone(),
                callback: None,
            },
        )
    }

    #[test]
    fn read_data() {
        let pipe: Pipe = Rc::new(RefCell::new(VecDeque::new()));
        let mut manager = new_manager(&pipe);
        let features = FeatureList::default();

        // The producer writes "abcde" and the watcher is armed.
        let expected_data = b"abcde";
        pipe.borrow_mut().extend(expected_data.iter().copied());
        let notified = Rc::new(Cell::new(None));
        let notified_in_callback = notified.clone();
        manager.watch(move |result| notified_in_callback.set(Some(result)));
        manager.arm_or_notify();
        assert_eq!(notified.get(), Some(MojoResult::Ok));

        // ReadData() returns the whole data in the buffer.
        let (result, data) = manager.read_data(&features);
        assert_eq!(result, MojoResult::Ok);
        assert_eq!(data, expected_data);

        // Consume two bytes. The remaining buffer holds the other three.
        manager.consume_data(2);
        assert_eq!(manager.bytes_remaining(), 3);
        assert_eq!(manager.remaining_buffer(), &expected_data[2..]);
    }

    #[test]
    fn read_reports_failure_and_leaves_no_bytes() {
        let pipe: Pipe = Rc::new(RefCell::new(VecDeque::new()));
        let mut manager = new_manager(&pipe);
        let (result, data) = manager.read_data(&FeatureList::default());
        assert_eq!(result, MojoResult::ShouldWait);
        assert!(data.is_empty());
        assert_eq!(manager.bytes_remaining(), 0);
    }

    #[test]
    fn cancel_stops_watching() {
        let pipe: Pipe = Rc::new(RefCell::new(VecDeque::new()));
        let mut manager = new_manager(&pipe);
        manager.watch(|_| {});
        assert!(manager.is_watching());
        manager.cancel_watching();
        assert!(!manager.is_watching());
    }

    #[test]
    fn query_mode_reads_the_queried_size() {
        let pipe: Pipe = Rc::new(RefCell::new(VecDeque::new()));
        pipe.borrow_mut().extend(b"xyz".iter().copied());
        let mut manager = new_manager(&pipe);

        let mut features = FeatureList::default();
        features.set_enabled(&SERVICE_WORKER_AUTO_PRELOAD, true);
        features.set_param(&SERVICE_WORKER_AUTO_PRELOAD, "query_data_size", "true");
        let (result, data) = manager.read_data(&features);
        assert_eq!(result, MojoResult::Ok);
        assert_eq!(data, b"xyz");
    }
}
