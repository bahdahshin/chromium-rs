// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/socket_bio_adapter.h` and
//! `net/socket/socket_bio_adapter.cc`.
//!
//! The adapter turns the asynchronous [`StreamSocket`] into the retry model of
//! a BIO. The BIO calls are [`SocketBioHandle::read`], [`SocketBioHandle::write`]
//! and [`SocketBioHandle::ctrl`]. The BoringSSL binding calls them from its own
//! `BIO_METHOD`, and maps [`BioError`] to `BIO_set_retry_read`,
//! `BIO_set_retry_write` and the `-1` return. A handle that outlives its adapter
//! fails with `ERR_UNEXPECTED`, as the C++ does after `BIO_set_data(nullptr)`.
//!
//! The adapter keeps its state in an `Rc<RefCell<..>>`. Socket callbacks hold
//! only a `Weak`. No borrow of that state is held while the socket or the
//! delegate is called. The socket's own `RefCell` is borrowed only for the call
//! into the socket.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use net_base_s2::net_error_list::{
    Error, ERR_CONNECTION_CLOSED, ERR_IO_PENDING, ERR_READ_IF_READY_NOT_IMPLEMENTED,
    ERR_UNEXPECTED, OK,
};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::io_buffer::{FillOnceIOBuffer, IOBuffer, VectorIOBuffer};
use net_cert_s4::openssl_ssl_util::{open_ssl_put_net_error, OpenSslErrorQueue};
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};
use net_socket_s1::stream_socket::StreamSocket;

/// The traffic annotation of the writes. Its policy text is not kept: the tag
/// is the same, and the text is used only by the annotation tooling.
const TRAFFIC_ANNOTATION: NetworkTrafficAnnotationTag =
    define_network_traffic_annotation(StringLiteralToHash::new("socket_bio_adapter"), "");

/// The delegate of a [`SocketBIOAdapter`]. The BIO assumes external knowledge of
/// when to retry, which is signalled here from the socket's callbacks.
///
/// The methods are called only from a posted task or from a socket callback.
pub trait SocketBioDelegate {
    /// Called when the BIO is ready to handle BIO_read, after having previously
    /// been blocked.
    fn on_read_ready(&self);

    /// Called when the BIO is ready to handle BIO_write, after having previously
    /// been blocked.
    fn on_write_ready(&self);
}

/// The reason a BIO call returned -1 without an error on the stack, or the
/// error that was put on the stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BioError {
    /// BIO_read must be retried after the read is ready (`BIO_set_retry_read`).
    RetryRead,
    /// BIO_write must be retried after the write is ready (`BIO_set_retry_write`).
    RetryWrite,
    /// The error is on the OpenSSL error queue, or the adapter is gone.
    Failed,
}

/// The ring buffer of data to be written. Its bytes are `data`, and `offset` is
/// where the ring starts. This is the `GrowableIOBuffer` of the C++.
#[derive(Debug, Default)]
struct WriteRing {
    data: Vec<u8>,
    offset: usize,
}

impl WriteRing {
    fn new(capacity: usize) -> Self {
        Self {
            data: vec![0; capacity],
            offset: 0,
        }
    }

    /// The bytes from the offset to the end of the storage.
    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.offset)
    }
}

/// The state shared by the adapter, its BIO handles and its callbacks.
struct Inner {
    socket: Rc<RefCell<dyn StreamSocket>>,
    task_queue: TaskQueue,
    delegate: Weak<dyn SocketBioDelegate>,
    /// Becomes dead when the [`SocketBIOAdapter`] is dropped. The delegate is
    /// called while a callback holds `Inner` alive, so this is the test for
    /// whether the adapter still exists.
    owner_alive: std::rc::Weak<()>,

