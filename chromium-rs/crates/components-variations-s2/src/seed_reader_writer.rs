// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/variations/seed_reader_writer.{h,cc}`: reads and writes
//! the variations seed, in a seed file or in Local State.
//!
//! The C++ class is used from one sequence. Here that sequence is one
//! [`TaskQueue`]. Work that C++ runs on the file task runner is a task on that
//! queue, and the reply is a task that is posted after it. The C++ weak pointers
//! are `Weak` references to the shared state, and a flag tells whether the
//! handle is still alive.
//!
//! The zstd and gzip calls are taken from a [`SeedCodec`]. The seed file is
//! written by [`SeedFileWriter`], which keeps the 1 second interval and the
//! failure path of `ImportantFileWriter`.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::strings::base64_encode;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_base::value::Value;
use components_prefs_s2::pref_service::PrefService;
use components_variations_s1::entropy_provider::{EntropyProvider, EntropyProviders};
use components_variations_s1::metrics::{LoadSeedResult, StoreSeedResult};
use components_variations_s1::pref_names as prefs;

use crate::channel::Channel;
use crate::field_trial::FieldTrialList;
use crate::seed_codec::SeedCodec;
use crate::seed_file_info::StoredSeedFileInfo;
use crate::seed_file_writer::{
    DataProducer, OneShotTimer, SeedDataSerializer, SeedFileWriter, SEED_WRITER_HISTOGRAM_SUFFIX,
};

/// Trial and group names for the seed file experiment.
pub const SEED_FILE_TRIAL: &str = "SeedFileTrial";
pub const DEFAULT_GROUP: &str = "Default";
pub const CONTROL_GROUP: &str = "Control_V16";
/// The group for Linux and ChromeOS. Android and iOS use `SeedFiles_V16`,
/// which is not ported.
pub const SEED_FILES_GROUP: &str = "SeedFilesLaunched";

/// A sentinel value that may be stored as the latest variations seed value in
/// to indicate that the latest seed is identical to the safe seed. Used to avoid
/// duplicating storage space.
pub const IDENTICAL_TO_SAFE_SEED_SENTINEL: &str = "safe_seed_content";

/// A corrupt seed could result in a very large buffer being allocated which
/// could crash the process. The maximum size of an uncompressed seed at 50 MiB.
const MAX_UNCOMPRESSED_SEED_SIZE: usize = 50 * 1024 * 1024;

/// The interval of the seed file writer, `base::Seconds(1)`.
const SEED_FILE_COMMIT_INTERVAL: TimeDelta = TimeDelta::from_secs(1);

/// Represents seed-related info kept in memory after initialization.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SeedInfo {
    /// base64-encoded signature of the seed.
    pub signature: String,
    /// The milestone with which the seed was fetched.
    pub milestone: i32,
    /// Date used for study date checks. Is a server-provided timestamp.
    pub seed_date: Time,
    /// The time at which the seed was fetched. A client-side timestamp.
    pub client_fetch_time: Time,
    /// Latest country code fetched from the server.
    pub session_country_code: String,
    /// Latest administrative area code fetched from the server.
    pub session_geo_level1: String,
    /// Country code used for evaluating permanent consistency studies.
    pub permanent_country_code: String,
    /// Chrome version at the time `permanent_country_code` was updated.
    pub permanent_country_version: String,
}

/// Groups the data from a seed and other seed-related info that is validated
/// and ready to be stored in a seed file or local state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ValidatedSeedInfo {
    /// The seed data, which is binary.
    pub seed_data: Vec<u8>,
    pub signature: String,
    pub milestone: i32,
    pub seed_date: Time,
    pub client_fetch_time: Time,
    pub session_country_code: String,
    pub session_geo_level1: String,
    pub permanent_country_code: String,
    pub permanent_country_version: String,
}

/// The prefs that hold the seed and its related fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeedFieldsPrefs {
    pub seed: &'static str,
    pub signature: &'static str,
    pub milestone: &'static str,
    pub seed_date: &'static str,
    pub client_fetch_time: &'static str,
    pub session_country_code: &'static str,
    /// `None` when the geo level 1 is not stored in Local State.
    pub session_geo_level1: Option<&'static str>,
    pub permanent_country_code_version: &'static str,
}

pub const REGULAR_SEED_FIELDS_PREFS: SeedFieldsPrefs = SeedFieldsPrefs {
    seed: prefs::VARIATIONS_COMPRESSED_SEED,
    signature: prefs::VARIATIONS_SEED_SIGNATURE,
    milestone: prefs::VARIATIONS_SEED_MILESTONE,
    seed_date: prefs::VARIATIONS_SEED_DATE,
    client_fetch_time: prefs::VARIATIONS_LAST_FETCH_TIME,
    session_country_code: prefs::VARIATIONS_COUNTRY,
    session_geo_level1: Some(prefs::VARIATIONS_GEO_LEVEL1),
    permanent_country_code_version: prefs::VARIATIONS_PERMANENT_CONSISTENCY_COUNTRY,
};

pub const SAFE_SEED_FIELDS_PREFS: SeedFieldsPrefs = SeedFieldsPrefs {
    seed: prefs::VARIATIONS_SAFE_COMPRESSED_SEED,
    signature: prefs::VARIATIONS_SAFE_SEED_SIGNATURE,
    milestone: prefs::VARIATIONS_SAFE_SEED_MILESTONE,
    seed_date: prefs::VARIATIONS_SAFE_SEED_DATE,
    client_fetch_time: prefs::VARIATIONS_SAFE_SEED_FETCH_TIME,
    session_country_code: prefs::VARIATIONS_SAFE_SEED_SESSION_CONSISTENCY_COUNTRY,
    session_geo_level1: None,
    permanent_country_code_version: prefs::VARIATIONS_SAFE_SEED_PERMANENT_CONSISTENCY_COUNTRY,
};

/// Whether the seed file is read when the reader is created, or on first use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartupReadMode {
    /// Initialize Seed File readers synchronously during construction.
    Eager,
    /// Initialize Seed File readers on first access. Local State is always
    /// ready.
    Deferred,
}

/// Where the seed was read from, as recorded in `Variations.SeedSource`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeedSource {
    NoSource = 0,
    LocalState = 1,
    SeedFile = 2,
}

/// Result of a seed read, the seed data, and the signature. The seed data and
/// signature should only be used if the result is `LoadSeedResult::Success`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadSeedDataResult {
    pub result: LoadSeedResult,
    pub seed_data: Vec<u8>,
    pub signature: String,
}

pub type ReadSeedDataCallback = Box<dyn FnOnce(ReadSeedDataResult)>;

/// The storage format of the seed data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SeedStorageFormat {
    // `kCompressed` is deprecated in C++ and no caller uses it.
    /// The seed is compressed and base64 encoded, for Local State.
    CompressedAndBase64Encoded,
    /// The seed data is not compressed or encoded.
    Raw,
}

type GetSeedDataCallback = Box<dyn FnOnce(SeedStorageFormat, Vec<u8>, String)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StartupReadState {
    /// Deferred initialization has not started.
    NotStarted,
    /// A background initialization read is pending.
    Reading,
    /// Metadata is available; the payload may have been purged.
    Complete,
}

/// The file contents and the Local State fallback, for initialization.
struct StartupReadResult {
    seed_file_result: Result<StoredSeedFileInfo, LoadSeedResult>,
    /// Decoded Local State payload when fallback is allowed. `None` means
    /// fallback was not attempted.
    fallback_seed_data: Option<Vec<u8>>,
    /// Whether the failed read found no seed file.
    seed_file_missing: bool,
}

/// The parameters of [`SeedReaderWriter::new`], which are many.
pub struct SeedReaderWriterParams<'a> {
    /// The directory of the seed file. Empty when there is no seed file.
    pub seed_file_dir: &'a Path,
    /// The base name of the seed file.
    pub seed_filename: &'a str,
    pub fields_prefs: SeedFieldsPrefs,
    pub channel: Channel,
    /// Provides the entropy for the seed file trial. `None` means the client
    /// does not take part in the experiment.
    pub entropy_providers: Option<&'a EntropyProviders<'a>>,
    /// Appended to the names of the histograms: "Latest" or "Safe".
    pub histogram_suffix: &'a str,
    pub codec: Rc<dyn SeedCodec>,
    /// Where the histograms are recorded.
    pub histograms: Histograms,
    /// The queue for the file work. `None` makes a new queue.
    pub file_task_runner: Option<TaskQueue>,
    /// The queue of the owning sequence, where the replies of the file work and
    /// the callbacks run. `None` uses the file queue, so both run on one queue.
    pub owner_queue: Option<TaskQueue>,
    pub startup_read_mode: StartupReadMode,
}

