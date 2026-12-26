// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The `SeedReaderWriterSeedFilesGroupTest` cases: clients in the seed files
//! group read and write the seed file.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::RunLoop;

use super::*;
use crate::seed_reader_writer::{ReadSeedDataResult, SeedInfo};

/// The channels of `SeedReaderWriterSeedFilesGroupTest` (`kSeedFilesGroup`).
const SEED_FILE_CHANNELS: [Channel; 4] = [
    Channel::Canary,
    Channel::Dev,
    Channel::Beta,
    Channel::Stable,
];

/// The instantiation `SeedReaderWriterSeedFilesGroupTest`: both seeds, the
/// seed files group, and the pre-stable and stable channels.
pub(super) fn group_params() -> Vec<Param> {
    let mut params = Vec::new();
    for fields in [REGULAR_SEED_FIELDS_PREFS, SAFE_SEED_FIELDS_PREFS] {
        for channel in SEED_FILE_CHANNELS {
            params.push(Param {
                fields,
                group: SEED_FILES_GROUP,
                channel,
            });
        }
    }
    params
}

/// The options of the usual reader of the group tests: the temporary directory,
/// the entropy providers, and the eager startup read.
pub(super) fn opts(f: &Fixture, p: &Param) -> ReaderOptions {
    ReaderOptions {
        dir: f.temp_dir.path().to_path_buf(),
        fields: p.fields,
        channel: p.channel,
        with_providers: true,
        deferred: false,
        file_queue: None,
    }
}

/// The options of `CreateDeferredReader()`: the file queue of the fixture.
pub(super) fn deferred_opts(f: &Fixture, p: &Param) -> ReaderOptions {
    ReaderOptions {
        deferred: true,
        ..opts(f, p)
    }
}

/// A `ValidatedSeedInfo` with the seed and the signature. The other fields are
/// empty, as in C++ designated initializers.
pub(super) fn validated(seed_data: Vec<u8>, signature: &str) -> ValidatedSeedInfo {
    ValidatedSeedInfo {
        seed_data,
        signature: signature.to_owned(),
        ..ValidatedSeedInfo::default()
    }
}

/// The C++ `CreateStoredSeedInfo()` compressed, as the test writes it to disk.
pub(super) fn compressed_stored_seed_info() -> Vec<u8> {
    Fixture::compress_stored(&create_stored_seed_info())
}

/// Reads through the callback, then runs the queues until the reply has run.
pub(super) fn read_seed_data_sync(f: &Fixture, reader: &SeedReaderWriter) -> ReadSeedDataResult {
    let slot = Slot::default();
    reader.read_seed_data(slot.setter());
    f.settle();
    slot.take().expect("the read callback ran")
}

/// `ReadSeedDataOnStartup()` returns the result, the seed, and the signature.
pub(super) fn startup_read(reader: &SeedReaderWriter) -> (LoadSeedResult, Vec<u8>, String) {
    Fixture::read_on_startup(reader)
}

/// The seed info of the reader, with the fields as C++ `GetSeedInfo()` gives them.
pub(super) fn seed_info(reader: &SeedReaderWriter) -> SeedInfo {
    reader.get_seed_info()
}

/// The shared log of callback order.
pub(super) type Log = Rc<RefCell<Vec<i32>>>;

#[test]
fn write_seed() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        assert!(!f.seed_file_path().exists());

        let suffix = histogram_suffix_for(p.fields);
        let reader = f.reader(&opts(&f, &p));
        reader.set_timer_for_testing(f.timer.clone());
        f.flush_file();

        let seed_data = create_variations_seed();
        let seed_date = now();
        let fetch_time = now();
        reader.store_validated_seed_info(ValidatedSeedInfo {
            seed_data: seed_data.clone(),
            signature: "signature".to_owned(),
            milestone: 2,
            seed_date,
            client_fetch_time: fetch_time,
            session_country_code: "us".to_owned(),
            session_geo_level1: "us-ny".to_owned(),
            ..ValidatedSeedInfo::default()
        });

        // Force write.
        f.timer.fire();
        f.flush_file();

        // Verify that a seed was written to a seed file.
        let seed_file_data = fs::read(f.seed_file_path()).expect("the seed file exists");
        assert!(!seed_file_data.is_empty());
        assert_eq!(
            f.histograms
                .total(&format!("Variations.SeedFile.CompressionTime.{suffix}")),
            1
        );

        // Verify that the seed data is loaded correctly.
        let reader_for_read = f.reader(&opts(&f, &p));
        let (result, stored_seed_data, stored_signature) = startup_read(&reader_for_read);
        assert_eq!(result, LoadSeedResult::Success);
        assert_eq!(stored_seed_data, seed_data);
        assert_eq!(
            f.histograms
                .total(&format!("Variations.SeedFile.DecompressionTime.{suffix}")),
            1
        );
        assert_eq!(stored_signature, "signature");
        assert_eq!(reader.get_seed_info().signature, "signature");
        assert_eq!(reader.get_seed_info().milestone, 2);
        assert_eq!(reader.get_seed_info().seed_date, seed_date);
        assert_eq!(reader.get_seed_info().client_fetch_time, fetch_time);
    }
}

#[test]
fn clear_seed() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        // Create and store seed info in the Seed File.
        f.write_file(&compressed_stored_seed_info());

        let reader = f.reader(&opts(&f, &p));
        reader.set_timer_for_testing(f.timer.clone());

        // Verify seed was loaded correctly.
        let (result, stored_seed_data, stored_signature) = startup_read(&reader);
        assert_eq!(result, LoadSeedResult::Success);
        assert!(!stored_seed_data.is_empty());
        assert!(!stored_signature.is_empty());
        let info = seed_info(&reader);
        assert!(!info.signature.is_empty());
        assert_ne!(info.milestone, 0);
        assert!(!info.seed_date.is_null());
        assert!(!info.session_country_code.is_empty());
        assert!(!info.session_geo_level1.is_empty());

        // Clear seed and force write.
        reader.clear_seed_info();
        f.timer.fire();
        f.flush_file();

        // Returned seed data should be empty.
        let (result_after_clear, _, _) = startup_read(&reader);
        assert_eq!(result_after_clear, LoadSeedResult::Empty);
        let info = seed_info(&reader);
        assert!(info.signature.is_empty());
        assert_eq!(info.milestone, 0);
        assert!(info.seed_date.is_null());
        // Session country code is not cleared.
        assert!(!info.session_country_code.is_empty());
        assert!(!info.session_geo_level1.is_empty());

        // Verify that the seed info in the seed file is cleared.
        let cleared = f.read_stored_seed_info();
        assert!(cleared.data_bytes().is_empty());
        assert!(cleared.fields.signature().is_empty());
        assert_eq!(cleared.fields.milestone(), 0);
        assert_eq!(cleared.fields.seed_date(), 0);
        assert_eq!(cleared.fields.client_fetch_time(), 0);
        // Session country code is not cleared.
        assert!(!cleared.fields.session_country_code().is_empty());
        assert!(!cleared.fields.session_geo_level1().is_empty());
    }
}

#[test]
fn clear_session_country_code() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        f.local_state
            .set_string(p.fields.session_country_code, "us");
        if p.has_geo_level1_pref() {
            f.local_state
                .set_string(p.fields.session_geo_level1.unwrap_or_default(), "us-ny");
        }
        // Initialize seed_reader_writer with test thread and timer.
        let reader = f.reader(&opts(&f, &p));
        reader.set_timer_for_testing(f.timer.clone());

        // Initial migration should complete, writing the initial state to the file.
        f.flush_file();

        // Verify that the seed file on disk initially has the session country code.
        let initial = f.read_stored_seed_info();
        assert_eq!(initial.fields.session_country_code(), "us");
        if p.has_geo_level1_pref() {
            assert_eq!(initial.fields.session_geo_level1(), "us-ny");
        }

        assert!(!seed_info(&reader).session_country_code.is_empty());
        if p.has_geo_level1_pref() {
            assert!(!seed_info(&reader).session_geo_level1.is_empty());
        }

        reader.clear_session_country();

        // Session country code is cleared in memory.
        assert!(seed_info(&reader).session_country_code.is_empty());
        assert!(seed_info(&reader).session_geo_level1.is_empty());
        // Local state pref should be cleared.
        assert!(f
            .local_state
            .get_string(p.fields.session_country_code)
            .is_empty());
        if p.has_geo_level1_pref() {
            assert!(f
                .local_state
                .get_string(p.fields.session_geo_level1.unwrap_or_default())
                .is_empty());
        }

        // Force write the update to the seed file.
        f.timer.fire();
        f.flush_file();

        // Verify that the seed file on disk is also updated (cleared).
        let cleared = f.read_stored_seed_info();
        assert!(cleared.fields.session_country_code().is_empty());
        assert!(cleared.fields.session_geo_level1().is_empty());
    }
}

