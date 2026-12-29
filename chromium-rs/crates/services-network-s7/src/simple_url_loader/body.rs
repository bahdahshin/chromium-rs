// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The body handlers of `simple_url_loader.cc`: `SaveToStringBodyHandler`,
//! `HeadersOnlyBodyHandler`, `SaveToFileBodyHandler` and
//! `DownloadAsStreamBodyHandler`.
//!
//! A handler is shared (`Rc`) by the loader and by its [`BodyReader`]. The
//! reader keeps only a `Weak` to the handler, and the handler calls the loader
//! through a `Weak` to the loader's state.
//!
//! The file handler writes on the sequence of the loader. C++ writes on a file
//! sequence, and the order of the completion calls is the same.

use std::cell::{Cell, RefCell};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::token::{SystemRandom, UnguessableToken};
use chromium_mojom::bindings::DataPipeConsumer;
use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders;
use net_base_s2::net_error_list::{
    Error, ERR_FAILED, ERR_FILE_NOT_FOUND, ERR_IO_PENDING, ERR_UNEXPECTED, OK,
};
use net_base_s2::net_errors::file_error_to_net_error;
use services_network_s3::simple_url_loader_stream_consumer::SimpleURLLoaderStreamConsumer;

use super::body_reader::{BodyReader, BodyReaderDelegate};
use super::{
    BodyAsStringCallback, DownloadToFileCompleteCallback, Handle, HeadersOnlyCallback, Inner,
};
use crate::simple_watcher::SimpleWatcherFactory;

use super::file_errors::{map_system_error, os_error_to_file_error};

/// `O_NOFOLLOW` on Linux. Arm and PowerPC have their own value, and the other
/// architectures use the generic one of `asm-generic/fcntl.h`.
const O_NOFOLLOW: i32 = if cfg!(any(
    target_arch = "arm",
    target_arch = "aarch64",
    target_arch = "powerpc",
    target_arch = "powerpc64"
)) {
    0o100000
} else {
    0o400000
};

/// The mode of a named download file, as `base::File::DoInitialize` gives it.
/// Linux uses 0600 (owner only). On ChromeOS the C++ adds group and other read
/// access (0644, `S_IRGRP | S_IROTH`); the `chromeos` feature selects that.
const NAMED_FILE_MODE: u32 = if cfg!(feature = "chromeos") {
    0o644
} else {
    0o600
};

/// `EEXIST`, the error of a temporary name that is already taken.
const EEXIST: i32 = 17;

/// The handler-specific state. The `RefCell`s are borrowed only briefly, and
/// never while a callback runs.
pub(crate) enum BodyKind {
    /// `SaveToStringBodyHandler`.
    SaveToString {
        max_body_size: i64,
        body: RefCell<Option<Vec<u8>>>,
        callback: RefCell<Option<BodyAsStringCallback>>,
    },
    /// `HeadersOnlyBodyHandler`.
    HeadersOnly {
        callback: RefCell<Option<HeadersOnlyCallback>>,
    },
    /// `SaveToFileBodyHandler`. The `file_writer_` of C++: it is taken out, and
    /// given to [`FileWriter::destroy`], once the download is finished.
    SaveToFile(RefCell<Option<Rc<FileWriter>>>),
    /// `DownloadAsStreamBodyHandler`.
    Stream {
        consumer: Rc<RefCell<dyn SimpleURLLoaderStreamConsumer>>,
        in_recursive_call: Cell<bool>,
    },
}

/// A body handler and its body reader.
pub(crate) struct BodyHandler {
    loader: Weak<RefCell<Inner>>,
    queue: TaskQueue,
    want_download_progress: bool,
    kind: BodyKind,
    reader: RefCell<Option<Rc<BodyReader>>>,
    /// Set when the handler is made, so that the reader and the resume
    /// callbacks can get it.
    self_weak: RefCell<Weak<BodyHandler>>,
}

