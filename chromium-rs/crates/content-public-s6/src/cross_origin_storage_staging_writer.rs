// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/cross_origin_storage/cross_origin_storage_staging_writer.h`
//! and `.cc`.
//!
//! [`CrossOriginStorageStagingWriter`] streams bytes into a staging file and
//! hashes them in the same pass, so that a sequential write does not read the
//! file again. A seek or a truncation latches `needs_rehash`, and
//! [`CrossOriginStorageStagingWriter::finish`] then hashes the file on disk.
//!
//! The Rust port does not use `base::File`, `base::FilePath`, the thread pool,
//! `mojo::SimpleWatcher` or a sequence checker. Their calls are behind the
//! traits [`StagingFile`], [`StagingEnvironment`] and [`PipeWatcher`]. The
//! writer is not `Send` by design, because it is used from one sequence.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use chromium_mojom::bindings::{DataPipeConsumer, DataPipeError};
use content_browser_s1::cross_origin_storage_types::{
    cos_constants, CrossOriginStorageAlgorithm, CrossOriginStorageStatus,
};
use crypto_s1::hash::{self, HashKind, Hasher};
use crypto_s1::primitives::Primitives;

/// `kScratchBufferSize`: the largest chunk that is copied, written and hashed
/// at a time.
const SCRATCH_BUFFER_SIZE: usize = 64 * 1024;

/// `base::RefCountedData<std::atomic_bool>`, shared by the caller and the
/// writer. The writer reads the flag; the caller sets it to cancel.
pub type CancellationFlag = Arc<AtomicBool>;

/// `CrossOriginStorageStagingWriter::WriteStreamCallback`.
pub type WriteStreamCallback = Box<dyn FnOnce(CrossOriginStorageStatus, u64)>;

/// The file operations of `base::File` that the writer uses. The file is
/// open for reading and writing when the writer is made.
pub trait StagingFile {
    /// `base::File::IsValid`.
    fn is_valid(&self) -> bool;
    /// `base::File::WriteAndCheck`: writes all of `data` at `offset`, or
    /// returns false.
    fn write_and_check(&mut self, offset: i64, data: &[u8]) -> bool;
    /// `base::File::Read`: reads at `offset` into `out`. Returns the number of
    /// bytes read, which is at most `out.len()`, or `None` on an error.
    fn read(&mut self, offset: i64, out: &mut [u8]) -> Option<usize>;
    /// `base::File::SetLength`.
    fn set_length(&mut self, length: i64) -> bool;
    /// `base::File::Flush`.
    fn flush(&mut self) -> bool;
    /// `base::File::Close`. Calling it on a file that is not open does nothing.
    fn close(&mut self);
}

/// `mojo::SimpleWatcher` of `ArmingPolicy::MANUAL`, for one data pipe.
pub trait PipeWatcher {
    /// `SimpleWatcher::ArmOrNotify`. Once the pipe is readable or its producer
    /// has closed, the caller calls
    /// [`CrossOriginStorageStagingWriter::on_data_pipe_readable`] on the
    /// writer's sequence.
    fn arm_or_notify(&mut self);
}

/// The services that the writer takes from outside: hashing, the deletion of
/// files on a background thread, and the watching of data pipes.
pub trait StagingEnvironment {
    /// The primitives that `crypto::hash::Hasher` runs on.
    fn primitives(&self) -> &dyn Primitives;
    /// `base::ThreadPoolInstance::Get() != nullptr`.
    fn thread_pool_running(&self) -> bool;
    /// `base::ThreadPool::PostTask` with `base::GetDeleteFileCallback`: deletes
    /// `path` on a background thread.
    fn post_delete_file(&self, path: PathBuf);
    /// `base::DeleteFile`. Returns whether the file was deleted.
    fn delete_file(&self, path: &Path) -> bool;
    /// Makes a `mojo::SimpleWatcher` for `pipe`, which the writer holds until it
    /// is done with the stream.
    fn watch_data_pipe(&self, pipe: &DataPipeConsumer) -> Box<dyn PipeWatcher>;
}

/// `base::File` of the standard library, which can be closed.
#[derive(Debug, Default)]
pub struct OsStagingFile {
    file: Option<std::fs::File>,
}

impl OsStagingFile {
    /// Takes an open file.
    pub fn new(file: std::fs::File) -> Self {
        Self { file: Some(file) }
    }
}

impl StagingFile for OsStagingFile {
    fn is_valid(&self) -> bool {
        self.file.is_some()
    }

    fn write_and_check(&mut self, offset: i64, data: &[u8]) -> bool {
        use std::os::unix::fs::FileExt;
        let (Some(file), Ok(offset)) = (self.file.as_ref(), u64::try_from(offset)) else {
            return false;
        };
        file.write_all_at(data, offset).is_ok()
    }

    fn read(&mut self, offset: i64, out: &mut [u8]) -> Option<usize> {
        use std::os::unix::fs::FileExt;
        let (Some(file), Ok(offset)) = (self.file.as_ref(), u64::try_from(offset)) else {
            return None;
        };
        file.read_at(out, offset).ok()
    }

    fn set_length(&mut self, length: i64) -> bool {
        let (Some(file), Ok(length)) = (self.file.as_ref(), u64::try_from(length)) else {
            return false;
        };
        file.set_len(length).is_ok()
    }

    fn flush(&mut self) -> bool {
        self.file
            .as_ref()
            .is_some_and(|file| file.sync_all().is_ok())
    }

    fn close(&mut self) {
        self.file = None;
    }
}

/// `CrossOriginStorageStagingWriter::Result`: the outcome of
/// [`CrossOriginStorageStagingWriter::finish`].
///
/// Dropping it deletes the staging file, unless the path was taken with
/// [`StagingWriterResult::release_path`].
pub struct StagingWriterResult {
    /// Status of the staging write. The digest is meaningless unless this is
    /// `Success`.
    pub status: CrossOriginStorageStatus,
    /// Number of bytes written to the staging file.
    pub size: i64,
    /// Path of the closed staging file to pass to `Commit()`.
    pub path: PathBuf,
    /// The digest of the final contents.
    pub digest: Vec<u8>,
    /// The environment that deletes `path`. Set when `path` is set.
    env: Option<Rc<dyn StagingEnvironment>>,
}

impl Default for StagingWriterResult {
    /// `Result()`: the status is `kOperationFailed`, and there is no path.
    fn default() -> Self {
        Self {
            status: CrossOriginStorageStatus::OperationFailed,
            size: 0,
            path: PathBuf::new(),
            digest: Vec::new(),
            env: None,
        }
    }
}

impl StagingWriterResult {
    /// `Result::ReleasePath`: transfers ownership of `path` to the caller, so
    /// that dropping the result does not delete the staging file.
    pub fn release_path(&mut self) -> PathBuf {
        std::mem::take(&mut self.path)
    }

