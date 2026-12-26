// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/variations/variations_safe_seed_store.{h,cc}`:
//! the state of the safe seed, which is read and written by a
//! [`SeedReaderWriter`].

use std::path::Path;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::Time;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;
use components_variations_s1::entropy_provider::EntropyProviders;
use components_variations_s1::metrics::{LoadSeedResult, StoreSeedResult};
use components_variations_s1::pref_names as prefs;

use crate::channel::Channel;
use crate::field_trial::FieldTrialList;
use crate::seed_codec::SeedCodec;
use crate::seed_file_info::StoredSeedFileInfo;
use crate::seed_reader_writer::{
    ReadSeedDataCallback, SeedReaderWriter, SeedReaderWriterParams, StartupReadMode,
    ValidatedSeedInfo, DEFAULT_GROUP, SAFE_SEED_FIELDS_PREFS, SEED_FILES_GROUP, SEED_FILE_TRIAL,
};

/// Client-side trial comparing eager and deferred Safe Seed File initialization.
pub const SAFE_SEED_STARTUP_READ_TRIAL: &str = "SafeSeedStartupReadTrial";
pub const SAFE_SEED_STARTUP_READ_CONTROL_GROUP: &str = "Control_Eager";
pub const SAFE_SEED_STARTUP_READ_TREATMENT_GROUP: &str = "Treatment_Deferred";

/// The name of the seed file that stores the safe seed data and other
/// seed-related information in a compressed proto.
const SAFE_SEED_FILENAME: &str = "VariationsSafeSeedV2";

/// Whether the client defers the safe seed read, which is the treatment group of
/// [`SAFE_SEED_STARTUP_READ_TRIAL`]. Only pre-stable clients in the seed files
/// group take part.
///
/// Compares startup and stability metrics among pre-stable Seed File clients,
/// independently of the experiment that selects their storage backend. The
/// SeedReaderWriter member constructed before the constructor body runs sets up
/// the seed file trial without reading the safe file.
fn should_defer_safe_seed_read(
    seed_file_dir: &Path,
    channel: Channel,
    entropy_providers: Option<&EntropyProviders<'_>>,
) -> bool {
    let Some(entropy_providers) = entropy_providers else {
        return false;
    };
    if seed_file_dir.as_os_str().is_empty()
        || !matches!(channel, Channel::Canary | Channel::Dev | Channel::Beta)
        || FieldTrialList::find_full_name(SEED_FILE_TRIAL) != SEED_FILES_GROUP
    {
        return false;
    }
    let trial = match FieldTrialList::find(SAFE_SEED_STARTUP_READ_TRIAL) {
        Some(trial) => trial,
        None => {
            // A zero randomization seed uses this trial's name, keeping its
            // assignment independent of the Seed File storage trial's fixed
            // randomization seed.
            let trial = FieldTrialList::factory_get_field_trial(
                SAFE_SEED_STARTUP_READ_TRIAL,
                100,
                DEFAULT_GROUP,
                entropy_providers.default_entropy(),
                0,
            );
            trial.append_group(SAFE_SEED_STARTUP_READ_CONTROL_GROUP, 50);
            trial.append_group(SAFE_SEED_STARTUP_READ_TREATMENT_GROUP, 50);
            trial
        }
    };
    // Activate both groups before their initialization behavior differs, even
    // when the treatment never needs to read the safe file in this session.
    trial.group_name() == SAFE_SEED_STARTUP_READ_TREATMENT_GROUP
}

/// Encapsulates details of reading and modifying safe seed state.
pub struct VariationsSafeSeedStore {
    /// Local State accessor.
    local_state: Rc<PrefService>,
    /// Handles reads and writes to seed files.
    seed_reader_writer: SeedReaderWriter,
}

impl VariationsSafeSeedStore {
    /// `local_state` should generally be the same value that
    /// `VariationsSeedStore` uses. `seed_file_dir` is the file path to the seed
    /// file directory. If empty, the seed is not stored in a separate seed file,
    /// only in `local_state`. `entropy_providers` is used to provide entropy
    /// when setting up the seed file field trial. If `None`, the client will not
    /// participate in the experiment.
    ///
    /// Eligible pre-stable Seed File clients defer initialization in the
    /// treatment group of [`SAFE_SEED_STARTUP_READ_TRIAL`]. All others
    /// initialize during construction.
    pub fn new(
        local_state: Rc<PrefService>,
        seed_file_dir: &Path,
        channel: Channel,
        entropy_providers: Option<&EntropyProviders<'_>>,
        codec: Rc<dyn SeedCodec>,
        histograms: Histograms,
    ) -> Self {
        let seed_reader_writer = SeedReaderWriter::new(
            Rc::clone(&local_state),
            SeedReaderWriterParams {
                seed_file_dir,
                seed_filename: SAFE_SEED_FILENAME,
                fields_prefs: SAFE_SEED_FIELDS_PREFS,
                channel,
                entropy_providers,
                histogram_suffix: "Safe",
                codec,
                histograms,
                file_task_runner: None,
                owner_queue: None,
                startup_read_mode: StartupReadMode::Deferred,
            },
        );
        let store = Self {
            local_state,
            seed_reader_writer,
        };
        // Delay the control group's synchronous read until its trial is active.
        if !should_defer_safe_seed_read(seed_file_dir, channel, entropy_providers) {
            store.seed_reader_writer.ensure_seed_file_read_sync();
        }
        store
    }

