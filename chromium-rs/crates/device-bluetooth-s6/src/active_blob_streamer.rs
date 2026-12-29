// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/indexed_db/instance/sqlite/active_blob_streamer.h`
//! and `.cc`: an "active" blob of an IndexedDB database, which is served to
//! the renderer as a `blink::mojom::Blob`, a `network::mojom::DataPipeGetter`
//! and a `storage::mojom::BlobDataItemReader`. The bytes come from the SQLite
//! blob, one chunk at a time.
//!
//! ## Differences from the C++
//!
//! - The C++ object is owned by a `unique_ptr`. The mojo receivers and the
//!   registry hold the object, so here it is an `Rc`, made by [`ActiveBlobStreamer::new`].
//!   The receivers hold weak targets, so the object does not keep itself alive.
//!   [`BlobEndpoint::add_receiver`] and [`BlobEndpoint::release_database_resources`]
//!   take `&mut self`, as the trait says. Callers that hold an `Rc` use
//!   [`ActiveBlobStreamer::add_blob_receiver`] and the `&self` methods.
//! - Writes to the data pipe are not two-phase (`BeginWrite` and `Complete`).
//!   A pass reads at most [`MAX_READ_CHUNK`] bytes into a buffer, and writes
//!   what the pipe takes. The bytes that the pipe does not take are read again
//!   later. The data is the same, but the blob is read more often.
//! - A read is checked for room only by writing. The C++ code first asks the
//!   pipe for room, so a read error from the blob is reported at once here,
//!   even when the pipe is full, where the C++ code would wait.
//! - The data pipe stand-in has no signal for writable space. A read that
//!   waits for room therefore checks again after [`WRITABLE_POLL_INTERVAL`] on
//!   the task queue. The C++ `mojo::SimpleWatcher` runs its callback when the
//!   pipe signals. The result is the same, but a waiting read wakes up
//!   regularly.
//! - The C++ `SqliteBlobToDataPipe` is destroyed by the completion callback
//!   of its own read. Here the map of active reads drops it, and the pipe is
//!   kept alive by the call that runs it.
//! - A read of [`ActiveBlobStreamer::read_blob_bytes`] that starts at the exact
//!   end of a chunk, with bytes still to read, returns `false` here, which is a
//!   read error. The read is never retried with zero bytes.
//! - A value from the database that does not fit an `int` is a read error here,
//!   not a check failure, since such a value must not stop the process.
//! - The C++ `base::Uuid::GenerateRandomV4()` is made from the secure random
//!   source that the caller gives, [`third_party_api::crypto::SecureRandom`].
//! - The C++ `on_became_inactive_` may destroy `this` before it returns. Here
//!   the object lives until the call that runs it has returned, because the
//!   caller holds an `Rc`.
//! - The order of the active reads when the object is destroyed is the order
//!   they started in. The C++ `std::set` orders them by address.
//!
//! ## Tests ported
//!
//! - `active_blob_streamer_unittest.cc`: `DestructionCancelsActiveReads`,
//!   `SynchronousCompletion` and `RemotePipeClosure`. The SQLite blob is a
//!   fake: a zero-filled blob of 4096 bytes, as in the C++ `zeroblob(4096)`.
//!   Two more tests check the bytes across chunks, and the UUID format.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::{
    pipe, DataPipeProducer, PendingReceiver, PendingRemote, ReceiverSet, Remote,
};
use chromium_mojom::components::services::storage::public::mojom::blob_storage_context::{
    BlobDataItem, BlobDataItemReader, BlobStorageContext,
};
use chromium_mojom::mojo::public::mojom::base::byte_size::ByteSize;
use chromium_mojom::services::network::public::mojom::data_pipe_getter::DataPipeGetter;
use chromium_mojom::third_party::blink::public::mojom::blob::blob::{
    Blob, BlobMetadata, BlobReaderClient,
};
use components_safe_browsing_s3::indexed_db_external_object::IndexedDBExternalObject;
use net_base_s2::net_error_list::{Error as NetError, ERR_ABORTED, ERR_FAILED, OK};
use printing_s1::blob_endpoint::BlobEndpoint;
use sql_s1::streaming_blob_handle::StreamingBlobHandle;
use third_party_api::crypto::SecureRandom;

/// The most bytes that one pass of a read takes from the blob into its buffer.
pub const MAX_READ_CHUNK: usize = 64 * 1024;

/// How long a read that waits for room in its pipe waits before it looks
/// again. See the module documentation.
pub const WRITABLE_POLL_INTERVAL: TimeDelta = TimeDelta::from_millis(1);

/// The completion of one read: the result, and the bytes that were transferred.
type TransferCompletion = Box<dyn FnOnce(NetError, u64)>;