    read_buffer_capacity: i32,
    /// A buffer containing data from the most recent socket read. It is freed
    /// when unused.
    read_buffer: Option<Rc<FillOnceIOBuffer>>,
    /// The number of bytes of `read_buffer` consumed.
    read_offset: usize,
    /// The result of the most recent socket read. `ERR_IO_PENDING` while a
    /// socket read is in progress, an error if the read failed, otherwise the
    /// number of bytes in the buffer (zero if empty).
    read_result: i32,

    write_buffer_capacity: i32,
    write_buffer: Option<WriteRing>,
    /// The number of bytes of data in `write_buffer`.
    write_buffer_used: usize,
    /// The most recent socket write error. `ERR_IO_PENDING` while a socket write
    /// is in progress, `OK` if none is in progress and none has failed.
    write_error: i32,
}

/// An adapter to convert between [`StreamSocket`] and BIO I/O models.
///
/// Reads and writes are described in the module documentation.
pub struct SocketBIOAdapter {
    shared: Rc<RefCell<Inner>>,
    /// Held only to be dropped. The callbacks watch it to see whether the
    /// adapter still exists.
    _owner: Rc<()>,
}

impl SocketBIOAdapter {
    /// Creates a new adapter for `socket`. The buffers hold at most
    /// `read_buffer_capacity` and `write_buffer_capacity` bytes. `delegate` is
    /// called only while it is alive. `task_queue` runs the posted calls to
    /// [`SocketBioDelegate::on_read_ready`], in place of the current thread's
    /// task runner of the C++.
    pub fn new(
        socket: Rc<RefCell<dyn StreamSocket>>,
        read_buffer_capacity: i32,
        write_buffer_capacity: i32,
        delegate: Weak<dyn SocketBioDelegate>,
        task_queue: TaskQueue,
    ) -> Self {
        let owner = Rc::new(());
        let shared = Rc::new(RefCell::new(Inner {
            socket,
            task_queue,
            delegate,
            owner_alive: Rc::downgrade(&owner),
            read_buffer_capacity,
            read_buffer: None,
            read_offset: 0,
            read_result: 0,
            write_buffer_capacity,
            write_buffer: None,
            write_buffer_used: 0,
            write_error: OK,
        }));
        Self {
            shared,
            _owner: owner,
        }
    }

    /// Returns the BIO handle of this adapter. The handle does not keep the
    /// adapter alive.
    pub fn bio(&self) -> SocketBioHandle {
        SocketBioHandle {
            adapter: Rc::downgrade(&self.shared),
        }
    }

    /// Returns true if any data has been read from the underlying socket, but
    /// not yet consumed by the BIO.
    pub fn has_pending_read_data(&self) -> bool {
        self.shared.borrow().read_result > 0
    }

    /// Returns the allocation size estimate in bytes.
    pub fn get_allocation_size(&self) -> usize {
        let s = self.shared.borrow();
        let mut buffer_size = 0;
        if s.read_buffer.is_some() {
            buffer_size += usize::try_from(s.read_buffer_capacity).unwrap_or(0);
        }
        if s.write_buffer.is_some() {
            buffer_size += usize::try_from(s.write_buffer_capacity).unwrap_or(0);
        }
        buffer_size
    }
}

/// The BIO of a [`SocketBIOAdapter`]. It holds the adapter only weakly.
#[derive(Clone, Debug)]
pub struct SocketBioHandle {
    adapter: Weak<RefCell<Inner>>,
}

impl std::fmt::Debug for Inner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SocketBIOAdapter")
            .field("read_result", &self.read_result)
            .field("write_error", &self.write_error)
            .finish_non_exhaustive()
    }
}

impl SocketBioHandle {
    /// `BIOReadWrapper`: reads into `out`. Returns the number of bytes read, or
    /// the reason it could not read.
    pub fn read(&self, queue: &dyn OpenSslErrorQueue, out: &mut [u8]) -> Result<usize, BioError> {
        match self.adapter() {
            Some(shared) => bio_read(&shared, queue, out),
            None => {
                put_net_error(queue, ERR_UNEXPECTED);
                Err(BioError::Failed)
            }
        }
    }

