// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `extensions/browser/blob_reader.{h,cc}`.
//!
//! Reads the contents of a blob into memory and reports them to a callback.
//! The C++ object deletes itself when it is done. Here a registry keeps each
//! running reader alive until it is done, which is the same lifetime.
//!
//! Three things the C++ gets from mojo are parameters or traits here:
//!
//! - The sequence that the pipes run on is a [`TaskQueue`], given to each call.
//! - `mojo::DataPipeDrainer` is a [`DataPipeDrainerFactory`], since the pipes
//!   of `chromium-mojom` have no readiness signal. The caller supplies the
//!   drainer that watches the pipe.
//! - The data pipe of the reader has [`PIPE_CAPACITY`] bytes. The C++ passes
//!   null options, whose capacity is chosen by the system.

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{
    data_pipe, pipe, DataPipeConsumer, PendingRemote, Receiver, Remote,
};
use chromium_mojom::third_party::blink::public::mojom::blob::blob::{Blob, BlobReaderClient};
use net_base_s2::net_errors::{ERR_FAILED, OK};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// The capacity of the data pipe of a reader, in bytes. Chosen here, since the
/// C++ lets the system choose it.
pub const PIPE_CAPACITY: usize = 64 * 1024;

/// `BlobReadCallback`: gets the portion of the blob that was requested, and
/// the total size of the blob. The total size is 0 if an error occurred.
pub type BlobReadCallback = Box<dyn FnOnce(Vec<u8>, i64)>;

/// A byte range of a blob, `BlobReader::Range`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range {
    pub offset: u64,
    pub length: u64,
}

/// `mojo::DataPipeDrainer::Client`.
pub trait DataPipeDrainerClient {
    fn on_data_available(&self, data: &[u8]);
    fn on_data_complete(&self);
}

/// `mojo::DataPipeDrainer`. Dropping it stops the drain.
pub trait DataPipeDrainer {}

/// Starts a drainer on `body` that reports to `client`.
pub trait DataPipeDrainerFactory {
    fn start(
        &self,
        body: DataPipeConsumer,
        client: Rc<dyn DataPipeDrainerClient>,
    ) -> Box<dyn DataPipeDrainer>;
}

/// The state of one reader. Its destructor is the C++ `~BlobReader`: it runs
/// the callback.
struct BlobReaderState {
    callback: Option<BlobReadCallback>,
    blob: Remote<dyn Blob>,
    receiver: Option<Receiver<dyn BlobReaderClient>>,
    drainer: Option<Box<dyn DataPipeDrainer>>,
    // Set by `on_calculated_size`.
    blob_length: Option<u64>,
    // A net error code, set by `on_complete` or when the client disconnects.
    status: Option<i32>,
    blob_data: Vec<u8>,
    data_complete: bool,
}

impl Drop for BlobReaderState {
    fn drop(&mut self) {
        if let Some(callback) = self.callback.take() {
            let length = self.blob_length.unwrap_or(0) as i64;
            callback(std::mem::take(&mut self.blob_data), length);
        }
    }
}

thread_local! {
    // The readers that are running. Each one is removed when it is done.
    static RUNNING: RefCell<Vec<Rc<RefCell<BlobReaderState>>>> = const { RefCell::new(Vec::new()) };
}

/// `BlobReader::MaybeComplete`: a reader is done when it has an error, or when
/// it has a status and all its data. Then it is deleted, which runs the
/// callback.
fn maybe_complete(reader: &Rc<RefCell<BlobReaderState>>) {
    let done = {
        let mut state = reader.borrow_mut();
        match state.status {
            None => false,
            Some(status) if status != OK => {
                state.blob_length = Some(0);
                true
            }
            Some(_) => state.data_complete,
        }
    };
    if done {
        // `delete this`: the last reference is dropped outside every borrow.
        let removed = RUNNING.with(|running| {
            let mut running = running.borrow_mut();
            let index = running.iter().position(|r| Rc::ptr_eq(r, reader));
            index.map(|index| running.remove(index))
        });
        drop(removed);
    }
}

/// `BlobReader::OnDisconnected`: the client went away before a status came.
fn on_disconnected(reader: &Rc<RefCell<BlobReaderState>>) {
    {
        let mut state = reader.borrow_mut();
        if state.status.is_none() {
            state.status = Some(ERR_FAILED);
        }
    }
    maybe_complete(reader);
}

/// The `blink::mojom::BlobReaderClient` of a reader. It holds the reader only
/// weakly.
struct ReceiverTarget {
    reader: Weak<RefCell<BlobReaderState>>,
}

