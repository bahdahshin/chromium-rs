// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The `ExpectedFieldTrialGroup*` tests of the C++ file: which channels take part
//! in the seed file experiment.

use super::*;

const ALL_CHANNELS: [Channel; 5] = [
    Channel::Unknown,
    Channel::Canary,
    Channel::Dev,
    Channel::Beta,
    Channel::Stable,
];

/// `kAssignedChannels`: the channels that are assigned a group on desktop.
const ASSIGNED_CHANNELS: [Channel; 4] = [
    Channel::Canary,
    Channel::Dev,
    Channel::Beta,
    Channel::Stable,
];

const BOTH_SEEDS: [SeedFieldsPrefs; 2] = [REGULAR_SEED_FIELDS_PREFS, SAFE_SEED_FIELDS_PREFS];

/// `ExpectedFieldTrialGroupAllChannelsTest.NoSeedFileDir`. If empty seed file dir
/// given, client is not assigned a group.
#[test]
fn no_seed_file_dir() {
    for fields in BOTH_SEEDS {
        for channel in ALL_CHANNELS {
            let fixture = Fixture::new();
            let _reader = fixture.reader(&ReaderOptions {
                dir: PathBuf::new(),
                fields,
                channel,
                with_providers: true,
                deferred: false,
                file_queue: None,
            });
            assert_eq!(
                FieldTrialList::find_full_name(SEED_FILE_TRIAL),
                "",
                "channel {channel:?}"
            );
        }
    }
}

/// `ExpectedFieldTrialGroupAllChannelsTest.NoEntropyProvider`. If no entropy
/// provider given, client is not assigned a group.
#[test]
fn no_entropy_provider() {
    for fields in BOTH_SEEDS {
        for channel in ALL_CHANNELS {
            let fixture = Fixture::new();
            let _reader = fixture.reader(&ReaderOptions {
                dir: fixture.temp_dir.path().to_path_buf(),
                fields,
                channel,
                with_providers: false,
                deferred: false,
                file_queue: None,
            });
            assert_eq!(
                FieldTrialList::find_full_name(SEED_FILE_TRIAL),
                "",
                "channel {channel:?}"
            );
        }
    }
}

/// `ExpectedFieldTrialGroupAssignedTest.AssignedGroup`. If channel is in
/// kAssignedChannels, client is assigned a group.
#[test]
fn assigned_group() {
    for fields in BOTH_SEEDS {
        for channel in ASSIGNED_CHANNELS {
            let fixture = Fixture::new();
            let _reader = fixture.reader(&ReaderOptions {
                dir: fixture.temp_dir.path().to_path_buf(),
                fields,
                channel,
                with_providers: true,
                deferred: false,
                file_queue: None,
            });
            assert_eq!(
                FieldTrialList::find_full_name(SEED_FILE_TRIAL),
                SEED_FILES_GROUP,
                "channel {channel:?}"
            );
        }
    }
}

/// `ExpectedFieldTrialGroupUnknownTest.NotAssignedGroup`. If channel is beta,
/// stable, or unknown, client is not assigned a group. The C++ test runs the
/// unknown channel only.
#[test]
fn not_assigned_group() {
    for fields in BOTH_SEEDS {
        let fixture = Fixture::new();
        let _reader = fixture.reader(&ReaderOptions {
            dir: fixture.temp_dir.path().to_path_buf(),
            fields,
            channel: Channel::Unknown,
            with_providers: true,
            deferred: false,
            file_queue: None,
        });
        assert_eq!(FieldTrialList::find_full_name(SEED_FILE_TRIAL), "");
    }
}
