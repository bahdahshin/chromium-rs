// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/services/resource_broker/body_pump_unittest.cc`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use crypto_s1::hash::sha256;
use crypto_s1::reference::ReferencePrimitives;
use net_base_s2::net_error_list::{ERR_ABORTED, OK};

use crate::body_pump::{BodyPump, BodyPumpResult, ThreadCpuClock};
use crate::mojo_pipe::{
    ArmingPolicy, ConsumerHandle, MojoResult, ProducerHandle, Signal, SignalsState, SimpleWatcher,
};
use crate::mojo_pipe_fake::{create_data_pipe, FakeConsumer, FakeProducer};

/// `base::test::RunUntil`: runs the queue until `condition` holds. Returns false
/// if nothing is left to run first.
fn run_until(queue: &TaskQueue, condition: impl Fn() -> bool) -> bool {
    for _ in 0..1_000_000 {
        queue.run_until_idle();
        if condition() {
            return true;
        }
        if queue.pending_count() == 0 {
            return false;
        }
    }
    false
}

/// Reads everything written to a consumer handle, on the current queue.
/// `Drainer` in the C++ test, with `mojo::DataPipeDrainer`.
struct Drainer {
    state: Rc<DrainerState>,
    watcher: SimpleWatcher,
}

struct DrainerState {
    consumer: Rc<dyn ConsumerHandle>,
    data: RefCell<Vec<u8>>,
    complete: Cell<bool>,
}

impl Drainer {
    fn new(consumer: FakeConsumer) -> Self {
        let state = Rc::new(DrainerState {
            consumer: Rc::new(consumer),
            data: RefCell::new(Vec::new()),
            complete: Cell::new(false),
        });
        let mut watcher = SimpleWatcher::new(ArmingPolicy::Automatic);
        let weak = Rc::downgrade(&state);
        watcher.watch(
            state.consumer.clone(),
            Signal::Readable,
            move |result, _state: SignalsState| {
                let Some(state) = weak.upgrade() else {
                    return;
                };
                loop {
                    match state.consumer.begin_read_data() {
                        Ok(bytes) => {
                            state.data.borrow_mut().extend_from_slice(&bytes);
                            state.consumer.end_read_data(bytes.len());
                        }
                        Err(MojoResult::ShouldWait) => break,
                        Err(_) => {
                            state.complete.set(true);
                            break;
                        }
                    }
                }
                if result == MojoResult::FailedPrecondition {
                    state.complete.set(true);
                }
            },
        );
        Self { state, watcher }
    }

    fn data(&self) -> Vec<u8> {
        self.state.data.borrow().clone()
    }

    fn complete(&self) -> bool {
        self.state.complete.get()
    }
}

impl Drop for Drainer {
    fn drop(&mut self) {
        self.watcher.cancel();
    }
}

/// Writes all of its data to a producer as room becomes available, then closes
/// the producer. `WriteUpstreamAndClose` in the C++ test, with
/// `mojo::DataPipeProducer`.
/// Keeps the writer alive: the pipe is closed when it is dropped.
struct AsyncWriter {
    _state: Rc<WriterState>,
}

struct WriterState {
    producer: RefCell<Option<Rc<dyn ProducerHandle>>>,
    watcher: RefCell<Option<SimpleWatcher>>,
    data: Vec<u8>,
    written: Cell<usize>,
    done: Cell<bool>,
}

impl AsyncWriter {
    fn new(producer: FakeProducer, data: &[u8]) -> Self {
        let state = Rc::new(WriterState {
            producer: RefCell::new(Some(Rc::new(producer))),
            watcher: RefCell::new(None),
            data: data.to_vec(),
            written: Cell::new(0),
            done: Cell::new(false),
        });
        let mut watcher = SimpleWatcher::new(ArmingPolicy::Automatic);
        let producer = state.producer.borrow().clone();
        if let Some(producer) = producer {
            let weak = Rc::downgrade(&state);
            watcher.watch(producer, Signal::Writable, move |result, _| {
                if let Some(state) = weak.upgrade() {
                    write_some(&state, result);
                }
            });
        }
        *state.watcher.borrow_mut() = Some(watcher);
        Self { _state: state }
    }
}

fn write_some(state: &Rc<WriterState>, result: MojoResult) {
    if result != MojoResult::Ok {
        finish_writer(state);
        return;
    }
    let producer = state.producer.borrow().clone();
    let Some(producer) = producer else {
        return;
    };
    loop {
        let written = state.written.get();
        if written == state.data.len() {
            finish_writer(state);
            return;
        }
        let Ok(room) = producer.begin_write_data() else {
            return;
        };
        let count = room.min(state.data.len() - written);
        let Some(chunk) = state.data.get(written..written + count) else {
            return;
        };
        if producer.end_write_data(chunk) != MojoResult::Ok {
            finish_writer(state);
            return;
        }
        state.written.set(written + count);
    }
}

