// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `net_adapters.rs`, ported from `net_adapters_unittest.cc`.
//!
//! The C++ tests use real Mojo data pipes. The pipe here is a fake with the
//! same rules: its capacity, the two-phase writes, and the closing of either
//! end. The fakes are also used by the tests of `source_stream_to_data_pipe`.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use net_base_s4::io_buffer::IOBuffer;
use services_network_s4::data_pipe_to_source_stream::{DataPipeConsumerHandle, MojoResult};
use services_network_s6::features::STAGE_NET_TO_MOJO_BUFFER;

use crate::net_adapters::{
    begin_write, DataPipeProducerHandle, NetToMojoIOBuffer, NetToMojoPendingBuffer,
    StagingBufferPool,
};

/// The state of a fake data pipe, shared by its two ends.
#[derive(Debug)]
pub(crate) struct FakePipe {
    /// The bytes in the pipe that the consumer has not read.
    pub(crate) data: VecDeque<u8>,
    /// The number of bytes that the pipe holds.
    pub(crate) capacity: usize,
    pub(crate) producer_open: bool,
    pub(crate) consumer_open: bool,
}

/// A fake pipe, shared by its producer and consumer ends.
pub(crate) type SharedPipe = Rc<RefCell<FakePipe>>;

/// The producer end of a fake pipe.
pub(crate) struct FakeProducer {
    pipe: SharedPipe,
}

/// The consumer end of a fake pipe.
pub(crate) struct FakeConsumer {
    pipe: SharedPipe,
    /// The bytes of the last `begin_read_data`. The trait returns a borrow.
    snapshot: Vec<u8>,
}

/// `mojo::CreateDataPipe(capacity, producer, consumer)`.
pub(crate) fn new_pipe(capacity: usize) -> (SharedPipe, FakeProducer, FakeConsumer) {
    let pipe = Rc::new(RefCell::new(FakePipe {
        data: VecDeque::new(),
        capacity,
        producer_open: true,
        consumer_open: true,
    }));
    (
        pipe.clone(),
        FakeProducer { pipe: pipe.clone() },
        FakeConsumer {
            pipe,
            snapshot: Vec::new(),
        },
    )
}

/// Adds `data` to the pipe as if another writer wrote it. The fill of the pipe
/// in the tests uses this. The data is cut to the free space.
pub(crate) fn push_data(pipe: &SharedPipe, data: &[u8]) {
    let mut pipe = pipe.borrow_mut();
    let free = pipe.capacity.saturating_sub(pipe.data.len());
    pipe.data.extend(data.iter().take(free).copied());
}

impl DataPipeProducerHandle for FakeProducer {
    fn begin_write_data(&mut self, max_bytes: usize) -> Result<usize, MojoResult> {
        let pipe = self.pipe.borrow();
        if !pipe.consumer_open {
            return Err(MojoResult::FailedPrecondition);
        }
        let free = pipe.capacity.saturating_sub(pipe.data.len());
        if free == 0 {
            return Err(MojoResult::ShouldWait);
        }
        Ok(free.min(max_bytes))
    }

    fn end_write_data(&mut self, bytes: &[u8]) {
        let mut pipe = self.pipe.borrow_mut();
        // Bytes that are committed after the consumer is gone are dropped.
        if pipe.consumer_open {
            pipe.data.extend(bytes.iter().copied());
        }
    }
}

impl Drop for FakeProducer {
    fn drop(&mut self) {
        self.pipe.borrow_mut().producer_open = false;
    }
}

impl DataPipeConsumerHandle for FakeConsumer {
    fn begin_read_data(&mut self) -> Result<&[u8], MojoResult> {
        let pipe = self.pipe.borrow();
        if pipe.data.is_empty() {
            return Err(if pipe.producer_open {
                MojoResult::ShouldWait
            } else {
                MojoResult::FailedPrecondition
            });
        }
        self.snapshot = pipe.data.iter().copied().collect();
        Ok(&self.snapshot)
    }

    fn end_read_data(&mut self, num_bytes_consumed: usize) {
        let mut pipe = self.pipe.borrow_mut();
        let count = num_bytes_consumed.min(pipe.data.len());
        pipe.data.drain(..count);
    }
}

impl Drop for FakeConsumer {
    fn drop(&mut self) {
        self.pipe.borrow_mut().consumer_open = false;
    }
}

