// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The `SeedReaderWriterLocalStateGroupsTest` cases: clients that keep the seed
//! in Local State, and the clients that take no group.

use super::group::{opts, read_seed_data_sync, startup_read};
use super::*;
use crate::seed_reader_writer::ReadSeedDataResult;

/// The instantiations `NoGroup` (no group, unknown channel) and
/// `ControlAndDefaultGroup`, for both seeds.
fn local_state_params() -> Vec<Param> {
    let mut params = Vec::new();
    for fields in [REGULAR_SEED_FIELDS_PREFS, SAFE_SEED_FIELDS_PREFS] {
        params.push(Param {
            fields,
            group: NO_GROUP,
            channel: Channel::Unknown,
        });
        for group in [CONTROL_GROUP, DEFAULT_GROUP] {
            for channel in [
                Channel::Unknown,
                Channel::Canary,
                Channel::Dev,
                Channel::Beta,
            ] {
                params.push(Param {
                    fields,
                    group,
                    channel,
                });
            }
        }
    }
    params
}

/// A reader with no seed file directory, as the C++ tests of this group make.
fn reader_without_file(f: &Fixture, p: &Param) -> SeedReaderWriter {
    let reader = f.reader(&ReaderOptions {
        dir: PathBuf::new(),
        ..opts(f, p)
    });
    reader.set_timer_for_testing(f.timer.clone());
    reader
}

#[test]
fn deferred_metadata_store_and_clear_use_local_state() {
    for p in local_state_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        f.local_state
            .set_string(p.fields.seed, &base64(&gzip(&create_variations_seed())));
        f.local_state.set_string(p.fields.signature, "signature");
        f.local_state.set_integer(p.fields.milestone, 123);
        f.local_state
            .set_string(p.fields.session_country_code, "us");
        let fetch_time = now();
        f.local_state
            .set_time(p.fields.client_fetch_time, fetch_time);
        // A nonempty file directory must not make a Local State reader deferred.
        f.write_file(b"unused seed file");
        let reader = f.deferred_reader(&p);
        assert_eq!(reader.get_seed_info().milestone, 123);
        assert_eq!(reader.get_seed_info().client_fetch_time, fetch_time);
        let (result, seed_data, _) = startup_read(&reader);
        assert_eq!(result, LoadSeedResult::Success);
        assert_eq!(seed_data, create_variations_seed());
        assert_eq!(
            reader.store_validated_seed_info(validated_replacement()),
            StoreSeedResult::Success
        );
        assert_eq!(reader.get_seed_info().session_country_code, "us");
        reader.clear_seed_info();
        assert_eq!(reader.get_seed_info().session_country_code, "us");
        reader.clear_all_seed_info();
        assert!(reader.get_seed_info().session_country_code.is_empty());
        assert_eq!(
            f.histograms.total(&format!(
                "Variations.SeedFileReadResult.{}",
                histogram_suffix_for(p.fields)
            )),
            0
        );
    }
}

fn validated_replacement() -> ValidatedSeedInfo {
    ValidatedSeedInfo {
        seed_data: b"replacement".to_vec(),
        signature: "signature".to_owned(),
        ..ValidatedSeedInfo::default()
    }
}

/// Verifies clients using local state to store seeds write seeds to Local State.
#[test]
fn write_seed() {
    for p in local_state_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        // Initialize seed_reader_writer with test thread and timer.
        let reader = f.default_reader(&p);

        // Create and store seed.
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

        // Ensure there's no pending write.
        assert!(!f.timer.is_running());

        // Verify seed stored correctly, should only be found in Local State prefs.
        assert!(!f.seed_file_path().exists());
        let base64_compressed_seed = base64(&gzip(&seed_data));
        assert_eq!(
            f.local_state.get_string(p.fields.seed),
            base64_compressed_seed
        );
        assert_eq!(f.local_state.get_string(p.fields.signature), "signature");
        assert_eq!(f.local_state.get_integer(p.fields.milestone), 2);
        assert_eq!(f.local_state.get_time(p.fields.seed_date), seed_date);
        assert_eq!(
            f.local_state.get_time(p.fields.client_fetch_time),
            fetch_time
        );
    }
}

