// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/default_api_keys.h`.
//!
//! The header declares the struct of the default API keys and client ids of a
//! build. The values are set by the build (`default_api_keys-inc.cc`), which is
//! not in this crate, so the fields here are the declarations only. Fields that
//! the C++ header declares under a `BUILDFLAG` are `Option`s, set to `None` when
//! the build flag is off. The Android-only `google_api_key_android_non_stable`
//! is not declared, since this crate has no Android build.

/// `DefaultApiKeys::kUnsetApiToken`: the token of a value that the build did not
/// set.
pub const UNSET_API_TOKEN: &str = "dummytoken";

/// `struct DefaultApiKeys`: the keys and client ids of a build. Each `&str` is
/// the C++ `const char*`, and an empty string is an unset value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DefaultApiKeys {
    pub allow_unset_values: bool,
    pub allow_override_via_environment: bool,
    pub is_using_google_chrome_keys: bool,

    pub google_api_key: &'static str,
    pub google_metrics_signing_key: &'static str,
    /// Declared only when `SUPPORT_CDM_SERVER_CERTIFICATE` is on.
    pub google_cdm_server_certificate: Option<&'static str>,
    pub google_api_key_remoting: &'static str,
    pub google_api_key_soda: &'static str,
    pub google_api_key_partial_translate: &'static str,
    /// The ChromeOS keys are declared only on ChromeOS.
    pub google_api_key_sharing: Option<&'static str>,
    pub google_api_key_read_aloud: Option<&'static str>,
    pub google_api_key_fresnel: Option<&'static str>,
    pub google_api_key_boca: Option<&'static str>,
    pub google_api_key_cros_system_geo_: Option<&'static str>,
    pub google_api_key_cros_chrome_geo_: Option<&'static str>,

    pub google_client_id_main: &'static str,
    pub google_client_secret_main: &'static str,

    pub google_client_id_remoting: &'static str,
    pub google_client_secret_remoting: &'static str,

    pub google_client_id_remoting_host: &'static str,
    pub google_client_secret_remoting_host: &'static str,

    pub google_default_client_id: &'static str,
    pub google_default_client_secret: &'static str,
}