struct State {
    /// Stored seed info. The seed data is `None` when it is not in memory.
    stored: StoredSeedFileInfo,
    /// Whether the seed payload may be removed from memory after initialization
    /// and persistence.
    seed_purgeable_from_memory: bool,
    startup_read_state: StartupReadState,
    /// True until the asynchronous initialization reply and all queued readers
    /// finish.
    startup_read_pending: bool,
    /// Readers waiting for initialization; each reads the state when it runs.
    pending_read_callbacks: Vec<Box<dyn FnOnce()>>,
    /// Whether the seed payload in Local State should be cleared after a
    /// successful file write following migration.
    clear_local_state_seed_after_write: bool,
    /// Number of background file writes that have been scheduled and have not
    /// yet finished.
    pending_background_writes: i32,
    /// Callbacks waiting until no seed-file write remains scheduled or in flight
    /// and the final background seed-file write completes successfully.
    on_successful_write_callbacks: Vec<Box<dyn FnOnce()>>,
}

/// The shared state of a reader. The handle is the only strong reference, and
/// the callbacks hold weak ones.
struct Inner {
    self_weak: Weak<Inner>,
    /// False once the handle is dropped. Weak callbacks check it.
    handle_alive: Cell<bool>,
    local_state: Rc<PrefService>,
    fields_prefs: SeedFieldsPrefs,
    file_task_runner: TaskQueue,
    /// The queue of the owning sequence. Replies from the file work run here.
    owner_queue: TaskQueue,
    codec: Rc<dyn SeedCodec>,
    histograms: Histograms,
    /// Null when there is no seed file.
    seed_writer: Option<SeedFileWriter>,
    histogram_suffix: String,
    /// Whether to check for the presence of the seed file before reading it.
    check_missing_seed_file: bool,
    state: RefCell<State>,
}

/// Handles reading and writing seeds to disk.
pub struct SeedReaderWriter {
    inner: Rc<Inner>,
}

impl Drop for SeedReaderWriter {
    fn drop(&mut self) {
        self.inner.commit_pending_write();
        self.inner.handle_alive.set(false);
    }
}

// ---------------------------------------------------------------------------
// Free functions (the anonymous namespace of the C++ file).
// ---------------------------------------------------------------------------

/// The data as it is compared with the sentinel.
fn sentinel() -> &'static [u8] {
    IDENTICAL_TO_SAFE_SEED_SENTINEL.as_bytes()
}

/// Returns the file path used to store a seed. If `seed_file_dir` is empty, an
/// empty file path is returned.
fn get_file_path(seed_file_dir: &Path, filename: &str) -> PathBuf {
    if seed_file_dir.as_os_str().is_empty() {
        PathBuf::new()
    } else {
        seed_file_dir.join(filename)
    }
}

/// Returns true if the client is eligible to participate in the seed file trial.
fn is_eligible_for_seed_file_trial(channel: Channel, seed_file_dir: &Path) -> bool {
    !seed_file_dir.as_os_str().is_empty()
        && matches!(
            channel,
            Channel::Canary | Channel::Dev | Channel::Beta | Channel::Stable
        )
}

/// Sets up the seed file experiment, which only some clients are eligible for.
/// Linux and ChromeOS: the control group has no probability, and the seed
/// files group has all of it.
fn set_up_seed_file_trial(entropy_provider: &dyn EntropyProvider) {
    // Verify that the field trial has not already been set up. This may be the
    // case if a SeedReaderWriter associated with a safe seed calls this function
    // before one associated with a latest seed or vice versa.
    if FieldTrialList::trial_exists(SEED_FILE_TRIAL) {
        return;
    }
    let trial = FieldTrialList::factory_get_field_trial(
        SEED_FILE_TRIAL,
        100,
        DEFAULT_GROUP,
        entropy_provider,
        1,
    );
    trial.append_group(CONTROL_GROUP, 0);
    trial.append_group(SEED_FILES_GROUP, 100);
}

/// The permanent country code and version. For the safe seed, version always
/// will be empty.
#[derive(Debug, Default, PartialEq, Eq)]
struct PermanentCountryVersion {
    country: String,
    version: String,
}

/// Returns the permanent country code and version.
fn get_permanent_country_version(
    local_state: &PrefService,
    pref_name: &str,
) -> PermanentCountryVersion {
    // The safe seed pref is a string, while the latest seed pref is a list.
    if pref_name == prefs::VARIATIONS_SAFE_SEED_PERMANENT_CONSISTENCY_COUNTRY {
        return PermanentCountryVersion {
            country: local_state.get_string(pref_name),
            version: String::new(),
        };
    }
    let list_value = local_state.get_list(pref_name);
    let mut result = PermanentCountryVersion::default();
    // The version is not checked here, as it is done later by
    // VariationsFieldTrialCreatorBase::LoadPermanentConsistencyCountry().
    if let [version, country] = list_value.as_slice() {
        if let Some(stored_version) = version.as_str() {
            result.version = stored_version.to_owned();
        }
        if let Some(stored_country) = country.as_str() {
            result.country = stored_country.to_owned();
        }
    }
    result
}

/// Stores the permanent country code and version in local state. For the safe
/// seed, the version is always empty.
fn set_permanent_country_version(
    local_state: &PrefService,
    pref_name: &str,
    country_code: &str,
    version: &str,
) {
    if pref_name == prefs::VARIATIONS_SAFE_SEED_PERMANENT_CONSISTENCY_COUNTRY {
        local_state.set_string(pref_name, country_code);
    } else {
        local_state.set_list(
            pref_name,
            vec![
                Value::String(version.to_owned()),
                Value::String(country_code.to_owned()),
            ],
        );
    }
}

/// Whether the seed data is stored as it is: an empty seed, or the sentinel.
fn should_store_without_processing(seed_data: &[u8]) -> bool {
    seed_data.is_empty() || seed_data == sentinel()
}

/// `TimeToProtoTime()`: microseconds since the Windows epoch.
fn time_to_proto_time(time: Time) -> i64 {
    time.since_origin().in_micros()
}

/// `SeedReaderWriter::ProtoTimeToTime()`.
pub fn proto_time_to_time(proto_time: i64) -> Time {
    Time::from_origin(TimeDelta::from_micros(proto_time))
}

fn should_check_missing_seed_file(channel: Channel) -> bool {
    matches!(channel, Channel::Canary | Channel::Dev | Channel::Beta)
}

/// Sets the Geo Level1 pref value if its pref name exists.
fn set_geo_level1_pref(prefs: &SeedFieldsPrefs, local_state: &PrefService, value: &str) {
    if let Some(name) = prefs.session_geo_level1 {
        local_state.set_string(name, value);
    }
}

/// Sets the seed date pref value if `seed_date` is not null. Keeps the stored
/// value otherwise.
fn set_seed_date_pref(prefs: &SeedFieldsPrefs, local_state: &PrefService, seed_date: Time) {
    if !seed_date.is_null() {
        local_state.set_time(prefs.seed_date, seed_date);
    }
}

/// Gets the Geo Level1 pref value if its pref name exists. Returns an empty
/// string otherwise.
fn get_geo_level1_pref(prefs: &SeedFieldsPrefs, local_state: &PrefService) -> String {
    match prefs.session_geo_level1 {
        Some(name) => local_state.get_string(name),
        None => String::new(),
    }
}

/// Decodes standard base64 with a lookup table, since seeds are up to 50 MB.
/// Padding is required, whitespace is an error, and non-zero spare bits are an
/// error. The C++ stored seed is decoded with `base::Base64DecodeEarlyStartup`,
/// which calls the `modp_b64` decoder. Its source is not in the source tree, so
/// these rules were not compared with it.
fn decode_base64(text: &str) -> Option<Vec<u8>> {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    const INVALID: u8 = 0xFF;
    let mut table = [INVALID; 256];
    for (digit, &byte) in ALPHABET.iter().enumerate() {
        table[usize::from(byte)] = digit as u8;
    }
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return None;
    }
    let body = bytes
        .strip_suffix(b"==")
        .or_else(|| bytes.strip_suffix(b"="))
        .unwrap_or(bytes);
    let mut out = Vec::with_capacity(body.len() / 4 * 3 + 2);
    let mut groups = body.chunks_exact(4);
    for group in &mut groups {
        let mut word = 0u32;
        for &byte in group {
            let digit = table[usize::from(byte)];
            if digit == INVALID {
                return None;
            }
            word = word << 6 | u32::from(digit);
        }
        out.extend_from_slice(&[(word >> 16) as u8, (word >> 8) as u8, word as u8]);
    }
    // The remainder has 2 or 3 digits, whose spare bits must be zero.
    let rest = groups.remainder();
    let (mut word, mut bits) = (0u32, 0u32);
    for &byte in rest {
        let digit = table[usize::from(byte)];
        if digit == INVALID {
            return None;
        }
        word = word << 6 | u32::from(digit);
        bits += 6;
    }
    while bits >= 8 {
        bits -= 8;
        out.push((word >> bits) as u8);
    }
    (word & ((1 << bits) - 1) == 0).then_some(out)
}

/// `DecodeLocalStateSeedData()`: the uncompressed seed from Local State, or
/// nothing when it is not valid.
fn decode_local_state_seed_data(stored_seed_data: &str, codec: &dyn SeedCodec) -> Vec<u8> {
    // If the seed is empty or the sentinel value, we don't need to decode it.
    if stored_seed_data == IDENTICAL_TO_SAFE_SEED_SENTINEL || stored_seed_data.is_empty() {
        return stored_seed_data.as_bytes().to_vec();
    }
    match decode_base64(stored_seed_data) {
        // An empty seed is not gzip data, but it is still written.
        Some(decoded) if decoded.is_empty() => Vec::new(),
        Some(decoded) => codec.gzip_uncompress(&decoded).unwrap_or_default(),
        None => Vec::new(),
    }
}

