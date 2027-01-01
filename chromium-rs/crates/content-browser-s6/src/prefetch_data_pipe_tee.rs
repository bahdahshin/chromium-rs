// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of content/browser/preloading/prefetch/prefetch_data_pipe_tee.h and
//! prefetch_data_pipe_tee.cc.
//!
//! `PrefetchDataPipeTee` copies the data of a source pipe into cloned pipes.
//! The mojo pieces are traits: `SourcePipe` is the source data pipe with its
//! watcher, `TargetPipe` is a cloned pipe's producer with its asynchronous
//! `DataPipeProducer::Write` and its peer-closed watcher, and `PipeFactory`
//! creates the pipes that `clone_pipe` returns. Asynchronous completions run as
//! tasks of a `TaskQueue`, as the mojo watchers and writes do in C++.
//!
//! Tracing (`TRACE_EVENT` and the `perfetto::Flow`) is not ported.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;

/// The histogram of the state when the tee is destroyed.
pub const DTOR_STATE_HISTOGRAM: &str = "Preloading.Prefetch.PrefetchDataPipeTeeDtorState";
/// The histogram of the clone count when a clone fails while loading.
pub const CLONE_FAILED_LOADING_HISTOGRAM: &str =
    "Preloading.Prefetch.PrefetchDataPipeTeeCloneFailed.Loading";
/// The histogram of the clone count when a clone fails after the size limit.
pub const CLONE_FAILED_SIZE_EXCEEDED_HISTOGRAM: &str =
    "Preloading.Prefetch.PrefetchDataPipeTeeCloneFailed.SizeExceeded";

/// Records histogram samples, as `UmaHistogram*` does.
pub trait HistogramSink {
    /// Records `sample` for the histogram `name`.
    fn record(&self, name: &str, sample: i64);
}

impl HistogramSink for chromium_base::metrics::Histograms {
    fn record(&self, name: &str, sample: i64) {
        chromium_base::metrics::Histograms::record(self, name, sample);
    }
}

/// The result of `BeginReadData` on the source pipe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BeginRead {
    /// The data that can be read now. It stays until `end_read`.
    Data(Vec<u8>),
    /// No data yet, and the peer is still open.
    ShouldWait,
    /// No data is left, and the peer is closed.
    FailedPrecondition,
}

/// The source data pipe, with the watcher that `PrefetchDataPipeTee` uses.
pub trait SourcePipe {
    /// `BeginReadData`.
    fn begin_read(&mut self) -> BeginRead;

    /// `EndReadData(num_bytes)`: the first `num_bytes` of the data are consumed.
    fn end_read(&mut self, num_bytes: usize);

    /// `source_watcher_.Watch(...)`: `on_readable` runs as a task when the pipe is
    /// readable or its peer has closed, once the watcher is armed.
    fn watch_readable(&mut self, on_readable: Rc<dyn Fn()>);

    /// `source_watcher_.ArmOrNotify()`.
    fn arm_or_notify(&mut self);
}

/// The producer of a cloned pipe, with the watcher on its peer that
/// `PrefetchDataPipeTee` uses for `target_`.
pub trait TargetPipe {
    /// `DataPipeProducer::Write` of a copy of `data`. `done` gets whether the
    /// write succeeded (`MOJO_RESULT_OK`), as a task once the write is complete.
    fn write(&self, data: Vec<u8>, done: Box<dyn FnOnce(bool)>);

    /// `target_watcher_.Watch(...)` on the peer-closed signal: `on_closed` runs
    /// as a task once the peer has closed.
    fn watch_peer_closed(&self, on_closed: Rc<dyn Fn()>);

    /// `target_watcher_.Cancel()`.
    fn cancel_watch(&self);
}

/// Creates the pipes that `clone_pipe` returns. `Consumer` is the handle that
/// the caller gets (`mojo::ScopedDataPipeConsumerHandle`).
pub trait PipeFactory: 'static {
    /// The consumer handle of a cloned pipe.
    type Consumer;

    /// `CreateDataPipeForServingData`: the producer and the consumer, or `None`
    /// when creating the pipe fails.
    fn create_pipe(&self) -> Option<(Rc<dyn TargetPipe>, Self::Consumer)>;
}

