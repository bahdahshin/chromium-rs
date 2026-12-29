// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/clean_exit_beacon.{h,cc}`.
//!
//! The Windows registry backup and the iOS user defaults are left out: they
//! are compiled only for Windows and iOS. Histogram samples go to the
//! [`Histograms`] that the caller passes in.

use crate::metrics_pref_names::prefs;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Time, TimeDelta};
use chromium_base::token::{Random, SystemRandom};
use chromium_base::value::{Dict, JsonOptions, Value};
use components_prefs_s1::pref_registry::{LOSSY_PREF, NO_REGISTRATION_FLAGS};
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::{PrefInitializationStatus, PrefService};
use components_variations_s1::pref_names::VARIATIONS_CRASH_STREAK;
use std::cell::Cell;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

/// The name of the beacon file, which is relative to the user data directory
/// and used to store the CleanExitBeacon value and the variations crash streak.
pub const CLEAN_EXIT_BEACON_FILENAME: &str = "Variations";

/// Histogram names.
mod histograms {
    pub const CRASH_STREAK_DISCREPANCY: &str = "Variations.SafeMode.CrashStreakDiscrepancy";
    pub const STREAK_CRASHES: &str = "Variations.SafeMode.Streak.Crashes";
    pub const BEACON_FILE_DESERIALIZATION_ERROR: &str =
        "Variations.ExtendedSafeMode.BeaconFileDeserializationError";
    pub const BEACON_FILE_STATE_AT_STARTUP: &str =
        "Variations.ExtendedSafeMode.BeaconFileStateAtStartup";
    pub const BEACON_FILE_WRITE: &str = "Variations.ExtendedSafeMode.BeaconFileWrite";
}

/// The error codes of `JSONFileValueDeserializer`. Parsing errors give
/// `kErrorCodeInvalidFormat`; a file that cannot be read gives one of the
/// metadata errors. Access-denied and file-locked errors are Windows only.
const JSON_ERROR_INVALID_FORMAT: i32 = 1;
const JSON_ERROR_CANNOT_READ_FILE: i32 = 1001;
const JSON_ERROR_NO_SUCH_FILE: i32 = 1003;

thread_local! {
    /// `g_skip_clean_shutdown_steps`. Per thread, so that tests do not share it.
    static SKIP_CLEAN_SHUTDOWN_STEPS: Cell<bool> = const { Cell::new(false) };
}

/// Captures all possible beacon value permutations for two distinct beacons.
///
/// These values are persisted to logs. Entries should not be renumbered and
/// numeric values should never be reused.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CleanExitBeaconConsistency {
    CleanClean = 0,
    CleanDirty = 1,
    CleanMissing = 2,
    DirtyClean = 3,
    DirtyDirty = 4,
    DirtyMissing = 5,
    MissingClean = 6,
    MissingDirty = 7,
    MissingMissing = 8,
}

/// Denotes the state of the beacon file.
///
/// These values are persisted to logs. Entries should not be renumbered and
/// numeric values should never be reused.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BeaconFileState {
    Readable = 0,
    NotDeserializable = 1,
    MissingDictionary = 2,
    MissingCrashStreak = 3,
    MissingBeacon = 4,
}

/// Denotes the result of writing the beacon file.
///
/// Values 0 and 1 match the BooleanSuccess values that were logged before M159.
///
/// These values are persisted to logs. Entries should not be renumbered and
/// numeric values should never be reused.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BeaconFileWriteResult {
    /// Generic failure. On Linux and ChromeOS, the other failures are logged.
    Failure = 0,
    Success = 1,
    CreateTempFileFailed = 2,
    WriteTempFileFailed = 3,
    ReplaceFailed = 4,
}

/// Reads and updates a beacon used to detect whether the previous browser
/// process exited cleanly.
///
/// The C++ class holds a raw pointer to `PrefService`. Here the beacon borrows
/// it for its lifetime, so the pointer cannot be null.
pub struct CleanExitBeacon<'a> {
    initialized: bool,
    user_data_dir: PathBuf,
    local_state: &'a PrefService,
    histograms: Histograms,
    task_queue: TaskQueue,
    initial_browser_last_live_timestamp: Time,
    did_previous_session_exit_cleanly: bool,
    /// The current beacon value for this session. `Some(false)` while Chrome
    /// watches for crashes, `Some(true)` after it stopped watching, and `None`
    /// before either.
    has_exited_cleanly: Option<bool>,
    /// Where the beacon and the crash streak are stored. Empty when the beacon
    /// file is not used.
    beacon_file_path: PathBuf,
}