    /// `BIOWriteWrapper`: copies as much of `data` as fits. Returns the number
    /// of bytes copied, or the reason it could not copy.
    pub fn write(&self, queue: &dyn OpenSslErrorQueue, data: &[u8]) -> Result<usize, BioError> {
        match self.adapter() {
            Some(shared) => bio_write(&shared, queue, data),
            None => {
                put_net_error(queue, ERR_UNEXPECTED);
                Err(BioError::Failed)
            }
        }
    }

    /// `BIOCtrlWrapper`. `is_bio_ctrl_flush` is true when the command is
    /// `BIO_CTRL_FLUSH`. The binding compares the command with that constant.
    /// A flush returns 1. Every other command is not implemented and returns 0.
    pub fn ctrl(&self, is_bio_ctrl_flush: bool) -> i64 {
        if is_bio_ctrl_flush {
            1
        } else {
            0
        }
    }

    /// `GetAdapter`: the adapter, if it still exists.
    fn adapter(&self) -> Option<Rc<RefCell<Inner>>> {
        self.adapter.upgrade()
    }
}

/// The `read` callback of a BIO method. See [`SocketBioHandle::read`].
pub type BioReadFn =
    fn(&SocketBioHandle, &dyn OpenSslErrorQueue, &mut [u8]) -> Result<usize, BioError>;

/// The `write` callback of a BIO method. See [`SocketBioHandle::write`].
pub type BioWriteFn =
    fn(&SocketBioHandle, &dyn OpenSslErrorQueue, &[u8]) -> Result<usize, BioError>;

/// The `ctrl` callback of a BIO method. See [`SocketBioHandle::ctrl`].
pub type BioCtrlFn = fn(&SocketBioHandle, bool) -> i64;

/// The calls that build a BIO_METHOD: `BIO_meth_new`, `BIO_meth_set_write`,
/// `BIO_meth_set_read` and `BIO_meth_set_ctrl`. The BoringSSL binding implements
/// this trait over its own method type.
pub trait BioMethodRegistrar {
    /// The BIO_METHOD that the binding builds.
    type Method;

    /// `BIO_meth_new(0, nullptr)`. Returns `None` if BoringSSL fails.
    fn new_method(&mut self) -> Option<Self::Method>;

    /// `BIO_meth_set_write`. Returns false if BoringSSL fails.
    fn set_write(&mut self, method: &mut Self::Method, write: BioWriteFn) -> bool;

    /// `BIO_meth_set_read`. Returns false if BoringSSL fails.
    fn set_read(&mut self, method: &mut Self::Method, read: BioReadFn) -> bool;

    /// `BIO_meth_set_ctrl`. Returns false if BoringSSL fails.
    fn set_ctrl(&mut self, method: &mut Self::Method, ctrl: BioCtrlFn) -> bool;
}

/// `SocketBIOAdapter::BIOMethod()`: builds the BIO_METHOD with the callbacks of
/// [`SocketBioHandle`]. The registrations run in the order of the C++: write,
/// read, then ctrl.
///
/// The C++ caches the method in a function-local static. The binding does the
/// same with its own `OnceLock`, so this function runs once per process there.
///
/// # Panics
///
/// Panics if BoringSSL fails to create the method or to register a callback.
/// The C++ has `CHECK`s for these calls, and they fail in the same way.
pub fn build_bio_method<R: BioMethodRegistrar>(registrar: &mut R) -> R::Method {
    let mut method = registrar
        .new_method()
        .unwrap_or_else(|| panic!("BIO_meth_new failed"));
    assert!(
        registrar.set_write(&mut method, SocketBioHandle::write),
        "BIO_meth_set_write failed"
    );
    assert!(
        registrar.set_read(&mut method, SocketBioHandle::read),
        "BIO_meth_set_read failed"
    );
    assert!(
        registrar.set_ctrl(&mut method, SocketBioHandle::ctrl),
        "BIO_meth_set_ctrl failed"
    );
    method
}