    /// Returns whether initialization is complete, without reading the seed
    /// file.
    pub fn is_initialized(&self) -> bool {
        self.seed_reader_writer.is_initialized()
    }

    /// The time at which the safe seed was persisted to the underlying storage.
    pub fn get_fetch_time(&self) -> Time {
        self.seed_reader_writer.get_seed_info().client_fetch_time
    }

    pub fn set_fetch_time(&self, fetch_time: Time) {
        self.seed_reader_writer.set_fetch_time(fetch_time);
    }

    /// The milestone that was used for the safe seed.
    pub fn get_milestone(&self) -> i32 {
        self.seed_reader_writer.get_seed_info().milestone
    }

    /// The last server-provided safe seed date of when the seed to be used was
    /// fetched.
    pub fn get_time_for_study_date_checks(&self) -> Time {
        self.seed_reader_writer.get_seed_info().seed_date
    }

    /// Setter for the safe seed and other seed-related info.
    pub fn set_compressed_seed(&self, seed_info: ValidatedSeedInfo) -> StoreSeedResult {
        self.seed_reader_writer.store_validated_seed_info(seed_info)
    }

    /// The locale associated with the safe seed in the underlying storage.
    pub fn get_locale(&self) -> String {
        self.local_state
            .get_string(prefs::VARIATIONS_SAFE_SEED_LOCALE)
    }

    pub fn set_locale(&self, locale: &str) {
        self.local_state
            .set_string(prefs::VARIATIONS_SAFE_SEED_LOCALE, locale);
    }

    /// The permanent consistency country associated with the safe seed in the
    /// underlying storage.
    pub fn get_permanent_consistency_country(&self) -> String {
        self.seed_reader_writer
            .get_seed_info()
            .permanent_country_code
    }

    /// The session consistency country associated with the safe seed in the
    /// underlying storage.
    pub fn get_session_consistency_country(&self) -> String {
        self.seed_reader_writer.get_seed_info().session_country_code
    }

    /// The seed reader and writer, for testing.
    pub fn get_seed_reader_writer_for_testing(&self) -> &SeedReaderWriter {
        &self.seed_reader_writer
    }

    /// Replaces the seed reader and writer, for testing.
    pub fn set_seed_reader_writer_for_testing(&mut self, seed_reader_writer: SeedReaderWriter) {
        self.seed_reader_writer = seed_reader_writer;
    }

    /// Clears all state in the underlying storage.
    pub fn clear_state(&self) {
        // Clear the locale before readers can run and update it or destroy the
        // store.
        self.local_state
            .clear_pref(prefs::VARIATIONS_SAFE_SEED_LOCALE);
        // Seed and other related information is cleared by the SeedReaderWriter.
        self.seed_reader_writer.clear_all_seed_info();
    }

    /// `ReadSeedData(std::string*, std::string*)`: reads the seed data
    /// synchronously. Side-effect: if the read fails, clears the prefs of the
    /// seed.
    ///
    /// # Panics
    ///
    /// Panics if the seed data may be purged from memory. See
    /// [`SeedReaderWriter::read_seed_data_on_startup`].
    pub fn read_seed_data_on_startup(
        &self,
        seed_data: &mut Vec<u8>,
        base64_seed_signature: Option<&mut String>,
    ) -> LoadSeedResult {
        self.seed_reader_writer
            .read_seed_data_on_startup(seed_data, base64_seed_signature)
    }

    /// `ReadSeedData(ReadSeedDataCallback)`: reads and processes the seed data,
    /// then calls `done_callback`.
    pub fn read_seed_data(&self, done_callback: ReadSeedDataCallback) {
        self.seed_reader_writer.read_seed_data(done_callback);
    }

    /// Allows the safe seed to be purged from memory after being persisted.
    pub fn allow_to_purge_seed_data_from_memory(&self) {
        self.seed_reader_writer
            .allow_to_purge_seed_data_from_memory();
    }

    /// Commits any pending write to disk immediately.
    pub fn commit_pending_write(&self) {
        self.seed_reader_writer.commit_pending_write();
    }

    /// Calls `done_callback` with the stored seed info for debugging.
    pub fn get_stored_seed_info_for_debugging(
        &self,
        done_callback: Box<dyn FnOnce(StoredSeedFileInfo)>,
    ) {
        self.seed_reader_writer
            .get_stored_seed_info_for_debugging(done_callback);
    }

    /// Registers the preferences of the safe seed.
    pub fn register_prefs(registry: &PrefRegistrySimple) {
        registry.register_string_pref(prefs::VARIATIONS_SAFE_COMPRESSED_SEED, "", 0);
        registry.register_time_pref(prefs::VARIATIONS_SAFE_SEED_DATE, Time::default(), 0);
        registry.register_time_pref(prefs::VARIATIONS_SAFE_SEED_FETCH_TIME, Time::default(), 0);
        registry.register_string_pref(prefs::VARIATIONS_SAFE_SEED_LOCALE, "", 0);
        registry.register_integer_pref(prefs::VARIATIONS_SAFE_SEED_MILESTONE, 0, 0);
        registry.register_string_pref(
            prefs::VARIATIONS_SAFE_SEED_PERMANENT_CONSISTENCY_COUNTRY,
            "",
            0,
        );
        registry.register_string_pref(
            prefs::VARIATIONS_SAFE_SEED_SESSION_CONSISTENCY_COUNTRY,
            "",
            0,
        );
        registry.register_string_pref(prefs::VARIATIONS_SAFE_SEED_SIGNATURE, "", 0);
    }
}
