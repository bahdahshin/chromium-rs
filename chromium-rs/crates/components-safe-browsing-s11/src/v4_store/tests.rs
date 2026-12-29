// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/browser/db/v4_store_unittest.cc`.
//!
//! The fixture is `V4StoreTest`. The tests are in the modules below, grouped as
//! the C++ file groups them. They reach the private state of the store as the
//! C++ tests reach the protected and private members.

mod checksum;
mod extension;
mod hash_lookup;
mod merge;
mod migration;
mod read;
mod rice;
mod update;

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use chromium_proto::components::safe_browsing::core::browser::db::safebrowsing::{
    Checksum, FetchThreatListUpdatesResponse_ListUpdateResponse_ResponseType as ResponseType,
    PlatformType,
};
use chromium_proto::components::safe_browsing::core::browser::db::v4_store::{
    HashFile, V4StoreFileFormat,
};
use chromium_proto::components::safe_browsing::core::common::proto::v5_store::{
    Checksum as V5Checksum, ListDetails, V5HashFile, V5StoreFileFormat,
};
use chromium_proto::wire::Message;
use components_safe_browsing_s6::histograms::histograms;
use components_safe_browsing_s6::sb_store::{
    SbStore, SbStorePtr, SbUpdateResponse, UpdatedStoreReadyCallback,
};
use components_safe_browsing_s6::task_runner::{current_default, SequencedTaskRunner};
use crypto_s1::reference::ReferencePrimitives;

use super::*;

/// A directory that is unique to one test, and removed when the test ends.
pub(super) struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("v4_store_unittest_{}_{unique}", std::process::id()));
        let _ignored = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("the test directory can be created");
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ignored = fs::remove_dir_all(&self.0);
    }
}

/// `V4StoreTest`: the store files of one test, in a fresh directory.
pub(super) struct V4StoreTest {
    _dir: TempDir,
    pub(super) store_path: PathBuf,
    pub(super) v5_store_path: PathBuf,
    /// `updated_store_`: the store that the last `ApplyUpdate` callback gave.
    pub(super) updated_store: Rc<RefCell<Option<SbStorePtr>>>,
    pub(super) updated_store_ready_count: Rc<RefCell<usize>>,
}

impl V4StoreTest {
    /// `SetUp()`: a fresh directory, with the store file and the V5 store file
    /// in it.
    pub(super) fn new() -> Self {
        let dir = TempDir::new();
        let store_path = dir.0.join("V4StoreTest.store");
        let v5_store_path = dir.0.join("V4StoreTest_v5.store");
        Self {
            _dir: dir,
            store_path,
            v5_store_path,
            updated_store: Rc::new(RefCell::new(None)),
            updated_store_ready_count: Rc::new(RefCell::new(0)),
        }
    }

    /// `task_runner()`: the sequence of the test thread.
    pub(super) fn task_runner(&self) -> Rc<dyn SequencedTaskRunner> {
        current_default()
    }

    /// The store with the given settings, as the C++ constructor builds it with a
    /// file size of 0.
    pub(super) fn store(
        &self,
        v5_prefix_size: PrefixSize,
        is_eligible_for_migration: bool,
        is_extensions_blocklist: bool,
    ) -> V4Store {
        V4Store::new(
            Rc::new(ReferencePrimitives),
            self.task_runner(),
            &self.store_path,
            v5_prefix_size,
            is_eligible_for_migration,
            is_extensions_blocklist,
            0,
        )
    }

    /// `WriteFileFormatProtoToFile(magic, version, response)`: writes a V4 store
    /// file with the given header and optional response.
    pub(super) fn write_file_format_proto_to_file(
        &self,
        magic: u32,
        version: u32,
        response: Option<&ListUpdateResponse>,
    ) {
        let file_format = V4StoreFileFormat {
            magic_number: Some(magic),
            version_number: Some(version),
            list_update_response: response.cloned(),
            hash_files: Vec::new(),
            unknown_fields: Vec::new(),
        };
        fs::write(&self.store_path, file_format.encode())
            .expect("the test store file can be written");
    }

