// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `components/variations/seed_reader_writer_unittest.cc`.
//!
//! Each C++ parameterized test is a Rust test that runs the same body for every
//! parameter of its C++ instantiation. Each run gets a new [`Fixture`], as each
//! C++ test instance gets a new fixture.
//!
//! The C++ test has two sequences: the file task runner and the owning
//! sequence. Here they are two [`TaskQueue`]s. The tests run them with
//! [`Fixture::flush_file`] and [`Fixture::run_main`]. A file write or read that
//! is "in flight" is a task that is queued on the file queue and not run yet.
//!
//! The zstd and gzip calls are a [`FakeCodec`]. It stores the data as it is,
//! behind a header with the size, and a checksum, so that a damaged frame fails
//! to decompress, as a damaged real frame does. It does not compress.

mod all_groups;
mod channels;
mod group;
mod local_state;

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use chromium_base::metrics::Histograms;
use chromium_base::observers::ObserverList;
use chromium_base::task::TaskQueue;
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
use components_variations_s1::entropy_provider::{EntropyProvider, EntropyProviders, ValueInRange};
use components_variations_s1::metrics::{LoadSeedResult, StoreSeedResult};
use components_variations_s1::pref_names as prefs;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_s1::primitives::{HashState, HmacState};

use crate::channel::Channel;
use crate::field_trial::{FieldTrialList, Probability};
use crate::seed_codec::SeedCodec;
use crate::seed_file_info::StoredSeedFileInfo;
use crate::seed_file_writer::OneShotTimer;
use crate::seed_reader_writer::{
    ReadSeedDataCallback, SeedFieldsPrefs, SeedReaderWriter, SeedReaderWriterParams,
    StartupReadMode, ValidatedSeedInfo, CONTROL_GROUP, DEFAULT_GROUP,
    IDENTICAL_TO_SAFE_SEED_SENTINEL, REGULAR_SEED_FIELDS_PREFS, SAFE_SEED_FIELDS_PREFS,
    SEED_FILES_GROUP, SEED_FILE_TRIAL,
};

/// The name of the seed file in the C++ tests.
const SEED_FILENAME: &str = "TestSeed";

/// How many times `Fixture::settle` runs both queues.
const SETTLE_PASSES: usize = 8;

/// `kNoGroup`: the group of the clients that do not take part in the experiment.
pub(crate) const NO_GROUP: &str = "";

/// The codec of the tests. A zstd frame is `ZS`, the body, and a checksum of
/// the body; the body is stored as it is, so the frame content size is the
/// body length. A gzip frame is `GZ`, the body, and a
/// checksum of the body. A damaged frame fails to decompress.
pub(crate) struct FakeCodec;

const ZSTD_MAGIC: &[u8] = b"ZS";
const GZIP_MAGIC: &[u8] = b"GZ";
/// The checksum is 16 hex digits, so that a frame is text when its body is.
const CHECKSUM_LEN: usize = 16;

fn checksum(data: &[u8]) -> [u8; CHECKSUM_LEN] {
    // Eight bytes at a time, since the seeds are up to 50 MB.
    const PRIME: u64 = 0x0100_0000_01b3;
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325 ^ data.len() as u64;
    let mut words = data.chunks_exact(8);
    for word in &mut words {
        if let Ok(bytes) = <[u8; 8]>::try_from(word) {
            hash = (hash ^ u64::from_le_bytes(bytes)).wrapping_mul(PRIME);
        }
    }
    for &byte in words.remainder() {
        hash = (hash ^ u64::from(byte)).wrapping_mul(PRIME);
    }
    let mut out = [0u8; CHECKSUM_LEN];
    out.copy_from_slice(format!("{hash:016x}").as_bytes());
    out
}

impl SeedCodec for FakeCodec {
    fn zstd_compress(&self, data: &[u8]) -> Option<Vec<u8>> {
        let mut out = ZSTD_MAGIC.to_vec();
        out.extend_from_slice(data);
        out.extend_from_slice(&checksum(data));
        Some(out)
    }

    fn zstd_frame_content_size(&self, data: &[u8]) -> Option<u64> {
        // The frame content is the body, so the size is the length of the body.
        // A damaged body therefore keeps its size and fails the checksum in
        // zstd_decompress, as a damaged zstd frame does.
        if !data.starts_with(ZSTD_MAGIC) {
            return None;
        }
        let body_len = data.len().checked_sub(ZSTD_MAGIC.len() + CHECKSUM_LEN)?;
        u64::try_from(body_len).ok()
    }