/// `PrefetchDataPipeTee::State`. The values are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Reading data from the source, and adding it to `buffer`.
    Loading = 0,
    /// The size exceeded the limit and there is no target. Reading is blocked.
    SizeExceededNoTarget = 1,
    /// The size exceeded the limit. Data is streamed to the target.
    SizeExceeded = 2,
    /// The whole source is read and kept in `buffer`.
    Loaded = 3,
}

/// `ProducerPair`: a target, and the tee that keeps itself alive while the
/// target is active. `None` is the empty pair.
type ProducerPair<F> = Option<(Rc<dyn TargetPipe>, Rc<RefCell<Inner<F>>>)>;

/// The state of one tee.
struct Inner<F: PipeFactory> {
    self_weak: Weak<RefCell<Inner<F>>>,
    histograms: Rc<dyn HistogramSink>,
    factory: F,
    state: State,
    /// Number of clones waiting for `on_data_written`.
    pending_writes: u32,
    source: Box<dyn SourcePipe>,
    buffer: Vec<u8>,
    buffer_limit: usize,
    /// `target_`: the cloned pipe while the state is `Loading` or `SizeExceeded`.
    target: ProducerPair<F>,
    /// How many times `clone_pipe` is called.
    count_clone_called: i64,
}

impl<F: PipeFactory> Drop for Inner<F> {
    fn drop(&mut self) {
        assert!(self.target.is_none(), "CHECK(!target_.first)");
        self.histograms
            .record(DTOR_STATE_HISTOGRAM, self.state as i64);
    }
}

/// Returns the value, or panics: the C++ `CHECK` of a pointer.
fn required<T>(value: Option<T>, what: &str) -> T {
    match value {
        Some(value) => value,
        None => panic!("CHECK failed: {what}"),
    }
}

/// `OnReadable`, run as a task of the source watcher.
fn on_readable<F: PipeFactory>(owner: Weak<RefCell<Inner<F>>>) {
    let Some(strong) = owner.upgrade() else {
        return;
    };
    strong.borrow_mut().on_readable_step();
}

/// `OnWriteDataPipeClosed`, run as a task of the target watcher.
fn on_write_data_pipe_closed<F: PipeFactory>(owner: Weak<RefCell<Inner<F>>>) {
    let Some(strong) = owner.upgrade() else {
        return;
    };
    let old = {
        let mut inner = strong.borrow_mut();
        assert!(inner.target.is_some(), "CHECK(target_.first)");
        inner.reset_target(None)
    };
    // The old target is dropped here, outside the borrow.
    drop(old);
}

