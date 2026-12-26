// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/simple/simple_version_upgrade.{h,cc}`: upgrades the
//! file structure of the Simple Cache backend on disk. It assumes that no
//! backend operations run at the same time, so it runs when the cache is
//! initialized.
//!
//! The C++ `FakeIndexData` struct is in `simple_version_upgrade.h`. It is a
//! 64-bit magic number, then four 32-bit fields, with no padding. The port has
//! the same fields in the same order, and writes them as 24 little-endian bytes.

use std::path::Path;

use chromium_base::feature::FeatureList;
use net_base_s3::features::SHADER_DISK_CACHE_BACKEND_EXPERIMENT;
use net_base_s4::cache_type::CacheType;
use net_disk_cache_s1::basic_cache_file::FILE_ERROR_NOT_FOUND;
use net_disk_cache_s1::blockfile::file::{FLAG_OPEN, FLAG_READ, FLAG_WRITE};
use net_disk_cache_s1::simple::simple_backend_version::{
    SIMPLE_INDEX_FILE_VERSION, SIMPLE_VERSION,
};
use net_disk_cache_s2::simple_entry_format::SIMPLE_INITIAL_MAGIC_NUMBER;
use net_http_s4::cache_file::CacheFile;
use net_http_s4::disk_cache::{BackendFileOperations, DeleteFileMode, FileError};

/// `base::File::FLAG_CREATE`. It is not in the `blockfile::file` module, which
/// has the flags that the block files use.
const FLAG_CREATE: u32 = 1 << 1;

/// The version that cannot be upgraded any more: a cache below it is dropped.
/// `kMinVersionAbleToUpgrade`.
const MIN_VERSION_ABLE_TO_UPGRADE: u32 = 8;

/// `kFakeIndexFileName`.
const FAKE_INDEX_FILE_NAME: &str = "index";
/// `kIndexDirName`.
const INDEX_DIR_NAME: &str = "index-dir";
/// `kIndexFileName`.
const INDEX_FILE_NAME: &str = "the-real-index";

/// `kSimpleShaderCacheExperimentWiped`: the value stored in
/// `FakeIndexData::experiment_type` to record that a `SHADER_CACHE` directory
/// has already been wiped for `kShaderDiskCacheBackendExperiment`.
const SIMPLE_SHADER_CACHE_EXPERIMENT_WIPED: u32 = 3;

/// The size of [`FakeIndexData`] on disk.
pub const FAKE_INDEX_DATA_SIZE: usize = 8 + 4 + 4 + 4 + 4;

/// `disk_cache::FakeIndexData`: the header of the "fake index" file, which tells
/// the cache backends apart. See [`FAKE_INDEX_DATA_SIZE`] for its layout.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FakeIndexData {
    pub initial_magic_number: u64,
    pub version: u32,
    pub experiment_type: u32,
    pub zero2: u32,
    pub encryption_status: u32,
}

impl FakeIndexData {
    /// The on-disk bytes, in little-endian order.
    pub fn to_bytes(&self) -> [u8; FAKE_INDEX_DATA_SIZE] {
        let mut out = [0u8; FAKE_INDEX_DATA_SIZE];
        out[0..8].copy_from_slice(&self.initial_magic_number.to_le_bytes());
        out[8..12].copy_from_slice(&self.version.to_le_bytes());
        out[12..16].copy_from_slice(&self.experiment_type.to_le_bytes());
        out[16..20].copy_from_slice(&self.zero2.to_le_bytes());
        out[20..24].copy_from_slice(&self.encryption_status.to_le_bytes());
        out
    }

    /// Reads the fields from their on-disk bytes.
    pub fn from_bytes(bytes: &[u8; FAKE_INDEX_DATA_SIZE]) -> Self {
        let word = |start: usize| -> [u8; 4] {
            let mut out = [0u8; 4];
            out.copy_from_slice(&bytes[start..start + 4]);
            out
        };
        let mut magic = [0u8; 8];
        magic.copy_from_slice(&bytes[0..8]);
        Self {
            initial_magic_number: u64::from_le_bytes(magic),
            version: u32::from_le_bytes(word(8)),
            experiment_type: u32::from_le_bytes(word(12)),
            zero2: u32::from_le_bytes(word(16)),
            encryption_status: u32::from_le_bytes(word(20)),
        }
    }
}