#[test]
fn update_stored_seed_info_fields() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);

        let reader = f.reader(&opts(&f, &p));
        reader.set_timer_for_testing(f.timer.clone());

        // Store a validated seed to ensure the seed file has data.
        let seed_data = create_variations_seed();
        let seed_date = now();
        let fetch_time = now();
        reader.store_validated_seed_info(ValidatedSeedInfo {
            seed_data: seed_data.clone(),
            signature: "signature".to_owned(),
            milestone: 2,
            seed_date,
            client_fetch_time: fetch_time,
            session_country_code: "us".to_owned(),
            session_geo_level1: "us-ny".to_owned(),
            ..ValidatedSeedInfo::default()
        });
        f.timer.fire();
        f.flush_file();

        // 1. Verify updating seed date. It is stored in local state only, so it
        // should not schedule a seed file write.
        let new_seed_date = seed_date + days(1);
        reader.set_seed_date(new_seed_date);
        assert!(!f.timer.is_running());

        let after_date = f.read_stored_seed_info();
        assert_eq!(reader.get_seed_info().seed_date, new_seed_date);
        assert_eq!(f.local_state.get_time(p.fields.seed_date), new_seed_date);
        // The seed file still holds the date from the last seed write.
        assert_eq!(
            SeedReaderWriter::proto_time_to_time(after_date.fields.seed_date()),
            seed_date
        );

        // 2. Verify updating fetch time. It is stored in local state only, so it
        // should not schedule a seed file write.
        let new_fetch_time = fetch_time + days(2);
        reader.set_fetch_time(new_fetch_time);
        assert!(!f.timer.is_running());

        let after_fetch = f.read_stored_seed_info();
        assert_eq!(reader.get_seed_info().client_fetch_time, new_fetch_time);
        assert_eq!(
            f.local_state.get_time(p.fields.client_fetch_time),
            new_fetch_time
        );
        // The seed file still holds the fetch time from the last seed write.
        assert_eq!(
            SeedReaderWriter::proto_time_to_time(after_fetch.fields.client_fetch_time()),
            fetch_time
        );

        // 3. Verify setting permanent consistency country and version.
        reader.set_permanent_consistency_country_and_version("ca", "1.2.3");
        f.timer.fire();
        f.flush_file();

        let after_set_perm = f.read_stored_seed_info();
        assert_eq!(reader.get_seed_info().permanent_country_code, "ca");
        assert_eq!(reader.get_seed_info().permanent_country_version, "1.2.3");
        assert_eq!(after_set_perm.fields.permanent_country_code(), "ca");
        assert_eq!(after_set_perm.fields.permanent_version(), "1.2.3");

        // 4. Verify clearing permanent consistency country and version.
        reader.clear_permanent_consistency_country_and_version();
        f.timer.fire();
        f.flush_file();

        let after_clear_perm = f.read_stored_seed_info();
        assert!(reader.get_seed_info().permanent_country_code.is_empty());
        assert!(reader.get_seed_info().permanent_country_version.is_empty());
        assert!(after_clear_perm.fields.permanent_country_code().is_empty());
        assert!(after_clear_perm.fields.permanent_version().is_empty());

        // 5. Verify SetSessionCountryAndGeoLevel1 skips writes when unchanged or
        // empty, and writes when changed.
        assert!(!reader.set_session_country_and_geo_level1("", "us-ca"));
        assert!(!f.timer.is_running());
        assert!(!reader.set_session_country_and_geo_level1("us", "us-ny"));
        assert!(!f.timer.is_running());

        assert!(reader.set_session_country_and_geo_level1("ca", "ca-on"));
        assert!(f.timer.is_running());
        f.timer.fire();
        f.flush_file();

        let after_set_session = f.read_stored_seed_info();
        assert_eq!(reader.get_seed_info().session_country_code, "ca");
        assert_eq!(reader.get_seed_info().session_geo_level1, "ca-on");
        assert_eq!(after_set_session.fields.session_country_code(), "ca");
        assert_eq!(after_set_session.fields.session_geo_level1(), "ca-on");
        assert_eq!(
            f.local_state.get_string(p.fields.session_country_code),
            "ca"
        );
        if p.has_geo_level1_pref() {
            assert_eq!(
                f.local_state
                    .get_string(p.fields.session_geo_level1.unwrap_or_default()),
                "ca-on"
            );
        }
    }
}

#[test]
fn update_stored_seed_info_fields_after_allow_to_purge_seed_data_from_memory() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);

        let reader = f.reader(&opts(&f, &p));
        reader.set_timer_for_testing(f.timer.clone());

        // Store a validated seed to ensure the seed file has data.
        let seed_data = create_variations_seed();
        let seed_date = now();
        let fetch_time = now();
        reader.store_validated_seed_info(ValidatedSeedInfo {
            seed_data: seed_data.clone(),
            signature: "signature".to_owned(),
            milestone: 2,
            seed_date,
            client_fetch_time: fetch_time,
            session_country_code: "us".to_owned(),
            session_geo_level1: "us-ny".to_owned(),
            ..ValidatedSeedInfo::default()
        });
        f.timer.fire();
        f.flush_file();
        f.run_main();

        // Allow the seed data to be purged from memory.
        reader.allow_to_purge_seed_data_from_memory();
        assert!(reader.stored_seed_data_for_testing().is_none());

        // 1. Verify updating seed date. It is stored in local state only, so it
        // should not schedule a seed file write.
        let new_seed_date = seed_date + days(1);
        reader.set_seed_date(new_seed_date);
        assert!(!f.timer.is_running());

        let after_date = f.read_stored_seed_info();
        assert_eq!(reader.get_seed_info().seed_date, new_seed_date);
        assert_eq!(f.local_state.get_time(p.fields.seed_date), new_seed_date);
        // The seed file still holds the date from the last seed write.
        assert_eq!(
            SeedReaderWriter::proto_time_to_time(after_date.fields.seed_date()),
            seed_date
        );
        // Verify that seed data and signature are preserved and not empty.
        assert_eq!(after_date.data_bytes(), seed_data.as_slice());
        assert_eq!(after_date.fields.signature(), "signature");

        // 2. Verify updating fetch time. It is stored in local state only, so it
        // should not schedule a seed file write.
        let new_fetch_time = fetch_time + days(2);
        reader.set_fetch_time(new_fetch_time);
        assert!(!f.timer.is_running());

        let after_fetch = f.read_stored_seed_info();
        assert_eq!(reader.get_seed_info().client_fetch_time, new_fetch_time);
        assert_eq!(
            f.local_state.get_time(p.fields.client_fetch_time),
            new_fetch_time
        );
        // The seed file still holds the fetch time from the last seed write.
        assert_eq!(
            SeedReaderWriter::proto_time_to_time(after_fetch.fields.client_fetch_time()),
            fetch_time
        );
        assert_eq!(after_fetch.data_bytes(), seed_data.as_slice());

        // 3. Verify setting permanent consistency country and version.
        reader.set_permanent_consistency_country_and_version("ca", "1.2.3");
        f.timer.fire();
        f.flush_file();

        let after_set_perm = f.read_stored_seed_info();
        assert_eq!(reader.get_seed_info().permanent_country_code, "ca");
        assert_eq!(reader.get_seed_info().permanent_country_version, "1.2.3");
        assert_eq!(after_set_perm.fields.permanent_country_code(), "ca");
        assert_eq!(after_set_perm.fields.permanent_version(), "1.2.3");
        assert_eq!(after_set_perm.data_bytes(), seed_data.as_slice());

        // 4. Verify clearing permanent consistency country and version.
        reader.clear_permanent_consistency_country_and_version();
        f.timer.fire();
        f.flush_file();

        let after_clear_perm = f.read_stored_seed_info();
        assert!(reader.get_seed_info().permanent_country_code.is_empty());
        assert!(reader.get_seed_info().permanent_country_version.is_empty());
        assert!(after_clear_perm.fields.permanent_country_code().is_empty());
        assert!(after_clear_perm.fields.permanent_version().is_empty());
        assert_eq!(after_clear_perm.data_bytes(), seed_data.as_slice());
    }
}

