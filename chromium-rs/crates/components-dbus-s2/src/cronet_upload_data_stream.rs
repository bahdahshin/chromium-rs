// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/cronet/cronet_upload_data_stream.h` and
//! `components/cronet/cronet_upload_data_stream.cc`.
//!
//! The stream gives each read and each rewind to a [`Delegate`]. The delegate
//! answers later, through a [`WeakCronetUploadDataStream`], which completes the
//! read or the rewind that is pending.
//!
//! Differences from the C++:
//!
//! - The base class `net::UploadDataStream` is not used. Its pending callback
//!   is private to it, so a reply from the delegate cannot complete it. The
//!   base state (size, position, end of stream, initialization and the pending
//!   callback) is kept in this module, with the steps of the base class in the
//!   same order. This is the same choice that `services-network-s1` makes for
//!   its upload stream.
//! - The net log events of the base class are not written.
//! - The stream owns its delegate as a `Box`. The C++ raw pointer is not owned,
//!   and `on_upload_data_stream_destroyed` takes the box, so the delegate still
//!   destroys itself.
//! - A read hands the delegate an `Rc<dyn IOBuffer>`. The delegate fills it
//!   with [`IOBuffer::fill`] when the data arrives.
//! - The delegate is called without any `RefCell` borrow held. A call takes the
//!   delegate out of the stream while it runs, and puts it back afterwards.
//! - The callbacks of the base class run after the borrow of the state is
//!   released.
//! - `CHECK` is `assert!`. `DCHECK` is `debug_assert!`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use net_base_s2::net_error_list::{Error, ERR_IO_PENDING, OK};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::io_buffer::IOBuffer;
use net_base_s4::upload_progress::UploadProgress;

/// `CronetUploadDataStream::Delegate`.
pub trait Delegate {
    /// `InitializeOnNetworkThread`. Called once before the other methods, when
    /// no weak reference to the stream is alive. The delegate keeps the handle
    /// as long as it may answer.
    fn initialize_on_network_thread(&mut self, upload_data_stream: WeakCronetUploadDataStream);

    /// `Read`. The delegate answers later with
    /// [`WeakCronetUploadDataStream::on_read_success`], or fails the request.
    /// It is only called when no other read or rewind is pending.
    fn read(&mut self, buffer: Rc<dyn IOBuffer>, buf_len: i32);

    /// `Rewind`. The delegate answers later with
    /// [`WeakCronetUploadDataStream::on_rewind_success`]. It is not called when
    /// the stream is already at its start, and only when no other read or
    /// rewind is pending.
    fn rewind(&mut self);

    /// `OnUploadDataStreamDestroyed`. May be called while a read or a rewind is
    /// pending. The delegate takes the box, so it destroys itself when this
    /// returns.
    fn on_upload_data_stream_destroyed(self: Box<Self>);
}

/// The state of the stream. The delegate reaches it through a weak reference.
struct Core {
    /// `size_`: the size of the upload, or -1 if it is chunked.
    size: i64,
    // The state of `net::UploadDataStream`.
    is_chunked: bool,
    total_size: u64,
    current_position: u64,
    initialized_successfully: bool,
    is_eof: bool,
    /// The callback of the pending init or read.
    callback: Option<CompletionOnceCallback>,
    // The state of `CronetUploadDataStream`.
    /// True if `read_internal` has been called, the read has not completed, and
    /// there has been no `reset_internal` since.
    waiting_on_read: bool,
    /// True if a read is in progress. It is only set to false once the read
    /// completes, even if `reset_internal` has been called since.
    read_in_progress: bool,
    /// True if `init_internal` has been called, the rewind has not completed,
    /// and there has been no `reset_internal` since.
    waiting_on_rewind: bool,
    /// True if a rewind is in progress.
    rewind_in_progress: bool,
    /// False once a read starts, true when a rewind completes.
    at_front_of_stream: bool,
    /// `delegate_`. It is `None` only while a call to it is running, and after
    /// the stream has been destroyed.
    delegate: Option<Box<dyn Delegate>>,
}