/// Reads blob bytes at an offset into a buffer, as `ReadBlobBytes` does. A
/// return value of true means success.
type ReadBlobBytesFn = Box<dyn Fn(u64, &mut [u8]) -> bool>;

/// What one pass of a read decided.
enum Step {
    /// The pass wrote some bytes, and more are needed.
    Continue,
    /// The pipe has no room. The read waits, and looks again later.
    Wait,
    /// The read is over with this result.
    Finished(NetError),
}

/// `ActiveBlobStreamer::SqliteBlobToDataPipe`: one read of blob bytes, written
/// into one data pipe.
struct SqliteBlobToDataPipe {
    queue: TaskQueue,
    /// Writes blob bytes at an offset into a buffer. A return value of true
    /// means success.
    do_read_bytes: ReadBlobBytesFn,
    offset: u64,
    read_length: u64,
    state: RefCell<PipeState>,
}

/// The state of a read that changes.
struct PipeState {
    /// `dest_`: the producer end of the pipe. It is `None` once the read is over.
    dest: Option<DataPipeProducer>,
    /// `completion_callback_`: `None` once it has run.
    completion: Option<TransferCompletion>,
    /// `transferred_bytes_`.
    transferred_bytes: u64,
    /// The check that is waiting for room in the pipe, if any.
    poll: Option<TaskId>,
}

impl SqliteBlobToDataPipe {
    fn new(
        queue: TaskQueue,
        do_read_bytes: ReadBlobBytesFn,
        offset: u64,
        read_length: u64,
        dest: DataPipeProducer,
    ) -> Self {
        Self {
            queue,
            do_read_bytes,
            offset,
            read_length,
            state: RefCell::new(PipeState {
                dest: Some(dest),
                completion: None,
                transferred_bytes: 0,
                poll: None,
            }),
        }
    }

    /// `Start(completion_callback)`.
    fn start(self: &Rc<Self>, completion: TransferCompletion) {
        self.state.borrow_mut().completion = Some(completion);
        if self.read_length == 0 {
            self.on_complete(OK);
            return;
        }
        self.read_more();
    }

    /// `ReadMore()`: writes as much as the pipe takes, and stops when the
    /// read is over or the pipe is full.
    fn read_more(self: &Rc<Self>) {
        loop {
            match self.step() {
                Step::Continue => {}
                Step::Wait => {
                    self.arm_poll();
                    return;
                }
                Step::Finished(result) => {
                    self.on_complete(result);
                    return;
                }
            }
        }
    }

    /// One pass of `ReadMore()`: the body of its loop, with the `BeginWrite`
    /// of the C++ code and the read of its buffer.
    fn step(&self) -> Step {
        let (transferred, closed) = {
            let state = self.state.borrow();
            let closed = state
                .dest
                .as_ref()
                .is_none_or(DataPipeProducer::peer_closed);
            (state.transferred_bytes, closed)
        };
        // `BeginWrite()` fails with FAILED_PRECONDITION when the consumer is gone.
        if closed {
            return Step::Finished(ERR_ABORTED);
        }

        // `bytes_to_read = min(pending size, read_length - transferred)`.
        let remaining = self.read_length.saturating_sub(transferred);
        let length =
            usize::try_from(remaining.min(MAX_READ_CHUNK as u64)).unwrap_or(MAX_READ_CHUNK);
        let Some(offset) = self.offset.checked_add(transferred) else {
            return Step::Finished(ERR_FAILED);
        };
        let mut buffer = vec![0u8; length];
        if !(self.do_read_bytes)(offset, &mut buffer) {
            // Read error. The C++ code completes the write with zero bytes.
            return Step::Finished(ERR_FAILED);
        }

        let written = {
            let state = self.state.borrow();
            match state.dest.as_ref() {
                Some(dest) => dest.write(&buffer),
                None => Err(chromium_mojom::bindings::DataPipeError::Closed),
            }
        };
        match written {
            Ok(count) => {
                let mut state = self.state.borrow_mut();
                state.transferred_bytes += count as u64;
                if state.transferred_bytes == self.read_length {
                    Step::Finished(OK)
                } else {
                    Step::Continue
                }
            }
            Err(chromium_mojom::bindings::DataPipeError::ShouldWait) => Step::Wait,
            Err(chromium_mojom::bindings::DataPipeError::Closed) => Step::Finished(ERR_ABORTED),
        }
    }

    /// The `ArmOrNotify()` of the writable watcher: checks again after
    /// [`WRITABLE_POLL_INTERVAL`].
    fn arm_poll(self: &Rc<Self>) {
        let weak: Weak<Self> = Rc::downgrade(self);
        let id = self.queue.post_delayed(WRITABLE_POLL_INTERVAL, move || {
            if let Some(pipe) = weak.upgrade() {
                pipe.state.borrow_mut().poll = None;
                pipe.read_more();
            }
        });
        let previous = self.state.borrow_mut().poll.replace(id);
        if let Some(previous) = previous {
            self.queue.cancel(previous);
        }
    }

