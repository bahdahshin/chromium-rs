// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `prefetch_data_pipe_tee`, ported from
//! prefetch_data_pipe_tee_unittest.cc. Each C++ test runs with the parameter
//! `false` and `true`, as the `TEST_P` of the C++ test does. The pipes are fakes
//! whose events run as tasks of the test's `TaskQueue`, and `RunUntilIdle` is
//! `run_until_idle`.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;

use super::{
    BeginRead, HistogramSink, PipeFactory, PrefetchDataPipeTee, SourcePipe, State, TargetPipe,
    CLONE_FAILED_LOADING_HISTOGRAM, CLONE_FAILED_SIZE_EXCEEDED_HISTOGRAM, DTOR_STATE_HISTOGRAM,
};

/// The source data pipe, shared by the test and the tee.
#[derive(Default)]
struct SourceState {
    data: VecDeque<u8>,
    /// The most bytes the pipe holds, as `kProducerPipeCapacity`.
    capacity: usize,
    /// Bytes of the test's write that the pipe has not taken yet.
    pending_in: VecDeque<u8>,
    /// Set once every byte of the pending write is in the pipe.
    pending_done: Option<Rc<Cell<bool>>>,
    /// The test's producer is closed, which is `WriteComplete`.
    closed: bool,
    armed: bool,
    on_ready: Option<Rc<dyn Fn()>>,
}

impl SourceState {
    /// Moves the pending bytes into the pipe while it has room. When none are
    /// left, the pending write completes.
    fn accept_pending(&mut self) {
        while self.data.len() < self.capacity {
            match self.pending_in.pop_front() {
                Some(byte) => self.data.push_back(byte),
                None => break,
            }
        }
        if self.pending_in.is_empty() {
            if let Some(done) = self.pending_done.take() {
                done.set(true);
            }
        }
    }

    /// Notifies the watcher if it is armed, as mojo's manual watcher does.
    fn notify_if_armed(this: &Rc<RefCell<SourceState>>) {
        let callback = {
            let mut state = this.borrow_mut();
            if state.armed {
                state.armed = false;
                state.on_ready.clone()
            } else {
                None
            }
        };
        if let Some(callback) = callback {
            callback();
        }
    }
}

/// The tee's view of the source pipe.
struct FakeSource(Rc<RefCell<SourceState>>);

impl SourcePipe for FakeSource {
    fn begin_read(&mut self) -> BeginRead {
        let state = self.0.borrow();
        if state.data.is_empty() {
            if state.closed {
                BeginRead::FailedPrecondition
            } else {
                BeginRead::ShouldWait
            }
        } else {
            BeginRead::Data(state.data.iter().copied().collect())
        }
    }

    fn end_read(&mut self, num_bytes: usize) {
        let mut state = self.0.borrow_mut();
        for _ in 0..num_bytes {
            state.data.pop_front();
        }
        state.accept_pending();
    }

    fn watch_readable(&mut self, on_readable: Rc<dyn Fn()>) {
        self.0.borrow_mut().on_ready = Some(on_readable);
    }

    fn arm_or_notify(&mut self) {
        let callback = {
            let mut state = self.0.borrow_mut();
            if state.data.is_empty() && !state.closed {
                state.armed = true;
                None
            } else {
                state.on_ready.clone()
            }
        };
        if let Some(callback) = callback {
            callback();
        }
    }
}

/// The shared state of a cloned pipe: the bytes the producer wrote, and whether
/// the consumer is still open.
#[derive(Default)]
struct PipeState {
    data: VecDeque<u8>,
    consumer_closed: bool,
    /// The peer-closed watch of the producer. It is run as a task when the
    /// consumer closes.
    on_peer_closed: Option<Rc<dyn Fn()>>,
}

/// The producer of a cloned pipe, which the tee writes to.
struct FakeTarget {
    pipe: Rc<RefCell<PipeState>>,
    queue: TaskQueue,
}

impl TargetPipe for FakeTarget {
    fn write(&self, data: Vec<u8>, done: Box<dyn FnOnce(bool)>) {
        let succeeded = {
            let mut pipe = self.pipe.borrow_mut();
            if pipe.consumer_closed {
                false
            } else {
                pipe.data.extend(data);
                true
            }
        };
        // The completion is asynchronous, as mojo's `DataPipeProducer` write is.
        let _ = self.queue.post(move || done(succeeded));
    }

    fn watch_peer_closed(&self, on_closed: Rc<dyn Fn()>) {
        self.pipe.borrow_mut().on_peer_closed = Some(on_closed);
    }

    fn cancel_watch(&self) {
        self.pipe.borrow_mut().on_peer_closed = None;
    }
}