#[test]
fn read_seed_file_based_seed() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        // Create and store seed.
        let stored = create_stored_seed_info();
        f.write_file(&Fixture::compress_stored(&stored));

        let suffix = histogram_suffix_for(p.fields);

        // Initialize seed_reader_writer with test thread.
        let reader = f.reader(&opts(&f, &p));

        // Ensure seed data loaded from seed file.
        let (result, stored_seed_data, stored_signature) = startup_read(&reader);
        assert_eq!(result, LoadSeedResult::Success);
        assert_eq!(stored_seed_data, stored.data_bytes());

        assert_eq!(
            f.histograms
                .total(&format!("Variations.SeedFile.DecompressionTime.{suffix}")),
            1
        );
        assert_eq!(stored_signature, stored.fields.signature());
        assert_eq!(
            f.histograms
                .samples(&format!("Variations.SeedFileRead.{suffix}")),
            vec![1]
        );
    }
}

#[test]
fn migrate_seed_file_timestamps() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        // Create and store a seed with timestamps.
        let seed_date = now();
        let fetch_time = seed_date + days(1);
        let mut stored = create_stored_seed_info();
        stored.fields.seed_date = Some(time_to_proto(seed_date));
        stored.fields.client_fetch_time = Some(time_to_proto(fetch_time));
        f.write_file(&Fixture::compress_stored(&stored));
        assert!(f
            .local_state
            .find_preference(p.fields.seed_date)
            .is_some_and(|pref| pref.is_default_value()));

        let reader = f.reader(&opts(&f, &p));

        assert_eq!(f.local_state.get_time(p.fields.seed_date), seed_date);
        assert_eq!(
            f.local_state.get_time(p.fields.client_fetch_time),
            fetch_time
        );
        assert_eq!(reader.get_seed_info().seed_date, seed_date);
        assert_eq!(reader.get_seed_info().client_fetch_time, fetch_time);
    }
}

/// The C++ `TimeToProtoTime()`: microseconds since the Windows epoch, which the
/// crate's origin stands for here.
fn time_to_proto(time: Time) -> i64 {
    time.since_origin().in_micros()
}

#[test]
fn migrate_seed_file_timestamps_keeps_most_recent() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        // Create and store a seed with timestamps.
        let seed_file_seed_date = now();
        let seed_file_fetch_time = seed_file_seed_date + days(1);
        let mut stored = create_stored_seed_info();
        stored.fields.seed_date = Some(time_to_proto(seed_file_seed_date));
        stored.fields.client_fetch_time = Some(time_to_proto(seed_file_fetch_time));
        f.write_file(&Fixture::compress_stored(&stored));

        // Local state holds a more recent seed date, but a staler fetch time.
        let local_state_seed_date = seed_file_seed_date + days(2);
        let local_state_fetch_time = seed_file_fetch_time - days(2);
        f.local_state
            .set_time(p.fields.seed_date, local_state_seed_date);
        f.local_state
            .set_time(p.fields.client_fetch_time, local_state_fetch_time);

        let reader = f.reader(&opts(&f, &p));

        assert_eq!(
            f.local_state.get_time(p.fields.seed_date),
            local_state_seed_date
        );
        assert_eq!(
            f.local_state.get_time(p.fields.client_fetch_time),
            seed_file_fetch_time
        );
        assert_eq!(reader.get_seed_info().seed_date, local_state_seed_date);
        assert_eq!(
            reader.get_seed_info().client_fetch_time,
            seed_file_fetch_time
        );
    }
}

#[test]
fn deferred_read_runs_once_on_first_access() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        let stored = create_stored_seed_info();
        f.write_file(&Fixture::compress_stored(&stored));

        let suffix = histogram_suffix_for(p.fields);
        let reader = f.deferred_reader(&p);

        assert_eq!(
            f.histograms
                .total(&format!("Variations.SeedFileReadResult.{suffix}")),
            0
        );

        let (result, seed_data, _) = startup_read(&reader);
        assert_eq!(result, LoadSeedResult::Success);
        assert_eq!(seed_data, stored.data_bytes());
        let (result, _, _) = startup_read(&reader);
        assert_eq!(result, LoadSeedResult::Success);
        assert_eq!(
            f.histograms
                .total(&format!("Variations.SeedFileReadResult.{suffix}")),
            1
        );
    }
}

#[test]
fn deferred_callbacks_can_destroy_reader() {
    // Both variants of the C++ test: with `clear_before_reply`, the reader is
    // cleared first, and its first callback destroys the reader while
    // `ClearAllSeedInfo()` runs the queued callbacks.
    for p in group_params() {
        for clear_before_reply in [false, true] {
            let f = Fixture::with_group(p.group);
            assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
            write_seed_with_countries(&f);
            let reader = Rc::new(RefCell::new(Some(f.deferred_reader(&p))));
            reader
                .borrow()
                .as_ref()
                .expect("the reader exists")
                .allow_to_purge_seed_data_from_memory();
            let destroyed = Slot::<()>::default();
            let later_callback_called = Rc::new(RefCell::new(false));

            {
                let holder = reader.clone();
                let destroyed_setter = destroyed.setter();
                let first: ReadSeedDataCallback = Box::new(move |_| {
                    // Destroys the reader from its own callback.
                    let dropped = holder.borrow_mut().take();
                    drop(dropped);
                    destroyed_setter(());
                });
                reader
                    .borrow()
                    .as_ref()
                    .expect("the reader exists")
                    .read_seed_data(first);
            }
            {
                let later = later_callback_called.clone();
                let second: ReadSeedDataCallback = Box::new(move |_| {
                    *later.borrow_mut() = true;
                });
                reader
                    .borrow()
                    .as_ref()
                    .expect("the reader exists")
                    .read_seed_data(second);
            }
            if clear_before_reply {
                SeedReaderWriter::clear_all_seed_info_while_handle_may_drop(&reader);
                assert!(destroyed.is_ready());
            }
            f.settle();
            assert!(destroyed.is_ready());
            assert!(!*later_callback_called.borrow());
            f.flush_file();
        }
    }
}

/// The seed data of `WriteSeedWithCountries()`, which is `CreateVariationsSeed()`.
fn create_variations_seed_with_countries_data() -> Vec<u8> {
    create_variations_seed()
}

/// `WriteSeedWithCountries()`: writes the seed file with the countries, and
/// returns what it holds.
fn write_seed_with_countries(f: &Fixture) -> StoredSeedFileInfo {
    let mut info = create_stored_seed_info();
    info.fields.permanent_country_code = Some("ca".to_owned());
    info.fields.permanent_version = Some("123.0".to_owned());
    f.write_file(&Fixture::compress_stored(&info));
    info
}

#[test]
fn deferred_raw_store_preserves_file_parse_error() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        let reader = f.deferred_reader(&p);
        let compressed =
            SeedReaderWriter::compress_for_seed_file_for_testing(&FakeCodec, b"invalid proto")
                .expect("the fake codec compresses");
        reader.store_raw_seed_for_testing(
            String::from_utf8(compressed).expect("the fake frame is text"),
        );
        f.flush_file();
        let read = read_seed_data_sync(&f, &reader);
        assert_eq!(read.result, LoadSeedResult::SeedInfoParseToProtoError);
    }
}

#[test]
fn deferred_read_callbacks_observe_earlier_mutations() {
    for p in group_params() {
        for clear_seed in [false, true] {
            let f = Fixture::with_group(p.group);
            assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
            let old_seed_info = write_seed_with_countries(&f);
            let reader = Rc::new(f.deferred_reader(&p));
            reader.allow_to_purge_seed_data_from_memory();

            let read_slot = Slot::<ReadSeedDataResult>::default();
            let debug_slot = Slot::<StoredSeedFileInfo>::default();
            {
                let handle = reader.clone();
                let first: ReadSeedDataCallback = Box::new(move |result| {
                    assert_eq!(result.seed_data, old_seed_info.data_bytes());
                    if clear_seed {
                        handle.clear_seed_info();
                    } else {
                        handle.store_validated_seed_info(validated(
                            b"replacement".to_vec(),
                            "new signature",
                        ));
                    }
                });
                reader.read_seed_data(first);
            }
            reader.read_seed_data(read_slot.setter());
            reader.get_stored_seed_info_for_debugging(debug_slot.setter());
            f.settle();
            let read = read_slot.get();
            let debug = debug_slot.get();
            let expected: &[u8] = if clear_seed { b"" } else { b"replacement" };
            assert_eq!(read.seed_data, expected);
            assert_eq!(
                read.signature,
                if clear_seed { "" } else { "new signature" }
            );
            assert_eq!(debug.data_bytes(), expected);
            assert_eq!(
                reader.stored_seed_data_for_testing().unwrap_or_default(),
                expected
            );
            drop(reader);
            f.flush_file();
        }
    }
}