    /// `OnComplete(result)`: cancels the watcher, closes the pipe, and then
    /// runs the completion callback, which may destroy `this`.
    fn on_complete(&self, result: NetError) {
        let (completion, transferred, poll, dest) = {
            let mut state = self.state.borrow_mut();
            let poll = state.poll.take();
            let dest = state.dest.take();
            (state.completion.take(), state.transferred_bytes, poll, dest)
        };
        if let Some(poll) = poll {
            self.queue.cancel(poll);
        }
        drop(dest);
        if let Some(completion) = completion {
            completion(result, transferred);
        }
    }
}

impl Drop for SqliteBlobToDataPipe {
    /// The destructor of the C++ class: a read that has not completed is
    /// completed as aborted.
    fn drop(&mut self) {
        if self.state.get_mut().completion.is_some() {
            self.on_complete(ERR_ABORTED);
        }
    }
}

/// The state of the streamer that changes.
struct StreamerState {
    /// `readable_blob_handle_`: the handle that is open for reading.
    readable_blob: Option<StreamingBlobHandle>,
    /// `chunk_idx_`: the chunk in `readable_blob`, or -1 when none was fetched.
    chunk_idx: i32,
}

/// `content::indexed_db::sqlite::ActiveBlobStreamer`.
pub struct ActiveBlobStreamer {
    /// The weak handle to this object, for the receivers and the reads.
    self_weak: Weak<Self>,
    queue: TaskQueue,
    /// `uuid_`: used for the blob, and for the blob in the registry.
    uuid: String,
    /// `blob_length_`: from the SQLite row.
    blob_length: u64,
    /// `content_type_`: a MIME type.
    content_type: String,
    state: RefCell<StreamerState>,
    /// `fetch_blob_chunk_`: gets a blob chunk by its index.
    fetch_blob_chunk: Box<dyn Fn(usize) -> Option<StreamingBlobHandle>>,
    /// `max_chunk_size_`: always more than 0.
    max_chunk_size: i32,
    /// `receivers_`: the `blink::mojom::Blob` connections.
    receivers: ReceiverSet<dyn Blob>,
    /// `data_pipe_getter_receivers_`.
    data_pipe_getter_receivers: ReceiverSet<dyn DataPipeGetter>,
    /// `readers_`: the `storage::mojom::BlobDataItemReader` connections.
    readers: ReceiverSet<dyn BlobDataItemReader>,
    /// `registry_blob_`: the blob that is registered, if any.
    registry_blob: RefCell<Option<Remote<dyn Blob>>>,
    /// `on_became_inactive_`: runs once, when the last connection goes.
    on_became_inactive: RefCell<Option<Box<dyn FnOnce()>>>,
    /// `on_read_complete_`: runs when each read of the blob completes.
    on_read_complete: Box<dyn Fn(NetError)>,
    /// `active_reads_`: the reads in progress, by the order they started in.
    active_reads: RefCell<BTreeMap<u64, Rc<SqliteBlobToDataPipe>>>,
    next_read_id: Cell<u64>,
}

impl ActiveBlobStreamer {
    /// `ActiveBlobStreamer(blob_info, fetch_blob_chunk, max_chunk_size,
    /// on_became_inactive, on_read_complete)`. The UUID is random, from
    /// `random`. The reads wait for room in their pipes on `queue`.
    ///
    /// # Panics
    ///
    /// Panics if `max_chunk_size` is not more than 0, as the C++ `CHECK` does.
    pub fn new(
        queue: &TaskQueue,
        random: &dyn SecureRandom,
        blob_info: &IndexedDBExternalObject,
        fetch_blob_chunk: Box<dyn Fn(usize) -> Option<StreamingBlobHandle>>,
        max_chunk_size: i32,
        on_became_inactive: Box<dyn FnOnce()>,
        on_read_complete: Box<dyn Fn(NetError)>,
    ) -> Rc<Self> {
        assert!(max_chunk_size > 0, "CHECK(max_chunk_size_ > 0)");
        let uuid = generate_random_v4_uuid(random);
        let blob_length = blob_info.size() as u64;
        let content_type = String::from_utf16_lossy(blob_info.type_());
        Rc::new_cyclic(|self_weak: &Weak<Self>| {
            let receivers: ReceiverSet<dyn Blob> = ReceiverSet::default();
            receivers.set_disconnect_handler(disconnect_handler(self_weak));
            let data_pipe_getter_receivers: ReceiverSet<dyn DataPipeGetter> =
                ReceiverSet::default();
            data_pipe_getter_receivers.set_disconnect_handler(disconnect_handler(self_weak));
            let readers: ReceiverSet<dyn BlobDataItemReader> = ReceiverSet::default();
            readers.set_disconnect_handler(disconnect_handler(self_weak));
            Self {
                self_weak: self_weak.clone(),
                queue: queue.clone(),
                uuid,
                blob_length,
                content_type,
                state: RefCell::new(StreamerState {
                    readable_blob: None,
                    chunk_idx: -1,
                }),
                fetch_blob_chunk,
                max_chunk_size,
                receivers,
                data_pipe_getter_receivers,
                readers,
                registry_blob: RefCell::new(None),
                on_became_inactive: RefCell::new(Some(on_became_inactive)),
                on_read_complete,
                active_reads: RefCell::new(BTreeMap::new()),
                next_read_id: Cell::new(0),
            }
        })
    }