/// The file of `SaveToFileBodyHandler::FileWriter`. The body is written to it as
/// it arrives. A partly downloaded file is deleted if the download fails.
pub(crate) struct FileWriter {
    path: RefCell<PathBuf>,
    /// `SaveToFileBodyHandler::path_`: the path that the consumer gets. It is
    /// set only when the file is done (`OnDone`), so a download that failed
    /// before its file was made gives an empty path.
    done_path: RefCell<PathBuf>,
    create_temp_file: bool,
    max_body_size: i64,
    file: RefCell<Option<File>>,
    owns_file: Cell<bool>,
    on_done: RefCell<Option<DownloadToFileCompleteCallback>>,
}

impl BodyHandler {
    fn new(
        loader: Weak<RefCell<Inner>>,
        queue: TaskQueue,
        want_download_progress: bool,
        kind: BodyKind,
    ) -> Rc<Self> {
        let handler = Rc::new(Self {
            loader,
            queue,
            want_download_progress,
            kind,
            reader: RefCell::new(None),
            self_weak: RefCell::new(Weak::new()),
        });
        *handler.self_weak.borrow_mut() = Rc::downgrade(&handler);
        handler
    }

    /// `SaveToStringBodyHandler(max_body_size)`.
    pub(crate) fn save_to_string(
        loader: Weak<RefCell<Inner>>,
        queue: TaskQueue,
        want_download_progress: bool,
        callback: BodyAsStringCallback,
        max_body_size: i64,
    ) -> Rc<Self> {
        Self::new(
            loader,
            queue,
            want_download_progress,
            BodyKind::SaveToString {
                max_body_size,
                body: RefCell::new(None),
                callback: RefCell::new(Some(callback)),
            },
        )
    }

    /// `HeadersOnlyBodyHandler`: the body is discarded.
    pub(crate) fn headers_only(
        loader: Weak<RefCell<Inner>>,
        queue: TaskQueue,
        callback: HeadersOnlyCallback,
    ) -> Rc<Self> {
        Self::new(
            loader,
            queue,
            false,
            BodyKind::HeadersOnly {
                callback: RefCell::new(Some(callback)),
            },
        )
    }

    /// `SaveToFileBodyHandler`. With `file_path` of `None` a temporary file is
    /// made.
    pub(crate) fn save_to_file(
        loader: Weak<RefCell<Inner>>,
        queue: TaskQueue,
        want_download_progress: bool,
        callback: DownloadToFileCompleteCallback,
        file_path: Option<PathBuf>,
        max_body_size: i64,
    ) -> Rc<Self> {
        let writer = FileWriter {
            path: RefCell::new(file_path.clone().unwrap_or_default()),
            done_path: RefCell::new(PathBuf::new()),
            create_temp_file: file_path.is_none(),
            max_body_size,
            file: RefCell::new(None),
            owns_file: Cell::new(false),
            on_done: RefCell::new(Some(callback)),
        };
        Self::new(
            loader,
            queue,
            want_download_progress,
            BodyKind::SaveToFile(RefCell::new(Some(Rc::new(writer)))),
        )
    }

    /// `DownloadAsStreamBodyHandler`.
    pub(crate) fn download_as_stream(
        loader: Weak<RefCell<Inner>>,
        queue: TaskQueue,
        want_download_progress: bool,
        consumer: Rc<RefCell<dyn SimpleURLLoaderStreamConsumer>>,
    ) -> Rc<Self> {
        Self::new(
            loader,
            queue,
            want_download_progress,
            BodyKind::Stream {
                consumer,
                in_recursive_call: Cell::new(false),
            },
        )
    }

    /// `RequiresBodyDataPipe()`: only the headers-only handler does not need it.
    pub(crate) fn requires_body_data_pipe(&self) -> bool {
        !matches!(self.kind, BodyKind::HeadersOnly { .. })
    }