/// `SimpleCacheConsistencyResult`. The values are persisted to logs, so they
/// are not renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum SimpleCacheConsistencyResult {
    Ok = 0,
    CreateDirectoryFailed = 1,
    BadFakeIndexFile = 2,
    BadInitialMagicNumber = 3,
    VersionTooOld = 4,
    VersionFromTheFuture = 5,
    BadZeroCheck = 6,
    UpgradeIndexV5V6Failed = 7,
    WriteFakeIndexFileFailed = 8,
    ReplaceFileFailed = 9,
    BadFakeIndexReadSize = 10,
    EncryptionStatusMismatch = 11,
    OkCreated = 12,
    OkNoUpgrade = 13,
    OkUpgraded = 14,
}

impl SimpleCacheConsistencyResult {
    /// `kMaxValue`: the last value of the enum.
    pub const MAX_VALUE: SimpleCacheConsistencyResult = SimpleCacheConsistencyResult::OkUpgraded;
}

/// `IsOK(result)`: true if the cache can be used, after the upgrade.
pub fn is_ok(result: SimpleCacheConsistencyResult) -> bool {
    match result {
        SimpleCacheConsistencyResult::OkCreated
        | SimpleCacheConsistencyResult::OkNoUpgrade
        | SimpleCacheConsistencyResult::OkUpgraded => true,
        SimpleCacheConsistencyResult::Ok
        | SimpleCacheConsistencyResult::CreateDirectoryFailed
        | SimpleCacheConsistencyResult::BadFakeIndexFile
        | SimpleCacheConsistencyResult::BadInitialMagicNumber
        | SimpleCacheConsistencyResult::VersionTooOld
        | SimpleCacheConsistencyResult::VersionFromTheFuture
        | SimpleCacheConsistencyResult::BadZeroCheck
        | SimpleCacheConsistencyResult::UpgradeIndexV5V6Failed
        | SimpleCacheConsistencyResult::WriteFakeIndexFileFailed
        | SimpleCacheConsistencyResult::ReplaceFileFailed
        | SimpleCacheConsistencyResult::BadFakeIndexReadSize
        | SimpleCacheConsistencyResult::EncryptionStatusMismatch => false,
    }
}

/// `GetExpectedExperimentValue(cache_type)`: the experiment value that the
/// fake index must have for this cache type.
fn get_expected_experiment_value(features: &FeatureList, cache_type: CacheType) -> u32 {
    if cache_type == CacheType::ShaderCache
        && features.is_enabled(&SHADER_DISK_CACHE_BACKEND_EXPERIMENT)
    {
        return SIMPLE_SHADER_CACHE_EXPERIMENT_WIPED;
    }
    0
}

/// `WriteFakeIndexFile(file_operations, file_name, experiment_value)`: creates
/// the fake index file with the current version. Returns false on failure.
fn write_fake_index_file(
    file_operations: &mut dyn BackendFileOperations,
    file_name: &Path,
    experiment_value: u32,
) -> bool {
    let mut file: Box<dyn CacheFile> =
        file_operations.open_file(file_name, FLAG_CREATE | FLAG_WRITE);
    if !file.is_valid() {
        return false;
    }

    let file_contents = FakeIndexData {
        initial_magic_number: SIMPLE_INITIAL_MAGIC_NUMBER,
        version: SIMPLE_VERSION,
        experiment_type: experiment_value,
        zero2: 0,
        encryption_status: if file_operations.is_encrypted() { 1 } else { 0 },
    };

    // LOG(ERROR) "Failed to write fake index file" is not ported.
    file.write_and_check(0, &file_contents.to_bytes())
}

/// `base::DeleteFile(path)`. The non-recursive delete: a directory must be
/// empty. A path that does not exist counts as deleted, as on POSIX in Chromium.
fn base_delete_file(path: &Path) -> bool {
    delete_path(path, false)
}

/// `base::DeletePathRecursively(path)`.
fn base_delete_path_recursively(path: &Path) -> bool {
    delete_path(path, true)
}

fn delete_path(path: &Path, recursive: bool) -> bool {
    let metadata = match std::fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        // Only ENOENT counts as success: C++ returns any other errno, ENOTDIR
        // included, as a failure.
        Err(error) => return error.kind() == std::io::ErrorKind::NotFound,
    };
    if metadata.is_dir() {
        if recursive {
            std::fs::remove_dir_all(path).is_ok()
        } else {
            std::fs::remove_dir(path).is_ok()
        }
    } else {
        std::fs::remove_file(path).is_ok()
    }
}