    /// `Result::DeletePathIfOwned`: deletes the path, if the result still owns
    /// one. With a thread pool running the deletion is posted; otherwise it
    /// runs at once.
    fn delete_path_if_owned(&mut self) {
        let to_delete = self.release_path();
        if to_delete.as_os_str().is_empty() {
            return;
        }
        let Some(env) = self.env.as_ref() else {
            return;
        };
        if env.thread_pool_running() {
            env.post_delete_file(to_delete);
        } else {
            env.delete_file(&to_delete);
        }
    }
}

impl Drop for StagingWriterResult {
    /// `Result::~Result`.
    fn drop(&mut self) {
        self.delete_path_if_owned();
    }
}

/// `HashKindForAlgorithm`.
fn hash_kind_for_algorithm(algorithm: CrossOriginStorageAlgorithm) -> HashKind {
    match algorithm {
        CrossOriginStorageAlgorithm::Sha256 => HashKind::Sha256,
    }
}

/// `DigestSizeForAlgorithm`.
fn digest_size_for_algorithm(algorithm: CrossOriginStorageAlgorithm) -> usize {
    match algorithm {
        CrossOriginStorageAlgorithm::Sha256 => hash::SHA256_SIZE,
    }
}

/// What one read from the data pipe gave, as the `MojoResult` of
/// `BeginReadData` did in the C++.
enum PipeRead {
    /// `MOJO_RESULT_OK`: bytes that are now consumed.
    Data(Vec<u8>),
    /// `MOJO_RESULT_SHOULD_WAIT`.
    Wait,
    /// `MOJO_RESULT_FAILED_PRECONDITION`: the producer has closed.
    PeerClosed,
    /// Any other result, or no stream.
    Failed,
}

/// `CrossOriginStorageStagingWriter`.
///
/// Must be used from one sequence, which the Rust borrow rules enforce: every
/// method takes `&mut self`.
pub struct CrossOriginStorageStagingWriter<F: StagingFile> {
    env: Rc<dyn StagingEnvironment>,
    algorithm: CrossOriginStorageAlgorithm,
    path: PathBuf,
    file: F,
    hasher: Hasher,
    size: i64,
    max_size_bytes: i64,
    needs_rehash: bool,
    status: CrossOriginStorageStatus,
    finished: bool,
    /// A browser-owned copy of each chunk, made before the chunk is written and
    /// hashed, so that the two see the same bytes.
    scratch_buffer: Vec<u8>,
    active_stream: Option<DataPipeConsumer>,
    data_pipe_watcher: Option<Box<dyn PipeWatcher>>,
    active_write_callback: Option<WriteStreamCallback>,
    active_write_cancelled: Option<CancellationFlag>,
    bytes_written_in_call: u64,
    current_offset: u64,
}

impl<F: StagingFile> CrossOriginStorageStagingWriter<F> {
    /// `CrossOriginStorageStagingWriter(algorithm, path, file)` with the
    /// default maximum size, `cos_constants::kMaxResourceSizeBytes`.
    ///
    /// `file` must already be open for reading and writing. If it is not, the
    /// status is `OperationFailed` and the path is forgotten, so that it is not
    /// deleted.
    pub fn new(
        env: Rc<dyn StagingEnvironment>,
        algorithm: CrossOriginStorageAlgorithm,
        path: PathBuf,
        file: F,
    ) -> Self {
        Self::new_with_max_size_bytes(
            env,
            algorithm,
            path,
            file,
            cos_constants::MAX_RESOURCE_SIZE_BYTES,
        )
    }

    /// `CrossOriginStorageStagingWriter(algorithm, path, file, max_size_bytes)`.
    pub fn new_with_max_size_bytes(
        env: Rc<dyn StagingEnvironment>,
        algorithm: CrossOriginStorageAlgorithm,
        mut path: PathBuf,
        file: F,
        max_size_bytes: i64,
    ) -> Self {
        let hasher = Hasher::new(env.primitives(), hash_kind_for_algorithm(algorithm));
        let mut status = CrossOriginStorageStatus::Success;
        if !file.is_valid() {
            status = CrossOriginStorageStatus::OperationFailed;
            path.clear();
        }
        Self {
            env,
            algorithm,
            path,
            file,
            hasher,
            size: 0,
            max_size_bytes,
            needs_rehash: false,
            status,
            finished: false,
            scratch_buffer: Vec::new(),
            active_stream: None,
            data_pipe_watcher: None,
            active_write_callback: None,
            active_write_cancelled: None,
            bytes_written_in_call: 0,
            current_offset: 0,
        }
    }

    /// `SetMaxSizeBytesForTesting`.
    pub fn set_max_size_bytes_for_testing(&mut self, max_size_bytes: i64) {
        self.max_size_bytes = max_size_bytes;
    }

    /// `Append`: writes `data` at the current end of the file.
    pub fn append(&mut self, data: &[u8]) -> CrossOriginStorageStatus {
        let offset = u64::try_from(self.size).unwrap_or(0);
        self.write_at_offset(offset, data)
    }

    /// `WriteAtOffset`: writes `data` at `offset`, and hashes it in the same
    /// pass if it is appended and no seek or truncation came before.
    pub fn write_at_offset(&mut self, offset: u64, data: &[u8]) -> CrossOriginStorageStatus {
        if self.status != CrossOriginStorageStatus::Success {
            return self.status;
        }
        if self.finished {
            return CrossOriginStorageStatus::OperationFailed;
        }

        let end_offset = offset
            .checked_add(data.len() as u64)
            .and_then(|end| i64::try_from(end).ok());
        let end_offset = match end_offset {
            Some(end) if end <= self.max_size_bytes => end,
            _ => {
                return self.fail_with(CrossOriginStorageStatus::QuotaExceeded);
            }
        };

        if data.is_empty() {
            return CrossOriginStorageStatus::Success;
        }

        if offset != u64::try_from(self.size).unwrap_or(0) {
            self.needs_rehash = true;
        }

        let required_scratch_size = data.len().min(SCRATCH_BUFFER_SIZE);
        if self.scratch_buffer.len() < required_scratch_size {
            self.scratch_buffer.resize(required_scratch_size, 0);
        }

        let mut remaining = data;
        let mut write_offset = i64::try_from(offset).unwrap_or(i64::MAX);
        while !remaining.is_empty() {
            let chunk_len = remaining.len().min(SCRATCH_BUFFER_SIZE);
            let chunk = remaining.get(..chunk_len).unwrap_or(remaining);
            let Some(owned_chunk) = self.scratch_buffer.get_mut(..chunk_len) else {
                return self.fail_with(CrossOriginStorageStatus::OperationFailed);
            };
            owned_chunk.copy_from_slice(chunk);
            if !self.file.write_and_check(write_offset, owned_chunk) {
                return self.fail_with(CrossOriginStorageStatus::OperationFailed);
            }
            if !self.needs_rehash {
                self.hasher.update(owned_chunk);
            }
            write_offset = write_offset.saturating_add(chunk_len as i64);
            remaining = remaining.get(chunk_len..).unwrap_or(&[]);
        }

        self.size = self.size.max(end_offset);
        CrossOriginStorageStatus::Success
    }