/// The consumer that the test reads from. Dropping it closes the pipe for the
/// producer, which posts the peer-closed watch.
struct TestConsumer {
    pipe: Rc<RefCell<PipeState>>,
    queue: TaskQueue,
}

impl Drop for TestConsumer {
    fn drop(&mut self) {
        let callback = {
            let mut pipe = self.pipe.borrow_mut();
            pipe.consumer_closed = true;
            pipe.on_peer_closed.take()
        };
        if let Some(callback) = callback {
            let _ = self.queue.post(move || callback());
        }
    }
}

/// `DataPipeReader`: reads up to `size` bytes. Every event is a task, so after
/// the queue is idle all the data written so far is available.
fn read_data(consumer: &Option<TestConsumer>, queue: &TaskQueue, size: usize) -> String {
    queue.run_until_idle();
    let Some(consumer) = consumer else {
        return String::new();
    };
    let mut pipe = consumer.pipe.borrow_mut();
    let count = size.min(pipe.data.len());
    let bytes: Vec<u8> = pipe.data.drain(..count).collect();
    String::from_utf8(bytes).expect("the test data is UTF-8")
}

/// `CreateDataPipeForServingData`: creates each cloned pipe.
struct FakeFactory {
    queue: TaskQueue,
}

impl PipeFactory for FakeFactory {
    type Consumer = TestConsumer;

    fn create_pipe(&self) -> Option<(Rc<dyn TargetPipe>, TestConsumer)> {
        let pipe = Rc::new(RefCell::new(PipeState::default()));
        let producer: Rc<dyn TargetPipe> = Rc::new(FakeTarget {
            pipe: Rc::clone(&pipe),
            queue: self.queue.clone(),
        });
        let consumer = TestConsumer {
            pipe,
            queue: self.queue.clone(),
        };
        Some((producer, consumer))
    }
}

const BUFFER_LIMIT: usize = 8;
const PRODUCER_PIPE_CAPACITY: usize = 1024;

/// `PrefetchDataPipeTeeTest`.
struct Fixture {
    queue: TaskQueue,
    source: Rc<RefCell<SourceState>>,
    tee: Option<PrefetchDataPipeTee<FakeFactory>>,
    histograms: Histograms,
}

impl Fixture {
    fn new() -> Self {
        let queue = TaskQueue::default();
        let source = Rc::new(RefCell::new(SourceState {
            capacity: PRODUCER_PIPE_CAPACITY,
            ..SourceState::default()
        }));
        let histograms = Histograms::default();
        let tee = PrefetchDataPipeTee::new(
            Box::new(FakeSource(Rc::clone(&source))),
            BUFFER_LIMIT,
            FakeFactory {
                queue: queue.clone(),
            },
            queue.clone(),
            Rc::new(histograms.clone()) as Rc<dyn HistogramSink>,
        );
        Self {
            queue,
            source,
            tee: Some(tee),
            histograms,
        }
    }

    /// `Write` with a callback: the test's producer starts writing `content`.
    /// The returned flag is set when the whole write is in the pipe.
    fn write_async(&mut self, content: &str) -> Rc<Cell<bool>> {
        let done = Rc::new(Cell::new(false));
        {
            let mut source = self.source.borrow_mut();
            source.pending_in.extend(content.as_bytes());
            source.pending_done = Some(Rc::clone(&done));
            source.accept_pending();
        }
        SourceState::notify_if_armed(&self.source);
        done
    }

    /// `Write`, with the queue run until it is idle.
    fn write(&mut self, content: &str) {
        self.write_async(content);
        self.queue.run_until_idle();
    }

    fn write_all(&mut self, contents: &[&str]) {
        for content in contents {
            self.write(content);
        }
    }

    /// `WriteComplete`: the test's producer is closed.
    fn write_complete(&mut self) {
        self.source.borrow_mut().closed = true;
        SourceState::notify_if_armed(&self.source);
    }

    fn tee(&self) -> &PrefetchDataPipeTee<FakeFactory> {
        self.tee.as_ref().expect("the tee is alive")
    }

    /// `Clone()`, as a reader of the consumer handle.
    fn clone_target(&self) -> Option<TestConsumer> {
        self.tee().clone_pipe()
    }

    /// Drops the tee's handle. The tee stays alive while a target is active.
    fn reset_tee(&mut self, release_early: bool) {
        if release_early {
            self.tee = None;
        }
    }

    fn reset_tee_force(&mut self) {
        self.tee = None;
    }

    fn read(&self, consumer: &Option<TestConsumer>, size: usize) -> String {
        read_data(consumer, &self.queue, size)
    }

    fn samples(&self, name: &str) -> Vec<i64> {
        let mut samples = self.histograms.samples(name);
        samples.sort_unstable();
        samples
    }

