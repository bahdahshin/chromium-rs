// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of [`super`], ported from `mime_handler_body_cache_unittest.cc`.
//!
//! The pipes and watchers of `mojo` are an in-memory model here. The model has
//! a capacity, the open state of both ends, and the readiness that a watcher
//! waits for. A [`Harness`] is the message loop: it runs the posted tasks, fires
//! the armed watchers whose signal holds, and moves data into the drainers. Its
//! `run_until` is `base::test::RunUntil`.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;

use super::*;

const RUN_LIMIT: usize = 100_000;

/// The callback that a fake watcher runs.
type WatchCallback = Box<dyn FnMut(MojoResult, HandleSignalsState)>;

/// The slot that a [`PipeFuture`] fills.
type PipeSlot = Option<Option<Rc<dyn PipeConsumer>>>;

/// One buffer of a pipe, with the open state of both ends.
struct Shared {
    data: RefCell<VecDeque<u8>>,
    capacity: usize,
    producer_open: Cell<bool>,
    consumer_open: Cell<bool>,
}

struct FakeProducer(Rc<Shared>);

struct FakeConsumer(Rc<Shared>);

impl Drop for FakeProducer {
    fn drop(&mut self) {
        self.0.producer_open.set(false);
    }
}

impl Drop for FakeConsumer {
    fn drop(&mut self) {
        self.0.consumer_open.set(false);
    }
}

impl PipeConsumer for FakeConsumer {
    fn begin_read(&self) -> Result<Vec<u8>, MojoResult> {
        let data = self.0.data.borrow();
        if data.is_empty() {
            return Err(if self.0.producer_open.get() {
                MojoResult::ShouldWait
            } else {
                MojoResult::FailedPrecondition
            });
        }
        Ok(data.iter().copied().collect())
    }

    fn end_read(&self, consumed: usize) {
        let mut data = self.0.data.borrow_mut();
        let count = consumed.min(data.len());
        data.drain(..count);
    }

    fn peer_closed(&self) -> bool {
        !self.0.producer_open.get()
    }

    fn is_readable(&self) -> bool {
        !self.0.data.borrow().is_empty()
    }
}

impl PipeProducer for FakeProducer {
    fn write(&self, data: &[u8]) -> Result<usize, MojoResult> {
        if !self.0.consumer_open.get() {
            return Err(MojoResult::FailedPrecondition);
        }
        let mut queue = self.0.data.borrow_mut();
        let free = self.0.capacity.saturating_sub(queue.len());
        let count = data.len().min(free);
        if count == 0 && !data.is_empty() {
            return Err(MojoResult::ShouldWait);
        }
        queue.extend(data.iter().take(count));
        Ok(count)
    }

    fn peer_closed(&self) -> bool {
        !self.0.consumer_open.get()
    }

    fn is_writable(&self) -> bool {
        self.0.consumer_open.get() && self.0.data.borrow().len() < self.0.capacity
    }
}

/// The state of one watcher. The harness keeps a `Weak` to it, and the cache
/// keeps the `Rc`. As in `mojo`, a watcher does not own its handle.
struct WatchInner {
    target: WatchedHandle,
    signal: Signal,
    armed: Cell<bool>,
    cancelled: Cell<bool>,
    callback: RefCell<Option<WatchCallback>>,
}

impl SimpleWatcher for WatchInner {
    fn arm_or_notify(&self) {
        if !self.cancelled.get() {
            self.armed.set(true);
        }
    }

    fn cancel(&self) {
        self.armed.set(false);
        self.cancelled.set(true);
    }
}