impl<'a> CleanExitBeacon<'a> {
    /// Instantiates a beacon. `user_data_dir` is the path to the client's user
    /// data directory. If it is empty, the beacon file is not used.
    ///
    /// The C++ constructor also takes the Windows registry key of the backup
    /// beacon, which is not ported.
    pub fn new(
        user_data_dir: &Path,
        local_state: &'a PrefService,
        histograms: Histograms,
        task_queue: TaskQueue,
    ) -> Self {
        debug_assert_ne!(
            local_state.get_initialization_status(),
            PrefInitializationStatus::Waiting
        );
        let initial_browser_last_live_timestamp =
            local_state.get_time(prefs::STABILITY_BROWSER_LAST_LIVE_TIME_STAMP);
        Self {
            initialized: false,
            user_data_dir: user_data_dir.to_path_buf(),
            local_state,
            histograms,
            task_queue,
            initial_browser_last_live_timestamp,
            did_previous_session_exit_cleanly: false,
            has_exited_cleanly: None,
            beacon_file_path: PathBuf::new(),
        }
    }

    /// Initializes the beacon. This determines whether the last session exited
    /// cleanly, increments the crash streak if needed and emits the metrics.
    ///
    /// # Panics
    ///
    /// Panics in debug builds if called twice.
    pub fn initialize(&mut self) {
        debug_assert!(!self.initialized);

        if !self.user_data_dir.as_os_str().is_empty() {
            // Platforms that pass an empty path do so deliberately. They should
            // not use the beacon file.
            self.beacon_file_path = self.user_data_dir.join(CLEAN_EXIT_BEACON_FILENAME);
        }

        let beacon_file_contents =
            maybe_get_file_contents(&self.beacon_file_path, &self.histograms);
        let beacon_dict = beacon_file_contents.as_ref().and_then(Value::as_dict);

        self.did_previous_session_exit_cleanly =
            self.did_previous_session_exited_cleanly_from(beacon_dict);

        maybe_increment_crash_streak(
            self.did_previous_session_exit_cleanly,
            beacon_dict,
            self.local_state,
            &self.histograms,
        );
        self.initialized = true;
    }

    /// Returns the original value of the beacon.
    pub fn exited_cleanly(&self) -> bool {
        self.did_previous_session_exit_cleanly
    }

    /// Returns the original value of the last live timestamp.
    pub fn browser_last_live_timestamp(&self) -> Time {
        self.initial_browser_last_live_timestamp
    }

    /// Returns true if Extended Variations Safe Mode is supported on this
    /// platform. All platforms that support the beacon file also support it.
    pub fn is_extended_safe_mode_supported(&self) -> bool {
        self.is_beacon_file_supported()
    }

    /// Sets the beacon value to `exited_cleanly` and writes the value to disk
    /// if it is not already that value. Also updates the last live timestamp.
    ///
    /// `is_extended_safe_mode` denotes whether Chrome is about to start
    /// watching for browser crashes early on in startup. In that case the only
    /// valid value for `exited_cleanly` is `false`.
    ///
    /// # Panics
    ///
    /// Panics in debug builds if the beacon is not initialized, or if
    /// `is_extended_safe_mode` is given with a wrong state or value.
    pub fn write_beacon_value(&mut self, exited_cleanly: bool, is_extended_safe_mode: bool) {
        debug_assert!(self.initialized);
        if SKIP_CLEAN_SHUTDOWN_STEPS.get() {
            return;
        }

        self.update_last_live_timestamp();

        if self.has_exited_cleanly == Some(exited_cleanly) {
            // The same value can be written twice during startup and shutdown.
            // Skip the redundant writes.
            return;
        }

        if is_extended_safe_mode {
            debug_assert!(self.is_extended_safe_mode_supported());
            // The beacon is only set before Chrome starts watching for crashes.
            debug_assert!(self.has_exited_cleanly.is_none());
            // `true` would signal that Chrome should stop watching for crashes.
            debug_assert!(!exited_cleanly);
            self.write_beacon_file(exited_cleanly);
        } else {
            self.local_state
                .set_boolean(prefs::STABILITY_EXITED_CLEANLY, exited_cleanly);
            if self.is_beacon_file_supported() {
                self.write_beacon_file(exited_cleanly);
            } else {
                // Schedule a Local State write on platforms that back the beacon
                // value using Local State rather than the beacon file.
                self.local_state
                    .commit_pending_write(None, None, &self.task_queue);
            }
        }

        self.has_exited_cleanly = Some(exited_cleanly);
    }