    /// `OnStartLoadingResponseBody(body_data_pipe)`. `watchers` makes the watcher
    /// of the pipe. Without one, the body cannot be read, and the request fails.
    pub(crate) fn on_start_loading_response_body(
        self: &Rc<Self>,
        pipe: DataPipeConsumer,
        watchers: Option<Rc<dyn SimpleWatcherFactory>>,
    ) -> Result<(), Error> {
        let Some(watchers) = watchers else {
            return Err(ERR_FAILED);
        };
        let max = match &self.kind {
            BodyKind::SaveToString {
                max_body_size,
                body,
                ..
            } => {
                *body.borrow_mut() = Some(Vec::new());
                *max_body_size
            }
            BodyKind::SaveToFile(cell) => {
                // The borrow ends before the file is written, so no callback runs
                // while the cell is borrowed.
                let writer = cell.borrow().clone();
                let Some(writer) = writer else {
                    return Err(ERR_UNEXPECTED);
                };
                if let Err(error) = writer.start_writing() {
                    // The file could not be created, so the consumer is told now.
                    self.report_file_done(error, 0, PathBuf::new());
                    return Ok(());
                }
                writer.max_body_size
            }
            BodyKind::HeadersOnly { .. } | BodyKind::Stream { .. } => i64::MAX,
        };
        let delegate: Weak<dyn BodyReaderDelegate> =
            Rc::downgrade(self) as Weak<dyn BodyReaderDelegate>;
        let reader = BodyReader::new(delegate, max);
        *self.reader.borrow_mut() = Some(reader.clone());
        reader.start(pipe, watchers.as_ref());
        Ok(())
    }

    /// `NotifyConsumerOfCompletion(destroy_results)`: calls the consumer's
    /// callback. Called once, when the request has finished.
    pub(crate) fn notify_consumer_of_completion(&self, destroy_results: bool) {
        *self.reader.borrow_mut() = None;
        match &self.kind {
            BodyKind::SaveToString { body, callback, .. } => {
                let taken = body.borrow_mut().take();
                let body = if destroy_results { None } else { taken };
                // The borrow ends before the callback runs.
                let callback = callback.borrow_mut().take();
                if let Some(callback) = callback {
                    callback(body);
                }
            }
            BodyKind::HeadersOnly { callback } => {
                let headers = self.response_headers();
                let callback = callback.borrow_mut().take();
                if let Some(callback) = callback {
                    callback(headers);
                }
            }
            BodyKind::SaveToFile(cell) => {
                let writer = cell.borrow_mut().take();
                if let Some(writer) = writer {
                    writer.notify_consumer_of_completion(
                        destroy_results,
                        &self.queue,
                        self.loader.clone(),
                    );
                }
            }
            BodyKind::Stream { consumer, .. } => {
                let success = self.net_error() == OK;
                consumer.borrow_mut().on_complete(success);
            }
        }
    }

    /// `PrepareToRetry(retry_callback)`: called before a retry. `retry_callback`
    /// starts the retry, now or later.
    pub(crate) fn prepare_to_retry(&self, retry_callback: Box<dyn FnOnce()>) {
        *self.reader.borrow_mut() = None;
        match &self.kind {
            BodyKind::SaveToString { body, .. } => {
                *body.borrow_mut() = None;
                retry_callback();
            }
            BodyKind::HeadersOnly { .. } => retry_callback(),
            BodyKind::SaveToFile(cell) => {
                let writer = cell.borrow().clone();
                match writer {
                    Some(writer) => {
                        // C++ runs the retry as a task posted after the file is
                        // deleted, on the loader's sequence.
                        let queue = self.queue.clone();
                        writer.delete_file(Some(Box::new(move || {
                            queue.post(retry_callback);
                        })));
                    }
                    None => retry_callback(),
                }
            }
            BodyKind::Stream { consumer, .. } => consumer.borrow_mut().on_retry(retry_callback),
        }
    }

    /// `simple_url_loader()`: the loader, while it is alive. The handler keeps
    /// only a `Weak` to the loader's state, so this is `None` after the loader
    /// is dropped.
    pub(crate) fn simple_url_loader(&self) -> Option<Handle> {
        self.loader.upgrade().map(Handle)
    }