/// The readiness of a watch, or `None` if its signal does not hold.
fn readiness(target: &WatchedHandle, signal: Signal) -> Option<(MojoResult, HandleSignalsState)> {
    let peer_closed_state = |peer_closed| HandleSignalsState { peer_closed };
    match (target, signal) {
        (WatchedHandle::Consumer(consumer), Signal::Readable) => {
            if consumer.is_readable() {
                Some((MojoResult::Ok, peer_closed_state(consumer.peer_closed())))
            } else if consumer.peer_closed() {
                Some((MojoResult::FailedPrecondition, peer_closed_state(true)))
            } else {
                None
            }
        }
        (WatchedHandle::Producer(producer), Signal::Writable) => {
            if producer.is_writable() {
                Some((MojoResult::Ok, peer_closed_state(producer.peer_closed())))
            } else if producer.peer_closed() {
                Some((MojoResult::FailedPrecondition, peer_closed_state(true)))
            } else {
                None
            }
        }
        (WatchedHandle::Consumer(consumer), Signal::PeerClosed) => consumer
            .peer_closed()
            .then_some((MojoResult::Ok, peer_closed_state(true))),
        (WatchedHandle::Producer(producer), Signal::PeerClosed) => producer
            .peer_closed()
            .then_some((MojoResult::Ok, peer_closed_state(true))),
        _ => None,
    }
}

/// A consumer that is read into memory until its producer closes.
#[derive(Default)]
struct Drained {
    data: Vec<u8>,
    complete: bool,
}

struct Drainer {
    consumer: Rc<dyn PipeConsumer>,
    state: Rc<RefCell<Drained>>,
}

/// The message loop and the `mojo` services of the tests.
#[derive(Default)]
struct Harness {
    queue: TaskQueue,
    watchers: RefCell<Vec<Weak<WatchInner>>>,
    drainers: RefCell<Vec<Drainer>>,
}

impl MojoServices for Harness {
    fn create_data_pipe(
        &self,
        capacity: u32,
    ) -> Option<(Rc<dyn PipeProducer>, Rc<dyn PipeConsumer>)> {
        let shared = Rc::new(Shared {
            data: RefCell::new(VecDeque::new()),
            capacity: capacity as usize,
            producer_open: Cell::new(true),
            consumer_open: Cell::new(true),
        });
        Some((
            Rc::new(FakeProducer(shared.clone())),
            Rc::new(FakeConsumer(shared)),
        ))
    }

    fn watch(
        &self,
        handle: WatchedHandle,
        signal: Signal,
        callback: Box<dyn FnMut(MojoResult, HandleSignalsState)>,
    ) -> Rc<dyn SimpleWatcher> {
        let inner = Rc::new(WatchInner {
            target: handle,
            signal,
            armed: Cell::new(false),
            cancelled: Cell::new(false),
            callback: RefCell::new(Some(callback)),
        });
        self.watchers.borrow_mut().push(Rc::downgrade(&inner));
        inner
    }
}

impl Harness {
    fn new() -> Rc<Self> {
        Rc::new(Self::default())
    }

    fn services(self: &Rc<Self>) -> Rc<dyn MojoServices> {
        self.clone()
    }

    fn pipe(&self, capacity: u32) -> (Rc<dyn PipeProducer>, Rc<dyn PipeConsumer>) {
        self.create_data_pipe(capacity).expect("pipe")
    }

    /// Runs one round of watchers. Returns whether a callback ran.
    fn pump_watchers(&self) -> bool {
        let watchers: Vec<Rc<WatchInner>> = {
            let mut list = self.watchers.borrow_mut();
            list.retain(|w| w.strong_count() > 0);
            list.iter().filter_map(Weak::upgrade).collect()
        };
        let mut ran = false;
        for watcher in watchers {
            if !watcher.armed.get() || watcher.cancelled.get() {
                continue;
            }
            let Some((result, state)) = readiness(&watcher.target, watcher.signal) else {
                continue;
            };
            watcher.armed.set(false);
            let callback = watcher.callback.borrow_mut().take();
            if let Some(mut callback) = callback {
                callback(result, state);
                *watcher.callback.borrow_mut() = Some(callback);
            }
            ran = true;
        }
        ran
    }

    /// Reads every drainer that has data, and completes those whose producer
    /// is closed. Returns whether anything was read.
    fn pump_drainers(&self) -> bool {
        let mut progressed = false;
        for drainer in self.drainers.borrow().iter() {
            if drainer.state.borrow().complete {
                continue;
            }
            loop {
                match drainer.consumer.begin_read() {
                    Ok(data) => {
                        drainer.consumer.end_read(data.len());
                        drainer.state.borrow_mut().data.extend_from_slice(&data);
                        progressed = true;
                    }
                    Err(MojoResult::ShouldWait) => break,
                    Err(_) => {
                        drainer.state.borrow_mut().complete = true;
                        progressed = true;
                        break;
                    }
                }
            }
        }
        self.drainers
            .borrow_mut()
            .retain(|d| !d.state.borrow().complete);
        progressed
    }