    /// Updates the last live timestamp in Local State.
    pub fn update_last_live_timestamp(&self) {
        self.local_state.set_time(
            prefs::STABILITY_BROWSER_LAST_LIVE_TIME_STAMP,
            wall_clock_now(),
        );
    }

    /// The user data directory that the beacon was created with.
    pub fn user_data_dir_for_testing(&self) -> &Path {
        &self.user_data_dir
    }

    /// The beacon file path. Empty before [`Self::initialize`] and when the
    /// beacon file is not used.
    pub fn beacon_file_path_for_testing(&self) -> &Path {
        &self.beacon_file_path
    }

    /// Registers the Local State prefs used by this class.
    pub fn register_prefs(registry: &PrefRegistrySimple) {
        registry.register_boolean_pref(
            prefs::STABILITY_EXITED_CLEANLY,
            true,
            NO_REGISTRATION_FLAGS,
        );
        registry.register_time_pref(
            prefs::STABILITY_BROWSER_LAST_LIVE_TIME_STAMP,
            Time::default(),
            LOSSY_PREF,
        );
        // This pref is registered here rather than in SafeSeedManager because
        // the beacon increments it. See `maybe_increment_crash_streak`.
        registry.register_integer_pref(VARIATIONS_CRASH_STREAK, 0, NO_REGISTRATION_FLAGS);
    }

    /// Checks that Chrome exited cleanly. Does nothing after
    /// [`Self::skip_clean_shutdown_steps_for_testing`].
    ///
    /// # Panics
    ///
    /// Panics if the previous session did not exit cleanly.
    pub fn ensure_clean_shutdown(local_state: &PrefService) {
        if !SKIP_CLEAN_SHUTDOWN_STEPS.get() {
            assert!(local_state.get_boolean(prefs::STABILITY_EXITED_CLEANLY));
        }
    }

    /// Sets the Local State beacon value for tests.
    pub fn set_stability_exited_cleanly_for_testing(
        local_state: &PrefService,
        exited_cleanly: bool,
    ) {
        local_state.set_boolean(prefs::STABILITY_EXITED_CLEANLY, exited_cleanly);
    }

    /// Clears the Local State beacon value for tests.
    pub fn reset_stability_exited_cleanly_for_testing(local_state: &PrefService) {
        local_state.clear_pref(prefs::STABILITY_EXITED_CLEANLY);
    }

    /// Returns well-formed beacon file contents with the given values.
    pub fn create_beacon_file_contents_for_testing(
        exited_cleanly: bool,
        crash_streak: i32,
    ) -> String {
        format!(
            "{{\n  \"{}\":{},\n  \"{}\":{}\n}}",
            prefs::STABILITY_EXITED_CLEANLY,
            exited_cleanly,
            VARIATIONS_CRASH_STREAK,
            crash_streak
        )
    }

    /// Makes [`Self::ensure_clean_shutdown`] and the beacon writes do nothing
    /// on this thread.
    pub fn skip_clean_shutdown_steps_for_testing() {
        SKIP_CLEAN_SHUTDOWN_STEPS.set(true);
    }

    /// `DidPreviousSessionExitCleanly` on a platform with the beacon file.
    /// `beacon_dict` is the validated beacon file contents, if any.
    fn did_previous_session_exited_cleanly_from(&self, beacon_dict: Option<&Dict>) -> bool {
        if !self.is_beacon_file_supported() {
            return self
                .local_state
                .get_boolean(prefs::STABILITY_EXITED_CLEANLY);
        }
        beacon_dict
            .and_then(|dict| dict.get(prefs::STABILITY_EXITED_CLEANLY))
            .and_then(Value::as_bool)
            .unwrap_or(true)
    }

    /// `BeaconFileSupported`: the user data directory is not empty.
    fn is_beacon_file_supported(&self) -> bool {
        !self.beacon_file_path.as_os_str().is_empty()
    }