    /// `WriteStream`: drains `stream` into the file from `offset` on the
    /// writer's sequence, and calls `callback` when the producer closes the
    /// pipe or an error occurs. If `cancelled` becomes true while draining, the
    /// write is aborted.
    pub fn write_stream(
        &mut self,
        offset: u64,
        stream: DataPipeConsumer,
        cancelled: Option<CancellationFlag>,
        callback: WriteStreamCallback,
    ) {
        if self.status != CrossOriginStorageStatus::Success {
            callback(self.status, 0);
            return;
        }
        if self.finished || self.active_write_callback.is_some() {
            callback(CrossOriginStorageStatus::OperationFailed, 0);
            return;
        }

        if self.write_at_offset(offset, &[]) != CrossOriginStorageStatus::Success {
            callback(self.status, 0);
            return;
        }

        self.current_offset = offset;
        self.active_stream = Some(stream);
        self.active_write_callback = Some(callback);
        self.active_write_cancelled = cancelled;
        self.bytes_written_in_call = 0;

        self.drain_data_pipe();
    }

    /// `OnDataPipeReadable`: called by the watcher when the pipe of
    /// [`Self::write_stream`] is readable or closed.
    pub fn on_data_pipe_readable(&mut self) {
        self.drain_data_pipe();
    }

    /// `DrainDataPipe`: reads and writes until the pipe is empty, done,
    /// cancelled or failed.
    fn drain_data_pipe(&mut self) {
        loop {
            if self
                .active_write_cancelled
                .as_ref()
                .is_some_and(|flag| flag.load(Ordering::Relaxed))
            {
                self.data_pipe_watcher = None;
                self.active_stream = None;
                self.active_write_cancelled = None;
                self.status = CrossOriginStorageStatus::OperationAborted;
                // `Discard()` resets the callback, so the callback taken below
                // is already gone and is not run. This is the C++ order.
                self.discard();
                if let Some(callback) = self.active_write_callback.take() {
                    callback(self.status, 0);
                }
                return;
            }

            if self.status != CrossOriginStorageStatus::Success || self.finished {
                self.data_pipe_watcher = None;
                self.active_stream = None;
                self.active_write_cancelled = None;
                if let Some(callback) = self.active_write_callback.take() {
                    let status = if self.status != CrossOriginStorageStatus::Success {
                        self.status
                    } else {
                        CrossOriginStorageStatus::OperationFailed
                    };
                    callback(status, 0);
                }
                return;
            }

            let read = match self.active_stream.as_ref() {
                None => PipeRead::Failed,
                Some(stream) => match stream.read(SCRATCH_BUFFER_SIZE) {
                    Ok(bytes) => PipeRead::Data(bytes),
                    Err(DataPipeError::ShouldWait) => PipeRead::Wait,
                    Err(DataPipeError::Closed) => PipeRead::PeerClosed,
                },
            };

            match read {
                PipeRead::Wait => {
                    if self.data_pipe_watcher.is_none() {
                        if let Some(stream) = self.active_stream.as_ref() {
                            self.data_pipe_watcher = Some(self.env.watch_data_pipe(stream));
                        }
                    }
                    if let Some(watcher) = self.data_pipe_watcher.as_mut() {
                        watcher.arm_or_notify();
                    }
                    return;
                }
                PipeRead::PeerClosed => {
                    self.data_pipe_watcher = None;
                    self.active_stream = None;
                    self.active_write_cancelled = None;
                    let bytes_written = self.bytes_written_in_call;
                    self.bytes_written_in_call = 0;
                    if let Some(callback) = self.active_write_callback.take() {
                        callback(CrossOriginStorageStatus::Success, bytes_written);
                    }
                    return;
                }
                PipeRead::Failed => {
                    self.data_pipe_watcher = None;
                    self.active_stream = None;
                    self.active_write_cancelled = None;
                    self.status = CrossOriginStorageStatus::OperationFailed;
                    self.discard_staging_file();
                    if let Some(callback) = self.active_write_callback.take() {
                        callback(self.status, 0);
                    }
                    return;
                }
                PipeRead::Data(buffer) => {
                    let chunk_size = buffer.len();
                    let write_status = self.write_at_offset(self.current_offset, &buffer);
                    if write_status != CrossOriginStorageStatus::Success {
                        self.data_pipe_watcher = None;
                        self.active_stream = None;
                        self.active_write_cancelled = None;
                        if let Some(callback) = self.active_write_callback.take() {
                            callback(write_status, 0);
                        }
                        return;
                    }

                    self.bytes_written_in_call += chunk_size as u64;
                    self.current_offset += chunk_size as u64;
                }
            }
        }
    }

    /// `Truncate`: resizes the file to `length` bytes. The file is then hashed
    /// again by `finish`, except when it is empty.
    pub fn truncate(&mut self, length: u64) -> CrossOriginStorageStatus {
        if self.status != CrossOriginStorageStatus::Success {
            return self.status;
        }
        if self.finished {
            return CrossOriginStorageStatus::OperationFailed;
        }
        let new_size = match i64::try_from(length) {
            Ok(new_size) if new_size >= 0 && new_size <= self.max_size_bytes => new_size,
            _ => {
                self.status = CrossOriginStorageStatus::QuotaExceeded;
                self.discard_staging_file();
                return self.status;
            }
        };
        if new_size == self.size {
            return CrossOriginStorageStatus::Success;
        }
        if !self.file.set_length(new_size) {
            return self.fail_with(CrossOriginStorageStatus::OperationFailed);
        }
        if new_size == 0 {
            self.hasher = Hasher::new(
                self.env.primitives(),
                hash_kind_for_algorithm(self.algorithm),
            );
            self.needs_rehash = false;
        } else {
            self.needs_rehash = true;
        }
        self.size = new_size;
        CrossOriginStorageStatus::Success
    }

