// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/network/http_cache_backend_file_operations_factory.{h,cc}`.
//!
//! The factory makes [`HttpCacheBackendFileOperations`] objects for one
//! directory. Each object runs the file operations of the HTTP cache, for the
//! renderer that asked for it, and refuses any path that is not in the
//! directory of the factory. A refused path is reported as a bad message, and
//! the operation returns its failure value.
//!
//! The C++ code relies on the process for a few things that this port takes
//! from [`HttpCacheBackendEnv`]:
//!
//! - the background and reply sequences, which are `base::ThreadPool` and the
//!   current sequence in C++;
//! - turning an opened `base::File` into a mojo handle, which the mojo system
//!   does in C++;
//! - `mojo::ReportBadMessage`, which ends the connection of the sender.
//!
//! The C++ `DVLOG` lines are not written. `CHECK(path.IsAbsolute())` is an
//! `assert!`.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::rc::Rc;

use chromium_base::time::{Time, TimeDelta};
use chromium_mojom::bindings::{PendingReceiver, Receiver};
use chromium_mojom::mojo::public::mojom::base::file::File as MojoFile;
use chromium_mojom::mojo::public::mojom::base::file_error::FileError;
use chromium_mojom::mojo::public::mojom::base::file_info::FileInfo;
use chromium_mojom::mojo::public::mojom::base::file_path::FilePath as MojoFilePath;
use chromium_mojom::services::network::public::mojom::http_cache_backend_file_operations::{
    FileEnumerationEntry, FileEnumerator, HttpCacheBackendDeleteFileMode,
    HttpCacheBackendFileOperations, HttpCacheBackendFileOperationsFactory as FactoryInterface,
    HttpCacheBackendOpenFileFlags,
};
use net_base_s6::file_path::FilePath;
use net_disk_cache_s1::cache_util::cleanup_directory;
use net_disk_cache_s5::simple_file_enumerator::SimpleFileEnumerator;
use net_disk_cache_s5::simple_util::simple_cache_delete_file;
use net_http_s4::external::SequencedTaskRunner;

/// `base::File::Flags`, as the flags of the mojom enum are made of them.
/// `base::File::FLAG_OPEN` and the others are the same bits.
mod file_flags {
    pub const FLAG_OPEN: u32 = 1 << 0;
    pub const FLAG_CREATE: u32 = 1 << 1;
    pub const FLAG_OPEN_ALWAYS: u32 = 1 << 2;
    pub const FLAG_CREATE_ALWAYS: u32 = 1 << 3;
    pub const FLAG_READ: u32 = 1 << 5;
    pub const FLAG_WRITE: u32 = 1 << 6;
}

/// The services of the factory that the C++ code takes from the process.
pub trait HttpCacheBackendEnv {
    /// The sequence of the file operations, which `ThreadPool` gives in C++.
    fn background(&self) -> &dyn SequencedTaskRunner;
    /// The sequence that the replies run on, which is the current sequence in
    /// C++.
    fn reply(&self) -> &dyn SequencedTaskRunner;
    /// Makes a mojo handle for an opened file, as the mojo system does when the
    /// file is passed to the renderer.
    fn publish_file(&self, file: fs::File) -> chromium_mojom::bindings::Handle;
    /// `mojo::ReportBadMessage(message)`.
    fn report_bad_message(&self, message: &str);
}

/// `FilePath::IsParent`, `ReferencesParent` and `IsAbsolute`, which the
/// `net-base-s6` path does not have.
trait PathChecks {
    /// True when `child` is below this path, with a separator between them.
    fn is_parent(&self, child: &FilePath) -> bool;
    /// True when a component of the path is `..`.
    fn references_parent(&self) -> bool;
    /// True when the path starts with a separator.
    fn is_absolute_path(&self) -> bool;
}

/// `FilePath::GetComponents()` of a POSIX path: the root `/` when the path is
/// absolute, then each non-empty component. Repeated and trailing separators
/// give no component.
fn path_components(path: &[u8]) -> Vec<&[u8]> {
    let mut components = Vec::new();
    if path.first() == Some(&b'/') {
        components.push(&b"/"[..]);
    }
    components.extend(path.split(|&b| b == b'/').filter(|part| !part.is_empty()));
    components
}

