// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/blockfile/in_flight_io.{h,cc}`: the bookkeeping of
//! asynchronous IO operations.
//!
//! In C++ an operation is posted to a worker thread. When it completes, the
//! worker posts `BackgroundIO::OnIOSignalled` to the calling thread, which runs
//! the callback there. This port runs an operation on the calling thread, when
//! the derived class starts it. The completion is then posted to the
//! `callback_task_runner`, as in C++. The completion event is always signalled
//! by then, so waiting for it does not block.
//!
//! The controller is an `Rc<RefCell<C>>` that owns the [`InFlightIo`]. Each
//! [`BackgroundIo`] holds a `Weak` pointer to it, which [`BackgroundIo::cancel`]
//! clears. Callbacks run with no `RefCell` borrow held, so a callback may use the
//! controller again.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use net_http_s4::external::{OnceClosure, SequencedTaskRunner};

/// `InFlightIO::OnOperationComplete`: implemented by the derived class, the
/// controller of the operations. It runs the callback of the operation.
pub trait InFlightIoController: Sized + 'static {
    /// The `InFlightIO` that tracks the operations of this object.
    fn in_flight_io(&mut self) -> &mut InFlightIo<Self>;

    /// `OnOperationComplete(operation, cancel)`. `cancel` is true when the
    /// operation is completed by [`wait_for_pending_io`], not by its own
    /// posted task.
    ///
    /// The callback of the operation is returned, and runs after the borrow of
    /// the controller ends, so that it may use the controller. The C++ method
    /// runs the callback at this point.
    fn on_operation_complete(
        &mut self,
        operation: Rc<RefCell<BackgroundIo<Self>>>,
        cancel: bool,
    ) -> Option<OnceClosure>;
}

/// `BackgroundIO`: one asynchronous IO operation, while it is in flight.
pub struct BackgroundIo<C> {
    /// Final operation result, `result_`. It is -1 until the operation sets it.
    result: i32,
    /// `io_completed_`: signalled when the operation completes.
    io_completed: bool,
    /// The controller that tracks all operations. Cleared by `cancel`.
    controller: Option<Weak<RefCell<C>>>,
    /// Set when `on_io_signalled` calls the controller.
    did_notify_controller_io_signalled: bool,
}

impl<C> BackgroundIo<C> {
    /// `BackgroundIO(InFlightIO* controller)`. The controller is `None` if it
    /// is not known yet, or is cleared by `cancel`.
    pub fn new(controller: Weak<RefCell<C>>) -> Self {
        Self {
            result: -1,
            io_completed: false,
            controller: Some(controller),
            did_notify_controller_io_signalled: false,
        }
    }

    /// `result()`.
    pub fn result(&self) -> i32 {
        self.result
    }

    /// Sets the result of the operation, which the derived class does.
    pub fn set_result(&mut self, result: i32) {
        self.result = result;
    }

    /// `io_completed()`: true once the operation has completed. C++ returns the
    /// event; a wait on it is not needed here.
    pub fn is_io_completed(&self) -> bool {
        self.io_completed
    }

    /// `did_notify_controller_io_signalled()`.
    pub fn did_notify_controller_io_signalled(&self) -> bool {
        self.did_notify_controller_io_signalled
    }

    /// `Cancel()`: stops the notification of the controller. It does not stop
    /// the IO operation, and does not stop the first notification.
    pub fn cancel(&mut self) {
        self.controller = None;
    }

    /// `ClearController()`.
    pub fn clear_controller(&mut self) {
        self.controller = None;
    }
}

/// `InFlightIO`: keeps track of the asynchronous IO operations of a controller.
///
/// The regular sequence is: the derived class posts an operation
/// ([`on_operation_posted`]), the operation completes ([`on_io_complete`]),
/// the completion task runs ([`on_io_signalled`]), and the callback runs. A
/// shutdown uses [`wait_for_pending_io`] or [`drop_pending_io`].
pub struct InFlightIo<C> {
    /// The pending, in-flight operations, `io_list_`. C++ keeps them in a set
    /// by address. Here they are in the order they were posted.
    io_list: Vec<Rc<RefCell<BackgroundIo<C>>>>,
    /// `callback_task_runner_`: runs the completions.
    callback_task_runner: Rc<dyn SequencedTaskRunner>,
    /// `running_`: true after the first posted operation completes.
    running: bool,
}

impl<C: InFlightIoController> InFlightIo<C> {
    /// `InFlightIO()`. The completions run on `callback_task_runner`, which is
    /// the current sequence's runner in C++.
    pub fn new(callback_task_runner: Rc<dyn SequencedTaskRunner>) -> Self {
        Self {
            io_list: Vec::new(),
            callback_task_runner,
            running: false,
        }
    }