/// Verifies that a seed is cleared from Local State and that seed file is
/// deleted if present for clients using local state to store seeds.
#[test]
fn clear_seed() {
    for p in local_state_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        // Initialize seed_reader_writer with test thread and timer.
        let reader = f.reader(&opts(&f, &p));

        // Create and store seed.
        let compressed_seed = gzip(&create_variations_seed());
        f.write_file(&compressed_seed);
        f.local_state
            .set_string(p.fields.seed, &base64(&compressed_seed));
        f.local_state.set_string(p.fields.signature, "signature");
        f.local_state.set_integer(p.fields.milestone, 92);
        f.local_state.set_time(p.fields.seed_date, now());
        f.local_state
            .set_string(p.fields.session_country_code, "us");

        if p.has_geo_level1_pref() {
            f.local_state
                .set_string(p.fields.session_geo_level1.unwrap_or_default(), "us-ny");
        }

        // Clear seed and force file delete.
        reader.clear_seed_info();
        f.flush_file();

        // Returned seed data should be empty.
        let (read_result, _, _) = startup_read(&reader);
        assert_eq!(read_result, LoadSeedResult::Empty);
        assert!(reader.get_seed_info().signature.is_empty());
        assert_eq!(reader.get_seed_info().milestone, 0);
        assert!(reader.get_seed_info().seed_date.is_null());
        // Session country code is not cleared.
        assert!(!reader.get_seed_info().session_country_code.is_empty());
        if p.has_geo_level1_pref() {
            assert!(!reader.get_seed_info().session_geo_level1.is_empty());
        }

        // Verify seed cleared correctly in Local State prefs and that seed file is
        // deleted.
        assert!(f.local_state.get_string(p.fields.seed).is_empty());
        assert!(f.local_state.get_string(p.fields.signature).is_empty());
        assert_eq!(f.local_state.get_integer(p.fields.milestone), 0);
        assert_eq!(f.local_state.get_time(p.fields.seed_date), Time::default());
        assert_eq!(
            f.local_state.get_time(p.fields.client_fetch_time),
            Time::default()
        );
        // Session country code is not cleared.
        assert!(!f
            .local_state
            .get_string(p.fields.session_country_code)
            .is_empty());
        if p.has_geo_level1_pref() {
            assert!(!f
                .local_state
                .get_string(p.fields.session_geo_level1.unwrap_or_default())
                .is_empty());
        }

        assert!(!f.seed_file_path().exists());
    }
}

/// Verifies that session country code is cleared from Local State for clients
/// using local state to store seeds.
#[test]
fn clear_session_country_code() {
    for p in local_state_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        // Initialize seed_reader_writer with test thread and timer.
        let reader = f.reader(&opts(&f, &p));

        // Create and store seed.
        f.local_state
            .set_string(p.fields.session_country_code, "us");
        if p.has_geo_level1_pref() {
            f.local_state
                .set_string(p.fields.session_geo_level1.unwrap_or_default(), "us-ny");
        }

        // Clear seed and force file delete.
        reader.clear_session_country();
        f.flush_file();

        assert!(reader.get_seed_info().session_country_code.is_empty());
        assert!(f
            .local_state
            .get_string(p.fields.session_country_code)
            .is_empty());

        assert!(reader.get_seed_info().session_geo_level1.is_empty());
        if p.has_geo_level1_pref() {
            assert!(f
                .local_state
                .get_string(p.fields.session_geo_level1.unwrap_or_default())
                .is_empty());
        }
    }
}