    /// The net error of the loader, for the stream handler.
    fn net_error(&self) -> Error {
        self.simple_url_loader()
            .map(|loader| loader.0.borrow().request_state.net_error)
            .unwrap_or(ERR_IO_PENDING)
    }

    /// The headers of the response, for the headers-only handler.
    fn response_headers(&self) -> Option<HttpResponseHeaders> {
        self.simple_url_loader().and_then(|loader| {
            loader
                .0
                .borrow()
                .request_state
                .response_info
                .as_ref()
                .and_then(|head| head.headers.clone())
        })
    }

    /// `ReportProgress`: reports the total downloaded, when the loader wants it.
    fn report_progress(&self, total_downloaded: i64) {
        if !self.want_download_progress {
            return;
        }
        if let Some(loader) = self.simple_url_loader() {
            loader.on_body_handler_progress(total_downloaded);
        }
    }

    /// `OnDone` of the file handler: the body is done. Tells the loader, after
    /// storing the path.
    fn report_file_done(&self, error: Error, total_bytes: i64, path: PathBuf) {
        if let BodyKind::SaveToFile(cell) = &self.kind {
            let writer = cell.borrow().clone();
            if let Some(writer) = writer {
                *writer.done_path.borrow_mut() = path;
            }
        }
        if let Some(loader) = self.simple_url_loader() {
            loader.on_body_handler_done(error, total_bytes);
        }
    }

    fn reader_total(&self) -> i64 {
        self.reader
            .borrow()
            .as_ref()
            .map(|reader| reader.total_bytes_read())
            .unwrap_or(0)
    }

    /// The `resume` callback of the stream consumer. A call from inside
    /// `on_data_received` is posted, as in C++.
    fn resume_closure(&self) -> Box<dyn FnOnce()> {
        let weak = self.self_weak.borrow().clone();
        let queue = self.queue.clone();
        Box::new(move || {
            let Some(handler) = weak.upgrade() else {
                return;
            };
            let recursive = matches!(&handler.kind, BodyKind::Stream { in_recursive_call, .. } if in_recursive_call.get());
            if recursive {
                let weak_again = Rc::downgrade(&handler);
                queue.post(move || {
                    if let Some(handler) = weak_again.upgrade() {
                        handler.resume_reader();
                    }
                });
                return;
            }
            handler.resume_reader();
        })
    }

    /// `Resume()` of the stream handler.
    fn resume_reader(&self) {
        let reader = self.reader.borrow().clone();
        if let Some(reader) = reader {
            reader.resume();
        }
    }
}

impl BodyReaderDelegate for BodyHandler {
    fn on_data_read(&self, data: &[u8]) -> Error {
        match &self.kind {
            BodyKind::SaveToString { body, .. } => {
                if let Some(body) = body.borrow_mut().as_mut() {
                    body.extend_from_slice(data);
                }
                self.report_progress(self.reader_total());
                OK
            }
            BodyKind::HeadersOnly { .. } => OK,
            BodyKind::SaveToFile(cell) => {
                let error = cell
                    .borrow()
                    .as_ref()
                    .map(|writer| writer.write(data))
                    .unwrap_or(ERR_FAILED);
                if error == OK {
                    self.report_progress(self.reader_total());
                }
                error
            }
            BodyKind::Stream {
                consumer,
                in_recursive_call,
            } => {
                in_recursive_call.set(true);
                let resume = self.resume_closure();
                consumer.borrow_mut().on_data_received(data, resume);
                // The caller keeps this handler alive during the call, so only the
                // loader can be gone by now. Then `report_progress` does nothing.
                self.report_progress(self.reader_total());
                in_recursive_call.set(false);
                ERR_IO_PENDING
            }
        }
    }