    /// `Finish`: closes the file and returns its size and digest. If
    /// `cancelled` becomes true while the file is hashed again, the staging file
    /// is discarded. Must be called at most once; a second call reports
    /// `OperationFailed`.
    pub fn finish(&mut self, cancelled: Option<CancellationFlag>) -> StagingWriterResult {
        let mut result = StagingWriterResult::default();
        if cancelled
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Relaxed))
        {
            self.status = CrossOriginStorageStatus::OperationFailed;
            self.discard_staging_file();
            result.status = self.status;
            return result;
        }
        if self.status != CrossOriginStorageStatus::Success {
            // Do not leave a partially written file behind.
            self.discard_staging_file();
            result.status = self.status;
            return result;
        }
        if self.finished {
            result.status = CrossOriginStorageStatus::OperationFailed;
            return result;
        }

        result.digest = vec![0; digest_size_for_algorithm(self.algorithm)];
        if self.needs_rehash {
            if !self.rehash_from_disk(&mut result.digest, cancelled.as_deref()) {
                result.digest.clear();
                return self.fail_result(result);
            }
        } else {
            self.hasher.finish(&mut result.digest);
        }

        if !self.file.flush() {
            result.digest.clear();
            return self.fail_result(result);
        }

        self.finished = true;
        self.scratch_buffer = Vec::new();
        self.file.close();
        // `finished` keeps the writer from deleting the file now that
        // ownership moves to the result.
        result.path = std::mem::take(&mut self.path);
        result.size = self.size;
        result.status = CrossOriginStorageStatus::Success;
        result.env = Some(Rc::clone(&self.env));
        result
    }

    /// `RehashFromDisk`: hashes the whole file from its start. Returns false on
    /// a read error or when `cancelled` is set.
    fn rehash_from_disk(&mut self, out: &mut [u8], cancelled: Option<&AtomicBool>) -> bool {
        let mut disk_hasher = Hasher::new(
            self.env.primitives(),
            hash_kind_for_algorithm(self.algorithm),
        );
        let required_scratch_size =
            usize::try_from(self.size.min(SCRATCH_BUFFER_SIZE as i64)).unwrap_or(0);
        if self.scratch_buffer.len() < required_scratch_size {
            self.scratch_buffer.resize(required_scratch_size, 0);
        }
        let mut offset: i64 = 0;
        while offset < self.size {
            if cancelled.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
                return false;
            }
            let to_read =
                usize::try_from((self.size - offset).min(SCRATCH_BUFFER_SIZE as i64)).unwrap_or(0);
            let Some(buffer) = self.scratch_buffer.get_mut(..to_read) else {
                return false;
            };
            let bytes_read = match self.file.read(offset, buffer) {
                Some(bytes_read) if bytes_read > 0 => bytes_read,
                _ => return false,
            };
            let Some(read) = self.scratch_buffer.get(..bytes_read) else {
                return false;
            };
            disk_hasher.update(read);
            offset += bytes_read as i64;
        }
        disk_hasher.finish(out);
        true
    }

    /// `Discard`: closes and deletes the staging file, without a digest. A
    /// finished file is not deleted, because it belongs to the result.
    pub fn discard(&mut self) {
        if self.status == CrossOriginStorageStatus::Success {
            self.status = CrossOriginStorageStatus::OperationFailed;
        }
        self.data_pipe_watcher = None;
        self.active_stream = None;
        self.active_write_cancelled = None;
        self.active_write_callback = None;
        self.discard_staging_file();
    }

    /// `DiscardStagingFile`: marks the writer finished, closes the file and
    /// deletes it.
    fn discard_staging_file(&mut self) {
        self.finished = true;
        self.scratch_buffer = Vec::new();
        if self.file.is_valid() {
            self.file.close();
        }
        if !self.path.as_os_str().is_empty() {
            self.env.delete_file(&self.path);
            self.path = PathBuf::new();
        }
    }

    /// Sets `status` to `status`, then discards the staging file, as the C++
    /// error paths do, and returns the status.
    fn fail_with(&mut self, status: CrossOriginStorageStatus) -> CrossOriginStorageStatus {
        self.status = status;
        self.discard_staging_file();
        self.status
    }

    /// The error path of `Finish`: the status is `OperationFailed`, and the
    /// staging file is discarded.
    fn fail_result(&mut self, mut result: StagingWriterResult) -> StagingWriterResult {
        self.status = CrossOriginStorageStatus::OperationFailed;
        self.discard_staging_file();
        result.status = self.status;
        result
    }
}

