// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/services/resource_broker/body_pump.h` and `.cc`.
//!
//! `BodyPump` copies a response body from a consumer pipe (the network
//! service's end) to a producer pipe (the renderer's end), and hashes the bytes
//! with SHA-256 as they go through.
//!
//! The pipes are the traits of [`crate::mojo_pipe`]. The hash comes from the
//! `Primitives` trait of `crypto-s1`, which is passed to [`BodyPump::new`].

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use chromium_base::time::TimeDelta;
use crypto_s1::hash::{HashKind, Hasher};
use crypto_s1::primitives::Primitives;
use net_base_s2::net_error_list::{ERR_ABORTED, ERR_FAILED, OK};

use crate::mojo_pipe::{
    ArmingPolicy, ConsumerHandle, MojoResult, ProducerHandle, Signal, SimpleWatcher,
};

/// The size of a SHA-256 digest.
const SHA256_SIZE: usize = 32;

/// `BodyPump::Result`. Named `BodyPumpResult`, since Rust has no nested
/// structs in an `impl`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BodyPumpResult {
    /// SHA-256 of the `body_size` bytes copied to the producer (which is the
    /// prefix copied before the stop when `net_error` is not `net::OK`).
    pub body_hash: [u8; SHA256_SIZE],
    /// Number of bytes committed to the producer.
    pub body_size: u64,
    /// Wall time from `start()` to completion.
    pub duration: TimeDelta,
    /// Thread CPU time spent in the pump. It is always zero: the standard library
    /// has no thread CPU clock, and the C++ gives zero where it is unavailable.
    pub pump_cpu_time: TimeDelta,
    /// `net::OK` if the consumer was drained to its end and everything read was
    /// written to the producer. `net::ERR_ABORTED` if the renderer closed its end
    /// first, `net::ERR_FAILED` otherwise.
    pub net_error: i32,
}

/// Runs once, with the result, when the pump completes.
pub type CompletionCallback = Box<dyn FnOnce(&BodyPumpResult)>;

/// Copies a response body from a consumer to a producer and hashes it.
///
/// Must be created, used and destroyed on one sequence. The completion callback
/// runs on that sequence and may destroy the pump.
pub struct BodyPump {
    state: Rc<RefCell<PumpState>>,
}

struct PumpState {
    // `None` once the pump has completed, which closes the pipes.
    consumer: Option<Rc<dyn ConsumerHandle>>,
    producer: Option<Rc<dyn ProducerHandle>>,
    callback: Option<CompletionCallback>,

    readable_watcher: SimpleWatcher,
    writable_watcher: SimpleWatcher,
    peer_closed_watcher: SimpleWatcher,

    hasher: Hasher,
    bytes_copied: u64,
    start_time: Option<Instant>,
    completed: bool,
}

impl BodyPump {
    /// Maximum bytes copied in a single turn of [`BodyPump::start`] before it
    /// yields back to the sequence, so a fast stream cannot starve other tasks.
    pub const MAX_BYTES_PER_TURN: usize = 512 * 1024;

    /// Creates a pump between `consumer` and `producer`. `primitives` gives the
    /// SHA-256 of the body.
    pub fn new(
        consumer: Box<dyn ConsumerHandle>,
        producer: Box<dyn ProducerHandle>,
        callback: CompletionCallback,
        primitives: &dyn Primitives,
    ) -> Self {
        Self {
            state: Rc::new(RefCell::new(PumpState {
                consumer: Some(Rc::from(consumer)),
                producer: Some(Rc::from(producer)),
                callback: Some(callback),
                readable_watcher: SimpleWatcher::new(ArmingPolicy::Manual),
                writable_watcher: SimpleWatcher::new(ArmingPolicy::Manual),
                // Armed at once by `watch`, and armed again after each notification.
                peer_closed_watcher: SimpleWatcher::new(ArmingPolicy::Automatic),
                hasher: Hasher::new(primitives, HashKind::Sha256),
                bytes_copied: 0,
                start_time: None,
                completed: false,
            })),
        }
    }

    /// Starts copying. Must be called once. May run the callback before it
    /// returns, if a pipe is already closed or ready to finish.
    ///
    /// # Panics
    ///
    /// Panics if called twice.
    pub fn start(&self) {
        let weak = Rc::downgrade(&self.state);
        let step = {
            let mut s = self.state.borrow_mut();
            assert!(s.start_time.is_none(), "BodyPump::start called twice");
            s.start_time = Some(Instant::now());

            // Watching only the data signals makes the watchers report
            // `FailedPrecondition` once the other end has closed and the signal
            // can never be satisfied again.
            let (Some(consumer), Some(producer)) = (s.consumer.clone(), s.producer.clone()) else {
                return;
            };
            let w = weak.clone();
            s.readable_watcher
                .watch(consumer.clone(), Signal::Readable, move |result, _| {
                    if let Some(state) = w.upgrade() {
                        on_readable(&state, result);
                    }
                });
            let w = weak.clone();
            s.writable_watcher
                .watch(producer.clone(), Signal::Writable, move |result, _| {
                    if let Some(state) = w.upgrade() {
                        on_writable(&state, result);
                    }
                });
            // The renderer closing its end is only visible on the producer, so it
            // is watched apart from the manual writable watcher.
            let w = weak;
            s.peer_closed_watcher
                .watch(producer.clone(), Signal::PeerClosed, move |result, _| {
                    if let Some(state) = w.upgrade() {
                        on_peer_closed(&state, result);
                    }
                });

            s.pump_data()
        };
        if let Some(net_error) = step {
            complete(&self.state, net_error);
        }
    }
}