/// `UpgradeSimpleCacheOnDisk(file_operations, path, cache_type)`: does all the
/// disk IO needed to upgrade the cache structure, if it is needed. Returns
/// `Ok*` if no error was found and every transition succeeded. If this function
/// fails, nothing is left to do other than dropping the whole cache directory.
///
/// `features` gives the value of the experiment feature, which the C++ reads
/// from the global feature list.
pub fn upgrade_simple_cache_on_disk(
    file_operations: &mut dyn BackendFileOperations,
    path: &Path,
    cache_type: CacheType,
    features: &FeatureList,
) -> SimpleCacheConsistencyResult {
    // There is a convention among disk cache backends: looking at the magic in
    // the file "index" it should be sufficient to determine if the cache belongs
    // to the currently running backend. The Simple Backend stores its index in
    // the file "the-real-index" (see simple_index_file.cc) and the file "index"
    // only signifies presence of the implementation's magic and version. There
    // are two reasons for that:
    // 1. Absence of the index is itself not a fatal error in the Simple Backend.
    // 2. The Simple Backend has pickled file format for the index making it hacky
    //    to have the magic in the right place.
    let fake_index = path.join(FAKE_INDEX_FILE_NAME);
    let mut fake_index_file = file_operations.open_file(&fake_index, FLAG_OPEN | FLAG_READ);
    let expected_experiment = get_expected_experiment_value(features, cache_type);

    if !fake_index_file.is_valid() {
        if fake_index_file.error_details() == FILE_ERROR_NOT_FOUND {
            if !write_fake_index_file(file_operations, &fake_index, expected_experiment) {
                file_operations.delete_file(&fake_index, DeleteFileMode::Default);
                // LOG(ERROR) "Failed to write a new fake index." is not ported.
                return SimpleCacheConsistencyResult::WriteFakeIndexFileFailed;
            }
            return SimpleCacheConsistencyResult::OkCreated;
        }
        return SimpleCacheConsistencyResult::BadFakeIndexFile;
    }

    let mut header_bytes = [0u8; FAKE_INDEX_DATA_SIZE];
    if !fake_index_file.read_and_check(0, &mut header_bytes) {
        // LOG(ERROR) "has wrong size." is not ported.
        return SimpleCacheConsistencyResult::BadFakeIndexReadSize;
    }
    let file_header = FakeIndexData::from_bytes(&header_bytes);
    if file_header.initial_magic_number != SIMPLE_INITIAL_MAGIC_NUMBER {
        // LOG(ERROR) "has wrong magic number." is not ported.
        return SimpleCacheConsistencyResult::BadInitialMagicNumber;
    }
    drop(fake_index_file);

    let mut version_from = file_header.version;
    if version_from < MIN_VERSION_ABLE_TO_UPGRADE {
        // LOG(ERROR) "is too old." is not ported.
        return SimpleCacheConsistencyResult::VersionTooOld;
    }

    if version_from > SIMPLE_VERSION {
        // LOG(ERROR) "is from the future." is not ported.
        return SimpleCacheConsistencyResult::VersionFromTheFuture;
    }

    if file_header.experiment_type != expected_experiment || file_header.zero2 != 0 {
        // LOG(WARNING) "Rebuilding cache due to experiment change" is not ported.
        return SimpleCacheConsistencyResult::BadZeroCheck;
    }

    if file_header.encryption_status != u32::from(file_operations.is_encrypted()) {
        // LOG(WARNING) "Rebuilding cache due to encryption status change" is not
        // ported.
        return SimpleCacheConsistencyResult::EncryptionStatusMismatch;
    }

    let new_fake_index_needed = version_from != SIMPLE_VERSION;

    // There should be one upgrade routine here for each incremental upgrade
    // starting at kMinVersionAbleToUpgrade.
    const _: () = assert!(
        MIN_VERSION_ABLE_TO_UPGRADE == 8,
        "upgrade routines don't match"
    );
    debug_assert!(MIN_VERSION_ABLE_TO_UPGRADE <= version_from);
    if version_from == 8 {
        // Likewise, V8 -> V9 is handled entirely by the index reader.
        version_from += 1;
    }

    debug_assert_eq!(SIMPLE_INDEX_FILE_VERSION, version_from);

    if !new_fake_index_needed {
        return SimpleCacheConsistencyResult::OkNoUpgrade;
    }

    let temp_fake_index = path.join("upgrade-index");
    if !write_fake_index_file(file_operations, &temp_fake_index, expected_experiment) {
        file_operations.delete_file(&temp_fake_index, DeleteFileMode::Default);
        // LOG(ERROR) "Failed to write a new fake index." and
        // LogMessageFailedUpgradeFromVersion are not ported.
        return SimpleCacheConsistencyResult::WriteFakeIndexFileFailed;
    }
    let mut error = FileError(0);
    if !file_operations.replace_file(&temp_fake_index, &fake_index, &mut error) {
        // LOG(ERROR) "Failed to replace the fake index." is not ported.
        return SimpleCacheConsistencyResult::ReplaceFileFailed;
    }
    SimpleCacheConsistencyResult::OkUpgraded
}

