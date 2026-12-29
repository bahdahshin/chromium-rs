// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/browser/db/v5_store_unittest.cc`.
//!
//! The fixture is [`V5StoreTest`]. The tests are in the modules below, grouped
//! as the C++ file groups them. They reach the private state of the store as
//! the C++ tests reach the private members of `V5Store`.

mod category;
mod checksum;
mod extension;
mod hash_lookup;
mod migration;
mod paths;
mod read;
mod reset_info;
mod update;
mod write;

use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use chromium_proto::components::safe_browsing::core::browser::db::safebrowsing::{
    Checksum as V4Checksum,
    FetchThreatListUpdatesResponse_ListUpdateResponse as ListUpdateResponse,
    FetchThreatListUpdatesResponse_ListUpdateResponse_ResponseType as ResponseType,
};
use chromium_proto::components::safe_browsing::core::browser::db::v4_store::{
    HashFile, V4StoreFileFormat,
};
use chromium_proto::components::safe_browsing::core::common::proto::safebrowsingv5::{
    HashList, HashList_CompressedAdditionsOneof, RiceDeltaEncoded32Bit,
};
use chromium_proto::components::safe_browsing::core::common::proto::v5_store::{
    Checksum, ListDetails, V5HashFile, V5StoreFileFormat,
};
use chromium_proto::wire::Message;
use components_safe_browsing_s6::histograms::histograms;
use components_safe_browsing_s6::sb_store::{
    SbStore, SbStorePtr, SbUpdateResponse, UpdatedStoreReadyCallback,
};
use components_safe_browsing_s6::task_runner::{current_default, SequencedTaskRunner};
use crypto_s1::hash::sha256;
use crypto_s1::primitives::Primitives;
use crypto_s1::reference::ReferencePrimitives;

use super::*;

/// The magic number of a valid store file.
const MAGIC: u32 = 0x600D_71FE;

/// A directory that is unique to one test, and removed when the test ends.
pub(super) struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("v5_store_unittest_{}_{unique}", std::process::id()));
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

/// `V5StoreTest`: the store paths of one test, and the helpers that the C++
/// fixture has.
pub(super) struct V5StoreTest {
    dir: TempDir,
    pub(super) store_path: PathBuf,
    pub(super) v4_store_path: PathBuf,
}

/// `AddExtensionASCII`: `path` with `.extension` added.
pub(super) fn with_extension(path: &Path, extension: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".");
    name.push(extension);
    PathBuf::from(name)
}

/// `base::PathExists`.
pub(super) fn path_exists(path: &Path) -> bool {
    path.exists()
}

/// `base::WriteFile`.
pub(super) fn write_file(path: &Path, data: impl AsRef<[u8]>) -> bool {
    fs::write(path, data).is_ok()
}

/// `base::U32ToBigEndian` of each value, concatenated.
pub(super) fn serialize_prefixes(prefixes: &[u32]) -> Vec<u8> {
    prefixes
        .iter()
        .flat_map(|value| value.to_be_bytes())
        .collect()
}

/// The SHA-256 of `data`, with the reference primitives of the tests.
pub(super) fn sha256_of(data: &[u8]) -> Vec<u8> {
    sha256(&ReferencePrimitives, data).to_vec()
}

/// The `ExpectUniqueSample` of the `HistogramTester`: exactly one sample,
/// which is `value`.
pub(super) fn expect_unique_sample(name: &str, value: i64) {
    assert_eq!(histograms().samples(name), vec![value], "samples of {name}");
}

/// The `ExpectTotalCount` of the `HistogramTester`.
pub(super) fn expect_total_count(name: &str, count: usize) {
    assert_eq!(histograms().total(name), count, "total count of {name}");
}

impl V5StoreTest {
    /// The fixture of one test: a fresh directory with the store paths.
    pub(super) fn new() -> Self {
        let dir = TempDir::new();
        let store_path = dir.0.join("V5StoreTest.store");
        let v4_store_path = dir.0.join("V4StoreTest.store");
        Self {
            dir,
            store_path,
            v4_store_path,
        }
    }

    /// The directory of the test.
    pub(super) fn dir(&self) -> &Path {
        &self.dir.0
    }

    /// `task_runner()`: the runner of the test thread.
    pub(super) fn task_runner(&self) -> Rc<dyn SequencedTaskRunner> {
        current_default()
    }

