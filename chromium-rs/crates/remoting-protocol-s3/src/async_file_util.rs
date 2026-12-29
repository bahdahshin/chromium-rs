// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/async_file_util.h` and `remoting/base/async_file_util.cc`,
//! for the blocking part of each operation.
//!
//! The C++ functions post the blocking work to a thread pool or a sequenced task
//! runner, and call back with the result. The blocking work is in the functions
//! below, which block and return the result. The `*_async` functions post that
//! work to a [`TaskRunner`] and call back with the result. The thread pool is
//! the trait [`TaskRunner`]: [`TaskQueue`] implements it as one thread. A
//! `FileErrorOr<T>` is a `Result<T, std::io::Error>`.

use chromium_base::task::TaskQueue;
use std::collections::hash_map::RandomState;
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// `WriteFileAsync`'s work: writes `content` to `file`, creating or truncating it.
/// The file gets the default permissions, as `base::WriteFile` gives it.
pub fn write_file(file: &Path, content: &[u8]) -> io::Result<()> {
    fs::write(file, content)
}

/// The work of `WriteImportantFileAndEnsureParentDirAsync`: creates the parent
/// directory of `file` if it is missing, then writes the file atomically.
///
/// As `base::ImportantFileWriter::WriteFileAtomically` does, the content goes to
/// a temporary file in the same directory, which is flushed to disk and then
/// renamed over `file`. The temporary file has a unique name, and it is created
/// with mode 0600 on Unix, as `mkstemp` creates it, so the file that replaces
/// `file` is private. On Unix, the missing directories of the parent are created
/// with mode 0700 (before the umask), as `CreateDirectoryAndGetError` does on
/// Linux.
pub fn write_important_file_and_ensure_parent_dir(file: &Path, content: &[u8]) -> io::Result<()> {
    if let Some(parent) = file.parent() {
        if !parent.as_os_str().is_empty() {
            create_dir_all_private(parent)?;
        }
    }
    let (temp, mut out) = create_temporary_file_next_to(file)?;
    let result = (|| -> io::Result<()> {
        out.write_all(content)?;
        out.sync_all()?;
        drop(out);
        fs::rename(&temp, file)
    })();
    if result.is_err() {
        // Best effort: do not leave the temporary file behind.
        let _ = fs::remove_file(&temp);
    }
    result
}

/// Creates a new temporary file next to `file`, with a name that is not in use.
/// The name is `<file name>.<random hex>.tmp`. The random part comes from the
/// hash seed of the standard library, which is random for each process and for
/// each call.
fn create_temporary_file_next_to(file: &Path) -> io::Result<(PathBuf, fs::File)> {
    const ATTEMPTS: u32 = 100;
    let base_name = file.file_name().unwrap_or_default().to_os_string();
    for _ in 0..ATTEMPTS {
        let mut name = base_name.clone();
        name.push(format!(".{:016x}.tmp", random_u64()));
        let temp = file.with_file_name(name);
        match open_new_private(&temp) {
            Ok(out) => return Ok((temp, out)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no free name for the temporary file",
    ))
}

/// Creates `path` and its missing parents. Each directory that is created has
/// mode 0700 on Unix, before the umask, as `base::CreateDirectoryAndGetError`
/// creates them on Linux. A directory that exists already is not an error.
#[cfg(unix)]
fn create_dir_all_private(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)
}

/// Creates `path` and its missing parents, with the default permissions.
#[cfg(not(unix))]
fn create_dir_all_private(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)
}

/// A random 64-bit value, from the hash seed of the standard library.
fn random_u64() -> u64 {
    RandomState::new().build_hasher().finish()
}

/// Creates `path`, which must not exist yet, with mode 0600 on Unix.
#[cfg(unix)]
fn open_new_private(path: &Path) -> io::Result<fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
}

/// Creates `path`, which must not exist yet.
#[cfg(not(unix))]
fn open_new_private(path: &Path) -> io::Result<fs::File> {
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
}