    /// `mojo::DataPipeDrainer`: reads `consumer` until it is closed.
    fn drain(&self, consumer: Rc<dyn PipeConsumer>) -> Rc<RefCell<Drained>> {
        let state = Rc::new(RefCell::new(Drained::default()));
        self.drainers.borrow_mut().push(Drainer {
            consumer,
            state: state.clone(),
        });
        state
    }

    /// Runs tasks, watchers and drainers until none of them has anything to do.
    fn settle(&self) {
        loop {
            self.queue.run_until_idle();
            let progressed = self.pump_watchers() | self.pump_drainers();
            if !progressed && self.queue.pending_count() == 0 {
                return;
            }
        }
    }

    /// `base::test::RunUntil`: true once `condition` holds, false if it does not
    /// hold after a bounded number of rounds.
    fn run_until(&self, condition: impl Fn() -> bool) -> bool {
        for _ in 0..RUN_LIMIT {
            self.settle();
            if condition() {
                return true;
            }
            if !self.watchers.borrow().iter().any(|w| w.strong_count() > 0)
                && self.drainers.borrow().is_empty()
                && self.queue.pending_count() == 0
            {
                return condition();
            }
        }
        false
    }
}

/// Writes all of `data` to `producer`. The pipes of these tests are large
/// enough for the data, as in the C++ `BlockingCopyFromString`.
fn write_data(producer: &Rc<dyn PipeProducer>, data: &[u8]) {
    let mut offset = 0;
    while offset < data.len() {
        let written = producer.write(&data[offset..]).expect("write");
        offset += written;
    }
}

/// `ReadAllData()`: drains the consumer and returns the bytes.
fn read_all(harness: &Harness, consumer: Rc<dyn PipeConsumer>) -> Vec<u8> {
    let drained = harness.drain(consumer);
    assert!(harness.run_until(|| drained.borrow().complete));
    let data = drained.borrow().data.clone();
    data
}

/// A `base::test::TestFuture` of the callback of `create_pipe_async`.
#[derive(Clone, Default)]
struct PipeFuture(Rc<RefCell<PipeSlot>>);

impl PipeFuture {
    fn callback(&self) -> CreatePipeCallback {
        let slot = self.0.clone();
        Box::new(move |pipe| {
            *slot.borrow_mut() = Some(pipe);
        })
    }

    fn is_ready(&self) -> bool {
        self.0.borrow().is_some()
    }

    /// The pipe that the callback got. Panics if the callback has not run.
    fn take(&self) -> Option<Rc<dyn PipeConsumer>> {
        self.0.borrow_mut().take().expect("callback ran")
    }
}

fn create_cache(
    harness: &Rc<Harness>,
    source: Rc<dyn PipeConsumer>,
) -> Option<MimeHandlerBodyCache> {
    MimeHandlerBodyCache::create(&harness.queue, harness.services(), Some(source), None)
}

fn create_cache_with_forwarding(
    harness: &Rc<Harness>,
    source: Rc<dyn PipeConsumer>,
) -> (Option<MimeHandlerBodyCache>, Option<Rc<dyn PipeConsumer>>) {
    let mut forwarding = None;
    let cache = MimeHandlerBodyCache::create(
        &harness.queue,
        harness.services(),
        Some(source),
        Some(&mut forwarding),
    );
    (cache, forwarding)
}

/// The data of `len` bytes, `'A' + (i % 26)`.
fn pattern(len: usize) -> Vec<u8> {
    (0..len).map(|i| b'A' + (i % 26) as u8).collect()
}

#[test]
fn create_pipe_from_cache() {
    let harness = Harness::new();
    let (producer, consumer) = harness.pipe(1024);

    let test_data = b"Test PDF content data";
    write_data(&producer, test_data);
    drop(producer);

    let cache = create_cache(&harness, consumer).expect("cache");

    assert!(harness.run_until(|| cache.is_complete()));
    assert_eq!(test_data.len(), cache.cached_size());

    let new_consumer = cache.create_pipe().expect("pipe");
    assert_eq!(test_data.to_vec(), read_all(&harness, new_consumer));
}