impl PathChecks for FilePath {
    /// `FilePath::IsParent`, the slow path of `AppendRelativePath`: the path
    /// has fewer components than `child`, and its components are the first
    /// ones of `child`.
    fn is_parent(&self, child: &FilePath) -> bool {
        let parent = path_components(self.value());
        let child = path_components(child.value());
        !parent.is_empty() && parent.len() < child.len() && child[..parent.len()] == parent[..]
    }

    fn references_parent(&self) -> bool {
        self.value().split(|&b| b == b'/').any(|part| part == b"..")
    }

    fn is_absolute_path(&self) -> bool {
        self.value().first() == Some(&b'/')
    }
}

/// The bytes of a path, as a `std::path::Path`.
fn as_std_path(path: &FilePath) -> &Path {
    Path::new(OsStr::from_bytes(path.value()))
}

/// The path of the mojom type, which is a string, as the path of this crate.
fn from_mojom(path: MojoFilePath) -> FilePath {
    FilePath::new(path.path.into_bytes())
}

/// `base::File::OSErrorToFileError(errno)`, for the error numbers of Linux.
/// The values are those of `asm-generic/errno-base.h` and `errno.h`. Any
/// other error, or an error without a number, is `FAILED`.
fn os_error_to_file_error(error: &io::Error) -> FileError {
    const EPERM: i32 = 1;
    const ENOENT: i32 = 2;
    const EIO: i32 = 5;
    const EAGAIN: i32 = 11;
    const ENOMEM: i32 = 12;
    const EACCES: i32 = 13;
    const EBUSY: i32 = 16;
    const EEXIST: i32 = 17;
    const ENOTDIR: i32 = 20;
    const EISDIR: i32 = 21;
    const ENFILE: i32 = 23;
    const EMFILE: i32 = 24;
    const ETXTBSY: i32 = 26;
    const ENOSPC: i32 = 28;
    const EROFS: i32 = 30;
    match error.raw_os_error() {
        Some(EACCES | EISDIR | EROFS | EPERM | EAGAIN) => FileError::ACCESS_DENIED,
        Some(EBUSY | ETXTBSY) => FileError::IN_USE,
        Some(EEXIST) => FileError::EXISTS,
        Some(EIO) => FileError::IO,
        Some(ENOENT) => FileError::NOT_FOUND,
        Some(ENFILE | EMFILE) => FileError::TOO_MANY_OPENED,
        Some(ENOMEM) => FileError::NO_MEMORY,
        Some(ENOSPC) => FileError::NO_SPACE,
        Some(ENOTDIR) => FileError::NOT_A_DIRECTORY,
        _ => FileError::FAILED,
    }
}

/// `base::DeleteFile(path)`, which does not recurse. A path that does not
/// exist counts as deleted.
fn delete_file_plain(path: &Path) -> bool {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => true,
        Err(_) => false,
        Ok(metadata) if metadata.is_dir() => fs::remove_dir(path).is_ok(),
        Ok(_) => fs::remove_file(path).is_ok(),
    }
}

/// `TimeFromStatTimestamp`: the Unix epoch plus the seconds, and the
/// nanoseconds cut to microseconds. Zero seconds is the epoch, not the null
/// time.
fn time_from_stat_timestamp(seconds: i64, nanoseconds: i64) -> Time {
    Time::UNIX_EPOCH + TimeDelta::from_secs(seconds) + TimeDelta::from_micros(nanoseconds / 1_000)
}

thread_local! {
    /// The operation objects that `MakeSelfOwnedReceiver` keeps alive.
    static SELF_OWNED_OPERATIONS: RefCell<SelfOwned<dyn HttpCacheBackendFileOperations>> =
        RefCell::new(SelfOwned::default());
    /// The enumerators that `MakeSelfOwnedReceiver` keeps alive.
    static SELF_OWNED_ENUMERATORS: RefCell<SelfOwned<dyn FileEnumerator>> =
        RefCell::new(SelfOwned::default());
}