impl Core {
    /// `UploadDataStream::OnInitCompleted`. Returns the pending callback, which
    /// the caller runs after the borrow of the state has ended.
    fn on_init_completed(&mut self, result: Error) -> Option<CompletionOnceCallback> {
        debug_assert_ne!(ERR_IO_PENDING, result);
        debug_assert!(!self.initialized_successfully);
        debug_assert_eq!(0, self.current_position);
        debug_assert!(!self.is_eof);

        if result == OK {
            self.initialized_successfully = true;
            if !self.is_chunked && self.total_size == 0 {
                self.is_eof = true;
            }
        }
        self.callback.take()
    }

    /// `UploadDataStream::OnReadCompleted`. Returns the pending callback.
    ///
    /// # Panics
    ///
    /// If the position goes past the size of a stream that is not chunked. The
    /// C++ `CHECK_LE` does the same.
    fn on_read_completed(&mut self, result: Error) -> Option<CompletionOnceCallback> {
        debug_assert!(self.initialized_successfully);
        debug_assert!(result != 0 || self.is_eof);
        debug_assert_ne!(ERR_IO_PENDING, result);

        if let Ok(read) = u64::try_from(result) {
            if read > 0 {
                self.current_position = self.current_position.saturating_add(read);
                if !self.is_chunked {
                    assert!(self.current_position <= self.total_size);
                    if self.current_position == self.total_size {
                        self.is_eof = true;
                    }
                }
            }
        }
        self.callback.take()
    }

    /// `UploadDataStream::SetIsFinalChunk`.
    fn set_is_final_chunk(&mut self) {
        debug_assert!(self.initialized_successfully);
        debug_assert!(self.is_chunked);
        debug_assert!(!self.is_eof);
        self.is_eof = true;
    }
}

/// Calls the delegate without a borrow of the state held. The delegate is taken
/// out of the stream for the call, and put back afterwards.
fn call_delegate(core: &Rc<RefCell<Core>>, call: impl FnOnce(&mut dyn Delegate)) {
    let delegate = core.borrow_mut().delegate.take();
    if let Some(mut delegate) = delegate {
        call(delegate.as_mut());
        core.borrow_mut().delegate = Some(delegate);
    }
}

/// `CronetUploadDataStream::StartRewind`. The caller calls the delegate's
/// `rewind` after the borrow has ended.
fn start_rewind(core: &mut Core) {
    debug_assert!(!core.waiting_on_read);
    debug_assert!(!core.read_in_progress);
    debug_assert!(core.waiting_on_rewind);
    debug_assert!(!core.rewind_in_progress);
    debug_assert!(!core.at_front_of_stream);

    core.rewind_in_progress = true;
}

/// `CronetUploadDataStream::InitInternal`.
fn init_internal(core: &Rc<RefCell<Core>>) -> Error {
    // The delegate is initialized when no weak reference is alive, as the C++
    // `HasWeakPtrs` check does.
    if Rc::weak_count(core) == 0 {
        let handle = WeakCronetUploadDataStream {
            core: Rc::downgrade(core),
        };
        call_delegate(core, |delegate| {
            delegate.initialize_on_network_thread(handle);
        });
    }

    let rewind_now = {
        let mut c = core.borrow_mut();
        // Set size of non-chunked uploads.
        if c.size >= 0 {
            debug_assert!(!c.initialized_successfully);
            debug_assert!(!c.is_chunked);
            c.total_size = u64::try_from(c.size).unwrap_or(0);
        }

        // If already at the front of the stream, nothing to do.
        if c.at_front_of_stream {
            debug_assert!(!c.read_in_progress);
            debug_assert!(!c.rewind_in_progress);
            return OK;
        }

        // Otherwise, the request is now waiting for the stream to be rewound.
        c.waiting_on_rewind = true;

        // Start rewinding the stream if no operation is in progress.
        if !c.read_in_progress && !c.rewind_in_progress {
            start_rewind(&mut c);
            true
        } else {
            false
        }
    };
    if rewind_now {
        call_delegate(core, |delegate| delegate.rewind());
    }
    ERR_IO_PENDING
}