impl<F: StagingFile> Drop for CrossOriginStorageStagingWriter<F> {
    /// `~CrossOriginStorageStagingWriter`: a partial file is deleted if the
    /// writer is dropped before `finish` or `discard`.
    fn drop(&mut self) {
        if !self.finished {
            self.discard();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_s1::reference::ReferencePrimitives;
    use std::cell::RefCell;

    /// The contents, closed state and failure switches of a fake file, shared
    /// with the test, since the writer owns the file.
    #[derive(Default)]
    struct FileState {
        data: Vec<u8>,
        valid: bool,
        closed: bool,
        fail_write: bool,
        fail_set_length: bool,
        fail_flush: bool,
        /// Set to true by the first read, to cancel a rehash in progress.
        cancel_on_read: Option<CancellationFlag>,
    }

    #[derive(Clone)]
    struct FakeFile {
        state: Rc<RefCell<FileState>>,
    }

    impl FakeFile {
        fn new() -> (Self, Rc<RefCell<FileState>>) {
            let state = Rc::new(RefCell::new(FileState {
                valid: true,
                ..FileState::default()
            }));
            (
                Self {
                    state: Rc::clone(&state),
                },
                state,
            )
        }
    }

    impl StagingFile for FakeFile {
        fn is_valid(&self) -> bool {
            self.state.borrow().valid
        }

        fn write_and_check(&mut self, offset: i64, data: &[u8]) -> bool {
            let mut state = self.state.borrow_mut();
            if state.fail_write {
                return false;
            }
            let Ok(offset) = usize::try_from(offset) else {
                return false;
            };
            let end = offset + data.len();
            if state.data.len() < end {
                state.data.resize(end, 0);
            }
            if let Some(dst) = state.data.get_mut(offset..end) {
                dst.copy_from_slice(data);
            }
            true
        }

        fn read(&mut self, offset: i64, out: &mut [u8]) -> Option<usize> {
            let state = self.state.borrow();
            if let Some(flag) = state.cancel_on_read.as_ref() {
                flag.store(true, Ordering::Relaxed);
            }
            let offset = usize::try_from(offset).ok()?;
            let available = state.data.get(offset..).unwrap_or(&[]);
            let count = available.len().min(out.len());
            if let (Some(dst), Some(src)) = (out.get_mut(..count), available.get(..count)) {
                dst.copy_from_slice(src);
            }
            Some(count)
        }

        fn set_length(&mut self, length: i64) -> bool {
            let mut state = self.state.borrow_mut();
            if state.fail_set_length {
                return false;
            }
            let Ok(length) = usize::try_from(length) else {
                return false;
            };
            state.data.resize(length, 0);
            true
        }

        fn flush(&mut self) -> bool {
            !self.state.borrow().fail_flush
        }

        fn close(&mut self) {
            let mut state = self.state.borrow_mut();
            state.valid = false;
            state.closed = true;
        }
    }

    #[derive(Default)]
    struct EnvState {
        thread_pool: bool,
        deleted: Vec<PathBuf>,
        posted: Vec<PathBuf>,
        watchers_made: u32,
        arms: Rc<RefCell<u32>>,
    }

    struct FakeEnv {
        primitives: ReferencePrimitives,
        state: RefCell<EnvState>,
    }

    struct FakeWatcher {
        arms: Rc<RefCell<u32>>,
    }

    impl PipeWatcher for FakeWatcher {
        fn arm_or_notify(&mut self) {
            *self.arms.borrow_mut() += 1;
        }
    }

    impl FakeEnv {
        fn new() -> Rc<Self> {
            Rc::new(Self {
                primitives: ReferencePrimitives,
                state: RefCell::new(EnvState::default()),
            })
        }
    }

    impl StagingEnvironment for FakeEnv {
        fn primitives(&self) -> &dyn Primitives {
            &self.primitives
        }

        fn thread_pool_running(&self) -> bool {
            self.state.borrow().thread_pool
        }

        fn post_delete_file(&self, path: PathBuf) {
            self.state.borrow_mut().posted.push(path);
        }

        fn delete_file(&self, path: &Path) -> bool {
            self.state.borrow_mut().deleted.push(path.to_path_buf());
            true
        }

        fn watch_data_pipe(&self, _pipe: &DataPipeConsumer) -> Box<dyn PipeWatcher> {
            let mut state = self.state.borrow_mut();
            state.watchers_made += 1;
            Box::new(FakeWatcher {
                arms: Rc::clone(&state.arms),
            })
        }
    }

    fn digest_of(data: &[u8]) -> Vec<u8> {
        hash::hash(&ReferencePrimitives, HashKind::Sha256, data)
    }

    fn writer_with(
        env: &Rc<FakeEnv>,
        max: Option<i64>,
    ) -> (
        CrossOriginStorageStagingWriter<FakeFile>,
        Rc<RefCell<FileState>>,
    ) {
        let (file, state) = FakeFile::new();
        let dyn_env: Rc<dyn StagingEnvironment> = env.clone();
        let path = PathBuf::from("/staging/cos-1");
        let writer = match max {
            Some(max) => CrossOriginStorageStagingWriter::new_with_max_size_bytes(
                dyn_env,
                CrossOriginStorageAlgorithm::Sha256,
                path,
                file,
                max,
            ),
            None => CrossOriginStorageStagingWriter::new(
                dyn_env,
                CrossOriginStorageAlgorithm::Sha256,
                path,
                file,
            ),
        };
        (writer, state)
    }

    #[test]
    fn append_hashes_in_flight() {
        let env = FakeEnv::new();
        let (mut writer, state) = writer_with(&env, None);
        assert_eq!(writer.append(b"ab"), CrossOriginStorageStatus::Success);
        assert_eq!(writer.append(b"c"), CrossOriginStorageStatus::Success);
        let result = writer.finish(None);
        assert_eq!(result.status, CrossOriginStorageStatus::Success);
        assert_eq!(result.size, 3);
        assert_eq!(result.digest, digest_of(b"abc"));
        assert_eq!(result.path, PathBuf::from("/staging/cos-1"));
        assert_eq!(state.borrow().data, b"abc");
        assert!(state.borrow().closed);
    }

    #[test]
    fn empty_finish_digests_nothing() {
        let env = FakeEnv::new();
        let (mut writer, _state) = writer_with(&env, None);
        let result = writer.finish(None);
        assert_eq!(result.status, CrossOriginStorageStatus::Success);
        assert_eq!(result.size, 0);
        assert_eq!(result.digest, digest_of(b""));
    }

    #[test]
    fn result_drop_deletes_owned_path() {
        let env = FakeEnv::new();
        let (mut writer, _state) = writer_with(&env, None);
        assert_eq!(writer.append(b"abc"), CrossOriginStorageStatus::Success);
        let result = writer.finish(None);
        drop(result);
        assert_eq!(
            env.state.borrow().deleted,
            vec![PathBuf::from("/staging/cos-1")]
        );
        assert!(env.state.borrow().posted.is_empty());
    }

    #[test]
    fn result_drop_posts_when_thread_pool_runs() {
        let env = FakeEnv::new();
        env.state.borrow_mut().thread_pool = true;
        let (mut writer, _state) = writer_with(&env, None);
        assert_eq!(writer.append(b"abc"), CrossOriginStorageStatus::Success);
        let result = writer.finish(None);
        drop(result);
        assert!(env.state.borrow().deleted.is_empty());
        assert_eq!(
            env.state.borrow().posted,
            vec![PathBuf::from("/staging/cos-1")]
        );
    }

    #[test]
    fn released_path_is_not_deleted() {
        let env = FakeEnv::new();
        let (mut writer, _state) = writer_with(&env, None);
        assert_eq!(writer.append(b"abc"), CrossOriginStorageStatus::Success);
        let mut result = writer.finish(None);
        let path = result.release_path();
        assert_eq!(path, PathBuf::from("/staging/cos-1"));
        drop(result);
        assert!(env.state.borrow().deleted.is_empty());
    }

    #[test]
    fn seek_latches_rehash_and_digests_the_disk() {
        let env = FakeEnv::new();
        let (mut writer, state) = writer_with(&env, None);
        assert_eq!(writer.append(b"abc"), CrossOriginStorageStatus::Success);
        assert_eq!(
            writer.write_at_offset(1, b"X"),
            CrossOriginStorageStatus::Success
        );
        let result = writer.finish(None);
        assert_eq!(result.status, CrossOriginStorageStatus::Success);
        assert_eq!(result.size, 3);
        assert_eq!(state.borrow().data, b"aXc");
        assert_eq!(result.digest, digest_of(b"aXc"));
    }

    #[test]
    fn truncate_to_zero_resets_the_hash() {
        let env = FakeEnv::new();
        let (mut writer, _state) = writer_with(&env, None);
        assert_eq!(writer.append(b"abc"), CrossOriginStorageStatus::Success);
        assert_eq!(writer.truncate(0), CrossOriginStorageStatus::Success);
        assert_eq!(writer.append(b"xyz"), CrossOriginStorageStatus::Success);
        let result = writer.finish(None);
        assert_eq!(result.size, 3);
        assert_eq!(result.digest, digest_of(b"xyz"));
    }

    #[test]
    fn truncate_to_a_prefix_rehashes_the_disk() {
        let env = FakeEnv::new();
        let (mut writer, state) = writer_with(&env, None);
        assert_eq!(writer.append(b"abcdef"), CrossOriginStorageStatus::Success);
        assert_eq!(writer.truncate(3), CrossOriginStorageStatus::Success);
        let result = writer.finish(None);
        assert_eq!(result.size, 3);
        assert_eq!(state.borrow().data, b"abc");
        assert_eq!(result.digest, digest_of(b"abc"));
    }

    #[test]
    fn truncate_same_size_changes_nothing() {
        let env = FakeEnv::new();
        let (mut writer, _state) = writer_with(&env, None);
        assert_eq!(writer.append(b"abc"), CrossOriginStorageStatus::Success);
        assert_eq!(writer.truncate(3), CrossOriginStorageStatus::Success);
        let result = writer.finish(None);
        assert_eq!(result.digest, digest_of(b"abc"));
    }

    #[test]
    fn truncate_beyond_the_maximum_is_quota_exceeded() {
        let env = FakeEnv::new();
        let (mut writer, _state) = writer_with(&env, Some(4));
        assert_eq!(writer.append(b"ab"), CrossOriginStorageStatus::Success);
        assert_eq!(writer.truncate(5), CrossOriginStorageStatus::QuotaExceeded);
        // The status is latched, and the file is gone.
        assert_eq!(writer.append(b"c"), CrossOriginStorageStatus::QuotaExceeded);
        assert_eq!(
            env.state.borrow().deleted,
            vec![PathBuf::from("/staging/cos-1")]
        );
    }

    #[test]
    fn truncate_that_does_not_fit_in_i64_is_quota_exceeded() {
        let env = FakeEnv::new();
        let (mut writer, _state) = writer_with(&env, None);
        assert_eq!(
            writer.truncate(u64::MAX),
            CrossOriginStorageStatus::QuotaExceeded
        );
    }

    #[test]
    fn write_beyond_the_maximum_is_quota_exceeded() {
        let env = FakeEnv::new();
        let (mut writer, _state) = writer_with(&env, Some(4));
        assert_eq!(writer.append(b"abc"), CrossOriginStorageStatus::Success);
        assert_eq!(
            writer.append(b"de"),
            CrossOriginStorageStatus::QuotaExceeded
        );
        assert_eq!(
            env.state.borrow().deleted,
            vec![PathBuf::from("/staging/cos-1")]
        );
    }

    #[test]
    fn write_at_an_offset_that_overflows_is_quota_exceeded() {
        let env = FakeEnv::new();
        let (mut writer, _state) = writer_with(&env, None);
        assert_eq!(
            writer.write_at_offset(u64::MAX, b"x"),
            CrossOriginStorageStatus::QuotaExceeded
        );
    }

    #[test]
    fn empty_write_past_the_maximum_is_quota_exceeded() {
        let env = FakeEnv::new();
        let (mut writer, _state) = writer_with(&env, Some(4));
        assert_eq!(
            writer.write_at_offset(5, &[]),
            CrossOriginStorageStatus::QuotaExceeded
        );
    }

    #[test]
    fn large_write_is_copied_and_hashed_in_chunks() {
        let env = FakeEnv::new();
        let (mut writer, state) = writer_with(&env, None);
        let data: Vec<u8> = (0..SCRATCH_BUFFER_SIZE * 2 + 17)
            .map(|i| (i % 251) as u8)
            .collect();
        assert_eq!(writer.append(&data), CrossOriginStorageStatus::Success);
        let result = writer.finish(None);
        assert_eq!(result.size, data.len() as i64);
        assert_eq!(state.borrow().data, data);
        assert_eq!(result.digest, digest_of(&data));
    }

    #[test]
    fn bytes_that_are_not_utf8_are_kept() {
        let env = FakeEnv::new();
        let (mut writer, state) = writer_with(&env, None);
        let data = [0xff, 0x00, 0xfe, 0x80];
        assert_eq!(writer.append(&data), CrossOriginStorageStatus::Success);
        let result = writer.finish(None);
        assert_eq!(state.borrow().data, data);
        assert_eq!(result.digest, digest_of(&data));
    }

    #[test]
    fn write_failure_discards_the_file() {
        let env = FakeEnv::new();
        let (mut writer, state) = writer_with(&env, None);
        state.borrow_mut().fail_write = true;
        assert_eq!(
            writer.append(b"abc"),
            CrossOriginStorageStatus::OperationFailed
        );
        assert_eq!(
            env.state.borrow().deleted,
            vec![PathBuf::from("/staging/cos-1")]
        );
        let result = writer.finish(None);
        assert_eq!(result.status, CrossOriginStorageStatus::OperationFailed);
        assert!(result.path.as_os_str().is_empty());
    }

    #[test]
    fn set_length_failure_is_operation_failed() {
        let env = FakeEnv::new();
        let (mut writer, state) = writer_with(&env, None);
        assert_eq!(writer.append(b"abc"), CrossOriginStorageStatus::Success);
        state.borrow_mut().fail_set_length = true;
        assert_eq!(
            writer.truncate(1),
            CrossOriginStorageStatus::OperationFailed
        );
    }

    #[test]
    fn flush_failure_is_operation_failed() {
        let env = FakeEnv::new();
        let (mut writer, state) = writer_with(&env, None);
        assert_eq!(writer.append(b"abc"), CrossOriginStorageStatus::Success);
        state.borrow_mut().fail_flush = true;
        let result = writer.finish(None);
        assert_eq!(result.status, CrossOriginStorageStatus::OperationFailed);
        assert!(result.digest.is_empty());
        assert_eq!(
            env.state.borrow().deleted,
            vec![PathBuf::from("/staging/cos-1")]
        );
    }

    #[test]
    fn cancelled_finish_discards_the_file() {
        let env = FakeEnv::new();
        let (mut writer, _state) = writer_with(&env, None);
        assert_eq!(writer.append(b"abc"), CrossOriginStorageStatus::Success);
        let cancelled = Arc::new(AtomicBool::new(true));
        let result = writer.finish(Some(cancelled));
        assert_eq!(result.status, CrossOriginStorageStatus::OperationFailed);
        assert!(result.path.as_os_str().is_empty());
        assert_eq!(
            env.state.borrow().deleted,
            vec![PathBuf::from("/staging/cos-1")]
        );
    }

    #[test]
    fn cancel_during_rehash_discards_the_file() {
        let env = FakeEnv::new();
        let (mut writer, state) = writer_with(&env, None);
        let data = vec![7u8; SCRATCH_BUFFER_SIZE * 2];
        assert_eq!(writer.append(&data), CrossOriginStorageStatus::Success);
        // The file is cut to more than one chunk, so that `finish` rehashes it
        // in two reads.
        assert_eq!(
            writer.truncate((SCRATCH_BUFFER_SIZE + 10) as u64),
            CrossOriginStorageStatus::Success
        );
        // The flag is clear when `finish` starts, and the first read sets it.
        let cancelled = Arc::new(AtomicBool::new(false));
        state.borrow_mut().cancel_on_read = Some(Arc::clone(&cancelled));
        let result = writer.finish(Some(cancelled));
        assert_eq!(result.status, CrossOriginStorageStatus::OperationFailed);
        assert!(result.digest.is_empty());
        assert!(result.path.as_os_str().is_empty());
        assert_eq!(
            env.state.borrow().deleted,
            vec![PathBuf::from("/staging/cos-1")]
        );
    }

    #[test]
    fn finish_twice_reports_operation_failed() {
        let env = FakeEnv::new();
        let (mut writer, _state) = writer_with(&env, None);
        assert_eq!(writer.append(b"abc"), CrossOriginStorageStatus::Success);
        let first = writer.finish(None);
        assert_eq!(first.status, CrossOriginStorageStatus::Success);
        let second = writer.finish(None);
        assert_eq!(second.status, CrossOriginStorageStatus::OperationFailed);
        assert!(second.path.as_os_str().is_empty());
        assert_eq!(
            writer.append(b"x"),
            CrossOriginStorageStatus::OperationFailed
        );
    }

    #[test]
    fn invalid_file_fails_and_keeps_no_path() {
        let env = FakeEnv::new();
        let (file, state) = FakeFile::new();
        state.borrow_mut().valid = false;
        let dyn_env: Rc<dyn StagingEnvironment> = env.clone();
        let mut writer = CrossOriginStorageStagingWriter::new(
            dyn_env,
            CrossOriginStorageAlgorithm::Sha256,
            PathBuf::from("/staging/cos-2"),
            file,
        );
        assert_eq!(
            writer.append(b"abc"),
            CrossOriginStorageStatus::OperationFailed
        );
        drop(writer);
        assert!(env.state.borrow().deleted.is_empty());
    }

    #[test]
    fn dropping_an_unfinished_writer_deletes_the_file() {
        let env = FakeEnv::new();
        let (mut writer, _state) = writer_with(&env, None);
        assert_eq!(writer.append(b"abc"), CrossOriginStorageStatus::Success);
        drop(writer);
        assert_eq!(
            env.state.borrow().deleted,
            vec![PathBuf::from("/staging/cos-1")]
        );
    }

    #[test]
    fn discard_after_finish_keeps_the_file_for_the_result() {
        let env = FakeEnv::new();
        let (mut writer, _state) = writer_with(&env, None);
        assert_eq!(writer.append(b"abc"), CrossOriginStorageStatus::Success);
        let result = writer.finish(None);
        writer.discard();
        drop(writer);
        assert!(env.state.borrow().deleted.is_empty());
        drop(result);
        assert_eq!(
            env.state.borrow().deleted,
            vec![PathBuf::from("/staging/cos-1")]
        );
    }

    #[test]
    fn write_stream_drains_a_closed_pipe() {
        let env = FakeEnv::new();
        let (mut writer, state) = writer_with(&env, None);
        let (producer, consumer) = chromium_mojom::bindings::data_pipe(1024);
        assert_eq!(producer.write(b"hello world"), Ok(11));
        drop(producer);

        let outcome = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&outcome);
        writer.write_stream(
            0,
            consumer,
            None,
            Box::new(move |status, bytes| {
                *sink.borrow_mut() = Some((status, bytes));
            }),
        );
        assert_eq!(
            *outcome.borrow(),
            Some((CrossOriginStorageStatus::Success, 11))
        );
        assert_eq!(state.borrow().data, b"hello world");
        assert_eq!(env.state.borrow().watchers_made, 0);
        let result = writer.finish(None);
        assert_eq!(result.size, 11);
        assert_eq!(result.digest, digest_of(b"hello world"));
    }

    #[test]
    fn write_stream_waits_for_the_producer_then_resumes() {
        let env = FakeEnv::new();
        let (mut writer, state) = writer_with(&env, None);
        let (producer, consumer) = chromium_mojom::bindings::data_pipe(1024);

        let outcome = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&outcome);
        writer.write_stream(
            0,
            consumer,
            None,
            Box::new(move |status, bytes| {
                *sink.borrow_mut() = Some((status, bytes));
            }),
        );
        // Nothing is written yet, so a watcher is made and armed.
        assert_eq!(*outcome.borrow(), None);
        assert_eq!(env.state.borrow().watchers_made, 1);
        assert_eq!(*env.state.borrow().arms.borrow(), 1);

        assert_eq!(producer.write(b"abc"), Ok(3));
        drop(producer);
        writer.on_data_pipe_readable();
        assert_eq!(
            *outcome.borrow(),
            Some((CrossOriginStorageStatus::Success, 3))
        );
        assert_eq!(state.borrow().data, b"abc");
    }