    /// `WriteV5FileFormatProtoToFile(magic, file_version, details)`: writes a V5
    /// store file with the given header and optional details.
    pub(super) fn write_v5_file_format_proto_to_file(
        &self,
        magic: u32,
        file_version: u32,
        details: Option<ListDetails>,
    ) {
        let file_format = V5StoreFileFormat {
            magic_number: Some(magic),
            file_version: Some(file_version),
            list_details: details,
            unknown_fields: Vec::new(),
        };
        fs::write(&self.v5_store_path, file_format.encode())
            .expect("the test V5 store file can be written");
    }

    /// `base::WriteFile(v5_store_path_, file_format.SerializeAsString())`.
    pub(super) fn write_v5_store(&self, file_format: &V5StoreFileFormat) {
        fs::write(&self.v5_store_path, file_format.encode())
            .expect("the test V5 store file can be written");
    }

    /// `base::WriteFile(v5_store_path_.AddExtensionASCII(extension), data)`.
    pub(super) fn write_v5_hash(&self, extension: &str, data: &[u8]) {
        fs::write(self.v5_path(extension), data).expect("the test V5 hash file can be written");
    }

    /// `v5_store_path_.AddExtensionASCII(extension)`.
    pub(super) fn v5_path(&self, extension: &str) -> PathBuf {
        add_extension(&self.v5_store_path, extension)
    }

    /// `store_path_.AddExtensionASCII(extension)`.
    pub(super) fn v4_path(&self, extension: &str) -> PathBuf {
        add_extension(&self.store_path, extension)
    }

    /// Writes a V4 store file with the given contents, as the C++ tests write
    /// `file_format.SerializeAsString()` to the store path.
    pub(super) fn write_v4_file(&self, file_format: &V4StoreFileFormat) {
        fs::write(&self.store_path, file_format.encode())
            .expect("the test store file can be written");
    }

    /// A store with the given store path, as `V4Store(task_runner(), path, ...)`.
    pub(super) fn store_at(&self, store_path: &Path) -> V4Store {
        V4Store::new(
            Rc::new(ReferencePrimitives),
            self.task_runner(),
            store_path,
            4,
            true,
            false,
            0,
        )
    }

    /// The directory of the test, which is not a store file.
    pub(super) fn dir(&self) -> &Path {
        &self._dir.0
    }

    /// `ExpectUniqueSample` of `base::HistogramTester`: exactly one sample, with
    /// this value, was recorded for `name`.
    pub(super) fn expect_unique_sample(name: &str, sample: i64) {
        assert_eq!(
            histograms().samples(name),
            vec![sample],
            "histogram {name} has the samples of one value"
        );
    }

    /// `ApplyUpdate` with a response that is FULL_UPDATE or PARTIAL_UPDATE,
    /// with a `test_state` state and an all-zero checksum, then runs the posted
    /// callback. The callback checks that no store is returned when
    /// `expect_store` is false.
    pub(super) fn apply_update_and_wait(&self, store: &mut V4Store, response: ListUpdateResponse) {
        let sb_response = Box::new(SbUpdateResponse {
            v4_response: Some(Box::new(response)),
            v5_response: None,
        });
        let slot = self.updated_store.clone();
        let count = self.updated_store_ready_count.clone();
        let callback: UpdatedStoreReadyCallback = Box::new(move |store: Option<SbStorePtr>| {
            *count.borrow_mut() += 1;
            *slot.borrow_mut() = store;
        });
        store.apply_update(sb_response, self.task_runner(), callback);
        self.task_runner().flush_for_testing();
    }