    /// `AddReceiver(receiver, blob_registry)`, for an owner that holds an `Rc`.
    pub fn add_blob_receiver(
        &self,
        receiver: PendingReceiver<dyn Blob>,
        blob_registry: &dyn BlobStorageContext,
    ) {
        if self.registry_blob.borrow().is_none() {
            assert!(self.receivers.is_empty(), "CHECK(receivers_.empty())");
            self.bind_registry_blob(blob_registry);
        }
        <Self as Blob>::clone(self, receiver);
    }

    /// `BindRegistryBlob(blob_registry)`: registers the blob with its reader.
    fn bind_registry_blob(&self, blob_registry: &dyn BlobStorageContext) {
        assert!(
            self.registry_blob.borrow().is_none(),
            "CHECK(!registry_blob_.is_bound())"
        );
        let (reader_remote, reader_receiver) = pipe::<dyn BlobDataItemReader>(&self.queue);
        let reader: Rc<dyn BlobDataItemReader> =
            Rc::new(WeakBlobDataItemReader(self.self_weak.clone()));
        self.readers.add(reader, reader_receiver);

        let (blob_remote, blob_receiver) = pipe::<dyn Blob>(&self.queue);
        *self.registry_blob.borrow_mut() = Some(blob_remote.bind());
        let element = BlobDataItem {
            size: self.blob_length,
            content_type: self.content_type.clone(),
            reader: reader_remote,
        };
        blob_registry.register_from_data_item(blob_receiver, self.uuid.clone(), element);
    }

    /// `OnMojoDisconnect()`: when no connection and no read is left, releases the
    /// registry blob, and tells the owner if no reader is left either.
    fn on_mojo_disconnect(&self) {
        if !self.receivers.is_empty()
            || !self.data_pipe_getter_receivers.is_empty()
            || !self.active_reads.borrow().is_empty()
        {
            return;
        }

        // Unregistering the blob drops the registry's reference to the item.
        let registry_blob = self.registry_blob.borrow_mut().take();
        drop(registry_blob);

        if self.readers.is_empty() {
            let on_became_inactive = self.on_became_inactive.borrow_mut().take();
            if let Some(on_became_inactive) = on_became_inactive {
                on_became_inactive();
            }
        }
    }

    /// `ReleaseDatabaseResources()`: releases the cached blob handle, so that the
    /// next read asks for a new one.
    pub fn release_reading_resources(&self) {
        let released = {
            let mut state = self.state.borrow_mut();
            state.chunk_idx = -1;
            state.readable_blob.take()
        };
        drop(released);
    }

    /// `ClampReadLength(offset, length)`: the length, cut to the end of the blob.
    fn clamp_read_length(&self, offset: u64, length: u64) -> u64 {
        length.min(self.blob_length.saturating_sub(offset))
    }

    /// `ReadBlobBytes(offset, into)`: reads `into.len()` bytes from `offset`,
    /// across chunks if needed. Returns true only when every byte was read.
    fn read_blob_bytes(&self, mut offset: u64, into: &mut [u8]) -> bool {
        let max_chunk = self.max_chunk_size as u64;
        let mut remaining: &mut [u8] = into;
        while !remaining.is_empty() {
            let Ok(chunk_idx) = i32::try_from(offset / max_chunk) else {
                return false;
            };
            if self.state.borrow().chunk_idx != chunk_idx {
                let Ok(index) = usize::try_from(chunk_idx) else {
                    return false;
                };
                // The chunk is fetched without the state borrowed.
                let fetched = (self.fetch_blob_chunk)(index);
                let previous = {
                    let mut state = self.state.borrow_mut();
                    state.chunk_idx = chunk_idx;
                    std::mem::replace(&mut state.readable_blob, fetched)
                };
                drop(previous);
            }

            // The handle is taken out while it is read, and put back after it.
            let Some(mut handle) = self.state.borrow_mut().readable_blob.take() else {
                return false;
            };
            let chunk_offset = (offset % max_chunk) as i32;
            let size = handle.get_size();
            if chunk_offset >= size {
                drop(handle);
                return false;
            }
            let available = (size - chunk_offset) as usize;
            let length = remaining.len().min(available);
            let (piece, rest) = std::mem::take(&mut remaining).split_at_mut(length);
            remaining = rest;
            if !handle.read(chunk_offset, piece) {
                drop(handle);
                return false;
            }
            self.state.borrow_mut().readable_blob = Some(handle);
            offset += length as u64;
        }
        true
    }

