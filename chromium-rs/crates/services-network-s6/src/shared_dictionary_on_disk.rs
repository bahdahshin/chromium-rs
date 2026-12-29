// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/shared_dictionary/shared_dictionary_on_disk.{h,cc}`.
//!
//! The dictionary binary is read from the second stream of a disk cache entry
//! (index 1). The entry is opened when the object is created.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time};
use net_base_s2::hash_value::SHA256HashValue;
use net_base_s2::net_error_list::{Error, ERR_FAILED, ERR_IO_PENDING, OK};
use net_base_s4::io_buffer::{FillOnceIOBuffer, IOBuffer};
use net_device_bound_sessions_s1::shared_dictionary::SharedDictionary;
use net_disk_cache_s4::sql::exclusive_operation_coordinator::ScopedClosureRunner;
use net_http_s4::disk_cache::{Entry, EntryResult};
use services_network_s5::shared_dictionary::shared_dictionary_disk_cache::SharedDictionaryDiskCache;

/// A callback that `ReadAll` queued until the data is ready.
type ReadAllCallback = Box<dyn FnOnce(i32)>;

/// `kHistogramPrefix`.
const HISTOGRAM_PREFIX: &str = "Net.SharedDictionaryOnDisk.";

/// The index of the disk cache stream that holds the dictionary binary.
const DICTIONARY_STREAM_INDEX: i32 = 1;

/// `SharedDictionaryOnDisk::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Loading,
    Done,
    Failed,
}

/// `network::SharedDictionaryOnDisk`: a shared dictionary that is read from
/// the disk cache. Its constructor starts loading the entry, so `read_all` may
/// already return `OK` when the data has been read into memory.
pub struct SharedDictionaryOnDisk {
    state: Cell<State>,
    size: usize,
    hash: SHA256HashValue,
    id: String,
    /// `disk_cache_error_callback_`: run once, when the state becomes failed.
    disk_cache_error_callback: RefCell<Option<Box<dyn FnOnce()>>>,
    /// `readall_callbacks_`: run when the state leaves `Loading`.
    readall_callbacks: RefCell<Vec<ReadAllCallback>>,
    /// `entry_`: the open entry, closed when it is released.
    entry: RefCell<Option<Box<dyn Entry>>>,
    /// `data_`: the dictionary binary, once it has been read.
    data: RefCell<Option<Rc<dyn IOBuffer>>>,
    /// `on_deleted_closure_runner_`: runs when this object is dropped.
    _on_deleted_closure_runner: ScopedClosureRunner,
    histograms: Histograms,
    clock: Rc<dyn Clock>,
}