/// `OpenSSLPutNetError(FROM_HERE, err)`.
fn put_net_error(queue: &dyn OpenSslErrorQueue, err: Error) {
    open_ssl_put_net_error(queue, file!(), line!() as i32, err);
}

/// The delegate, if it is still alive, for a call outside any borrow.
fn delegate_of(shared: &Rc<RefCell<Inner>>) -> Option<Rc<dyn SocketBioDelegate>> {
    shared.borrow().delegate.upgrade()
}

/// `SocketBIOAdapter::BIORead`.
fn bio_read(
    shared: &Rc<RefCell<Inner>>,
    queue: &dyn OpenSslErrorQueue,
    out: &mut [u8],
) -> Result<usize, BioError> {
    if out.is_empty() {
        return Ok(0);
    }

    // If there is no result available synchronously, report any write errors
    // that were observed. Otherwise the application may have encountered a
    // socket error while writing that would otherwise not be reported until the
    // application attempted to write again. See https://crbug.com/249848.
    let (write_error, read_result) = {
        let s = shared.borrow();
        (s.write_error, s.read_result)
    };
    if write_error != OK
        && write_error != ERR_IO_PENDING
        && (read_result == 0 || read_result == ERR_IO_PENDING)
    {
        put_net_error(queue, write_error);
        return Err(BioError::Failed);
    }

    if read_result == 0 {
        // Instantiate the read buffer and read from the socket. Although only
        // `out.len()` bytes were requested, the full buffer size is read. The
        // SSL layer reads the record header and body in separate reads to avoid
        // overreading, but issuing one is more efficient.
        let (socket, buffer, capacity) = {
            let mut s = shared.borrow_mut();
            assert!(s.read_buffer.is_none(), "read buffer already in use");
            assert_eq!(s.read_offset, 0, "read offset without a read buffer");
            let capacity = usize::try_from(s.read_buffer_capacity).unwrap_or(0);
            let buffer = Rc::new(FillOnceIOBuffer::new(capacity));
            s.read_buffer = Some(Rc::clone(&buffer));
            s.read_result = ERR_IO_PENDING;
            (Rc::clone(&s.socket), buffer, s.read_buffer_capacity)
        };
        let weak = Rc::downgrade(shared);
        let callback: CompletionOnceCallback = Box::new(move |result| {
            if let Some(shared) = weak.upgrade() {
                on_socket_read_if_ready_complete(&shared, result);
            }
        });
        let mut result = socket.borrow_mut().read_if_ready(
            Rc::clone(&buffer) as Rc<dyn IOBuffer>,
            capacity,
            callback,
        );
        if result == ERR_IO_PENDING {
            // The socket does not keep the buffer in this case.
            shared.borrow_mut().read_buffer = None;
        }
        if result == ERR_READ_IF_READY_NOT_IMPLEMENTED {
            let weak = Rc::downgrade(shared);
            let callback: CompletionOnceCallback = Box::new(move |result| {
                if let Some(shared) = weak.upgrade() {
                    on_socket_read_complete(&shared, result);
                }
            });
            result = socket.borrow_mut().read(
                Rc::clone(&buffer) as Rc<dyn IOBuffer>,
                capacity,
                callback,
            );
        }
        if result != ERR_IO_PENDING {
            // `handle_socket_read_result` sets `read_result` from `result`.
            handle_socket_read_result(shared, result);
        }
    }

    let read_result = shared.borrow().read_result;

    // There is a pending read. The caller retries when it completes.
    if read_result == ERR_IO_PENDING {
        return Err(BioError::RetryRead);
    }

    // If the last read failed, report the error.
    if read_result < 0 {
        put_net_error(queue, read_result);
        return Err(BioError::Failed);
    }

    // Report the result of the last read if non-empty.
    let read_result_s = usize::try_from(read_result).unwrap_or(0);
    let mut s = shared.borrow_mut();
    assert!(s.read_offset < read_result_s, "nothing left to read");
    let Some(buffer) = s.read_buffer.clone() else {
        // The buffer is kept while `read_result` is positive.
        return Err(BioError::Failed);
    };
    let start = s.read_offset;
    let count = out.len().min(read_result_s - start);
    let Some(src) = buffer.span().get(start..start + count) else {
        return Err(BioError::Failed);
    };
    if let Some(dst) = out.get_mut(..count) {
        dst.copy_from_slice(src);
    }
    s.read_offset += count;

    // Release the buffer when it is empty.
    if s.read_offset == read_result_s {
        s.read_buffer = None;
        s.read_offset = 0;
        s.read_result = 0;
    }
    Ok(count)
}