impl<F: PipeFactory> Inner<F> {
    /// `OnReadable`'s body.
    fn on_readable_step(&mut self) {
        if self.pending_writes > 0 {
            // Reading is blocked while a write to a target is ongoing.
            return;
        }
        match self.state {
            State::Loading | State::SizeExceeded => {}
            // Reading is blocked until a first target is added, because the
            // buffer has no room for the data.
            State::SizeExceededNoTarget => return,
            // No further read is needed.
            State::Loaded => return,
        }
        let read_data = match self.source.begin_read() {
            BeginRead::Data(data) => data,
            BeginRead::ShouldWait => return,
            BeginRead::FailedPrecondition => {
                match self.state {
                    State::Loading => {
                        self.state = State::Loaded;
                        // Closes the producer, if any.
                        let old = self.reset_target(None);
                        drop(old);
                    }
                    State::SizeExceeded => {
                        // Closes the producer, if any.
                        let old = self.reset_target(None);
                        drop(old);
                    }
                    State::SizeExceededNoTarget | State::Loaded => {
                        panic!("NOTREACHED in OnReadable");
                    }
                }
                return;
            }
        };
        let mut read_len = read_data.len();
        let mut state = self.state;
        if state == State::Loading {
            assert!(
                self.buffer.len() <= self.buffer_limit,
                "CHECK_LE(buffer_.size())"
            );
            if self.buffer.len() + read_data.len() <= self.buffer_limit {
                self.buffer.extend_from_slice(&read_data);
                if self.target.is_some() {
                    let tail = self.buffer[self.buffer.len() - read_data.len()..].to_vec();
                    let old = self.reset_target(None);
                    self.write_data(old, tail);
                }
                self.source.end_read(read_len);
                self.source.arm_or_notify();
                return;
            }
            // Without a target, reading stops and the buffer keeps the whole data
            // read so far, until the first target is added.
            if self.target.is_none() {
                read_len = self.buffer_limit - self.buffer.len();
                self.buffer.extend_from_slice(&read_data[..read_len]);
                self.state = State::SizeExceededNoTarget;
                self.source.end_read(read_len);
                self.source.arm_or_notify();
                return;
            }
            // With a target, the buffer was written to it, so it is cleared. The
            // current data is written below.
            self.buffer.clear();
            self.state = State::SizeExceeded;
            state = State::SizeExceeded;
        }
        match state {
            State::SizeExceeded => {
                assert!(self.buffer.is_empty(), "CHECK(buffer_.empty())");
                if self.target.is_some() {
                    self.buffer.extend_from_slice(&read_data[..read_len]);
                    let data = self.buffer.clone();
                    let old = self.reset_target(None);
                    self.write_data(old, data);
                }
                // With no target left, the data is discarded, because no target
                // can be added anymore.
            }
            State::Loading | State::SizeExceededNoTarget | State::Loaded => {
                panic!("NOTREACHED in OnReadable");
            }
        }
        self.source.end_read(read_len);
        self.source.arm_or_notify();
    }

    /// `ResetTarget`: sets a new target, and returns the old one.
    fn reset_target(&mut self, target: ProducerPair<F>) -> ProducerPair<F> {
        let old_target = std::mem::replace(&mut self.target, target);
        // `target_watcher_` is one watcher: cancel it for the old target.
        if let Some((producer, _)) = old_target.as_ref() {
            producer.cancel_watch();
        }
        if let Some((producer, _)) = self.target.as_ref() {
            // Detects a disconnection while no write to the target is ongoing.
            // A disconnection during a write is handled by `on_data_written`.
            let owner = self.self_weak.clone();
            producer.watch_peer_closed(Rc::new(move || on_write_data_pipe_closed(owner.clone())));
        }
        old_target
    }

    /// `WriteData`: writes `data` to `target`. Reading from the source is blocked
    /// until the write completes.
    fn write_data(&mut self, target: ProducerPair<F>, data: Vec<u8>) {
        let (producer, owner) = required(target, "the target is set to write to");
        assert!(
            std::ptr::eq(Rc::as_ptr(&owner), self.self_weak.as_ptr()),
            "CHECK_EQ(target.second.get(), this)"
        );
        self.pending_writes += 1;
        let pair: ProducerPair<F> = Some((Rc::clone(&producer), owner));
        producer.write(
            data,
            Box::new(move |succeeded| on_data_written(pair, succeeded)),
        );
    }
}

/// `OnDataWritten`, run when a write to a target completes.
fn on_data_written<F: PipeFactory>(target: ProducerPair<F>, succeeded: bool) {
    let owner = match target.as_ref() {
        Some((_, owner)) => Rc::clone(owner),
        None => panic!("CHECK: the write has a target"),
    };
    let dropped = owner.borrow_mut().on_data_written_step(target, succeeded);
    drop(dropped);
}

