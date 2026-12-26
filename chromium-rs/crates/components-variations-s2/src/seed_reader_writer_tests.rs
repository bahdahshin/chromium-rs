// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A subset of the tests of `components/variations/seed_reader_writer_unittest.cc`.
//! The codec is a fake, since zstd and zlib are not in the workspace. It
//! mimics the frame header, so the size checks run for real. The seed file
//! tests are not here: they need `EntropyProviders`, which needs an
//! `ObsoletePrimitives` implementation that this crate cannot reach.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::observers::ObserverList;
use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{Dict, Value};
use components_prefs_s1::dotted_path::{
    find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
};
use components_prefs_s1::persistent_pref_store::{PersistentPrefStore, PrefReadError};
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS};
use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::pref_service_factory::PrefServiceFactory;
use components_variations_s1::metrics::{LoadSeedResult, StoreSeedResult};

use crate::channel::Channel;
use crate::field_trial::FieldTrialList;
use crate::seed_codec::SeedCodec;
use crate::seed_reader_writer::{
    SeedReaderWriter, SeedReaderWriterParams, StartupReadMode, ValidatedSeedInfo,
    REGULAR_SEED_FIELDS_PREFS, SAFE_SEED_FIELDS_PREFS,
};
use chromium_base::task::TaskQueue;

/// A codec that keeps the data as it is, behind a header that carries the size.
/// The zstd form is `ZS` + u64 length + data. The gzip form is `GZ` + data.
struct FakeCodec;

const ZSTD_MAGIC: &[u8] = b"ZS";
const GZIP_MAGIC: &[u8] = b"GZ";
const ZSTD_HEADER_LEN: usize = 10;

impl SeedCodec for FakeCodec {
    fn zstd_compress(&self, data: &[u8]) -> Option<Vec<u8>> {
        let mut out = ZSTD_MAGIC.to_vec();
        out.extend_from_slice(&(data.len() as u64).to_le_bytes());
        out.extend_from_slice(data);
        Some(out)
    }

    fn zstd_frame_content_size(&self, data: &[u8]) -> Option<u64> {
        let header = data.get(..ZSTD_HEADER_LEN)?;
        let size: [u8; 8] = header.get(2..)?.try_into().ok()?;
        header
            .starts_with(ZSTD_MAGIC)
            .then(|| u64::from_le_bytes(size))
    }

    fn zstd_find_frame_compressed_size(&self, data: &[u8]) -> Option<usize> {
        let size = usize::try_from(self.zstd_frame_content_size(data)?).ok()?;
        let total = ZSTD_HEADER_LEN.checked_add(size)?;
        (total <= data.len()).then_some(total)
    }

    fn zstd_decompress(&self, compressed: &[u8], uncompressed_size: usize) -> Option<Vec<u8>> {
        let body = compressed.get(ZSTD_HEADER_LEN..)?;
        (body.len() <= uncompressed_size).then(|| body.to_vec())
    }

    fn gzip_compress(&self, data: &[u8]) -> Option<Vec<u8>> {
        let mut out = GZIP_MAGIC.to_vec();
        out.extend_from_slice(data);
        Some(out)
    }

    fn gzip_uncompressed_size(&self, data: &[u8]) -> usize {
        data.len().saturating_sub(GZIP_MAGIC.len())
    }

    fn gzip_uncompress(&self, data: &[u8]) -> Option<Vec<u8>> {
        data.strip_prefix(GZIP_MAGIC).map(<[u8]>::to_vec)
    }
}

/// A user pref store that keeps its values in memory, as the test store of
/// `components/prefs` does.
#[derive(Default)]
struct MemoryPrefStore {
    values: RefCell<Dict>,
    observers: ObserverList<dyn PrefStoreObserver>,
}

impl PrefStore for MemoryPrefStore {
    fn add_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
        self.observers.add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
        self.observers.remove(observer);
    }

    fn has_observers(&self) -> bool {
        !self.observers.is_empty()
    }

    fn get_value(&self, key: &str) -> Option<Value> {
        find_by_dotted_path(&self.values.borrow(), key).cloned()
    }

    fn get_values(&self) -> Dict {
        self.values.borrow().clone()
    }
}