#[test]
fn pending_file_read_observes_store_or_clear() {
    for p in group_params() {
        for read_fails in [false, true] {
            for clear_seed in [false, true] {
                let f = Fixture::with_group(p.group);
                assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
                write_seed_with_countries(&f);
                let file_runner = TaskQueue::default();
                let reader = f.reader(&ReaderOptions {
                    file_queue: Some(file_runner.clone()),
                    ..deferred_opts(&f, &p)
                });
                reader.set_timer_for_testing(f.timer.clone());
                reader.ensure_seed_file_read_sync();
                reader.allow_to_purge_seed_data_from_memory();
                assert!(reader.stored_seed_data_for_testing().is_none());
                if read_fails {
                    fs::remove_file(f.seed_file_path()).expect("the seed file is deleted");
                }

                let read = Slot::<ReadSeedDataResult>::default();
                reader.read_seed_data(read.setter());
                let debug = Slot::<StoredSeedFileInfo>::default();
                reader.get_stored_seed_info_for_debugging(debug.setter());
                // Finish the disk read, leaving its reply pending on the owning sequence.
                file_runner.run_until_idle();
                assert!(!read.is_ready());
                assert!(!debug.is_ready());
                if clear_seed {
                    reader.clear_all_seed_info();
                } else {
                    assert_eq!(
                        reader.store_validated_seed_info(ValidatedSeedInfo {
                            seed_data: b"replacement".to_vec(),
                            signature: "new signature".to_owned(),
                            milestone: 100,
                            session_country_code: "fr".to_owned(),
                            permanent_country_code: "gb".to_owned(),
                            ..ValidatedSeedInfo::default()
                        }),
                        StoreSeedResult::Success
                    );
                }

                f.settle();
                let result = read.get();
                assert_eq!(
                    result.result,
                    if clear_seed {
                        LoadSeedResult::Empty
                    } else {
                        LoadSeedResult::Success
                    }
                );
                let expected: &[u8] = if clear_seed { b"" } else { b"replacement" };
                assert_eq!(result.seed_data, expected);
                assert_eq!(
                    result.signature,
                    if clear_seed { "" } else { "new signature" }
                );
                let debug = debug.get();
                assert_eq!(debug.data_bytes(), result.seed_data.as_slice());
                assert_eq!(debug.fields.signature(), result.signature);
                assert_eq!(debug.fields.milestone(), if clear_seed { 0 } else { 100 });
                assert_eq!(
                    debug.fields.session_country_code(),
                    if clear_seed { "" } else { "fr" }
                );
                assert_eq!(
                    debug.fields.permanent_country_code(),
                    if clear_seed { "" } else { "gb" }
                );
                drop(reader);
                file_runner.run_until_idle();
            }
        }
    }
}

#[test]
fn deferred_reads_share_non_blocking_initialization() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        let stored = write_seed_with_countries(&f);
        let file_runner = TaskQueue::default();
        let reader = Rc::new(f.reader(&ReaderOptions {
            file_queue: Some(file_runner.clone()),
            ..deferred_opts(&f, &p)
        }));
        let debug = Slot::<StoredSeedFileInfo>::default();
        let read = Slot::<ReadSeedDataResult>::default();
        {
            let handle = reader.clone();
            let debug_setter = debug.setter();
            reader.get_stored_seed_info_for_debugging(Box::new(move |result| {
                // Enabling purge in the first callback must not discard the payload
                // before the remaining initialization callbacks have read it.
                handle.allow_to_purge_seed_data_from_memory();
                assert_eq!(
                    handle.stored_seed_data_for_testing().unwrap_or_default(),
                    create_variations_seed_with_countries_data()
                );
                debug_setter(result);
            }));
        }
        {
            let handle = reader.clone();
            let read_setter = read.setter();
            reader.read_seed_data(Box::new(move |result| {
                assert_eq!(
                    handle.stored_seed_data_for_testing().unwrap_or_default(),
                    create_variations_seed_with_countries_data()
                );
                read_setter(result);
            }));
        }
        // Both APIs must return before the shared file task is allowed to run.
        assert!(!debug.is_ready());
        assert!(!read.is_ready());
        assert_eq!(file_runner.pending_count(), 1);
        file_runner.run_until_idle();
        f.run_main();
        assert!(debug.is_ready());
        assert!(read.is_ready());
        assert_eq!(file_runner.pending_count(), 0);
        let read = read.get();
        let debug = debug.get();
        assert_eq!(read.result, LoadSeedResult::Success);
        assert_eq!(read.seed_data, stored.data_bytes());
        assert_eq!(read.signature, stored.fields.signature());
        assert_eq!(debug.data_bytes(), stored.data_bytes());
        assert_eq!(debug.fields.signature(), stored.fields.signature());
        assert_eq!(debug.fields.milestone(), stored.fields.milestone());
        assert_eq!(
            debug.fields.session_country_code(),
            stored.fields.session_country_code()
        );
        assert_eq!(
            debug.fields.permanent_country_code(),
            stored.fields.permanent_country_code()
        );
        assert_eq!(
            debug.fields.permanent_version(),
            stored.fields.permanent_version()
        );
        assert_eq!(debug.fields.seed_date(), stored.fields.seed_date());
        assert!(reader.stored_seed_data_for_testing().is_none());
        assert_eq!(
            f.histograms.total(&format!(
                "Variations.SeedFileReadResult.{}",
                histogram_suffix_for(p.fields)
            )),
            1
        );
    }
}

#[test]
fn deferred_read_callback_migrates_seed_file_timestamps() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        let seed_date = now();
        let fetch_time = seed_date + days(1);
        let mut stored = create_stored_seed_info();
        stored.fields.seed_date = Some(time_to_proto(seed_date));
        stored.fields.client_fetch_time = Some(time_to_proto(fetch_time));
        f.write_file(&Fixture::compress_stored(&stored));
        f.local_state
            .set_time(p.fields.seed_date, seed_date - days(1));
        f.local_state
            .set_time(p.fields.client_fetch_time, fetch_time + days(1));
        let reader = f.deferred_reader(&p);
        let read = read_seed_data_sync(&f, &reader);
        assert_eq!(read.result, LoadSeedResult::Success);
        assert_eq!(reader.get_seed_info().seed_date, seed_date);
        assert_eq!(
            reader.get_seed_info().client_fetch_time,
            fetch_time + days(1)
        );
    }
}

#[test]
fn deferred_read_fallback_uses_current_local_state_metadata() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        let seed_data = create_variations_seed();
        let fallback = base64(&gzip(&seed_data));
        f.local_state.set_string(p.fields.seed, &fallback);
        f.local_state
            .set_string(p.fields.signature, "old signature");
        f.local_state.set_integer(p.fields.milestone, 1);
        let file_runner = TaskQueue::default();
        let reader = f.reader(&ReaderOptions {
            file_queue: Some(file_runner.clone()),
            ..deferred_opts(&f, &p)
        });
        let read = Slot::<ReadSeedDataResult>::default();
        reader.read_seed_data(read.setter());
        assert!(!read.is_ready());
        f.local_state
            .set_string(p.fields.signature, "new signature");
        f.local_state.set_integer(p.fields.milestone, 2);
        file_runner.run_until_idle();
        f.run_main();
        let read = read.get();
        assert_eq!(read.result, LoadSeedResult::Success);
        assert_eq!(read.seed_data, seed_data);
        assert_eq!(read.signature, "new signature");
        assert_eq!(reader.get_seed_info().milestone, 2);
        assert_eq!(f.local_state.get_string(p.fields.seed), fallback);
        reader.commit_pending_write();
        file_runner.run_until_idle();
        f.run_main();
        assert!(f.local_state.get_string(p.fields.seed).is_empty());
        let written = f.read_stored_seed_info();
        assert_eq!(written.data_bytes(), seed_data.as_slice());
        assert_eq!(written.fields.signature(), "new signature");
        assert_eq!(written.fields.milestone(), 2);
    }
}