    fn zstd_find_frame_compressed_size(&self, data: &[u8]) -> Option<usize> {
        let size = usize::try_from(self.zstd_frame_content_size(data)?).ok()?;
        let total = ZSTD_MAGIC
            .len()
            .checked_add(size)?
            .checked_add(CHECKSUM_LEN)?;
        (total <= data.len()).then_some(total)
    }

    fn zstd_decompress(&self, compressed: &[u8], uncompressed_size: usize) -> Option<Vec<u8>> {
        let size = usize::try_from(self.zstd_frame_content_size(compressed)?).ok()?;
        if size > uncompressed_size {
            return None;
        }
        let body_end = ZSTD_MAGIC.len().checked_add(size)?;
        let body = compressed.get(ZSTD_MAGIC.len()..body_end)?;
        let sum = compressed.get(body_end..body_end.checked_add(CHECKSUM_LEN)?)?;
        (checksum(body) == sum).then(|| body.to_vec())
    }

    fn gzip_compress(&self, data: &[u8]) -> Option<Vec<u8>> {
        let mut out = GZIP_MAGIC.to_vec();
        out.extend_from_slice(data);
        out.extend_from_slice(&checksum(data));
        Some(out)
    }

    fn gzip_uncompressed_size(&self, data: &[u8]) -> usize {
        match data.len().checked_sub(GZIP_MAGIC.len() + CHECKSUM_LEN) {
            Some(size) if data.starts_with(GZIP_MAGIC) => size,
            _ => 0,
        }
    }

    fn gzip_uncompress(&self, data: &[u8]) -> Option<Vec<u8>> {
        let body_end = data.len().checked_sub(CHECKSUM_LEN)?;
        let body = data.get(GZIP_MAGIC.len()..body_end)?;
        let sum = data.get(body_end..)?;
        (data.starts_with(GZIP_MAGIC) && checksum(body) == sum).then(|| body.to_vec())
    }
}

/// The C++ `MockEntropyProvider`: always returns the same value.
pub(crate) struct FixedEntropy(pub(crate) f64);

impl EntropyProvider for FixedEntropy {
    fn get_entropy_for_trial(&self, _trial_name: &str, _randomization_seed: u32) -> f64 {
        self.0
    }
}

/// The obsolete hashes. The tests never use them: no high or limited entropy
/// source is given, so the providers never hash.
pub(crate) struct UnusedPrimitives;

static UNUSED_PRIMITIVES: UnusedPrimitives = UnusedPrimitives;

impl ObsoletePrimitives for UnusedPrimitives {
    fn sha1_start(&self) -> Box<dyn HashState> {
        panic!("SHA-1 is not used by these tests")
    }

    fn md5_start(&self) -> Box<dyn HashState> {
        panic!("MD5 is not used by these tests")
    }

    fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
        panic!("HMAC-SHA-1 is not used by these tests")
    }
}

/// `base::MockOneShotTimer`: holds one task. [`MockTimer::fire`] runs it.
#[derive(Default)]
pub(crate) struct MockTimer {
    task: RefCell<Option<Box<dyn FnOnce()>>>,
}

impl MockTimer {
    /// `Fire()`: runs the task now, if the timer is running.
    pub(crate) fn fire(&self) {
        let task = self.task.borrow_mut().take();
        if let Some(task) = task {
            task();
        }
    }
}

impl OneShotTimer for MockTimer {
    fn start(&self, _delay: TimeDelta, task: Box<dyn FnOnce()>) {
        let previous = self.task.borrow_mut().replace(task);
        drop(previous);
    }

    fn stop(&self) {
        let task = self.task.borrow_mut().take();
        drop(task);
    }

    fn is_running(&self) -> bool {
        self.task.borrow().is_some()
    }
}

static TEMP_DIR_COUNT: AtomicUsize = AtomicUsize::new(0);

/// `base::ScopedTempDir`: a new directory that is removed when dropped.
pub(crate) struct TempDir(PathBuf);

