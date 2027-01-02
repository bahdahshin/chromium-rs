// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The mojo data pipe calls that the body pump uses, in the two-phase form of
//! the C++ (`BeginReadData` and `EndReadData`, `BeginWriteData` and
//! `EndWriteData`), and `mojo::SimpleWatcher`.
//!
//! The mojo runtime is not in any crate, so the handles are traits. The caller
//! supplies the pipe ends. The tests use a fake pipe that runs its notifications
//! on a `chromium_base::task::TaskQueue`, as the mojo runtime runs them on the
//! sequence of the watcher.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// The `MojoResult` values that the code of this crate tells apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MojoResult {
    /// `MOJO_RESULT_OK`.
    Ok,
    /// `MOJO_RESULT_SHOULD_WAIT`.
    ShouldWait,
    /// `MOJO_RESULT_FAILED_PRECONDITION`.
    FailedPrecondition,
    /// Any other result, such as `MOJO_RESULT_INVALID_ARGUMENT`.
    Other,
}

/// `mojo::HandleSignalsState`, for the three signals that the code watches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SignalsState {
    /// `readable()`: data can be read now.
    pub readable: bool,
    /// `writable()`: data can be written now.
    pub writable: bool,
    /// `peer_closed()`: the other end of the pipe is closed.
    pub peer_closed: bool,
}

/// A signal that a watcher waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    /// `MOJO_HANDLE_SIGNAL_READABLE`.
    Readable,
    /// `MOJO_HANDLE_SIGNAL_WRITABLE`.
    Writable,
    /// `MOJO_HANDLE_SIGNAL_PEER_CLOSED`.
    PeerClosed,
}

/// Identifies one arm of a handle, so that it can be disarmed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArmId(pub u64);

/// The part of a handle that a watcher uses.
pub trait Handle {
    /// `QuerySignalsState()`.
    fn query_signals_state(&self) -> SignalsState;

    /// Arms `signal` for one notification. `notify` runs once, as a task of the
    /// handle's queue, when the signal is satisfied or can never be satisfied
    /// again. The `MojoResult` it gets is `Ok` in the first case and
    /// `FailedPrecondition` in the second. If the condition already holds, the
    /// notification is still delivered as a task, not in this call.
    fn arm(&self, signal: Signal, notify: Box<dyn FnOnce(MojoResult, SignalsState)>) -> ArmId;

    /// Removes an arm. Does nothing if the arm has already been delivered or
    /// removed.
    fn disarm(&self, id: ArmId);
}

/// The reading end of a data pipe, with the two-phase read of the C++.
pub trait ConsumerHandle: Handle {
    /// `BeginReadData(MOJO_BEGIN_READ_DATA_FLAG_NONE)`. Returns a copy of the
    /// bytes that can be read now. `Err` holds `ShouldWait` when the pipe is
    /// empty and its producer is open, and `FailedPrecondition` when it is empty
    /// and the producer is closed.
    fn begin_read_data(&self) -> Result<Vec<u8>, MojoResult>;

    /// `EndReadData(num_bytes_read)`: consumes the first `num_bytes_read` bytes
    /// of the read that began.
    fn end_read_data(&self, num_bytes_read: usize) -> MojoResult;
}

/// The writing end of a data pipe, with the two-phase write of the C++.
pub trait ProducerHandle: Handle {
    /// `BeginWriteData(kNoSizeHint, MOJO_BEGIN_WRITE_DATA_FLAG_NONE)`. Returns
    /// how many bytes can be written now. `Err` holds `ShouldWait` when the pipe
    /// is full and its consumer is open, and `FailedPrecondition` when the
    /// consumer is closed.
    fn begin_write_data(&self) -> Result<usize, MojoResult>;

    /// Copies `data` into the write that began and commits it, which is
    /// `EndWriteData(data.len())`. `data` is at most the size that
    /// `begin_write_data` returned.
    fn end_write_data(&self, data: &[u8]) -> MojoResult;
}

/// Arming policy of a [`SimpleWatcher`], as `mojo::SimpleWatcher::ArmingPolicy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArmingPolicy {
    /// The watcher is armed only by [`SimpleWatcher::arm_or_notify`].
    Manual,
    /// The watcher is armed by [`SimpleWatcher::watch`], and again after every
    /// notification that has `MojoResult::Ok`.
    Automatic,
}

type WatchCallback = Rc<dyn Fn(MojoResult, SignalsState)>;

