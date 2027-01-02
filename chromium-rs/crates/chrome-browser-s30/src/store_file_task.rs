// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/webshare/store_file_task.h` and
//! `store_file_task.cc`, with its unit tests.
//!
//! [`StoreFileTask`] stores a shared file under the given name. It creates the
//! file without following links, then copies the blob into it through a data
//! pipe.
//!
//! The Mojo types are taken as small traits and structs: the blob that is read
//! is a [`BlobReader`], the pipe watcher is a [`PipeWatcher`], and the share
//! error values are the ones that this file uses. The task is shared as an
//! `Rc<RefCell<_>>`, so that the blob reader can reply to it, as the C++
//! `Receiver` does. No `RefCell` borrow is held while a callback runs, since a
//! callback may drop the task.
//!
//! Tests run on several threads, so [`skip_copying_for_testing`] sets a flag
//! for the current thread only.

use std::cell::{Cell, RefCell};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Component, Path, PathBuf};
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{data_pipe, DataPipeConsumer, DataPipeError, DataPipeProducer};

/// `blink::mojom::ShareError`, for the values that this file uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShareError {
    Ok,
    PermissionDenied,
    InternalError,
}

/// `MojoResult`, for the values that this file uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MojoResult {
    Ok,
    ShouldWait,
    FailedPrecondition,
    Other,
}

/// `net::OK`.
const NET_OK: i32 = 0;

/// `blink::mojom::ShareService::ShareCallback`.
pub type ShareCallback = Box<dyn FnOnce(ShareError)>;

/// `blink::mojom::BlobReaderClient`: the replies of a blob read.
pub trait BlobReaderClient {
    /// `OnCalculatedSize`.
    fn on_calculated_size(&self, total_size: u64, expected_content_size: u64);
    /// `OnComplete`.
    fn on_complete(&self, status: i32, data_length: u64);
}

/// `blink::mojom::Blob`, reduced to `ReadAll`: the blob writes its bytes to
/// the producer of the pipe, and reports through the client.
pub trait BlobReader {
    fn read_all(&self, producer: DataPipeProducer, client: Box<dyn BlobReaderClient>);
}

/// `mojo::SimpleWatcher` with automatic arming, for the consumer of the data
/// pipe of the task: calls `on_readable` each time the consumer has data, with
/// the result of the wait.
pub trait PipeWatcher {
    fn watch(&self, on_readable: Box<dyn Fn(MojoResult)>);
}

/// `blink::mojom::SerializedBlob`.
#[derive(Default)]
pub struct SerializedBlob {
    pub size: u64,
    /// `blob`: null when the blob has no handle.
    pub blob: Option<Box<dyn BlobReader>>,
}

/// `blink::mojom::SharedFile`.
pub struct SharedFile {
    /// `name`: the base name of the file.
    pub name: String,
    pub blob: SerializedBlob,
}

/// The callback of a task, which a reply takes out before it runs.
type PendingCallback = Option<ShareCallback>;

/// `webshare::StoreFileTask`.
pub struct StoreFileTask {
    filename: PathBuf,
    file: SharedFile,
    /// `available_space_`: decreased by the size of the file.
    available_space: Rc<Cell<u64>>,
    callback: PendingCallback,
    output_file: Option<File>,
    total_bytes: u64,
    bytes_received: u64,
    received_all_data: bool,
    received_on_complete: bool,
    consumer_handle: Option<DataPipeConsumer>,
    read_pipe_watcher: Rc<dyn PipeWatcher>,
    weak_self: Weak<RefCell<Self>>,
}

thread_local! {
    /// `g_skip_copying_for_testing`. Per thread, since tests run on several
    /// threads.
    static SKIP_COPYING_FOR_TESTING: Cell<bool> = const { Cell::new(false) };
}

/// `StoreFileTask::SkipCopyingForTesting`: creates empty files instead of
/// copying from the `SharedFile`.
pub fn skip_copying_for_testing() {
    SKIP_COPYING_FOR_TESTING.with(|skip| skip.set(true));
}

/// `O_NOFOLLOW` on Linux. The value is different on arm, aarch64 and powerpc.
#[cfg(any(
    target_arch = "arm",
    target_arch = "aarch64",
    target_arch = "powerpc",
    target_arch = "powerpc64"
))]
const O_NOFOLLOW: i32 = 0o100000;
#[cfg(not(any(
    target_arch = "arm",
    target_arch = "aarch64",
    target_arch = "powerpc",
    target_arch = "powerpc64"
)))]
const O_NOFOLLOW: i32 = 0o400000;