impl<F: PipeFactory> Inner<F> {
    /// The body of `OnDataWritten`. Returns the pair that the caller drops
    /// after the borrow ends.
    fn on_data_written_step(
        &mut self,
        target: ProducerPair<F>,
        succeeded: bool,
    ) -> ProducerPair<F> {
        assert!(self.pending_writes > 0, "CHECK_GT(pending_writes_, 0)");
        self.pending_writes -= 1;
        match self.state {
            State::Loaded => {
                // All data (`buffer`) was written to the target, which is now
                // destructed.
                target
            }
            State::SizeExceeded | State::Loading => {
                if self.state == State::SizeExceeded {
                    // The data was streamed and is cleared after it was written.
                    self.buffer.clear();
                }
                // The target is set again after a successful write. After a
                // failure it is destructed. It is returned, so that the caller
                // drops it after the borrow of the tee has ended, since its
                // drop may call into the pipe.
                let dropped = if succeeded {
                    self.reset_target(target)
                } else {
                    target
                };
                if self.pending_writes == 0 {
                    self.source.arm_or_notify();
                }
                dropped
            }
            State::SizeExceededNoTarget => panic!("NOTREACHED in OnDataWritten"),
        }
    }
}

/// `PrefetchDataPipeTee`. The handle keeps the tee alive only while it is held;
/// a cloned pipe that is still being written keeps it alive too.
pub struct PrefetchDataPipeTee<F: PipeFactory> {
    inner: Rc<RefCell<Inner<F>>>,
}

impl<F: PipeFactory + 'static> PrefetchDataPipeTee<F> {
    /// Starts copying `source`. `buffer_limit` is the most data kept in memory.
    /// The source watcher is armed here, so the copy starts as tasks of
    /// `task_queue` run.
    pub fn new(
        mut source: Box<dyn SourcePipe>,
        buffer_limit: usize,
        factory: F,
        task_queue: TaskQueue,
        histograms: Rc<dyn HistogramSink>,
    ) -> Self {
        let watch_queue = task_queue.clone();
        let inner = Rc::new_cyclic(|weak: &Weak<RefCell<Inner<F>>>| {
            let owner = weak.clone();
            let queue = watch_queue;
            let on_readable_callback: Rc<dyn Fn()> = Rc::new(move || {
                let owner = owner.clone();
                let _ = queue.post(move || on_readable(owner));
            });
            source.watch_readable(on_readable_callback);
            RefCell::new(Inner {
                self_weak: weak.clone(),
                histograms,
                factory,
                state: State::Loading,
                pending_writes: 0,
                source,
                buffer: Vec::new(),
                buffer_limit,
                target: None,
                count_clone_called: 0,
            })
        });
        inner.borrow_mut().source.arm_or_notify();
        Self { inner }
    }

    /// `Clone()`: returns a cloned pipe's consumer, or `None` when it fails.
    pub fn clone_pipe(&self) -> Option<F::Consumer> {
        let owner = Rc::clone(&self.inner);
        let mut inner = owner.borrow_mut();
        inner.count_clone_called += 1;
        match inner.state {
            State::Loading => {
                if inner.target.is_some() || inner.pending_writes > 0 {
                    let count = inner.count_clone_called;
                    inner
                        .histograms
                        .record(CLONE_FAILED_LOADING_HISTOGRAM, count);
                    return None;
                }
            }
            State::SizeExceededNoTarget => {
                assert!(inner.target.is_none(), "CHECK(!target_.first)");
                assert_eq!(inner.pending_writes, 0, "CHECK_EQ(pending_writes_, 0)");
                inner.state = State::SizeExceeded;
            }
            State::SizeExceeded => {
                let count = inner.count_clone_called;
                inner
                    .histograms
                    .record(CLONE_FAILED_SIZE_EXCEEDED_HISTOGRAM, count);
                return None;
            }
            State::Loaded => {}
        }
        let (producer, consumer) = inner.factory.create_pipe()?;
        // Sends `buffer` (the whole data read so far) to the new target.
        let buffer = inner.buffer.clone();
        let target: ProducerPair<F> = Some((producer, Rc::clone(&owner)));
        inner.write_data(target, buffer);
        Some(consumer)
    }
}

#[cfg(test)]
mod tests;