/// Records a duration in milliseconds, as `UmaHistogramTimes` does.
fn record_time(histograms: &Histograms, name: &str, duration: TimeDelta) {
    histograms.record(name, duration.in_millis());
}

/// `Uncompress()`: zstd data to its contents. The size is read from the frame,
/// and is checked against the limit before anything is allocated.
fn uncompress(
    compressed: &[u8],
    histogram_suffix: &str,
    codec: &dyn SeedCodec,
    histograms: &Histograms,
    clock: &TaskQueue,
) -> Result<Vec<u8>, LoadSeedResult> {
    let start_time = clock.now_ticks();
    let uncompressed_size = codec
        .zstd_frame_content_size(compressed)
        .ok_or(LoadSeedResult::ZstdContentSizeError)?;
    if uncompressed_size > MAX_UNCOMPRESSED_SEED_SIZE as u64 {
        return Err(LoadSeedResult::ExceedsUncompressedSizeLimit);
    }
    let uncompressed_size = usize::try_from(uncompressed_size)
        .map_err(|_| LoadSeedResult::ExceedsUncompressedSizeLimit)?;
    let actual_compressed_size = codec
        .zstd_find_frame_compressed_size(compressed)
        .ok_or(LoadSeedResult::CorruptZstd)?;
    let frame = compressed
        .get(..actual_compressed_size)
        .ok_or(LoadSeedResult::CorruptZstd)?;
    let mut uncompressed_contents = codec
        .zstd_decompress(frame, uncompressed_size)
        .ok_or(LoadSeedResult::CorruptZstd)?;
    // The buffer has the declared size, as in C++: the bytes that the
    // decompressor did not write are zero.
    uncompressed_contents.resize(uncompressed_size, 0);
    record_time(
        histograms,
        &format!("Variations.SeedFile.DecompressionTime.{histogram_suffix}"),
        clock.now_ticks() - start_time,
    );
    Ok(uncompressed_contents)
}

/// `ReadSeedInfoFromFile()`.
fn read_seed_info_from_file(
    file_path: &Path,
    check_missing_seed_file: bool,
    histogram_suffix: &str,
    codec: &dyn SeedCodec,
    histograms: &Histograms,
    clock: &TaskQueue,
) -> Result<StoredSeedFileInfo, LoadSeedResult> {
    if check_missing_seed_file && !file_path.exists() {
        return Err(LoadSeedResult::FileNotFound);
    }
    let seed_file_data = std::fs::read(file_path).map_err(|_| LoadSeedResult::ErrorReadingFile)?;
    if seed_file_data.is_empty() {
        return Err(LoadSeedResult::Empty);
    }
    let uncompressed = uncompress(&seed_file_data, histogram_suffix, codec, histograms, clock)?;
    StoredSeedFileInfo::decode(&uncompressed).map_err(|_| LoadSeedResult::SeedInfoParseToProtoError)
}

/// `DoSerialize()`: the compressed seed info that is written to the seed file.
/// Runs the `on_serialize_failed` callback and gives nothing when that fails.
fn do_serialize(
    mut seed_info: StoredSeedFileInfo,
    file_path: &Path,
    histogram_suffix: &str,
    codec: &dyn SeedCodec,
    histograms: &Histograms,
    clock: &TaskQueue,
    on_serialize_failed: Box<dyn FnOnce()>,
) -> Option<Vec<u8>> {
    if !seed_info.has_data() {
        // If the seed data was purged from memory, read it from the existing
        // file first to preserve the seed data and signature.
        match read_seed_info_from_file(file_path, false, histogram_suffix, codec, histograms, clock)
        {
            Ok(read) => seed_info.data = Some(read.data.unwrap_or_default()),
            Err(_) => {
                // Without the existing file, the update cannot be written
                // without destroying the seed data.
                on_serialize_failed();
                return None;
            }
        }
    }
    let uncompressed_data = seed_info.encode();
    let start_time = clock.now_ticks();
    let Some(compressed_seed_info) = codec.zstd_compress(&uncompressed_data) else {
        on_serialize_failed();
        return None;
    };
    record_time(
        histograms,
        &format!("Variations.SeedFile.CompressionTime.{histogram_suffix}"),
        clock.now_ticks() - start_time,
    );
    Some(compressed_seed_info)
}

/// `ReadSeedFileForInitialization()`: reads the seed file, and decodes the Local
/// State fallback only if the file is missing or unreadable.
fn read_seed_file_for_initialization(
    seed_file_path: &Path,
    check_missing_seed_file: bool,
    histogram_suffix: &str,
    codec: &dyn SeedCodec,
    histograms: &Histograms,
    clock: &TaskQueue,
    local_state_seed_data: &str,
) -> StartupReadResult {
    let seed_file_result = read_seed_info_from_file(
        seed_file_path,
        check_missing_seed_file,
        histogram_suffix,
        codec,
        histograms,
        clock,
    );
    let mut fallback_seed_data = None;
    let mut seed_file_missing = false;
    if let Err(error) = &seed_file_result {
        if matches!(
            error,
            LoadSeedResult::ErrorReadingFile | LoadSeedResult::FileNotFound
        ) {
            fallback_seed_data = Some(decode_local_state_seed_data(local_state_seed_data, codec));
            seed_file_missing = *error == LoadSeedResult::FileNotFound || !seed_file_path.exists();
        }
    }
    StartupReadResult {
        seed_file_result,
        fallback_seed_data,
        seed_file_missing,
    }
}

/// `ProcessStoredSeedData()`: the seed and signature of the stored data, after
/// decompression. Writes `seed_data` and `signature` only on success.
fn process_stored_seed_data(
    storage_format: SeedStorageFormat,
    stored_seed_data: &[u8],
    stored_seed_signature: &str,
    codec: &dyn SeedCodec,
    seed_data: &mut Vec<u8>,
    signature: Option<&mut String>,
) -> LoadSeedResult {
    if stored_seed_data.is_empty() {
        return LoadSeedResult::Empty;
    }
    // The latest seed might be aliased to the safe seed, which needs no
    // signature.
    if stored_seed_data == sentinel() {
        *seed_data = stored_seed_data.to_vec();
        return LoadSeedResult::Success;
    }
    match storage_format {
        SeedStorageFormat::Raw => *seed_data = stored_seed_data.to_vec(),
        SeedStorageFormat::CompressedAndBase64Encoded => {
            // Clients not using a seed file get seed data from local state,
            // which holds it base64 encoded.
            let decoded = std::str::from_utf8(stored_seed_data)
                .ok()
                .and_then(decode_base64)
                .ok_or(LoadSeedResult::CorruptBase64);
            let decoded = match decoded {
                Ok(decoded) => decoded,
                Err(error) => return error,
            };
            match decompress_gzip(&decoded, codec) {
                Ok(uncompressed) => *seed_data = uncompressed,
                Err(error) => return error,
            }
        }
    }
    if let Some(signature) = signature {
        *signature = stored_seed_signature.to_owned();
    }
    LoadSeedResult::Success
}

/// Gzip-decompresses `compressed`, after the size limit is checked.
fn decompress_gzip(compressed: &[u8], codec: &dyn SeedCodec) -> Result<Vec<u8>, LoadSeedResult> {
    if codec.gzip_uncompressed_size(compressed) > MAX_UNCOMPRESSED_SEED_SIZE {
        return Err(LoadSeedResult::ExceedsUncompressedSizeLimit);
    }
    codec
        .gzip_uncompress(compressed)
        .ok_or(LoadSeedResult::CorruptGzip)
}

/// Compresses `data` for a seed file. Returns `None` on failure.
fn compress_for_seed_file(data: &[u8], codec: &dyn SeedCodec) -> Option<Vec<u8>> {
    codec.zstd_compress(data)
}

// ---------------------------------------------------------------------------
// Inner: the state and the logic of SeedReaderWriter.
// ---------------------------------------------------------------------------

impl Inner {
    /// Whether the handle is still alive.
    fn alive(&self) -> bool {
        self.handle_alive.get()
    }

    fn seed_path(&self) -> PathBuf {
        self.seed_writer
            .as_ref()
            .map(|writer| writer.path().to_path_buf())
            .unwrap_or_default()
    }

    /// `ShouldUseSeedFile()`: a writer exists, and the client is in the seed
    /// files group.
    fn should_use_seed_file(&self) -> bool {
        self.seed_writer.is_some()
            && FieldTrialList::find_full_name(SEED_FILE_TRIAL) == SEED_FILES_GROUP
    }

    /// `HasPendingWrite()`.
    fn has_pending_write(&self) -> bool {
        self.seed_writer
            .as_ref()
            .is_some_and(SeedFileWriter::has_pending_write)
    }