/// Verifies clients using local state to store seeds read seeds from local
/// state.
#[test]
fn read_local_state_based_seed() {
    for p in local_state_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        // Create and store seed.
        f.local_state
            .set_string(p.fields.seed, &base64(&gzip(&create_variations_seed())));

        // Initialize seed_reader_writer with test thread.
        let reader = f.reader(&opts(&f, &p));

        // Ensure seed data loaded from prefs, not seed file.
        let (read_result, stored_seed_data, _) = startup_read(&reader);
        assert_eq!(read_result, LoadSeedResult::Success);
        assert_eq!(stored_seed_data, create_variations_seed());
        assert_eq!(
            f.histograms.total(&format!(
                "Variations.SeedFileRead.{}",
                histogram_suffix_for(p.fields)
            )),
            0
        );
    }
}

/// Verifies that writing seeds with an empty path for `seed_file_dir` does not
/// cause a crash.
#[test]
fn empty_seed_file_path_is_valid() {
    for p in local_state_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        // Initialize seed_reader_writer with test thread and timer and an empty file
        // path.
        let reader = reader_without_file(&f, &p);

        // Create and store seed.
        let seed_data = create_variations_seed();
        let seed_date = now();
        let fetch_time = now();
        reader.store_validated_seed_info(ValidatedSeedInfo {
            seed_data: seed_data.clone(),
            signature: "signature".to_owned(),
            milestone: 2,
            seed_date,
            client_fetch_time: fetch_time,
            ..ValidatedSeedInfo::default()
        });

        // Ensure there's no pending write.
        assert!(!f.timer.is_running());

        // Verify seed stored correctly, should only be found in Local State prefs.
        let base64_compressed_seed = base64(&gzip(&seed_data));
        assert_eq!(
            f.local_state.get_string(p.fields.seed),
            base64_compressed_seed
        );
        assert_eq!(f.local_state.get_string(p.fields.signature), "signature");
        assert_eq!(f.local_state.get_integer(p.fields.milestone), 2);
        assert_eq!(f.local_state.get_time(p.fields.seed_date), seed_date);
        assert_eq!(
            f.local_state.get_time(p.fields.client_fetch_time),
            fetch_time
        );
    }
}

#[test]
fn read_seed_data() {
    for p in local_state_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        let reader = reader_without_file(&f, &p);

        // Create and store seed.
        let seed_data = create_variations_seed();
        reader.store_validated_seed_info(ValidatedSeedInfo {
            seed_data: seed_data.clone(),
            signature: "seed signature".to_owned(),
            ..ValidatedSeedInfo::default()
        });

        let (result, read_seed_data, base64_seed_signature) = startup_read(&reader);
        assert_eq!(result, LoadSeedResult::Success);
        assert_eq!(read_seed_data, seed_data);
        assert_eq!(base64_seed_signature, "seed signature");
    }
}

#[test]
fn read_seed_data_corrupt_base64() {
    for p in local_state_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        let reader = reader_without_file(&f, &p);
        reader.store_raw_seed_for_testing("invalid base64".to_owned());
        let (result, _, _) = startup_read(&reader);
        assert_eq!(result, LoadSeedResult::CorruptBase64);
    }
}

#[test]
fn read_seed_data_corrupt_gzip() {
    for p in local_state_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        let reader = reader_without_file(&f, &p);
        let mut compressed_seed = gzip(&create_variations_seed());
        compressed_seed[5] ^= 0xFF;
        compressed_seed[10] ^= 0xFF;
        reader.store_raw_seed_for_testing(base64(&compressed_seed));
        let (result, _, _) = startup_read(&reader);
        assert_eq!(result, LoadSeedResult::CorruptGzip);
    }
}

#[test]
fn read_seed_data_exceeds_size_limit() {
    for p in local_state_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        let reader = reader_without_file(&f, &p);
        reader.store_raw_seed_for_testing(base64(&gzip(&create_too_large_data())));
        let (result, _, _) = startup_read(&reader);
        assert_eq!(result, LoadSeedResult::ExceedsUncompressedSizeLimit);
    }
}

#[test]
fn read_seed_data_limit_size_seed() {
    for p in local_state_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        let reader = reader_without_file(&f, &p);
        reader.store_raw_seed_for_testing(base64(&gzip(&create_valid_size_data())));
        let (result, _, _) = startup_read(&reader);
        // Because the seed is not validated at this point, it should not be
        // considered valid.
        assert_ne!(result, LoadSeedResult::ExceedsUncompressedSizeLimit);
        assert_eq!(result, LoadSeedResult::Success);
    }
}