#[test]
fn create_multiple_pipes() {
    let harness = Harness::new();
    let (producer, consumer) = harness.pipe(1024);

    let test_data = b"Multiple pipes test data";
    write_data(&producer, test_data);
    drop(producer);

    let cache = create_cache(&harness, consumer).expect("cache");
    assert!(harness.run_until(|| cache.is_complete()));

    let consumer1 = cache.create_pipe().expect("pipe 1");
    assert_eq!(test_data.to_vec(), read_all(&harness, consumer1));

    let consumer2 = cache.create_pipe().expect("pipe 2");
    assert_eq!(test_data.to_vec(), read_all(&harness, consumer2));
}

#[test]
fn empty_data_pipe() {
    let harness = Harness::new();
    let (producer, consumer) = harness.pipe(1024);
    drop(producer);

    let cache = create_cache(&harness, consumer).expect("cache");
    assert!(harness.run_until(|| cache.is_complete()));

    let new_consumer = cache.create_pipe().expect("pipe");
    assert_eq!(Vec::<u8>::new(), read_all(&harness, new_consumer));
}

#[test]
fn large_data() {
    let harness = Harness::new();
    let (producer, consumer) = harness.pipe(16384);

    let large_data = pattern(10000);
    write_data(&producer, &large_data);
    drop(producer);

    let cache = create_cache(&harness, consumer).expect("cache");
    assert!(harness.run_until(|| cache.is_complete()));

    let new_consumer = cache.create_pipe().expect("pipe");
    assert_eq!(large_data, read_all(&harness, new_consumer));
}

#[test]
fn create_pipe_async_waits_for_drain() {
    let harness = Harness::new();
    let (producer, consumer) = harness.pipe(1024);

    let cache = create_cache(&harness, consumer).expect("cache");

    let pipe = PipeFuture::default();
    cache.create_pipe_async(pipe.callback());

    // Wait for bytes to land rather than for the cache to be ready: the point is
    // that a request goes unanswered while the source is still open.
    write_data(&producer, b"data");
    assert!(harness.run_until(|| cache.cached_size() == 4));
    assert!(!pipe.is_ready());

    drop(producer);
    assert!(harness.run_until(|| pipe.is_ready()));
    let consumer_pipe = pipe.take().expect("valid pipe");
    assert_eq!(b"data".to_vec(), read_all(&harness, consumer_pipe));
}

#[test]
fn create_pipe_async_defers_request_on_completed_cache() {
    let harness = Harness::new();
    let (producer, consumer) = harness.pipe(1024);

    let data = b"already-cached-body";
    write_data(&producer, data);
    drop(producer);

    let cache = create_cache(&harness, consumer).expect("cache");
    assert!(harness.run_until(|| cache.is_complete()));

    // A request made after caching settled is answered on a later task, so a
    // caller is never re-entered while its own state is half-built.
    let pipe = PipeFuture::default();
    cache.create_pipe_async(pipe.callback());
    assert!(!pipe.is_ready());

    assert!(harness.run_until(|| pipe.is_ready()));
    let consumer_pipe = pipe.take().expect("valid pipe");
    assert_eq!(data.to_vec(), read_all(&harness, consumer_pipe));
}