#[test]
fn deferred_store_preserves_omitted_countries() {
    for p in group_params() {
        for replace_country in [false, true] {
            let f = Fixture::with_group(p.group);
            assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
            let old_seed = write_seed_with_countries(&f);
            let reader = f.deferred_reader(&p);
            reader.set_timer_for_testing(f.timer.clone());
            reader.allow_to_purge_seed_data_from_memory();
            reader.ensure_seed_file_read_sync();
            assert_eq!(
                reader.store_validated_seed_info(ValidatedSeedInfo {
                    seed_data: b"replacement".to_vec(),
                    signature: "new signature".to_owned(),
                    milestone: 100,
                    session_country_code: if replace_country { "fr" } else { "" }.to_owned(),
                    permanent_country_code: if replace_country { "gb" } else { "" }.to_owned(),
                    ..ValidatedSeedInfo::default()
                }),
                StoreSeedResult::Success
            );
            assert_eq!(
                reader.stored_seed_data_for_testing().unwrap_or_default(),
                b"replacement"
            );
            assert_eq!(reader.get_seed_info().signature, "new signature");
            f.timer.fire();
            f.flush_file();
            let written = f.read_stored_seed_info();
            assert_eq!(written.data_bytes(), b"replacement");
            assert_eq!(written.fields.milestone(), 100);
            assert_eq!(
                written.fields.session_country_code(),
                if replace_country { "fr" } else { "us" }
            );
            assert_eq!(
                written.fields.session_geo_level1(),
                if replace_country { "" } else { "us-ny" }
            );
            assert_eq!(
                written.fields.permanent_country_code(),
                if replace_country { "gb" } else { "ca" }
            );
            assert_eq!(written.fields.permanent_version(), "123.0");
            assert_eq!(written.fields.seed_date(), old_seed.fields.seed_date());
        }
    }
}

#[test]
fn deferred_clear_preserves_countries_after_initialization() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        write_seed_with_countries(&f);
        let reader = f.deferred_reader(&p);
        reader.set_timer_for_testing(f.timer.clone());
        reader.allow_to_purge_seed_data_from_memory();
        reader.ensure_seed_file_read_sync();
        reader.clear_seed_info();
        assert!(reader.get_seed_info().seed_date.is_null());
        assert!(reader.get_seed_info().client_fetch_time.is_null());
        f.timer.fire();
        f.flush_file();
        let written = f.read_stored_seed_info();
        assert!(written.data_bytes().is_empty());
        assert!(written.fields.signature().is_empty());
        assert_eq!(written.fields.milestone(), 0);
        assert_eq!(written.fields.session_country_code(), "us");
        assert_eq!(written.fields.session_geo_level1(), "us-ny");
        assert_eq!(written.fields.permanent_country_code(), "ca");
        assert_eq!(written.fields.permanent_version(), "123.0");
        assert_eq!(
            f.histograms.total(&format!(
                "Variations.SeedFileReadResult.{}",
                histogram_suffix_for(p.fields)
            )),
            1
        );
    }
}

#[test]
fn deferred_clear_all_skips_read_and_persists_empty_state() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        write_seed_with_countries(&f);
        f.local_state.set_string(p.fields.seed, "old fallback");
        f.local_state
            .set_string(p.fields.signature, "old signature");
        f.local_state.set_integer(p.fields.milestone, 123);
        f.local_state.set_time(p.fields.seed_date, now());
        f.local_state.set_time(p.fields.client_fetch_time, now());
        let reader = f.deferred_reader(&p);
        reader.set_timer_for_testing(f.timer.clone());
        reader.clear_all_seed_info();
        assert!(reader
            .stored_seed_data_for_testing()
            .unwrap_or_default()
            .is_empty());
        assert!(reader.get_seed_info().session_country_code.is_empty());
        assert!(reader.get_seed_info().permanent_country_code.is_empty());
        assert!(reader.get_seed_info().seed_date.is_null());
        assert!(reader.get_seed_info().client_fetch_time.is_null());
        assert!(f.local_state.get_string(p.fields.seed).is_empty());
        f.timer.fire();
        f.flush_file();
        let written = f.read_stored_seed_info();
        assert!(written.has_data());
        assert!(written.data_bytes().is_empty());
        assert!(!written.fields.has_signature());
        assert!(!written.fields.has_milestone());
        assert!(!written.fields.has_session_country_code());
        assert!(!written.fields.has_session_geo_level1());
        assert!(!written.fields.has_permanent_country_code());
        assert!(!written.fields.has_permanent_version());
        assert_eq!(
            f.histograms.total(&format!(
                "Variations.SeedFileReadResult.{}",
                histogram_suffix_for(p.fields)
            )),
            0
        );
        drop(reader);
        let reloaded = f.deferred_reader(&p);
        let (result, _, _) = startup_read(&reloaded);
        assert_eq!(result, LoadSeedResult::Empty);
        assert!(reloaded.get_seed_info().permanent_country_code.is_empty());
    }
}

#[test]
fn clear_all_skips_pending_read_without_restoring_old_seed() {
    for p in group_params() {
        for read_completed in [false, true] {
            let f = Fixture::with_group(p.group);
            assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
            write_seed_with_countries(&f);
            let file_runner = TaskQueue::default();
            let reader = Rc::new(f.reader(&ReaderOptions {
                file_queue: Some(file_runner.clone()),
                ..deferred_opts(&f, &p)
            }));
            reader.set_timer_for_testing(f.timer.clone());
            reader.allow_to_purge_seed_data_from_memory();

            let read_future = Slot::<ReadSeedDataResult>::default();
            let callback_order: Log = Rc::new(RefCell::new(Vec::new()));
            {
                let order = callback_order.clone();
                let setter = read_future.setter();
                reader.read_seed_data(Box::new(move |result| {
                    order.borrow_mut().push(1);
                    setter(result);
                }));
            }
            {
                let order = callback_order.clone();
                reader.read_seed_data(Box::new(move |result| {
                    assert_eq!(result.result, LoadSeedResult::Empty);
                    order.borrow_mut().push(2);
                }));
            }
            if read_completed {
                file_runner.run_until_idle();
            }
            assert!(!read_future.is_ready());
            reader.clear_all_seed_info();
            assert!(read_future.is_ready());
            assert_eq!(*callback_order.borrow(), vec![1, 2]);

            {
                let order = callback_order.clone();
                reader.read_seed_data(Box::new(move |result| {
                    assert_eq!(result.result, LoadSeedResult::Empty);
                    order.borrow_mut().push(3);
                }));
            }
            assert_eq!(*callback_order.borrow(), vec![1, 2, 3]);
            file_runner.run_until_idle();
            f.run_main();
            assert_eq!(*callback_order.borrow(), vec![1, 2, 3]);
            let result = read_future.get();
            assert!(result.seed_data.is_empty());
            assert!(result.signature.is_empty());
            assert!(reader.get_seed_info().session_country_code.is_empty());
            f.timer.fire();
            file_runner.run_until_idle();
            assert!(f.read_stored_seed_info().data_bytes().is_empty());
            assert!(f
                .read_stored_seed_info()
                .fields
                .permanent_country_code()
                .is_empty());
            drop(reader);
            file_runner.run_until_idle();
        }
    }
}

/// `ReadEmptySeedFile`: clients in SeedFiles group do not crash if reading an
/// empty seed file.
#[test]
fn read_empty_seed_file() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        // Create and store seed info.
        f.write_file(&Fixture::compress_stored(&StoredSeedFileInfo::default()));
        f.local_state.set_string(p.fields.seed, "unused seed");

        let suffix = histogram_suffix_for(p.fields);

        // Initialize seed_reader_writer with test thread.
        let reader = f.reader(&opts(&f, &p));

        assert_eq!(
            f.histograms
                .samples(&format!("Variations.SeedFileRead.{suffix}")),
            vec![1]
        );

        // Ensure seed data loaded from seed file.
        let (read_seed_result, _, _) = startup_read(&reader);
        assert_eq!(read_seed_result, LoadSeedResult::Empty);
    }
}

/// `FallbackToLocalState`: clients in SeedFiles group read seeds from local state
/// prefs if no seed file found.
#[test]
fn fallback_to_local_state() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        // Create and store seed.
        let compressed_seed = gzip(&create_variations_seed());
        f.local_state
            .set_string(p.fields.seed, &base64(&compressed_seed));

        assert!(!f.seed_file_path().exists());

        let suffix = histogram_suffix_for(p.fields);

        // Initialize seed_reader_writer with test thread.
        let reader = f.reader(&opts(&f, &p));

        // Ensure read failed due to seed file not existing.
        assert_eq!(
            f.histograms
                .samples(&format!("Variations.SeedFileRead.{suffix}")),
            vec![0]
        );

        // Ensure seed data from local state prefs is loaded and decoded.
        let (read_result, stored_seed_data, _) = startup_read(&reader);
        assert_eq!(read_result, LoadSeedResult::Success);
        assert_eq!(stored_seed_data, create_variations_seed());
    }
}