impl WriteablePrefStore for MemoryPrefStore {
    fn set_value(&self, key: &str, value: Value, flags: u32) {
        self.set_value_silently(key, value, flags);
        self.report_value_changed(key, flags);
    }

    fn remove_value(&self, key: &str, flags: u32) {
        if remove_by_dotted_path(&mut self.values.borrow_mut(), key) {
            self.report_value_changed(key, flags);
        }
    }

    fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
        match find_by_dotted_path_mut(&mut self.values.borrow_mut(), key) {
            Some(value) => {
                visit(value);
                true
            }
            None => false,
        }
    }

    fn report_value_changed(&self, key: &str, _flags: u32) {
        self.observers
            .notify(|observer| observer.on_pref_value_changed(key));
    }

    fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
        set_by_dotted_path(&mut self.values.borrow_mut(), key, value);
    }

    fn remove_values_by_prefix_silently(&self, prefix: &str) {
        let dotted = format!("{prefix}.");
        self.values
            .borrow_mut()
            .retain(|key, _| key != prefix && !key.starts_with(&dotted));
    }
}

impl PersistentPrefStore for MemoryPrefStore {
    fn read_only(&self) -> bool {
        false
    }

    fn get_read_error(&self) -> PrefReadError {
        PrefReadError::None
    }

    fn read_prefs(&self) -> PrefReadError {
        PrefReadError::None
    }

    fn read_prefs_async(
        &self,
        _error_delegate: Option<
            Box<dyn components_prefs_s1::persistent_pref_store::ReadErrorDelegate>,
        >,
    ) {
    }

    fn schedule_pending_lossy_writes(&self) {}

    fn on_store_deletion_from_disk(&self) {}

    fn has_read_error_delegate(&self) -> bool {
        false
    }
}

/// Registers the prefs of the regular seed, with the defaults that
/// `variations_prefs_registry` gives them. Reading or writing an unregistered
/// pref panics, as in C++.
fn register_regular_seed_prefs(registry: &PrefRegistry) {
    let fields = REGULAR_SEED_FIELDS_PREFS;
    let none = NO_REGISTRATION_FLAGS;
    for name in [fields.seed, fields.signature, fields.session_country_code] {
        registry.register_preference(
            name,
            Value::String(String::new()),
            none,
            RegisteredPrefType::Other,
        );
    }
    if let Some(name) = fields.session_geo_level1 {
        registry.register_preference(
            name,
            Value::String(String::new()),
            none,
            RegisteredPrefType::Other,
        );
    }
    registry.register_preference(
        fields.milestone,
        Value::Int(0),
        none,
        RegisteredPrefType::Other,
    );
    for name in [fields.seed_date, fields.client_fetch_time] {
        registry.register_preference(
            name,
            Value::String("0".to_owned()),
            none,
            RegisteredPrefType::Time,
        );
    }
    registry.register_preference(
        fields.permanent_country_code_version,
        Value::List(Vec::new()),
        none,
        RegisteredPrefType::Other,
    );
}

/// Local State with the regular seed prefs registered.
fn make_local_state() -> Rc<PrefService> {
    let registry = PrefRegistry::new();
    register_regular_seed_prefs(&registry);
    let mut factory = PrefServiceFactory::default();
    factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
    factory.create(Rc::new(registry))
}

fn seed_info(data: &[u8], signature: &str) -> ValidatedSeedInfo {
    ValidatedSeedInfo {
        seed_data: data.to_vec(),
        signature: signature.to_owned(),
        milestone: 120,
        seed_date: Time::from_origin(TimeDelta::from_micros(1_000_000)),
        client_fetch_time: Time::from_origin(TimeDelta::from_micros(2_000_000)),
        session_country_code: "US".to_owned(),
        session_geo_level1: "CA".to_owned(),
        permanent_country_code: "JP".to_owned(),
        permanent_country_version: "120.0".to_owned(),
    }
}

/// A reader with no seed file, so the seed is kept in Local State.
fn reader_without_file(local_state: Rc<PrefService>) -> SeedReaderWriter {
    SeedReaderWriter::new(
        local_state,
        SeedReaderWriterParams {
            seed_file_dir: std::path::Path::new(""),
            seed_filename: "",
            fields_prefs: REGULAR_SEED_FIELDS_PREFS,
            channel: Channel::Stable,
            entropy_providers: None,
            histogram_suffix: "Latest",
            codec: Rc::new(FakeCodec),
            histograms: Histograms::default(),
            file_task_runner: Some(TaskQueue::default()),
            startup_read_mode: StartupReadMode::Eager,
        },
    )
}

