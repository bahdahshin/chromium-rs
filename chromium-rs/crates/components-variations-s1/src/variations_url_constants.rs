// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/variations/variations_url_constants.{h,cc}`.

/// The default server of the variations seed.
pub const DEFAULT_SERVER_URL: &str = "https://clientservices.googleapis.com/chrome-variations/seed";
/// The insecure fallback server of the variations seed.
pub const DEFAULT_INSECURE_SERVER_URL: &str =
    "http://clientservices.googleapis.com/chrome-variations/seed";
// LINT.IfChange(VariationsSeedKeyIds)
pub const SEED_KEY_IDS_HEADER_NAME: &str = "X-Seed-Key-Ids";
pub const SUPPORTED_SEED_KEY_IDS_WITH_LEGACY: &str = "1,2,3,0";
pub const SUPPORTED_SEED_KEY_IDS_WITHOUT_LEGACY: &str = "1,2,3";
// LINT.ThenChange(//components/variations/android/java/src/org/chromium/components/variations/firstrun/VariationsSeedFetcher.java:VariationsSeedKeyIds)