#[test]
fn create_pipe_async_multiple_requests_during_caching() {
    let harness = Harness::new();
    let (producer, consumer) = harness.pipe(1024);

    let cache = create_cache(&harness, consumer).expect("cache");

    let first = PipeFuture::default();
    let second = PipeFuture::default();
    let third = PipeFuture::default();
    cache.create_pipe_async(first.callback());
    cache.create_pipe_async(second.callback());
    cache.create_pipe_async(third.callback());

    // Wait for bytes to land rather than for the cache to be ready: the point is
    // that no request is answered while the source is still open.
    let data = b"queued-request-body";
    write_data(&producer, data);
    assert!(harness.run_until(|| cache.cached_size() == data.len()));
    assert!(!first.is_ready());
    assert!(!second.is_ready());
    assert!(!third.is_ready());

    drop(producer);
    assert!(harness.run_until(|| first.is_ready() && second.is_ready() && third.is_ready()));

    let first_pipe = first.take().expect("first");
    let second_pipe = second.take().expect("second");
    let third_pipe = third.take().expect("third");

    // Each request owns a separate pipe, so one consumer draining the body
    // cannot starve another.
    assert!(!Rc::ptr_eq(&first_pipe, &second_pipe));
    assert!(!Rc::ptr_eq(&second_pipe, &third_pipe));
    assert_eq!(data.to_vec(), read_all(&harness, first_pipe));
    assert_eq!(data.to_vec(), read_all(&harness, second_pipe));
    assert_eq!(data.to_vec(), read_all(&harness, third_pipe));
}

// Answering a request can drop the last reference to the cache, because the
// stream that owns the cache is torn down from that callback. This verifies the
// cache holds itself until every queued callback has run. It is only a valid
// test while the cache stays empty: a replayed body makes the pipe hold its own
// reference and the cache would survive for the wrong reason.
#[test]
fn create_pipe_async_outlives_request_dropping_last_reference() {
    let harness = Harness::new();
    let (producer, consumer) = harness.pipe(1024);

    // The body must stay empty: a replayed body makes the pipe hold its own
    // reference to the cache, which would keep the cache alive here for the
    // wrong reason. With nothing to replay, dropping the last external reference
    // from the first request leaves the run itself as the only owner.
    let slot: Rc<RefCell<Option<MimeHandlerBodyCache>>> =
        Rc::new(RefCell::new(create_cache(&harness, consumer)));
    let handle = slot.borrow().clone().expect("cache");
    let callback_slot = slot.clone();
    handle.create_pipe_async(Box::new(move |_| {
        let dropped = callback_slot.borrow_mut().take();
        drop(dropped);
    }));
    let second = PipeFuture::default();
    handle.create_pipe_async(second.callback());
    drop(handle);

    drop(producer);
    assert!(harness.run_until(|| slot.borrow().is_none()));
    assert!(second.is_ready());
    assert!(second.take().is_some());
}

#[test]
fn forwarding_basic() {
    let harness = Harness::new();
    let (producer, source_consumer) = harness.pipe(1024);

    let test_data = b"Forwarding test data";

    let (cache, forwarding_consumer) = create_cache_with_forwarding(&harness, source_consumer);
    let cache = cache.expect("cache");
    let forwarding_consumer = forwarding_consumer.expect("forwarding pipe");

    write_data(&producer, test_data);
    drop(producer);

    assert!(harness.run_until(|| cache.is_complete()));

    assert_eq!(test_data.to_vec(), read_all(&harness, forwarding_consumer));

    let fallback_consumer = cache.create_pipe().expect("fallback pipe");
    assert_eq!(test_data.to_vec(), read_all(&harness, fallback_consumer));
}

#[test]
fn forwarding_large_data() {
    // 1 MiB payload exceeds the cache's internal forwarding pipe capacity
    // (kDefaultPipeCapacity, 512 KiB), forcing the watcher to re-arm and
    // exercising the back-pressure path in `WritePendingToForwarding()`. The
    // source pipe is sized to hold the entire payload.
    const PAYLOAD_SIZE: usize = 1024 * 1024;

    let harness = Harness::new();
    let (producer, source_consumer) = harness.pipe(PAYLOAD_SIZE as u32);

    let large_data = pattern(PAYLOAD_SIZE);

    let (cache, forwarding_consumer) = create_cache_with_forwarding(&harness, source_consumer);
    let cache = cache.expect("cache");
    let forwarding_consumer = forwarding_consumer.expect("forwarding pipe");

    write_data(&producer, &large_data);
    drop(producer);

    // Drain the forwarding consumer concurrently with the source drain so the
    // cache's forwarding watcher can re-arm as the consumer makes room.
    let forwarding_client = harness.drain(forwarding_consumer);
    assert!(harness.run_until(|| cache.is_complete() && forwarding_client.borrow().complete));

    assert_eq!(large_data, forwarding_client.borrow().data);

    let fallback_consumer = cache.create_pipe().expect("fallback pipe");
    assert_eq!(large_data, read_all(&harness, fallback_consumer));
}