    fn on_done(&self, error: Error, total_bytes: i64) {
        match &self.kind {
            BodyKind::SaveToFile(cell) => {
                let writer = cell.borrow().clone();
                let path = match writer {
                    Some(writer) => {
                        writer.close_file();
                        writer.path.borrow().clone()
                    }
                    None => PathBuf::new(),
                };
                self.report_file_done(error, total_bytes, path);
            }
            _ => {
                if let Some(loader) = self.simple_url_loader() {
                    loader.on_body_handler_done(error, total_bytes);
                }
            }
        }
    }
}

impl Drop for FileWriter {
    /// `~SaveToFileBodyHandler`: a file that is still owned, because the
    /// download did not finish, is deleted with the loader. A finished file is
    /// handed to the consumer, and `owns_file` is then false.
    fn drop(&mut self) {
        self.delete_file(None);
    }
}

impl FileWriter {
    /// `StartWritingOnFileSequence`, up to the point where the body is read: the
    /// file is created, either as a temporary file or at `path`.
    fn start_writing(&self) -> Result<(), Error> {
        // `FileErrorToNetError(file_.error_details())`, then the system error if
        // that is OK, then `ERR_FILE_NOT_FOUND`. A temporary file gets its error
        // details from `File::GetLastFileError()`, which is `OSErrorToFileError`
        // of the errno, as it is for a named file.
        let map_open_error = |error: std::io::Error| -> Error {
            let file_error = os_error_to_file_error(errno_of(&error));
            let net_error = file_error_to_net_error(file_error);
            if net_error != OK {
                return net_error;
            }
            let system_error = map_system_error(errno_of(&error));
            if system_error == OK {
                ERR_FILE_NOT_FOUND
            } else {
                system_error
            }
        };
        if self.create_temp_file {
            let (file, path) = create_temporary_file().map_err(map_open_error)?;
            *self.file.borrow_mut() = Some(file);
            *self.path.borrow_mut() = path;
        } else {
            let path = self.path.borrow().clone();
            // FLAG_WRITE | FLAG_CREATE_ALWAYS | FLAG_NO_FOLLOW. `O_NOFOLLOW` makes
            // the open itself refuse a symbolic link, so there is no window
            // between a check and the open. The mode is `NAMED_FILE_MODE`.
            let file = OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .custom_flags(O_NOFOLLOW)
                .mode(NAMED_FILE_MODE)
                .open(&path)
                .map_err(map_open_error)?;
            *self.file.borrow_mut() = Some(file);
        }
        self.owns_file.set(true);
        Ok(())
    }

    /// `OnDataRead`: writes `data` to the file. A failed write is the system
    /// error, as `MapSystemError(GetLastSystemErrorCode())`.
    fn write(&self, data: &[u8]) -> Error {
        let mut file = self.file.borrow_mut();
        let Some(file) = file.as_mut() else {
            return ERR_FAILED;
        };
        match file.write_all(data) {
            Ok(()) => OK,
            Err(error) => map_system_error(errno_of(&error)),
        }
    }

    /// `file_.Close()` in `OnDone`.
    fn close_file(&self) {
        *self.file.borrow_mut() = None;
    }

    /// `DeleteFile`: removes a partly downloaded file. `on_deleted` runs after.
    fn delete_file(&self, on_deleted: Option<Box<dyn FnOnce()>>) {
        if self.owns_file.get() {
            *self.file.borrow_mut() = None;
            let path = self.path.borrow().clone();
            let _ = std::fs::remove_file(&path);
            self.owns_file.set(false);
        }
        if let Some(on_deleted) = on_deleted {
            on_deleted();
        }
    }