    /// `BlobReadComplete(result)`.
    fn blob_read_complete(&self, result: NetError) {
        // Otherwise SQLite cannot checkpoint while the page keeps the blob.
        self.release_reading_resources();
        (self.on_read_complete)(result);
        self.on_mojo_disconnect();
    }

    /// `DoReadBlob(offset, length, pipe, callback)`: starts a read of the blob
    /// into `pipe`. `callback` gets the result and the bytes transferred.
    fn do_read_blob(
        &self,
        offset: u64,
        length: u64,
        pipe: DataPipeProducer,
        callback: Box<dyn FnOnce(NetError, u64)>,
    ) {
        let id = self.next_read_id.get();
        self.next_read_id.set(id + 1);

        let weak = self.self_weak.clone();
        let do_read_bytes: ReadBlobBytesFn = Box::new(move |offset, into| match weak.upgrade() {
            Some(streamer) => streamer.read_blob_bytes(offset, into),
            None => false,
        });
        let read = Rc::new(SqliteBlobToDataPipe::new(
            self.queue.clone(),
            do_read_bytes,
            offset,
            length,
            pipe,
        ));
        self.active_reads.borrow_mut().insert(id, read.clone());

        let weak = self.self_weak.clone();
        read.start(Box::new(move |result, transferred| {
            if let Some(streamer) = weak.upgrade() {
                // Dropped after the map is unborrowed. The read is still
                // alive: the call that runs it holds a reference.
                let finished = streamer.active_reads.borrow_mut().remove(&id);
                drop(finished);
                streamer.blob_read_complete(result);
            }
            callback(result, transferred);
        }));
    }

    /// `ReadRange(offset, length, handle, client)` of `blink::mojom::Blob`.
    fn read_range_for_client(
        &self,
        offset: u64,
        length: u64,
        pipe: DataPipeProducer,
        pending_client: Option<PendingRemote<dyn BlobReaderClient>>,
    ) {
        let read_length = self.clamp_read_length(offset, length);
        let client: Option<Remote<dyn BlobReaderClient>> =
            pending_client.map(|pending| pending.bind());
        if let Some(client) = &client {
            let blob_length = self.blob_length;
            client.call(move |client| {
                client.on_calculated_size(blob_length, read_length);
            });
        }
        self.do_read_blob(
            offset,
            read_length,
            pipe,
            Box::new(move |result, transferred| {
                if let Some(client) = client {
                    client.call(move |client| {
                        client.on_complete(result, transferred);
                    });
                }
            }),
        );
    }

    /// The weak target for a `blink::mojom::Blob` connection.
    fn weak_blob(&self) -> Rc<dyn Blob> {
        Rc::new(WeakBlob(self.self_weak.clone()))
    }

    /// The weak target for a `DataPipeGetter` connection.
    fn weak_data_pipe_getter(&self) -> Rc<dyn DataPipeGetter> {
        Rc::new(WeakDataPipeGetter(self.self_weak.clone()))
    }
}

/// The disconnect handler of a receiver set: runs `OnMojoDisconnect` while the
/// object is alive.
fn disconnect_handler(self_weak: &Weak<ActiveBlobStreamer>) -> impl Fn(u64) + 'static {
    let weak = self_weak.clone();
    move |_id: u64| {
        if let Some(streamer) = weak.upgrade() {
            streamer.on_mojo_disconnect();
        }
    }
}

/// `base::Uuid::GenerateRandomV4().AsLowercaseString()`: 16 random bytes, with
/// the version 4 and the variant bits, in the form 8-4-4-4-12.
fn generate_random_v4_uuid(random: &dyn SecureRandom) -> String {
    let mut bytes = [0u8; 16];
    random.fill(&mut bytes);
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let mut text = String::with_capacity(36);
    for (index, byte) in bytes.iter().enumerate() {
        if matches!(index, 4 | 6 | 8 | 10) {
            text.push('-');
        }
        let _ = write!(text, "{byte:02x}");
    }
    text
}

