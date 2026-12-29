// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.
//! Port of `components/variations/service/google_groups_manager_prefs.h`.
//!
//! The ChromeOS and the other builds use different pref names. Both are here,
//! since ChromeOS is a build that this crate covers.

/// The per-profile preference of the sync data with the list of dogfood group
/// gaia IDs for a syncing user (ChromeOS).
pub const OS_DOGFOOD_GROUPS_SYNC_PREF_NAME: &str = "sync.os_dogfood_groups";

/// The per-profile preference of the sync data with the list of dogfood group
/// gaia IDs for a syncing user (builds other than ChromeOS).
pub const DOGFOOD_GROUPS_SYNC_PREF_NAME: &str = "sync.dogfood_groups";

/// The key of the gaia ID in the dictionary value of the dogfood groups pref.
pub const DOGFOOD_GROUPS_SYNC_PREF_GAIA_ID_KEY: &str = "gaia_id";
