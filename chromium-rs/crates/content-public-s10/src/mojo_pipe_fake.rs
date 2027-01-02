// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A data pipe that runs on one `TaskQueue`, for the tests of this crate. A
//! notification of a watch is a task of that queue, as in the mojo runtime.
//! Dropping an end closes it.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::task::TaskQueue;

use crate::mojo_pipe::{
    ArmId, ConsumerHandle, Handle, MojoResult, ProducerHandle, Signal, SignalsState,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Consumer,
    Producer,
}

type Notify = Box<dyn FnOnce(MojoResult, SignalsState)>;

struct Arm {
    id: ArmId,
    side: Side,
    signal: Signal,
    notify: Notify,
}

struct State {
    buffer: VecDeque<u8>,
    capacity: usize,
    consumer_open: bool,
    producer_open: bool,
    arms: Vec<Arm>,
    next_arm: u64,
}

/// One data pipe. Shared by its two ends.
pub struct FakePipe {
    state: RefCell<State>,
    queue: TaskQueue,
}

/// `mojo::CreateDataPipe(capacity, ...)`: returns the producer and the consumer.
pub fn create_data_pipe(queue: &TaskQueue, capacity: usize) -> (FakeProducer, FakeConsumer) {
    let pipe = Rc::new(FakePipe {
        state: RefCell::new(State {
            buffer: VecDeque::new(),
            capacity,
            consumer_open: true,
            producer_open: true,
            arms: Vec::new(),
            next_arm: 1,
        }),
        queue: queue.clone(),
    });
    (FakeProducer { pipe: pipe.clone() }, FakeConsumer { pipe })
}

/// The result that `signal` of `side` has now, if it is settled.
fn evaluate(state: &State, side: Side, signal: Signal) -> Option<MojoResult> {
    let free = state.capacity - state.buffer.len();
    match (side, signal) {
        (Side::Consumer, Signal::Readable) => {
            if !state.buffer.is_empty() {
                Some(MojoResult::Ok)
            } else if !state.producer_open {
                Some(MojoResult::FailedPrecondition)
            } else {
                None
            }
        }
        (Side::Consumer, Signal::PeerClosed) => (!state.producer_open).then_some(MojoResult::Ok),
        (Side::Producer, Signal::Writable) => {
            if !state.consumer_open {
                Some(MojoResult::FailedPrecondition)
            } else if free > 0 {
                Some(MojoResult::Ok)
            } else {
                None
            }
        }
        (Side::Producer, Signal::PeerClosed) => (!state.consumer_open).then_some(MojoResult::Ok),
        // A consumer cannot be writable and a producer cannot be readable.
        _ => Some(MojoResult::FailedPrecondition),
    }
}

impl FakePipe {
    fn query(&self, side: Side) -> SignalsState {
        let state = self.state.borrow();
        let free = state.capacity - state.buffer.len();
        match side {
            Side::Consumer => SignalsState {
                readable: !state.buffer.is_empty(),
                writable: false,
                peer_closed: !state.producer_open,
            },
            Side::Producer => SignalsState {
                readable: false,
                writable: state.consumer_open && free > 0,
                peer_closed: !state.consumer_open,
            },
        }
    }

    /// Delivers, as tasks, every armed notification whose signal is now settled.
    fn notify(self: &Rc<Self>) {
        let ready: Vec<(MojoResult, Side, Notify)> = {
            let mut state = self.state.borrow_mut();
            let mut ready = Vec::new();
            let mut index = 0;
            while index < state.arms.len() {
                let arm = &state.arms[index];
                match evaluate(&state, arm.side, arm.signal) {
                    Some(result) => {
                        let arm = state.arms.remove(index);
                        ready.push((result, arm.side, arm.notify));
                    }
                    None => index += 1,
                }
            }
            ready
        };
        for (result, side, notify) in ready {
            let pipe = self.clone();
            self.queue.post(move || {
                let state = pipe.query(side);
                notify(result, state);
            });
        }
    }

    fn arm(self: &Rc<Self>, side: Side, signal: Signal, notify: Notify) -> ArmId {
        let id = {
            let mut state = self.state.borrow_mut();
            let id = ArmId(state.next_arm);
            state.next_arm += 1;
            state.arms.push(Arm {
                id,
                side,
                signal,
                notify,
            });
            id
        };
        self.notify();
        id
    }