/// `FallbackToLocalStateWithSentinel`: the sentinel is read from local state.
#[test]
fn fallback_to_local_state_with_sentinel() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        // Create and store seed.
        f.local_state
            .set_string(p.fields.seed, IDENTICAL_TO_SAFE_SEED_SENTINEL);

        assert!(!f.seed_file_path().exists());

        let suffix = histogram_suffix_for(p.fields);

        // Initialize seed_reader_writer with test thread.
        let reader = f.reader(&opts(&f, &p));

        // Ensure read failed due to seed file not existing.
        assert_eq!(
            f.histograms
                .samples(&format!("Variations.SeedFileRead.{suffix}")),
            vec![0]
        );

        // Ensure seed data from local state prefs is loaded and decoded.
        let (read_result, stored_seed_data, _) = startup_read(&reader);
        assert_eq!(read_result, LoadSeedResult::Success);
        assert_eq!(stored_seed_data, IDENTICAL_TO_SAFE_SEED_SENTINEL.as_bytes());
    }
}

#[test]
fn deferred_missing_seed_file_skips_empty_migration_write() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        let mut corrupt_gzip = gzip(&create_variations_seed());
        corrupt_gzip[5] ^= 0xFF;
        corrupt_gzip[10] ^= 0xFF;
        let encoded_seeds = [
            String::new(),
            "invalid base64".to_owned(),
            base64(&corrupt_gzip),
        ];
        for encoded_seed in encoded_seeds {
            f.local_state.set_string(p.fields.seed, &encoded_seed);
            let reader = f.deferred_reader(&p);
            reader.set_timer_for_testing(f.timer.clone());
            let read = read_seed_data_sync(&f, &reader);
            assert_eq!(read.result, LoadSeedResult::Empty);
            assert!(!f.timer.is_running());
            f.flush_file();
            assert!(!f.seed_file_path().exists());
            assert!(reader.is_empty());
            assert!(f.local_state.get_string(p.fields.seed).is_empty());
        }
    }
}

#[test]
fn read_missing_seed_file_empty_local_state() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        // Create and store seed.
        f.local_state.clear_pref(p.fields.seed);

        let suffix = histogram_suffix_for(p.fields);

        // Initialize seed_reader_writer with test thread.
        let reader = f.reader(&opts(&f, &p));
        f.flush_file();

        // Ensure read failed due to seed file not existing and no empty seed file was
        // written.
        assert_eq!(
            f.histograms
                .samples(&format!("Variations.SeedFileRead.{suffix}")),
            vec![0]
        );
        assert!(!f.seed_file_path().exists());
        assert!(reader.is_empty());
        assert!(f.local_state.get_string(p.fields.seed).is_empty());

        // Ensure seed data from local state prefs is loaded and decoded.
        let (read_result, _, _) = startup_read(&reader);
        assert_eq!(read_result, LoadSeedResult::Empty);
    }
}

#[test]
fn read_missing_seed_file_empty_corrupt_gzip() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        // Create and store seed.
        let mut compressed_seed = gzip(&create_variations_seed());
        compressed_seed[5] ^= 0xFF;
        compressed_seed[10] ^= 0xFF;
        f.local_state
            .set_string(p.fields.seed, &base64(&compressed_seed));

        let suffix = histogram_suffix_for(p.fields);

        // Initialize seed_reader_writer with test thread.
        let reader = f.reader(&opts(&f, &p));
        f.flush_file();

        // Ensure read failed due to seed file not existing, the corrupt Local State
        // seed pref was cleared, and no empty seed file was written.
        assert_eq!(
            f.histograms
                .samples(&format!("Variations.SeedFileRead.{suffix}")),
            vec![0]
        );
        assert!(!f.seed_file_path().exists());
        assert!(reader.is_empty());
        assert!(f.local_state.get_string(p.fields.seed).is_empty());

        // Ensure seed data from local state prefs is loaded and decoded.
        let (read_result, _, _) = startup_read(&reader);
        assert_eq!(read_result, LoadSeedResult::Empty);
    }
}

#[test]
fn read_missing_seed_file_empty_invalid_base64() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        // Create and store seed.
        f.local_state.set_string(p.fields.seed, "invalid base64");

        let suffix = histogram_suffix_for(p.fields);

        // Initialize seed_reader_writer with test thread.
        let reader = f.reader(&opts(&f, &p));
        f.flush_file();

        // Ensure read failed due to seed file not existing, the corrupt Local State
        // seed pref was cleared, and no empty seed file was written.
        assert_eq!(
            f.histograms
                .samples(&format!("Variations.SeedFileRead.{suffix}")),
            vec![0]
        );
        assert!(!f.seed_file_path().exists());
        assert!(reader.is_empty());
        assert!(f.local_state.get_string(p.fields.seed).is_empty());

        // Ensure seed data from local state prefs is loaded and decoded.
        let (read_result, _, _) = startup_read(&reader);
        assert_eq!(read_result, LoadSeedResult::Empty);
    }
}

#[test]
fn read_seed_data() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);

        let reader = f.reader(&opts(&f, &p));
        reader.set_timer_for_testing(f.timer.clone());

        // Create and store seed.
        let seed_data = create_variations_seed();
        let signature = "completely valid signature";
        reader.store_validated_seed_info(validated(seed_data.clone(), signature));

        let (result, read_seed, base64_signature) = startup_read(&reader);
        assert_eq!(result, LoadSeedResult::Success);
        assert_eq!(read_seed, seed_data);
        assert_eq!(base64_signature, signature);
    }
}

#[test]
fn read_seed_data_corrupt_gzip() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);

        // Create and store a corrupt seed. When load on startup, it should fail and
        // keep the seed data in memory empty.
        let mut compressed_seed_info = compressed_stored_seed_info();
        compressed_seed_info[5] ^= 0xFF;
        compressed_seed_info[10] ^= 0xFF;
        f.write_file(&compressed_seed_info);

        let reader = f.reader(&opts(&f, &p));
        reader.set_timer_for_testing(f.timer.clone());

        let (result, _, _) = startup_read(&reader);
        assert_eq!(result, LoadSeedResult::Empty);
    }
}

#[test]
fn read_seed_data_exceeds_size_limit() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);

        // Create and store a "too large" seed. When load on startup, it should fail
        // and keep the seed data in memory empty.
        let compressed_seed_info = SeedReaderWriter::compress_for_seed_file_for_testing(
            &FakeCodec,
            &create_too_large_data(),
        )
        .expect("the fake codec compresses");
        f.write_file(&compressed_seed_info);

        let suffix = histogram_suffix_for(p.fields);

        let reader = f.reader(&opts(&f, &p));
        reader.set_timer_for_testing(f.timer.clone());

        assert_eq!(
            f.histograms
                .samples(&format!("Variations.SeedFileReadResult.{suffix}")),
            vec![LoadSeedResult::ExceedsUncompressedSizeLimit as i64]
        );

        let (result, _, _) = startup_read(&reader);
        assert_eq!(result, LoadSeedResult::Empty);
    }
}

#[test]
fn read_seed_data_limit_size_seed() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);

        // Create and store a "correct size seed". When load on startup, it shouldn't
        // fail because of incorrect size.
        let compressed_seed_info = SeedReaderWriter::compress_for_seed_file_for_testing(
            &FakeCodec,
            &create_valid_size_data(),
        )
        .expect("the fake codec compresses");
        f.write_file(&compressed_seed_info);

        let suffix = histogram_suffix_for(p.fields);

        let reader = f.reader(&opts(&f, &p));
        reader.set_timer_for_testing(f.timer.clone());

        assert_eq!(
            f.histograms.count(
                &format!("Variations.SeedFileReadResult.{suffix}"),
                LoadSeedResult::ExceedsUncompressedSizeLimit as i64
            ),
            0
        );

        let (result, _, _) = startup_read(&reader);
        // Because the data is invalid, the seed data should be empty.
        assert_eq!(result, LoadSeedResult::Empty);
    }
}

#[test]
fn read_seed_data_callback() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);

        let reader = f.reader(&opts(&f, &p));
        reader.set_timer_for_testing(f.timer.clone());

        // Create and store seed.
        let seed_data = create_variations_seed();
        let signature = "completely valid signature";
        reader.store_validated_seed_info(validated(seed_data.clone(), signature));

        // Read seed data and verify result.
        let result = read_seed_data_sync(&f, &reader);
        assert_eq!(result.result, LoadSeedResult::Success);
        assert_eq!(result.seed_data, seed_data);
        assert_eq!(result.signature, signature);
    }
}