/// The receivers of one interface that are kept alive by themselves.
struct SelfOwned<T: ?Sized + 'static> {
    next_id: u64,
    receivers: BTreeMap<u64, Receiver<T>>,
}

impl<T: ?Sized + 'static> Default for SelfOwned<T> {
    fn default() -> Self {
        Self {
            next_id: 0,
            receivers: BTreeMap::new(),
        }
    }
}

/// `mojo::MakeSelfOwnedReceiver`: the receiver passes the calls to `target`,
/// and is released when the remote end is closed. `target` holds no reference
/// to the receiver, so nothing is owned in a cycle.
fn make_self_owned<T: ?Sized + 'static>(
    storage: &'static std::thread::LocalKey<RefCell<SelfOwned<T>>>,
    receiver: PendingReceiver<T>,
    target: Rc<T>,
) {
    let id = storage.with(|owned| {
        let mut owned = owned.borrow_mut();
        let id = owned.next_id;
        owned.next_id += 1;
        id
    });
    let bound = receiver.bind(target);
    bound.set_disconnect_handler(move || {
        // Take the receiver out before it is dropped, so that no borrow is held.
        let removed = storage.with(|owned| owned.borrow_mut().receivers.remove(&id));
        drop(removed);
    });
    storage.with(|owned| {
        owned.borrow_mut().receivers.insert(id, bound);
    });
}

/// `HttpCacheBackendFileOperationsFactory`.
pub struct HttpCacheBackendFileOperationsFactory {
    /// All the operations must be performed under `path`.
    path: FilePath,
    env: Rc<dyn HttpCacheBackendEnv>,
}

impl HttpCacheBackendFileOperationsFactory {
    /// `HttpCacheBackendFileOperationsFactory(path)`.
    pub fn new(path: FilePath, env: Rc<dyn HttpCacheBackendEnv>) -> Self {
        Self { path, env }
    }
}

impl FactoryInterface for HttpCacheBackendFileOperationsFactory {
    /// `Create`: on the background sequence, makes the operations of the
    /// factory and binds them to `receiver`.
    fn create(&self, receiver: PendingReceiver<dyn HttpCacheBackendFileOperations>) {
        let path = self.path.clone();
        let env = self.env.clone();
        self.env.background().post_task(Box::new(move || {
            let operations: Rc<dyn HttpCacheBackendFileOperations> =
                Rc::new(HttpCacheBackendFileOperationsImpl::new(path, env));
            make_self_owned(&SELF_OWNED_OPERATIONS, receiver, operations);
        }));
    }
}

/// `HttpCacheBackendFileOperations`, the class of the C++ file. The trait of
/// the same name is the mojom interface.
pub struct HttpCacheBackendFileOperationsImpl {
    /// All the operations must be performed under `path`.
    path: FilePath,
    env: Rc<dyn HttpCacheBackendEnv>,
}

impl HttpCacheBackendFileOperationsImpl {
    /// The constructor. `path` must be absolute.
    pub fn new(path: FilePath, env: Rc<dyn HttpCacheBackendEnv>) -> Self {
        assert!(path.is_absolute_path());
        Self { path, env }
    }

    /// `IsValid`: the path is absolute, is in the directory of the operations,
    /// and does not go up with `..`. Otherwise the message is reported and the
    /// result is false.
    fn is_valid(&self, path: &FilePath, tag: &str) -> bool {
        if !path.is_absolute_path() {
            self.env
                .report_bad_message(&format!("{tag}: The path is not an absolute path."));
            return false;
        }
        if *path != self.path && !self.path.is_parent(path) {
            self.env
                .report_bad_message(&format!("{tag}: The path is not in the specified area."));
            return false;
        }
        if path.references_parent() {
            self.env.report_bad_message(&format!(
                "{tag}: The path contains a parent directory traversal attempt."
            ));
            return false;
        }
        true
    }