    /// `ScheduleWriteWithBackgroundDataSerializer(this)`.
    fn schedule_writer(&self) {
        if let Some(writer) = &self.seed_writer {
            let serializer: Weak<dyn SeedDataSerializer> = self.self_weak.clone();
            writer.schedule_write_with_background_data_serializer(serializer);
        }
    }

    /// `ShouldClearSeedDataFromMemory()` for a state that is borrowed.
    fn should_clear_seed_data_locked(&self, state: &State) -> bool {
        state.seed_purgeable_from_memory
            && !state.startup_read_pending
            && !self.has_pending_write()
            && state.pending_background_writes == 0
            && state
                .stored
                .data
                .as_ref()
                .is_some_and(|data| !data.is_empty() && data.as_slice() != sentinel())
    }

    fn should_clear_seed_data_from_memory(&self) -> bool {
        let state = self.state.borrow();
        self.should_clear_seed_data_locked(&state)
    }

    /// Drops the seed data from memory when that is allowed.
    fn clear_seed_data_if_allowed(&self) {
        if self.should_clear_seed_data_from_memory() {
            self.state.borrow_mut().stored.data = None;
        }
    }

    /// `ClearSeedDataField()`: releases the data.
    fn clear_seed_data_field(&self) {
        self.state.borrow_mut().stored.data = None;
    }

    /// `ScheduleSeedFileWrite()`.
    fn schedule_seed_file_write(&self, seed_info: ValidatedSeedInfo) -> StoreSeedResult {
        {
            let mut state = self.state.borrow_mut();
            // Set `stored` now. The background serialization reads it when the
            // write runs, so later calls before the write replace these values.
            state.stored.data = Some(seed_info.seed_data.clone());
            state.stored.fields.signature = Some(seed_info.signature.clone());
            state.stored.fields.milestone = Some(seed_info.milestone as u32);
        }

        // The timestamps are read from local state. Keep the copy in the seed
        // file up to date too, since it is written anyway.
        set_seed_date_pref(&self.fields_prefs, &self.local_state, seed_info.seed_date);
        let seed_date = self.local_state.get_time(self.fields_prefs.seed_date);
        self.local_state.set_time(
            self.fields_prefs.client_fetch_time,
            seed_info.client_fetch_time,
        );
        {
            let mut state = self.state.borrow_mut();
            state.stored.fields.seed_date = Some(time_to_proto_time(seed_date));
            state.stored.fields.client_fetch_time =
                Some(time_to_proto_time(seed_info.client_fetch_time));

            // Only update the latest country code and administrative area if
            // country code is not empty.
            if !seed_info.session_country_code.is_empty() {
                state.stored.fields.session_country_code =
                    Some(seed_info.session_country_code.clone());
                state.stored.fields.session_geo_level1 = Some(seed_info.session_geo_level1.clone());
            }
            if !seed_info.permanent_country_code.is_empty() {
                state.stored.fields.permanent_country_code =
                    Some(seed_info.permanent_country_code.clone());
            }
            if !seed_info.permanent_country_version.is_empty() {
                state.stored.fields.permanent_version =
                    Some(seed_info.permanent_country_version.clone());
            }
        }

        self.schedule_writer();

        // Local state is still updated with the session country code, as it is
        // read there by other features. Keep geo level 1 in sync with it.
        // It is possible for the country code to be empty, e.g. if the seed was
        // fetched over HTTP (and hence untrusted). Keep the existing values then.
        if !seed_info.session_country_code.is_empty() {
            self.local_state.set_string(
                self.fields_prefs.session_country_code,
                &seed_info.session_country_code,
            );
            set_geo_level1_pref(
                &self.fields_prefs,
                &self.local_state,
                &seed_info.session_geo_level1,
            );
        }
        StoreSeedResult::Success
    }

    /// `ScheduleSeedFileClear()`.
    fn schedule_seed_file_clear(&self) {
        {
            let mut state = self.state.borrow_mut();
            // Empty seed data is kept in memory, so it is not read from disk.
            state.stored.data = Some(Vec::new());
            state.stored.fields.signature = None;
            state.stored.fields.milestone = None;
            state.stored.fields.seed_date = None;
            state.stored.fields.client_fetch_time = None;
        }
        self.schedule_writer();
    }

    /// `DeleteSeedFile()`: the file is removed on the file queue.
    fn delete_seed_file(&self) {
        let path = self.seed_path();
        self.file_task_runner.post(move || {
            let _ = std::fs::remove_file(path);
        });
    }

    /// `ScheduleLocalStateWrite()`.
    fn schedule_local_state_write(&self, seed_info: ValidatedSeedInfo) -> StoreSeedResult {
        // If the seed data is empty or it's the sentinel value, store the given
        // string without compressing.
        let seed_data = if should_store_without_processing(&seed_info.seed_data) {
            if seed_info.seed_data.is_empty() {
                String::new()
            } else {
                IDENTICAL_TO_SAFE_SEED_SENTINEL.to_owned()
            }
        } else {
            let Some(compressed_seed_data) = self.codec.gzip_compress(&seed_info.seed_data) else {
                return StoreSeedResult::FailedGzip;
            };
            base64_encode(&compressed_seed_data)
        };
        self.local_state
            .set_string(self.fields_prefs.seed, &seed_data);
        self.local_state
            .set_string(self.fields_prefs.signature, &seed_info.signature);
        self.local_state
            .set_integer(self.fields_prefs.milestone, seed_info.milestone);
        set_seed_date_pref(&self.fields_prefs, &self.local_state, seed_info.seed_date);
        self.local_state.set_time(
            self.fields_prefs.client_fetch_time,
            seed_info.client_fetch_time,
        );
        // It is possible for the country code to be empty, e.g. if the seed was
        // fetched over HTTP (and hence untrusted). Keep the existing values then.
        if !seed_info.session_country_code.is_empty() {
            self.local_state.set_string(
                self.fields_prefs.session_country_code,
                &seed_info.session_country_code,
            );
            set_geo_level1_pref(
                &self.fields_prefs,
                &self.local_state,
                &seed_info.session_geo_level1,
            );
        }
        // The version could be empty in case of the safe seed.
        if !seed_info.permanent_country_code.is_empty() {
            set_permanent_country_version(
                &self.local_state,
                self.fields_prefs.permanent_country_code_version,
                &seed_info.permanent_country_code,
                &seed_info.permanent_country_version,
            );
        }
        StoreSeedResult::Success
    }

    /// `StoreValidatedSeedInfo()`.
    fn store_validated_seed_info(&self, seed_info: ValidatedSeedInfo) -> StoreSeedResult {
        assert_eq!(
            self.state.borrow().startup_read_state,
            StartupReadState::Complete
        );
        if self.should_use_seed_file() {
            self.schedule_seed_file_write(seed_info)
        } else {
            self.schedule_local_state_write(seed_info)
        }
    }

    /// `ClearSeedInfo()`.
    fn clear_seed_info(&self) {
        assert_eq!(
            self.state.borrow().startup_read_state,
            StartupReadState::Complete
        );
        if self.should_use_seed_file() {
            self.schedule_seed_file_clear();
        } else {
            self.local_state.clear_pref(self.fields_prefs.seed);
            self.local_state.clear_pref(self.fields_prefs.signature);
            self.local_state.clear_pref(self.fields_prefs.milestone);
            // Clients with Local-State-based seeds attempt to delete the seed
            // file too: their device could have a stale one.
            if self.seed_writer.is_some() {
                self.delete_seed_file();
            }
        }
        self.local_state.clear_pref(self.fields_prefs.seed_date);
        self.local_state
            .clear_pref(self.fields_prefs.client_fetch_time);
    }

    /// `ClearSessionCountry()`.
    fn clear_session_country(&self) {
        assert_eq!(
            self.state.borrow().startup_read_state,
            StartupReadState::Complete
        );
        if self.should_use_seed_file() {
            {
                let mut state = self.state.borrow_mut();
                state.stored.fields.session_country_code = None;
                state.stored.fields.session_geo_level1 = None;
            }
            self.schedule_writer();
        }
        self.local_state
            .clear_pref(self.fields_prefs.session_country_code);
        if let Some(name) = self.fields_prefs.session_geo_level1 {
            self.local_state.clear_pref(name);
        }
    }

    /// `ClearAllSeedInfo()`.
    fn clear_all_seed_info(&self) {
        // Nothing from the old file needs to be retained. A pending
        // initialization reply must not restore it.
        {
            let mut state = self.state.borrow_mut();
            state.startup_read_state = StartupReadState::Complete;
            state.clear_local_state_seed_after_write = false;
        }
        self.clear_seed_info();
        self.clear_session_country();
        self.clear_permanent_consistency_country_and_version();
        self.local_state.clear_pref(self.fields_prefs.seed);
        self.local_state.clear_pref(self.fields_prefs.signature);
        self.local_state.clear_pref(self.fields_prefs.milestone);
        self.run_pending_read_callbacks();
    }