impl BlobReaderClient for ReceiverTarget {
    fn on_calculated_size(&self, total_size: u64, _expected_content_size: u64) {
        if let Some(reader) = self.reader.upgrade() {
            reader.borrow_mut().blob_length = Some(total_size);
        }
    }

    fn on_complete(&self, status: i32, _data_length: u64) {
        if let Some(reader) = self.reader.upgrade() {
            reader.borrow_mut().status = Some(status);
            maybe_complete(&reader);
        }
    }
}

/// The drainer client of a reader. It holds the reader only weakly.
struct DrainerTarget {
    reader: Weak<RefCell<BlobReaderState>>,
}

impl DataPipeDrainerClient for DrainerTarget {
    fn on_data_available(&self, data: &[u8]) {
        if let Some(reader) = self.reader.upgrade() {
            reader.borrow_mut().blob_data.extend_from_slice(data);
        }
    }

    fn on_data_complete(&self) {
        if let Some(reader) = self.reader.upgrade() {
            reader.borrow_mut().data_complete = true;
            maybe_complete(&reader);
        }
    }
}

/// `BlobReader::Start` with the constructor: creates the pipes, asks the blob
/// for its contents and starts the drain. The reader is kept in [`RUNNING`]
/// until it is done.
fn start_reader(
    queue: &TaskQueue,
    factory: &dyn DataPipeDrainerFactory,
    blob: PendingRemote<dyn Blob>,
    callback: BlobReadCallback,
    read_range: Option<Range>,
) {
    let (producer, consumer) = data_pipe(PIPE_CAPACITY);
    let reader = Rc::new(RefCell::new(BlobReaderState {
        callback: Some(callback),
        blob: blob.bind(),
        receiver: None,
        drainer: None,
        blob_length: None,
        status: None,
        blob_data: Vec::new(),
        data_complete: false,
    }));

    // The client receiver, bound to the reader. Its remote goes to the blob.
    let (client_remote, client_receiver) = pipe::<dyn BlobReaderClient>(queue);
    let target: Rc<dyn BlobReaderClient> = Rc::new(ReceiverTarget {
        reader: Rc::downgrade(&reader),
    });
    let receiver = client_receiver.bind(target);
    let weak = Rc::downgrade(&reader);
    receiver.set_disconnect_handler(move || {
        if let Some(reader) = weak.upgrade() {
            on_disconnected(&reader);
        }
    });
    {
        let mut state = reader.borrow_mut();
        state.receiver = Some(receiver);
    }

    {
        let state = reader.borrow();
        match read_range {
            Some(range) => state.blob.call(move |blob| {
                blob.read_range(range.offset, range.length, producer, Some(client_remote));
            }),
            None => state.blob.call(move |blob| {
                blob.read_all(producer, Some(client_remote));
            }),
        }
    }

    let drainer = factory.start(
        consumer,
        Rc::new(DrainerTarget {
            reader: Rc::downgrade(&reader),
        }),
    );
    reader.borrow_mut().drainer = Some(drainer);
    RUNNING.with(|running| running.borrow_mut().push(reader));
}

/// `BlobReader::Read`: reads all of `blob`. The callback gets its contents and
/// size, on a later task of `queue`.
pub fn read(
    queue: &TaskQueue,
    factory: &dyn DataPipeDrainerFactory,
    blob: PendingRemote<dyn Blob>,
    callback: BlobReadCallback,
) {
    start_reader(queue, factory, blob, callback, None);
}