/// `SocketBIOAdapter::HandleSocketReadResult`.
fn handle_socket_read_result(shared: &Rc<RefCell<Inner>>, result: i32) {
    let mut s = shared.borrow_mut();
    assert_ne!(result, ERR_IO_PENDING);
    assert_eq!(s.read_result, ERR_IO_PENDING);

    // An EOF is changed to ERR_CONNECTION_CLOSED here, so that higher levels do
    // not report success.
    let result = if result == 0 {
        ERR_CONNECTION_CLOSED
    } else {
        result
    };
    s.read_result = result;

    // The read buffer is no longer needed.
    if result <= 0 {
        s.read_buffer = None;
    }
}

/// `SocketBIOAdapter::OnSocketReadComplete`.
fn on_socket_read_complete(shared: &Rc<RefCell<Inner>>, result: i32) {
    assert_eq!(shared.borrow().read_result, ERR_IO_PENDING);
    handle_socket_read_result(shared, result);
    if let Some(delegate) = delegate_of(shared) {
        delegate.on_read_ready();
    }
}

/// `SocketBIOAdapter::OnSocketReadIfReadyComplete`.
fn on_socket_read_if_ready_complete(shared: &Rc<RefCell<Inner>>, result: i32) {
    {
        let mut s = shared.borrow_mut();
        assert_eq!(s.read_result, ERR_IO_PENDING);
        assert!(result <= OK, "read-if-ready completed with data");
        // Not `handle_socket_read_result`: OK here does not mean EOF.
        s.read_result = result;
    }
    if let Some(delegate) = delegate_of(shared) {
        delegate.on_read_ready();
    }
}