impl Blob for ActiveBlobStreamer {
    fn clone(&self, blob: PendingReceiver<dyn Blob>) {
        self.receivers.add(self.weak_blob(), blob);
    }

    fn as_data_pipe_getter(&self, data_pipe_getter: PendingReceiver<dyn DataPipeGetter>) {
        self.data_pipe_getter_receivers
            .add(self.weak_data_pipe_getter(), data_pipe_getter);
    }

    fn read_all(
        &self,
        pipe: DataPipeProducer,
        client: Option<PendingRemote<dyn BlobReaderClient>>,
    ) {
        self.read_range_for_client(0, u64::MAX, pipe, client);
    }

    fn read_range(
        &self,
        offset: u64,
        length: u64,
        pipe: DataPipeProducer,
        client: Option<PendingRemote<dyn BlobReaderClient>>,
    ) {
        self.read_range_for_client(offset, length, pipe, client);
    }

    /// `GetMetadata`. The modification time is not set: IndexedDB blobs are
    /// immutable.
    fn get_metadata(&self, callback: Box<dyn FnOnce(Option<BlobMetadata>)>) {
        callback(Some(BlobMetadata {
            length: self.blob_length,
            modification_time: None,
            content_type: self.content_type.clone(),
        }));
    }

    fn get_internal_uuid(&self, callback: Box<dyn FnOnce(String)>) {
        callback(self.uuid.clone());
    }
}

impl DataPipeGetter for ActiveBlobStreamer {
    /// `Read(pipe, on_size_known)`: reports the size, then reads the whole blob.
    fn read(&self, pipe: DataPipeProducer, callback: Box<dyn FnOnce(Result<ByteSize, i32>)>) {
        callback(Ok(ByteSize {
            size: self.blob_length,
        }));
        <Self as BlobDataItemReader>::read(self, 0, u64::MAX, pipe, Box::new(|_result| {}));
    }

    fn clone(&self, receiver: PendingReceiver<dyn DataPipeGetter>) {
        self.data_pipe_getter_receivers
            .add(self.weak_data_pipe_getter(), receiver);
    }
}

impl BlobDataItemReader for ActiveBlobStreamer {
    fn read(
        &self,
        offset: u64,
        length: u64,
        pipe: DataPipeProducer,
        callback: Box<dyn FnOnce(i32)>,
    ) {
        let read_length = self.clamp_read_length(offset, length);
        self.do_read_blob(
            offset,
            read_length,
            pipe,
            Box::new(move |result, _transferred| callback(result)),
        );
    }
}

impl BlobEndpoint for ActiveBlobStreamer {
    fn add_receiver(
        &mut self,
        receiver: PendingReceiver<dyn Blob>,
        blob_registry: &dyn BlobStorageContext,
    ) {
        self.add_blob_receiver(receiver, blob_registry);
    }

    fn release_database_resources(&mut self) {
        self.release_reading_resources();
    }
}

/// A `blink::mojom::Blob` connection target that holds the object weakly. The
/// receiver set does not keep the object alive.
struct WeakBlob(Weak<ActiveBlobStreamer>);

impl Blob for WeakBlob {
    fn clone(&self, blob: PendingReceiver<dyn Blob>) {
        if let Some(streamer) = self.0.upgrade() {
            <ActiveBlobStreamer as Blob>::clone(&streamer, blob);
        }
    }

    fn as_data_pipe_getter(&self, data_pipe_getter: PendingReceiver<dyn DataPipeGetter>) {
        if let Some(streamer) = self.0.upgrade() {
            streamer.as_data_pipe_getter(data_pipe_getter);
        }
    }

    fn read_all(
        &self,
        pipe: DataPipeProducer,
        client: Option<PendingRemote<dyn BlobReaderClient>>,
    ) {
        if let Some(streamer) = self.0.upgrade() {
            streamer.read_all(pipe, client);
        }
    }

    fn read_range(
        &self,
        offset: u64,
        length: u64,
        pipe: DataPipeProducer,
        client: Option<PendingRemote<dyn BlobReaderClient>>,
    ) {
        if let Some(streamer) = self.0.upgrade() {
            streamer.read_range(offset, length, pipe, client);
        }
    }

    fn get_metadata(&self, callback: Box<dyn FnOnce(Option<BlobMetadata>)>) {
        if let Some(streamer) = self.0.upgrade() {
            streamer.get_metadata(callback);
        }
    }

    fn get_internal_uuid(&self, callback: Box<dyn FnOnce(String)>) {
        if let Some(streamer) = self.0.upgrade() {
            streamer.get_internal_uuid(callback);
        }
    }
}

/// A `network::mojom::DataPipeGetter` connection target that holds the object
/// weakly.
struct WeakDataPipeGetter(Weak<ActiveBlobStreamer>);

