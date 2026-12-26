// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/variations/pref_names.h`: the names of the preferences
//! of the variations component. The C++ `k` prefix is dropped.

pub const DEVICE_VARIATIONS_RESTRICTIONS_BY_POLICY: &str =
    "device_variations_restrictions_by_policy";
pub const VARIATIONS_COMPRESSED_SEED: &str = "variations_compressed_seed";
pub const VARIATIONS_COUNTRY: &str = "variations_country";
pub const VARIATIONS_GEO_LEVEL1: &str = "variations_geo_level1";
pub const VARIATIONS_CRASH_STREAK: &str = "variations_crash_streak";
pub const VARIATIONS_FAILED_TO_FETCH_SEED_STREAK: &str = "variations_failed_to_fetch_seed_streak";
pub const VARIATIONS_GOOGLE_GROUPS: &str = "variations_google_groups";
pub const VARIATIONS_LAST_FETCH_TIME: &str = "variations_last_fetch_time";
pub const VARIATIONS_LEGACY_SEED_KEY_DISTRUSTED: &str = "variations_legacy_seed_key_distrusted";
pub const VARIATIONS_SEED_MILESTONE: &str = "variations_seed_milestone";
pub const VARIATIONS_PERMANENT_CONSISTENCY_COUNTRY: &str =
    "variations_permanent_consistency_country";
pub const VARIATIONS_PERMANENT_OVERRIDDEN_COUNTRY: &str = "variations_permanent_overridden_country";
pub const VARIATIONS_RESTRICTIONS_BY_POLICY: &str = "variations_restrictions_by_policy";
pub const VARIATIONS_RESTRICT_PARAMETER: &str = "variations_restrict_parameter";
pub const VARIATIONS_SAFE_COMPRESSED_SEED: &str = "variations_safe_compressed_seed";
pub const VARIATIONS_SAFE_SEED_DATE: &str = "variations_safe_seed_date";
pub const VARIATIONS_SAFE_SEED_FETCH_TIME: &str = "variations_safe_seed_fetch_time";
pub const VARIATIONS_SAFE_SEED_LOCALE: &str = "variations_safe_seed_locale";
pub const VARIATIONS_SAFE_SEED_MILESTONE: &str = "variations_safe_seed_milestone";
pub const VARIATIONS_SAFE_SEED_PERMANENT_CONSISTENCY_COUNTRY: &str =
    "variations_safe_seed_permanent_consistency_country";
pub const VARIATIONS_SAFE_SEED_SESSION_CONSISTENCY_COUNTRY: &str =
    "variations_safe_seed_session_consistency_country";
pub const VARIATIONS_SAFE_SEED_SIGNATURE: &str = "variations_safe_seed_signature";
pub const VARIATIONS_SEED_DATE: &str = "variations_seed_date";
pub const VARIATIONS_SEED_SIGNATURE: &str = "variations_seed_signature";
pub const VARIATIONS_SEED_SERIAL_NUMBER: &str = "variations_seed_serial_number";
pub const VARIATIONS_STICKY_STUDIES: &str = "variations_sticky_studies";
pub const VARIATIONS_FORCED_FIELD_TRIALS: &str = "variations_forced_field_trials";
pub const VARIATIONS_FORCED_TRIAL_EXPIRATION: &str = "variations_forced_trial_expiration";
pub const VARIATIONS_FORCED_TRIAL_STARTS: &str = "variations_forced_trial_starts";