    /// The crypto calls of the tests.
    pub(super) fn primitives(&self) -> Rc<dyn Primitives> {
        Rc::new(ReferencePrimitives)
    }

    /// A store at the store path of the test, with the given settings.
    pub(super) fn store(
        &self,
        prefix_size: PrefixSize,
        is_eligible_for_migration: bool,
        is_extensions_blocklist: bool,
    ) -> V5Store {
        self.store_at(
            &self.store_path,
            prefix_size,
            is_eligible_for_migration,
            is_extensions_blocklist,
        )
    }

    /// A store at `store_path`, with the V4 path of the test.
    pub(super) fn store_at(
        &self,
        store_path: &Path,
        prefix_size: PrefixSize,
        is_eligible_for_migration: bool,
        is_extensions_blocklist: bool,
    ) -> V5Store {
        V5Store::new(
            self.task_runner(),
            self.primitives(),
            store_path,
            prefix_size,
            &self.v4_store_path,
            is_eligible_for_migration,
            is_extensions_blocklist,
        )
    }

    /// `ReadFromDisk(store)`.
    pub(super) fn read_from_disk(&self, store: &mut V5Store) -> V5StoreReadResult {
        store.read_from_disk()
    }

    /// `MigrateFromV4(store, v4_store_path)`.
    pub(super) fn migrate_from_v4(
        &self,
        store: &mut V5Store,
        v4_store_path: &Path,
    ) -> V4ToV5MigrationResult {
        store.migrate_from_v4(v4_store_path)
    }