    /// `NotifyConsumerOfCompletion`: a partly downloaded file is deleted when
    /// the results are destroyed, otherwise the callback gets the path. The
    /// writer is then destroyed with [`FileWriter::destroy`], as in C++.
    fn notify_consumer_of_completion(
        self: Rc<Self>,
        destroy_results: bool,
        queue: &TaskQueue,
        loader: Weak<RefCell<Inner>>,
    ) {
        if destroy_results {
            self.delete_file(None);
            // C++ calls the consumer from a posted task, after the file is deleted
            // (`InvokeCallbackAsynchronously`). The task is dropped when the loader
            // is gone, as the C++ weak pointer is.
            let callback = self.on_done.borrow_mut().take();
            if let Some(callback) = callback {
                queue.post(move || {
                    let Some(inner) = loader.upgrade() else {
                        return;
                    };
                    if !Handle(inner).is_dropped() {
                        callback(PathBuf::new());
                    }
                });
            }
            FileWriter::destroy(self, queue);
            return;
        }
        // The finished file goes to the consumer, so it is not deleted later.
        *self.file.borrow_mut() = None;
        self.owns_file.set(false);
        let path = self.done_path.borrow().clone();
        let callback = self.on_done.borrow_mut().take();
        // C++ destroys the writer before it calls the consumer.
        FileWriter::destroy(self, queue);
        if let Some(callback) = callback {
            callback(path);
        }
    }

    /// `FileWriter::Destroy`: takes the writer and drops it on `queue`. C++
    /// moves it to the file sequence with `DeleteSoon`, so the destruction runs
    /// later, after the work already posted there. The file is not deleted here.
    /// A partly downloaded file that the writer still owns is deleted when it is
    /// dropped, as the C++ destructor does. Callers delete the file before they
    /// destroy the writer, as C++ does.
    pub(crate) fn destroy(writer: Rc<FileWriter>, queue: &TaskQueue) {
        queue.post(move || drop(writer));
    }
}

/// `base::CreateAndOpenTemporaryFileInDir` in the temp directory, as the POSIX
/// version does it with `mkstemp`: the name has a random part, which an
/// attacker cannot guess, and the file is readable and writable by its owner
/// only (mode 0600). `create_new` refuses to open an existing path, so a file or
/// symbolic link that is already there is never written.
fn create_temporary_file() -> std::io::Result<(File, PathBuf)> {
    let dir = std::env::temp_dir();
    let mut last_error = std::io::Error::from_raw_os_error(EEXIST);
    for _ in 0..100 {
        let token = UnguessableToken::create(&SystemRandom);
        let candidate = dir.join(format!(".simple_url_loader.{token}.tmp"));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true).mode(0o600);
        match options.open(&candidate) {
            Ok(file) => return Ok((file, candidate)),
            Err(error) => last_error = error,
        }
    }
    Err(last_error)
}