impl TempDir {
    pub(crate) fn new() -> Self {
        let n = TEMP_DIR_COUNT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "seed-reader-writer-test-{}-{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("the test directory can be created");
        Self(path)
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }

    pub(crate) fn seed_file(&self) -> PathBuf {
        self.0.join(SEED_FILENAME)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// `TestFuture`: a value that a callback sets, and that the test reads later.
pub(crate) struct Slot<T>(Rc<RefCell<Option<T>>>);

impl<T> Clone for Slot<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> Default for Slot<T> {
    fn default() -> Self {
        Self(Rc::new(RefCell::new(None)))
    }
}

impl<T: 'static> Slot<T> {
    /// A callback that sets the slot.
    pub(crate) fn setter(&self) -> Box<dyn FnOnce(T)> {
        let slot = self.0.clone();
        Box::new(move |value| {
            let previous = slot.borrow_mut().replace(value);
            drop(previous);
        })
    }

    pub(crate) fn is_ready(&self) -> bool {
        self.0.borrow().is_some()
    }

    /// `Get()`: the value, which must be set.
    pub(crate) fn get(&self) -> T
    where
        T: Clone,
    {
        self.0.borrow().clone().expect("the value is set")
    }

    pub(crate) fn take(&self) -> Option<T> {
        self.0.borrow_mut().take()
    }
}

/// A pref store that keeps its values in memory, as the test store of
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

/// Registers the prefs of one seed, with the defaults that
/// `variations_prefs_registry` gives them.
fn register_seed_prefs(registry: &PrefRegistry, fields: SeedFieldsPrefs) {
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
    // The safe seed keeps only the country, as a string. The latest seed keeps a
    // list of the version and the country.
    let permanent_default = if fields.permanent_country_code_version
        == prefs::VARIATIONS_SAFE_SEED_PERMANENT_CONSISTENCY_COUNTRY
    {
        Value::String(String::new())
    } else {
        Value::List(Vec::new())
    };
    registry.register_preference(
        fields.permanent_country_code_version,
        permanent_default,
        none,
        RegisteredPrefType::Other,
    );
}

/// Local State with the prefs of both seeds registered, as `VariationsSeedStore`
/// registers them.
fn make_local_state() -> Rc<PrefService> {
    let registry = PrefRegistry::new();
    register_seed_prefs(&registry, REGULAR_SEED_FIELDS_PREFS);
    register_seed_prefs(&registry, SAFE_SEED_FIELDS_PREFS);
    let mut factory = PrefServiceFactory::default();
    factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
    factory.create(Rc::new(registry))
}

/// `kSeedFileTrial` set up as `variations::SetUpSeedFileTrial()` does: the
/// group `group_name` is chosen for every client. An empty name sets up nothing.
pub(crate) fn set_up_seed_file_trial(group_name: &str) {
    if group_name.is_empty() {
        return;
    }
    let trial = FieldTrialList::factory_get_field_trial(
        SEED_FILE_TRIAL,
        100,
        DEFAULT_GROUP,
        &FixedEntropy(0.9),
        0,
    );
    trial.append_group(group_name, 100 as Probability);
}

/// The histogram suffix that the C++ fixtures pick for a seed.
pub(crate) fn histogram_suffix_for(fields: SeedFieldsPrefs) -> &'static str {
    if fields.seed.contains("Safe") {
        "Safe"
    } else {
        "Latest"
    }
}

/// `SeedReaderWriterTestParams`: one instance of the parameterized tests.
#[derive(Clone, Copy)]
pub(crate) struct Param {
    pub(crate) fields: SeedFieldsPrefs,
    pub(crate) group: &'static str,
    pub(crate) channel: Channel,
}

impl Param {
    pub(crate) fn has_geo_level1_pref(&self) -> bool {
        self.fields.session_geo_level1.is_some()
    }
}

/// The C++ fixture: the Local State, the two queues, the timer, the histograms,
/// the entropy providers and a temporary directory.
pub(crate) struct Fixture {
    pub(crate) local_state: Rc<PrefService>,
    /// `file_writer_thread_`.
    pub(crate) file_queue: TaskQueue,
    /// The owning sequence: the test thread.
    pub(crate) main_queue: TaskQueue,
    pub(crate) temp_dir: TempDir,
    pub(crate) timer: Rc<MockTimer>,
    pub(crate) histograms: Histograms,
    pub(crate) providers: EntropyProviders<'static>,
}