impl DataPipeGetter for WeakDataPipeGetter {
    fn read(&self, pipe: DataPipeProducer, callback: Box<dyn FnOnce(Result<ByteSize, i32>)>) {
        if let Some(streamer) = self.0.upgrade() {
            <ActiveBlobStreamer as DataPipeGetter>::read(&streamer, pipe, callback);
        }
    }

    fn clone(&self, receiver: PendingReceiver<dyn DataPipeGetter>) {
        if let Some(streamer) = self.0.upgrade() {
            <ActiveBlobStreamer as DataPipeGetter>::clone(&streamer, receiver);
        }
    }
}

/// A `storage::mojom::BlobDataItemReader` connection target that holds the
/// object weakly.
struct WeakBlobDataItemReader(Weak<ActiveBlobStreamer>);

impl BlobDataItemReader for WeakBlobDataItemReader {
    fn read(
        &self,
        offset: u64,
        length: u64,
        pipe: DataPipeProducer,
        callback: Box<dyn FnOnce(i32)>,
    ) {
        if let Some(streamer) = self.0.upgrade() {
            <ActiveBlobStreamer as BlobDataItemReader>::read(
                &streamer, offset, length, pipe, callback,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::{data_pipe, DataPipeConsumer};
    use chromium_mojom::components::services::storage::public::mojom::blob_storage_context::BlobDataItemReader;
    use net_base_s2::net_error_list::{ERR_ABORTED, OK};
    use sql_s1::streaming_blob_handle::SqliteBlob;

    use super::*;

    const BLOB_SIZE: usize = 4096;
    const PIPE_CAPACITY: usize = BLOB_SIZE / 4;

    /// A `sqlite3_blob` that reads bytes from `bytes`, as `zeroblob` does for
    /// zeros. An out-of-range read fails, as SQLite does.
    struct FakeSqliteBlob {
        bytes: Vec<u8>,
    }

    impl SqliteBlob for FakeSqliteBlob {
        fn read(&mut self, offset: i32, into: &mut [u8]) -> i32 {
            let Ok(start) = usize::try_from(offset) else {
                return 1;
            };
            let Some(end) = start.checked_add(into.len()) else {
                return 1;
            };
            match self.bytes.get(start..end) {
                Some(source) => {
                    into.copy_from_slice(source);
                    0
                }
                None => 1,
            }
        }

        fn write(&mut self, _offset: i32, _from: &[u8]) -> i32 {
            1
        }

        fn bytes(&self) -> i32 {
            i32::try_from(self.bytes.len()).unwrap_or(i32::MAX)
        }

        fn close(self: Box<Self>) -> i32 {
            0
        }
    }

    fn zero_handle() -> StreamingBlobHandle {
        StreamingBlobHandle::new(
            Box::new(FakeSqliteBlob {
                bytes: vec![0; BLOB_SIZE],
            }),
            Box::new(|_, _| {}),
        )
    }

    /// The `SecureRandom` of the tests: always the same bytes.
    struct FixedRandom;

    impl SecureRandom for FixedRandom {
        fn fill(&self, out: &mut [u8]) {
            out.fill(0xab);
        }
    }

    fn blob_info(size: usize) -> IndexedDBExternalObject {
        IndexedDBExternalObject::new_blob_number(
            "text/plain".encode_utf16().collect(),
            i64::try_from(size).unwrap_or(i64::MAX),
            1,
        )
    }

    /// `CreateStreamer`: a zero-filled blob of `BLOB_SIZE` bytes, in one chunk.
    fn new_streamer(
        queue: &TaskQueue,
        on_read_complete: Box<dyn Fn(NetError)>,
    ) -> Rc<ActiveBlobStreamer> {
        ActiveBlobStreamer::new(
            queue,
            &FixedRandom,
            &blob_info(BLOB_SIZE),
            Box::new(|chunk_index| {
                assert_eq!(0, chunk_index);
                Some(zero_handle())
            }),
            i32::try_from(BLOB_SIZE).unwrap_or(i32::MAX),
            Box::new(|| {}),
            on_read_complete,
        )
    }

    /// `StartRead`: starts a `Read()` of the blob, and keeps the streamer until
    /// the read completes, as the C++ `Then` does. The consumer is returned.
    fn start_read(
        queue: &TaskQueue,
        read_length: u64,
        expected_result: NetError,
        completion: Rc<Cell<Option<NetError>>>,
    ) -> DataPipeConsumer {
        let streamer = new_streamer(
            queue,
            Box::new(move |result| assert_eq!(expected_result, result)),
        );
        let (producer, consumer) = data_pipe(PIPE_CAPACITY);
        let keep_alive = streamer.clone();
        <ActiveBlobStreamer as BlobDataItemReader>::read(
            &streamer,
            0,
            read_length,
            producer,
            Box::new(move |result| {
                completion.set(Some(result));
                drop(keep_alive);
            }),
        );
        consumer
    }

    #[test]
    fn destruction_cancels_active_reads() {
        let queue = TaskQueue::default();
        let unexpected_completions = Rc::new(Cell::new(0));
        let counter = unexpected_completions.clone();
        let streamer = new_streamer(&queue, Box::new(move |_| counter.set(counter.get() + 1)));

        let read_result: Rc<Cell<Option<NetError>>> = Rc::new(Cell::new(None));
        let mut consumers = Vec::new();
        for index in 0..2 {
            let (producer, consumer) = data_pipe(PIPE_CAPACITY);
            if index == 0 {
                streamer.read_all(producer, None);
            } else {
                let result = read_result.clone();
                <ActiveBlobStreamer as BlobDataItemReader>::read(
                    &streamer,
                    0,
                    BLOB_SIZE as u64,
                    producer,
                    Box::new(move |read| result.set(Some(read))),
                );
            }
            assert!(!consumer.peer_closed());
            consumers.push(consumer);
        }

        // Drain the first pipe, as the C++ test queues a writable notification.
        let drained = consumers[0].read(PIPE_CAPACITY);
        assert!(drained.is_ok());

        drop(streamer);

        assert_eq!(Some(ERR_ABORTED), read_result.get());
        assert_eq!(0, unexpected_completions.get());
        for consumer in &consumers {
            assert!(consumer.peer_closed());
        }
    }

    #[test]
    fn synchronous_completion() {
        let queue = TaskQueue::default();
        let completion = Rc::new(Cell::new(None));
        // The first PIPE_CAPACITY bytes are stuffed in the pipe synchronously.
        // That is the whole read, so completion is synchronous.
        let consumer = start_read(&queue, PIPE_CAPACITY as u64, OK, completion.clone());

        assert_eq!(Some(OK), completion.get());
        assert!(consumer.peer_closed());
    }

    #[test]
    fn remote_pipe_closure() {
        let queue = TaskQueue::default();
        let completion = Rc::new(Cell::new(None));
        let consumer = start_read(&queue, BLOB_SIZE as u64, ERR_ABORTED, completion.clone());
        assert_eq!(None, completion.get());

        drop(consumer);
        queue.fast_forward_by(WRITABLE_POLL_INTERVAL);

        assert_eq!(Some(ERR_ABORTED), completion.get());
    }

    /// The byte at `position` of the patterned blob.
    fn pattern_byte(position: usize) -> u8 {
        u8::try_from(position % 251).unwrap_or(0)
    }

    /// One chunk of the patterned blob, from `start` to `end`.
    fn pattern_handle(start: usize, end: usize) -> StreamingBlobHandle {
        let bytes = (start..end).map(pattern_byte).collect();
        StreamingBlobHandle::new(Box::new(FakeSqliteBlob { bytes }), Box::new(|_, _| {}))
    }

    #[test]
    fn reads_bytes_across_chunks() {
        const CHUNK: usize = 4096;
        const SIZE: usize = 10_000;
        let queue = TaskQueue::default();
        let completions = Rc::new(Cell::new(0));
        let counter = completions.clone();
        let streamer = ActiveBlobStreamer::new(
            &queue,
            &FixedRandom,
            &blob_info(SIZE),
            Box::new(|chunk_index| {
                let start = chunk_index * CHUNK;
                let end = (start + CHUNK).min(SIZE);
                Some(pattern_handle(start, end))
            }),
            i32::try_from(CHUNK).unwrap_or(i32::MAX),
            Box::new(|| {}),
            Box::new(move |result| {
                assert_eq!(OK, result);
                counter.set(counter.get() + 1);
            }),
        );

        let (producer, consumer) = data_pipe(PIPE_CAPACITY);
        streamer.read_all(producer, None);

        let mut received = Vec::new();
        for _ in 0..10_000 {
            if let Ok(bytes) = consumer.read(usize::MAX) {
                received.extend(bytes);
            }
            if consumer.peer_closed() && received.len() == SIZE {
                break;
            }
            queue.fast_forward_by(WRITABLE_POLL_INTERVAL);
        }

        let expected: Vec<u8> = (0..SIZE).map(pattern_byte).collect();
        assert_eq!(expected, received);
        assert_eq!(1, completions.get());
    }

    #[test]
    fn random_uuid_has_version_4_and_variant_bits() {
        assert_eq!(
            "abababab-abab-4bab-abab-abababababab",
            generate_random_v4_uuid(&FixedRandom)
        );
    }
}
