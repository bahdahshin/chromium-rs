// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/source_stream_to_data_pipe.h` and
//! `services/network/public/cpp/source_stream_to_data_pipe.cc`.
//!
//! The adapter reads a `net::SourceStream` and writes the bytes into a Mojo
//! data pipe. The pipe operations are the traits of `net_adapters`, and the
//! `mojo::SimpleWatcher` is the trait [`SimpleWatcher`], which the caller
//! implements.
//!
//! Differences from the C++:
//!
//! - The state of the adapter is shared through an `Rc`. The completion
//!   callback that the source stream keeps holds a `Weak`, so a callback that
//!   runs after the adapter is dropped does nothing. This is the
//!   `WeakPtrFactory` of the C++.
//! - The watcher does not call the adapter itself. The owner of the adapter
//!   calls [`SourceStreamToDataPipe::on_data_pipe_writable`] when the watcher
//!   fires, as it does for `DataPipeToSourceStream::on_readable`.
//! - The `FeatureList` is given to [`SourceStreamToDataPipe::new`], since the
//!   C++ reads it from a global.
//! - The transferred byte count is a `u64` in place of `base::ByteSize`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use net_base_s2::net_error_list::{ERR_ABORTED, ERR_IO_PENDING, OK};
use net_base_s4::io_buffer::IOBuffer;
use net_url_request_s3::source_stream::SourceStream;
use services_network_s4::data_pipe_to_source_stream::{MojoResult, SimpleWatcher};

use crate::net_adapters::{
    begin_write, DataPipeProducerHandle, NetToMojoIOBuffer, NetToMojoPendingBuffer,
    StagingBufferPool,
};

/// `SourceStreamToDataPipe::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    None,
    BeginWrite,
    BeginWriteComplete,
    ReadData,
    ReadDataComplete,
}

/// The state of an adapter, shared with the callbacks of the source stream.
struct Inner {
    /// `next_state_`.
    next_state: State,
    /// `source_`. Taken out while `read` runs.
    source: Option<Box<dyn SourceStream>>,
    /// `dest_`. Moved into the pending write while a write is in progress.
    dest: Option<Box<dyn DataPipeProducerHandle>>,
    /// `completion_callback_`.
    completion_callback: Option<Box<dyn FnOnce(i32)>>,
    /// `transferred_bytes_`.
    transferred_bytes: u64,
    /// `pending_write_`.
    pending_write: Option<Rc<NetToMojoPendingBuffer>>,
    /// `staging_buffer_pool_`.
    staging_buffer_pool: Rc<StagingBufferPool>,
    /// `writable_handle_watcher_`.
    writable_handle_watcher: Box<dyn SimpleWatcher>,
    /// The features that `begin_write` reads.
    features: FeatureList,
}

/// `network::SourceStreamToDataPipe`: reads out the data of a source stream and
/// writes it into a data pipe.
pub struct SourceStreamToDataPipe {
    inner: Rc<RefCell<Inner>>,
}

impl SourceStreamToDataPipe {
    /// The constructor. `handle_watcher` must already watch `dest` for
    /// writability, as the C++ constructor calls `Watch` on it.
    pub fn new(
        source: Box<dyn SourceStream>,
        dest: Box<dyn DataPipeProducerHandle>,
        handle_watcher: Box<dyn SimpleWatcher>,
        features: FeatureList,
    ) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                next_state: State::None,
                source: Some(source),
                dest: Some(dest),
                completion_callback: None,
                transferred_bytes: 0,
                pending_write: None,
                staging_buffer_pool: StagingBufferPool::new(),
                writable_handle_watcher: handle_watcher,
                features,
            })),
        }
    }

    /// `Start(completion_callback)`: starts reading the source. The callback
    /// runs once, with the result of the copy. It does not run from within
    /// `start` when the copy is still pending.
    pub fn start(&self, completion_callback: Box<dyn FnOnce(i32)>) {
        {
            let mut inner = self.inner.borrow_mut();
            inner.completion_callback = Some(completion_callback);
            inner.next_state = State::BeginWrite;
        }
        let result = do_loop(&self.inner, OK);
        if result != ERR_IO_PENDING {
            cleanup_and_run_callback(&self.inner, result);
        }
    }

    /// `TransferredBytes()`: the number of bytes that were written to the pipe.
    pub fn transferred_bytes(&self) -> u64 {
        self.inner.borrow().transferred_bytes
    }

    /// `OnDataPipeWritable(result)`. The owner calls this when the watcher
    /// fires. `result` is [`MojoResult::Ok`] when the pipe is writable, or
    /// [`MojoResult::FailedPrecondition`] when the consumer is gone.
    ///
    /// # Panics
    ///
    /// Panics if the adapter is not waiting for writability, or if `result` is
    /// [`MojoResult::ShouldWait`], as the `CHECK`s of the C++ do.
    pub fn on_data_pipe_writable(&self, result: MojoResult) {
        on_writable(&self.inner, result);
    }
}

/// `DoLoop(result)`: runs states until one of them is pending.
fn do_loop(inner: &Rc<RefCell<Inner>>, result: i32) -> i32 {
    let mut rv = result;
    loop {
        let state = {
            let mut i = inner.borrow_mut();
            let state = i.next_state;
            i.next_state = State::None;
            state
        };
        rv = match state {
            State::BeginWrite => {
                assert_eq!(rv, OK, "CHECK_EQ(rv, net::OK)");
                do_begin_write(inner)
            }
            State::BeginWriteComplete => do_begin_write_complete(inner, rv),
            State::ReadData => {
                assert_eq!(rv, OK, "CHECK_EQ(rv, net::OK)");
                do_read_data(inner)
            }
            State::ReadDataComplete => do_read_data_complete(inner, rv),
            // NOTREACHED() "bad state": there is no state to run.
            State::None => return rv,
        };
        let next = inner.borrow().next_state;
        if rv == ERR_IO_PENDING || next == State::None {
            return rv;
        }
    }
}

