// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Names of the URL list policy preferences.
//!
//! Ports `components/policy/core/browser/url_list/url_list_policy_pref_names.h`.

/// Blocks access to the listed host patterns for incognito mode.
pub const INCOGNITO_MODE_URL_BLOCKLIST: &str = "policy.incognito_mode_url_blocklist";

/// Allows access to the listed host patterns for incognito mode.
pub const INCOGNITO_MODE_URL_ALLOWLIST: &str = "policy.incognito_mode_url_allowlist";

/// Blocks access to the listed host patterns.
pub const URL_BLOCKLIST: &str = "policy.url_blocklist";

/// Allows access to the listed host patterns, as exceptions to the blocklist.
pub const URL_ALLOWLIST: &str = "policy.url_allowlist";