    /// `SetSessionCountryAndGeoLevel1()`.
    fn set_session_country_and_geo_level1(&self, country_code: &str, geo_level1: &str) -> bool {
        if country_code.is_empty() {
            return false;
        }
        let current_info = self.get_seed_info();
        let country_changed = current_info.session_country_code != country_code;
        // `session_geo_level1` is None for the safe seed, which does not store
        // geo level 1 in Local State or in the seed file.
        let geo_level1_changed = self.fields_prefs.session_geo_level1.is_some()
            && current_info.session_geo_level1 != geo_level1;
        if !country_changed && !geo_level1_changed {
            return false;
        }
        if self.should_use_seed_file() {
            {
                let mut state = self.state.borrow_mut();
                state.stored.fields.session_country_code = Some(country_code.to_owned());
                state.stored.fields.session_geo_level1 = Some(geo_level1.to_owned());
            }
            self.schedule_writer();
        }
        // Local state is always updated, even when using a seed file.
        self.local_state
            .set_string(self.fields_prefs.session_country_code, country_code);
        set_geo_level1_pref(&self.fields_prefs, &self.local_state, geo_level1);
        true
    }

    /// `GetSeedInfo()`.
    fn get_seed_info(&self) -> SeedInfo {
        assert_eq!(
            self.state.borrow().startup_read_state,
            StartupReadState::Complete
        );
        if self.should_use_seed_file() {
            let state = self.state.borrow();
            let fields = &state.stored.fields;
            SeedInfo {
                signature: fields.signature().to_owned(),
                milestone: fields.milestone() as i32,
                seed_date: self.local_state.get_time(self.fields_prefs.seed_date),
                client_fetch_time: self
                    .local_state
                    .get_time(self.fields_prefs.client_fetch_time),
                session_country_code: fields.session_country_code().to_owned(),
                session_geo_level1: fields.session_geo_level1().to_owned(),
                permanent_country_code: fields.permanent_country_code().to_owned(),
                permanent_country_version: fields.permanent_version().to_owned(),
            }
        } else {
            let permanent = get_permanent_country_version(
                &self.local_state,
                self.fields_prefs.permanent_country_code_version,
            );
            SeedInfo {
                signature: self.local_state.get_string(self.fields_prefs.signature),
                milestone: self.local_state.get_integer(self.fields_prefs.milestone),
                seed_date: self.local_state.get_time(self.fields_prefs.seed_date),
                client_fetch_time: self
                    .local_state
                    .get_time(self.fields_prefs.client_fetch_time),
                session_country_code: self
                    .local_state
                    .get_string(self.fields_prefs.session_country_code),
                session_geo_level1: get_geo_level1_pref(&self.fields_prefs, &self.local_state),
                permanent_country_code: permanent.country,
                permanent_country_version: permanent.version,
            }
        }
    }

    /// `SetSeedDate()`. Both groups store the seed date in local state.
    fn set_seed_date(&self, seed_date: Time) {
        set_seed_date_pref(&self.fields_prefs, &self.local_state, seed_date);
    }

    /// `SetFetchTime()`. Both groups store the fetch time in local state.
    fn set_fetch_time(&self, fetch_time: Time) {
        self.local_state
            .set_time(self.fields_prefs.client_fetch_time, fetch_time);
    }

    /// `ClearPermanentConsistencyCountryAndVersion()`.
    fn clear_permanent_consistency_country_and_version(&self) {
        assert_eq!(
            self.state.borrow().startup_read_state,
            StartupReadState::Complete
        );
        if self.should_use_seed_file() {
            {
                let mut state = self.state.borrow_mut();
                state.stored.fields.permanent_country_code = None;
                state.stored.fields.permanent_version = None;
            }
            self.schedule_writer();
        }
        self.local_state
            .clear_pref(self.fields_prefs.permanent_country_code_version);
    }

    /// `SetPermanentConsistencyCountryAndVersion()`.
    fn set_permanent_consistency_country_and_version(&self, country: &str, version: &str) {
        assert_eq!(
            self.state.borrow().startup_read_state,
            StartupReadState::Complete
        );
        if self.should_use_seed_file() {
            {
                let mut state = self.state.borrow_mut();
                state.stored.fields.permanent_country_code = Some(country.to_owned());
                state.stored.fields.permanent_version = Some(version.to_owned());
            }
            self.schedule_writer();
        }
        set_permanent_country_version(
            &self.local_state,
            self.fields_prefs.permanent_country_code_version,
            country,
            version,
        );
    }

    /// `ReadSeedDataOnStartup()`.
    fn read_seed_data_on_startup(
        &self,
        seed_data: &mut Vec<u8>,
        base64_seed_signature: Option<&mut String>,
    ) -> LoadSeedResult {
        // On startup, the seed data should always be kept in memory.
        assert!(
            !self.state.borrow().seed_purgeable_from_memory,
            "Seed data should not be purgeable from memory on startup."
        );
        self.ensure_seed_file_read_sync();
        if self.should_use_seed_file() {
            let (stored_data, stored_signature) = {
                let state = self.state.borrow();
                (
                    state.stored.data_bytes().to_vec(),
                    state.stored.fields.signature().to_owned(),
                )
            };
            process_stored_seed_data(
                SeedStorageFormat::Raw,
                &stored_data,
                &stored_signature,
                self.codec.as_ref(),
                seed_data,
                base64_seed_signature,
            )
        } else {
            let stored_seed_info = self.get_seed_info();
            let stored_seed = self.local_state.get_string(self.fields_prefs.seed);
            process_stored_seed_data(
                SeedStorageFormat::CompressedAndBase64Encoded,
                stored_seed.as_bytes(),
                &stored_seed_info.signature,
                self.codec.as_ref(),
                seed_data,
                base64_seed_signature,
            )
        }
    }

    /// `ReadSeedData()`. Callbacks waiting for initialization read the current
    /// state when they run.
    fn read_seed_data(&self, done_callback: ReadSeedDataCallback) {
        let startup_state = self.state.borrow().startup_read_state;
        if startup_state != StartupReadState::Complete {
            let weak = self.self_weak.clone();
            self.ensure_seed_file_read_async(Box::new(move || {
                if let Some(inner) = weak.upgrade() {
                    if inner.alive() {
                        inner.read_seed_data(done_callback);
                    }
                }
            }));
            return;
        }
        if self.should_use_seed_file() {
            self.get_seed_data_from_seed_file(done_callback);
        } else {
            let weak = self.self_weak.clone();
            self.get_seed_data_from_local_state(Box::new(
                move |format: SeedStorageFormat, stored_data: Vec<u8>, stored_signature: String| {
                    if let Some(inner) = weak.upgrade() {
                        if inner.alive() {
                            process_stored_seed_data_and_run_callback(
                                inner.codec.as_ref(),
                                done_callback,
                                format,
                                &stored_data,
                                &stored_signature,
                            );
                        }
                    }
                },
            ));
        }
    }

    /// `CommitPendingWrite()`.
    fn commit_pending_write(&self) {
        if self.has_pending_write() {
            if let Some(writer) = &self.seed_writer {
                writer.do_scheduled_write();
            }
        }
    }

    /// `RunOrScheduleOnSuccessfulWrite()`.
    fn run_or_schedule_on_successful_write(&self, callback: Box<dyn FnOnce()>) {
        let run_now = {
            let mut state = self.state.borrow_mut();
            if !self.has_pending_write() && state.pending_background_writes == 0 {
                Some(callback)
            } else {
                state.on_successful_write_callbacks.push(callback);
                None
            }
        };
        if let Some(callback) = run_now {
            callback();
        }
    }

    /// `StoreRawSeedForTesting()`.
    fn store_raw_seed_for_testing(&self, seed_data: String) {
        {
            let mut state = self.state.borrow_mut();
            assert_ne!(state.startup_read_state, StartupReadState::Reading);
            state.startup_read_state = StartupReadState::Complete;
        }
        if self.should_use_seed_file() {
            if let Some(writer) = &self.seed_writer {
                writer.write_now(seed_data.into_bytes());
            }
            // Clear the stored seed data in memory so that it is read from the
            // seed file.
            self.clear_seed_data_field();
        } else {
            self.local_state
                .set_string(self.fields_prefs.seed, &seed_data);
        }
    }

    /// `StoreBase64EncodedSeedAndSignatureForTesting()`.
    fn store_base64_encoded_seed_and_signature_for_testing(
        &self,
        base64_compressed_data: &str,
        base64_signature: String,
    ) {
        self.ensure_seed_file_read_sync();
        let Some(decoded_seed_data) = decode_base64(base64_compressed_data) else {
            panic!("Failed to decode base64 compressed data");
        };
        let Some(uncompressed_seed_data) = self.codec.gzip_uncompress(&decoded_seed_data) else {
            panic!("Failed to uncompress seed data");
        };
        self.store_validated_seed_info(ValidatedSeedInfo {
            seed_data: uncompressed_seed_data,
            signature: base64_signature,
            ..ValidatedSeedInfo::default()
        });
    }

    /// `IsEmpty()`.
    fn is_empty(&self) -> bool {
        assert_eq!(
            self.state.borrow().startup_read_state,
            StartupReadState::Complete
        );
        if self.should_use_seed_file() {
            let state = self.state.borrow();
            // Empty seeds are never purged from memory, so once the seed is
            // purgeable, no data means a non-empty seed was purged.
            if state.seed_purgeable_from_memory {
                return state.stored.has_data() && state.stored.data_bytes().is_empty();
            }
            return state.stored.data_bytes().is_empty();
        }
        self.local_state
            .get_string(self.fields_prefs.seed)
            .is_empty()
    }