#[test]
fn forwarding_pipe_closed_early() {
    let harness = Harness::new();
    let (producer, source_consumer) = harness.pipe(1024);

    let test_data = b"Data when consumer closes early";

    let (cache, forwarding_consumer) = create_cache_with_forwarding(&harness, source_consumer);
    let cache = cache.expect("cache");
    drop(forwarding_consumer);

    write_data(&producer, test_data);
    drop(producer);

    assert!(harness.run_until(|| cache.is_complete()));

    assert_eq!(test_data.len(), cache.cached_size());

    let fallback_consumer = cache.create_pipe().expect("fallback pipe");
    assert_eq!(test_data.to_vec(), read_all(&harness, fallback_consumer));
}

#[test]
fn create_with_forwarding_invalid_source() {
    let harness = Harness::new();
    let (cache, forwarding_consumer) = create_cache_with_forwarding_none(&harness);
    assert!(cache.is_none());
    assert!(forwarding_consumer.is_none());
}

fn create_cache_with_forwarding_none(
    harness: &Rc<Harness>,
) -> (Option<MimeHandlerBodyCache>, Option<Rc<dyn PipeConsumer>>) {
    let mut forwarding = None;
    let cache = MimeHandlerBodyCache::create(
        &harness.queue,
        harness.services(),
        None,
        Some(&mut forwarding),
    );
    (cache, forwarding)
}

#[test]
fn create_with_invalid_source() {
    let harness = Harness::new();
    let cache = MimeHandlerBodyCache::create(&harness.queue, harness.services(), None, None);
    assert!(cache.is_none());
}

#[test]
fn over_cap_response_forwards_full_body() {
    const CAP: usize = 32;
    let _reset_cap = set_max_cache_bytes_for_testing(CAP);

    let harness = Harness::new();
    let (producer, source_consumer) = harness.pipe(1024);

    let oversize_data = pattern(CAP * 4);

    let (cache, forwarding_consumer) = create_cache_with_forwarding(&harness, source_consumer);
    let cache = cache.expect("cache");
    let forwarding_consumer = forwarding_consumer.expect("forwarding pipe");

    write_data(&producer, &oversize_data);
    drop(producer);

    let forwarding_client = harness.drain(forwarding_consumer);
    assert!(harness.run_until(|| forwarding_client.borrow().complete));

    // The cap only limits replay memory; the live consumer still receives the
    // entire body.
    assert_eq!(oversize_data, forwarding_client.borrow().data);

    // Replay is abandoned, so the fallback path refetches from the network.
    assert!(cache.is_abandoned());
    assert!(!cache.is_complete());
    assert_eq!(0, cache.cached_size());
    assert!(cache.create_pipe().is_none());
}

#[test]
fn over_cap_forwards_body_larger_than_pipe_capacity() {
    // The payload exceeds the cache's internal forwarding pipe capacity
    // (kDefaultPipeCapacity, 512 KiB), so the cache cannot park the whole body in
    // the pipe: it must pause source reads and resume as the consumer drains.
    const CAP: usize = 16 * 1024;
    const PAYLOAD_SIZE: usize = 2 * 1024 * 1024;
    let _reset_cap = set_max_cache_bytes_for_testing(CAP);

    let harness = Harness::new();
    let (producer, source_consumer) = harness.pipe(PAYLOAD_SIZE as u32);

    let oversize_data = pattern(PAYLOAD_SIZE);

    let (cache, forwarding_consumer) = create_cache_with_forwarding(&harness, source_consumer);
    let cache = cache.expect("cache");
    let forwarding_consumer = forwarding_consumer.expect("forwarding pipe");

    write_data(&producer, &oversize_data);
    drop(producer);

    let forwarding_client = harness.drain(forwarding_consumer);
    assert!(harness.run_until(|| forwarding_client.borrow().complete));

    assert_eq!(oversize_data, forwarding_client.borrow().data);
    assert!(cache.is_abandoned());
    assert_eq!(0, cache.cached_size());
}

