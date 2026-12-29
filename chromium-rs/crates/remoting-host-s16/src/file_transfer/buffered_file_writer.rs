// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/file_transfer/buffered_file_writer.{h,cc}`.
//!
//! The writer's callbacks hold a `Weak` pointer, as the C++ `WeakPtr`s do, so
//! a callback that arrives after the buffer is dropped does nothing.
//!
//! The file writer must run each callback after the method call that started
//! the operation has returned, as the C++ writers do by posting their
//! callbacks to a task runner. The file writer is borrowed during that call.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::Path;
use std::rc::{Rc, Weak};

use chromium_proto::remoting::proto::file_transfer::FileTransfer_Error;
use remoting_base_s2::protocol::file_transfer_helpers::FileTransferResult;
use remoting_host_s2::file_transfer::file_operations::{State as WriterState, Writer};

/// `BufferedFileWriter::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    NotStarted,
    Working,
    Waiting,
    Closing,
    Closed,
    Failed,
}

/// `base::OnceCallback<void(protocol::FileTransfer_Error)>` of the constructor.
type ErrorCallback = Box<dyn FnOnce(FileTransfer_Error)>;

/// The data that the callbacks of the file writer reach through a `Weak`.
struct Shared {
    state: Cell<State>,
    writer: RefCell<Box<dyn Writer>>,
    on_complete: RefCell<Option<Box<dyn FnOnce()>>>,
    on_error: RefCell<Option<ErrorCallback>>,
    chunks: RefCell<VecDeque<Vec<u8>>>,
}

/// Queues written chunks and writes them to a file one at a time.
pub struct BufferedFileWriter {
    shared: Rc<Shared>,
}

fn weak_callback(
    shared: &Rc<Shared>,
    on_result: fn(&Rc<Shared>, FileTransferResult<()>),
) -> Box<dyn FnOnce(FileTransferResult<()>)> {
    let weak: Weak<Shared> = Rc::downgrade(shared);
    Box::new(move |result| {
        if let Some(shared) = weak.upgrade() {
            on_result(&shared, result);
        }
    })
}

fn set_state(shared: &Shared, state: State) {
    let old = shared.state.get();
    debug_assert!(match state {
        State::NotStarted => false,
        State::Working => old == State::NotStarted || old == State::Waiting,
        State::Waiting => old == State::Working,
        State::Closing => old == State::Working || old == State::Waiting,
        State::Closed => old == State::Closing,
        State::Failed => true,
    });
    shared.state.set(state);
}

fn write_next_chunk(shared: &Rc<Shared>) {
    let data = shared.chunks.borrow_mut().pop_front();
    debug_assert!(data.is_some());
    let Some(data) = data else {
        return;
    };
    let callback = weak_callback(shared, on_operation_result);
    shared.writer.borrow_mut().write_chunk(data, callback);
}

fn do_close(shared: &Rc<Shared>) {
    debug_assert!(shared.chunks.borrow().is_empty());
    debug_assert_eq!(shared.state.get(), State::Closing);
    let callback = weak_callback(shared, on_close_result);
    shared.writer.borrow_mut().close(callback);
}

fn fail(shared: &Shared, error: FileTransfer_Error) {
    set_state(shared, State::Failed);
    let on_error = shared.on_error.borrow_mut().take();
    if let Some(on_error) = on_error {
        on_error(error);
    }
}

fn on_operation_result(shared: &Rc<Shared>, result: FileTransferResult<()>) {
    if let Some(error) = result.visit(|()| None, Some) {
        fail(shared, error);
        return;
    }
    let has_chunks = !shared.chunks.borrow().is_empty();
    if has_chunks {
        write_next_chunk(shared);
    } else if shared.state.get() == State::Closing {
        do_close(shared);
    } else {
        set_state(shared, State::Waiting);
    }
}

fn on_close_result(shared: &Rc<Shared>, result: FileTransferResult<()>) {
    if let Some(error) = result.visit(|()| None, Some) {
        fail(shared, error);
        return;
    }
    set_state(shared, State::Closed);
    let on_complete = shared.on_complete.borrow_mut().take();
    if let Some(on_complete) = on_complete {
        on_complete();
    }
}

impl BufferedFileWriter {
    /// `file_writer` must be newly created. `on_complete` runs after a
    /// successful close, and `on_error` runs once if an operation fails.
    pub fn new(
        file_writer: Box<dyn Writer>,
        on_complete: Box<dyn FnOnce()>,
        on_error: Box<dyn FnOnce(FileTransfer_Error)>,
    ) -> Self {
        debug_assert!(file_writer.state() == WriterState::Created);
        Self {
            shared: Rc::new(Shared {
                state: Cell::new(State::NotStarted),
                writer: RefCell::new(file_writer),
                on_complete: RefCell::new(Some(on_complete)),
                on_error: RefCell::new(Some(on_error)),
                chunks: RefCell::new(VecDeque::new()),
            }),
        }
    }

    /// Opens `filename` for writing.
    pub fn start(&mut self, filename: &Path) {
        debug_assert_eq!(self.shared.state.get(), State::NotStarted);
        set_state(&self.shared, State::Working);
        let callback = weak_callback(&self.shared, on_operation_result);
        self.shared.writer.borrow_mut().open(filename, callback);
    }

    /// Queues `data` to be written. Ignored after a failure.
    pub fn write(&mut self, data: Vec<u8>) {
        let shared = &self.shared;
        if shared.state.get() == State::Failed {
            return;
        }
        debug_assert!(matches!(
            shared.state.get(),
            State::Working | State::Waiting
        ));
        shared.chunks.borrow_mut().push_back(data);
        if shared.state.get() == State::Waiting {
            set_state(shared, State::Working);
            write_next_chunk(shared);
        }
    }

    /// Closes the file once the queued chunks are written. Ignored after a
    /// failure.
    pub fn close(&mut self) {
        let shared = &self.shared;
        if shared.state.get() == State::Failed {
            return;
        }
        debug_assert!(matches!(
            shared.state.get(),
            State::Working | State::Waiting
        ));
        let old_state = shared.state.get();
        set_state(shared, State::Closing);
        if old_state != State::Working {
            do_close(shared);
        }
    }
}

#[cfg(test)]
mod tests;