    /// The flags of the mojom enum, as the `base::File` flags they are made of.
    fn open_options(flags: u32) -> fs::OpenOptions {
        let mut options = fs::OpenOptions::new();
        options
            .read(flags & file_flags::FLAG_READ != 0)
            .write(flags & file_flags::FLAG_WRITE != 0);
        if flags & file_flags::FLAG_CREATE_ALWAYS != 0 {
            options.create(true).truncate(true);
        } else if flags & file_flags::FLAG_CREATE != 0 {
            options.create_new(true);
        } else if flags & file_flags::FLAG_OPEN_ALWAYS != 0 {
            options.create(true);
        } else {
            debug_assert!(flags & file_flags::FLAG_OPEN != 0);
        }
        options
    }
}

impl HttpCacheBackendFileOperations for HttpCacheBackendFileOperationsImpl {
    fn create_directory(&self, path: MojoFilePath, callback: Box<dyn FnOnce(bool)>) {
        let path = from_mojom(path);
        if !self.is_valid(&path, "CreateDirectory") {
            callback(false);
            return;
        }
        // `base::CreateDirectory` succeeds for a directory that exists.
        let std_path = as_std_path(&path);
        callback(std_path.is_dir() || fs::create_dir_all(std_path).is_ok());
    }

    fn path_exists(&self, path: MojoFilePath, callback: Box<dyn FnOnce(bool)>) {
        let path = from_mojom(path);
        if !self.is_valid(&path, "PathExists") {
            callback(false);
            return;
        }
        callback(as_std_path(&path).exists());
    }

    fn directory_exists(&self, path: MojoFilePath, callback: Box<dyn FnOnce(bool)>) {
        let path = from_mojom(path);
        if !self.is_valid(&path, "DirectoryExists") {
            callback(false);
            return;
        }
        callback(as_std_path(&path).is_dir());
    }

    fn open_file(
        &self,
        path: MojoFilePath,
        flags: HttpCacheBackendOpenFileFlags,
        callback: Box<dyn FnOnce(Option<MojoFile>, FileError)>,
    ) {
        // `flags` has already been checked in the deserializer.
        let path = from_mojom(path);
        if !self.is_valid(&path, "OpenFile") {
            callback(None, FileError::ACCESS_DENIED);
            return;
        }
        match Self::open_options(flags as u32).open(as_std_path(&path)) {
            Ok(file) => {
                let handle = self.env.publish_file(file);
                callback(
                    Some(MojoFile {
                        fd: handle,
                        r#async: false,
                    }),
                    FileError::OK,
                );
            }
            Err(error) => callback(None, os_error_to_file_error(&error)),
        }
    }

    fn delete_file(
        &self,
        path: MojoFilePath,
        mode: HttpCacheBackendDeleteFileMode,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        let path = from_mojom(path);
        if !self.is_valid(&path, "DeleteFile") {
            callback(false);
            return;
        }
        let result = match mode {
            HttpCacheBackendDeleteFileMode::kDefault => delete_file_plain(as_std_path(&path)),
            HttpCacheBackendDeleteFileMode::kEnsureImmediateAvailability => {
                simple_cache_delete_file(as_std_path(&path))
            }
        };
        callback(result);
    }

    fn rename_file(
        &self,
        from_path: MojoFilePath,
        to_path: MojoFilePath,
        callback: Box<dyn FnOnce(FileError)>,
    ) {
        let from_path = from_mojom(from_path);
        let to_path = from_mojom(to_path);
        if !self.is_valid(&from_path, "RenameFile (from)")
            || !self.is_valid(&to_path, "RenameFile (to)")
        {
            callback(FileError::ACCESS_DENIED);
            return;
        }
        // `base::ReplaceFile` replaces the target, as `fs::rename` does.
        let error = match fs::rename(as_std_path(&from_path), as_std_path(&to_path)) {
            Ok(()) => FileError::OK,
            Err(error) => os_error_to_file_error(&error),
        };
        callback(error);
    }