    fn disarm(&self, id: ArmId) {
        // Removed after the borrow ends: dropping a callback may use the pipe.
        let removed = {
            let mut state = self.state.borrow_mut();
            state
                .arms
                .iter()
                .position(|arm| arm.id == id)
                .map(|index| state.arms.remove(index))
        };
        drop(removed);
    }
}

/// The producing end of a [`FakePipe`].
pub struct FakeProducer {
    pipe: Rc<FakePipe>,
}

/// The consuming end of a [`FakePipe`].
pub struct FakeConsumer {
    pipe: Rc<FakePipe>,
}

impl FakeProducer {
    /// `WriteAllData`: writes all of `data`, or none of it. Returns `ShouldWait`
    /// if there is not enough room, and `FailedPrecondition` if the consumer is
    /// closed.
    pub fn write_all_data(&self, data: &[u8]) -> MojoResult {
        let result = {
            let mut state = self.pipe.state.borrow_mut();
            if !state.consumer_open {
                MojoResult::FailedPrecondition
            } else if state.capacity - state.buffer.len() < data.len() {
                MojoResult::ShouldWait
            } else {
                state.buffer.extend(data.iter().copied());
                MojoResult::Ok
            }
        };
        if result == MojoResult::Ok {
            self.pipe.notify();
        }
        result
    }
}

impl Drop for FakeProducer {
    fn drop(&mut self) {
        self.pipe.state.borrow_mut().producer_open = false;
        self.pipe.notify();
    }
}

impl Drop for FakeConsumer {
    fn drop(&mut self) {
        self.pipe.state.borrow_mut().consumer_open = false;
        self.pipe.notify();
    }
}

impl Handle for FakeProducer {
    fn query_signals_state(&self) -> SignalsState {
        self.pipe.query(Side::Producer)
    }

    fn arm(&self, signal: Signal, notify: Notify) -> ArmId {
        self.pipe.arm(Side::Producer, signal, notify)
    }

    fn disarm(&self, id: ArmId) {
        self.pipe.disarm(id);
    }
}

impl Handle for FakeConsumer {
    fn query_signals_state(&self) -> SignalsState {
        self.pipe.query(Side::Consumer)
    }

    fn arm(&self, signal: Signal, notify: Notify) -> ArmId {
        self.pipe.arm(Side::Consumer, signal, notify)
    }

    fn disarm(&self, id: ArmId) {
        self.pipe.disarm(id);
    }
}

impl ProducerHandle for FakeProducer {
    fn begin_write_data(&self) -> Result<usize, MojoResult> {
        let state = self.pipe.state.borrow();
        if !state.consumer_open {
            return Err(MojoResult::FailedPrecondition);
        }
        let free = state.capacity - state.buffer.len();
        if free == 0 {
            Err(MojoResult::ShouldWait)
        } else {
            Ok(free)
        }
    }

    fn end_write_data(&self, data: &[u8]) -> MojoResult {
        let result = {
            let mut state = self.pipe.state.borrow_mut();
            if !state.consumer_open {
                MojoResult::FailedPrecondition
            } else if state.capacity - state.buffer.len() < data.len() {
                MojoResult::Other
            } else {
                state.buffer.extend(data.iter().copied());
                MojoResult::Ok
            }
        };
        if result == MojoResult::Ok {
            self.pipe.notify();
        }
        result
    }
}

impl ConsumerHandle for FakeConsumer {
    fn begin_read_data(&self) -> Result<Vec<u8>, MojoResult> {
        let state = self.pipe.state.borrow();
        if !state.buffer.is_empty() {
            Ok(state.buffer.iter().copied().collect())
        } else if !state.producer_open {
            Err(MojoResult::FailedPrecondition)
        } else {
            Err(MojoResult::ShouldWait)
        }
    }

    fn end_read_data(&self, num_bytes_read: usize) -> MojoResult {
        let result = {
            let mut state = self.pipe.state.borrow_mut();
            if num_bytes_read > state.buffer.len() {
                MojoResult::Other
            } else {
                state.buffer.drain(..num_bytes_read);
                MojoResult::Ok
            }
        };
        if result == MojoResult::Ok {
            self.pipe.notify();
        }
        result
    }
}