    /// `IsIdenticalToSafeSeedSentinel()`.
    fn is_identical_to_safe_seed_sentinel(&self) -> bool {
        assert_eq!(
            self.state.borrow().startup_read_state,
            StartupReadState::Complete
        );
        if self.should_use_seed_file() {
            self.state.borrow().stored.data_bytes() == sentinel()
        } else {
            self.local_state.get_string(self.fields_prefs.seed) == IDENTICAL_TO_SAFE_SEED_SENTINEL
        }
    }

    /// `AllowToPurgeSeedDataFromMemory()`.
    fn allow_to_purge_seed_data_from_memory(&self) {
        {
            let mut state = self.state.borrow_mut();
            assert!(
                !state.seed_purgeable_from_memory,
                "AllowToPurgeSeedDataFromMemory() should only be called once."
            );
            state.seed_purgeable_from_memory = true;
        }
        self.clear_seed_data_if_allowed();
    }

    /// `GetStoredSeedInfoForDebugging()`.
    fn get_stored_seed_info_for_debugging(
        self: &Rc<Self>,
        done_callback: Box<dyn FnOnce(StoredSeedFileInfo)>,
    ) {
        // The seed info may be stored either on the SeedFile or Local State.
        let weak = Rc::downgrade(self);
        self.read_seed_data(Box::new(move |result: ReadSeedDataResult| {
            let Some(inner) = weak.upgrade() else {
                return;
            };
            if !inner.alive() {
                return;
            }
            let seed_info = inner.get_seed_info();
            let mut fields = StoredSeedFileInfo::default();
            fields.fields.milestone = Some(seed_info.milestone as u32);
            fields.fields.seed_date = Some(time_to_proto_time(seed_info.seed_date));
            fields.fields.client_fetch_time = Some(time_to_proto_time(seed_info.client_fetch_time));
            fields.fields.session_country_code = Some(seed_info.session_country_code);
            fields.fields.permanent_country_code = Some(seed_info.permanent_country_code);
            fields.fields.permanent_version = Some(seed_info.permanent_country_version);
            fields.data = Some(result.seed_data);
            fields.fields.signature = Some(result.signature);
            done_callback(fields);
        }));
    }

    /// `GetSerializedDataProducerForBackgroundSequence()`.
    fn producer(&self, writer: &SeedFileWriter) -> DataProducer {
        let seed_info = {
            let mut state = self.state.borrow_mut();
            state.pending_background_writes += 1;
            state.stored.clone()
        };
        // Both the success and the failure path post the completion to this
        // queue, where the state is updated.
        let complete = self.write_complete_poster();
        let on_success = Rc::clone(&complete);
        writer.register_on_next_write_callbacks(
            None,
            Some(Box::new(move |success| on_success(success))),
        );
        let on_serialize_failed: Box<dyn FnOnce()> = Box::new(move || complete(false));
        let path = writer.path().to_path_buf();
        let histogram_suffix = self.histogram_suffix.clone();
        let codec = Rc::clone(&self.codec);
        let histograms = self.histograms.clone();
        let clock = self.file_task_runner.clone();
        // The seed info is copied here, as in C++, so that the later changes do
        // not race with the write.
        Box::new(move || {
            do_serialize(
                seed_info,
                &path,
                &histogram_suffix,
                codec.as_ref(),
                &histograms,
                &clock,
                on_serialize_failed,
            )
        })
    }

    /// A function that posts `on_seed_write_complete` to the queue, for the
    /// reader that is alive when it runs.
    fn write_complete_poster(&self) -> Rc<dyn Fn(bool)> {
        let weak = self.self_weak.clone();
        let queue = self.owner_queue.clone();
        Rc::new(move |success: bool| {
            let weak = weak.clone();
            queue.post(move || {
                if let Some(inner) = weak.upgrade() {
                    if inner.alive() {
                        inner.on_seed_write_complete(success);
                    }
                }
            });
        })
    }

    /// `EnsureSeedFileReadSync()`.
    fn ensure_seed_file_read_sync(&self) {
        let startup_state = self.state.borrow().startup_read_state;
        if startup_state == StartupReadState::Complete {
            return;
        }
        assert_ne!(startup_state, StartupReadState::Reading);
        self.state.borrow_mut().startup_read_state = StartupReadState::Reading;
        self.read_seed_file();
        self.clear_seed_data_if_allowed();
    }

    /// `EnsureSeedFileReadAsync()`. Starts the read if it is not in flight, and
    /// queues `done_callback` for when it finishes.
    fn ensure_seed_file_read_async(&self, done_callback: Box<dyn FnOnce()>) {
        let local_state_seed_data = {
            let mut state = self.state.borrow_mut();
            assert_ne!(state.startup_read_state, StartupReadState::Complete);
            state.pending_read_callbacks.push(done_callback);
            if state.startup_read_state == StartupReadState::Reading {
                return;
            }
            state.startup_read_state = StartupReadState::Reading;
            state.startup_read_pending = true;
            self.local_state.get_string(self.fields_prefs.seed)
        };
        let path = self.seed_path();
        let check_missing = self.check_missing_seed_file;
        let histogram_suffix = self.histogram_suffix.clone();
        let codec = Rc::clone(&self.codec);
        let histograms = self.histograms.clone();
        let clock = self.file_task_runner.clone();
        let weak = self.self_weak.clone();
        let reply_queue = self.owner_queue.clone();
        self.file_task_runner.post(move || {
            let result = read_seed_file_for_initialization(
                &path,
                check_missing,
                &histogram_suffix,
                codec.as_ref(),
                &histograms,
                &clock,
                &local_state_seed_data,
            );
            reply_queue.post(move || {
                if let Some(inner) = weak.upgrade() {
                    if inner.alive() {
                        inner.finish_async_seed_file_read(result);
                    }
                }
            });
        });
    }

    /// `FinishAsyncSeedFileRead()`.
    fn finish_async_seed_file_read(&self, result: StartupReadResult) {
        assert!(self.state.borrow().startup_read_pending);
        let reading = self.state.borrow().startup_read_state == StartupReadState::Reading;
        if reading {
            self.process_seed_file_read_result(
                result.seed_file_result,
                result.fallback_seed_data,
                result.seed_file_missing,
            );
            self.state.borrow_mut().startup_read_state = StartupReadState::Complete;
        }
        if !self.run_pending_read_callbacks() {
            return;
        }
        self.state.borrow_mut().startup_read_pending = false;
        self.clear_seed_data_if_allowed();
    }

    /// `RunPendingReadCallbacks()`. Returns false if a callback destroys the
    /// reader, after which the caller must not use it.
    fn run_pending_read_callbacks(&self) -> bool {
        let callbacks = std::mem::take(&mut self.state.borrow_mut().pending_read_callbacks);
        for callback in callbacks {
            callback();
            if !self.alive() {
                return false;
            }
        }
        true
    }

    /// `ProcessSeedFileReadResult()`: installs the file result, or migrates the
    /// fallback and its metadata.
    fn process_seed_file_read_result(
        &self,
        seed_file_result: Result<StoredSeedFileInfo, LoadSeedResult>,
        fallback_seed_data: Option<Vec<u8>>,
        seed_file_missing: bool,
    ) {
        let read_result = match &seed_file_result {
            Ok(_) => LoadSeedResult::Success,
            Err(error) => *error,
        };
        self.histograms.record(
            &format!("Variations.SeedFileReadResult.{}", self.histogram_suffix),
            read_result as i64,
        );

        let mut seed_source = SeedSource::NoSource;
        match seed_file_result {
            Ok(seed_file) => {
                let seed_date = seed_file
                    .fields
                    .has_seed_date()
                    .then(|| proto_time_to_time(seed_file.fields.seed_date()));
                let client_fetch_time = seed_file
                    .fields
                    .has_client_fetch_time()
                    .then(|| proto_time_to_time(seed_file.fields.client_fetch_time()));
                self.state.borrow_mut().stored = seed_file;
                seed_source = SeedSource::SeedFile;
                self.local_state.clear_pref(self.fields_prefs.seed);
                if let Some(seed_file_seed_date) = seed_date {
                    if seed_file_seed_date > self.local_state.get_time(self.fields_prefs.seed_date)
                    {
                        self.local_state
                            .set_time(self.fields_prefs.seed_date, seed_file_seed_date);
                    }
                }
                if let Some(seed_file_client_fetch_time) = client_fetch_time {
                    if seed_file_client_fetch_time
                        > self
                            .local_state
                            .get_time(self.fields_prefs.client_fetch_time)
                    {
                        self.local_state.set_time(
                            self.fields_prefs.client_fetch_time,
                            seed_file_client_fetch_time,
                        );
                    }
                }
            }
            Err(_) => match fallback_seed_data {
                None => self.state.borrow_mut().stored.data = Some(Vec::new()),
                Some(seed_data) => {
                    if self.migrate_from_local_state_to_seed_file(seed_data, seed_file_missing) {
                        seed_source = SeedSource::LocalState;
                    }
                }
            },
        }

        self.histograms.record(
            &format!("Variations.SeedSource.{}", self.histogram_suffix),
            seed_source as i64,
        );
        self.histograms.record(
            &format!("Variations.SeedFileRead.{}", self.histogram_suffix),
            i64::from(seed_source == SeedSource::SeedFile),
        );
    }