/// `SocketBIOAdapter::BIOWrite`.
fn bio_write(
    shared: &Rc<RefCell<Inner>>,
    queue: &dyn OpenSslErrorQueue,
    data: &[u8],
) -> Result<usize, BioError> {
    if data.is_empty() {
        return Ok(0);
    }
    let mut input = data;

    // If the write buffer is not empty, there must be a pending write to flush
    // it.
    {
        let mut s = shared.borrow_mut();
        assert!(
            s.write_buffer_used == 0 || s.write_error == ERR_IO_PENDING,
            "write buffer has data but no write is pending"
        );

        // If a previous write failed, report the error.
        if s.write_error != OK && s.write_error != ERR_IO_PENDING {
            put_net_error(queue, s.write_error);
            return Err(BioError::Failed);
        }

        // Instantiate the write buffer if needed.
        if s.write_buffer.is_none() {
            assert_eq!(s.write_buffer_used, 0);
            let capacity = usize::try_from(s.write_buffer_capacity).unwrap_or(0);
            s.write_buffer = Some(WriteRing::new(capacity));
        }
    }

    // If the ring buffer is full, the caller retries later.
    let (capacity, remaining_capacity, used) = {
        let s = shared.borrow();
        let ring = s.write_buffer.as_ref();
        (
            ring.map_or(0, |r| r.data.len()),
            ring.map_or(0, WriteRing::remaining),
            s.write_buffer_used,
        )
    };
    if used == capacity {
        return Err(BioError::RetryWrite);
    }

    let mut bytes_copied = 0;
    {
        let mut s = shared.borrow_mut();
        let Some(ring) = s.write_buffer.as_mut() else {
            return Err(BioError::Failed);
        };

        // If there is space after the offset, fill it.
        if used < remaining_capacity {
            let n = (remaining_capacity - used).min(input.len());
            let (chunk, rest) = split_prefix(input, n);
            let start = ring.offset + used;
            if let Some(dst) = ring.data.get_mut(start..start + chunk.len()) {
                dst.copy_from_slice(chunk);
            }
            input = rest;
            bytes_copied += chunk.len();
        }

        // If there is still space for the remaining data, wrap around.
        let used_now = used + bytes_copied;
        if !input.is_empty() && used_now < capacity {
            // If there was any room after the offset, the branch above filled it.
            assert!(remaining_capacity <= used_now);
            let write_offset = used_now - remaining_capacity;
            let n = (capacity - used_now).min(input.len());
            let (chunk, rest) = split_prefix(input, n);
            if let Some(dst) = ring.data.get_mut(write_offset..write_offset + chunk.len()) {
                dst.copy_from_slice(chunk);
            }
            input = rest;
            bytes_copied += chunk.len();
        }
        s.write_buffer_used = used + bytes_copied;
    }

    // Either the buffer is now full or there is no more input.
    assert!(
        input.is_empty() || shared.borrow().write_buffer_used == capacity,
        "input left over with room in the write buffer"
    );

    // Schedule a socket write if necessary. The ring buffer may have been empty.
    socket_write(shared);

    // If a write error was discovered synchronously while a read is blocked,
    // notify OnReadReady asynchronously, to avoid reentrancy. See
    // https://crbug.com/249848.
    let (write_error, read_result) = {
        let s = shared.borrow();
        (s.write_error, s.read_result)
    };
    if write_error != OK && write_error != ERR_IO_PENDING && read_result == ERR_IO_PENDING {
        let weak = Rc::downgrade(shared);
        let task_queue = shared.borrow().task_queue.clone();
        task_queue.post(move || {
            if let Some(shared) = weak.upgrade() {
                call_on_read_ready(&shared);
            }
        });
    }

    Ok(bytes_copied)
}

/// Splits `input` after its first `n` bytes. `n` is clamped to the length.
fn split_prefix(input: &[u8], n: usize) -> (&[u8], &[u8]) {
    let n = n.min(input.len());
    (&input[..n], &input[n..])
}

/// `SocketBIOAdapter::SocketWrite`.
fn socket_write(shared: &Rc<RefCell<Inner>>) {
    loop {
        // Start one write of the bytes at the start of the ring. The bytes are
        // copied, so the socket owns them while the write is pending.
        let (socket, chunk, write_size) = {
            let mut s = shared.borrow_mut();
            if s.write_error != OK || s.write_buffer_used == 0 {
                break;
            }
            let used = s.write_buffer_used;
            let Some(ring) = s.write_buffer.as_ref() else {
                break;
            };
            let write_size = used.min(ring.remaining());
            let start = ring.offset;
            let Some(chunk) = ring.data.get(start..start + write_size) else {
                break;
            };
            let chunk = chunk.to_vec();
            let socket = Rc::clone(&s.socket);
            s.write_error = ERR_IO_PENDING;
            (socket, chunk, write_size)
        };

        let weak = Rc::downgrade(shared);
        let callback: CompletionOnceCallback = Box::new(move |result| {
            if let Some(shared) = weak.upgrade() {
                on_socket_write_complete(&shared, result);
            }
        });
        let buffer: Rc<dyn IOBuffer> = Rc::new(VectorIOBuffer::new(chunk));
        let result = socket.borrow_mut().write(
            buffer,
            i32::try_from(write_size).unwrap_or(i32::MAX),
            callback,
            &TRAFFIC_ANNOTATION,
        );
        if result != ERR_IO_PENDING {
            // `handle_socket_write_result` sets `write_error` from `result`.
            handle_socket_write_result(shared, result);
        }
    }
}