/// `CronetUploadDataStream::ReadInternal`.
fn read_internal(core: &Rc<RefCell<Core>>, buf: Rc<dyn IOBuffer>, buf_len: i32) -> Error {
    {
        let mut c = core.borrow_mut();
        // All pending operations should have completed before a read can start.
        debug_assert!(!c.waiting_on_read);
        debug_assert!(!c.read_in_progress);
        debug_assert!(!c.waiting_on_rewind);
        debug_assert!(!c.rewind_in_progress);
        debug_assert!(buf_len > 0);

        c.read_in_progress = true;
        c.waiting_on_read = true;
        c.at_front_of_stream = false;
    }
    call_delegate(core, |delegate| delegate.read(buf, buf_len));
    ERR_IO_PENDING
}

/// `CronetUploadDataStream::ResetInternal`. The active operation, if any,
/// continues.
fn reset_internal(core: &mut Core) {
    core.waiting_on_read = false;
    core.waiting_on_rewind = false;
}

/// `CronetUploadDataStream::OnReadSuccess`.
///
/// # Panics
///
/// If the position of a stream that is not chunked goes past its size.
fn read_success(core: &Rc<RefCell<Core>>, bytes_read: i32, final_chunk: bool) {
    let (completion, rewind_now) = {
        let mut c = core.borrow_mut();
        debug_assert!(c.read_in_progress);
        debug_assert!(!c.rewind_in_progress);
        debug_assert!(bytes_read > 0 || (final_chunk && bytes_read == 0));
        if !c.is_chunked {
            debug_assert!(!final_chunk);
        }

        c.read_in_progress = false;

        if c.waiting_on_rewind {
            debug_assert!(!c.waiting_on_read);
            // Since a read just completed, the stream can't be at the front.
            start_rewind(&mut c);
            (None, true)
        } else if !c.waiting_on_read {
            // ResetInternal has been called, but the stream still waits for
            // InitInternal, or nothing waits at all.
            (None, false)
        } else {
            c.waiting_on_read = false;
            if final_chunk {
                c.set_is_final_chunk();
            }
            (c.on_read_completed(bytes_read), false)
        }
    };
    if rewind_now {
        call_delegate(core, |delegate| delegate.rewind());
    }
    if let Some(callback) = completion {
        callback(bytes_read);
    }
}

/// `CronetUploadDataStream::OnRewindSuccess`.
fn rewind_success(core: &Rc<RefCell<Core>>) {
    let completion = {
        let mut c = core.borrow_mut();
        debug_assert!(!c.waiting_on_read);
        debug_assert!(!c.read_in_progress);
        debug_assert!(c.rewind_in_progress);
        debug_assert!(!c.at_front_of_stream);

        c.rewind_in_progress = false;
        c.at_front_of_stream = true;

        // ResetInternal may have been called since the rewind started, but
        // InitInternal has not been.
        if !c.waiting_on_rewind {
            None
        } else {
            c.waiting_on_rewind = false;
            c.on_init_completed(OK)
        }
    };
    if let Some(callback) = completion {
        callback(OK);
    }
}

/// `CronetUploadDataStream`, a `net::UploadDataStream` whose reads and rewinds
/// the delegate performs.
pub struct CronetUploadDataStream {
    core: Rc<RefCell<Core>>,
}

impl CronetUploadDataStream {
    /// Creates the stream. `size` is the size of the upload, or -1 if it is
    /// chunked.
    pub fn new(delegate: Box<dyn Delegate>, size: i64) -> Self {
        let core = Core {
            size,
            is_chunked: size < 0,
            total_size: 0,
            current_position: 0,
            initialized_successfully: false,
            is_eof: false,
            callback: None,
            waiting_on_read: false,
            read_in_progress: false,
            waiting_on_rewind: false,
            rewind_in_progress: false,
            at_front_of_stream: true,
            delegate: Some(delegate),
        };
        Self {
            core: Rc::new(RefCell::new(core)),
        }
    }