    fn get_file_info(&self, path: MojoFilePath, callback: Box<dyn FnOnce(Option<FileInfo>)>) {
        let path = from_mojom(path);
        if !self.is_valid(&path, "GetFileInfo") {
            callback(None);
            return;
        }
        let std_path = as_std_path(&path);
        // `base::GetFileInfo` uses `stat`, which follows links, so the
        // symbolic link flag is never set. The creation time is the status
        // change time, as `File::Info::FromStat` takes it on Linux.
        let info = fs::metadata(std_path).ok().map(|metadata| FileInfo {
            size: i64::try_from(metadata.len()).unwrap_or(i64::MAX),
            is_directory: metadata.is_dir(),
            is_symbolic_link: false,
            last_modified: time_from_stat_timestamp(metadata.mtime(), metadata.mtime_nsec()),
            last_accessed: time_from_stat_timestamp(metadata.atime(), metadata.atime_nsec()),
            creation_time: time_from_stat_timestamp(metadata.ctime(), metadata.ctime_nsec()),
        });
        callback(info);
    }

    fn enumerate_files(&self, path: MojoFilePath, receiver: PendingReceiver<dyn FileEnumerator>) {
        let path = from_mojom(path);
        if !self.is_valid(&path, "EnumerateFiles") {
            return;
        }
        let enumerator: Rc<dyn FileEnumerator> = Rc::new(FileEnumeratorImpl::new(
            SimpleFileEnumerator::new(as_std_path(&path)),
        ));
        make_self_owned(&SELF_OWNED_ENUMERATORS, receiver, enumerator);
    }

    fn cleanup_directory(&self, path: MojoFilePath, callback: Box<dyn FnOnce(bool)>) {
        let path = from_mojom(path);
        if !self.is_valid(&path, "CleanupDirectory") {
            callback(false);
            return;
        }
        cleanup_directory(
            self.env.background(),
            self.env.reply(),
            as_std_path(&path),
            callback,
        );
    }
}

/// `FileEnumerator`, the class of the C++ file, over the enumerator of the
/// simple cache.
struct FileEnumeratorImpl {
    enumerator: RefCell<SimpleFileEnumerator>,
}

impl FileEnumeratorImpl {
    fn new(enumerator: SimpleFileEnumerator) -> Self {
        Self {
            enumerator: RefCell::new(enumerator),
        }
    }
}

impl FileEnumerator for FileEnumeratorImpl {
    /// `GetNext`: up to `num_entries` entries. `end` is true when the listing
    /// ran out, and the last flag says whether the enumerator failed.
    fn get_next(
        &self,
        num_entries: u32,
        callback: Box<dyn FnOnce(Vec<FileEnumerationEntry>, bool, bool)>,
    ) {
        let mut entries = Vec::new();
        let mut end = false;
        let mut enumerator = self.enumerator.borrow_mut();
        for _ in 0..num_entries {
            match enumerator.next() {
                Some(entry) => entries.push(FileEnumerationEntry {
                    // The mojom path is a UTF-8 string, so a name that is not
                    // UTF-8 is replaced. See the differences in lib.rs.
                    path: MojoFilePath {
                        path: entry.path.to_string_lossy().into_owned(),
                    },
                    size: entry.size,
                    last_accessed: entry.last_accessed,
                    last_modified: entry.last_modified,
                }),
                None => {
                    end = true;
                    break;
                }
            }
        }
        let has_error = enumerator.has_error();
        drop(enumerator);
        callback(entries, end, has_error);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings;
    use std::cell::Cell;
    use std::io::{Read, Write};

    /// Runs each task when it is posted. The sequence of the tests is the
    /// current thread.
    struct RunNow;

    impl SequencedTaskRunner for RunNow {
        fn post_task(&self, task: Box<dyn FnOnce()>) {
            task();
        }
    }

    static RUN_NOW: RunNow = RunNow;

    /// Records the bad messages and the opened files.
    #[derive(Default)]
    struct FakeEnv {
        reports: RefCell<Vec<String>>,
        files: RefCell<Vec<fs::File>>,
    }

    impl HttpCacheBackendEnv for FakeEnv {
        fn background(&self) -> &dyn SequencedTaskRunner {
            &RUN_NOW
        }

        fn reply(&self) -> &dyn SequencedTaskRunner {
            &RUN_NOW
        }

        fn publish_file(&self, file: fs::File) -> chromium_mojom::bindings::Handle {
            let mut files = self.files.borrow_mut();
            files.push(file);
            chromium_mojom::bindings::Handle(files.len() as u64)
        }

        fn report_bad_message(&self, message: &str) {
            self.reports.borrow_mut().push(message.to_string());
        }
    }

    /// An empty directory for one test, which is removed when it is dropped.
    struct TempRoot(std::path::PathBuf);

    impl TempRoot {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("http_cache_ops_{name}_{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create the test directory");
            Self(path)
        }

        fn child(&self, name: &str) -> MojoFilePath {
            mojo(&self.0.join(name))
        }

        fn filepath(&self) -> FilePath {
            FilePath::new(self.0.as_os_str().as_bytes().to_vec())
        }
    }