#[test]
fn read_seed_data_callback_corrupt_gzip() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);

        // Create and store a seed. The seed loaded on startup should be valid for the
        // test to be meaningful, otherwise an empty seed will be stored in memory and
        // never be purged.
        let mut compressed_seed_info = compressed_stored_seed_info();
        f.write_file(&compressed_seed_info);

        // Initialize seed_reader_writer with test thread and timer.
        let reader = f.reader(&opts(&f, &p));
        reader.set_timer_for_testing(f.timer.clone());

        // Allow the seed data to be purged from memory to simulate the case where the
        // seed data is read from the file.
        f.flush_file();
        reader.allow_to_purge_seed_data_from_memory();
        f.run_main();
        assert!(reader.stored_seed_data_for_testing().is_none());

        // Simulate a corrupt gzip file by toggling bits in the compressed seed info.
        // This can happen when storing a new seed to the file after a fetch.
        compressed_seed_info[5] ^= 0xFF;
        compressed_seed_info[10] ^= 0xFF;
        f.write_file(&compressed_seed_info);

        // Read seed data and verify result.
        let result = read_seed_data_sync(&f, &reader);
        assert_eq!(result.result, LoadSeedResult::CorruptZstd);
    }
}

#[test]
fn read_seed_data_callback_exceeds_size_limit() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);

        // Create and store a seed. The seed loaded on startup should be valid for the
        // test to be meaningful, otherwise an empty seed will be stored in memory and
        // never be purged.
        f.write_file(&compressed_stored_seed_info());

        let reader = f.reader(&opts(&f, &p));
        reader.set_timer_for_testing(f.timer.clone());

        // Simulate a "too large" seed by writing a very large seed to the file.
        let corrupt_compressed_seed_info = SeedReaderWriter::compress_for_seed_file_for_testing(
            &FakeCodec,
            &create_too_large_data(),
        )
        .expect("the fake codec compresses");
        f.write_file(&corrupt_compressed_seed_info);

        // Allow the seed data to be purged from memory to simulate the case where the
        // seed data is read from the file.
        f.flush_file();
        f.run_main();
        reader.allow_to_purge_seed_data_from_memory();
        assert!(reader.stored_seed_data_for_testing().is_none());

        // Read seed data and verify result.
        let result = read_seed_data_sync(&f, &reader);
        assert_eq!(result.result, LoadSeedResult::ExceedsUncompressedSizeLimit);
    }
}

#[test]
fn read_seed_data_callback_limit_size_seed() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);

        // Create and store a seed. The seed loaded on startup should be valid for the
        // test to be meaningful, otherwise an empty seed will be stored in memory and
        // never be purged.
        f.write_file(&compressed_stored_seed_info());

        let reader = f.reader(&opts(&f, &p));
        reader.set_timer_for_testing(f.timer.clone());

        // Simulate a "too large" seed by writing a very large seed to the file.
        let corrupt_compressed_seed_info = SeedReaderWriter::compress_for_seed_file_for_testing(
            &FakeCodec,
            &create_valid_size_data(),
        )
        .expect("the fake codec compresses");
        f.write_file(&corrupt_compressed_seed_info);

        // Allow the seed data to be purged from memory to simulate the case where the
        // seed data is read from the file.
        f.flush_file();
        f.run_main();
        reader.allow_to_purge_seed_data_from_memory();
        assert!(reader.stored_seed_data_for_testing().is_none());

        // Read seed data and verify result.
        let result = read_seed_data_sync(&f, &reader);
        // Because the seed is invalid, the load result should not be success.
        assert_ne!(result.result, LoadSeedResult::Success);
    }
}

#[test]
fn commit_pending_write() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        // Initialize seed_reader_writer with test thread and timer.
        let reader = f.reader(&opts(&f, &p));
        reader.set_timer_for_testing(f.timer.clone());

        // Calling CommitPendingWrite() when there is no pending write should be safe.
        reader.commit_pending_write();

        let seed_data = create_variations_seed();
        let signature = "seed signature";

        // Store a seed. This should schedule a write with a delay.
        assert_eq!(
            reader.store_validated_seed_info(validated(seed_data.clone(), signature)),
            StoreSeedResult::Success
        );

        // Verify that the write is scheduled (timer is running) and file doesn't
        // exist yet.
        assert!(f.timer.is_running());
        assert!(!f.seed_file_path().exists());

        // Call CommitPendingWrite() to write immediately.
        reader.commit_pending_write();

        // Verify that the timer is no longer running (cancelled).
        assert!(!f.timer.is_running());

        // Wait for the background write to complete.
        f.flush_file();

        // Verify that the file was written.
        assert!(f.seed_file_path().exists());

        // Verify by reading it back via SeedReaderWriter.
        let read = read_seed_data_sync(&f, &reader);
        assert_eq!(read.result, LoadSeedResult::Success);
        assert_eq!(read.seed_data, seed_data);
        assert_eq!(read.signature, signature);
    }
}

#[test]
fn read_seed_data_after_allow_to_purge_seed_data_from_memory() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        // Initialize seed_reader_writer with test thread and timer.
        let reader = f.reader(&opts(&f, &p));
        reader.set_timer_for_testing(f.timer.clone());

        let seed_data = create_variations_seed();
        let signature = "seed signature";

        // Store a seed
        assert_eq!(
            reader.store_validated_seed_info(validated(seed_data.clone(), signature)),
            StoreSeedResult::Success
        );

        // Fire the timer to write the seed data to disk.
        f.timer.fire();
        f.flush_file();
        f.run_main();
        assert!(reader.stored_seed_data_for_testing().is_some());

        {
            let read = read_seed_data_sync(&f, &reader);
            assert_eq!(read.result, LoadSeedResult::Success);
            assert_eq!(read.seed_data, seed_data);
            assert_eq!(read.signature, signature);
            assert_eq!(
                reader.stored_seed_data_for_testing().unwrap_or_default(),
                seed_data
            );
        }

        // Remove the seed data from memory.
        reader.allow_to_purge_seed_data_from_memory();
        assert!(reader.stored_seed_data_for_testing().is_none());

        {
            // Read the seed data.
            let read = read_seed_data_sync(&f, &reader);
            assert_eq!(read.result, LoadSeedResult::Success);
            assert_eq!(read.seed_data, seed_data);
            assert_eq!(read.signature, signature);
            assert!(reader.stored_seed_data_for_testing().is_none());
        }
    }
}

#[test]
fn write_seed_data_after_allow_to_purge_seed_data_from_memory() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        // Initialize seed_reader_writer with test thread and timer.
        let reader = f.reader(&opts(&f, &p));
        reader.set_timer_for_testing(f.timer.clone());

        // Remove the seed data from memory.
        reader.allow_to_purge_seed_data_from_memory();

        // Store a seed.
        let seed_data = create_variations_seed();
        let signature = "seed signature";
        let result = reader.store_validated_seed_info(validated(seed_data.clone(), signature));
        assert_eq!(result, StoreSeedResult::Success);
        f.timer.fire();
        f.flush_file();
        f.run_main();
        assert!(reader.stored_seed_data_for_testing().is_none());

        let read = read_seed_data_sync(&f, &reader);
        assert_eq!(read.result, LoadSeedResult::Success);
        assert_eq!(read.seed_data, seed_data);
        assert_eq!(read.signature, signature);
        assert!(reader.stored_seed_data_for_testing().is_none());
    }
}

#[test]
fn empty_seed_is_kept_in_memory_after_allow_to_purge_seed_data_from_memory() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        // Initialize seed_reader_writer with test thread and timer.
        let reader = f.reader(&opts(&f, &p));
        reader.set_timer_for_testing(f.timer.clone());
        reader.allow_to_purge_seed_data_from_memory();

        // Store a seed.
        let signature = "seed signature";
        let result = reader.store_validated_seed_info(validated(Vec::new(), signature));
        assert_eq!(result, StoreSeedResult::Success);
        f.timer.fire();
        f.flush_file();
        f.run_main();
        assert_eq!(reader.stored_seed_data_for_testing(), Some(Vec::new()));
    }
}

#[test]
fn sentinel_is_kept_in_memory_after_allow_to_purge_seed_data_from_memory() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        // Initialize seed_reader_writer with test thread and timer.
        let reader = f.reader(&opts(&f, &p));
        reader.set_timer_for_testing(f.timer.clone());
        reader.allow_to_purge_seed_data_from_memory();

        // Store a seed.
        let signature = "seed signature";
        let result = reader.store_validated_seed_info(validated(
            IDENTICAL_TO_SAFE_SEED_SENTINEL.as_bytes().to_vec(),
            signature,
        ));
        assert_eq!(result, StoreSeedResult::Success);
        f.timer.fire();
        f.flush_file();
        f.run_main();
        assert_eq!(
            reader.stored_seed_data_for_testing(),
            Some(IDENTICAL_TO_SAFE_SEED_SENTINEL.as_bytes().to_vec())
        );
    }
}