impl SharedDictionaryOnDisk {
    /// Creates the dictionary and starts opening its entry, which has the key
    /// `disk_cache_key_token`, in `disk_cache`. The C++ constructor is the same,
    /// and it needs the object before it can open the entry, so this returns
    /// the `Rc` that the callbacks hold a `Weak` of.
    ///
    /// `size` is the size of the binary that the metadata gives. The entry is
    /// checked against it when it is opened, and the buffer is only allocated
    /// after that check.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        size: usize,
        hash: &SHA256HashValue,
        id: &str,
        disk_cache_key_token: &chromium_base::token::UnguessableToken,
        disk_cache: &SharedDictionaryDiskCache,
        disk_cache_error_callback: Box<dyn FnOnce()>,
        on_deleted_closure_runner: ScopedClosureRunner,
        histograms: &Histograms,
        clock: Rc<dyn Clock>,
    ) -> Rc<Self> {
        let open_start_time = clock.now();
        let this = Rc::new(Self {
            state: Cell::new(State::Loading),
            size,
            hash: *hash,
            id: id.to_owned(),
            disk_cache_error_callback: RefCell::new(Some(disk_cache_error_callback)),
            readall_callbacks: RefCell::new(Vec::new()),
            entry: RefCell::new(None),
            data: RefCell::new(None),
            _on_deleted_closure_runner: on_deleted_closure_runner,
            histograms: histograms.clone(),
            clock,
        });
        let weak: Weak<Self> = Rc::downgrade(&this);
        let result = disk_cache.open_or_create_entry(
            &disk_cache_key_token.to_string(),
            /*create=*/ false,
            Box::new(move |result| {
                if let Some(this) = weak.upgrade() {
                    this.on_entry(open_start_time, result);
                }
            }),
        );
        // The callback is only called when the result is pending, so a result
        // that is ready now is handled here.
        if result.net_error() != ERR_IO_PENDING {
            this.on_entry(open_start_time, result);
        }
        this
    }

    /// `OnEntry`: the entry has been opened, or the open has failed.
    fn on_entry(self: &Rc<Self>, open_start_time: Time, mut result: EntryResult) {
        let succeeded = result.net_error() == OK;
        let now = self.clock.now();
        self.histograms.record(
            &format!(
                "{HISTOGRAM_PREFIX}OpenEntryLatency.{}",
                if succeeded { "Success" } else { "Failure" }
            ),
            (now - open_start_time).in_millis(),
        );
        if !succeeded {
            self.set_state(State::Failed);
            return;
        }
        let Some(entry) = result.release_entry() else {
            self.set_state(State::Failed);
            return;
        };
        *self.entry.borrow_mut() = Some(entry);

        // `static_cast<size_t>(entry_->GetDataSize(1)) != size_`: a negative
        // size is a mismatch too.
        let data_size = self
            .entry
            .borrow()
            .as_ref()
            .map_or(-1, |entry| entry.get_data_size(DICTIONARY_STREAM_INDEX));
        if usize::try_from(data_size).ok() != Some(self.size) {
            // As in the C++, the entry stays open until the dictionary is dropped.
            self.set_state(State::Failed);
            return;
        }

        let Ok(buffer_len) = i32::try_from(self.size) else {
            // The C++ passes `size_` to an `int` parameter. A dictionary larger
            // than an `int` is not read, and the entry fails.
            self.close_entry();
            self.set_state(State::Failed);
            return;
        };
        let buffer: Rc<dyn IOBuffer> = Rc::new(FillOnceIOBuffer::new(self.size));
        *self.data.borrow_mut() = Some(buffer.clone());

        // The entry is taken out of the cell while `read_data` runs, so that a
        // callback that runs inside the call can use the cell.
        let Some(mut entry) = self.entry.borrow_mut().take() else {
            return;
        };
        let weak = Rc::downgrade(self);
        let rv = entry.read_data(
            DICTIONARY_STREAM_INDEX,
            0,
            buffer,
            buffer_len,
            Box::new(move |rv| {
                if let Some(this) = weak.upgrade() {
                    this.on_data_read(now, rv);
                }
            }),
        );
        if rv != ERR_IO_PENDING {
            entry.close();
            drop(entry);
            self.on_data_read(now, rv);
        } else if self.state.get() == State::Loading {
            *self.entry.borrow_mut() = Some(entry);
        } else {
            // The callback has already run inside the call, so the read is over.
            entry.close();
        }
    }

    /// `OnDataRead`: the binary has been read, or the read has failed.
    fn on_data_read(&self, read_start_time: Time, result: i32) {
        let succeeded = usize::try_from(result).ok() == Some(self.size);
        let now = self.clock.now();
        self.histograms.record(
            &format!(
                "{HISTOGRAM_PREFIX}ReadDataLatency.{}",
                if succeeded { "Success" } else { "Failure" }
            ),
            (now - read_start_time).in_millis(),
        );
        self.close_entry();
        self.set_state(if succeeded {
            State::Done
        } else {
            State::Failed
        });
    }

    /// Closes the entry, as `entry_.reset()` does in C++.
    fn close_entry(&self) {
        let entry = self.entry.borrow_mut().take();
        if let Some(mut entry) = entry {
            entry.close();
        }
    }

    /// `SetState`: moves out of `Loading`, and runs the callbacks that wait
    /// for it. The error callback runs first, and the `read_all` callbacks run
    /// after that, in the order they were added.
    ///
    /// # Panics
    ///
    /// Panics if `state` is `Loading`, or if the state has already left
    /// `Loading`. The C++ CHECKs both.
    fn set_state(&self, state: State) {
        assert_ne!(State::Loading, state);
        assert_eq!(State::Loading, self.state.get());
        self.state.set(state);
        let readall_callbacks = std::mem::take(&mut *self.readall_callbacks.borrow_mut());
        if state == State::Failed {
            // Taken out of the cell before it runs, so that the callback can
            // call this object again. A callback is kept when the state is Done,
            // as the C++ keeps it until the object is destroyed.
            let error_callback = self.disk_cache_error_callback.borrow_mut().take();
            if let Some(error_callback) = error_callback {
                error_callback();
            }
        }
        for readall_callback in readall_callbacks {
            match state {
                State::Done => readall_callback(OK),
                State::Failed => readall_callback(ERR_FAILED),
                State::Loading => {}
            }
        }
    }
}