/// The capacity of the data pipe.
const DATA_PIPE_CAPACITY: usize = 65536;

/// Runs a reply callback, after the borrow of the task has ended.
fn run_callback(callback: PendingCallback, error: ShareError) {
    if let Some(callback) = callback {
        callback(error);
    }
}

impl StoreFileTask {
    /// `StoreFileTask::StoreFileTask`. Returns the task in an `Rc`, which the
    /// blob reader holds a `Weak` to.
    ///
    /// # Panics
    ///
    /// Panics if `filename` has a `..` component, or if its directory is not
    /// named `share...`, as the C++ `CHECK`s do.
    pub fn new(
        filename: PathBuf,
        file: SharedFile,
        available_space: Rc<Cell<u64>>,
        callback: ShareCallback,
        read_pipe_watcher: Rc<dyn PipeWatcher>,
    ) -> Rc<RefCell<Self>> {
        // `filename` is generated by `GenerateFileName()`: its parent directory
        // is `share<N>` on ChromeOS, or `share-<uuid>` on Mac.
        assert!(
            !filename
                .components()
                .any(|component| component == Component::ParentDir),
            "the file name must not reference its parent"
        );
        // `StartsWith` on the bytes of the name, as in C++.
        let in_share_directory = filename
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|name| name.as_encoded_bytes().starts_with(b"share"));
        assert!(in_share_directory, "the file must be in a share directory");
        Rc::new_cyclic(|weak| {
            RefCell::new(Self {
                filename,
                file,
                available_space,
                callback: Some(callback),
                output_file: None,
                total_bytes: 0,
                bytes_received: 0,
                received_all_data: false,
                received_on_complete: false,
                consumer_handle: None,
                read_pipe_watcher,
                weak_self: weak.clone(),
            })
        })
    }

    /// `StoreFileTask::Start`. Must be called on a thread that allows blocking
    /// IO. The callback runs before this returns when the file is created
    /// without copying, or when it fails.
    pub fn start(this: &Rc<RefCell<Self>>) {
        let (callback, error) = {
            let mut task = this.borrow_mut();
            // Removes any stale entry first, since share directory names can be
            // reused. `DeleteFile` does not follow a symbolic link, and removing
            // a hard link leaves its target untouched.
            delete_file(&task.filename);
            // `O_CREAT | O_EXCL` fails if any entry, including a symbolic link,
            // reappears. `O_NOFOLLOW` is defence in depth.
            let created = OpenOptions::new()
                .write(true)
                .create_new(true)
                .custom_flags(O_NOFOLLOW)
                .open(&task.filename);
            match created {
                Ok(file) => {
                    task.output_file = Some(file);
                    (None, ShareError::Ok)
                }
                Err(_) => (task.callback.take(), ShareError::PermissionDenied),
            }
        };
        if let Some(callback) = callback {
            // Returns at once, as the callback may drop the task.
            callback(error);
            return;
        }
        if SKIP_COPYING_FOR_TESTING.with(Cell::get) {
            let callback = this.borrow_mut().callback.take();
            run_callback(callback, ShareError::Ok);
            return;
        }
        Self::start_read(this);
    }

    /// `StoreFileTask::StartRead`.
    fn start_read(this: &Rc<RefCell<Self>>) {
        let (producer, consumer) = data_pipe(DATA_PIPE_CAPACITY);
        let (blob_reader, client) = {
            let mut task = this.borrow_mut();
            task.consumer_handle = Some(consumer);
            let client = Box::new(ReaderClient {
                task: task.weak_self.clone(),
            });
            (task.file.blob.blob.take(), client)
        };
        match blob_reader {
            Some(reader) => reader.read_all(producer, client),
            None => {
                // The C++ `Remote` would be unbound here. The port reports the
                // error instead.
                let callback = this.borrow_mut().callback.take();
                run_callback(callback, ShareError::InternalError);
            }
        }
    }

    /// `StoreFileTask::OnDataPipeReadable`.
    fn on_data_pipe_readable(this: &Rc<RefCell<Self>>, result: MojoResult) {
        if result != MojoResult::Ok {
            Self::fail_unless_all_received(this);
            return;
        }
        loop {
            let read = {
                let task = this.borrow();
                match &task.consumer_handle {
                    Some(consumer) => consumer.read(DATA_PIPE_CAPACITY),
                    None => return,
                }
            };
            let buffer = match read {
                Ok(buffer) => buffer,
                Err(DataPipeError::ShouldWait) => return,
                Err(DataPipeError::Closed) => {
                    // The pipe closed.
                    Self::fail_unless_all_received(this);
                    return;
                }
            };
            let done = {
                let mut task = this.borrow_mut();
                // Defends against a compromised renderer that sends too much
                // data.
                let remaining = task.total_bytes - task.bytes_received;
                // As in C++, the data is written only when it fits.
                let fits = buffer.len() as u64 <= remaining;
                let written = fits
                    && match task.output_file.as_mut() {
                        Some(output) => output.write_all(&buffer).is_ok(),
                        None => false,
                    };
                if !written {
                    Err(task.callback.take())
                } else {
                    task.bytes_received += buffer.len() as u64;
                    assert!(task.bytes_received <= task.total_bytes);
                    Ok(task.bytes_received == task.total_bytes)
                }
            };
            match done {
                Err(callback) => {
                    run_callback(callback, ShareError::InternalError);
                    return;
                }
                Ok(true) => {
                    this.borrow_mut().received_all_data = true;
                    if this.borrow().received_on_complete {
                        Self::on_success(this);
                    }
                    return;
                }
                Ok(false) => {}
            }
        }
    }

    /// Replies with an internal error, unless all the data was received.
    fn fail_unless_all_received(this: &Rc<RefCell<Self>>) {
        let callback = {
            let mut task = this.borrow_mut();
            if task.received_all_data {
                None
            } else {
                task.callback.take()
            }
        };
        run_callback(callback, ShareError::InternalError);
    }

    /// `StoreFileTask::OnSuccess`.
    ///
    /// # Panics
    ///
    /// Panics if the received bytes are not all the bytes, as the C++ `CHECK_EQ`
    /// does.
    fn on_success(this: &Rc<RefCell<Self>>) {
        let callback = {
            let mut task = this.borrow_mut();
            assert_eq!(task.bytes_received, task.total_bytes);
            task.callback.take()
        };
        run_callback(callback, ShareError::Ok);
    }

    /// `StoreFileTask::OnCalculatedSize`.
    ///
    /// # Panics
    ///
    /// Panics if the two sizes differ, as the C++ `CHECK_EQ` does.
    fn on_calculated_size(this: &Rc<RefCell<Self>>, total_size: u64, expected_content_size: u64) {
        assert_eq!(total_size, expected_content_size);
        let refused = {
            let mut task = this.borrow_mut();
            if expected_content_size > task.available_space.get()
                || expected_content_size != task.file.blob.size
            {
                Some(task.callback.take())
            } else {
                task.available_space
                    .set(task.available_space.get() - expected_content_size);
                task.total_bytes = expected_content_size;
                None
            }
        };
        if let Some(callback) = refused {
            run_callback(callback, ShareError::PermissionDenied);
            return;
        }
        if expected_content_size == 0 {
            this.borrow_mut().received_all_data = true;
            return;
        }
        let (watcher, has_consumer, weak) = {
            let task = this.borrow();
            (
                Rc::clone(&task.read_pipe_watcher),
                task.consumer_handle.is_some(),
                task.weak_self.clone(),
            )
        };
        if has_consumer {
            watcher.watch(Box::new(move |result| {
                if let Some(task) = weak.upgrade() {
                    StoreFileTask::on_data_pipe_readable(&task, result);
                }
            }));
        }
    }

    /// `StoreFileTask::OnComplete`.
    fn on_complete(this: &Rc<RefCell<Self>>, status: i32, data_length: u64) {
        let failed = {
            let task = this.borrow();
            status != NET_OK || data_length != task.total_bytes
        };
        if failed {
            let callback = this.borrow_mut().callback.take();
            run_callback(callback, ShareError::InternalError);
            return;
        }
        this.borrow_mut().received_on_complete = true;
        if this.borrow().received_all_data {
            Self::on_success(this);
        }
    }
}