#[test]
fn do_not_purge_seed_data_while_background_write_in_flight() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        let compressed_seed = gzip(&create_variations_seed());
        f.local_state
            .set_string(p.fields.seed, &base64(&compressed_seed));

        // The immediate migration write stays queued on the file queue, which
        // does not run until the test flushes it. The C++ test blocks the thread.
        let reader = f.reader(&opts(&f, &p));

        // Calling `AllowToPurgeSeedDataFromMemory()` while the migration write is
        // still queued on `file_writer_thread_` must keep the seed data in memory.
        reader.allow_to_purge_seed_data_from_memory();
        assert!(reader.stored_seed_data_for_testing().is_some());

        // Once the background write completes, the seed data is purged from memory.
        f.flush_file();
        f.run_main();
        assert!(reader.stored_seed_data_for_testing().is_none());
        assert!(!reader.is_empty());
    }
}

#[test]
fn purge_seed_data_after_background_serialize_failure() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        let reader = f.reader(&opts(&f, &p));
        reader.set_timer_for_testing(f.timer.clone());
        reader.allow_to_purge_seed_data_from_memory();

        // Store a valid seed and let the background write finish so the seed data is
        // purged from memory.
        assert_eq!(
            reader.store_validated_seed_info(validated(create_variations_seed(), "seed signature")),
            StoreSeedResult::Success
        );
        f.timer.fire();
        f.flush_file();
        f.run_main();
        assert!(reader.stored_seed_data_for_testing().is_none());

        // Delete the seed file on disk so a metadata-only update fails in
        // DoSerialize() when attempting to read the purged seed from disk.
        fs::remove_file(f.seed_file_path()).expect("the seed file is deleted");
        reader.set_permanent_consistency_country_and_version("us", "1");
        f.timer.fire();
        f.flush_file();
        f.run_main();

        // Even though DoSerialize() returned no data, the pending write count must be
        // decremented so a subsequent seed write still purges seed data from memory.
        assert_eq!(
            reader
                .store_validated_seed_info(validated(create_variations_seed(), "seed signature 2")),
            StoreSeedResult::Success
        );
        f.timer.fire();
        f.flush_file();
        f.run_main();
        assert!(reader.stored_seed_data_for_testing().is_none());
    }
}

/// Runs the callback immediately when no write is scheduled or in flight.
#[test]
fn run_or_schedule_on_successful_write_runs_immediately_when_idle() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        let reader = f.reader(&opts(&f, &p));
        reader.set_timer_for_testing(f.timer.clone());

        reader.run_or_schedule_on_successful_write(Box::new(|| {}));
        let immediate_ran = Rc::new(RefCell::new(false));
        let flag = immediate_ran.clone();
        reader.run_or_schedule_on_successful_write(Box::new(move || {
            *flag.borrow_mut() = true;
        }));
        assert!(*immediate_ran.borrow());
    }
}

/// Defers the callback while a background write is blocked on
/// `file_writer_thread_`, running it only once the write finishes and posts
/// back.
#[test]
fn run_or_schedule_on_successful_write_defers_until_in_flight_write_finishes() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        let reader = f.reader(&opts(&f, &p));
        reader.set_timer_for_testing(f.timer.clone());

        // The write stays queued until the test flushes the file queue, which is
        // where the C++ test unblocks the thread.
        assert_eq!(
            reader.store_validated_seed_info(validated(create_variations_seed(), "seed signature")),
            StoreSeedResult::Success
        );
        reader.commit_pending_write();
        let deferred_ran = Rc::new(RefCell::new(false));
        let flag = deferred_ran.clone();
        reader.run_or_schedule_on_successful_write(Box::new(move || {
            *flag.borrow_mut() = true;
        }));
        assert!(!*deferred_ran.borrow());
        f.settle();
        assert!(*deferred_ran.borrow());
        f.flush_file();
        assert!(f.seed_file_path().exists());
    }
}

/// Waits for all in-flight writes when two writes are committed back to back
/// (e.g. an empty-seed country migration write followed by an imported seed
/// write).
#[test]
fn run_or_schedule_on_successful_write_waits_for_all_in_flight_writes() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        let reader = f.reader(&opts(&f, &p));
        reader.set_timer_for_testing(f.timer.clone());

        // Write 1 is queued first. A marker follows it: it stops the file queue
        // after write 1 has finished, as `write_1_done` does in C++.
        assert_eq!(
            reader.store_validated_seed_info(ValidatedSeedInfo {
                seed_data: Vec::new(),
                session_country_code: "us".to_owned(),
                ..ValidatedSeedInfo::default()
            }),
            StoreSeedResult::Success
        );
        reader.commit_pending_write();
        let stop_after_write_1 = RunLoop::default();
        let quit = stop_after_write_1.quit_closure();
        f.file_queue.post(quit);

        let expected_seed = create_variations_seed();
        assert_eq!(
            reader.store_validated_seed_info(validated(expected_seed.clone(), "seed signature 2")),
            StoreSeedResult::Success
        );
        reader.commit_pending_write();
        let callback_ran = Rc::new(RefCell::new(false));
        let flag = callback_ran.clone();
        reader.run_or_schedule_on_successful_write(Box::new(move || {
            *flag.borrow_mut() = true;
        }));
        assert!(!*callback_ran.borrow());

        // Write 1 and the marker run. Write 2 is still queued.
        stop_after_write_1.run(&f.file_queue);
        f.run_main();
        assert!(!*callback_ran.borrow());

        f.settle();
        assert!(*callback_ran.borrow());
        assert_eq!(
            f.read_stored_seed_info().data_bytes(),
            expected_seed.as_slice()
        );
    }
}

/// Waits for a timer-scheduled write if an in-flight write completes while
/// another write is still pending on `timer_`.
#[test]
fn run_or_schedule_on_successful_write_waits_for_timer_scheduled_write() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        let reader = f.reader(&opts(&f, &p));
        reader.set_timer_for_testing(f.timer.clone());

        assert_eq!(
            reader.store_validated_seed_info(ValidatedSeedInfo {
                seed_data: Vec::new(),
                session_country_code: "ca".to_owned(),
                ..ValidatedSeedInfo::default()
            }),
            StoreSeedResult::Success
        );
        reader.commit_pending_write();
        let expected_seed = create_variations_seed();
        assert_eq!(
            reader.store_validated_seed_info(validated(expected_seed.clone(), "seed signature 3")),
            StoreSeedResult::Success
        );
        assert!(f.timer.is_running());
        let callback_ran = Rc::new(RefCell::new(false));
        let flag = callback_ran.clone();
        reader.run_or_schedule_on_successful_write(Box::new(move || {
            *flag.borrow_mut() = true;
        }));
        assert!(!*callback_ran.borrow());

        f.flush_file();
        f.run_main();
        assert!(!*callback_ran.borrow());

        f.timer.fire();
        f.settle();
        assert!(*callback_ran.borrow());
        f.flush_file();
        assert_eq!(
            f.read_stored_seed_info().data_bytes(),
            expected_seed.as_slice()
        );
    }
}

/// Retains the callback across a failed serialization (`DoSerialize` failing
/// when metadata updates a deleted file after memory purge) and runs it once a
/// subsequent valid seed write succeeds.
#[test]
fn run_or_schedule_on_successful_write_keeps_callback_after_failed_serialization() {
    for p in group_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        let reader = f.reader(&opts(&f, &p));
        reader.set_timer_for_testing(f.timer.clone());

        // Store a valid seed and let the background write finish, so that the seed
        // data is on disk and can be purged from memory.
        assert_eq!(
            reader.store_validated_seed_info(validated(create_variations_seed(), "seed signature")),
            StoreSeedResult::Success
        );
        reader.commit_pending_write();
        f.flush_file();
        f.run_main();
        reader.allow_to_purge_seed_data_from_memory();
        assert!(reader.stored_seed_data_for_testing().is_none());

        fs::remove_file(f.seed_file_path()).expect("the seed file is deleted");
        reader.set_permanent_consistency_country_and_version("us", "1");
        assert!(f.timer.is_running());

        let after_failure_ran = Rc::new(RefCell::new(false));
        let flag = after_failure_ran.clone();
        reader.run_or_schedule_on_successful_write(Box::new(move || {
            *flag.borrow_mut() = true;
        }));
        assert!(!*after_failure_ran.borrow());
        f.timer.fire();
        f.flush_file();
        f.run_main();
        assert!(!*after_failure_ran.borrow());

        assert_eq!(
            reader
                .store_validated_seed_info(validated(create_variations_seed(), "seed signature 4")),
            StoreSeedResult::Success
        );
        f.timer.fire();
        f.settle();
        assert!(*after_failure_ran.borrow());
    }
}