/// `DeleteIndexFilesIfCacheIsEmpty(path)`: if the directory holds nothing but
/// the index files, deletes them. Returns true if any of them was deleted.
///
/// The directory is read with `std::fs`, as the C++ reads it with
/// `base::FileEnumerator`. A directory that cannot be read has no entries, as
/// the C++ enumerator reports none.
pub fn delete_index_files_if_cache_is_empty(path: &Path) -> bool {
    let fake_index = path.join(FAKE_INDEX_FILE_NAME);
    let index_dir = path.join(INDEX_DIR_NAME);
    // The newer schema versions have the real index in the index directory.
    // Older versions, however, had a real index file in the same directory.
    let legacy_index_file = path.join(INDEX_FILE_NAME);

    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            let name = entry.path();
            if name == fake_index || name == index_dir || name == legacy_index_file {
                continue;
            }
            return false;
        }
    }

    let deleted_fake_index = base_delete_file(&fake_index);
    let deleted_index_dir = base_delete_path_recursively(&index_dir);
    let deleted_legacy_index_file = base_delete_file(&legacy_index_file);
    deleted_fake_index || deleted_index_dir || deleted_legacy_index_file
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::rc::Rc;
    use std::sync::atomic::{AtomicU32, Ordering};

    use chromium_base::feature::FeatureList;
    use net_base_s4::cache_type::CacheType;
    use net_disk_cache_s1::basic_cache_file::BasicCacheFile;
    use net_disk_cache_s1::blockfile::file::FLAG_WRITE;
    use net_disk_cache_s1::cache_util::cleanup_directory_sync;
    use net_disk_cache_s1::simple::simple_backend_version::SIMPLE_VERSION;
    use net_disk_cache_s2::simple_entry_format::SIMPLE_INITIAL_MAGIC_NUMBER;
    use net_http_s4::cache_file::CacheFile;
    use net_http_s4::disk_cache::{
        BackendFileOperations, DeleteFileMode, FileEnumerationEntry, FileEnumerator, FileError,
        FileInfo, FileSystem, SimpleFileEnumerator, TrivialFileOperations,
        UnboundBackendFileOperations,
    };
    use net_http_s4::external::{OnceClosure, SequencedTaskRunner};

    use super::{
        base_delete_file, delete_index_files_if_cache_is_empty, upgrade_simple_cache_on_disk,
        FakeIndexData, SimpleCacheConsistencyResult, FAKE_INDEX_DATA_SIZE, FLAG_CREATE,
    };

    /// `kFakeIndexFileName`, the name of the fake index in the tests.
    const FAKE_INDEX_FILE_NAME: &str = "index";
    /// `kIndexDirName`.
    const INDEX_DIR_NAME: &str = "index-dir";
    /// `kIndexFileName`.
    const INDEX_FILE_NAME: &str = "the-real-index";

    /// The `SequencedTaskRunner` of the tests: runs each task when it is posted.
    struct InlineRunner;

    impl SequencedTaskRunner for InlineRunner {
        fn post_task(&self, task: OnceClosure) {
            task();
        }
    }

    /// The file system of the tests, over the real one.
    struct OsFileSystem;

    impl FileSystem for OsFileSystem {
        fn create_directory(&self, path: &Path) -> bool {
            std::fs::create_dir_all(path).is_ok()
        }

        fn path_exists(&self, path: &Path) -> bool {
            std::fs::metadata(path).is_ok()
        }

        fn directory_exists(&self, path: &Path) -> bool {
            std::fs::metadata(path).is_ok_and(|metadata| metadata.is_dir())
        }

        fn open_file(&self, path: &Path, flags: u32) -> Box<dyn CacheFile> {
            let write = flags & FLAG_WRITE != 0;
            let mut options = std::fs::OpenOptions::new();
            options.read(true).write(write);
            if flags & FLAG_CREATE != 0 {
                options.create_new(true);
            }
            Box::new(BasicCacheFile::new(options.open(path)))
        }

        fn delete_file(&self, path: &Path) -> bool {
            base_delete_file(path)
        }

        fn simple_cache_delete_file(&self, path: &Path) -> bool {
            base_delete_file(path)
        }

        fn replace_file(&self, from_path: &Path, to_path: &Path, error: &mut FileError) -> bool {
            match std::fs::rename(from_path, to_path) {
                Ok(()) => true,
                Err(_) => {
                    *error = FileError(-1);
                    false
                }
            }
        }

        fn get_file_info(&self, path: &Path) -> Option<FileInfo> {
            let file = std::fs::OpenOptions::new().read(true).open(path);
            let mut cache_file = BasicCacheFile::new(file);
            let mut info = FileInfo::default();
            cache_file.get_info(&mut info).then_some(info)
        }

        fn enumerate_files(&self, path: &Path) -> Box<dyn SimpleFileEnumerator> {
            let mut paths: Vec<PathBuf> = std::fs::read_dir(path)
                .map(|entries| {
                    entries
                        .map_while(Result::ok)
                        .map(|entry| entry.path())
                        .collect()
                })
                .unwrap_or_default();
            paths.reverse();
            Box::new(Listing { paths })
        }

        fn cleanup_directory(&self, path: &Path, callback: Box<dyn FnOnce(bool)>) {
            callback(cleanup_directory_sync(&InlineRunner, path));
        }
    }

    /// The entries of a directory listing, for `enumerate_files`.
    struct Listing {
        paths: Vec<PathBuf>,
    }

    impl SimpleFileEnumerator for Listing {
        fn next(&mut self) -> Option<FileEnumerationEntry> {
            let path = self.paths.pop()?;
            let size = std::fs::metadata(&path)
                .map(|metadata| metadata.len())
                .unwrap_or(0);
            Some(FileEnumerationEntry::new(
                path,
                i64::try_from(size).unwrap_or(i64::MAX),
                Default::default(),
                Default::default(),
            ))
        }

        fn has_error(&self) -> bool {
            false
        }
    }

    /// A `TrivialFileOperations` over the real file system.
    fn trivial_file_operations() -> TrivialFileOperations {
        TrivialFileOperations::new(Rc::new(OsFileSystem), Rc::new(InlineRunner))
    }

    /// A temporary directory that is removed when the test ends.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static COUNTER: AtomicU32 = AtomicU32::new(0);
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or(0);
            let name = format!(
                "simple_version_upgrade_{}_{}_{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed),
                nanos
            );
            let path = std::env::temp_dir().join(name);
            std::fs::create_dir_all(&path).expect("create temp dir");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The `BackendFileOperations` of the test. It is `TrivialFileOperations`,
    /// with the encryption status set by the test.
    struct TestFileOperations {
        inner: TrivialFileOperations,
        is_encrypted: bool,
    }

    impl TestFileOperations {
        fn new(is_encrypted: bool) -> Self {
            Self {
                inner: trivial_file_operations(),
                is_encrypted,
            }
        }
    }

    impl BackendFileOperations for TestFileOperations {
        fn create_directory(&mut self, path: &Path) -> bool {
            self.inner.create_directory(path)
        }

        fn path_exists(&mut self, path: &Path) -> bool {
            self.inner.path_exists(path)
        }

        fn directory_exists(&mut self, path: &Path) -> bool {
            self.inner.directory_exists(path)
        }

        fn open_file(&mut self, path: &Path, flags: u32) -> Box<dyn CacheFile> {
            self.inner.open_file(path, flags)
        }

        fn delete_file(&mut self, path: &Path, mode: DeleteFileMode) -> bool {
            self.inner.delete_file(path, mode)
        }

        fn replace_file(
            &mut self,
            from_path: &Path,
            to_path: &Path,
            error: &mut FileError,
        ) -> bool {
            self.inner.replace_file(from_path, to_path, error)
        }

        fn get_file_info(&mut self, path: &Path) -> Option<FileInfo> {
            self.inner.get_file_info(path)
        }

        fn enumerate_files(&mut self, path: &Path) -> Box<dyn FileEnumerator> {
            self.inner.enumerate_files(path)
        }

        fn cleanup_directory(&mut self, path: &Path, callback: Box<dyn FnOnce(bool)>) {
            self.inner.cleanup_directory(path, callback)
        }

        fn unbind(&mut self) -> Box<dyn UnboundBackendFileOperations> {
            self.inner.unbind()
        }

        fn is_encrypted(&self) -> bool {
            self.is_encrypted
        }
    }

    /// Writes the fake index of the test, with `data`.
    fn write_fake_index(dir: &Path, data: &FakeIndexData) {
        std::fs::write(dir.join(FAKE_INDEX_FILE_NAME), data.to_bytes()).expect("write index");
    }

    fn fake_index_data(version: u32, experiment_type: u32, zero2: u32) -> FakeIndexData {
        FakeIndexData {
            initial_magic_number: SIMPLE_INITIAL_MAGIC_NUMBER,
            version,
            experiment_type,
            zero2,
            encryption_status: 0,
        }
    }

    #[test]
    fn delete_file_counts_only_a_missing_path_as_deleted() {
        let cache_dir = TempDir::new();
        let plain = cache_dir.path().join("plain");
        std::fs::write(&plain, "data").expect("write");
        // A missing path is already deleted.
        assert!(base_delete_file(&cache_dir.path().join("missing")));
        // A path below a regular file gives ENOTDIR, which is a failure.
        assert!(!base_delete_file(&plain.join("child")));
        assert!(plain.exists());
    }

    #[test]
    fn fails_to_migrate_backwards() {
        let cache_dir = TempDir::new();
        let data = fake_index_data(100500, 0, 0);
        write_fake_index(cache_dir.path(), &data);

        let mut file_operations = trivial_file_operations();
        assert_eq!(
            SimpleCacheConsistencyResult::VersionFromTheFuture,
            upgrade_simple_cache_on_disk(
                &mut file_operations,
                cache_dir.path(),
                CacheType::DiskCache,
                &FeatureList::default(),
            )
        );
    }

    #[test]
    fn experiment_back_to_default() {
        let cache_dir = TempDir::new();
        write_fake_index(cache_dir.path(), &fake_index_data(SIMPLE_VERSION, 2, 4));

        let mut file_operations = trivial_file_operations();
        // The cache needs to transition from a deprecated experiment back to not
        // having one.
        assert_eq!(
            SimpleCacheConsistencyResult::BadZeroCheck,
            upgrade_simple_cache_on_disk(
                &mut file_operations,
                cache_dir.path(),
                CacheType::DiskCache,
                &FeatureList::default(),
            )
        );
    }

    #[test]
    fn writes_encryption_status_to_fake_index_file() {
        let cache_dir = TempDir::new();
        let fake_index_path = cache_dir.path().join(FAKE_INDEX_FILE_NAME);

        let mut file_operations = TestFileOperations::new(true);
        assert_eq!(
            SimpleCacheConsistencyResult::OkCreated,
            upgrade_simple_cache_on_disk(
                &mut file_operations,
                cache_dir.path(),
                CacheType::DiskCache,
                &FeatureList::default(),
            )
        );

        let bytes = std::fs::read(&fake_index_path).expect("read fake index");
        let array: [u8; FAKE_INDEX_DATA_SIZE] = bytes.as_slice().try_into().expect("24 bytes");
        let data = FakeIndexData::from_bytes(&array);
        assert_eq!(1, data.encryption_status);
        assert_eq!(SIMPLE_VERSION, data.version);
    }

    #[test]
    fn no_upgrade_needed() {
        let cache_dir = TempDir::new();
        // Create a fake index file with current version.
        write_fake_index(cache_dir.path(), &fake_index_data(SIMPLE_VERSION, 0, 0));

        let mut file_operations = trivial_file_operations();
        assert_eq!(
            SimpleCacheConsistencyResult::OkNoUpgrade,
            upgrade_simple_cache_on_disk(
                &mut file_operations,
                cache_dir.path(),
                CacheType::DiskCache,
                &FeatureList::default(),
            )
        );
    }

    #[test]
    fn encryption_status_mismatch() {
        let run_and_check = |cache_encrypted_status: u32, backend_is_encrypted: bool| {
            let cache_dir = TempDir::new();
            // Create a fake index file with the specified encryption status.
            let mut data = fake_index_data(SIMPLE_VERSION, 0, 0);
            data.encryption_status = cache_encrypted_status;
            write_fake_index(cache_dir.path(), &data);

            // Simulate opening the cache with a backend of a different encryption
            // status.
            let mut file_operations = TestFileOperations::new(backend_is_encrypted);
            assert_eq!(
                SimpleCacheConsistencyResult::EncryptionStatusMismatch,
                upgrade_simple_cache_on_disk(
                    &mut file_operations,
                    cache_dir.path(),
                    CacheType::DiskCache,
                    &FeatureList::default(),
                )
            );
        };
        run_and_check(0, true);
        run_and_check(1, false);
    }

    #[test]
    fn fake_index_version_gets_updated() {
        let cache_dir = TempDir::new();
        // The version 8 fake index file.
        write_fake_index(cache_dir.path(), &fake_index_data(8, 0, 0));
        let index_file = cache_dir.path().join(INDEX_FILE_NAME);
        std::fs::write(&index_file, "incorrectly serialized data").expect("write index file");

        let mut file_operations = trivial_file_operations();
        // Upgrade.
        assert_eq!(
            SimpleCacheConsistencyResult::OkUpgraded,
            upgrade_simple_cache_on_disk(
                &mut file_operations,
                cache_dir.path(),
                CacheType::DiskCache,
                &FeatureList::default(),
            )
        );

        // Check that the version in the fake index file is updated.
        let bytes =
            std::fs::read(cache_dir.path().join(FAKE_INDEX_FILE_NAME)).expect("read fake index");
        assert_eq!(FAKE_INDEX_DATA_SIZE, bytes.len());
        let array: [u8; FAKE_INDEX_DATA_SIZE] = bytes.as_slice().try_into().expect("24 bytes");
        let header = FakeIndexData::from_bytes(&array);
        assert_eq!(SIMPLE_VERSION, header.version);
        assert_eq!(SIMPLE_INITIAL_MAGIC_NUMBER, header.initial_magic_number);
    }

    #[test]
    fn delete_all_index_files_when_cache_is_empty() {
        let corrupt_data = "corrupt";
        let cache_dir = TempDir::new();
        let cache_path = cache_dir.path();
        std::fs::write(cache_path.join(FAKE_INDEX_FILE_NAME), corrupt_data).expect("write");
        let index_path = cache_path.join(INDEX_DIR_NAME);
        std::fs::create_dir(&index_path).expect("create index dir");
        std::fs::write(index_path.join(INDEX_FILE_NAME), corrupt_data).expect("write");

        assert!(delete_index_files_if_cache_is_empty(cache_path));
        assert!(cache_path.exists());
        let remaining = std::fs::read_dir(cache_path).expect("read dir").count();
        assert_eq!(0, remaining);
    }

    #[test]
    fn does_not_delete_index_files_when_cache_is_not_empty() {
        let corrupt_data = "corrupt";
        let cache_dir = TempDir::new();
        let cache_path = cache_dir.path();
        let fake_index = cache_path.join(FAKE_INDEX_FILE_NAME);
        std::fs::write(&fake_index, corrupt_data).expect("write");
        let index_path = cache_path.join(INDEX_DIR_NAME);
        std::fs::create_dir(&index_path).expect("create index dir");
        let index = index_path.join(INDEX_FILE_NAME);
        std::fs::write(&index, corrupt_data).expect("write");
        let entry_file = cache_path.join("01234567_0");
        std::fs::write(&entry_file, corrupt_data).expect("write");

        assert!(!delete_index_files_if_cache_is_empty(cache_path));
        assert!(cache_path.exists());
        assert!(fake_index.exists());
        assert!(index_path.exists());
        assert!(index.exists());
        assert!(entry_file.exists());
    }
}