fn finish_writer(state: &Rc<WriterState>) {
    // Dropping the watcher cancels it, which releases its hold on the producer.
    // The watcher is taken out of the cell first, since the callback may be the
    // one that is running.
    let watcher = state.watcher.borrow_mut().take();
    drop(watcher);
    let producer = state.producer.borrow_mut().take();
    drop(producer);
    state.done.set(true);
}

/// A thread CPU clock that advances by one millisecond on each reading, so the
/// pump sees CPU time pass whenever it samples the clock. Clones share the
/// reading.
#[derive(Clone, Default)]
struct AdvancingCpuClock(Rc<Cell<i64>>);

impl ThreadCpuClock for AdvancingCpuClock {
    fn now(&self) -> Option<TimeDelta> {
        let next = self.0.get() + 1_000;
        self.0.set(next);
        Some(TimeDelta::from_micros(next))
    }
}

struct BodyPumpTest {
    queue: TaskQueue,
    cpu_clock: AdvancingCpuClock,
    upstream_producer: Option<FakeProducer>,
    upstream_writer: Option<AsyncWriter>,
    upstream_consumer: Option<FakeConsumer>,
    downstream_producer: Option<FakeProducer>,
    downstream_consumer: Option<FakeConsumer>,
    pump: Option<BodyPump>,
    result: Rc<RefCell<Option<BodyPumpResult>>>,
    completed: Rc<Cell<bool>>,
}

impl BodyPumpTest {
    fn new() -> Self {
        Self {
            queue: TaskQueue::default(),
            cpu_clock: AdvancingCpuClock::default(),
            upstream_producer: None,
            upstream_writer: None,
            upstream_consumer: None,
            downstream_producer: None,
            downstream_consumer: None,
            pump: None,
            result: Rc::new(RefCell::new(None)),
            completed: Rc::new(Cell::new(false)),
        }
    }

    fn create_pipes(&mut self, capacity: usize) {
        self.create_pipes_with(capacity, capacity);
    }

    fn create_pipes_with(&mut self, upstream_capacity: usize, downstream_capacity: usize) {
        let (producer, consumer) = create_data_pipe(&self.queue, upstream_capacity);
        self.upstream_producer = Some(producer);
        self.upstream_consumer = Some(consumer);
        let (producer, consumer) = create_data_pipe(&self.queue, downstream_capacity);
        self.downstream_producer = Some(producer);
        self.downstream_consumer = Some(consumer);
    }

    /// Creates and starts a pump between the upstream consumer and the
    /// downstream producer. The result is stored in `result` on completion.
    fn start_pump(&mut self) {
        let pump = self.make_pump(self.completion_callback());
        self.pump = Some(pump);
        if let Some(pump) = &self.pump {
            pump.start();
        }
    }

    fn completion_callback(&self) -> Box<dyn FnOnce(&BodyPumpResult)> {
        let result = self.result.clone();
        let completed = self.completed.clone();
        Box::new(move |r: &BodyPumpResult| {
            *result.borrow_mut() = Some(r.clone());
            completed.set(true);
        })
    }

    fn make_pump(&mut self, callback: Box<dyn FnOnce(&BodyPumpResult)>) -> BodyPump {
        let consumer = self.upstream_consumer.take().expect("upstream consumer");
        let producer = self
            .downstream_producer
            .take()
            .expect("downstream producer");
        BodyPump::new_with_cpu_clock(
            Box::new(consumer),
            Box::new(producer),
            callback,
            &ReferencePrimitives,
            Box::new(self.cpu_clock.clone()),
        )
    }

    fn wait_for_completion(&self) {
        assert!(run_until(&self.queue, || self.completed.get()));
    }

    /// Writes all of `data` to the upstream pipe and closes it, so the pump sees
    /// the body followed by end of stream. Writing is asynchronous so that a body
    /// larger than the pipes can be drained by the pump while it is written.
    fn write_upstream_and_close(&mut self, data: &[u8]) {
        let producer = self.upstream_producer.take().expect("upstream producer");
        self.upstream_writer = Some(AsyncWriter::new(producer, data));
    }

    fn result(&self) -> Option<BodyPumpResult> {
        self.result.borrow().clone()
    }
}

