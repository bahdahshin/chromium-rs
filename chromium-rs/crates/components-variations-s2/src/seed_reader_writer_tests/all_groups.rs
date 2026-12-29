// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The `SeedReaderWriterAllGroupsTest` cases: the same behavior in every group.

use super::group::{opts, startup_read};
use super::*;

/// The instantiation `AllGroups`: both seeds, every group, every channel.
fn all_groups_params() -> Vec<Param> {
    let mut params = Vec::new();
    for fields in [REGULAR_SEED_FIELDS_PREFS, SAFE_SEED_FIELDS_PREFS] {
        for group in [CONTROL_GROUP, DEFAULT_GROUP, SEED_FILES_GROUP] {
            for channel in [
                Channel::Unknown,
                Channel::Canary,
                Channel::Dev,
                Channel::Beta,
                Channel::Stable,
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

#[test]
fn read_seed_data_empty_seed_data() {
    for p in all_groups_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        // Initialize seed_reader_writer with test thread and timer.
        let reader = f.reader(&opts(&f, &p));
        reader.set_timer_for_testing(f.timer.clone());
        // Create and store seed.
        reader.store_validated_seed_info(ValidatedSeedInfo {
            seed_data: Vec::new(),
            signature: "ignored signature".to_owned(),
            ..ValidatedSeedInfo::default()
        });
        let (result, _, _) = startup_read(&reader);
        assert_eq!(result, LoadSeedResult::Empty);
    }
}

#[test]
fn read_seed_data_sentinel() {
    for p in all_groups_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        // Initialize seed_reader_writer with test thread and timer.
        let reader = f.reader(&opts(&f, &p));
        reader.set_timer_for_testing(f.timer.clone());
        // Create and store seed.
        reader.store_validated_seed_info(ValidatedSeedInfo {
            seed_data: IDENTICAL_TO_SAFE_SEED_SENTINEL.as_bytes().to_vec(),
            signature: "ignored signature".to_owned(),
            ..ValidatedSeedInfo::default()
        });
        let (result, seed_data, _) = startup_read(&reader);
        assert_eq!(result, LoadSeedResult::Success);
        assert_eq!(seed_data, IDENTICAL_TO_SAFE_SEED_SENTINEL.as_bytes());
    }
}

/// Verifies that SetSeedDate() and StoreValidatedSeedInfo() keep the stored
/// seed date when the new seed date is null.
#[test]
fn null_seed_date_preserves_existing_seed_date() {
    for p in all_groups_params() {
        let f = Fixture::with_group(p.group);
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), p.group);
        let reader = f.reader(&opts(&f, &p));
        reader.set_timer_for_testing(f.timer.clone());
        let initial_seed_date = now() - days(2);
        reader.store_validated_seed_info(ValidatedSeedInfo {
            seed_data: create_variations_seed(),
            signature: "signature".to_owned(),
            milestone: 2,
            seed_date: initial_seed_date,
            client_fetch_time: now() - days(2),
            ..ValidatedSeedInfo::default()
        });
        if f.timer.is_running() {
            f.timer.fire();
        }
        f.flush_file();
        assert_eq!(reader.get_seed_info().seed_date, initial_seed_date);

        reader.set_seed_date(Time::default());
        assert_eq!(reader.get_seed_info().seed_date, initial_seed_date);

        let updated_seed_date = initial_seed_date + days(1);
        reader.set_seed_date(updated_seed_date);
        assert_eq!(reader.get_seed_info().seed_date, updated_seed_date);

        reader.store_validated_seed_info(ValidatedSeedInfo {
            seed_data: create_variations_seed(),
            signature: "new signature".to_owned(),
            milestone: 3,
            seed_date: Time::default(),
            client_fetch_time: now(),
            ..ValidatedSeedInfo::default()
        });
        if f.timer.is_running() {
            f.timer.fire();
        }
        f.flush_file();
        assert_eq!(reader.get_seed_info().seed_date, updated_seed_date);
        if p.group == SEED_FILES_GROUP {
            assert_eq!(
                SeedReaderWriter::proto_time_to_time(f.read_stored_seed_info().fields.seed_date()),
                updated_seed_date
            );
        }
    }
}
