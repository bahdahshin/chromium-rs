// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/child/host_receiver_batcher.{h,cc}`.
//!
//! The C++ batcher is thread-safe and locks its buffer. This port is for one
//! thread: the flush runs on the task queue given to it, and `add_receiver()`
//! must be called from the same thread. The receiver type `R` stands in for
//! `mojo::GenericPendingReceiver`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;

/// The histogram that records the size of each batch.
pub const BATCH_SIZE_HISTOGRAM: &str = "ChildProcess.BindHostReceiver.BatchSize";

/// `base::SequencedTaskRunner`: runs a task on the flush sequence.
pub trait SequencedTaskRunner {
    fn post_task(&self, task: Box<dyn FnOnce()>);
}

impl SequencedTaskRunner for TaskQueue {
    fn post_task(&self, task: Box<dyn FnOnce()>) {
        self.post(task);
    }
}

/// `HostReceiverBatcher::SendCallback`. It is invoked on the flush sequence.
pub type SendCallback<R> = Box<dyn Fn(Vec<R>)>;

/// Coalesces receiver bind requests, so that a burst can be sent as one batch.
pub struct HostReceiverBatcher<R: 'static> {
    shared: Rc<Shared<R>>,
}

struct Shared<R: 'static> {
    send_callback: SendCallback<R>,
    flush_runner: Rc<dyn SequencedTaskRunner>,
    histograms: Histograms,
    state: RefCell<State<R>>,
    /// Cached at construction, so that a posted flush can find the batcher
    /// without keeping it alive.
    weak_this: Weak<Shared<R>>,
}

struct State<R> {
    pending: Vec<R>,
    flush_scheduled: bool,
}

impl<R: 'static> HostReceiverBatcher<R> {
    pub fn new(
        send_callback: SendCallback<R>,
        flush_runner: Rc<dyn SequencedTaskRunner>,
        histograms: Histograms,
    ) -> Self {
        let shared = Rc::new_cyclic(|weak_this| Shared {
            send_callback,
            flush_runner,
            histograms,
            state: RefCell::new(State {
                pending: Vec::new(),
                flush_scheduled: false,
            }),
            weak_this: weak_this.clone(),
        });
        Self { shared }
    }

    /// Buffers `receiver` and schedules a flush if one is not already pending.
    pub fn add_receiver(&self, receiver: R) {
        let needs_flush = {
            let mut state = self.shared.state.borrow_mut();
            state.pending.push(receiver);
            if state.flush_scheduled {
                false
            } else {
                state.flush_scheduled = true;
                true
            }
        };
        // Post with the borrow released, so the scheduler cannot re-enter.
        if needs_flush {
            let weak = self.shared.weak_this.clone();
            self.shared.flush_runner.post_task(Box::new(move || {
                if let Some(shared) = weak.upgrade() {
                    shared.flush();
                }
            }));
        }
    }

    /// Drops any buffered receivers without sending them.
    pub fn clear(&self) {
        let dropped = std::mem::take(&mut self.shared.state.borrow_mut().pending);
        // The receivers are dropped after the borrow is released.
        drop(dropped);
    }
}

impl<R: 'static> Shared<R> {
    fn flush(&self) {
        let to_send = {
            let mut state = self.state.borrow_mut();
            state.flush_scheduled = false;
            std::mem::take(&mut state.pending)
        };
        if to_send.is_empty() {
            return;
        }
        self.histograms
            .record(BATCH_SIZE_HISTOGRAM, to_send.len() as i64);
        // Run the send with no borrow held, so it cannot block `add_receiver()`.
        (self.send_callback)(to_send);
    }
}

#[cfg(test)]
mod tests;