    /// `GetHashPrefixList(store)`.
    pub(super) fn hash_prefix_list<'a>(&self, store: &'a V5Store) -> &'a HashPrefixList {
        &store.hash_prefix_list
    }

    /// The prefixes of `size` bytes of the store, as `view().at(size)` gives
    /// them. Panics if there are none, as the C++ `at` does.
    pub(super) fn prefixes_at(&self, store: &V5Store, size: PrefixSize) -> Vec<u8> {
        let view = self.hash_prefix_list(store).view();
        let Some(prefixes) = view.get(&size) else {
            panic!("no prefixes of size {size}");
        };
        prefixes.to_vec()
    }

    /// `GetFileSize(store)`.
    pub(super) fn get_file_size(&self, store: &V5Store) -> i64 {
        store.base.file_size
    }

    /// `GetExpectedChecksum(store)`.
    pub(super) fn get_expected_checksum(&self, store: &V5Store) -> Vec<u8> {
        store.expected_checksum.clone()
    }

    /// `SetExpectedChecksum(store, checksum)`.
    pub(super) fn set_expected_checksum(&self, store: &mut V5Store, checksum: &[u8]) {
        store.expected_checksum = checksum.to_vec();
    }

    /// `WriteFileFormatProtoToFile(magic, file_version, details)` of the
    /// store path.
    pub(super) fn write_file_format_proto_to_file(
        &self,
        magic: u32,
        file_version: u32,
        details: Option<&ListDetails>,
    ) {
        let mut file_format = V5StoreFileFormat::default();
        self.write_file_format_proto_to_file_format(&mut file_format, magic, file_version, details);
    }

    /// `WriteFileFormatProtoToFile(file_format, magic, file_version, details)`
    /// of the store path.
    pub(super) fn write_file_format_proto_to_file_format(
        &self,
        file_format: &mut V5StoreFileFormat,
        magic: u32,
        file_version: u32,
        details: Option<&ListDetails>,
    ) {
        file_format.magic_number = Some(magic);
        file_format.file_version = Some(file_version);
        if let Some(details) = details {
            file_format.list_details = Some(details.clone());
        }
        write_file(&self.store_path, file_format.encode());
    }

    /// `WriteV4FileFormatProtoToFile(path, magic, file_version, client_state,
    /// checksum_sha256, hash_files, prefix_size)`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn write_v4_file_format_proto_to_file(
        &self,
        path: &Path,
        magic: u32,
        file_version: u32,
        client_state: Option<&str>,
        checksum_sha256: Option<&[u8]>,
        hash_files: &[(&str, u64)],
        prefix_size: i32,
    ) {
        let mut file_format = V4StoreFileFormat {
            magic_number: Some(magic),
            version_number: Some(file_version),
            ..Default::default()
        };

        let mut response = ListUpdateResponse::default();
        if let Some(client_state) = client_state {
            response.new_client_state = Some(client_state.as_bytes().to_vec());
        }
        if let Some(checksum) = checksum_sha256 {
            response.checksum = Some(V4Checksum {
                sha256: Some(checksum.to_vec()),
                ..Default::default()
            });
        }
        response.response_type = Some(ResponseType::FULL_UPDATE);
        file_format.list_update_response = Some(response);

        for (extension, size) in hash_files {
            file_format.hash_files.push(HashFile {
                prefix_size: Some(prefix_size),
                extension: Some((*extension).to_owned()),
                file_size: Some(*size),
                ..Default::default()
            });
        }

        write_file(path, file_format.encode());
    }

    /// `CreateAndInitializeV5StoreWithPrefixes(store, prefixes)`: writes a
    /// store with the hash file `foo`, and initializes the store.
    pub(super) fn create_and_initialize_v5_store_with_prefixes(
        &self,
        store: &mut V5Store,
        prefixes: &[u8],
    ) {
        let list_details = ListDetails {
            version: Some(b"v1".to_vec()),
            hash_file: Some(V5HashFile {
                extension: Some("foo".to_owned()),
                file_size: Some(prefixes.len() as u64),
                ..Default::default()
            }),
            ..Default::default()
        };
        let file_format = V5StoreFileFormat {
            magic_number: Some(MAGIC),
            file_version: Some(10),
            list_details: Some(list_details),
            ..Default::default()
        };

        write_file(&self.store_path, file_format.encode());
        write_file(&with_extension(&self.store_path, "foo"), prefixes);

        store.initialize();
        assert!(store.has_valid_data());
    }

    /// `VerifyStoreReadBack`: reads the store again from disk, and checks the
    /// version, the prefixes, the checksum and the file format on disk.
    pub(super) fn verify_store_read_back(
        &self,
        expected_version: &str,
        expected_data: &[u8],
        expected_checksum: &[u8],
        expect_hash_file: bool,
        expected_hash_file_size: Option<u64>,
    ) {
        let mut read_store = self.store(4, true, false);
        read_store.initialize();
        assert!(read_store.has_valid_data());
        assert_eq!(expected_version.as_bytes(), read_store.get_store_state());
        if expected_data.is_empty() {
            assert!(self.hash_prefix_list(&read_store).view().is_empty());
        } else {
            assert_eq!(expected_data, self.prefixes_at(&read_store, 4).as_slice());
        }
        assert_eq!(expected_checksum, self.get_expected_checksum(&read_store));

        let contents = fs::read(&self.store_path).expect("the store file is readable");
        let file_format = V5StoreFileFormat::decode(&contents).expect("the store file parses");

        assert_eq!(MAGIC, file_format.magic_number());
        assert_eq!(V5_FILE_VERSION, file_format.file_version());

        if expect_hash_file {
            assert!(file_format.list_details().has_hash_file());
            let extension = file_format
                .list_details()
                .hash_file()
                .extension()
                .to_owned();
            assert!(!extension.is_empty());
            assert!(get_hash_file_path(&self.store_path, &extension).exists());

            if let Some(expected_size) = expected_hash_file_size {
                assert_eq!(
                    expected_size,
                    file_format.list_details().hash_file().file_size()
                );
                let actual_size = fs::metadata(get_hash_file_path(&self.store_path, &extension))
                    .expect("the hash file exists")
                    .len();
                assert_eq!(expected_size, actual_size);
            }
        } else {
            assert!(!file_format.list_details().has_hash_file());
        }
    }

    /// `ExtensionIdToHash(extension_id)`.
    pub(super) fn extension_id_to_hash(&self, extension_id: &str) -> Vec<u8> {
        components_safe_browsing_s6::sb_store::extension_id_to_hash(extension_id.as_bytes())
    }

    /// `ExpectChecksumHistograms(expected_result)`.
    pub(super) fn expect_checksum_histograms(&self, expected_result: V5ApplyUpdateResult) {
        expect_unique_sample(
            "SafeBrowsing.V5ReadFromDisk.ApplyUpdate.Result",
            expected_result as i64,
        );
        expect_unique_sample(
            "SafeBrowsing.V5ReadFromDisk.ApplyUpdate.Result.V5StoreTest",
            expected_result as i64,
        );
        expect_total_count("SafeBrowsing.V5ReadFromDisk.VerifyChecksumDuration", 1);
        expect_total_count("SafeBrowsing.SBReadFromDisk.VerifyChecksumDuration", 1);
    }

    /// `RunApplyUpdateTest(store, hash_list)`: applies the update, and returns
    /// the new store, or `None` if the update failed.
    pub(super) fn run_apply_update_test(
        &self,
        store: &mut V5Store,
        hash_list: Box<HashList>,
    ) -> Option<V5Store> {
        store.apply_update_to_new_store(hash_list).ok()
    }

    /// `RunApplyUpdateTest` through the callback of `ApplyUpdate`, which is
    /// posted to the runner and run by it. Returns the new store as the
    /// callback receives it.
    pub(super) fn run_apply_update_through_callback(
        &self,
        store: &mut V5Store,
        hash_list: Box<HashList>,
    ) -> Option<SbStorePtr> {
        let slot: Rc<std::cell::RefCell<Option<Option<SbStorePtr>>>> =
            Rc::new(std::cell::RefCell::new(None));
        let sink = slot.clone();
        let callback: UpdatedStoreReadyCallback = Box::new(move |store| {
            *sink.borrow_mut() = Some(store);
        });
        let response = Box::new(SbUpdateResponse {
            v4_response: None,
            v5_response: Some(hash_list),
        });
        store.apply_update(response, self.task_runner(), callback);
        self.task_runner().flush_for_testing();
        let received = slot.borrow_mut().take();
        received.flatten()
    }

    /// `ApplyUpdateAndVerifyCategory`: applies an update, then checks the
    /// category samples that this update recorded.
    pub(super) fn apply_update_and_verify_category(
        &self,
        store: &mut V5Store,
        is_partial_update: bool,
        expected_category: SafeBrowsingUpdateCategory,
        version: &str,
    ) -> Option<V5Store> {
        const NAMES: [&str; 4] = [
            "SafeBrowsing.V5Update.Category",
            "SafeBrowsing.V5Update.Category.V5StoreTest_v5",
            "SafeBrowsing.SBUpdate.Category",
            "SafeBrowsing.SBUpdate.Category.V5StoreTest",
        ];
        let before: Vec<usize> = NAMES.iter().map(|name| histograms().total(name)).collect();

        let hash_list = Box::new(HashList {
            version: version.as_bytes().to_vec(),
            partial_update: is_partial_update,
            sha256_checksum: sha256_of(&[]),
            ..Default::default()
        });
        let updated_store = self.run_apply_update_test(store, hash_list);
        assert!(updated_store.is_some());

        for (name, before_count) in NAMES.iter().zip(before) {
            let samples = histograms().samples(name);
            assert_eq!(
                &samples[before_count..],
                &[expected_category as i64],
                "the category sample of {name}"
            );
        }
        updated_store
    }

    /// `RunApplyUpdateWithRemovalsTest(include_additions)`.
    pub(super) fn run_apply_update_with_removals_test(&self, include_additions: bool) {
        // 1. Write the old store to disk with six items: 10, 20, 30, 40, 50, 60.
        let old_data = serialize_prefixes(&[10, 20, 30, 40, 50, 60]);
        let list_details = ListDetails {
            version: Some(b"v5_old_version".to_vec()),
            hash_file: Some(V5HashFile {
                extension: Some("foo".to_owned()),
                file_size: Some(24),
                ..Default::default()
            }),
            checksum: Some(Checksum {
                sha256: Some(sha256_of(&old_data)),
                ..Default::default()
            }),
            ..Default::default()
        };
        self.write_file_format_proto_to_file(MAGIC, 10, Some(&list_details));
        assert!(write_file(
            &with_extension(&self.store_path, "foo"),
            &old_data
        ));

        // 2. Initialize the store.
        let mut store = self.store(4, true, false);
        store.initialize();
        assert!(store.has_valid_data());

        // 3. Prepare the update. Removals: indices 1 (20), 2 (30), 4 (50) and
        // 5 (60). The rice-encoded removals have the first value 1 and the
        // deltas [1, 2, 1].
        let mut hash_list = HashList {
            version: b"v5_new_version".to_vec(),
            partial_update: true,
            ..Default::default()
        };
        hash_list.compressed_removals = Some(RiceDeltaEncoded32Bit {
            rice_parameter: 3,
            first_value: 1,
            entries_count: 3,
            encoded_data: vec![0x42, 0x02],
            ..Default::default()
        });

        let mut expected_prefixes = vec![10, 40];
        let mut expected_additions_count = 0;
        if include_additions {
            // Additions: [15, 25, 26, 45, 70, 71].
            hash_list.compressed_additions = Some(
                HashList_CompressedAdditionsOneof::AdditionsFourBytes(RiceDeltaEncoded32Bit {
                    rice_parameter: 3,
                    first_value: 15,
                    entries_count: 5,
                    encoded_data: vec![0x49, 0xB6, 0x8B, 0x00],
                    ..Default::default()
                }),
            );
            expected_prefixes = vec![10, 15, 25, 26, 40, 45, 70, 71];
            expected_additions_count = 6;
        }

        let expected_data = serialize_prefixes(&expected_prefixes);
        let expected_checksum = sha256_of(&expected_data);
        hash_list.sha256_checksum = expected_checksum.clone();

        // 4. Apply the update.
        let updated_store = self.run_apply_update_test(&mut store, Box::new(hash_list));

        // 5. Verify.
        let mut updated_store = updated_store.expect("the update succeeds");
        assert!(updated_store.has_valid_data());
        assert_eq!(b"v5_new_version", updated_store.get_store_state());

        assert_eq!(
            expected_data,
            self.prefixes_at(&updated_store, 4).as_slice()
        );
        self.verify_store_read_back(
            "v5_new_version",
            &expected_data,
            &expected_checksum,
            true,
            Some(expected_data.len() as u64),
        );

        // Verify the histograms.
        self.check_apply_update_histograms(
            "Partial",
            V5ApplyUpdateResult::Success,
            Some(V5DecodeResult::Success),
            Some(V5DecodeResult::Success),
            Some(4),
            Some(expected_additions_count),
            Some(V5StoreWriteResult::WriteSuccess),
            ".V5StoreTest",
        );
    }

    /// `CheckApplyUpdateHistograms`: checks the histograms of one update. An
    /// unexpected value of `None` means that no sample is recorded.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn check_apply_update_histograms(
        &self,
        partial_or_full: &str,
        expected_apply_update_result: V5ApplyUpdateResult,
        expected_decode_removals_result: Option<V5DecodeResult>,
        expected_decode_additions_result: Option<V5DecodeResult>,
        expected_removals_count: Option<usize>,
        expected_additions_count: Option<usize>,
        expected_write_result: Option<V5StoreWriteResult>,
        store_suffix: &str,
    ) {
        let base = format!("SafeBrowsing.V5Process{partial_or_full}Update");

        // ApplyUpdate result.
        expect_unique_sample(
            &format!("{base}.ApplyUpdate.Result"),
            expected_apply_update_result as i64,
        );
        expect_unique_sample(
            &format!("{base}.ApplyUpdate.Result{store_suffix}"),
            expected_apply_update_result as i64,
        );

        // ApplyUpdate duration.
        expect_total_count(&format!("{base}.ApplyUpdateDuration"), 1);

        // Decode removals result.
        check_optional_sample(
            &format!("{base}.DecodeRemovals.Result"),
            store_suffix,
            expected_decode_removals_result.map(|result| result as i64),
        );

        // Removals count.
        check_optional_sample(
            &format!("{base}.RemovalsHashesCount"),
            store_suffix,
            expected_removals_count.map(|count| count as i64),
        );

        // Decode additions result.
        check_optional_sample(
            &format!("{base}.DecodeAdditions.Result"),
            store_suffix,
            expected_decode_additions_result.map(|result| result as i64),
        );

        // Additions count.
        check_optional_sample(
            &format!("{base}.AdditionsHashesCount"),
            store_suffix,
            expected_additions_count.map(|count| count as i64),
        );

        // Write result.
        match expected_write_result {
            Some(result) => expect_unique_sample("SafeBrowsing.V5StoreWrite.Result", result as i64),
            None => expect_total_count("SafeBrowsing.V5StoreWrite.Result", 0),
        }
    }
}

/// Checks a histogram that is recorded under `name` and under `name` with the
/// store suffix. If `expected` is `None`, nothing is recorded under either name.
fn check_optional_sample(name: &str, store_suffix: &str, expected: Option<i64>) {
    match expected {
        Some(value) => {
            expect_unique_sample(name, value);
            expect_unique_sample(&format!("{name}{store_suffix}"), value);
        }
        None => {
            expect_total_count(name, 0);
            expect_total_count(&format!("{name}{store_suffix}"), 0);
        }
    }
}