/// How a test builds its reader.
pub(crate) struct ReaderOptions {
    /// The seed file directory. Empty means there is no seed file.
    pub(crate) dir: PathBuf,
    pub(crate) fields: SeedFieldsPrefs,
    pub(crate) channel: Channel,
    /// Whether the reader gets the entropy providers.
    pub(crate) with_providers: bool,
    pub(crate) deferred: bool,
    /// The file queue to use. `None` uses the fixture's file queue.
    pub(crate) file_queue: Option<TaskQueue>,
}

impl Fixture {
    /// Sets up the fixture of one test instance. Clears the field trials of the
    /// thread first, as each C++ test starts with none.
    pub(crate) fn new() -> Self {
        FieldTrialList::reset_for_testing();
        let providers = EntropyProviders::new(
            &UNUSED_PRIMITIVES,
            "",
            ValueInRange { value: 0, range: 1 },
            "",
            false,
        );
        Self {
            local_state: make_local_state(),
            file_queue: TaskQueue::default(),
            main_queue: TaskQueue::default(),
            temp_dir: TempDir::new(),
            timer: Rc::new(MockTimer::default()),
            histograms: Histograms::default(),
            providers,
        }
    }

    /// The fixture of a test instance with a group: the trial is set up first.
    pub(crate) fn with_group(group: &str) -> Self {
        let fixture = Self::new();
        set_up_seed_file_trial(group);
        fixture
    }

    /// The seed file path of the fixture.
    pub(crate) fn seed_file_path(&self) -> PathBuf {
        self.temp_dir.seed_file()
    }

    /// `file_writer_thread_.FlushForTesting()`: runs the queued file work.
    pub(crate) fn flush_file(&self) {
        self.file_queue.run_until_idle();
    }

    /// Runs the owning sequence until it is idle. In C++ this is
    /// `RunLoop().RunUntilIdle()` and `FlushMainSequence()`.
    pub(crate) fn run_main(&self) {
        self.main_queue.run_until_idle();
    }

    /// Runs the file and the owning sequence until neither has immediate work.
    /// Delayed tasks, such as the write timer, stay queued, as in C++ until
    /// time is advanced. Each pass can post tasks to the other queue, so a few
    /// passes are run.
    pub(crate) fn settle(&self) {
        for _ in 0..SETTLE_PASSES {
            self.flush_file();
            self.run_main();
        }
    }

    /// Makes a reader for the options.
    pub(crate) fn reader(&self, options: &ReaderOptions) -> SeedReaderWriter {
        let providers = options.with_providers.then_some(&self.providers);
        let file_queue = options
            .file_queue
            .clone()
            .unwrap_or_else(|| self.file_queue.clone());
        SeedReaderWriter::new(
            self.local_state.clone(),
            SeedReaderWriterParams {
                seed_file_dir: &options.dir,
                seed_filename: SEED_FILENAME,
                fields_prefs: options.fields,
                channel: options.channel,
                entropy_providers: providers,
                histogram_suffix: histogram_suffix_for(options.fields),
                codec: Rc::new(FakeCodec),
                histograms: self.histograms.clone(),
                file_task_runner: Some(file_queue),
                owner_queue: Some(self.main_queue.clone()),
                startup_read_mode: if options.deferred {
                    StartupReadMode::Deferred
                } else {
                    StartupReadMode::Eager
                },
            },
        )
    }

    /// A reader in the usual test setup: the temporary directory, the
    /// entropy providers, and the file queue.
    pub(crate) fn default_reader(&self, param: &Param) -> SeedReaderWriter {
        let reader = self.reader(&ReaderOptions {
            dir: self.temp_dir.path().to_path_buf(),
            fields: param.fields,
            channel: param.channel,
            with_providers: true,
            deferred: false,
            file_queue: None,
        });
        reader.set_timer_for_testing(self.timer.clone());
        reader
    }

    /// The reader of a test that makes its own reader.
    pub(crate) fn deferred_reader(&self, param: &Param) -> SeedReaderWriter {
        self.reader(&ReaderOptions {
            dir: self.temp_dir.path().to_path_buf(),
            fields: param.fields,
            channel: param.channel,
            with_providers: true,
            deferred: true,
            file_queue: None,
        })
    }