#[test]
fn over_cap_stalled_consumer_still_receives_full_body() {
    // The consumer does not read at all until the source has finished; bytes
    // beyond the forwarding pipe's capacity (512 KiB) must survive the stall
    // through back-pressure rather than being dropped.
    const CAP: usize = 32;
    const PAYLOAD_SIZE: usize = 1024 * 1024;
    let _reset_cap = set_max_cache_bytes_for_testing(CAP);

    let harness = Harness::new();
    let (producer, source_consumer) = harness.pipe(PAYLOAD_SIZE as u32);

    let oversize_data = pattern(PAYLOAD_SIZE);

    let (cache, forwarding_consumer) = create_cache_with_forwarding(&harness, source_consumer);
    let cache = cache.expect("cache");
    let forwarding_consumer = forwarding_consumer.expect("forwarding pipe");

    write_data(&producer, &oversize_data);
    drop(producer);

    assert!(harness.run_until(|| cache.is_abandoned()));

    // Only now start reading the forwarded body.
    let forwarding_client = harness.drain(forwarding_consumer);
    assert!(harness.run_until(|| forwarding_client.borrow().complete));

    assert_eq!(oversize_data, forwarding_client.borrow().data);
    assert_eq!(0, cache.cached_size());
}

#[test]
fn forwarding_consumer_disconnect_after_overflow_closes_source() {
    const CAP: usize = 32;
    let _reset_cap = set_max_cache_bytes_for_testing(CAP);

    let harness = Harness::new();
    let (producer, source_consumer) = harness.pipe(1024);

    let (cache, forwarding_consumer) = create_cache_with_forwarding(&harness, source_consumer);
    let cache = cache.expect("cache");
    let forwarding_consumer = forwarding_consumer.expect("forwarding pipe");

    // Cross the cap but keep the source producer open: more bytes could still
    // arrive.
    write_data(&producer, &[b'X'; CAP * 2]);
    assert!(harness.run_until(|| cache.is_abandoned()));

    // Once the live consumer goes away, nothing needs the remaining bytes: the
    // cache must stop reading and close the source pipe.
    drop(forwarding_consumer);
    assert!(harness.run_until(|| producer.peer_closed()));
}

#[test]
fn consumer_disconnect_then_over_cap_chunk_stops_and_closes_source() {
    const CAP: usize = 32;
    let _reset_cap = set_max_cache_bytes_for_testing(CAP);

    let harness = Harness::new();
    let (producer, source_consumer) = harness.pipe(1024);

    let (cache, forwarding_consumer) = create_cache_with_forwarding(&harness, source_consumer);
    let cache = cache.expect("cache");

    // Close the consumer and cross the cap before the cache has had a chance to
    // observe either event. Whichever notification arrives first, the outcome
    // must converge: the body is over cap so replay is forbidden, and with no
    // live consumer the source must be closed.
    drop(forwarding_consumer);
    write_data(&producer, &[b'X'; CAP * 2]);

    assert!(harness.run_until(|| cache.is_abandoned()));
    assert!(!cache.is_complete());
    assert_eq!(0, cache.cached_size());
    assert!(cache.create_pipe().is_none());
    assert!(harness.run_until(|| producer.peer_closed()));
}

#[test]
fn over_cap_cache_only_closes_source_and_abandons() {
    const CAP: usize = 32;
    let _reset_cap = set_max_cache_bytes_for_testing(CAP);

    let harness = Harness::new();
    let (producer, source_consumer) = harness.pipe(1024);

    let cache = create_cache(&harness, source_consumer).expect("cache");

    let pipe = PipeFuture::default();
    cache.create_pipe_async(pipe.callback());
    assert!(!pipe.is_ready());

    // Without a live consumer there is no one to forward to, so an over-cap
    // response leaves nothing to do: stop reading and close the source pipe.
    write_data(&producer, &[b'X'; CAP * 2]);
    assert!(harness.run_until(|| cache.is_abandoned()));

    assert!(!cache.is_complete());
    assert_eq!(0, cache.cached_size());
    assert!(harness.run_until(|| pipe.is_ready()));
    assert!(pipe.take().is_none());
    assert!(harness.run_until(|| producer.peer_closed()));
}