    /// `ApplyUpdateAndVerifyCategory`: applies an update, then checks the update
    /// category samples that this update recorded. The samples recorded before
    /// the call are not checked, as the C++ `HistogramTester` of the call does not
    /// see them.
    pub(super) fn apply_update_and_verify_category(
        &self,
        store: &mut V4Store,
        is_partial_update: bool,
        expected_category: SafeBrowsingUpdateCategory,
    ) {
        const NAMES: [&str; 4] = [
            "SafeBrowsing.V4Update.Category",
            "SafeBrowsing.V4Update.Category.V4StoreTest",
            "SafeBrowsing.SBUpdate.Category",
            "SafeBrowsing.SBUpdate.Category.V4StoreTest",
        ];
        let before: Vec<usize> = NAMES.iter().map(|name| histograms().total(name)).collect();
        let response = ListUpdateResponse {
            response_type: Some(if is_partial_update {
                ResponseType::PARTIAL_UPDATE
            } else {
                ResponseType::FULL_UPDATE
            }),
            new_client_state: Some(b"test_state".to_vec()),
            checksum: Some(Checksum {
                sha256: Some(vec![0; SHA256_SIZE]),
                unknown_fields: Vec::new(),
            }),
            ..ListUpdateResponse::default()
        };
        let callbacks_before = *self.updated_store_ready_count.borrow();
        self.apply_update_and_wait(store, response);
        assert_eq!(
            *self.updated_store_ready_count.borrow(),
            callbacks_before + 1
        );
        assert!(self.updated_store.borrow().is_none());

        for (name, count) in NAMES.iter().zip(before) {
            assert_eq!(
                vec![expected_category as i64],
                histograms().samples(name)[count..].to_vec(),
                "histogram {name} has one new sample"
            );
        }
    }
}

/// A file with this hash file entry, for the V4 store file format tests.
pub(super) fn hash_file(prefix_size: i32, extension: &str, file_size: u64) -> HashFile {
    HashFile {
        prefix_size: Some(prefix_size),
        extension: Some(extension.to_owned()),
        file_size: Some(file_size),
        unknown_fields: Vec::new(),
    }
}

/// A V5 hash file entry, for the V5 store file format tests.
pub(super) fn v5_hash_file(extension: &str, file_size: u64) -> V5HashFile {
    V5HashFile {
        extension: Some(extension.to_owned()),
        file_size: Some(file_size),
        unknown_fields: Vec::new(),
    }
}

/// A FULL_UPDATE response for the Linux platform, with no entries.
pub(super) fn full_update_response() -> ListUpdateResponse {
    ListUpdateResponse {
        platform_type: Some(PlatformType::LINUX_PLATFORM),
        response_type: Some(ResponseType::FULL_UPDATE),
        ..ListUpdateResponse::default()
    }
}

/// A V5 store file with the magic number, the file version and the details.
pub(super) fn v5_file(magic: u32, file_version: u32, details: ListDetails) -> V5StoreFileFormat {
    V5StoreFileFormat {
        magic_number: Some(magic),
        file_version: Some(file_version),
        list_details: Some(details),
        unknown_fields: Vec::new(),
    }
}

/// `ListDetails` with the version set, and no checksum and no hash file.
pub(super) fn list_details(version: &str) -> ListDetails {
    ListDetails {
        version: Some(version.as_bytes().to_vec()),
        checksum: None,
        hash_file: None,
        unknown_fields: Vec::new(),
    }
}

/// A V5 `Checksum` with the SHA-256 field set to `sha256`.
pub(super) fn v5_checksum(sha256: &[u8]) -> V5Checksum {
    V5Checksum {
        sha256: Some(sha256.to_vec()),
        unknown_fields: Vec::new(),
    }
}

/// `AddUnlumpedHashes` that must succeed, for the tests that build a map.
pub(super) fn add_hashes(
    prefix_map: &mut BTreeMap<PrefixSize, HashPrefixes>,
    prefix_size: PrefixSize,
    hashes: &[u8],
) {
    assert_eq!(
        ApplyUpdateResult::ApplyUpdateSuccess,
        V4Store::add_unlumped_hashes(prefix_size, hashes, prefix_map)
    );
}

/// Whether the path exists on disk, as `base::PathExists` tells.
pub(super) fn path_exists(path: &Path) -> bool {
    path.exists()
}