    impl Drop for TempRoot {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn mojo(path: &Path) -> MojoFilePath {
        MojoFilePath {
            path: path.to_string_lossy().into_owned(),
        }
    }

    /// Runs one operation of the mojom interface and returns what its callback
    /// gave.
    fn result_of<T: 'static>(run: impl FnOnce(Box<dyn FnOnce(T)>)) -> T {
        let slot: Rc<RefCell<Option<T>>> = Rc::new(RefCell::new(None));
        let sink = slot.clone();
        run(Box::new(move |value| *sink.borrow_mut() = Some(value)));
        let value = slot.borrow_mut().take();
        value.expect("the callback ran")
    }

    /// Runs an operation whose callback takes two values, and returns them.
    fn pair_of<A: 'static, B: 'static>(run: impl FnOnce(Box<dyn FnOnce(A, B)>)) -> (A, B) {
        let slot: Rc<RefCell<Option<(A, B)>>> = Rc::new(RefCell::new(None));
        let sink = slot.clone();
        run(Box::new(move |a, b| *sink.borrow_mut() = Some((a, b))));
        let value = slot.borrow_mut().take();
        value.expect("the callback ran")
    }

    fn operations(root: &TempRoot, env: &Rc<FakeEnv>) -> HttpCacheBackendFileOperationsImpl {
        HttpCacheBackendFileOperationsImpl::new(root.filepath(), env.clone())
    }

    #[test]
    fn paths_outside_the_root_are_reported_and_refused() {
        let root = TempRoot::new("refuse");
        let env = Rc::new(FakeEnv::default());
        let ops = operations(&root, &env);

        let relative = MojoFilePath {
            path: "relative/x".to_string(),
        };
        assert!(!result_of(|done| ops.path_exists(relative, done)));

        let sibling = root.0.with_file_name("other_root");
        assert!(!result_of(|done| ops.path_exists(mojo(&sibling), done)));

        let traversal = root.child("../escape");
        assert!(!result_of(|done| ops.directory_exists(traversal, done)));

        let reports = env.reports.borrow();
        assert_eq!(reports.len(), 3);
        assert_eq!(reports[0], "PathExists: The path is not an absolute path.");
        assert_eq!(
            reports[1],
            "PathExists: The path is not in the specified area."
        );
        assert_eq!(
            reports[2],
            "DirectoryExists: The path contains a parent directory traversal attempt."
        );
    }

    #[test]
    fn directories_are_created_and_found() {
        let root = TempRoot::new("dirs");
        let env = Rc::new(FakeEnv::default());
        let ops = operations(&root, &env);
        let nested = root.child("a/b");
        assert!(result_of(|done| ops.create_directory(nested.clone(), done)));
        assert!(result_of(|done| ops.directory_exists(nested.clone(), done)));
        assert!(result_of(|done| ops.path_exists(nested.clone(), done)));
        // Creating a directory that exists succeeds.
        assert!(result_of(|done| ops.create_directory(nested, done)));
        assert!(env.reports.borrow().is_empty());
    }