/// `ReadData(MOJO_READ_DATA_FLAG_NONE, ...)` on a fake consumer: reads at most
/// `max` bytes.
pub(crate) fn read_data(consumer: &mut FakeConsumer, max: usize) -> Result<Vec<u8>, MojoResult> {
    let bytes = consumer.begin_read_data()?.to_vec();
    let count = bytes.len().min(max);
    let out = bytes.get(..count).unwrap_or(&bytes).to_vec();
    consumer.end_read_data(count);
    Ok(out)
}

/// A feature list with `STAGE_NET_TO_MOJO_BUFFER` set as given.
fn staging_features(enabled: bool) -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(&STAGE_NET_TO_MOJO_BUFFER, enabled);
    features
}

/// Calls `begin_write` on `handle`, which must succeed.
fn begin(
    handle: &mut Option<Box<dyn DataPipeProducerHandle>>,
    pool: Option<&Rc<StagingBufferPool>>,
    features: &FeatureList,
) -> Rc<NetToMojoPendingBuffer> {
    let mut pending = None;
    assert_eq!(
        MojoResult::Ok,
        begin_write(handle, &mut pending, pool, features)
    );
    pending.expect("begin_write succeeded, so there is a pending buffer")
}

fn boxed(producer: FakeProducer) -> Option<Box<dyn DataPipeProducerHandle>> {
    Some(Box::new(producer))
}

#[test]
fn staged_write_commits_on_complete() {
    let features = staging_features(true);
    let (_pipe, producer, mut consumer) = new_pipe(4096);
    let mut handle = boxed(producer);
    let pool = StagingBufferPool::new();

    let pending = begin(&mut handle, Some(&pool), &features);
    assert!(pending.write_prefix(b"SamplePayload"));

    // Staged bytes are not readable from the pipe until `complete` runs.
    assert_eq!(
        Err(MojoResult::ShouldWait),
        read_data(&mut consumer, b"SamplePayload".len())
    );

    handle = Some(pending.complete(13));
    drop(pending);
    assert!(handle.is_some());

    assert_eq!(
        Ok(b"SamplePayload".to_vec()),
        read_data(&mut consumer, b"SamplePayload".len())
    );
}

#[test]
fn staging_buffer_recycled_when_uniquely_owned() {
    let features = staging_features(true);
    let (_pipe, producer, mut consumer) = new_pipe(65536);
    let mut handle = boxed(producer);
    let pool = StagingBufferPool::new();

    let pending = begin(&mut handle, Some(&pool), &features);
    let first_staging = pending.buffer_address();
    {
        let io_buf = NetToMojoIOBuffer::new(pending.clone(), 0);
        assert!(io_buf.fill(b"abcd"));
    }
    handle = Some(pending.complete(4));
    drop(pending);
    assert!(pool.has_buffer_for_testing());

    // Drain the 4 bytes, so the full capacity of the pipe is free again.
    assert_eq!(Ok(b"abcd".to_vec()), read_data(&mut consumer, 4));

    let pending = begin(&mut handle, Some(&pool), &features);
    assert!(!pool.has_buffer_for_testing());
    assert_eq!(first_staging, pending.buffer_address());
    handle = Some(pending.complete(0));
    drop(pending);
    assert!(handle.is_some());
}

#[test]
fn staging_buffer_pool_grows_when_subsequent_write_needs_larger_buffer() {
    let features = staging_features(true);
    let (pipe, producer, mut consumer) = new_pipe(4096);
    let mut handle = boxed(producer);
    let pool = StagingBufferPool::new();

    // Fill 4080 of 4096 bytes, so the first staged write sees 16 bytes of
    // writable capacity.
    push_data(&pipe, &[b'a'; 4080]);

    let pending = begin(&mut handle, Some(&pool), &features);
    assert_eq!(16, pending.size());
    assert!(pending.write_prefix(&[b'b'; 16]));
    handle = Some(pending.complete(16));
    drop(pending);
    assert!(pool.has_buffer_for_testing());

    // Drain the whole 4096-byte pipe, so the next write sees 4096 bytes and
    // replaces the cached 16-byte buffer.
    let drained = read_data(&mut consumer, 4096).unwrap_or_default();
    assert_eq!(4096, drained.len());

    let pending = begin(&mut handle, Some(&pool), &features);
    assert_eq!(4096, pending.size());
    let grown = pending.buffer_address();
    handle = Some(pending.complete(0));
    drop(pending);
    assert!(pool.has_buffer_for_testing());

    // Later writes reuse the 4096-byte buffer.
    let pending = begin(&mut handle, Some(&pool), &features);
    assert_eq!(grown, pending.buffer_address());
    handle = Some(pending.complete(0));
    drop(pending);
    assert!(handle.is_some());
}

