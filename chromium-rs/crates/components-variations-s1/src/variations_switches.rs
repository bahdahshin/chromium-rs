// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/variations/variations_switches.{h,cc}`: the command line
//! switches of the variations component. The C++ `k` prefix is dropped.

pub const DISABLE_FIELD_TRIAL_TESTING_CONFIG: &str = "disable-field-trial-config";
pub const DISABLE_VARIATIONS_SAFE_MODE: &str = "disable-variations-safe-mode";
pub const DISABLE_VARIATIONS_SEED_FETCH_THROTTLING: &str =
    "disable-variations-seed-fetch-throttling";
pub const ENABLE_BENCHMARKING_API: &str = "enable-benchmarking-api";
pub const ENABLE_FIELD_TRIAL_TESTING_CONFIG: &str = "enable-field-trial-config";
pub const FAKE_VARIATIONS_CHANNEL: &str = "fake-variations-channel";
pub const FAKE_VARIATIONS_PLATFORM: &str = "fake-variations-platform";
pub const FORCE_FIELD_TRIAL_PARAMS: &str = "force-fieldtrial-params";
pub const FORCE_VARIATION_IDS: &str = "force-variation-ids";
pub const FORCE_DISABLE_VARIATION_IDS: &str = "force-disable-variation-ids";
pub const VARIATIONS_SEED_VERSION: &str = "variations-seed-version";
pub const VARIATIONS_OVERRIDE_COUNTRY: &str = "variations-override-country";
pub const VARIATIONS_OVERRIDE_GEO_LEVEL1: &str = "variations-override-geo-level-1";
pub const VARIATIONS_TEST_SEED_JSON_PATH: &str = "variations-test-seed-path";
pub const VARIATIONS_SEED_CORPUS: &str = "variations-seed-corpus";
pub const VARIATIONS_SERVER_URL: &str = "variations-server-url";
pub const VARIATIONS_INSECURE_SERVER_URL: &str = "variations-insecure-server-url";
pub const VARIATIONS_SEED_FETCH_INTERVAL: &str = "variations-seed-fetch-interval";
pub const ENABLE_FINCH_SEED_DELTA_COMPRESSION: &str = "enable-finch-seed-delta-compression";
pub const ACCEPT_EMPTY_SEED_SIGNATURE_FOR_TESTING: &str = "accept-empty-variations-seed-signature";
pub const VARIATIONS_STATE_FILE: &str = "variations-state-file";
pub const DISABLE_VARIATIONS_SEED_FETCH: &str = "disable-variations-seed-fetch";