fn zeros_vec(len: usize, byte: u8) -> Vec<u8> {
    vec![byte; len]
}

#[test]
fn copies_and_hashes_body() {
    let mut t = BodyPumpTest::new();
    let body = b"Hello World! This is a body pump test.".to_vec();
    t.create_pipes(1024);
    t.start_pump();

    t.write_upstream_and_close(&body);
    t.wait_for_completion();

    let result = t.result().expect("result");
    assert_eq!(result.net_error, OK);
    assert_eq!(result.body_size, body.len() as u64);
    assert_eq!(result.body_hash, sha256(&ReferencePrimitives, &body));

    let drainer = Drainer::new(t.downstream_consumer.take().expect("downstream consumer"));
    assert!(run_until(&t.queue, || drainer.complete()));
    assert_eq!(drainer.data(), body);
}

#[test]
fn empty_body() {
    let mut t = BodyPumpTest::new();
    t.create_pipes(1024);
    t.start_pump();

    t.upstream_producer = None;
    t.wait_for_completion();

    let result = t.result().expect("result");
    assert_eq!(result.net_error, OK);
    assert_eq!(result.body_size, 0);
    assert_eq!(result.body_hash, sha256(&ReferencePrimitives, b""));
    // The pump never samples the clock, since no byte was copied.
    assert_eq!(result.pump_cpu_time, TimeDelta::ZERO);
}

/// A body larger than both pipes forces the pump to wait for the reader
/// repeatedly. The copy must still be complete and in order.
#[test]
fn body_larger_than_pipes() {
    let mut body = Vec::new();
    for _ in 0..20000 {
        body.extend_from_slice(b"0123456789");
    }
    let mut t = BodyPumpTest::new();
    t.create_pipes(4096);
    t.start_pump();
    let drainer = Drainer::new(t.downstream_consumer.take().expect("downstream consumer"));

    t.write_upstream_and_close(&body);
    t.wait_for_completion();
    assert!(run_until(&t.queue, || drainer.complete()));

    let result = t.result().expect("result");
    assert_eq!(result.net_error, OK);
    assert_eq!(result.body_size, body.len() as u64);
    assert_eq!(result.body_hash, sha256(&ReferencePrimitives, &body));
    assert!(result.duration > chromium_base::time::TimeDelta::ZERO);
    assert!(result.pump_cpu_time >= chromium_base::time::TimeDelta::ZERO);
    // The clock advances while the pump copies, so the CPU time is positive.
    assert!(result.pump_cpu_time > chromium_base::time::TimeDelta::ZERO);
    assert_eq!(drainer.data(), body);
}

#[test]
fn downstream_closed_reports_abort() {
    let mut t = BodyPumpTest::new();
    t.create_pipes(1024);
    t.start_pump();

    t.downstream_consumer = None;
    t.wait_for_completion();

    let result = t.result().expect("result");
    assert_eq!(result.net_error, ERR_ABORTED);
}

/// With more upstream data than the downstream pipe can hold and nobody reading
/// it, `start()` fills the downstream pipe and then blocks waiting for room.
/// Closing the reader at that point must abort the pump.
#[test]
fn downstream_closed_while_blocked_on_write() {
    let body = zeros_vec(4096, b'x');
    t_pipes_with_upstream_data(&body, 4096, 1024, |t| {
        assert!(t.result().is_none());

        t.downstream_consumer = None;
        t.wait_for_completion();

        let result = t.result().expect("result");
        assert_eq!(result.net_error, ERR_ABORTED);
        assert_eq!(result.body_size, 1024);
        // The hash covers exactly the delivered prefix.
        assert_eq!(
            result.body_hash,
            sha256(&ReferencePrimitives, &body[..1024])
        );
    });
}

/// Creates the pipes, writes `body` to the upstream pipe, starts the pump and
/// runs `check` with the test.
fn t_pipes_with_upstream_data(
    body: &[u8],
    upstream_capacity: usize,
    downstream_capacity: usize,
    check: impl FnOnce(&mut BodyPumpTest),
) {
    let mut t = BodyPumpTest::new();
    t.create_pipes_with(upstream_capacity, downstream_capacity);
    assert_eq!(
        t.upstream_producer
            .as_ref()
            .expect("upstream producer")
            .write_all_data(body),
        MojoResult::Ok
    );
    t.start_pump();
    check(&mut t);
}