/// `base::DeleteFile` with `recursive = false`: removes a file, a link, or an
/// empty directory. Errors are ignored, as the C++ return value is.
fn delete_file(path: &Path) {
    let is_directory = std::fs::symlink_metadata(path)
        .map(|metadata| metadata.is_dir())
        .unwrap_or(false);
    if is_directory {
        let _ = std::fs::remove_dir(path);
    } else {
        let _ = std::fs::remove_file(path);
    }
}

/// The client of a blob read. It holds a `Weak` to the task, so that a reply
/// after the task is gone does nothing.
struct ReaderClient {
    task: Weak<RefCell<StoreFileTask>>,
}

impl BlobReaderClient for ReaderClient {
    fn on_calculated_size(&self, total_size: u64, expected_content_size: u64) {
        if let Some(task) = self.task.upgrade() {
            StoreFileTask::on_calculated_size(&task, total_size, expected_content_size);
        }
    }

    fn on_complete(&self, status: i32, data_length: u64) {
        if let Some(task) = self.task.upgrade() {
            StoreFileTask::on_complete(&task, status, data_length);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::fs;
    use std::os::unix::fs::symlink;

    /// A watcher that is never called, for the tests that do not copy.
    struct NoWatcher;

    impl PipeWatcher for NoWatcher {
        fn watch(&self, _on_readable: Box<dyn Fn(MojoResult)>) {}
    }

    /// Creates a unique temporary directory, and removes it when dropped.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            let unique = format!(
                "store_file_task_{label}_{}_{:?}",
                std::process::id(),
                std::thread::current().id()
            )
            .replace(['(', ')', ' '], "_");
            let path = std::env::temp_dir().join(unique);
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create the temporary directory");
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn shared_file(path: &Path) -> SharedFile {
        SharedFile {
            name: path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default()
                .to_owned(),
            blob: SerializedBlob::default(),
        }
    }

    /// `StoreFileTaskTest` fixture: the share directory, and a victim file
    /// outside it.
    struct Fixture {
        temp_dir: TempDir,
        share_dir: PathBuf,
        victim: PathBuf,
    }

    impl Fixture {
        fn new(label: &str) -> Self {
            skip_copying_for_testing();
            let temp_dir = TempDir::new(label);
            let share_dir = temp_dir.0.join("WebShare").join("share-1");
            fs::create_dir_all(&share_dir).expect("create the share directory");
            let victim = temp_dir.0.join("victim.txt");
            fs::write(&victim, "secret").expect("write the victim");
            Self {
                temp_dir,
                share_dir,
                victim,
            }
        }

        /// Runs a task for `path`, and returns its result. With skip copying,
        /// the callback runs inside `start`.
        fn store(&self, path: &Path) -> ShareError {
            let result: Rc<Cell<Option<ShareError>>> = Rc::new(Cell::new(None));
            let sink = Rc::clone(&result);
            let task = StoreFileTask::new(
                path.to_path_buf(),
                shared_file(path),
                Rc::new(Cell::new(1024)),
                Box::new(move |error| sink.set(Some(error))),
                Rc::new(NoWatcher),
            );
            StoreFileTask::start(&task);
            let value = result.get();
            assert!(value.is_some());
            value.unwrap_or(ShareError::InternalError)
        }

        fn read(path: &Path) -> String {
            fs::read_to_string(path).unwrap_or_default()
        }
    }

    #[test]
    fn creates_file() {
        let fixture = Fixture::new("creates");
        let leaf = fixture.share_dir.join("a.txt");
        assert_eq!(fixture.store(&leaf), ShareError::Ok);
        assert!(leaf.exists());
        assert!(!fs::symlink_metadata(&leaf)
            .map(|metadata| metadata.file_type().is_symlink())
            .unwrap_or(false));
    }

    #[test]
    fn leaf_symlink_is_not_followed() {
        let fixture = Fixture::new("symlink");
        let leaf = fixture.share_dir.join("a.txt");
        symlink(&fixture.victim, &leaf).expect("create the symbolic link");
        assert_eq!(fixture.store(&leaf), ShareError::Ok);
        assert!(!fs::symlink_metadata(&leaf)
            .map(|metadata| metadata.file_type().is_symlink())
            .unwrap_or(false));
        assert!(Fixture::read(&leaf).is_empty());
        assert_eq!(Fixture::read(&fixture.victim), "secret");
    }

    #[test]
    fn dangling_leaf_symlink_is_not_followed() {
        let fixture = Fixture::new("dangling");
        let leaf = fixture.share_dir.join("a.txt");
        let missing = fixture.temp_dir.0.join("missing.txt");
        symlink(&missing, &leaf).expect("create the symbolic link");
        assert_eq!(fixture.store(&leaf), ShareError::Ok);
        assert!(Fixture::read(&leaf).is_empty());
        assert!(!missing.exists());
    }

    #[test]
    fn leaf_hard_link_target_is_not_truncated() {
        let fixture = Fixture::new("hardlink");
        let leaf = fixture.share_dir.join("a.txt");
        fs::hard_link(&fixture.victim, &leaf).expect("create the hard link");
        assert_eq!(fixture.store(&leaf), ShareError::Ok);
        assert!(Fixture::read(&leaf).is_empty());
        assert_eq!(Fixture::read(&fixture.victim), "secret");
    }

    #[test]
    fn stale_file_is_replaced() {
        let fixture = Fixture::new("stale");
        let leaf = fixture.share_dir.join("a.txt");
        fs::write(&leaf, "old").expect("write the stale file");
        assert_eq!(fixture.store(&leaf), ShareError::Ok);
        assert!(Fixture::read(&leaf).is_empty());
    }

    #[test]
    fn empty_directory_at_leaf_is_replaced() {
        let fixture = Fixture::new("emptydir");
        let leaf = fixture.share_dir.join("a.txt");
        fs::create_dir(&leaf).expect("create the directory");
        assert_eq!(fixture.store(&leaf), ShareError::Ok);
        assert!(!leaf.is_dir());
        assert!(Fixture::read(&leaf).is_empty());
    }

    #[test]
    fn fails_when_file_cannot_be_created() {
        let fixture = Fixture::new("fails");
        let leaf = fixture.share_dir.join("a.txt");
        fs::create_dir_all(leaf.join("child")).expect("create the child directory");
        assert_eq!(fixture.store(&leaf), ShareError::PermissionDenied);
        assert!(leaf.join("child").is_dir());
    }

    #[test]
    fn task_can_be_deleted_in_failure_callback() {
        let fixture = Fixture::new("deleted");
        let leaf = fixture.share_dir.join("a.txt");
        fs::create_dir_all(leaf.join("child")).expect("create the child directory");
        let result: Rc<Cell<Option<ShareError>>> = Rc::new(Cell::new(None));
        let slot: Rc<RefCell<Option<Rc<RefCell<StoreFileTask>>>>> = Rc::new(RefCell::new(None));
        let callback_slot = Rc::clone(&slot);
        let sink = Rc::clone(&result);
        let task = StoreFileTask::new(
            leaf.clone(),
            shared_file(&leaf),
            Rc::new(Cell::new(1024)),
            Box::new(move |error| {
                sink.set(Some(error));
                // Drops the task inside its own callback.
                callback_slot.borrow_mut().take();
            }),
            Rc::new(NoWatcher),
        );
        *slot.borrow_mut() = Some(task);
        let task = slot.borrow().clone();
        if let Some(task) = task {
            StoreFileTask::start(&task);
        }
        assert_eq!(result.get(), Some(ShareError::PermissionDenied));
        assert!(slot.borrow().is_none());
    }

    #[test]
    #[should_panic]
    fn rejects_a_parent_reference() {
        let fixture = Fixture::new("parentref");
        let path = fixture.share_dir.join("..").join("a.txt");
        let _ = StoreFileTask::new(
            path.clone(),
            shared_file(&path),
            Rc::new(Cell::new(0)),
            Box::new(|_| {}),
            Rc::new(NoWatcher),
        );
    }

    #[test]
    #[should_panic]
    fn rejects_a_directory_that_is_not_a_share_directory() {
        let fixture = Fixture::new("notshare");
        let path = fixture.temp_dir.0.join("other").join("a.txt");
        let _ = StoreFileTask::new(
            path.clone(),
            shared_file(&path),
            Rc::new(Cell::new(0)),
            Box::new(|_| {}),
            Rc::new(NoWatcher),
        );
    }

    type OnReadable = Box<dyn Fn(MojoResult)>;

    /// A watcher that keeps its callback, so that a test can fire it.
    #[derive(Default)]
    struct FakeWatcher {
        on_readable: RefCell<Option<OnReadable>>,
    }

    impl PipeWatcher for FakeWatcher {
        fn watch(&self, on_readable: Box<dyn Fn(MojoResult)>) {
            *self.on_readable.borrow_mut() = Some(on_readable);
        }
    }

    impl FakeWatcher {
        fn fire(&self, result: MojoResult) {
            let callback = self.on_readable.borrow_mut().take();
            if let Some(callback) = callback {
                callback(result);
            }
        }
    }

    /// A blob that writes `data` to the pipe, and then reports its size and
    /// the end of the read. `calculated_size` is the size in the report, which
    /// differs from the length of `data` for a blob that sends too much.
    /// `reported_length` is the length in the reply.
    struct FakeBlob {
        data: Vec<u8>,
        calculated_size: u64,
        reported_length: u64,
    }

    impl BlobReader for FakeBlob {
        fn read_all(&self, producer: DataPipeProducer, client: Box<dyn BlobReaderClient>) {
            assert!(producer.write_all_or_none(&self.data).unwrap_or(false));
            client.on_calculated_size(self.calculated_size, self.calculated_size);
            client.on_complete(NET_OK, self.reported_length);
        }
    }

    /// Runs a task that copies `blob` into `leaf`, and returns its result. The
    /// watcher fires once the data is in the pipe.
    fn copy(leaf: &Path, blob: FakeBlob, size: u64) -> ShareError {
        let result: Rc<Cell<Option<ShareError>>> = Rc::new(Cell::new(None));
        let sink = Rc::clone(&result);
        let watcher = Rc::new(FakeWatcher::default());
        let mut file = shared_file(leaf);
        file.blob = SerializedBlob {
            size,
            blob: Some(Box::new(blob)),
        };
        let task = StoreFileTask::new(
            leaf.to_path_buf(),
            file,
            Rc::new(Cell::new(1024)),
            Box::new(move |error| sink.set(Some(error))),
            Rc::clone(&watcher) as Rc<dyn PipeWatcher>,
        );
        // Skipping is on for this thread, so turn it off for the copy.
        SKIP_COPYING_FOR_TESTING.with(|skip| skip.set(false));
        StoreFileTask::start(&task);
        watcher.fire(MojoResult::Ok);
        skip_copying_for_testing();
        result.get().unwrap_or(ShareError::InternalError)
    }

    #[test]
    fn copies_the_blob_into_the_file() {
        let fixture = Fixture::new("copy");
        let leaf = fixture.share_dir.join("a.txt");
        let blob = FakeBlob {
            data: b"hello world".to_vec(),
            calculated_size: 11,
            reported_length: 11,
        };
        assert_eq!(copy(&leaf, blob, 11), ShareError::Ok);
        assert_eq!(Fixture::read(&leaf), "hello world");
    }

    #[test]
    fn short_read_is_an_internal_error() {
        let fixture = Fixture::new("short");
        let leaf = fixture.share_dir.join("b.txt");
        let blob = FakeBlob {
            data: b"hello".to_vec(),
            calculated_size: 5,
            reported_length: 4,
        };
        assert_eq!(copy(&leaf, blob, 5), ShareError::InternalError);
    }

    #[test]
    fn size_that_differs_from_the_blob_is_refused() {
        let fixture = Fixture::new("size");
        let leaf = fixture.share_dir.join("c.txt");
        let blob = FakeBlob {
            data: b"hello".to_vec(),
            calculated_size: 5,
            reported_length: 5,
        };
        assert_eq!(copy(&leaf, blob, 6), ShareError::PermissionDenied);
    }

    /// A blob that sends more than the size it reported. The extra data is
    /// refused before it is written, as in C++, where the size check comes
    /// before the write.
    #[test]
    fn data_beyond_the_reported_size_is_not_written() {
        let fixture = Fixture::new("toomuch");
        let leaf = fixture.share_dir.join("d.txt");
        let blob = FakeBlob {
            data: b"hello world".to_vec(),
            calculated_size: 5,
            reported_length: 11,
        };
        assert_eq!(copy(&leaf, blob, 5), ShareError::InternalError);
        assert!(leaf.exists());
        assert!(Fixture::read(&leaf).is_empty());
    }
}