/// `SocketBIOAdapter::HandleSocketWriteResult`.
fn handle_socket_write_result(shared: &Rc<RefCell<Inner>>, result: i32) {
    let mut s = shared.borrow_mut();
    assert_ne!(result, ERR_IO_PENDING);
    assert_eq!(s.write_error, ERR_IO_PENDING);

    if result < 0 {
        s.write_error = result;
        // The write buffer is no longer needed.
        s.write_buffer = None;
        s.write_buffer_used = 0;
        return;
    }

    // Advance the ring buffer.
    let advance = usize::try_from(result).unwrap_or(0);
    assert!(advance <= s.write_buffer_used);
    let used = s.write_buffer_used - advance;
    let Some(ring) = s.write_buffer.as_mut() else {
        return;
    };
    assert!(advance <= ring.remaining());
    ring.offset += advance;
    if ring.remaining() == 0 {
        ring.offset = 0;
    }
    s.write_buffer_used = used;
    s.write_error = OK;

    // Release the write buffer if it is empty.
    if used == 0 {
        s.write_buffer = None;
    }
}

/// `SocketBIOAdapter::OnSocketWriteComplete`.
fn on_socket_write_complete(shared: &Rc<RefCell<Inner>>, result: i32) {
    let was_full = {
        let s = shared.borrow();
        assert_eq!(s.write_error, ERR_IO_PENDING);
        s.write_buffer
            .as_ref()
            .is_some_and(|r| s.write_buffer_used == r.data.len())
    };

    handle_socket_write_result(shared, result);
    socket_write(shared);

    // If the buffer went from unable to accept data to able, signal
    // OnWriteReady.
    if was_full {
        let (delegate, owner_alive) = {
            let s = shared.borrow();
            (s.delegate.upgrade(), s.owner_alive.clone())
        };
        if let Some(delegate) = delegate {
            delegate.on_write_ready();
        }
        // OnWriteReady may delete the adapter.
        if owner_alive.upgrade().is_none() {
            return;
        }
    }

    // Write errors are fed back into BIO_read once the read buffer is empty. If
    // BIO_read is blocked, signal early that a read result is ready.
    let read_blocked = shared.borrow().read_result == ERR_IO_PENDING;
    if result < 0 && read_blocked {
        if let Some(delegate) = delegate_of(shared) {
            delegate.on_read_ready();
        }
    }
}

/// `SocketBIOAdapter::CallOnReadReady`.
fn call_on_read_ready(shared: &Rc<RefCell<Inner>>) {
    if shared.borrow().read_result == ERR_IO_PENDING {
        if let Some(delegate) = delegate_of(shared) {
            delegate.on_read_ready();
        }
    }
}

#[cfg(test)]
mod bio_method_tests {
    use std::cell::{Cell, RefCell};

    use net_base_s2::net_error_list::ERR_UNEXPECTED;
    use net_cert_s4::openssl_ssl_util::OpenSslErrorQueue;

    use super::{
        build_bio_method, BioCtrlFn, BioMethodRegistrar, BioReadFn, BioWriteFn, SocketBioHandle,
    };

    /// Records the registrations, and the callbacks that they were given.
    #[derive(Default)]
    struct FakeRegistrar {
        calls: Vec<&'static str>,
        write: Option<BioWriteFn>,
        read: Option<BioReadFn>,
        ctrl: Option<BioCtrlFn>,
        fail_new: bool,
        fail_set: Option<&'static str>,
    }

    /// The method of the fake: the names of its registrations.
    #[derive(Debug, Default, PartialEq)]
    struct FakeMethod {
        registered: Vec<&'static str>,
    }

    impl BioMethodRegistrar for FakeRegistrar {
        type Method = FakeMethod;

        fn new_method(&mut self) -> Option<FakeMethod> {
            self.calls.push("new");
            if self.fail_new {
                None
            } else {
                Some(FakeMethod::default())
            }
        }