/// The work of `WriteFileWithPermissionsAsync` (POSIX only): creates or
/// truncates `file` with the mode `permissions`, as `creat()` does. The mode is
/// masked by the umask, and it only applies when the file is created.
///
/// A failure of the final `close()` is not reported, because the file is closed
/// when it is dropped.
#[cfg(unix)]
pub fn write_file_with_permissions(
    file: &Path,
    content: &[u8],
    permissions: u32,
) -> io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut out = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(permissions)
        .open(file)?;
    out.write_all(content)?;
    Ok(())
}

/// The work of `ReadFileAsync`: reads the whole file as bytes. The C++ code
/// reads into a `std::string`, which can hold any bytes, so this returns bytes.
pub fn read_file(file: &Path) -> io::Result<Vec<u8>> {
    fs::read(file)
}

/// The work of `DeleteFileAsync`: `base::DeleteFile`, which is not recursive. A
/// symbolic link is removed, not its target. An empty directory is removed, and a
/// directory with entries is an error. A path that does not exist is deleted
/// already, so it is not an error, as in the C++ code.
pub fn delete_file(file: &Path) -> io::Result<()> {
    let metadata = match fs::symlink_metadata(file) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    let result = if metadata.is_dir() {
        fs::remove_dir(file)
    } else {
        fs::remove_file(file)
    };
    match result {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// The work of `FileExistsAsync`: `base::PathExists`. It is true when the path
/// can be seen, whatever its type. Symbolic links are followed, so a dangling
/// link is `false`. A failed lookup is `false`, as in the C++ code, which does
/// not report why.
pub fn file_exists(file: &Path) -> bool {
    fs::metadata(file).is_ok()
}

/// `base::TaskPriority`, the values that this file uses or that a default
/// `TaskTraits` has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskPriority {
    BestEffort,
    UserBlocking,
}

/// `base::TaskTraits`: whether the work may block, and its priority.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaskTraits {
    pub may_block: bool,
    pub priority: TaskPriority,
}

impl Default for TaskTraits {
    /// `base::TaskTraits()`: no `MayBlock()`, `USER_BLOCKING` priority.
    fn default() -> Self {
        Self {
            may_block: false,
            priority: TaskPriority::UserBlocking,
        }
    }
}

/// `GetFileTaskTraits()`: `{MayBlock(), BEST_EFFORT}`.
pub fn get_file_task_traits() -> TaskTraits {
    TaskTraits {
        may_block: true,
        priority: TaskPriority::BestEffort,
    }
}

/// The part of `base::ThreadPool` and of `base::SequencedTaskRunner` that this
/// file uses: `PostTaskAndReplyWithResult`. `work` runs on the pool or on the
/// sequence of the runner. `reply` runs later, on the sequence of the caller,
/// with the result of `work`. The C++ function takes `FROM_HERE` and
/// `OnceCallback`s, which are not needed here.
///
/// `reply` is not `Send`, so an implementation must call it on the thread of
/// the caller. [`TaskQueue`] does this by running `work` as a task of the queue
/// and posting `reply` after it.
pub trait TaskRunner {
    fn post_task_and_reply_with_result<T: Send + 'static>(
        &self,
        traits: TaskTraits,
        work: Box<dyn FnOnce() -> T + Send>,
        reply: Box<dyn FnOnce(T)>,
    );
}

impl TaskRunner for TaskQueue {
    /// Runs `work` as a task of this queue, and `reply` as a later task of the
    /// same queue. The traits are not used, because one queue has one thread.
    fn post_task_and_reply_with_result<T: Send + 'static>(
        &self,
        _traits: TaskTraits,
        work: Box<dyn FnOnce() -> T + Send>,
        reply: Box<dyn FnOnce(T)>,
    ) {
        let queue = self.clone();
        let _task_id = self.post(move || {
            let result = work();
            let _task_id = queue.post(move || reply(result));
        });
    }
}

/// `WriteFileAsync`: runs [`write_file`] on `pool` and calls `on_done` with the
/// result. `content` is copied, as the C++ code copies it.
pub fn write_file_async<P: TaskRunner>(
    pool: &P,
    file: &Path,
    content: &[u8],
    on_done: Box<dyn FnOnce(io::Result<()>)>,
) {
    let file = file.to_path_buf();
    let content = content.to_vec();
    pool.post_task_and_reply_with_result(
        get_file_task_traits(),
        Box::new(move || write_file(&file, &content)),
        on_done,
    );
}