    #[test]
    fn write_stream_cancelled_aborts_and_does_not_run_the_callback() {
        let env = FakeEnv::new();
        let (mut writer, _state) = writer_with(&env, None);
        let (producer, consumer) = chromium_mojom::bindings::data_pipe(1024);
        assert_eq!(producer.write(b"abc"), Ok(3));

        let ran = Rc::new(RefCell::new(false));
        let flag_ran = Rc::clone(&ran);
        let cancelled = Arc::new(AtomicBool::new(true));
        writer.write_stream(
            0,
            consumer,
            Some(cancelled),
            Box::new(move |_status, _bytes| {
                *flag_ran.borrow_mut() = true;
            }),
        );
        assert!(!*ran.borrow());
        assert_eq!(
            writer.append(b"x"),
            CrossOriginStorageStatus::OperationAborted
        );
        assert_eq!(
            env.state.borrow().deleted,
            vec![PathBuf::from("/staging/cos-1")]
        );
    }

    #[test]
    fn write_stream_after_a_failure_reports_the_status() {
        let env = FakeEnv::new();
        let (mut writer, state) = writer_with(&env, None);
        state.borrow_mut().fail_write = true;
        assert_eq!(
            writer.append(b"abc"),
            CrossOriginStorageStatus::OperationFailed
        );
        let (_producer, consumer) = chromium_mojom::bindings::data_pipe(16);
        let outcome = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&outcome);
        writer.write_stream(
            0,
            consumer,
            None,
            Box::new(move |status, bytes| {
                *sink.borrow_mut() = Some((status, bytes));
            }),
        );
        assert_eq!(
            *outcome.borrow(),
            Some((CrossOriginStorageStatus::OperationFailed, 0))
        );
    }

    #[test]
    fn set_max_size_bytes_for_testing_changes_the_limit() {
        let env = FakeEnv::new();
        let (mut writer, _state) = writer_with(&env, None);
        writer.set_max_size_bytes_for_testing(2);
        assert_eq!(
            writer.append(b"abc"),
            CrossOriginStorageStatus::QuotaExceeded
        );
    }

    #[test]
    fn digest_sizes_and_kinds_for_sha256() {
        assert_eq!(
            digest_size_for_algorithm(CrossOriginStorageAlgorithm::Sha256),
            32
        );
        assert_eq!(
            hash_kind_for_algorithm(CrossOriginStorageAlgorithm::Sha256),
            HashKind::Sha256
        );
    }

    #[test]
    fn default_result_is_operation_failed_without_a_path() {
        let result = StagingWriterResult::default();
        assert_eq!(result.status, CrossOriginStorageStatus::OperationFailed);
        assert_eq!(result.size, 0);
        assert!(result.path.as_os_str().is_empty());
        assert!(result.digest.is_empty());
    }

    fn to_hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    // The tests of `CrossOriginStorageStagingWriterTest` in
    // `content/browser/cross_origin_storage/cross_origin_storage_registry_unittest.cc`,
    // with the same inputs and expected values. The fake file keeps the bytes
    // that the writer writes, and the fake environment records the deletions.

    /// `AppendAndFinishMatchesDigest`.
    #[test]
    fn cpp_append_and_finish_matches_digest() {
        let env = FakeEnv::new();
        let (mut writer, _state) = writer_with(&env, None);
        assert_eq!(writer.append(b"hello "), CrossOriginStorageStatus::Success);
        assert_eq!(writer.append(b"world"), CrossOriginStorageStatus::Success);
        let result = writer.finish(None);
        // Calling `discard` after `finish` must not delete the finished file,
        // since `finish` transfers the path to the result.
        writer.discard();
        drop(writer);
        assert_eq!(result.status, CrossOriginStorageStatus::Success);
        assert_eq!(result.size, 11);
        assert_eq!(result.path, PathBuf::from("/staging/cos-1"));
        assert_eq!(
            to_hex(&result.digest),
            "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9"
        );
        assert_eq!(result.digest, digest_of(b"hello world"));
        // Destroying the writer after `finish` keeps the file on disk.
        assert!(env.state.borrow().deleted.is_empty());
        // Destroying the result without `release_path` deletes the file.
        drop(result);
        assert_eq!(
            env.state.borrow().deleted,
            vec![PathBuf::from("/staging/cos-1")]
        );
    }

    /// `MultiChunkAndUnalignedAppendMatchesDigest`.
    #[test]
    fn cpp_multi_chunk_and_unaligned_append_matches_digest() {
        let env = FakeEnv::new();
        let (mut writer, state) = writer_with(&env, None);
        // A small first write, then more than 128 KiB that is not aligned to
        // 64 KiB, then a small write after the scratch buffer is 64 KiB.
        let prefix = vec![b'p'; 17];
        let body: Vec<u8> = (0..140 * 1024 + 29usize)
            .map(|i| b'a' + (i % 26) as u8)
            .collect();
        let suffix = b"trailing-tail";
        assert_eq!(writer.append(&prefix), CrossOriginStorageStatus::Success);
        assert_eq!(writer.append(&body), CrossOriginStorageStatus::Success);
        assert_eq!(writer.append(suffix), CrossOriginStorageStatus::Success);

        let mut expected_payload = prefix;
        expected_payload.extend_from_slice(&body);
        expected_payload.extend_from_slice(suffix);
        let result = writer.finish(None);
        assert_eq!(result.status, CrossOriginStorageStatus::Success);
        assert_eq!(result.size, expected_payload.len() as i64);
        assert_eq!(result.digest, digest_of(&expected_payload));
        assert_eq!(state.borrow().data, expected_payload);
    }

    /// `TruncateToZeroResetsHasherAndNoOpTruncatePreservesDigest`.
    #[test]
    fn cpp_truncate_to_zero_resets_hasher_and_no_op_truncate_preserves_digest() {
        let env = FakeEnv::new();
        let (mut writer, _state) = writer_with(&env, None);
        assert_eq!(
            writer.append(b"discarded prefix"),
            CrossOriginStorageStatus::Success
        );
        // Truncating to 0 resets the streaming hasher without a disk rehash.
        assert_eq!(writer.truncate(0), CrossOriginStorageStatus::Success);
        assert_eq!(
            writer.append(b"fresh content"),
            CrossOriginStorageStatus::Success
        );
        // A no-op truncate to the current length keeps the streaming digest.
        let final_len = "fresh content".len() as u64;
        assert_eq!(
            writer.truncate(final_len),
            CrossOriginStorageStatus::Success
        );

        let result = writer.finish(None);
        assert_eq!(result.status, CrossOriginStorageStatus::Success);
        assert_eq!(result.size, final_len as i64);
        assert_eq!(result.digest, digest_of(b"fresh content"));
    }

    /// `OutOfOrderWriteAndTruncateRehashesFromDisk`.
    #[test]
    fn cpp_out_of_order_write_and_truncate_rehashes_from_disk() {
        let env = FakeEnv::new();
        let (mut writer, _state) = writer_with(&env, None);
        // More than 128 KiB, so that the rehash reads more than one chunk.
        const FINAL_SIZE: usize = 140 * 1024;
        const MIDDLE: usize = 70 * 1024;
        let patch: &[u8] = b"patched-middle-block";
        let mut expected_payload = vec![b'a'; FINAL_SIZE];
        expected_payload[MIDDLE..MIDDLE + patch.len()].copy_from_slice(patch);

        // The first write holds the patch region filled with `X` and some
        // trailing garbage, so the seek below is the only correction.
        let mut initial = expected_payload.clone();
        initial.extend_from_slice(b"trailing-garbage");
        initial[MIDDLE..MIDDLE + patch.len()].fill(b'X');
        assert_eq!(writer.append(&initial), CrossOriginStorageStatus::Success);
        assert_eq!(
            writer.write_at_offset(MIDDLE as u64, patch),
            CrossOriginStorageStatus::Success
        );
        assert_eq!(
            writer.truncate(FINAL_SIZE as u64),
            CrossOriginStorageStatus::Success
        );

        let result = writer.finish(None);
        assert_eq!(result.status, CrossOriginStorageStatus::Success);
        assert_eq!(result.size, FINAL_SIZE as i64);
        assert_eq!(result.digest, digest_of(&expected_payload));
    }

    /// `FinishAbortsRehashAndDiscardsWhenCancelled`.
    #[test]
    fn cpp_finish_aborts_rehash_and_discards_when_cancelled() {
        let env = FakeEnv::new();
        let (mut writer, _state) = writer_with(&env, None);
        assert_eq!(
            writer.write_at_offset(10, b"sparse write content"),
            CrossOriginStorageStatus::Success
        );
        let cancelled = Arc::new(AtomicBool::new(true));
        let result = writer.finish(Some(cancelled));
        assert_eq!(result.status, CrossOriginStorageStatus::OperationFailed);
        assert!(result.path.as_os_str().is_empty());
        assert_eq!(
            env.state.borrow().deleted,
            vec![PathBuf::from("/staging/cos-1")]
        );
    }

    /// `MaxSizeEnforcement`.
    #[test]
    fn cpp_max_size_enforcement() {
        let env = FakeEnv::new();
        let (mut writer, _state) = writer_with(&env, Some(10));
        assert_eq!(writer.append(b"123456"), CrossOriginStorageStatus::Success);
        // Appending 5 more bytes exceeds the 10-byte limit.
        assert_eq!(
            writer.append(b"78901"),
            CrossOriginStorageStatus::QuotaExceeded
        );
        let result = writer.finish(None);
        assert_eq!(result.status, CrossOriginStorageStatus::QuotaExceeded);
        writer.discard();
        drop(writer);
        assert_eq!(
            env.state.borrow().deleted,
            vec![PathBuf::from("/staging/cos-1")]
        );

        // Exceeding the limit via `truncate` also reports `QuotaExceeded`.
        let (mut truncate_writer, _state) = writer_with(&env, Some(10));
        assert_eq!(
            truncate_writer.truncate(11),
            CrossOriginStorageStatus::QuotaExceeded
        );
    }

    /// `DestructorCleansUpUnfinishedStagingFile`.
    #[test]
    fn cpp_destructor_cleans_up_unfinished_staging_file() {
        let env = FakeEnv::new();
        {
            let (mut writer, _state) = writer_with(&env, None);
            assert_eq!(
                writer.append(b"partial data"),
                CrossOriginStorageStatus::Success
            );
            assert!(env.state.borrow().deleted.is_empty());
        }
        // Dropping the writer without `finish` deletes the staging file.
        assert_eq!(
            env.state.borrow().deleted,
            vec![PathBuf::from("/staging/cos-1")]
        );
    }
}