    /// `UploadDataStream::Init`. `callback` is kept when the result is
    /// `ERR_IO_PENDING`.
    pub fn init(&self, callback: Option<CompletionOnceCallback>) -> Error {
        self.reset();
        debug_assert!(!self.core.borrow().initialized_successfully);
        debug_assert!(self.core.borrow().callback.is_none());

        let result = init_internal(&self.core);
        if result == ERR_IO_PENDING {
            self.core.borrow_mut().callback = callback;
        } else {
            let completion = self.core.borrow_mut().on_init_completed(result);
            if let Some(callback) = completion {
                callback(result);
            }
        }
        result
    }

    /// `UploadDataStream::Read`. `callback` is kept when the result is
    /// `ERR_IO_PENDING`. At the end of the stream the result is 0, and the
    /// delegate is not called.
    pub fn read(
        &self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: Option<CompletionOnceCallback>,
    ) -> Error {
        debug_assert!(self.core.borrow().initialized_successfully);
        debug_assert!(buf_len > 0);

        let is_eof = self.core.borrow().is_eof;
        let result = if is_eof {
            0
        } else {
            read_internal(&self.core, buf, buf_len)
        };
        if result == ERR_IO_PENDING {
            self.core.borrow_mut().callback = callback;
        } else {
            let completion = self.core.borrow_mut().on_read_completed(result);
            if let Some(callback) = completion {
                callback(result);
            }
        }
        result
    }

    /// `UploadDataStream::IsEOF`.
    pub fn is_eof(&self) -> bool {
        let c = self.core.borrow();
        debug_assert!(c.initialized_successfully);
        debug_assert!(c.is_chunked || c.is_eof == (c.current_position == c.total_size));
        c.is_eof
    }

    /// `UploadDataStream::Reset`. A pending callback is dropped, and the stream
    /// is not at its start until it is initialized again.
    pub fn reset(&self) {
        let pending = {
            let mut c = self.core.borrow_mut();
            let pending = c.callback.take();
            c.current_position = 0;
            c.initialized_successfully = false;
            c.is_eof = false;
            c.total_size = 0;
            reset_internal(&mut c);
            pending
        };
        // The callback is dropped outside the borrow, since dropping it may run code.
        drop(pending);
    }

    /// `UploadDataStream::GetUploadProgress`. While initialization or rewinding
    /// is in progress, this is empty.
    pub fn get_upload_progress(&self) -> UploadProgress {
        let c = self.core.borrow();
        if !c.initialized_successfully {
            return UploadProgress::new();
        }
        UploadProgress::from_position_and_size(c.current_position, c.total_size)
    }

    /// `CronetUploadDataStream::OnReadSuccess`. Called by the delegate, for the
    /// read that is pending.
    ///
    /// # Panics
    ///
    /// If the position of a stream that is not chunked goes past its size.
    pub fn on_read_success(&self, bytes_read: i32, final_chunk: bool) {
        read_success(&self.core, bytes_read, final_chunk);
    }

    /// `CronetUploadDataStream::OnRewindSuccess`. Called by the delegate, for the
    /// rewind that is pending.
    pub fn on_rewind_success(&self) {
        rewind_success(&self.core);
    }
}

impl Drop for CronetUploadDataStream {
    fn drop(&mut self) {
        let delegate = self.core.borrow_mut().delegate.take();
        if let Some(delegate) = delegate {
            delegate.on_upload_data_stream_destroyed();
        }
    }
}

/// `base::WeakPtr<CronetUploadDataStream>`. Its calls do nothing once the stream
/// has been destroyed.
#[derive(Clone)]
pub struct WeakCronetUploadDataStream {
    core: Weak<RefCell<Core>>,
}

impl WeakCronetUploadDataStream {
    /// `OnReadSuccess`, if the stream is alive.
    ///
    /// # Panics
    ///
    /// If the position of a stream that is not chunked goes past its size.
    pub fn on_read_success(&self, bytes_read: i32, final_chunk: bool) {
        if let Some(core) = self.core.upgrade() {
            read_success(&core, bytes_read, final_chunk);
        }
    }