/// `BlobReader::Read` with an offset and a length.
///
/// # Panics
///
/// Panics if `length` is zero, or if `offset + length` does not fit in 64
/// bits. The C++ `CHECK`s do the same. (`offset >= 0` holds for every `u64`,
/// so that check of the C++ is not written here.)
pub fn read_range(
    queue: &TaskQueue,
    factory: &dyn DataPipeDrainerFactory,
    blob: PendingRemote<dyn Blob>,
    callback: BlobReadCallback,
    offset: u64,
    length: u64,
) {
    assert!(length > 0, "BlobReader::read_range with length 0");
    assert!(
        offset <= u64::MAX - length,
        "BlobReader::read_range past the end of the blob"
    );
    start_reader(
        queue,
        factory,
        blob,
        callback,
        Some(Range { offset, length }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::bindings::{DataPipeError, DataPipeProducer};
    use net_base_s2::net_errors::ERR_FAILED as NET_ERR_FAILED;
    use std::cell::Cell;

    // Pumps the drainers of the fake factory, and runs the queue, until
    // nothing changes. This stands in for the waits of the C++ tests.
    const PULL_LIMIT: usize = 1_000;

    /// A drainer that reads its pipe when the test pumps it.
    struct FakeDrainerInner {
        consumer: RefCell<Option<DataPipeConsumer>>,
        client: Rc<dyn DataPipeDrainerClient>,
        stopped: Cell<bool>,
        complete: Cell<bool>,
    }

    impl FakeDrainerInner {
        // Returns true if anything was delivered or completed.
        fn pump(&self) -> bool {
            if self.complete.get() || self.stopped.get() {
                return false;
            }
            let mut changed = false;
            loop {
                let result = match self.consumer.borrow().as_ref() {
                    Some(consumer) => consumer.read(64 * 1024),
                    None => return changed,
                };
                match result {
                    Ok(bytes) => {
                        changed = true;
                        self.client.on_data_available(&bytes);
                    }
                    Err(DataPipeError::ShouldWait) => return changed,
                    Err(DataPipeError::Closed) => {
                        self.complete.set(true);
                        self.consumer.borrow_mut().take();
                        self.client.on_data_complete();
                        return true;
                    }
                }
            }
        }
    }

    /// The result that the callback of a reader stores.
    type ResultSink = Rc<RefCell<Option<(Vec<u8>, i64)>>>;

    struct FakeDrainer(Rc<FakeDrainerInner>);

    impl DataPipeDrainer for FakeDrainer {}

    impl Drop for FakeDrainer {
        fn drop(&mut self) {
            self.0.stopped.set(true);
        }
    }

    #[derive(Default)]
    struct FakeDrainerFactory {
        drainers: RefCell<Vec<Rc<FakeDrainerInner>>>,
    }

    impl FakeDrainerFactory {
        // Pumps every drainer once. Returns true if any of them changed.
        fn pump_all(&self) -> bool {
            let drainers: Vec<Rc<FakeDrainerInner>> = self.drainers.borrow().clone();
            let mut changed = false;
            for drainer in &drainers {
                changed |= drainer.pump();
            }
            self.drainers
                .borrow_mut()
                .retain(|drainer| !drainer.complete.get() && !drainer.stopped.get());
            changed
        }
    }

    impl DataPipeDrainerFactory for FakeDrainerFactory {
        fn start(
            &self,
            body: DataPipeConsumer,
            client: Rc<dyn DataPipeDrainerClient>,
        ) -> Box<dyn DataPipeDrainer> {
            let inner = Rc::new(FakeDrainerInner {
                consumer: RefCell::new(Some(body)),
                client,
                stopped: Cell::new(false),
                complete: Cell::new(false),
            });
            self.drainers.borrow_mut().push(Rc::clone(&inner));
            Box::new(FakeDrainer(inner))
        }
    }

    // Reports when the drain of the reader is complete, as the C++ test
    // subclass does after the base class handled it.
    struct ObservingClient {
        inner: Rc<dyn DataPipeDrainerClient>,
        data_complete: Rc<Cell<bool>>,
    }

    impl DataPipeDrainerClient for ObservingClient {
        fn on_data_available(&self, data: &[u8]) {
            self.inner.on_data_available(data);
        }

        fn on_data_complete(&self) {
            self.inner.on_data_complete();
            self.data_complete.set(true);
        }
    }

    struct ObservingFactory {
        inner: Rc<FakeDrainerFactory>,
        data_complete: Rc<Cell<bool>>,
    }

    impl DataPipeDrainerFactory for ObservingFactory {
        fn start(
            &self,
            body: DataPipeConsumer,
            client: Rc<dyn DataPipeDrainerClient>,
        ) -> Box<dyn DataPipeDrainer> {
            self.inner.start(
                body,
                Rc::new(ObservingClient {
                    inner: client,
                    data_complete: Rc::clone(&self.data_complete),
                }),
            )
        }
    }

    // A blob that the test controls. It keeps the producer and the client
    // that `read_all` gives it.
    #[derive(Default)]
    struct ControllableBlob {
        client: RefCell<Option<Remote<dyn BlobReaderClient>>>,
        producer: RefCell<Option<DataPipeProducer>>,
        range: Cell<Option<(u64, u64)>>,
    }

    impl ControllableBlob {
        fn write_and_close(&self, data: &[u8]) {
            let producer = self.producer.borrow_mut().take();
            let producer = producer.expect("read_all was not called");
            assert_eq!(Ok(true), producer.write_all_or_none(data));
            drop(producer);
        }
    }

    impl Blob for ControllableBlob {
        fn clone(&self, _blob: chromium_mojom::bindings::PendingReceiver<dyn Blob>) {
            panic!("not used by the blob reader tests");
        }

        fn as_data_pipe_getter(
            &self,
            _data_pipe_getter: chromium_mojom::bindings::PendingReceiver<
                dyn chromium_mojom::services::network::public::mojom::data_pipe_getter::DataPipeGetter,
            >,
        ) {
            panic!("not used by the blob reader tests");
        }

        fn read_all(
            &self,
            pipe: DataPipeProducer,
            client: Option<PendingRemote<dyn BlobReaderClient>>,
        ) {
            *self.producer.borrow_mut() = Some(pipe);
            *self.client.borrow_mut() = client.map(PendingRemote::bind);
        }

        fn read_range(
            &self,
            offset: u64,
            length: u64,
            pipe: DataPipeProducer,
            client: Option<PendingRemote<dyn BlobReaderClient>>,
        ) {
            self.range.set(Some((offset, length)));
            *self.producer.borrow_mut() = Some(pipe);
            *self.client.borrow_mut() = client.map(PendingRemote::bind);
        }

        fn get_metadata(
            &self,
            _callback: Box<
                dyn FnOnce(
                    Option<
                        chromium_mojom::third_party::blink::public::mojom::blob::blob::BlobMetadata,
                    >,
                ),
            >,
        ) {
            panic!("not used by the blob reader tests");
        }

        fn get_internal_uuid(&self, _callback: Box<dyn FnOnce(String)>) {
            panic!("not used by the blob reader tests");
        }
    }

    // The test fixture: the blob, the queue, the fake drainers and the result.
    struct Fixture {
        queue: TaskQueue,
        factory: Rc<FakeDrainerFactory>,
        blob: Rc<ControllableBlob>,
        data_complete: Rc<Cell<bool>>,
        result: ResultSink,
        _blob_receiver: Receiver<dyn Blob>,
    }

    impl Fixture {
        // `SetUp` of the C++ fixture: starts an observed reader on a blob that
        // the fixture controls.
        fn new() -> Self {
            let queue = TaskQueue::default();
            let factory = Rc::new(FakeDrainerFactory::default());
            let blob = Rc::new(ControllableBlob::default());
            let (remote, receiver_end) = pipe::<dyn Blob>(&queue);
            let blob_receiver = receiver_end.bind(Rc::clone(&blob) as Rc<dyn Blob>);
            let data_complete = Rc::new(Cell::new(false));
            let result = Rc::new(RefCell::new(None));
            let sink = Rc::clone(&result);
            let observing = ObservingFactory {
                inner: Rc::clone(&factory),
                data_complete: Rc::clone(&data_complete),
            };
            start_reader(
                &queue,
                &observing,
                remote,
                Box::new(move |data, length| *sink.borrow_mut() = Some((data, length))),
                None,
            );
            let fixture = Self {
                queue,
                factory,
                blob,
                data_complete,
                result,
                _blob_receiver: blob_receiver,
            };
            fixture.settle();
            fixture
        }

        // Runs the queue and pumps the drainers until nothing changes.
        fn settle(&self) {
            for _ in 0..PULL_LIMIT {
                self.queue.run_until_idle();
                if !self.factory.pump_all() {
                    self.queue.run_until_idle();
                    return;
                }
            }
            panic!("the blob reader did not settle");
        }

        // Makes a call to the client of the reader, as the blob would.
        fn client_call(&self, call: impl FnOnce(&(dyn BlobReaderClient + 'static)) + 'static) {
            let client = self.blob.client.borrow();
            client.as_ref().expect("the client is bound").call(call);
        }

        fn client_reset(&self) {
            let client = self.blob.client.borrow_mut().take();
            drop(client);
        }

        fn client_bound(&self) -> bool {
            self.blob.client.borrow().is_some()
        }

        fn write_and_close(&self, data: &[u8]) {
            self.blob.write_and_close(data);
            self.settle();
        }

        fn result(&self) -> Option<(Vec<u8>, i64)> {
            self.result.borrow().clone()
        }
    }

    // `BlobReaderDisconnectedTest.ReceiverDroppedBeforeRead`.
    #[test]
    fn receiver_dropped_before_read() {
        let queue = TaskQueue::default();
        let factory = FakeDrainerFactory::default();
        let (blob, receiver) = pipe::<dyn Blob>(&queue);
        drop(receiver);
        let result = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&result);
        read(
            &queue,
            &factory,
            blob,
            Box::new(move |data, length| *sink.borrow_mut() = Some((data, length))),
        );
        for _ in 0..PULL_LIMIT {
            queue.run_until_idle();
            if !factory.pump_all() {
                break;
            }
        }
        assert_eq!(Some((Vec::new(), 0)), *result.borrow());
    }

    #[test]
    fn waits_for_on_complete_after_pipe_closes() {
        let fixture = Fixture::new();
        fixture.client_call(|client| client.on_calculated_size(4, 4));
        fixture.settle();
        fixture.write_and_close(b"data");
        assert!(fixture.data_complete.get());
        assert_eq!(None, fixture.result());
        fixture.client_call(|client| client.on_complete(OK, 4));
        fixture.settle();
        assert_eq!(Some((b"data".to_vec(), 4)), fixture.result());
    }

    #[test]
    fn waits_for_data_after_on_complete() {
        let fixture = Fixture::new();
        fixture.client_call(|client| client.on_calculated_size(4, 4));
        fixture.client_call(|client| client.on_complete(OK, 4));
        fixture.settle();
        assert_eq!(None, fixture.result());
        fixture.write_and_close(b"data");
        assert_eq!(Some((b"data".to_vec(), 4)), fixture.result());
    }

    #[test]
    fn read_error_after_pipe_closes() {
        let fixture = Fixture::new();
        fixture.client_call(|client| client.on_calculated_size(8, 8));
        fixture.settle();
        fixture.write_and_close(b"data");
        assert!(fixture.data_complete.get());
        assert_eq!(None, fixture.result());
        fixture.client_call(|client| client.on_complete(NET_ERR_FAILED, 4));
        fixture.settle();
        // The data that came is still passed on, and the size is zero.
        assert_eq!(Some((b"data".to_vec(), 0)), fixture.result());
    }

    #[test]
    fn read_error_before_size() {
        let fixture = Fixture::new();
        fixture.client_call(|client| client.on_complete(NET_ERR_FAILED, 0));
        fixture.settle();
        assert_eq!(Some((Vec::new(), 0)), fixture.result());
    }

    #[test]
    fn disconnect_while_waiting_for_on_complete() {
        let fixture = Fixture::new();
        fixture.client_call(|client| client.on_calculated_size(4, 4));
        fixture.settle();
        fixture.write_and_close(b"data");
        assert!(fixture.data_complete.get());
        assert_eq!(None, fixture.result());
        fixture.client_reset();
        fixture.settle();
        assert_eq!(Some((b"data".to_vec(), 0)), fixture.result());
    }

    #[test]
    fn disconnect_before_size() {
        let fixture = Fixture::new();
        assert!(fixture.client_bound());
        fixture.client_reset();
        fixture.settle();
        assert_eq!(Some((Vec::new(), 0)), fixture.result());
    }

    #[test]
    fn disconnect_after_on_complete_still_waits_for_data() {
        let fixture = Fixture::new();
        fixture.client_call(|client| client.on_calculated_size(4, 4));
        fixture.client_call(|client| client.on_complete(OK, 4));
        fixture.settle();
        fixture.client_reset();
        fixture.settle();
        // The status is already there, so the disconnect does not replace it.
        assert_eq!(None, fixture.result());
        fixture.write_and_close(b"data");
        assert_eq!(Some((b"data".to_vec(), 4)), fixture.result());
    }

    #[test]
    fn read_range_passes_the_range_to_the_blob() {
        let fixture = Fixture::new();
        let (remote, receiver_end) = pipe::<dyn Blob>(&fixture.queue);
        let blob = Rc::new(ControllableBlob::default());
        let _receiver = receiver_end.bind(Rc::clone(&blob) as Rc<dyn Blob>);
        let sink = Rc::new(RefCell::new(None));
        let keep = Rc::clone(&sink);
        read_range(
            &fixture.queue,
            &*fixture.factory,
            remote,
            Box::new(move |data, length| *keep.borrow_mut() = Some((data, length))),
            10,
            20,
        );
        fixture.settle();
        assert_eq!(Some((10, 20)), blob.range.get());
        assert!(blob.client.borrow().is_some());
    }

    #[test]
    #[should_panic(expected = "length 0")]
    fn read_range_with_zero_length_panics() {
        let queue = TaskQueue::default();
        let factory = FakeDrainerFactory::default();
        let (blob, _receiver) = pipe::<dyn Blob>(&queue);
        read_range(&queue, &factory, blob, Box::new(|_, _| {}), 0, 0);
    }
}