    /// Writes the exited-cleanly value and the crash streak to the beacon file.
    fn write_beacon_file(&self, exited_cleanly: bool) {
        let mut dict = Dict::new();
        dict.insert(
            prefs::STABILITY_EXITED_CLEANLY.to_owned(),
            Value::Bool(exited_cleanly),
        );
        dict.insert(
            VARIATIONS_CRASH_STREAK.to_owned(),
            Value::Int(self.local_state.get_integer(VARIATIONS_CRASH_STREAK)),
        );
        let json_string = Value::Dict(dict).to_json();
        debug_assert!(!json_string.is_empty());
        let result = write_beacon_file_content(&self.beacon_file_path, json_string.as_bytes());
        self.histograms
            .record(histograms::BEACON_FILE_WRITE, result as i64);
    }
}

/// The wall clock, as `base::Time::Now()`.
fn wall_clock_now() -> Time {
    let micros = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_micros()).unwrap_or(i64::MAX)
        });
    Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
}

/// Increments `VARIATIONS_CRASH_STREAK` if the previous session did not exit
/// cleanly, and records the crash streak. `beacon_dict` is the validated beacon
/// file contents, if any. Without them the crash streak comes from Local State.
fn maybe_increment_crash_streak(
    did_previous_session_exit_cleanly: bool,
    beacon_dict: Option<&Dict>,
    local_state: &PrefService,
    histograms: &Histograms,
) {
    let local_state_num_crashes = local_state.get_integer(VARIATIONS_CRASH_STREAK);
    let mut num_crashes = local_state_num_crashes;

    if let Some(file_crash_streak) = beacon_dict
        .and_then(|dict| dict.get(VARIATIONS_CRASH_STREAK))
        .and_then(Value::as_int)
    {
        histograms.record(
            histograms::CRASH_STREAK_DISCREPANCY,
            (i64::from(local_state_num_crashes) - i64::from(file_crash_streak)).abs(),
        );
        num_crashes = file_crash_streak;
    }

    if !did_previous_session_exit_cleanly {
        // The streak is not cleared when a run does not crash. It is incremented
        // on each crash until a new seed is fetched. Only Local State is written
        // here. The beacon file is written later, by `write_beacon_file`.
        num_crashes = num_crashes.saturating_add(1);
        local_state.set_integer(VARIATIONS_CRASH_STREAK, num_crashes);
    }
    histograms.record(
        histograms::STREAK_CRASHES,
        i64::from(num_crashes.clamp(0, 100)),
    );
}

/// Records the state of the beacon file at startup.
fn record_beacon_file_state(histograms: &Histograms, file_state: BeaconFileState) {
    histograms.record(histograms::BEACON_FILE_STATE_AT_STARTUP, file_state as i64);
}

/// Returns the contents of the beacon file if the path is set, the file can be
/// read and parsed, and the contents have the expected keys. Otherwise, returns
/// `None`. Each case is recorded as a [`BeaconFileState`].
fn maybe_get_file_contents(beacon_file_path: &Path, histograms: &Histograms) -> Option<Value> {
    if beacon_file_path.as_os_str().is_empty() {
        return None;
    }

    let beacon_file_contents = match read_json_file(beacon_file_path) {
        Ok(value) => value,
        Err(error_code) => {
            record_beacon_file_state(histograms, BeaconFileState::NotDeserializable);
            histograms.record(
                histograms::BEACON_FILE_DESERIALIZATION_ERROR,
                i64::from(error_code),
            );
            return None;
        }
    };

    let Some(beacon_dict) = beacon_file_contents.as_dict() else {
        record_beacon_file_state(histograms, BeaconFileState::MissingDictionary);
        return None;
    };
    if beacon_dict.is_empty() {
        record_beacon_file_state(histograms, BeaconFileState::MissingDictionary);
        return None;
    }
    if beacon_dict
        .get(VARIATIONS_CRASH_STREAK)
        .and_then(Value::as_int)
        .is_none()
    {
        record_beacon_file_state(histograms, BeaconFileState::MissingCrashStreak);
        return None;
    }
    if beacon_dict
        .get(prefs::STABILITY_EXITED_CLEANLY)
        .and_then(Value::as_bool)
        .is_none()
    {
        record_beacon_file_state(histograms, BeaconFileState::MissingBeacon);
        return None;
    }
    record_beacon_file_state(histograms, BeaconFileState::Readable);
    Some(beacon_file_contents)
}