#[test]
fn read_seed_data_callback() {
    for p in local_state_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        let reader = reader_without_file(&f, &p);
        // Create and store seed.
        let seed_data = create_variations_seed();
        let signature = "seed signature";
        reader.store_validated_seed_info(ValidatedSeedInfo {
            seed_data: seed_data.clone(),
            signature: signature.to_owned(),
            ..ValidatedSeedInfo::default()
        });
        // The callback of a Local State reader runs at once, as in C++.
        let read_result = read_callback_now(&reader);
        assert_eq!(read_result.result, LoadSeedResult::Success);
        assert_eq!(read_result.seed_data, seed_data);
        assert_eq!(read_result.signature, signature);
    }
}

/// Reads through the callback and returns what it got. The Local State path has
/// no file work, so the callback has run when `ReadSeedData()` returns.
fn read_callback_now(reader: &SeedReaderWriter) -> ReadSeedDataResult {
    let slot = Slot::default();
    reader.read_seed_data(slot.setter());
    slot.take().expect("the Local State callback runs at once")
}

#[test]
fn read_seed_data_callback_corrupt_base64() {
    for p in local_state_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        let reader = reader_without_file(&f, &p);
        reader.store_raw_seed_for_testing("invalid base64".to_owned());
        let load_result = read_callback_now(&reader).result;
        assert_eq!(load_result, LoadSeedResult::CorruptBase64);
    }
}

#[test]
fn read_seed_data_callback_corrupt_gzip() {
    for p in local_state_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        let reader = reader_without_file(&f, &p);
        let mut compressed_seed = gzip(&create_variations_seed());
        compressed_seed[5] ^= 0xFF;
        compressed_seed[10] ^= 0xFF;
        reader.store_raw_seed_for_testing(base64(&compressed_seed));
        let load_result = read_callback_now(&reader).result;
        assert_eq!(load_result, LoadSeedResult::CorruptGzip);
    }
}

#[test]
fn read_seed_data_callback_exceeds_size_limit() {
    for p in local_state_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        let reader = reader_without_file(&f, &p);
        reader.store_raw_seed_for_testing(base64(&gzip(&create_too_large_data())));
        let load_result = read_seed_data_sync(&f, &reader).result;
        assert_eq!(load_result, LoadSeedResult::ExceedsUncompressedSizeLimit);
    }
}

#[test]
fn read_seed_data_callback_limit_size_seed() {
    for p in local_state_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        let reader = reader_without_file(&f, &p);
        reader.store_raw_seed_for_testing(base64(&gzip(&create_valid_size_data())));
        let load_result = read_seed_data_sync(&f, &reader).result;
        // Because the seed is not validated at this point, it should not be
        // considered valid.
        assert_eq!(load_result, LoadSeedResult::Success);
    }
}

/// If no seed file exists, the seed in local state should not be overwritten.
#[test]
fn no_seed_file() {
    for p in local_state_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        // No seed file.
        // Seed in local state that shouldn't be overwritten.
        let variations_seed = create_variations_seed();
        let encoded_seed = base64(&gzip(&variations_seed));
        f.local_state.set_string(p.fields.seed, &encoded_seed);
        assert_eq!(f.local_state.get_string(p.fields.seed), encoded_seed);

        // Initialize seed_reader_writer with test thread and timer.
        let reader = f.reader(&opts(&f, &p));
        f.flush_file();

        // Verify that the seed was not overwritten.
        assert_eq!(f.local_state.get_string(p.fields.seed), encoded_seed);
        // Verify that the seed file was not created.
        assert!(!f.seed_file_path().exists());
        // Verify that the seed data is loaded correctly.
        let (read_seed_result, stored_seed_data, _) = startup_read(&reader);
        assert_eq!(read_seed_result, LoadSeedResult::Success);
        assert_eq!(stored_seed_data, variations_seed);
    }
}