    /// `OnSeedWriteComplete()`.
    fn on_seed_write_complete(&self, write_success: bool) {
        let callbacks = {
            let mut state = self.state.borrow_mut();
            assert!(state.pending_background_writes > 0);
            state.pending_background_writes -= 1;
            if state.clear_local_state_seed_after_write && write_success {
                // Clients using a seed file clear the seed from local state,
                // as it will no longer be used.
                self.local_state.clear_pref(self.fields_prefs.seed);
                state.clear_local_state_seed_after_write = false;
            }
            if self.should_clear_seed_data_locked(&state) {
                state.stored.data = None;
            }
            if write_success
                && state.pending_background_writes == 0
                && !self.has_pending_write()
                && !state.on_successful_write_callbacks.is_empty()
            {
                std::mem::take(&mut state.on_successful_write_callbacks)
            } else {
                Vec::new()
            }
        };
        for callback in callbacks {
            callback();
        }
    }

    /// `ReadSeedFile()`: reads the seed file now, for a reader that is
    /// initialized in the constructor or synchronously.
    fn read_seed_file(&self) {
        let path = self.seed_path();
        let local_state_seed_data = self.local_state.get_string(self.fields_prefs.seed);
        let result = read_seed_file_for_initialization(
            &path,
            self.check_missing_seed_file,
            &self.histogram_suffix,
            self.codec.as_ref(),
            &self.histograms,
            &self.file_task_runner,
            &local_state_seed_data,
        );
        self.process_seed_file_read_result(
            result.seed_file_result,
            result.fallback_seed_data,
            result.seed_file_missing,
        );
        self.state.borrow_mut().startup_read_state = StartupReadState::Complete;
    }

    /// `MigrateFromLocalStateToSeedFile()`. Returns true if seed data is not
    /// empty.
    fn migrate_from_local_state_to_seed_file(
        &self,
        seed_data: Vec<u8>,
        seed_file_missing: bool,
    ) -> bool {
        let session_country_code = self
            .local_state
            .get_string(self.fields_prefs.session_country_code);
        let session_geo_level1 = get_geo_level1_pref(&self.fields_prefs, &self.local_state);
        let permanent = get_permanent_country_version(
            &self.local_state,
            self.fields_prefs.permanent_country_code_version,
        );
        let has_local_state_data_to_migrate = !seed_data.is_empty()
            || !session_country_code.is_empty()
            || !session_geo_level1.is_empty()
            || !permanent.country.is_empty();
        if !has_local_state_data_to_migrate && seed_file_missing {
            // Avoid an empty migration write racing with an incoming first-run
            // seed when neither the file nor Local State holds seed data or
            // country metadata.
            self.local_state.clear_pref(self.fields_prefs.seed);
            self.state.borrow_mut().stored.data = Some(Vec::new());
            return false;
        }

        // An empty payload can still migrate country metadata or reset an
        // unreadable existing seed file.
        let migrated_seed_data_is_not_empty = !seed_data.is_empty();
        self.state.borrow_mut().clear_local_state_seed_after_write = true;
        let signature = self.local_state.get_string(self.fields_prefs.signature);
        let milestone = self.local_state.get_integer(self.fields_prefs.milestone);
        let seed_date = self.local_state.get_time(self.fields_prefs.seed_date);
        let client_fetch_time = self
            .local_state
            .get_time(self.fields_prefs.client_fetch_time);
        self.schedule_seed_file_write(ValidatedSeedInfo {
            seed_data,
            signature,
            milestone,
            seed_date,
            client_fetch_time,
            session_country_code,
            session_geo_level1,
            permanent_country_code: permanent.country,
            permanent_country_version: permanent.version,
        });
        if let Some(writer) = &self.seed_writer {
            writer.do_scheduled_write();
        }
        migrated_seed_data_is_not_empty
    }

    /// `GetSeedDataFromLocalState()`.
    fn get_seed_data_from_local_state(&self, done_callback: GetSeedDataCallback) {
        done_callback(
            SeedStorageFormat::CompressedAndBase64Encoded,
            self.local_state
                .get_string(self.fields_prefs.seed)
                .into_bytes(),
            self.local_state.get_string(self.fields_prefs.signature),
        );
    }

    /// `GetSeedDataFromSeedFile()`. Uses the data in memory, or reads the file
    /// on the queue.
    fn get_seed_data_from_seed_file(&self, done_callback: ReadSeedDataCallback) {
        let in_memory = {
            let state = self.state.borrow();
            state
                .stored
                .data
                .clone()
                .map(|data| (data, state.stored.fields.signature().to_owned()))
        };
        if let Some((data, signature)) = in_memory {
            // Keep the data in memory, so no read is needed. The callback can run
            // on this sequence.
            let result = if data.is_empty() {
                LoadSeedResult::Empty
            } else {
                LoadSeedResult::Success
            };
            done_callback(ReadSeedDataResult {
                result,
                seed_data: data,
                signature,
            });
            return;
        }

        // The data is not kept in memory, so it is read from the file on the
        // queue.
        let path = self.seed_path();
        let check_missing = self.check_missing_seed_file;
        let histogram_suffix = self.histogram_suffix.clone();
        let codec = Rc::clone(&self.codec);
        let histograms = self.histograms.clone();
        let clock = self.file_task_runner.clone();
        let weak = self.self_weak.clone();
        let reply_queue = self.owner_queue.clone();
        self.file_task_runner.post(move || {
            let result = read_seed_info_from_file(
                &path,
                check_missing,
                &histogram_suffix,
                codec.as_ref(),
                &histograms,
                &clock,
            );
            reply_queue.post(move || {
                histograms.record(
                    &format!("Variations.SeedFileReadResult.{histogram_suffix}"),
                    result
                        .as_ref()
                        .err()
                        .map_or(LoadSeedResult::Success, |e| *e) as i64,
                );
                let Some(inner) = weak.upgrade() else {
                    return;
                };
                if !inner.alive() {
                    return;
                }
                // A store or clear may have populated memory while this read
                // was pending. Prefer its current data and signature.
                if inner.state.borrow().stored.has_data() {
                    inner.get_seed_data_from_seed_file(done_callback);
                    return;
                }
                match result {
                    Err(error) => done_callback(ReadSeedDataResult {
                        result: error,
                        seed_data: Vec::new(),
                        signature: String::new(),
                    }),
                    Ok(seed_file) => {
                        let data = seed_file.data.unwrap_or_default();
                        let result = if data.is_empty() {
                            LoadSeedResult::Empty
                        } else {
                            LoadSeedResult::Success
                        };
                        done_callback(ReadSeedDataResult {
                            result,
                            seed_data: data,
                            signature: seed_file.fields.signature().to_owned(),
                        });
                    }
                }
            });
        });
    }
}

/// `ProcessStoredSeedDataAndRunCallback()`.
fn process_stored_seed_data_and_run_callback(
    codec: &dyn SeedCodec,
    done_callback: ReadSeedDataCallback,
    stored_seed_storage_format: SeedStorageFormat,
    stored_seed_data: &[u8],
    stored_signature: &str,
) {
    let mut seed_data = Vec::new();
    let mut base64_seed_signature = String::new();
    let result = process_stored_seed_data(
        stored_seed_storage_format,
        stored_seed_data,
        stored_signature,
        codec,
        &mut seed_data,
        Some(&mut base64_seed_signature),
    );
    done_callback(ReadSeedDataResult {
        result,
        seed_data,
        signature: base64_seed_signature,
    });
}

impl SeedDataSerializer for Inner {
    fn get_serialized_data_producer_for_background_sequence(
        &self,
        writer: &SeedFileWriter,
    ) -> DataProducer {
        self.producer(writer)
    }
}

// ---------------------------------------------------------------------------
// SeedReaderWriter: the public API.
// ---------------------------------------------------------------------------