/// `WriteImportantFileAndEnsureParentDirAsync`: runs
/// [`write_important_file_and_ensure_parent_dir`] on `task_runner`, and calls
/// `on_done` with the result.
pub fn write_important_file_and_ensure_parent_dir_async<P: TaskRunner>(
    task_runner: &P,
    file: &Path,
    content: Vec<u8>,
    on_done: Box<dyn FnOnce(io::Result<()>)>,
) {
    let file = file.to_path_buf();
    task_runner.post_task_and_reply_with_result(
        TaskTraits::default(),
        Box::new(move || write_important_file_and_ensure_parent_dir(&file, &content)),
        on_done,
    );
}

/// `WriteFileWithPermissionsAsync` (POSIX): runs [`write_file_with_permissions`]
/// on `pool` and calls `on_done` with the result.
#[cfg(unix)]
pub fn write_file_with_permissions_async<P: TaskRunner>(
    pool: &P,
    file: &Path,
    content: &[u8],
    permissions: u32,
    on_done: Box<dyn FnOnce(io::Result<()>)>,
) {
    let file = file.to_path_buf();
    let content = content.to_vec();
    pool.post_task_and_reply_with_result(
        get_file_task_traits(),
        Box::new(move || write_file_with_permissions(&file, &content, permissions)),
        on_done,
    );
}

/// `ReadFileAsync`: runs [`read_file`] on `pool` and calls `on_done` with the
/// result.
pub fn read_file_async<P: TaskRunner>(
    pool: &P,
    file: &Path,
    on_done: Box<dyn FnOnce(io::Result<Vec<u8>>)>,
) {
    let file = file.to_path_buf();
    pool.post_task_and_reply_with_result(
        get_file_task_traits(),
        Box::new(move || read_file(&file)),
        on_done,
    );
}

/// `DeleteFileAsync`: runs [`delete_file`] on `pool` and calls `on_done` with
/// the result.
pub fn delete_file_async<P: TaskRunner>(
    pool: &P,
    file: &Path,
    on_done: Box<dyn FnOnce(io::Result<()>)>,
) {
    let file = file.to_path_buf();
    pool.post_task_and_reply_with_result(
        get_file_task_traits(),
        Box::new(move || delete_file(&file)),
        on_done,
    );
}