/// State shared between a [`SimpleWatcher`] and the notifications that it has
/// armed. The notifications hold it weakly, so they do nothing once the watcher
/// is gone.
struct WatchShared {
    policy: ArmingPolicy,
    signal: RefCell<Option<Signal>>,
    handle: RefCell<Option<Rc<dyn Handle>>>,
    callback: RefCell<Option<WatchCallback>>,
    arm: RefCell<Option<ArmId>>,
}

/// `mojo::SimpleWatcher`: calls a callback when a signal of a handle is
/// satisfied or can never be satisfied. Notifications run as tasks of the
/// handle's queue, never inside the call that arms them.
pub struct SimpleWatcher {
    shared: Rc<WatchShared>,
}

impl SimpleWatcher {
    /// Creates a watcher that is not watching anything.
    pub fn new(policy: ArmingPolicy) -> Self {
        Self {
            shared: Rc::new(WatchShared {
                policy,
                signal: RefCell::new(None),
                handle: RefCell::new(None),
                callback: RefCell::new(None),
                arm: RefCell::new(None),
            }),
        }
    }

    /// `Watch(handle, signal, callback)`. Starts watching `signal` of `handle`.
    /// With `ArmingPolicy::Automatic` the watch is armed now, otherwise only by
    /// [`SimpleWatcher::arm_or_notify`]. Calling it again on a watcher that
    /// already watches is not supported.
    ///
    /// # Panics
    ///
    /// Panics if the watcher is already watching.
    pub fn watch(
        &mut self,
        handle: Rc<dyn Handle>,
        signal: Signal,
        callback: impl Fn(MojoResult, SignalsState) + 'static,
    ) {
        assert!(
            self.shared.handle.borrow().is_none(),
            "SimpleWatcher::watch called twice"
        );
        *self.shared.handle.borrow_mut() = Some(handle);
        *self.shared.signal.borrow_mut() = Some(signal);
        *self.shared.callback.borrow_mut() = Some(Rc::new(callback));
        if self.shared.policy == ArmingPolicy::Automatic {
            arm(&self.shared);
        }
    }

    /// `ArmOrNotify()`. Arms the watch, or, if it is already satisfied, gets a
    /// notification to run as a task. Does nothing if the watch is already
    /// armed or is not watching.
    pub fn arm_or_notify(&mut self) {
        arm(&self.shared);
    }

    /// `Cancel()`. Stops the watch. No callback runs after this returns.
    pub fn cancel(&mut self) {
        cancel(&self.shared);
    }
}

impl Drop for SimpleWatcher {
    fn drop(&mut self) {
        cancel(&self.shared);
    }
}

fn arm(shared: &Rc<WatchShared>) {
    if shared.arm.borrow().is_some() {
        return;
    }
    let (Some(handle), Some(signal)) = (shared.handle.borrow().clone(), *shared.signal.borrow())
    else {
        return;
    };
    let weak: Weak<WatchShared> = Rc::downgrade(shared);
    let id = handle.arm(
        signal,
        Box::new(move |result, state| {
            if let Some(shared) = weak.upgrade() {
                fire(&shared, result, state);
            }
        }),
    );
    // The handle's notification cannot run before this point, because it runs as
    // a task. So the id is stored before any notification.
    *shared.arm.borrow_mut() = Some(id);
}

fn fire(shared: &Rc<WatchShared>, result: MojoResult, state: SignalsState) {
    // An arm that has been cancelled was removed from the handle, and it has no
    // id here, so it does nothing.
    if shared.arm.borrow_mut().take().is_none() {
        return;
    }
    let callback = shared.callback.borrow().clone();
    if let Some(callback) = callback {
        callback(result, state);
    }
    // The callback may have cancelled or dropped the watcher.
    if shared.policy == ArmingPolicy::Automatic
        && result == MojoResult::Ok
        && shared.handle.borrow().is_some()
    {
        arm(shared);
    }
}

fn cancel(shared: &Rc<WatchShared>) {
    let id = shared.arm.borrow_mut().take();
    // Take the handle out before disarming, and release it afterwards, so that
    // dropping the last reference to the handle can run without a borrow held.
    let handle = shared.handle.borrow_mut().take();
    if let (Some(handle), Some(id)) = (handle.as_ref(), id) {
        handle.disarm(id);
    }
    *shared.signal.borrow_mut() = None;
    let callback = shared.callback.borrow_mut().take();
    drop(handle);
    drop(callback);
}