impl SharedDictionary for SharedDictionaryOnDisk {
    /// `ReadAll`: `OK` when the binary is loaded, `ERR_FAILED` when loading
    /// failed, and otherwise `callback` is kept and `ERR_IO_PENDING` is
    /// returned.
    fn read_all(&self, callback: Box<dyn FnOnce(i32)>) -> Error {
        match self.state.get() {
            State::Done => OK,
            State::Failed => ERR_FAILED,
            State::Loading => {
                self.readall_callbacks.borrow_mut().push(callback);
                ERR_IO_PENDING
            }
        }
    }

    /// `data`: the binary. Only valid after `read_all` has returned `OK`.
    ///
    /// # Panics
    ///
    /// Panics if the binary is not loaded, as the C++ CHECK does.
    fn data(&self) -> Option<Rc<dyn IOBuffer>> {
        assert_eq!(State::Done, self.state.get());
        self.data.borrow().clone()
    }

    fn size(&self) -> usize {
        self.size
    }

    fn hash(&self) -> &SHA256HashValue {
        &self.hash
    }

    fn id(&self) -> &str {
        &self.id
    }
}

impl Drop for SharedDictionaryOnDisk {
    /// The entry is closed when the dictionary is destroyed, as `entry_` is in
    /// C++.
    fn drop(&mut self) {
        if let Some(mut entry) = self.entry.borrow_mut().take() {
            entry.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;
    use chromium_base::token::{TestRandom, UnguessableToken};
    use net_base_s2::net_error_list::{ERR_IO_PENDING, ERR_NOT_IMPLEMENTED};
    use net_base_s2::request_priority::RequestPriority;
    use net_base_s4::cache_type::CacheType;
    use net_http_s4::disk_cache::{
        Backend, BackendFileOperationsFactory, BackendIterator, BackendResult,
        BackendResultCallback, EntryResultCallback, GetEntryCountCallback, RangeResult,
        RangeResultCallback,
    };
    use services_network_s5::shared_dictionary::shared_dictionary_disk_cache::CreateBackendFn;
    use std::path::Path;

    /// `net::CompletionOnceCallback`, as the disk cache traits take it.
    type CompletionOnceCallback = Box<dyn FnOnce(i32)>;

    /// `kTestData` of the C++ unit test.
    const TEST_DATA: &str = "hello world";

    /// A callback slot that a fake fills and the test takes out later.
    type Slot<T> = Rc<RefCell<Option<T>>>;

    /// What `Backend::OpenEntry` does in one test.
    type OpenEntryAction = Box<dyn FnOnce(EntryResultCallback) -> EntryResult>;

    /// A backend whose `OpenEntry` runs the test's action. Every other method
    /// reports that it is not implemented, as the C++ mocks would fail the test.
    struct FakeBackend {
        open_entry: Slot<OpenEntryAction>,
    }

    impl Backend for FakeBackend {
        fn get_cache_type(&self) -> CacheType {
            CacheType::DiskCache
        }
        fn get_entry_count(&self, _callback: GetEntryCountCallback) -> Result<i32, Error> {
            Err(ERR_NOT_IMPLEMENTED)
        }
        fn open_or_create_entry(
            &mut self,
            _key: &[u8],
            _priority: RequestPriority,
            _callback: EntryResultCallback,
        ) -> EntryResult {
            EntryResult::make_error(ERR_NOT_IMPLEMENTED)
        }
        fn open_entry(
            &mut self,
            _key: &[u8],
            _priority: RequestPriority,
            callback: EntryResultCallback,
        ) -> EntryResult {
            let action = self.open_entry.borrow_mut().take();
            match action {
                Some(action) => action(callback),
                None => EntryResult::make_error(ERR_NOT_IMPLEMENTED),
            }
        }
        fn create_entry(
            &mut self,
            _key: &[u8],
            _priority: RequestPriority,
            _callback: EntryResultCallback,
        ) -> EntryResult {
            EntryResult::make_error(ERR_NOT_IMPLEMENTED)
        }
        fn doom_entry(
            &mut self,
            _key: &[u8],
            _priority: RequestPriority,
            _callback: CompletionOnceCallback,
        ) -> Error {
            ERR_NOT_IMPLEMENTED
        }
        fn doom_all_entries(&mut self, _callback: CompletionOnceCallback) -> Error {
            ERR_NOT_IMPLEMENTED
        }
        fn doom_entries_between(
            &mut self,
            _initial_time: Time,
            _end_time: Time,
            _callback: CompletionOnceCallback,
        ) -> Error {
            ERR_NOT_IMPLEMENTED
        }
        fn doom_entries_since(
            &mut self,
            _initial_time: Time,
            _callback: CompletionOnceCallback,
        ) -> Error {
            ERR_NOT_IMPLEMENTED
        }
        fn calculate_size_of_all_entries(&mut self, _callback: Box<dyn FnOnce(i64)>) -> i64 {
            ERR_NOT_IMPLEMENTED as i64
        }
        fn create_iterator(&mut self) -> Box<dyn BackendIterator> {
            Box::new(FakeIterator)
        }
        fn get_stats(&mut self, _stats: &mut Vec<(Vec<u8>, Vec<u8>)>) {}
        fn on_external_cache_hit(&mut self, _key: &[u8]) {}
        fn max_file_size(&self) -> i64 {
            0
        }
        fn set_max_bytes(&mut self, _max_bytes: i64) {}
        fn get_max_bytes_for_testing(&self) -> i64 {
            0
        }
    }

    struct FakeIterator;

    impl BackendIterator for FakeIterator {
        fn open_next_entry(&mut self, _callback: EntryResultCallback) -> EntryResult {
            EntryResult::make_error(ERR_NOT_IMPLEMENTED)
        }
    }

    /// A `read_data` action: index, offset, buffer, length and callback.
    type ReadDataAction =
        Box<dyn FnMut(i32, i64, Rc<dyn IOBuffer>, i32, CompletionOnceCallback) -> i32>;

    /// An entry with a fixed data size and a scripted `ReadData`.
    struct FakeEntry {
        data_size: i64,
        read_data: ReadDataAction,
    }

    impl Entry for FakeEntry {
        fn doom(&mut self) {}
        fn close(&mut self) {}
        fn get_key(&self) -> Vec<u8> {
            Vec::new()
        }
        fn get_last_used(&self) -> Time {
            Time::default()
        }
        fn get_data_size(&self, _index: i32) -> i64 {
            self.data_size
        }
        fn read_data(
            &mut self,
            index: i32,
            offset: i64,
            buf: Rc<dyn IOBuffer>,
            buf_len: i32,
            callback: CompletionOnceCallback,
        ) -> i32 {
            (self.read_data)(index, offset, buf, buf_len, callback)
        }
        fn write_data(
            &mut self,
            _index: i32,
            _offset: i64,
            _buf: Rc<dyn IOBuffer>,
            _buf_len: i32,
            _callback: CompletionOnceCallback,
            _truncate: bool,
        ) -> i32 {
            ERR_NOT_IMPLEMENTED
        }
        fn read_sparse_data(
            &mut self,
            _offset: i64,
            _buf: Rc<dyn IOBuffer>,
            _buf_len: i32,
            _callback: CompletionOnceCallback,
        ) -> i32 {
            ERR_NOT_IMPLEMENTED
        }
        fn write_sparse_data(
            &mut self,
            _offset: i64,
            _buf: Rc<dyn IOBuffer>,
            _buf_len: i32,
            _callback: CompletionOnceCallback,
        ) -> i32 {
            ERR_NOT_IMPLEMENTED
        }
        fn get_available_range(
            &mut self,
            _offset: i64,
            _len: i32,
            _callback: RangeResultCallback,
        ) -> RangeResult {
            RangeResult::default()
        }
        fn could_be_sparse(&self) -> bool {
            false
        }
        fn cancel_sparse_io(&mut self) {}
        fn ready_for_sparse_io(&mut self, _callback: CompletionOnceCallback) -> Error {
            ERR_NOT_IMPLEMENTED
        }
        fn set_last_used_time_for_test(&mut self, _time: Time) {}
    }

    /// A disk cache whose backend is the fake, created and initialized.
    fn disk_cache(open_entry: Option<OpenEntryAction>) -> SharedDictionaryDiskCache {
        let slot: Slot<OpenEntryAction> = Rc::new(RefCell::new(open_entry));
        let create: CreateBackendFn = Box::new(
            move |_path: &Path,
                  _factory: Option<Rc<dyn BackendFileOperationsFactory>>,
                  _callback: BackendResultCallback| {
                BackendResult::make(Box::new(FakeBackend {
                    open_entry: Rc::clone(&slot),
                }))
            },
        );
        let cache = SharedDictionaryDiskCache::with_create_cache_backend(create);
        cache.initialize(Path::new(""), None);
        cache
    }

    /// `SHA256HashValue({{0x00, 0x01}})`: the first two bytes are set.
    fn test_hash() -> SHA256HashValue {
        let mut data = [0u8; 32];
        data[1] = 0x01;
        data
    }

    /// `SharedDictionaryOnDisk` with the test's error callback and no
    /// on-deleted closure.
    fn dictionary(
        size: usize,
        cache: &SharedDictionaryDiskCache,
        error_callback: Box<dyn FnOnce()>,
    ) -> Rc<SharedDictionaryOnDisk> {
        SharedDictionaryOnDisk::new(
            size,
            &test_hash(),
            "",
            &UnguessableToken::create(&TestRandom(Cell::new(1))),
            cache,
            error_callback,
            ScopedClosureRunner::new(Box::new(|| {})),
            &Histograms::default(),
            Rc::new(TestClock::default()),
        )
    }

    fn flag() -> Rc<Cell<bool>> {
        Rc::new(Cell::new(false))
    }

    fn run_open(slot: &Slot<EntryResultCallback>, result: EntryResult) {
        let callback = slot.borrow_mut().take().expect("open entry callback");
        callback(result);
    }

    fn text_len() -> usize {
        TEST_DATA.len()
    }

    #[test]
    fn async_open_entry_failure() {
        let open_callback: Slot<EntryResultCallback> = Rc::new(RefCell::new(None));
        let open_slot = Rc::clone(&open_callback);
        let cache = disk_cache(Some(Box::new(move |callback| {
            *open_slot.borrow_mut() = Some(callback);
            EntryResult::make_error(ERR_IO_PENDING)
        })));
        let error_called = flag();
        let error_flag = Rc::clone(&error_called);
        let dict = dictionary(text_len(), &cache, Box::new(move || error_flag.set(true)));
        let finished = flag();
        let finished_flag = Rc::clone(&finished);
        let error_flag = Rc::clone(&error_called);
        assert_eq!(
            ERR_IO_PENDING,
            dict.read_all(Box::new(move |rv| {
                assert_eq!(ERR_FAILED, rv);
                assert!(error_flag.get());
                finished_flag.set(true);
            }))
        );
        run_open(&open_callback, EntryResult::make_error(ERR_FAILED));
        assert!(finished.get());
        // ReadAll() synchronously returns ERR_FAILED now.
        assert_eq!(
            ERR_FAILED,
            dict.read_all(Box::new(|_| panic!("callback must not run")))
        );
    }

    #[test]
    fn sync_open_entry_failure() {
        let cache = disk_cache(Some(Box::new(|_callback| {
            EntryResult::make_error(ERR_FAILED)
        })));
        let error_called = flag();
        let error_flag = Rc::clone(&error_called);
        let dict = dictionary(text_len(), &cache, Box::new(move || error_flag.set(true)));
        assert_eq!(
            ERR_FAILED,
            dict.read_all(Box::new(|_| panic!("callback must not run")))
        );
        assert!(error_called.get());
    }

    #[test]
    fn async_open_entry_async_read_data_failure() {
        let open_callback: Slot<EntryResultCallback> = Rc::new(RefCell::new(None));
        let open_slot = Rc::clone(&open_callback);
        let read_callback: Slot<CompletionOnceCallback> = Rc::new(RefCell::new(None));
        let read_slot = Rc::clone(&read_callback);
        let cache = disk_cache(Some(Box::new(move |callback| {
            *open_slot.borrow_mut() = Some(callback);
            EntryResult::make_error(ERR_IO_PENDING)
        })));
        let error_called = flag();
        let error_flag = Rc::clone(&error_called);
        let dict = dictionary(text_len(), &cache, Box::new(move || error_flag.set(true)));
        let entry = FakeEntry {
            data_size: text_len() as i64,
            read_data: Box::new(move |index, offset, _buf, buf_len, callback| {
                assert_eq!(1, index);
                assert_eq!(0, offset);
                assert_eq!(text_len() as i32, buf_len);
                *read_slot.borrow_mut() = Some(callback);
                ERR_IO_PENDING
            }),
        };
        let finished = flag();
        let finished_flag = Rc::clone(&finished);
        let error_flag = Rc::clone(&error_called);
        assert_eq!(
            ERR_IO_PENDING,
            dict.read_all(Box::new(move |rv| {
                assert_eq!(ERR_FAILED, rv);
                assert!(error_flag.get());
                finished_flag.set(true);
            }))
        );
        run_open(&open_callback, EntryResult::make_opened(Box::new(entry)));
        let callback = read_callback.borrow_mut().take().expect("read callback");
        callback(ERR_FAILED);
        assert!(finished.get());
        // ReadAll() synchronously returns ERR_FAILED now.
        assert_eq!(
            ERR_FAILED,
            dict.read_all(Box::new(|_| panic!("callback must not run")))
        );
    }

    #[test]
    fn async_open_entry_sync_read_data_failure() {
        let open_callback: Slot<EntryResultCallback> = Rc::new(RefCell::new(None));
        let open_slot = Rc::clone(&open_callback);
        let cache = disk_cache(Some(Box::new(move |callback| {
            *open_slot.borrow_mut() = Some(callback);
            EntryResult::make_error(ERR_IO_PENDING)
        })));
        let error_called = flag();
        let error_flag = Rc::clone(&error_called);
        let dict = dictionary(text_len(), &cache, Box::new(move || error_flag.set(true)));
        let entry = FakeEntry {
            data_size: text_len() as i64,
            read_data: Box::new(|_index, _offset, _buf, _buf_len, _callback| ERR_FAILED),
        };
        let finished = flag();
        let finished_flag = Rc::clone(&finished);
        let error_flag = Rc::clone(&error_called);
        assert_eq!(
            ERR_IO_PENDING,
            dict.read_all(Box::new(move |rv| {
                assert_eq!(ERR_FAILED, rv);
                assert!(error_flag.get());
                finished_flag.set(true);
            }))
        );
        run_open(&open_callback, EntryResult::make_opened(Box::new(entry)));
        assert!(finished.get());
        // ReadAll() synchronously returns ERR_FAILED now.
        assert_eq!(
            ERR_FAILED,
            dict.read_all(Box::new(|_| panic!("callback must not run")))
        );
    }

    #[test]
    fn sync_open_entry_async_read_data_failure() {
        let read_callback: Slot<CompletionOnceCallback> = Rc::new(RefCell::new(None));
        let read_slot = Rc::clone(&read_callback);
        let entry = FakeEntry {
            data_size: text_len() as i64,
            read_data: Box::new(move |index, offset, _buf, buf_len, callback| {
                assert_eq!(1, index);
                assert_eq!(0, offset);
                assert_eq!(text_len() as i32, buf_len);
                *read_slot.borrow_mut() = Some(callback);
                ERR_IO_PENDING
            }),
        };
        let cache = disk_cache(Some(Box::new(move |_callback| {
            EntryResult::make_opened(Box::new(entry))
        })));
        let error_called = flag();
        let error_flag = Rc::clone(&error_called);
        let dict = dictionary(text_len(), &cache, Box::new(move || error_flag.set(true)));
        let finished = flag();
        let finished_flag = Rc::clone(&finished);
        let error_flag = Rc::clone(&error_called);
        assert_eq!(
            ERR_IO_PENDING,
            dict.read_all(Box::new(move |rv| {
                assert_eq!(ERR_FAILED, rv);
                assert!(error_flag.get());
                finished_flag.set(true);
            }))
        );
        let callback = read_callback.borrow_mut().take().expect("read callback");
        callback(ERR_FAILED);
        assert!(finished.get());
        // ReadAll() synchronously returns ERR_FAILED now.
        assert_eq!(
            ERR_FAILED,
            dict.read_all(Box::new(|_| panic!("callback must not run")))
        );
    }

    #[test]
    fn sync_open_entry_sync_read_data_failure() {
        let entry = FakeEntry {
            data_size: text_len() as i64,
            read_data: Box::new(|index, offset, _buf, buf_len, _callback| {
                assert_eq!(1, index);
                assert_eq!(0, offset);
                assert_eq!(text_len() as i32, buf_len);
                ERR_FAILED
            }),
        };
        let cache = disk_cache(Some(Box::new(move |_callback| {
            EntryResult::make_opened(Box::new(entry))
        })));
        let error_called = flag();
        let error_flag = Rc::clone(&error_called);
        let dict = dictionary(text_len(), &cache, Box::new(move || error_flag.set(true)));
        // ReadAll() synchronously returns ERR_FAILED.
        assert_eq!(
            ERR_FAILED,
            dict.read_all(Box::new(|_| panic!("callback must not run")))
        );
        assert!(error_called.get());
    }

    #[test]
    fn unexpected_data_size() {
        let open_callback: Slot<EntryResultCallback> = Rc::new(RefCell::new(None));
        let open_slot = Rc::clone(&open_callback);
        let cache = disk_cache(Some(Box::new(move |callback| {
            *open_slot.borrow_mut() = Some(callback);
            EntryResult::make_error(ERR_IO_PENDING)
        })));
        let error_called = flag();
        let error_flag = Rc::clone(&error_called);
        let dict = dictionary(text_len(), &cache, Box::new(move || error_flag.set(true)));
        // The entry has one byte more than expected. It is never read.
        let entry = FakeEntry {
            data_size: text_len() as i64 + 1,
            read_data: Box::new(|_index, _offset, _buf, _buf_len, _callback| {
                panic!("ReadData must not be called")
            }),
        };
        let finished = flag();
        let finished_flag = Rc::clone(&finished);
        let error_flag = Rc::clone(&error_called);
        assert_eq!(
            ERR_IO_PENDING,
            dict.read_all(Box::new(move |rv| {
                assert_eq!(ERR_FAILED, rv);
                assert!(error_flag.get());
                finished_flag.set(true);
            }))
        );
        run_open(&open_callback, EntryResult::make_opened(Box::new(entry)));
        assert!(finished.get());
    }

    #[test]
    fn delete_in_read_all_callback() {
        let open_callback: Slot<EntryResultCallback> = Rc::new(RefCell::new(None));
        let open_slot = Rc::clone(&open_callback);
        let cache = disk_cache(Some(Box::new(move |callback| {
            *open_slot.borrow_mut() = Some(callback);
            EntryResult::make_error(ERR_IO_PENDING)
        })));
        let entry = FakeEntry {
            data_size: text_len() as i64,
            read_data: Box::new(|_index, _offset, _buf, buf_len, _callback| buf_len),
        };
        let holder: Slot<Rc<SharedDictionaryOnDisk>> = Rc::new(RefCell::new(Some(dictionary(
            text_len(),
            &cache,
            Box::new(|| panic!("disk cache error")),
        ))));
        let first = Rc::clone(holder.borrow().as_ref().expect("dictionary"));
        let callback1_rv: Rc<Cell<Option<i32>>> = Rc::new(Cell::new(None));
        let callback1_slot = Rc::clone(&callback1_rv);
        let holder_for_callback = Rc::clone(&holder);
        assert_eq!(
            ERR_IO_PENDING,
            first.read_all(Box::new(move |rv| {
                callback1_slot.set(Some(rv));
                // Deleting the dictionary from its own callback is allowed.
                holder_for_callback.borrow_mut().take();
            }))
        );
        let second = Rc::clone(&first);
        drop(first);
        let callback2_rv: Rc<Cell<Option<i32>>> = Rc::new(Cell::new(None));
        let callback2_slot = Rc::clone(&callback2_rv);
        assert_eq!(
            ERR_IO_PENDING,
            second.read_all(Box::new(move |rv| callback2_slot.set(Some(rv))))
        );
        drop(second);
        run_open(&open_callback, EntryResult::make_opened(Box::new(entry)));
        assert_eq!(Some(OK), callback1_rv.get());
        assert_eq!(Some(OK), callback2_rv.get());
    }

    /// The four success tests of the C++ unit test.
    fn success_case(async_open: bool, async_read: bool) {
        let open_callback: Slot<EntryResultCallback> = Rc::new(RefCell::new(None));
        let open_slot = Rc::clone(&open_callback);
        let entry_slot: Slot<FakeEntry> = Rc::new(RefCell::new(None));
        let entry_for_open = Rc::clone(&entry_slot);
        let read_callback: Slot<CompletionOnceCallback> = Rc::new(RefCell::new(None));
        let read_slot = Rc::clone(&read_callback);
        *entry_slot.borrow_mut() = Some(FakeEntry {
            data_size: text_len() as i64,
            read_data: Box::new(move |index, offset, buf, buf_len, callback| {
                assert_eq!(1, index);
                assert_eq!(0, offset);
                assert_eq!(text_len() as i32, buf_len);
                assert!(buf.fill(TEST_DATA.as_bytes()));
                if async_read {
                    *read_slot.borrow_mut() = Some(callback);
                    ERR_IO_PENDING
                } else {
                    buf_len
                }
            }),
        });
        let cache = disk_cache(Some(Box::new(move |callback| {
            if async_open {
                *open_slot.borrow_mut() = Some(callback);
                EntryResult::make_error(ERR_IO_PENDING)
            } else {
                let entry = entry_for_open.borrow_mut().take().expect("entry");
                EntryResult::make_opened(Box::new(entry))
            }
        })));
        let dict = dictionary(text_len(), &cache, Box::new(|| panic!("disk cache error")));
        assert_eq!(text_len(), dict.size());
        assert_eq!(test_hash(), *dict.hash());

        if !async_open && !async_read {
            // Loaded during the constructor, so ReadAll returns OK at once.
            assert_eq!(
                OK,
                dict.read_all(Box::new(|_| panic!("callback must not run")))
            );
        } else {
            let finished = flag();
            let finished_flag = Rc::clone(&finished);
            assert_eq!(
                ERR_IO_PENDING,
                dict.read_all(Box::new(move |rv| {
                    assert_eq!(OK, rv);
                    finished_flag.set(true);
                }))
            );
            if async_open {
                let entry = entry_slot.borrow_mut().take().expect("entry");
                run_open(&open_callback, EntryResult::make_opened(Box::new(entry)));
            }
            if async_read {
                let callback = read_callback.borrow_mut().take().expect("read callback");
                callback(text_len() as i32);
            }
            assert!(finished.get());
            // ReadAll() synchronously returns OK now.
            assert_eq!(
                OK,
                dict.read_all(Box::new(|_| panic!("callback must not run")))
            );
        }
        let data = dict.data().expect("the binary is loaded");
        assert_eq!(text_len() as i32, data.size());
        assert_eq!(TEST_DATA.as_bytes(), data.span());
    }

    #[test]
    fn async_open_entry_async_read_data() {
        success_case(true, true);
    }

    #[test]
    fn sync_open_entry_async_read_data() {
        success_case(false, true);
    }

    #[test]
    fn async_open_entry_sync_read_data() {
        success_case(true, false);
    }

    #[test]
    fn sync_open_entry_sync_read_data() {
        success_case(false, false);
    }
}