impl PumpState {
    /// `OnReadable`. Returns the error to complete with, if the pump is done.
    fn on_readable(&mut self, result: MojoResult) -> Option<i32> {
        match result {
            // The network service closed its end and everything has been read.
            MojoResult::FailedPrecondition => Some(OK),
            MojoResult::Ok => self.pump_data(),
            _ => Some(ERR_FAILED),
        }
    }

    /// `OnWritable`. Returns the error to complete with, if the pump is done.
    fn on_writable(&mut self, result: MojoResult) -> Option<i32> {
        match result {
            MojoResult::FailedPrecondition => Some(ERR_ABORTED),
            MojoResult::Ok => self.pump_data(),
            _ => Some(ERR_FAILED),
        }
    }

    /// `OnPeerClosed`. Returns the error to complete with.
    fn on_peer_closed(&mut self, result: MojoResult) -> Option<i32> {
        if result != MojoResult::Ok {
            return Some(ERR_FAILED);
        }
        let consumer = self.consumer.clone()?;
        let upstream = consumer.query_signals_state();
        if upstream.peer_closed && !upstream.readable {
            Some(OK)
        } else {
            Some(ERR_ABORTED)
        }
    }

    /// `PumpData`. Copies until the pipes block, the turn's budget is used up or
    /// the copy ends. Returns the error to complete with, if the pump is done.
    fn pump_data(&mut self) -> Option<i32> {
        let (Some(consumer), Some(producer)) = (self.consumer.clone(), self.producer.clone())
        else {
            return None;
        };
        let mut bytes_copied_this_turn: usize = 0;
        loop {
            let read_buffer = match consumer.begin_read_data() {
                Ok(bytes) => bytes,
                Err(MojoResult::ShouldWait) => {
                    self.readable_watcher.arm_or_notify();
                    return None;
                }
                Err(MojoResult::FailedPrecondition) => return Some(OK),
                Err(_) => return Some(ERR_FAILED),
            };

            let write_room = match producer.begin_write_data() {
                Ok(room) => room,
                Err(result) => {
                    if consumer.end_read_data(0) != MojoResult::Ok {
                        return Some(ERR_FAILED);
                    }
                    return match result {
                        MojoResult::ShouldWait => {
                            self.writable_watcher.arm_or_notify();
                            None
                        }
                        MojoResult::FailedPrecondition => Some(ERR_ABORTED),
                        _ => Some(ERR_FAILED),
                    };
                }
            };

            let copy_size = read_buffer
                .len()
                .min(write_room)
                .min(Self::budget_left(bytes_copied_this_turn));
            assert!(copy_size > 0, "BodyPump copy of zero bytes");
            let Some(chunk) = read_buffer.get(..copy_size) else {
                return Some(ERR_FAILED);
            };

            // Hashed before the read is ended, as in the C++.
            self.hasher.update(chunk);
            let end_read = consumer.end_read_data(copy_size);
            let end_write = producer.end_write_data(chunk);
            if end_read != MojoResult::Ok || end_write != MojoResult::Ok {
                return Some(ERR_FAILED);
            }
            self.bytes_copied += copy_size as u64;
            bytes_copied_this_turn += copy_size;
            if bytes_copied_this_turn >= BodyPump::MAX_BYTES_PER_TURN {
                self.readable_watcher.arm_or_notify();
                return None;
            }
        }
    }

    fn budget_left(bytes_copied_this_turn: usize) -> usize {
        BodyPump::MAX_BYTES_PER_TURN - bytes_copied_this_turn
    }
}

fn on_readable(state: &Rc<RefCell<PumpState>>, result: MojoResult) {
    let done = state.borrow_mut().on_readable(result);
    if let Some(net_error) = done {
        complete(state, net_error);
    }
}

fn on_writable(state: &Rc<RefCell<PumpState>>, result: MojoResult) {
    let done = state.borrow_mut().on_writable(result);
    if let Some(net_error) = done {
        complete(state, net_error);
    }
}

fn on_peer_closed(state: &Rc<RefCell<PumpState>>, result: MojoResult) {
    let done = state.borrow_mut().on_peer_closed(result);
    if let Some(net_error) = done {
        complete(state, net_error);
    }
}

/// `Complete`. Runs the callback once. The callback may drop the pump, so it
/// runs after every borrow of the state has ended.
fn complete(state: &Rc<RefCell<PumpState>>, net_error: i32) {
    let (callback, result, consumer, producer) = {
        let mut s = state.borrow_mut();
        if s.completed {
            return;
        }
        s.completed = true;

        s.readable_watcher.cancel();
        s.writable_watcher.cancel();
        s.peer_closed_watcher.cancel();
        let consumer = s.consumer.take();
        let producer = s.producer.take();

        let mut body_hash = [0u8; SHA256_SIZE];
        s.hasher.finish(&mut body_hash);
        let duration = match s.start_time {
            Some(start) => TimeDelta::from_micros(
                i64::try_from(start.elapsed().as_micros()).unwrap_or(i64::MAX),
            ),
            None => TimeDelta::ZERO,
        };
        let result = BodyPumpResult {
            body_hash,
            body_size: s.bytes_copied,
            duration,
            pump_cpu_time: TimeDelta::ZERO,
            net_error,
        };
        (s.callback.take(), result, consumer, producer)
    };
    // Closes the pipes before the callback runs, as `consumer_.reset()` does.
    drop(consumer);
    drop(producer);
    if let Some(callback) = callback {
        callback(&result);
    }
}