    #[test]
    fn files_are_created_written_and_read_through_flags() {
        let root = TempRoot::new("files");
        let env = Rc::new(FakeEnv::default());
        let ops = operations(&root, &env);
        let file = root.child("data");

        let (opened, error) = pair_of(|done| {
            ops.open_file(
                file.clone(),
                HttpCacheBackendOpenFileFlags::kCreateAndWrite,
                done,
            )
        });
        assert!(opened.is_some());
        assert_eq!(error, FileError::OK);
        env.files.borrow_mut()[0]
            .write_all(b"hello")
            .expect("write the file");

        let (opened, error) = pair_of(|done| {
            ops.open_file(
                file.clone(),
                HttpCacheBackendOpenFileFlags::kOpenAndRead,
                done,
            )
        });
        assert!(opened.is_some());
        assert_eq!(error, FileError::OK);
        let mut text = String::new();
        env.files.borrow_mut()[1]
            .read_to_string(&mut text)
            .expect("read the file");
        assert_eq!(text, "hello");
        assert_eq!(env.files.borrow().len(), 2);
    }

    #[test]
    fn opening_reports_the_error_of_the_file_system() {
        let root = TempRoot::new("open_errors");
        let env = Rc::new(FakeEnv::default());
        let ops = operations(&root, &env);
        let file = root.child("data");
        // Reading a file that does not exist.
        let (opened, error) = pair_of(|done| {
            ops.open_file(
                file.clone(),
                HttpCacheBackendOpenFileFlags::kOpenAndRead,
                done,
            )
        });
        assert!(opened.is_none());
        assert_eq!(error, FileError::NOT_FOUND);
        // Creating a file that exists.
        fs::write(root.0.join("data"), b"x").expect("write the file");
        let (opened, error) = pair_of(|done| {
            ops.open_file(file, HttpCacheBackendOpenFileFlags::kCreateAndWrite, done)
        });
        assert!(opened.is_none());
        assert_eq!(error, FileError::EXISTS);
    }

    #[test]
    fn files_are_renamed_and_deleted() {
        let root = TempRoot::new("rename");
        let env = Rc::new(FakeEnv::default());
        let ops = operations(&root, &env);
        fs::write(root.0.join("from"), b"abc").expect("write the file");
        let error = result_of(|done| ops.rename_file(root.child("from"), root.child("to"), done));
        assert_eq!(error, FileError::OK);
        assert!(!root.0.join("from").exists());
        assert!(root.0.join("to").exists());

        assert!(result_of(|done| ops.delete_file(
            root.child("to"),
            HttpCacheBackendDeleteFileMode::kDefault,
            done
        )));
        assert!(!root.0.join("to").exists());
        // A file that is already gone counts as deleted.
        assert!(result_of(|done| ops.delete_file(
            root.child("to"),
            HttpCacheBackendDeleteFileMode::kEnsureImmediateAvailability,
            done
        )));
    }

    #[test]
    fn file_info_gives_the_size_and_kind() {
        let root = TempRoot::new("info");
        let env = Rc::new(FakeEnv::default());
        let ops = operations(&root, &env);
        fs::write(root.0.join("five"), b"12345").expect("write the file");
        let info = result_of(|done| ops.get_file_info(root.child("five"), done))
            .expect("the file has info");
        assert_eq!(info.size, 5);
        assert!(!info.is_directory);
        assert!(!info.is_symbolic_link);
        let missing = result_of(|done| ops.get_file_info(root.child("missing"), done));
        assert!(missing.is_none());
    }

    #[test]
    fn enumerator_lists_the_files_through_its_receiver() {
        let root = TempRoot::new("enumerate");
        let env = Rc::new(FakeEnv::default());
        let ops = operations(&root, &env);
        fs::write(root.0.join("one"), b"1").expect("write the file");
        fs::write(root.0.join("two"), b"22").expect("write the file");

        let queue = TaskQueue::default();
        let (remote_end, receiver_end) = bindings::pipe::<dyn FileEnumerator>(&queue);
        // The root itself, without a trailing separator: a path that differs
        // from the root is only accepted when it is below it.
        ops.enumerate_files(mojo(&root.0), receiver_end);
        let remote = remote_end.bind();
        let got = Rc::new(RefCell::new(None));
        let sink = got.clone();
        remote.call(move |enumerator| {
            enumerator.get_next(
                10,
                Box::new(move |entries, end, has_error| {
                    *sink.borrow_mut() = Some((entries.len(), end, has_error));
                }),
            );
        });
        queue.run_until_idle();
        assert_eq!(*got.borrow(), Some((2, true, false)));
    }