fn read_on_startup(reader: &SeedReaderWriter) -> (LoadSeedResult, Vec<u8>, String) {
    let mut data = Vec::new();
    let mut signature = String::new();
    let result = reader.read_seed_data_on_startup(&mut data, Some(&mut signature));
    (result, data, signature)
}

#[test]
fn local_state_store_and_read_round_trip() {
    FieldTrialList::reset_for_testing();
    let reader = reader_without_file(make_local_state());
    assert_eq!(
        reader.store_validated_seed_info(seed_info(b"seed bytes", "sig")),
        StoreSeedResult::Success
    );
    let (result, data, signature) = read_on_startup(&reader);
    assert_eq!(result, LoadSeedResult::Success);
    assert_eq!(data, b"seed bytes");
    assert_eq!(signature, "sig");
}

#[test]
fn read_on_startup_with_no_seed_is_empty() {
    FieldTrialList::reset_for_testing();
    let reader = reader_without_file(make_local_state());
    let (result, data, _) = read_on_startup(&reader);
    assert_eq!(result, LoadSeedResult::Empty);
    assert!(data.is_empty());
    assert!(reader.is_empty());
}

#[test]
fn clear_seed_info_clears_seed_and_signature() {
    FieldTrialList::reset_for_testing();
    let reader = reader_without_file(make_local_state());
    reader.store_validated_seed_info(seed_info(b"seed", "sig"));
    reader.clear_seed_info();
    assert!(reader.is_empty());
    assert_eq!(reader.get_seed_info().signature, "");
}

#[test]
fn sentinel_is_stored_without_compression() {
    FieldTrialList::reset_for_testing();
    let reader = reader_without_file(make_local_state());
    reader.store_validated_seed_info(seed_info(b"safe_seed_content", "ignored"));
    assert!(reader.is_identical_to_safe_seed_sentinel());
    let (result, data, _) = read_on_startup(&reader);
    assert_eq!(result, LoadSeedResult::Success);
    assert_eq!(data, b"safe_seed_content");
}

#[test]
fn session_country_is_ignored_when_empty() {
    FieldTrialList::reset_for_testing();
    let reader = reader_without_file(make_local_state());
    assert!(!reader.set_session_country_and_geo_level1("", "CA"));
    assert!(reader.set_session_country_and_geo_level1("US", "CA"));
    assert!(!reader.set_session_country_and_geo_level1("US", "CA"));
    let info = reader.get_seed_info();
    assert_eq!(info.session_country_code, "US");
    assert_eq!(info.session_geo_level1, "CA");
}

#[test]
fn permanent_country_round_trip_for_latest_seed() {
    FieldTrialList::reset_for_testing();
    let reader = reader_without_file(make_local_state());
    reader.set_permanent_consistency_country_and_version("JP", "120.0");
    let info = reader.get_seed_info();
    assert_eq!(info.permanent_country_code, "JP");
    assert_eq!(info.permanent_country_version, "120.0");
    reader.clear_permanent_consistency_country_and_version();
    assert_eq!(reader.get_seed_info().permanent_country_code, "");
}

#[test]
fn uncompress_rejects_size_above_limit() {
    let mut header = b"ZS".to_vec();
    let too_big = (SeedReaderWriter::max_uncompressed_seed_size_for_testing() as u64) + 1;
    header.extend_from_slice(&too_big.to_le_bytes());
    assert_eq!(
        SeedReaderWriter::uncompress_from_seed_file_for_testing(&FakeCodec, &header),
        None
    );
}

#[test]
fn compress_then_uncompress_round_trips() {
    let compressed = SeedReaderWriter::compress_for_seed_file_for_testing(&FakeCodec, b"hello")
        .expect("the fake codec compresses");
    assert_eq!(
        SeedReaderWriter::uncompress_from_seed_file_for_testing(&FakeCodec, &compressed),
        Some(b"hello".to_vec())
    );
}

#[test]
fn safe_prefs_have_no_geo_level1() {
    assert_eq!(SAFE_SEED_FIELDS_PREFS.session_geo_level1, None);
}