    /// `ReadStoredSeedInfo()`: the seed file as it is on disk, decoded.
    pub(crate) fn read_stored_seed_info(&self) -> StoredSeedFileInfo {
        let bytes = fs::read(self.seed_file_path()).expect("the seed file is readable");
        let uncompressed =
            SeedReaderWriter::uncompress_from_seed_file_for_testing(&FakeCodec, &bytes)
                .expect("the seed file decompresses");
        StoredSeedFileInfo::decode(&uncompressed).expect("the seed file parses")
    }

    /// `base::WriteFile()`.
    pub(crate) fn write_file(&self, bytes: &[u8]) {
        fs::write(self.seed_file_path(), bytes).expect("the seed file is written");
    }

    /// `SeedReaderWriter::CompressForSeedFileForTesting()` of a stored seed.
    pub(crate) fn compress_stored(stored: &StoredSeedFileInfo) -> Vec<u8> {
        SeedReaderWriter::compress_for_seed_file_for_testing(&FakeCodec, &stored.encode())
            .expect("the fake codec compresses")
    }

    /// `ReadSeedDataOnStartup()` with the data and the signature.
    pub(crate) fn read_on_startup(reader: &SeedReaderWriter) -> (LoadSeedResult, Vec<u8>, String) {
        let mut data = Vec::new();
        let mut signature = String::new();
        let result = reader.read_seed_data_on_startup(&mut data, Some(&mut signature));
        (result, data, signature)
    }
}

/// `CreateVariationsSeed()`: the bytes of a seed with one study.
pub(crate) fn create_variations_seed() -> Vec<u8> {
    b"variations seed with TestStudy".to_vec()
}

/// `CreateTooLargeData()`.
pub(crate) fn create_too_large_data() -> Vec<u8> {
    vec![b'A'; SeedReaderWriter::max_uncompressed_seed_size_for_testing() + 1]
}

/// `CreateValidSizeData()`.
pub(crate) fn create_valid_size_data() -> Vec<u8> {
    vec![b'A'; SeedReaderWriter::max_uncompressed_seed_size_for_testing()]
}

/// `Gzip()`: the fake gzip of `data`.
pub(crate) fn gzip(data: &[u8]) -> Vec<u8> {
    FakeCodec
        .gzip_compress(data)
        .expect("the fake codec compresses")
}

/// `base::Base64Encode()`, written over whole 3-byte groups because the seeds
/// used here are up to 50 MB and the test build is not optimized.
pub(crate) fn base64(data: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::with_capacity(data.len().div_ceil(3) * 4);
    let mut groups = data.chunks_exact(3);
    for group in &mut groups {
        let word = u32::from(group[0]) << 16 | u32::from(group[1]) << 8 | u32::from(group[2]);
        for shift in [18, 12, 6, 0] {
            out.push(ALPHABET[((word >> shift) & 63) as usize]);
        }
    }
    let rest = groups.remainder();
    if !rest.is_empty() {
        let mut word = 0u32;
        for i in 0..3 {
            word = word << 8 | u32::from(rest.get(i).copied().unwrap_or(0));
        }
        for (i, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            if i <= rest.len() {
                out.push(ALPHABET[((word >> shift) & 63) as usize]);
            } else {
                out.push(b'=');
            }
        }
    }
    String::from_utf8(out).unwrap_or_default()
}

/// `base::Time::Now()` of the tests: a fixed time after the origin.
pub(crate) fn now() -> Time {
    Time::from_origin(TimeDelta::from_micros(1_750_000_000_000_000))
}

/// `base::Days()`.
pub(crate) fn days(n: i64) -> TimeDelta {
    TimeDelta::from_days(n)
}

/// The `StoredSeedInfo` that `CreateStoredSeedInfo()` makes.
pub(crate) fn create_stored_seed_info() -> StoredSeedFileInfo {
    let mut stored = StoredSeedFileInfo {
        data: Some(create_variations_seed()),
        ..StoredSeedFileInfo::default()
    };
    stored.fields.signature = Some("signature".to_owned());
    stored.fields.milestone = Some(92);
    stored.fields.session_country_code = Some("us".to_owned());
    stored.fields.session_geo_level1 = Some("us-ny".to_owned());
    stored.fields.seed_date = Some(1234);
    stored
}