impl SeedReaderWriter {
    /// Creates the reader. Starts the read of the seed file now when the
    /// startup mode is eager and the client is in the seed files group.
    ///
    /// # Panics
    ///
    /// Panics if the seed file is read eagerly and the read cannot run. It
    /// does not panic otherwise.
    pub fn new(local_state: Rc<PrefService>, params: SeedReaderWriterParams<'_>) -> Self {
        let file_task_runner = params.file_task_runner.unwrap_or_default();
        let owner_queue = params
            .owner_queue
            .unwrap_or_else(|| file_task_runner.clone());
        // Platforms that are not eligible for the seed file trial pass an empty
        // `seed_file_dir`.
        let seed_writer = (!params.seed_file_dir.as_os_str().is_empty()).then(|| {
            SeedFileWriter::with_histograms(
                get_file_path(params.seed_file_dir, params.seed_filename),
                file_task_runner.clone(),
                SEED_FILE_COMMIT_INTERVAL,
                params.histograms.clone(),
                SEED_WRITER_HISTOGRAM_SUFFIX,
            )
        });
        let mut startup_read_state = StartupReadState::Complete;
        let mut check_missing_seed_file = false;
        let mut read_eagerly = false;
        if let Some(providers) = params.entropy_providers {
            if is_eligible_for_seed_file_trial(params.channel, params.seed_file_dir) {
                set_up_seed_file_trial(providers.default_entropy());
                if seed_writer.is_some()
                    && FieldTrialList::find_full_name(SEED_FILE_TRIAL) == SEED_FILES_GROUP
                {
                    // Checked only on the pre-stable channels, to find out why
                    // the seed file is sometimes missing (crbug.com/445615330).
                    check_missing_seed_file = should_check_missing_seed_file(params.channel);
                    if params.startup_read_mode == StartupReadMode::Eager {
                        startup_read_state = StartupReadState::Reading;
                        read_eagerly = true;
                    } else {
                        startup_read_state = StartupReadState::NotStarted;
                    }
                }
            }
        }

        let inner = Rc::new_cyclic(|weak| Inner {
            self_weak: weak.clone(),
            handle_alive: Cell::new(true),
            local_state,
            fields_prefs: params.fields_prefs,
            file_task_runner,
            owner_queue,
            codec: params.codec,
            histograms: params.histograms,
            seed_writer,
            histogram_suffix: params.histogram_suffix.to_owned(),
            check_missing_seed_file,
            state: RefCell::new(State {
                stored: StoredSeedFileInfo::default(),
                seed_purgeable_from_memory: false,
                startup_read_state,
                startup_read_pending: false,
                pending_read_callbacks: Vec::new(),
                clear_local_state_seed_after_write: false,
                pending_background_writes: 0,
                on_successful_write_callbacks: Vec::new(),
            }),
        });
        let reader = Self { inner };
        if read_eagerly {
            reader.inner.read_seed_file();
        }
        reader
    }

    /// `EnsureSeedFileReadSync()`: initializes a deferred seed file reader now.
    pub fn ensure_seed_file_read_sync(&self) {
        self.inner.ensure_seed_file_read_sync();
    }

    /// `IsInitialized()`.
    pub fn is_initialized(&self) -> bool {
        self.inner.state.borrow().startup_read_state == StartupReadState::Complete
    }

    /// `StoreValidatedSeedInfo()`.
    pub fn store_validated_seed_info(&self, seed_info: ValidatedSeedInfo) -> StoreSeedResult {
        self.inner.store_validated_seed_info(seed_info)
    }

    /// `ClearSeedInfo()`.
    pub fn clear_seed_info(&self) {
        self.inner.clear_seed_info();
    }

    /// `ClearAllSeedInfo()`.
    pub fn clear_all_seed_info(&self) {
        self.inner.clear_all_seed_info();
    }

    /// `ClearSessionCountry()`.
    pub fn clear_session_country(&self) {
        self.inner.clear_session_country();
    }

    /// `SetSessionCountryAndGeoLevel1()`.
    pub fn set_session_country_and_geo_level1(&self, country_code: &str, geo_level1: &str) -> bool {
        self.inner
            .set_session_country_and_geo_level1(country_code, geo_level1)
    }

    /// `GetSeedInfo()`.
    pub fn get_seed_info(&self) -> SeedInfo {
        self.inner.get_seed_info()
    }

    /// `SetTimerForTesting()`: the timer that the seed file writes use.
    pub fn set_timer_for_testing(&self, timer_override: Rc<dyn OneShotTimer>) {
        if let Some(writer) = &self.inner.seed_writer {
            writer.set_timer_for_testing(timer_override);
        }
    }

    /// `SetSeedDate()`.
    pub fn set_seed_date(&self, seed_date: Time) {
        self.inner.set_seed_date(seed_date);
    }

    /// `SetFetchTime()`.
    pub fn set_fetch_time(&self, fetch_time: Time) {
        self.inner.set_fetch_time(fetch_time);
    }

    /// `ClearPermanentConsistencyCountryAndVersion()`.
    pub fn clear_permanent_consistency_country_and_version(&self) {
        self.inner.clear_permanent_consistency_country_and_version();
    }

    /// `SetPermanentConsistencyCountryAndVersion()`.
    pub fn set_permanent_consistency_country_and_version(&self, country: &str, version: &str) {
        self.inner
            .set_permanent_consistency_country_and_version(country, version);
    }

    /// `ReadSeedDataOnStartup()`: reads the seed synchronously. It may not be
    /// called after [`SeedReaderWriter::allow_to_purge_seed_data_from_memory`].
    ///
    /// # Panics
    ///
    /// Panics if the seed data may be purged from memory.
    pub fn read_seed_data_on_startup(
        &self,
        seed_data: &mut Vec<u8>,
        base64_seed_signature: Option<&mut String>,
    ) -> LoadSeedResult {
        self.inner
            .read_seed_data_on_startup(seed_data, base64_seed_signature)
    }

    /// `ReadSeedData()`: reads and processes the seed, then calls
    /// `done_callback` with the result.
    pub fn read_seed_data(&self, done_callback: ReadSeedDataCallback) {
        self.inner.read_seed_data(done_callback);
    }

    /// `CommitPendingWrite()`.
    pub fn commit_pending_write(&self) {
        self.inner.commit_pending_write();
    }

    /// `RunOrScheduleOnSuccessfulWrite()`. Runs `callback` now if no seed-file
    /// write is scheduled or in flight; otherwise runs it once the final write
    /// completes successfully.
    pub fn run_or_schedule_on_successful_write(&self, callback: Box<dyn FnOnce()>) {
        self.inner.run_or_schedule_on_successful_write(callback);
    }

    /// `StoreRawSeedForTesting()`.
    pub fn store_raw_seed_for_testing(&self, seed_data: String) {
        self.inner.store_raw_seed_for_testing(seed_data);
    }

    /// `StoreBase64EncodedSeedAndSignatureForTesting()`.
    ///
    /// # Panics
    ///
    /// Panics if the base64 data is not valid or does not gzip-decompress, as
    /// the C++ `CHECK`s do.
    pub fn store_base64_encoded_seed_and_signature_for_testing(
        &self,
        base64_compressed_data: &str,
        base64_signature: String,
    ) {
        self.inner
            .store_base64_encoded_seed_and_signature_for_testing(
                base64_compressed_data,
                base64_signature,
            );
    }

    /// `IsEmpty()`.
    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    /// `IsIdenticalToSafeSeedSentinel()`.
    pub fn is_identical_to_safe_seed_sentinel(&self) -> bool {
        self.inner.is_identical_to_safe_seed_sentinel()
    }

    /// `AllowToPurgeSeedDataFromMemory()`.
    pub fn allow_to_purge_seed_data_from_memory(&self) {
        self.inner.allow_to_purge_seed_data_from_memory();
    }

    /// `stored_seed_data_for_testing()`: the seed data in memory, if any.
    pub fn stored_seed_data_for_testing(&self) -> Option<Vec<u8>> {
        self.inner.state.borrow().stored.data.clone()
    }

    /// `GetStoredSeedInfoForDebugging()`.
    pub fn get_stored_seed_info_for_debugging(
        &self,
        done_callback: Box<dyn FnOnce(StoredSeedFileInfo)>,
    ) {
        self.inner.get_stored_seed_info_for_debugging(done_callback);
    }

    /// `CompressForSeedFileForTesting()`. `None` if compression fails.
    pub fn compress_for_seed_file_for_testing(
        codec: &dyn SeedCodec,
        contents: &[u8],
    ) -> Option<Vec<u8>> {
        compress_for_seed_file(contents, codec)
    }

    /// `UncompressFromSeedFileForTesting()`. `None` if the data is not valid.
    pub fn uncompress_from_seed_file_for_testing(
        codec: &dyn SeedCodec,
        compressed_contents: &[u8],
    ) -> Option<Vec<u8>> {
        let histograms = Histograms::default();
        let clock = TaskQueue::default();
        uncompress(compressed_contents, "Test", codec, &histograms, &clock).ok()
    }

    /// `MaxUncompressedSeedSizeForTesting()`.
    pub fn max_uncompressed_seed_size_for_testing() -> usize {
        MAX_UNCOMPRESSED_SEED_SIZE
    }

    /// `ProtoTimeToTime()`.
    pub fn proto_time_to_time(proto_time: i64) -> Time {
        proto_time_to_time(proto_time)
    }

    /// Runs `ClearAllSeedInfo()` on a copy of the shared state, so that the
    /// handle in `slot` may be dropped by a callback that the clear runs, as
    /// the C++ test does. The clear is not run through `slot` itself, which
    /// stays borrowed by the caller.
    #[cfg(test)]
    pub(crate) fn clear_all_seed_info_while_handle_may_drop(
        slot: &RefCell<Option<SeedReaderWriter>>,
    ) {
        let inner = slot
            .borrow()
            .as_ref()
            .map(|handle| Rc::clone(&handle.inner));
        if let Some(inner) = inner {
            inner.clear_all_seed_info();
        }
    }
}