/// Reads and parses a JSON file with the Chromium extensions, as
/// `JSONFileValueDeserializer::Deserialize`. On failure returns its error code.
fn read_json_file(path: &Path) -> Result<Value, i32> {
    let bytes = fs::read(path).map_err(|_| {
        if path.exists() {
            JSON_ERROR_CANNOT_READ_FILE
        } else {
            JSON_ERROR_NO_SUCH_FILE
        }
    })?;
    // Invalid UTF-8 is a parse error, as in the C++ reader without
    // JSON_REPLACE_INVALID_CHARACTERS.
    let text = std::str::from_utf8(&bytes).map_err(|_| JSON_ERROR_INVALID_FORMAT)?;
    Value::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS).ok_or(JSON_ERROR_INVALID_FORMAT)
}

/// Writes `data` to the beacon file at `path` through a new temporary file that
/// is renamed over `path`. A symlink planted at `path` is replaced, not
/// followed. The temporary file is not synced, since that is too slow for the
/// startup and shutdown paths.
fn write_beacon_file_content(path: &Path, data: &[u8]) -> BeaconFileWriteResult {
    let dir = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    let base_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let Some((temp_path, mut temp_file)) = create_temp_file(dir, &base_name) else {
        return BeaconFileWriteResult::CreateTempFileFailed;
    };
    if temp_file.write_all(data).is_err() {
        drop(temp_file);
        let _ = fs::remove_file(&temp_path);
        return BeaconFileWriteResult::WriteTempFileFailed;
    }
    drop(temp_file);
    if fs::rename(&temp_path, path).is_err() {
        let _ = fs::remove_file(&temp_path);
        return BeaconFileWriteResult::ReplaceFailed;
    }
    BeaconFileWriteResult::Success
}

