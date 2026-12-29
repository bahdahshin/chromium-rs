// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Protocol configuration for Safe Browsing requests.
//!
//! Port of `components/safe_browsing/core/browser/db/sb_protocol_config.h` and `.cc`.
//! The C++ code reads the version from `version_info` and the API key from
//! `google_apis`. Here the caller passes the version, and the API key cache
//! that `google_apis::GetAPIKey` reads from.

use google_apis_gaia_s1::google_api_keys::{get_api_key, ApiKeyCache};

/// Configuration sent with each Safe Browsing request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SbProtocolConfig {
    /// The safe browsing client name sent in each request.
    pub client_name: String,
    /// Disables auto-updates, set by a command line switch.
    pub disable_auto_update: bool,
    /// The Google API key.
    pub key_param: String,
    /// The current product version sent in each request.
    pub version: String,
}

impl SbProtocolConfig {
    /// Creates a configuration from its four parts.
    pub fn new(
        client_name: &str,
        disable_auto_update: bool,
        key_param: &str,
        version: &str,
    ) -> Self {
        Self {
            client_name: client_name.to_string(),
            disable_auto_update,
            key_param: key_param.to_string(),
            version: version.to_string(),
        }
    }
}

/// Returns the configuration for `client_name`, with the API key from `cache`
/// and the given product `version`.
pub fn get_sb_protocol_config(
    client_name: &str,
    disable_auto_update: bool,
    cache: &dyn ApiKeyCache,
    version: &str,
) -> SbProtocolConfig {
    SbProtocolConfig::new(
        client_name,
        disable_auto_update,
        get_api_key(cache),
        version,
    )
}