#[test]
fn complete_after_pool_destroyed_safely_releases_staging_buffer() {
    let features = staging_features(true);
    let (_pipe, producer, mut consumer) = new_pipe(4096);
    let mut handle = boxed(producer);
    let pool = StagingBufferPool::new();

    let pending = begin(&mut handle, Some(&pool), &features);
    assert!(pending.write_prefix(b"safe"));

    // Destroy the pool before `complete` runs. `complete` still commits the
    // bytes and frees the staging buffer.
    drop(pool);
    handle = Some(pending.complete(4));
    drop(pending);

    assert_eq!(Ok(b"safe".to_vec()), read_data(&mut consumer, 4));
    assert!(handle.is_some());
}

#[test]
fn staging_buffer_retained_safely_when_io_buffer_outlives_complete_or_destruction() {
    let features = staging_features(true);
    let (_pipe, producer, mut consumer) = new_pipe(65536);
    let mut handle = boxed(producer);
    let pool = StagingBufferPool::new();

    let cached_chunk = b"DiskCachePayload";
    let pending = begin(&mut handle, Some(&pool), &features);

    // A background `disk_cache` holds the buffer past `complete`.
    let io_buf = NetToMojoIOBuffer::new(pending.clone(), 0);
    assert!(io_buf.fill(cached_chunk));

    handle = Some(pending.complete(cached_chunk.len() as u32));
    drop(pending);

    // The staging buffer is still in use, so it is not recycled.
    assert!(!pool.has_buffer_for_testing());

    // The next write gets a distinct staging buffer, and does not overwrite
    // `io_buf`.
    let pending = begin(&mut handle, Some(&pool), &features);
    assert_ne!(io_buf.buffer_address(), pending.buffer_address());
    assert!(pending.write_prefix(&[b'Z'; 16]));
    assert_eq!(
        cached_chunk.as_slice(),
        &io_buf.bytes()[..cached_chunk.len()]
    );

    // Dropping the pending buffer without `complete` ends the write with 0
    // bytes and closes the pipe. The outstanding view stays valid.
    let aborted_io_buf = NetToMojoIOBuffer::new(pending.clone(), 0);
    assert!(aborted_io_buf.fill(b"abort"));
    drop(pending);
    assert_eq!(b"abort".as_slice(), &aborted_io_buf.bytes()[..5]);

    // Only the cached chunk was written, and the pipe is closed now.
    assert_eq!(Ok(cached_chunk.to_vec()), read_data(&mut consumer, 64));
    assert_eq!(
        Err(MojoResult::FailedPrecondition),
        read_data(&mut consumer, 64)
    );

    drop(aborted_io_buf);
    drop(io_buf);
    drop(handle);
}

#[test]
fn disabled_feature_writes_directly() {
    let features = staging_features(false);
    let (_pipe, producer, mut consumer) = new_pipe(4096);
    let mut handle = boxed(producer);
    let pool = StagingBufferPool::new();

    let pending = begin(&mut handle, Some(&pool), &features);
    let data = b"DirectWritePayload";
    assert!(pending.write_prefix(data));
    handle = Some(pending.complete(data.len() as u32));
    drop(pending);
    assert!(!pool.has_buffer_for_testing());

    assert_eq!(Ok(data.to_vec()), read_data(&mut consumer, data.len()));
    assert!(handle.is_some());
}

#[test]
fn should_wait_preserves_recycled_staging_buffer() {
    let features = staging_features(true);
    let (_pipe, producer, mut consumer) = new_pipe(16);
    let mut handle = boxed(producer);
    let pool = StagingBufferPool::new();

    let pending = begin(&mut handle, Some(&pool), &features);
    let expected_staging = pending.buffer_address();
    assert!(pending.write_prefix(&[b'X'; 16]));
    handle = Some(pending.complete(16));
    drop(pending);
    assert!(pool.has_buffer_for_testing());

    // The pipe is full, so the write must fail without taking the pipe or the
    // cached buffer.
    let mut pending = None;
    assert_eq!(
        MojoResult::ShouldWait,
        begin_write(&mut handle, &mut pending, Some(&pool), &features)
    );
    assert!(pending.is_none());
    assert!(handle.is_some());
    assert!(pool.has_buffer_for_testing());

    // After the drain, the cached buffer is reused.
    assert_eq!(Ok(vec![b'X'; 16]), read_data(&mut consumer, 16));
    let pending = begin(&mut handle, Some(&pool), &features);
    assert_eq!(expected_staging, pending.buffer_address());
    handle = Some(pending.complete(0));
    drop(pending);
    assert!(handle.is_some());
}