        fn set_write(&mut self, method: &mut FakeMethod, write: BioWriteFn) -> bool {
            self.calls.push("write");
            method.registered.push("write");
            self.write = Some(write);
            self.fail_set != Some("write")
        }

        fn set_read(&mut self, method: &mut FakeMethod, read: BioReadFn) -> bool {
            self.calls.push("read");
            method.registered.push("read");
            self.read = Some(read);
            self.fail_set != Some("read")
        }

        fn set_ctrl(&mut self, method: &mut FakeMethod, ctrl: BioCtrlFn) -> bool {
            self.calls.push("ctrl");
            method.registered.push("ctrl");
            self.ctrl = Some(ctrl);
            self.fail_set != Some("ctrl")
        }
    }

    /// An error queue that records the reasons put on it.
    #[derive(Default)]
    struct RecordingQueue {
        puts: RefCell<Vec<(i32, i32)>>,
        next_library: Cell<i32>,
    }

    impl OpenSslErrorQueue for RecordingQueue {
        fn get_next_error_library(&self) -> i32 {
            let lib = self.next_library.get() + 1;
            self.next_library.set(lib);
            lib
        }

        fn put_error(&self, lib: i32, reason: i32, _file: &str, _line: i32) {
            self.puts.borrow_mut().push((lib, reason));
        }

        fn peek_error(&self) -> u32 {
            0
        }

        fn get_error_line(&self) -> (u32, Option<String>, i32) {
            (0, None, 0)
        }
    }

    #[test]
    fn build_registers_write_read_ctrl_in_order() {
        let mut registrar = FakeRegistrar::default();
        let method = build_bio_method(&mut registrar);
        assert_eq!(registrar.calls, ["new", "write", "read", "ctrl"]);
        assert_eq!(method.registered, ["write", "read", "ctrl"]);
    }

    #[test]
    fn registered_ctrl_answers_flush_with_one() {
        let mut registrar = FakeRegistrar::default();
        let _method = build_bio_method(&mut registrar);
        let ctrl = registrar.ctrl.expect("ctrl is registered");
        let handle = dead_handle();
        assert_eq!(ctrl(&handle, true), 1);
        assert_eq!(ctrl(&handle, false), 0);
    }

    #[test]
    fn registered_read_and_write_fail_on_dead_adapter() {
        let mut registrar = FakeRegistrar::default();
        let _method = build_bio_method(&mut registrar);
        let handle = dead_handle();
        let queue = RecordingQueue::default();

        let read = registrar.read.expect("read is registered");
        let mut buf = [0u8; 4];
        assert_eq!(
            read(&handle, &queue, &mut buf),
            Err(super::BioError::Failed)
        );

        let write = registrar.write.expect("write is registered");
        assert_eq!(write(&handle, &queue, b"abc"), Err(super::BioError::Failed));

        // Both calls put -ERR_UNEXPECTED on the queue, as OpenSSLPutNetError does.
        let puts = queue.puts.borrow();
        assert_eq!(puts.len(), 2);
        assert!(puts.iter().all(|&(_, reason)| reason == -ERR_UNEXPECTED));
    }

    #[test]
    #[should_panic(expected = "BIO_meth_new failed")]
    fn build_panics_when_new_fails() {
        let mut registrar = FakeRegistrar {
            fail_new: true,
            ..FakeRegistrar::default()
        };
        let _method = build_bio_method(&mut registrar);
    }

    #[test]
    #[should_panic(expected = "BIO_meth_set_read failed")]
    fn build_panics_when_read_is_refused() {
        let mut registrar = FakeRegistrar {
            fail_set: Some("read"),
            ..FakeRegistrar::default()
        };
        let _method = build_bio_method(&mut registrar);
    }

    /// A handle whose adapter has been dropped.
    fn dead_handle() -> SocketBioHandle {
        SocketBioHandle {
            adapter: std::rc::Weak::new(),
        }
    }
}