    /// Checks the histograms with a `CloneFailed.` prefix. The names are the
    /// two clone histograms, and `count` is how many of them have samples.
    fn clone_failed_histogram_count(&self) -> usize {
        [
            CLONE_FAILED_LOADING_HISTOGRAM,
            CLONE_FAILED_SIZE_EXCEEDED_HISTOGRAM,
        ]
        .iter()
        .filter(|name| self.histograms.total(name) > 0)
        .count()
    }

    fn expect_dtor_state(&self, state: State) {
        assert_eq!(self.samples(DTOR_STATE_HISTOGRAM), vec![state as i64]);
    }
}

fn exceed_limit_large_data(release_early: bool) {
    let mut f = Fixture::new();
    f.write_all(&["Bo", "dy", " exceeds", " ", "limit"]);
    // Larger than the producer pipe created in `SetUp()`.
    let large_content = "-".repeat(PRODUCER_PIPE_CAPACITY * 2);
    let write_done1 = f.write_async(&large_content);
    f.queue.run_until_idle();
    assert!(!write_done1.get());
    let target1 = f.clone_target();
    assert!(f.clone_target().is_none());
    f.reset_tee(release_early);
    // Full data can be read.
    let expected = format!("Body exceeds limit{large_content}");
    assert_eq!(f.read(&target1, expected.len()), expected);
    assert!(write_done1.get());
    // Data written after that can be also read.
    let write_done2 = f.write_async(&large_content);
    assert_eq!(f.read(&target1, large_content.len()), large_content);
    assert!(write_done2.get());
    // End of data can be observed.
    f.write_complete();
    f.queue.run_until_idle();
    assert_eq!(f.read(&target1, 32), "");
    f.reset_tee_force();
    f.expect_dtor_state(State::SizeExceeded);
    assert_eq!(f.clone_failed_histogram_count(), 1);
    assert_eq!(f.samples(CLONE_FAILED_SIZE_EXCEEDED_HISTOGRAM), vec![2]);
}

fn exceed_limit_and_loaded_then_first_target_added(release_early: bool) {
    let mut f = Fixture::new();
    f.write_all(&["Bo", "dy", " exceeds", " ", "limit"]);
    f.write_complete();
    f.queue.run_until_idle();
    let target1 = f.clone_target();
    assert!(f.clone_target().is_none());
    f.reset_tee(release_early);
    assert_eq!(f.read(&target1, 32), "Body exceeds limit");
    f.reset_tee_force();
    f.expect_dtor_state(State::SizeExceeded);
    assert_eq!(f.clone_failed_histogram_count(), 1);
    assert_eq!(f.samples(CLONE_FAILED_SIZE_EXCEEDED_HISTOGRAM), vec![2]);
}

fn first_target_added_then_loaded(release_early: bool) {
    let mut f = Fixture::new();
    f.write("B");
    let target1 = f.clone_target();
    assert!(f.clone_target().is_none());
    // Data is sent to the target in a streaming fashion during loading.
    assert_eq!(f.read(&target1, 1), "B");
    f.write("o");
    assert_eq!(f.read(&target1, 1), "o");
    f.write("d");
    assert_eq!(f.read(&target1, 1), "d");
    f.write("y");
    assert_eq!(f.read(&target1, 1), "y");
    f.write_complete();
    f.queue.run_until_idle();
    // After the source is complete and within the buffer limit, any number of
    // targets can be added.
    let target2 = f.clone_target();
    let target3 = f.clone_target();
    f.reset_tee(release_early);
    assert_eq!(f.read(&target1, 32), "");
    assert_eq!(f.read(&target2, 32), "Body");
    assert_eq!(f.read(&target3, 32), "Body");
    f.reset_tee_force();
    f.expect_dtor_state(State::Loaded);
    assert_eq!(f.clone_failed_histogram_count(), 1);
    assert_eq!(f.samples(CLONE_FAILED_LOADING_HISTOGRAM), vec![2]);
}

fn first_target_added_and_removed(_release_early: bool) {
    let mut f = Fixture::new();
    f.write_all(&["Bo", "dy"]);
    let target1 = f.clone_target();
    assert!(f.clone_target().is_none());
    assert_eq!(f.read(&target1, 4), "Body");
    drop(target1);
    f.queue.run_until_idle();
    // After the first target is destructed, a new target can be added.
    let target2 = f.clone_target();
    assert_eq!(f.read(&target2, 4), "Body");
    f.write_all(&[" exceeds", " ", "limit"]);
    assert_eq!(f.read(&target2, 14), " exceeds limit");
    assert!(f.clone_target().is_none());
    drop(target2);
    f.queue.run_until_idle();
    // Even after targets are destructed, targets can't be added once the buffer
    // limit is exceeded. Data can be written to the source data pipe, but are
    // just discarded.
    assert!(f.clone_target().is_none());
    f.write(" foo");
    f.write_complete();
    f.queue.run_until_idle();
    assert!(f.clone_target().is_none());
    // The C++ test does not reset the tee before its destruction, whatever the
    // parameter is.
    f.reset_tee_force();
    f.expect_dtor_state(State::SizeExceeded);
    assert_eq!(f.clone_failed_histogram_count(), 2);
    assert_eq!(f.samples(CLONE_FAILED_LOADING_HISTOGRAM), vec![2]);
    assert_eq!(
        f.samples(CLONE_FAILED_SIZE_EXCEEDED_HISTOGRAM),
        vec![4, 5, 6]
    );
}

