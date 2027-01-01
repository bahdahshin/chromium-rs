// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/capabilities/pending_operations.{h,cc}`.
//!
//! The C++ class posts its timeouts to the current sequence and reports timing
//! to the global UMA histograms. This port takes the [`TaskQueue`] and the
//! [`Histograms`] in [`PendingOperations::new`]. Timeouts are tasks of the
//! queue, and each [`PendingOperation`] holds the id of its timeout task.

use std::cell::{Ref, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, TimeDelta, TimeTicks};

/// `PendingOperations::Id`.
pub type Id = i32;

/// How long an operation may take before it is reported as timed out.
const PENDING_OP_TIMEOUT: TimeDelta = TimeDelta::from_secs(30);

/// `PendingOperations::PendingOperation`: reports the timing of a database
/// operation, including when it hangs.
///
/// Dropping it before its timeout records the time it took. A timeout records
/// the time as [`PENDING_OP_TIMEOUT`].
pub struct PendingOperation {
    uma_str: String,
    /// The timeout task, until the operation has timed out or is destroyed.
    timeout: Option<TaskId>,
    start_ticks: TimeTicks,
    queue: TaskQueue,
    histograms: Histograms,
}

impl PendingOperation {
    /// The name of the histogram that the duration is recorded in.
    pub fn uma_str(&self) -> &str {
        &self.uma_str
    }

    /// `PendingOperation::PendingOperation`.
    fn new(uma_str: String, timeout: TaskId, queue: TaskQueue, histograms: Histograms) -> Self {
        let start_ticks = queue.now_ticks();
        Self {
            uma_str,
            timeout: Some(timeout),
            start_ticks,
            queue,
            histograms,
        }
    }

    /// `PendingOperation::UmaHistogramOpTime`.
    pub fn uma_histogram_op_time(&self, duration: TimeDelta) {
        self.histograms.record(&self.uma_str, duration.in_micros());
    }

    /// `PendingOperation::OnTimeout`: records the timeout, and cancels the
    /// timeout task so that the operation is not reported twice.
    pub fn on_timeout(&mut self) {
        self.uma_histogram_op_time(PENDING_OP_TIMEOUT);
        if let Some(id) = self.timeout.take() {
            self.queue.cancel(id);
        }
    }
}

impl Drop for PendingOperation {
    /// `PendingOperation::~PendingOperation`: destroying an operation that has
    /// not timed out implies that it has completed.
    fn drop(&mut self) {
        if let Some(id) = self.timeout.take() {
            let op_duration = self.queue.now_ticks() - self.start_ticks;
            self.uma_histogram_op_time(op_duration);
            // The timeout must not fire. Cancelling is explicit here, since a
            // destroyed task is not cancelled in the queue.
            self.queue.cancel(id);
        }
    }
}

/// The part of [`PendingOperations`] that timeouts reach through a `Weak`.
struct State {
    /// The UMA prefix of the pending operations histograms.
    uma_prefix: String,
    /// The next id for `pending_ops`. See [`PendingOperations::start`].
    next_op_id: Id,
    /// The outstanding operations, by id.
    pending_ops: BTreeMap<Id, PendingOperation>,
}

/// `media::PendingOperations`: the operations of a database that are in
/// progress, with a timeout for each.
pub struct PendingOperations {
    state: Rc<RefCell<State>>,
    queue: TaskQueue,
    histograms: Histograms,
}

impl PendingOperations {
    /// `PendingOperations::PendingOperations`. The UMA names are `uma_prefix`
    /// followed by the name of each operation.
    pub fn new(uma_prefix: &str, queue: TaskQueue, histograms: Histograms) -> Self {
        Self {
            state: Rc::new(RefCell::new(State {
                uma_prefix: uma_prefix.to_string(),
                next_op_id: 0,
                pending_ops: BTreeMap::new(),
            })),
            queue,
            histograms,
        }
    }

    /// `PendingOperations::Start`: creates a [`PendingOperation`] named
    /// `uma_str` and returns its id. Call [`PendingOperations::complete`] with
    /// this id when the operation is done.
    pub fn start(&self, uma_str: &str) -> Id {
        let op_id = {
            let mut state = self.state.borrow_mut();
            let op_id = state.next_op_id;
            state.next_op_id = state.next_op_id.wrapping_add(1);
            op_id
        };
        let uma_name = format!("{}{}", self.state.borrow().uma_prefix, uma_str);
        let weak: Weak<RefCell<State>> = Rc::downgrade(&self.state);
        let timeout = self.queue.post_delayed(PENDING_OP_TIMEOUT, move || {
            if let Some(state) = weak.upgrade() {
                time_out(&state, op_id);
            }
        });
        let op = PendingOperation::new(
            uma_name,
            timeout,
            self.queue.clone(),
            self.histograms.clone(),
        );
        let old = self.state.borrow_mut().pending_ops.insert(op_id, op);
        // Dropped outside the borrow, since dropping records the timing.
        drop(old);
        op_id
    }

    /// `PendingOperations::Complete`: removes the operation `op_id`, which
    /// records its timing. Completing an operation after its timeout does
    /// nothing.
    pub fn complete(&self, op_id: Id) {
        let removed = self.state.borrow_mut().pending_ops.remove(&op_id);
        // The removed operation records its timing when it is dropped here.
        drop(removed);
    }

    /// `PendingOperations::OnTimeout`: the timeout of the operation `id`. The
    /// operation is reported as timed out and removed.
    pub fn on_timeout(&self, id: Id) {
        time_out(&self.state, id);
    }

    /// `PendingOperations::get_pending_ops_for_test`: the outstanding operations.
    pub fn get_pending_ops_for_test(&self) -> Ref<'_, BTreeMap<Id, PendingOperation>> {
        Ref::map(self.state.borrow(), |state| &state.pending_ops)
    }
}

/// `PendingOperations::OnTimeout`, given the shared state.
fn time_out(state: &RefCell<State>, op_id: Id) {
    let removed = state.borrow_mut().pending_ops.remove(&op_id);
    // CHECK(it != pending_ops_.end()): the timeout task is cancelled when its
    // operation is destroyed, so this is not reached for a removed operation.
    let Some(mut op) = removed else {
        panic!("timeout of an operation that is not pending");
    };
    op.on_timeout();
    // Dropped after the timeout is recorded, so that it is not recorded twice.
    drop(op);
}