    #[test]
    fn factory_binds_operations_on_the_background_sequence() {
        let root = TempRoot::new("factory");
        let env = Rc::new(FakeEnv::default());
        let factory = HttpCacheBackendFileOperationsFactory::new(root.filepath(), env.clone());

        let queue = TaskQueue::default();
        let (remote_end, receiver_end) =
            bindings::pipe::<dyn HttpCacheBackendFileOperations>(&queue);
        factory.create(receiver_end);
        let remote = remote_end.bind();
        let created = Rc::new(Cell::new(false));
        let sink = created.clone();
        let nested = root.child("made");
        remote.call(move |operations| {
            operations.create_directory(nested, Box::new(move |ok| sink.set(ok)));
        });
        queue.run_until_idle();
        assert!(created.get());
        assert!(root.0.join("made").is_dir());
    }

    #[test]
    fn is_parent_compares_components_as_base_does() {
        let parent = |path: &str| FilePath::new(path.as_bytes().to_vec());
        assert!(parent("/a").is_parent(&parent("/a/b")));
        assert!(parent("/a").is_parent(&parent("//a/b")));
        assert!(parent("/a/").is_parent(&parent("/a/b")));
        assert!(parent("/").is_parent(&parent("/x")));
        // The same directory is not its own parent, and a name that only
        // starts with the parent's name is not a child.
        assert!(!parent("/a").is_parent(&parent("/a/")));
        assert!(!parent("/a").is_parent(&parent("/ab/c")));
        assert!(!parent("/").is_parent(&parent("/")));
    }

    #[test]
    fn stat_timestamps_keep_the_epoch_and_cut_to_microseconds() {
        assert_eq!(time_from_stat_timestamp(0, 0), Time::UNIX_EPOCH);
        assert!(!time_from_stat_timestamp(0, 0).is_null());
        assert_eq!(
            time_from_stat_timestamp(1, 1_500),
            Time::UNIX_EPOCH + TimeDelta::from_secs(1) + TimeDelta::from_micros(1)
        );
    }

    #[test]
    fn os_errors_map_to_file_errors_as_base_does() {
        let error = |errno: i32| io::Error::from_raw_os_error(errno);
        assert_eq!(os_error_to_file_error(&error(13)), FileError::ACCESS_DENIED);
        assert_eq!(os_error_to_file_error(&error(21)), FileError::ACCESS_DENIED);
        assert_eq!(
            os_error_to_file_error(&error(20)),
            FileError::NOT_A_DIRECTORY
        );
        assert_eq!(os_error_to_file_error(&error(5)), FileError::IO);
        assert_eq!(os_error_to_file_error(&error(28)), FileError::NO_SPACE);
        assert_eq!(os_error_to_file_error(&error(26)), FileError::IN_USE);
        assert_eq!(os_error_to_file_error(&error(2)), FileError::NOT_FOUND);
        assert_eq!(os_error_to_file_error(&error(99)), FileError::FAILED);
        assert_eq!(
            os_error_to_file_error(&io::Error::other("no number")),
            FileError::FAILED
        );
    }

    #[test]
    fn file_info_of_a_link_is_the_file_it_points_to() {
        let root = TempRoot::new("info_link");
        let env = Rc::new(FakeEnv::default());
        let ops = operations(&root, &env);
        fs::write(root.0.join("target"), b"abc").expect("write the file");
        std::os::unix::fs::symlink(root.0.join("target"), root.0.join("link"))
            .expect("make the link");
        let info = result_of(|done| ops.get_file_info(root.child("link"), done))
            .expect("the link has info");
        assert_eq!(info.size, 3);
        assert!(!info.is_symbolic_link);
    }
}