    /// `running()`: true after the first posted operation completes.
    pub fn running(&self) -> bool {
        self.running
    }

    /// The number of pending operations.
    pub fn pending_count(&self) -> usize {
        self.io_list.len()
    }
}

/// `InFlightIO::OnOperationPosted(operation)`: adds `operation` to the pending
/// list. It must be called on the thread of the controller.
pub fn on_operation_posted<C: InFlightIoController>(
    controller: &Rc<RefCell<C>>,
    operation: &Rc<RefCell<BackgroundIo<C>>>,
) {
    controller
        .borrow_mut()
        .in_flight_io()
        .io_list
        .push(Rc::clone(operation));
}

/// `InFlightIO::OnIOComplete(operation)`: called when `operation` completes. It
/// posts the completion to the callback runner, and signals the completion.
pub fn on_io_complete<C: InFlightIoController>(
    controller: &Rc<RefCell<C>>,
    operation: &Rc<RefCell<BackgroundIo<C>>>,
) {
    let runner = Rc::clone(&controller.borrow_mut().in_flight_io().callback_task_runner);
    let signalled = Rc::clone(operation);
    runner.post_task(Box::new(move || on_io_signalled(&signalled)));
    operation.borrow_mut().io_completed = true;
}

/// `BackgroundIO::NotifyController()`: runs `on_io_complete` for the
/// controller, if it is still set.
pub fn notify_controller<C: InFlightIoController>(operation: &Rc<RefCell<BackgroundIo<C>>>) {
    let controller = operation
        .borrow()
        .controller
        .as_ref()
        .and_then(Weak::upgrade);
    if let Some(controller) = controller {
        on_io_complete(&controller, operation);
    }
}

/// `BackgroundIO::OnIOSignalled()`: runs on the calling thread. If the
/// controller is still set, it invokes the callback of the operation.
pub fn on_io_signalled<C: InFlightIoController>(operation: &Rc<RefCell<BackgroundIo<C>>>) {
    let controller = {
        let mut op = operation.borrow_mut();
        let controller = op.controller.as_ref().and_then(Weak::upgrade);
        if controller.is_some() {
            op.did_notify_controller_io_signalled = true;
        }
        controller
    };
    if let Some(controller) = controller {
        invoke_callback(&controller, operation, false);
    }
}

/// `InFlightIO::WaitForPendingIO()`: completes every pending operation, in
/// order, with `cancel` set.
pub fn wait_for_pending_io<C: InFlightIoController>(controller: &Rc<RefCell<C>>) {
    loop {
        let first = controller
            .borrow_mut()
            .in_flight_io()
            .io_list
            .first()
            .map(Rc::clone);
        let Some(operation) = first else {
            break;
        };
        invoke_callback(controller, &operation, true);
    }
}

/// `InFlightIO::DropPendingIO()`: removes every pending operation, without
/// waiting for it and without a callback.
pub fn drop_pending_io<C: InFlightIoController>(controller: &Rc<RefCell<C>>) {
    loop {
        let first = {
            let mut this = controller.borrow_mut();
            let io = this.in_flight_io();
            if io.io_list.is_empty() {
                None
            } else {
                Some(io.io_list.remove(0))
            }
        };
        let Some(operation) = first else {
            break;
        };
        operation.borrow_mut().cancel();
    }
}

/// `InFlightIO::InvokeCallback(operation, cancel_task)`. `cancel_task` is true
/// when the posted completion is still queued, which is the case inside
/// `wait_for_pending_io`, and false when that completion is the caller.
pub fn invoke_callback<C: InFlightIoController>(
    controller: &Rc<RefCell<C>>,
    operation: &Rc<RefCell<BackgroundIo<C>>>,
    cancel_task: bool,
) {
    // The wait for `io_completed` is not needed: the operation finished before
    // its completion was posted.
    controller.borrow_mut().in_flight_io().running = true;
    if cancel_task {
        operation.borrow_mut().cancel();
    }
    // Remove the operation from the list before the callback runs, so that a
    // later cancel does not invoke the callback again.
    {
        let mut this = controller.borrow_mut();
        let io = this.in_flight_io();
        if let Some(position) = io.io_list.iter().position(|op| Rc::ptr_eq(op, operation)) {
            io.io_list.remove(position);
        }
    }
    let callback = controller
        .borrow_mut()
        .on_operation_complete(Rc::clone(operation), cancel_task);
    if let Some(callback) = callback {
        callback();
    }
}