/// Creates a new file in `dir` with a random name that starts with `prefix`,
/// as `CreateAndOpenTemporaryFileInDir`. The file is readable only by its
/// owner on Unix.
fn create_temp_file(dir: &Path, prefix: &str) -> Option<(PathBuf, File)> {
    for _ in 0..100 {
        let temp_path = dir.join(format!("{prefix}.tmp{:016x}", SystemRandom.next_u64()));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&temp_path) {
            Ok(file) => return Some((temp_path, file)),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(_) => return None,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{make_service, TempDir};
    use chromium_base::metrics::Histograms;
    use chromium_base::task::TaskQueue;
    use chromium_base::value::Value;
    use components_prefs_s1::pref_registry::RegisteredPrefType;
    use components_prefs_s2::pref_service::PrefService;
    use components_prefs_s2::value_conv::time_to_value;
    use std::fs;
    use std::path::Path;
    use std::rc::Rc;

    /// The Local State of the C++ `CleanExitBeaconTest`, with the beacon prefs
    /// registered as `SetUp` does.
    fn new_prefs() -> Rc<PrefService> {
        make_service(|registry| {
            registry.register_preference(
                prefs::STABILITY_EXITED_CLEANLY,
                Value::Bool(true),
                NO_REGISTRATION_FLAGS,
                RegisteredPrefType::Other,
            );
            registry.register_preference(
                prefs::STABILITY_BROWSER_LAST_LIVE_TIME_STAMP,
                time_to_value(Time::default()),
                LOSSY_PREF,
                RegisteredPrefType::Time,
            );
            registry.register_preference(
                VARIATIONS_CRASH_STREAK,
                Value::Int(0),
                NO_REGISTRATION_FLAGS,
                RegisteredPrefType::Other,
            );
        })
        .0
    }

    /// `TestCleanExitBeacon`: a beacon that is initialized when it is created.
    fn initialized_beacon<'a>(
        prefs: &'a PrefService,
        histograms: &Histograms,
        user_data_dir: &Path,
    ) -> CleanExitBeacon<'a> {
        let mut beacon = CleanExitBeacon::new(
            user_data_dir,
            prefs,
            histograms.clone(),
            TaskQueue::default(),
        );
        beacon.initialize();
        beacon
    }

    fn expect_unique_sample(histograms: &Histograms, name: &str, sample: i64) {
        assert_eq!(histograms.samples(name), vec![sample], "{name}");
    }

    fn beacon_path(dir: &Path) -> PathBuf {
        dir.join(CLEAN_EXIT_BEACON_FILENAME)
    }

    /// `GetLatestTemporaryFileWithNamePrefix` finds no file left next to the
    /// beacon file.
    fn has_temporary_file(dir: &Path) -> bool {
        fs::read_dir(dir).expect("read dir").any(|entry| {
            let name = entry.expect("entry").file_name();
            let name = name.to_string_lossy();
            name.starts_with(CLEAN_EXIT_BEACON_FILENAME) && name != CLEAN_EXIT_BEACON_FILENAME
        })
    }

    const WELL_FORMED_FALSE: &str =
        "{\"user_experience_metrics.stability.exited_cleanly\":false,\"variations_crash_streak\":0}";
    const WELL_FORMED_TRUE: &str =
        "{\"user_experience_metrics.stability.exited_cleanly\":true,\"variations_crash_streak\":0}";

    fn file_text(path: &Path) -> String {
        fs::read_to_string(path).expect("read beacon file")
    }

    fn write_beacon(path: &Path, contents: &str) {
        fs::write(path, contents).expect("write beacon file");
    }

    #[test]
    fn crash_streak_metric_with_default_prefs() {
        let prefs = new_prefs();
        let histograms = Histograms::default();
        CleanExitBeacon::reset_stability_exited_cleanly_for_testing(&prefs);
        let _beacon = initialized_beacon(&prefs, &histograms, Path::new(""));
        expect_unique_sample(&histograms, "Variations.SafeMode.Streak.Crashes", 0);
    }

    #[test]
    fn crash_streak_metric_with_no_crashes() {
        let prefs = new_prefs();
        let histograms = Histograms::default();
        CleanExitBeacon::set_stability_exited_cleanly_for_testing(&prefs, true);
        prefs.set_integer(VARIATIONS_CRASH_STREAK, 0);
        let _beacon = initialized_beacon(&prefs, &histograms, Path::new(""));
        expect_unique_sample(&histograms, "Variations.SafeMode.Streak.Crashes", 0);
    }

    #[test]
    fn crash_streak_metric_with_some_crashes() {
        let prefs = new_prefs();
        let histograms = Histograms::default();
        CleanExitBeacon::set_stability_exited_cleanly_for_testing(&prefs, true);
        prefs.set_integer(VARIATIONS_CRASH_STREAK, 1);
        let _beacon = initialized_beacon(&prefs, &histograms, Path::new(""));
        expect_unique_sample(&histograms, "Variations.SafeMode.Streak.Crashes", 1);
    }

    #[test]
    fn crash_increments_crash_streak() {
        let prefs = new_prefs();
        let histograms = Histograms::default();
        CleanExitBeacon::set_stability_exited_cleanly_for_testing(&prefs, false);
        prefs.set_integer(VARIATIONS_CRASH_STREAK, 1);
        let _beacon = initialized_beacon(&prefs, &histograms, Path::new(""));
        assert_eq!(prefs.get_integer(VARIATIONS_CRASH_STREAK), 2);
        expect_unique_sample(&histograms, "Variations.SafeMode.Streak.Crashes", 2);
    }

    #[test]
    fn crash_increments_crash_streak_with_default_crash_streak_pref() {
        let prefs = new_prefs();
        let histograms = Histograms::default();
        CleanExitBeacon::set_stability_exited_cleanly_for_testing(&prefs, false);
        let _beacon = initialized_beacon(&prefs, &histograms, Path::new(""));
        assert_eq!(prefs.get_integer(VARIATIONS_CRASH_STREAK), 1);
        expect_unique_sample(&histograms, "Variations.SafeMode.Streak.Crashes", 1);
    }

    #[test]
    fn init_without_user_data_dir() {
        let prefs = new_prefs();
        let histograms = Histograms::default();
        let beacon = initialized_beacon(&prefs, &histograms, Path::new(""));
        assert!(beacon.user_data_dir_for_testing().as_os_str().is_empty());
        assert!(beacon.beacon_file_path_for_testing().as_os_str().is_empty());
        assert_eq!(
            histograms.total("Variations.ExtendedSafeMode.BeaconFileStateAtStartup"),
            0
        );
    }

    /// `BadBeaconFileTest.InitWithUnusableBeaconFile`, for one parameter set.
    fn check_bad_beacon_file(beacon_file_exists: bool, contents: &str, state: BeaconFileState) {
        let prefs = new_prefs();
        let histograms = Histograms::default();
        let dir = TempDir::new();
        if beacon_file_exists {
            write_beacon(&beacon_path(dir.path()), contents);
        }
        let _beacon = initialized_beacon(&prefs, &histograms, dir.path());
        expect_unique_sample(
            &histograms,
            "Variations.ExtendedSafeMode.BeaconFileStateAtStartup",
            state as i64,
        );
    }

    #[test]
    fn bad_beacon_file_no_variations_file() {
        check_bad_beacon_file(false, "", BeaconFileState::NotDeserializable);
    }

    #[test]
    fn bad_beacon_file_empty_variations_file() {
        check_bad_beacon_file(true, "", BeaconFileState::NotDeserializable);
    }

    #[test]
    fn bad_beacon_file_not_dictionary() {
        check_bad_beacon_file(true, "{abc123", BeaconFileState::NotDeserializable);
    }

    #[test]
    fn bad_beacon_file_empty_dictionary() {
        check_bad_beacon_file(true, "{}", BeaconFileState::MissingDictionary);
    }

    #[test]
    fn bad_beacon_file_missing_crash_streak() {
        check_bad_beacon_file(
            true,
            "{\"user_experience_metrics.stability.exited_cleanly\":true}",
            BeaconFileState::MissingCrashStreak,
        );
    }

    #[test]
    fn bad_beacon_file_missing_beacon() {
        check_bad_beacon_file(
            true,
            "{\"variations_crash_streak\":1}",
            BeaconFileState::MissingBeacon,
        );
    }

    #[test]
    fn init_with_beacon_file() {
        let prefs = new_prefs();
        let histograms = Histograms::default();
        let dir = TempDir::new();
        let num_crashes = 2;
        write_beacon(
            &beacon_path(dir.path()),
            &CleanExitBeacon::create_beacon_file_contents_for_testing(true, num_crashes),
        );

        let beacon = initialized_beacon(&prefs, &histograms, dir.path());
        expect_unique_sample(
            &histograms,
            "Variations.ExtendedSafeMode.BeaconFileStateAtStartup",
            BeaconFileState::Readable as i64,
        );
        assert!(beacon.exited_cleanly());
        expect_unique_sample(
            &histograms,
            "Variations.SafeMode.Streak.Crashes",
            i64::from(num_crashes),
        );
    }

    #[test]
    fn init_with_crash_and_beacon_file() {
        let prefs = new_prefs();
        let histograms = Histograms::default();
        let dir = TempDir::new();
        let last_session_num_crashes = 2;
        write_beacon(
            &beacon_path(dir.path()),
            &CleanExitBeacon::create_beacon_file_contents_for_testing(
                false,
                last_session_num_crashes,
            ),
        );

        let updated_num_crashes = last_session_num_crashes + 1;
        let beacon = initialized_beacon(&prefs, &histograms, dir.path());
        expect_unique_sample(
            &histograms,
            "Variations.ExtendedSafeMode.BeaconFileStateAtStartup",
            BeaconFileState::Readable as i64,
        );
        assert!(!beacon.exited_cleanly());
        expect_unique_sample(
            &histograms,
            "Variations.SafeMode.Streak.Crashes",
            i64::from(updated_num_crashes),
        );
    }

    #[test]
    fn record_no_crash_streak_discrepancy() {
        let prefs = new_prefs();
        let histograms = Histograms::default();
        let dir = TempDir::new();
        let num_crashes = 2;
        write_beacon(
            &beacon_path(dir.path()),
            &CleanExitBeacon::create_beacon_file_contents_for_testing(false, num_crashes),
        );
        prefs.set_integer(VARIATIONS_CRASH_STREAK, num_crashes);

        let _beacon = initialized_beacon(&prefs, &histograms, dir.path());
        expect_unique_sample(&histograms, "Variations.SafeMode.CrashStreakDiscrepancy", 0);
    }

    #[test]
    fn record_crash_streak_discrepancy() {
        let prefs = new_prefs();
        let histograms = Histograms::default();
        let dir = TempDir::new();
        let num_crashes = 2;
        write_beacon(
            &beacon_path(dir.path()),
            &CleanExitBeacon::create_beacon_file_contents_for_testing(false, num_crashes),
        );
        let discrepancy = 10;
        prefs.set_integer(VARIATIONS_CRASH_STREAK, num_crashes + discrepancy);

        let _beacon = initialized_beacon(&prefs, &histograms, dir.path());
        expect_unique_sample(
            &histograms,
            "Variations.SafeMode.CrashStreakDiscrepancy",
            i64::from(discrepancy),
        );
    }

    #[test]
    fn write_beacon_value_when_not_exiting_cleanly() {
        let prefs = new_prefs();
        let histograms = Histograms::default();
        let dir = TempDir::new();
        let beacon_file_path = beacon_path(dir.path());
        assert!(!beacon_file_path.exists());

        let mut beacon = initialized_beacon(&prefs, &histograms, dir.path());
        beacon.write_beacon_value(false, true);

        // The beacon file exists and has well-formed contents.
        assert!(beacon_file_path.exists());
        assert_eq!(file_text(&beacon_file_path), WELL_FORMED_FALSE);
        expect_unique_sample(
            &histograms,
            "Variations.ExtendedSafeMode.BeaconFileWrite",
            BeaconFileWriteResult::Success as i64,
        );

        // Writing the same value again does not write the file again.
        beacon.write_beacon_value(false, false);
        assert_eq!(file_text(&beacon_file_path), WELL_FORMED_FALSE);
        expect_unique_sample(
            &histograms,
            "Variations.ExtendedSafeMode.BeaconFileWrite",
            BeaconFileWriteResult::Success as i64,
        );
    }

    #[cfg(unix)]
    #[test]
    fn write_beacon_value_does_not_follow_symlink() {
        let prefs = new_prefs();
        let histograms = Histograms::default();
        let other_dir = TempDir::new();
        let target_path = other_dir.path().join("target");
        let target_contents = "original contents";
        write_beacon(&target_path, target_contents);

        let dir = TempDir::new();
        let beacon_file_path = beacon_path(dir.path());
        std::os::unix::fs::symlink(&target_path, &beacon_file_path).expect("symlink");

        let mut beacon = initialized_beacon(&prefs, &histograms, dir.path());
        beacon.write_beacon_value(false, true);
        expect_unique_sample(
            &histograms,
            "Variations.ExtendedSafeMode.BeaconFileWrite",
            BeaconFileWriteResult::Success as i64,
        );

        // The symlink target must be untouched.
        assert_eq!(file_text(&target_path), target_contents);

        // The beacon file path is now a regular file with the beacon contents.
        assert!(fs::read_link(&beacon_file_path).is_err());
        assert_eq!(file_text(&beacon_file_path), WELL_FORMED_FALSE);
        assert!(!has_temporary_file(dir.path()));
    }

    #[cfg(unix)]
    #[test]
    fn write_beacon_value_replaces_dangling_symlink() {
        let prefs = new_prefs();
        let histograms = Histograms::default();
        let other_dir = TempDir::new();
        let target_path = other_dir.path().join("missing_target");
        assert!(!target_path.exists());

        let dir = TempDir::new();
        let beacon_file_path = beacon_path(dir.path());
        std::os::unix::fs::symlink(&target_path, &beacon_file_path).expect("symlink");

        let mut beacon = initialized_beacon(&prefs, &histograms, dir.path());
        beacon.write_beacon_value(false, true);
        expect_unique_sample(
            &histograms,
            "Variations.ExtendedSafeMode.BeaconFileWrite",
            BeaconFileWriteResult::Success as i64,
        );

        assert!(!target_path.exists());
        assert!(fs::read_link(&beacon_file_path).is_err());
        assert_eq!(file_text(&beacon_file_path), WELL_FORMED_FALSE);
        assert!(!has_temporary_file(dir.path()));
    }

    #[test]
    fn write_beacon_value_when_exiting_cleanly() {
        let prefs = new_prefs();
        let histograms = Histograms::default();
        let dir = TempDir::new();
        let beacon_file_path = beacon_path(dir.path());
        assert!(!beacon_file_path.exists());

        let mut beacon = initialized_beacon(&prefs, &histograms, dir.path());
        beacon.write_beacon_value(true, false);

        assert!(beacon_file_path.exists());
        assert_eq!(file_text(&beacon_file_path), WELL_FORMED_TRUE);
        expect_unique_sample(
            &histograms,
            "Variations.ExtendedSafeMode.BeaconFileWrite",
            BeaconFileWriteResult::Success as i64,
        );

        // Writing the same value again does not write the file again.
        beacon.write_beacon_value(true, false);
        assert_eq!(file_text(&beacon_file_path), WELL_FORMED_TRUE);
        expect_unique_sample(
            &histograms,
            "Variations.ExtendedSafeMode.BeaconFileWrite",
            BeaconFileWriteResult::Success as i64,
        );
    }

    /// The C++ test checks a DCHECK death: `is_extended_safe_mode` allows only
    /// `exited_cleanly == false`.
    #[test]
    #[should_panic]
    fn invalid_write_beacon_value_args_trigger_dcheck() {
        let prefs = new_prefs();
        let histograms = Histograms::default();
        let dir = TempDir::new();
        let mut beacon = initialized_beacon(&prefs, &histograms, dir.path());
        beacon.write_beacon_value(true, true);
    }
}