/// If the upstream producer finishes and closes while the pump is blocked on a
/// full downstream pipe, draining the downstream pipe must resume the pump and
/// deliver the rest of the body cleanly.
#[test]
fn upstream_closed_while_blocked_on_write() {
    let body = zeros_vec(4096, b'z');
    t_pipes_with_upstream_data(&body, 4096, 1024, |t| {
        assert!(t.result().is_none());

        t.upstream_producer = None;
        assert!(t.result().is_none());

        let drainer = Drainer::new(t.downstream_consumer.take().expect("downstream consumer"));
        t.wait_for_completion();
        assert!(run_until(&t.queue, || drainer.complete()));

        let result = t.result().expect("result");
        assert_eq!(result.net_error, OK);
        assert_eq!(result.body_size, body.len() as u64);
        assert_eq!(result.body_hash, sha256(&ReferencePrimitives, &body));
        assert_eq!(drainer.data(), body);
    });
}

/// Destroying a pump mid-transfer closes its pipes without running the
/// completion callback.
#[test]
fn destroyed_mid_transfer_does_not_run_callback() {
    let mut t = BodyPumpTest::new();
    t.create_pipes(1024);
    t.start_pump();

    t.pump = None;
    let drainer = Drainer::new(t.downstream_consumer.take().expect("downstream consumer"));
    assert!(run_until(&t.queue, || drainer.complete()));

    assert!(drainer.data().is_empty());
    assert!(t.result().is_none());
}

/// The completion callback is allowed to destroy the pump.
#[test]
fn can_be_destroyed_from_completion_callback() {
    let mut t = BodyPumpTest::new();
    t.create_pipes(1024);
    let pump_cell: Rc<RefCell<Option<Rc<BodyPump>>>> = Rc::new(RefCell::new(None));
    let ran = Rc::new(Cell::new(false));
    let callback_cell = pump_cell.clone();
    let callback_ran = ran.clone();
    let pump = Rc::new(t.make_pump(Box::new(move |_result: &BodyPumpResult| {
        // Dropping the pump from its own callback is allowed.
        let pump = callback_cell.borrow_mut().take();
        drop(pump);
        callback_ran.set(true);
    })));
    *pump_cell.borrow_mut() = Some(pump.clone());
    pump.start();
    drop(pump);

    t.write_upstream_and_close(b"abc");
    assert!(run_until(&t.queue, || ran.get()));
    assert!(pump_cell.borrow().is_none());
}

/// When more than `MAX_BYTES_PER_TURN` is immediately buffered, `start()` yields
/// after one turn's budget and finishes on subsequent tasks. The body uses a
/// repeating pattern so a misaligned slice at a turn boundary would show up in
/// the downstream byte comparison.
#[test]
fn yields_after_max_bytes_per_turn() {
    let mut body = Vec::new();
    while body.len() < BodyPump::MAX_BYTES_PER_TURN * 2 {
        body.extend_from_slice(b"0123456789");
    }
    let mut t = BodyPumpTest::new();
    t.create_pipes(body.len());
    assert_eq!(
        t.upstream_producer
            .as_ref()
            .expect("upstream producer")
            .write_all_data(&body),
        MojoResult::Ok
    );
    t.upstream_producer = None;

    t.start_pump();
    assert!(t.result().is_none());

    let drainer = Drainer::new(t.downstream_consumer.take().expect("downstream consumer"));
    t.wait_for_completion();
    assert!(run_until(&t.queue, || drainer.complete()));

    let result = t.result().expect("result");
    assert_eq!(result.net_error, OK);
    assert_eq!(result.body_size, body.len() as u64);
    assert_eq!(result.body_hash, sha256(&ReferencePrimitives, &body));
    assert_eq!(drainer.data(), body);
}

/// After a turn that copies the whole body and parks on the readable watcher
/// (upstream still open), the renderer closes its end and then the network
/// service closes its end before the broker sequence runs either notification.
/// The peer-closed notification runs first, and the pump must still report
/// `net::OK` because every upstream byte was already committed downstream.
#[test]
fn downstream_closed_after_turn_boundary_eof() {
    let body = zeros_vec(BodyPump::MAX_BYTES_PER_TURN, b'w');
    t_pipes_with_upstream_data(&body, body.len(), body.len(), |t| {
        // Copies exactly one turn's budget and arms the readable watcher. Nothing
        // is posted yet because the upstream producer is still open.
        assert!(t.result().is_none());

        t.downstream_consumer = None;
        t.upstream_producer = None;
        t.wait_for_completion();

        let result = t.result().expect("result");
        assert_eq!(result.net_error, OK);
        assert_eq!(result.body_size, body.len() as u64);
        assert_eq!(result.body_hash, sha256(&ReferencePrimitives, &body));
    });
}