    /// `OnRewindSuccess`, if the stream is alive.
    pub fn on_rewind_success(&self) {
        if let Some(core) = self.core.upgrade() {
            rewind_success(&core);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s4::io_buffer::FillOnceIOBuffer;

    /// What the fake delegate has been asked, and the weak handles that it keeps.
    #[derive(Default)]
    struct Calls {
        handles: Vec<WeakCronetUploadDataStream>,
        reads: Vec<(Rc<dyn IOBuffer>, i32)>,
        rewinds: usize,
        destroyed: bool,
    }

    /// A delegate that records its calls and answers none of them.
    struct FakeDelegate {
        calls: Rc<RefCell<Calls>>,
    }

    impl Delegate for FakeDelegate {
        fn initialize_on_network_thread(&mut self, upload_data_stream: WeakCronetUploadDataStream) {
            self.calls.borrow_mut().handles.push(upload_data_stream);
        }

        fn read(&mut self, buffer: Rc<dyn IOBuffer>, buf_len: i32) {
            self.calls.borrow_mut().reads.push((buffer, buf_len));
        }

        fn rewind(&mut self) {
            self.calls.borrow_mut().rewinds += 1;
        }

        fn on_upload_data_stream_destroyed(self: Box<Self>) {
            self.calls.borrow_mut().destroyed = true;
        }
    }

    fn stream(size: i64) -> (CronetUploadDataStream, Rc<RefCell<Calls>>) {
        let calls = Rc::new(RefCell::new(Calls::default()));
        let delegate = FakeDelegate {
            calls: Rc::clone(&calls),
        };
        (CronetUploadDataStream::new(Box::new(delegate), size), calls)
    }

    /// A callback that records its result.
    fn recorder() -> (Rc<RefCell<Vec<i32>>>, CompletionOnceCallback) {
        let results = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&results);
        (
            results,
            Box::new(move |result| sink.borrow_mut().push(result)),
        )
    }

    /// The handle that the delegate got at its initialization.
    fn handle(calls: &Rc<RefCell<Calls>>) -> WeakCronetUploadDataStream {
        calls.borrow().handles[0].clone()
    }

    #[test]
    fn empty_upload_is_at_eof_after_init() {
        let (stream, calls) = stream(0);
        assert_eq!(stream.init(None), OK);
        assert!(stream.is_eof());
        assert_eq!(calls.borrow().handles.len(), 1);

        // At the end of the stream a read gives 0 and does not call the delegate.
        let (results, callback) = recorder();
        let buf: Rc<dyn IOBuffer> = Rc::new(FillOnceIOBuffer::new(1));
        assert_eq!(stream.read(buf, 1, Some(callback)), 0);
        assert!(calls.borrow().reads.is_empty());
        assert!(results.borrow().is_empty());
    }

    #[test]
    fn delegate_is_initialized_while_no_weak_handle_is_alive() {
        let (stream, calls) = stream(0);
        assert_eq!(stream.init(None), OK);
        stream.reset();
        assert_eq!(stream.init(None), OK);
        // The delegate keeps its handle, so it is not initialized again.
        assert_eq!(calls.borrow().handles.len(), 1);

        // Without a handle, the next init initializes the delegate again.
        calls.borrow_mut().handles.clear();
        stream.reset();
        assert_eq!(stream.init(None), OK);
        assert_eq!(calls.borrow().handles.len(), 1);
    }

    #[test]
    fn read_completes_with_the_data_the_delegate_fills() {
        let (stream, calls) = stream(4);
        assert_eq!(stream.init(None), OK);

        let (results, callback) = recorder();
        let buffer = Rc::new(FillOnceIOBuffer::new(4));
        let shared: Rc<dyn IOBuffer> = buffer.clone();
        assert_eq!(stream.read(shared, 4, Some(callback)), ERR_IO_PENDING);
        assert_eq!(calls.borrow().reads.len(), 1);
        assert_eq!(calls.borrow().reads[0].1, 4);
        assert!(results.borrow().is_empty());

        // The delegate fills the buffer, then answers.
        assert!(buffer.fill(b"abcd"));
        handle(&calls).on_read_success(4, false);
        assert_eq!(*results.borrow(), vec![4]);
        assert_eq!(buffer.span(), &b"abcd"[..]);
        assert!(stream.is_eof());
        let progress = stream.get_upload_progress();
        assert_eq!(progress.position(), 4);
        assert_eq!(progress.size(), 4);
    }

    #[test]
    fn chunked_final_chunk_ends_the_stream() {
        let (stream, calls) = stream(-1);
        assert_eq!(stream.init(None), OK);
        assert!(!stream.is_eof());

        let (results, callback) = recorder();
        let buffer: Rc<dyn IOBuffer> = Rc::new(FillOnceIOBuffer::new(8));
        assert_eq!(stream.read(buffer, 8, Some(callback)), ERR_IO_PENDING);
        handle(&calls).on_read_success(3, false);
        assert_eq!(*results.borrow(), vec![3]);
        assert!(!stream.is_eof());

        let (results, callback) = recorder();
        let buffer: Rc<dyn IOBuffer> = Rc::new(FillOnceIOBuffer::new(8));
        assert_eq!(stream.read(buffer, 8, Some(callback)), ERR_IO_PENDING);
        handle(&calls).on_read_success(0, true);
        assert_eq!(*results.borrow(), vec![0]);
        assert!(stream.is_eof());
        assert_eq!(stream.get_upload_progress().position(), 3);
    }

    #[test]
    fn reset_drops_the_pending_read_and_a_late_reply_does_nothing() {
        let (stream, calls) = stream(4);
        assert_eq!(stream.init(None), OK);

        let (results, callback) = recorder();
        let buffer: Rc<dyn IOBuffer> = Rc::new(FillOnceIOBuffer::new(4));
        assert_eq!(stream.read(buffer, 4, Some(callback)), ERR_IO_PENDING);
        stream.reset();
        assert!(results.borrow().is_empty());

        // The late reply completes nothing, and the callback is already gone.
        handle(&calls).on_read_success(4, false);
        assert!(results.borrow().is_empty());
        assert_eq!(calls.borrow().rewinds, 0);

        // The stream was read from, so it is rewound before the next init.
        let (init_results, init_callback) = recorder();
        assert_eq!(stream.init(Some(init_callback)), ERR_IO_PENDING);
        assert_eq!(calls.borrow().rewinds, 1);
        handle(&calls).on_rewind_success();
        assert_eq!(*init_results.borrow(), vec![OK]);
        assert!(!stream.is_eof());
    }

    #[test]
    fn rewind_waits_for_the_pending_read() {
        let (stream, calls) = stream(4);
        assert_eq!(stream.init(None), OK);

        let (read_results, read_callback) = recorder();
        let buffer: Rc<dyn IOBuffer> = Rc::new(FillOnceIOBuffer::new(4));
        assert_eq!(stream.read(buffer, 4, Some(read_callback)), ERR_IO_PENDING);
        stream.reset();

        // The read is still in progress, so the rewind does not start.
        let (init_results, init_callback) = recorder();
        assert_eq!(stream.init(Some(init_callback)), ERR_IO_PENDING);
        assert_eq!(calls.borrow().rewinds, 0);

        // The read ends. Its callback was dropped by the reset, and the rewind starts.
        handle(&calls).on_read_success(2, false);
        assert!(read_results.borrow().is_empty());
        assert_eq!(calls.borrow().rewinds, 1);
        assert!(init_results.borrow().is_empty());

        handle(&calls).on_rewind_success();
        assert_eq!(*init_results.borrow(), vec![OK]);
        // The position is still at the start, since the read was dropped.
        assert_eq!(stream.get_upload_progress().position(), 0);
    }

    #[test]
    fn destroyed_stream_notifies_the_delegate_and_ignores_late_replies() {
        let (stream, calls) = stream(4);
        assert_eq!(stream.init(None), OK);

        let (results, callback) = recorder();
        let buffer: Rc<dyn IOBuffer> = Rc::new(FillOnceIOBuffer::new(4));
        assert_eq!(stream.read(buffer, 4, Some(callback)), ERR_IO_PENDING);
        let late = handle(&calls);

        drop(stream);
        assert!(calls.borrow().destroyed);
        late.on_read_success(4, false);
        late.on_rewind_success();
        assert!(results.borrow().is_empty());
    }
}