/// `DoBeginWrite()`.
fn do_begin_write(inner: &Rc<RefCell<Inner>>) -> i32 {
    let mut guard = inner.borrow_mut();
    let i = &mut *guard;
    debug_assert!(i.pending_write.is_none(), "DCHECK(!pending_write_)");
    i.next_state = State::BeginWriteComplete;
    let result = begin_write(
        &mut i.dest,
        &mut i.pending_write,
        Some(&i.staging_buffer_pool),
        &i.features,
    );
    match result {
        MojoResult::Ok => OK,
        MojoResult::ShouldWait => {
            // The pipe is full, so wait until it has more space.
            i.writable_handle_watcher.arm_or_notify();
            ERR_IO_PENDING
        }
        // The consumer handle of the pipe has been closed.
        MojoResult::FailedPrecondition => ERR_ABORTED,
    }
}

/// `DoBeginWriteComplete(result)`.
fn do_begin_write_complete(inner: &Rc<RefCell<Inner>>, result: i32) -> i32 {
    let mut i = inner.borrow_mut();
    i.next_state = if result == OK {
        State::ReadData
    } else {
        State::None
    };
    result
}

/// `DoReadData()`: starts a read of the source into the pending write.
fn do_read_data(inner: &Rc<RefCell<Inner>>) -> i32 {
    let pending = inner.borrow().pending_write.clone();
    let Some(pending) = pending else {
        panic!("CHECK failed: pending_write_");
    };
    let source = inner.borrow_mut().source.take();
    let Some(mut source) = source else {
        panic!("CHECK failed: source_");
    };
    let num_bytes = i32::try_from(pending.size()).unwrap_or(i32::MAX);
    inner.borrow_mut().next_state = State::ReadDataComplete;

    let buffer: Rc<dyn IOBuffer> = Rc::new(NetToMojoIOBuffer::new(pending, 0));
    let weak: Weak<RefCell<Inner>> = Rc::downgrade(inner);
    let callback: Box<dyn FnOnce(i32)> = Box::new(move |result: i32| {
        if let Some(inner) = weak.upgrade() {
            did_read(&inner, result);
        }
    });
    // The source is taken out of the state for the call, so the state is not
    // borrowed while `read` runs. The source must not run `callback` inside
    // `read`: the source is missing then, see the notes in lib.rs.
    let result = source.read(buffer, num_bytes, callback);
    inner.borrow_mut().source = Some(source);
    result
}

/// `DidRead(result)`: the read of the source completed.
fn did_read(inner: &Rc<RefCell<Inner>>, result: i32) {
    assert_eq!(
        inner.borrow().next_state,
        State::ReadDataComplete,
        "CHECK_EQ(next_state_, kReadDataComplete)"
    );
    on_io_complete(inner, result);
}

/// `OnIOComplete(result)`.
fn on_io_complete(inner: &Rc<RefCell<Inner>>, result: i32) {
    let result = do_loop(inner, result);
    if result != ERR_IO_PENDING {
        cleanup_and_run_callback(inner, result);
    }
}

/// `DoReadDataComplete(result)`: commits the bytes that the read gave.
fn do_read_data_complete(inner: &Rc<RefCell<Inner>>, result: i32) -> i32 {
    let mut i = inner.borrow_mut();
    let pending = i.pending_write.take();
    debug_assert!(pending.is_some(), "DCHECK(pending_write_)");
    let Some(pending) = pending else {
        return result;
    };
    if result <= 0 {
        // An error, or the end of the stream. Completing with 0 bytes closes
        // the data pipe.
        drop(pending.complete(0));
        return result;
    }
    let dest = pending.complete(u32::try_from(result).unwrap_or(0));
    drop(pending);
    i.dest = Some(dest);
    i.transferred_bytes += u64::try_from(result).unwrap_or(0);

    // Do not read once more just to find out that there is no more data.
    if i.source
        .as_ref()
        .is_some_and(|source| source.may_have_more_bytes())
    {
        i.next_state = State::BeginWrite;
    }
    OK
}

/// `OnDataPipeWritable(mojo_result)`.
fn on_writable(inner: &Rc<RefCell<Inner>>, result: MojoResult) {
    assert_eq!(
        inner.borrow().next_state,
        State::BeginWriteComplete,
        "CHECK_EQ(next_state_, kBeginWriteComplete)"
    );
    assert!(
        matches!(result, MojoResult::Ok | MojoResult::FailedPrecondition),
        "CHECK: the pipe is writable or its consumer is gone"
    );
    let rv = match result {
        MojoResult::Ok => {
            // When the pipe is writable, call `begin_write` again.
            inner.borrow_mut().next_state = State::BeginWrite;
            OK
        }
        _ => ERR_ABORTED,
    };
    on_io_complete(inner, rv);
}

/// `CleanupAndRunCallback(result)`: releases the pipe and the watcher, so that
/// the adapter is never called again, and then runs the completion callback.
fn cleanup_and_run_callback(inner: &Rc<RefCell<Inner>>, result: i32) {
    let callback = {
        let mut i = inner.borrow_mut();
        i.writable_handle_watcher.cancel();
        i.pending_write = None;
        i.staging_buffer_pool.reset();
        i.dest = None;
        i.completion_callback.take()
    };
    // The callback runs after the borrow ends, since it may call back in.
    let Some(callback) = callback else {
        panic!("CHECK failed: completion_callback_");
    };
    callback(result);
}