/// `FileExistsAsync`: runs [`file_exists`] on `pool` and calls `on_done` with
/// the result.
pub fn file_exists_async<P: TaskRunner>(pool: &P, file: &Path, on_done: Box<dyn FnOnce(bool)>) {
    let file = file.to_path_buf();
    pool.post_task_and_reply_with_result(
        get_file_task_traits(),
        Box::new(move || file_exists(&file)),
        on_done,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "remoting-protocol-s3-{}-{}",
            name,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create scratch dir");
        dir
    }

    #[test]
    fn write_then_read_round_trips_bytes() {
        let dir = scratch_dir("round-trip");
        let file = dir.join("a.txt");
        write_file(&file, &[0xff, 0x00, b'x']).expect("write");
        assert_eq!(read_file(&file).expect("read"), vec![0xff, 0x00, b'x']);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn important_write_creates_parent_and_leaves_no_temp_file() {
        let dir = scratch_dir("important");
        let file = dir.join("nested").join("config.json");
        write_important_file_and_ensure_parent_dir(&file, b"{}").expect("write");
        assert_eq!(read_file(&file).expect("read"), b"{}".to_vec());
        let names: Vec<_> = fs::read_dir(dir.join("nested"))
            .expect("list")
            .map(|entry| entry.expect("entry").file_name())
            .collect();
        assert_eq!(names, vec![std::ffi::OsString::from("config.json")]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn important_write_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch_dir("important-mode");
        let file = dir.join("config.json");
        write_important_file_and_ensure_parent_dir(&file, b"secret").expect("write");
        let mode = fs::metadata(&file).expect("meta").permissions().mode();
        assert_eq!(mode & 0o077, 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn important_write_creates_parent_dir_with_mode_0700() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch_dir("important-dir-mode");
        let parent = dir.join("nested");
        let file = parent.join("config.json");
        write_important_file_and_ensure_parent_dir(&file, b"{}").expect("write");
        let mode = fs::metadata(&parent).expect("meta").permissions().mode();
        // With the usual umask of 022, a default directory would be 0755.
        assert_eq!(mode & 0o077, 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn delete_then_exists_is_false() {
        let dir = scratch_dir("delete");
        let file = dir.join("b.txt");
        write_file(&file, b"x").expect("write");
        assert!(file_exists(&file));
        delete_file(&file).expect("delete");
        assert!(!file_exists(&file));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn delete_missing_file_is_not_an_error() {
        let dir = scratch_dir("delete-missing");
        assert!(delete_file(&dir.join("missing")).is_ok());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn delete_removes_an_empty_directory_only() {
        let dir = scratch_dir("delete-dir");
        let empty = dir.join("empty");
        fs::create_dir(&empty).expect("mkdir");
        delete_file(&empty).expect("delete empty directory");
        assert!(!file_exists(&empty));
        let full = dir.join("full");
        fs::create_dir(&full).expect("mkdir");
        write_file(&full.join("x"), b"x").expect("write");
        assert!(delete_file(&full).is_err());
        assert!(file_exists(&full));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_missing_file_is_an_error_not_empty() {
        let dir = scratch_dir("missing");
        assert!(read_file(&dir.join("missing")).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn write_with_permissions_creates_file_with_mode() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch_dir("perm");
        let file = dir.join("secret");
        write_file_with_permissions(&file, b"key", 0o600).expect("write");
        let mode = fs::metadata(&file).expect("meta").permissions().mode();
        // The umask can only remove bits, so the owner bits are always present.
        assert_eq!(mode & 0o600, 0o600);
        assert_eq!(mode & 0o077, 0);
        let _ = fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod async_tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// A callback result slot that the test reads after the queue has run.
    type Slot<T> = Rc<RefCell<Option<T>>>;

    fn slot<T>() -> Slot<T> {
        Rc::new(RefCell::new(None))
    }

    fn scratch_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "remoting-protocol-s3-async-{}-{}",
            name,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create scratch dir");
        dir
    }

    #[test]
    fn traits_of_file_tasks_may_block_at_best_effort() {
        assert_eq!(
            get_file_task_traits(),
            TaskTraits {
                may_block: true,
                priority: TaskPriority::BestEffort,
            }
        );
        assert_eq!(
            TaskTraits::default(),
            TaskTraits {
                may_block: false,
                priority: TaskPriority::UserBlocking,
            }
        );
    }

    #[test]
    fn write_async_calls_back_later_on_the_caller_queue() {
        let dir = scratch_dir("write-later");
        let file = dir.join("a.txt");
        let queue = TaskQueue::default();
        let result: Slot<io::Result<()>> = slot();
        let sink = Rc::clone(&result);
        write_file_async(
            &queue,
            &file,
            b"hello",
            Box::new(move |r| *sink.borrow_mut() = Some(r)),
        );
        // Nothing has run yet: the reply waits for the queue.
        assert!(result.borrow().is_none());
        queue.run_until_idle();
        let outcome = result.borrow_mut().take().expect("reply ran");
        assert!(outcome.is_ok());
        assert_eq!(read_file(&file).expect("read"), b"hello".to_vec());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_async_reports_failure() {
        let dir = scratch_dir("write-fail");
        let queue = TaskQueue::default();
        let result: Slot<io::Result<()>> = slot();
        let sink = Rc::clone(&result);
        write_file_async(
            &queue,
            &dir.join("missing-dir").join("a.txt"),
            b"x",
            Box::new(move |r| *sink.borrow_mut() = Some(r)),
        );
        queue.run_until_idle();
        let outcome = result.borrow_mut().take().expect("reply ran");
        assert!(outcome.is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn important_write_async_creates_parent_directory() {
        let dir = scratch_dir("important-async");
        let file = dir.join("nested").join("config.json");
        let queue = TaskQueue::default();
        let result: Slot<io::Result<()>> = slot();
        let sink = Rc::clone(&result);
        write_important_file_and_ensure_parent_dir_async(
            &queue,
            &file,
            b"{}".to_vec(),
            Box::new(move |r| *sink.borrow_mut() = Some(r)),
        );
        queue.run_until_idle();
        let outcome = result.borrow_mut().take().expect("reply ran");
        assert!(outcome.is_ok());
        assert_eq!(read_file(&file).expect("read"), b"{}".to_vec());
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn write_with_permissions_async_sets_mode() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch_dir("perm-async");
        let file = dir.join("key");
        let queue = TaskQueue::default();
        let result: Slot<io::Result<()>> = slot();
        let sink = Rc::clone(&result);
        write_file_with_permissions_async(
            &queue,
            &file,
            b"key",
            0o600,
            Box::new(move |r| *sink.borrow_mut() = Some(r)),
        );
        queue.run_until_idle();
        let outcome = result.borrow_mut().take().expect("reply ran");
        assert!(outcome.is_ok());
        let mode = fs::metadata(&file).expect("meta").permissions().mode();
        assert_eq!(mode & 0o077, 0);
        assert_eq!(read_file(&file).expect("read"), b"key".to_vec());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_async_returns_the_bytes() {
        let dir = scratch_dir("read-async");
        let file = dir.join("data");
        write_file(&file, &[0xff, b'a', 0x00]).expect("write");
        let queue = TaskQueue::default();
        let result: Slot<io::Result<Vec<u8>>> = slot();
        let sink = Rc::clone(&result);
        read_file_async(
            &queue,
            &file,
            Box::new(move |r| *sink.borrow_mut() = Some(r)),
        );
        queue.run_until_idle();
        let bytes = result
            .borrow_mut()
            .take()
            .expect("reply ran")
            .expect("read");
        assert_eq!(bytes, vec![0xff, b'a', 0x00]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_async_missing_file_is_an_error() {
        let dir = scratch_dir("read-async-missing");
        let queue = TaskQueue::default();
        let result: Slot<io::Result<Vec<u8>>> = slot();
        let sink = Rc::clone(&result);
        read_file_async(
            &queue,
            &dir.join("missing"),
            Box::new(move |r| *sink.borrow_mut() = Some(r)),
        );
        queue.run_until_idle();
        let outcome = result.borrow_mut().take().expect("reply ran");
        assert!(outcome.is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn delete_async_then_exists_async_is_false() {
        let dir = scratch_dir("delete-async");
        let file = dir.join("b.txt");
        write_file(&file, b"x").expect("write");
        let queue = TaskQueue::default();

        let exists: Slot<bool> = slot();
        let sink = Rc::clone(&exists);
        file_exists_async(
            &queue,
            &file,
            Box::new(move |b| *sink.borrow_mut() = Some(b)),
        );
        queue.run_until_idle();
        assert_eq!(exists.borrow_mut().take(), Some(true));

        let deleted: Slot<io::Result<()>> = slot();
        let sink = Rc::clone(&deleted);
        delete_file_async(
            &queue,
            &file,
            Box::new(move |r| *sink.borrow_mut() = Some(r)),
        );
        queue.run_until_idle();
        assert!(deleted.borrow_mut().take().expect("reply ran").is_ok());

        let exists: Slot<bool> = slot();
        let sink = Rc::clone(&exists);
        file_exists_async(
            &queue,
            &file,
            Box::new(move |b| *sink.borrow_mut() = Some(b)),
        );
        queue.run_until_idle();
        assert_eq!(exists.borrow_mut().take(), Some(false));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn delete_async_of_missing_file_is_not_an_error() {
        let dir = scratch_dir("delete-async-missing");
        let queue = TaskQueue::default();
        let result: Slot<io::Result<()>> = slot();
        let sink = Rc::clone(&result);
        delete_file_async(
            &queue,
            &dir.join("missing"),
            Box::new(move |r| *sink.borrow_mut() = Some(r)),
        );
        queue.run_until_idle();
        assert!(result.borrow_mut().take().expect("reply ran").is_ok());
        let _ = fs::remove_dir_all(&dir);
    }
}