/// The errno of an I/O error, or 0 when it has none. `GetLastSystemErrorCode`.
fn errno_of(error: &std::io::Error) -> i32 {
    error.raw_os_error().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn writer_at(path: PathBuf) -> FileWriter {
        FileWriter {
            path: RefCell::new(path),
            done_path: RefCell::new(PathBuf::new()),
            create_temp_file: false,
            max_body_size: i64::MAX,
            file: RefCell::new(None),
            owns_file: Cell::new(false),
            on_done: RefCell::new(None),
        }
    }

    #[test]
    fn unfinished_download_file_is_deleted_with_the_writer() {
        let token = UnguessableToken::create(&SystemRandom);
        let path = std::env::temp_dir().join(format!(".simple_url_loader_test.{token}.tmp"));
        let writer = writer_at(path.clone());
        assert_eq!(writer.start_writing(), Ok(()));
        assert_eq!(writer.write(b"partial"), OK);
        assert!(path.exists());
        drop(writer);
        assert!(!path.exists());
    }

    /// A write error with no system error code maps to `OK`, as in C++, where
    /// `MapSystemError(GetLastSystemErrorCode())` of 0 is `net::OK`. This checks
    /// the mapping that `write` uses; a real write cannot be made to fail with 0.
    #[test]
    fn write_error_without_system_error_code_maps_to_ok() {
        let error = std::io::Error::other("no system error code");
        assert_eq!(errno_of(&error), 0);
        assert_eq!(map_system_error(errno_of(&error)), OK);
    }

    #[test]
    fn finished_download_file_is_kept_by_the_writer() {
        let token = UnguessableToken::create(&SystemRandom);
        let path = std::env::temp_dir().join(format!(".simple_url_loader_test.{token}.tmp"));
        let writer = writer_at(path.clone());
        assert_eq!(writer.start_writing(), Ok(()));
        assert_eq!(writer.write(b"whole"), OK);
        // The consumer gets the file: this is what the completion does.
        writer.close_file();
        writer.owns_file.set(false);
        drop(writer);
        assert_eq!(std::fs::read(&path).ok().as_deref(), Some(&b"whole"[..]));
        let _ = std::fs::remove_file(&path);
    }

    /// A path in the temp directory that no other test uses.
    fn unique_path() -> PathBuf {
        let token = UnguessableToken::create(&SystemRandom);
        std::env::temp_dir().join(format!(".simple_url_loader_destroy_test.{token}.tmp"))
    }

    /// `FileWriter::Destroy` of a finished download: the writer is dropped on the
    /// queue, and the file the consumer got stays.
    #[test]
    fn destroy_keeps_a_finished_download_file() {
        let path = unique_path();
        let writer = writer_at(path.clone());
        assert_eq!(writer.start_writing(), Ok(()));
        assert_eq!(writer.write(b"whole"), OK);
        writer.close_file();
        writer.owns_file.set(false);
        let queue = TaskQueue::default();
        FileWriter::destroy(Rc::new(writer), &queue);
        queue.run_until_idle();
        assert_eq!(std::fs::read(&path).ok().as_deref(), Some(&b"whole"[..]));
        let _ = std::fs::remove_file(&path);
    }

    /// The partial file is deleted first, as C++ does before it destroys the
    /// writer. Then the destruction leaves no file behind.
    #[test]
    fn destroy_after_delete_leaves_no_partial_file() {
        let path = unique_path();
        let writer = Rc::new(writer_at(path.clone()));
        assert_eq!(writer.start_writing(), Ok(()));
        assert_eq!(writer.write(b"partial"), OK);
        writer.delete_file(None);
        assert!(!path.exists());
        let queue = TaskQueue::default();
        FileWriter::destroy(writer, &queue);
        queue.run_until_idle();
        assert!(!path.exists());
    }

    /// The destruction happens on the queue, not at the call: a partial file
    /// that the writer still owns is deleted when the queued drop runs.
    #[test]
    fn destroy_drops_the_writer_on_the_queue() {
        let path = unique_path();
        let writer = writer_at(path.clone());
        assert_eq!(writer.start_writing(), Ok(()));
        assert_eq!(writer.write(b"partial"), OK);
        let queue = TaskQueue::default();
        FileWriter::destroy(Rc::new(writer), &queue);
        assert!(path.exists());
        queue.run_until_idle();
        assert!(!path.exists());
    }

    #[cfg(unix)]
    #[test]
    fn named_files_get_the_mode_of_the_build() {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let dir = std::env::temp_dir().join(format!("sul-mode-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("named.bin");
        let _ = std::fs::remove_file(&path);
        let file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .custom_flags(O_NOFOLLOW)
            .mode(NAMED_FILE_MODE)
            .open(&path)
            .expect("open named file");
        let mode = file.metadata().expect("metadata").permissions().mode();
        drop(file);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
        assert_eq!(mode & 0o777, NAMED_FILE_MODE);
        assert_eq!(
            NAMED_FILE_MODE,
            if cfg!(feature = "chromeos") {
                0o644
            } else {
                0o600
            }
        );
    }

    #[test]
    fn temporary_files_have_random_names_and_are_private() {
        let (first, first_path) = create_temporary_file().expect("first temp file");
        let (second, second_path) = create_temporary_file().expect("second temp file");
        assert_ne!(first_path, second_path);
        assert!(first_path.starts_with(std::env::temp_dir()));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = first.metadata().expect("metadata").permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        drop(first);
        drop(second);
        let _ = std::fs::remove_file(&first_path);
        let _ = std::fs::remove_file(&second_path);
    }
}