fn loaded_then_first_target_added(release_early: bool) {
    let mut f = Fixture::new();
    f.write_all(&["Bo", "dy"]);
    f.write_complete();
    f.queue.run_until_idle();
    // After the source is complete and within the buffer limit, any number of
    // targets can be added.
    let target1 = f.clone_target();
    let target2 = f.clone_target();
    f.reset_tee(release_early);
    assert_eq!(f.read(&target1, 32), "Body");
    assert_eq!(f.read(&target2, 32), "Body");
    f.reset_tee_force();
    f.expect_dtor_state(State::Loaded);
    assert_eq!(f.clone_failed_histogram_count(), 0);
}

fn first_target_added_then_exceed_limit(release_early: bool) {
    let mut f = Fixture::new();
    f.write_all(&["Bo", "dy"]);
    let target1 = f.clone_target();
    assert!(f.clone_target().is_none());
    f.write_all(&[" exceeds", " ", "limit"]);
    assert!(f.clone_target().is_none());
    f.write_complete();
    f.queue.run_until_idle();
    // Even after the source is complete, no target can be added because the
    // buffer is already discarded due to size limit.
    assert!(f.clone_target().is_none());
    f.reset_tee(release_early);
    assert_eq!(f.read(&target1, 32), "Body exceeds limit");
    f.reset_tee_force();
    f.expect_dtor_state(State::SizeExceeded);
    assert_eq!(f.clone_failed_histogram_count(), 2);
    assert_eq!(f.samples(CLONE_FAILED_LOADING_HISTOGRAM), vec![2]);
    assert_eq!(f.samples(CLONE_FAILED_SIZE_EXCEEDED_HISTOGRAM), vec![3, 4]);
}

fn exceed_limit_then_first_target_added(release_early: bool) {
    let mut f = Fixture::new();
    f.write_all(&["Bo", "dy", " exceeds", " ", "limit"]);
    let target1 = f.clone_target();
    assert!(f.clone_target().is_none());
    f.write_complete();
    f.queue.run_until_idle();
    // Even after the source is complete, no target can be added because the
    // buffer is already discarded due to size limit.
    assert!(f.clone_target().is_none());
    f.reset_tee(release_early);
    assert_eq!(f.read(&target1, 32), "Body exceeds limit");
    f.reset_tee_force();
    f.expect_dtor_state(State::SizeExceeded);
    assert_eq!(f.clone_failed_histogram_count(), 1);
    assert_eq!(f.samples(CLONE_FAILED_SIZE_EXCEEDED_HISTOGRAM), vec![2, 3]);
}

#[test]
fn first_target_added_then_loaded_false() {
    first_target_added_then_loaded(false);
}

#[test]
fn first_target_added_then_loaded_true() {
    first_target_added_then_loaded(true);
}

#[test]
fn first_target_added_and_removed_false() {
    first_target_added_and_removed(false);
}

#[test]
fn first_target_added_and_removed_true() {
    first_target_added_and_removed(true);
}

#[test]
fn loaded_then_first_target_added_false() {
    loaded_then_first_target_added(false);
}

#[test]
fn loaded_then_first_target_added_true() {
    loaded_then_first_target_added(true);
}

#[test]
fn first_target_added_then_exceed_limit_false() {
    first_target_added_then_exceed_limit(false);
}

#[test]
fn first_target_added_then_exceed_limit_true() {
    first_target_added_then_exceed_limit(true);
}

#[test]
fn exceed_limit_then_first_target_added_false() {
    exceed_limit_then_first_target_added(false);
}

#[test]
fn exceed_limit_then_first_target_added_true() {
    exceed_limit_then_first_target_added(true);
}

#[test]
fn exceed_limit_large_data_false() {
    exceed_limit_large_data(false);
}

#[test]
fn exceed_limit_large_data_true() {
    exceed_limit_large_data(true);
}

#[test]
fn exceed_limit_and_loaded_then_first_target_added_false() {
    exceed_limit_and_loaded_then_first_target_added(false);
}

#[test]
fn exceed_limit_and_loaded_then_first_target_added_true() {
    exceed_limit_and_loaded_then_first_target_added(true);
}
