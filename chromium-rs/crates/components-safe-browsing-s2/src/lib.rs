// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these Safe Browsing files, for Linux and ChromeOS:
//!
//! - `components/safe_browsing/core/browser/utils/url_loader_factory_params.{h,cc}`,
//!   in [`url_loader_factory_params`].
//! - `components/safe_browsing/core/common/features.{h,cc}`, in [`features`].
//! - `components/safe_browsing/core/common/utils.{h,cc}`, in [`utils`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `features.h` and `features.cc` declare features and parameters that exist
//!   only on iOS or Android: `kClientSideDetectionServerModelForScamDetectionIos`,
//!   `kClientSideDetectionServerModelRolloutIos`,
//!   `kClientSideDetectionServerModelRolloutAndroid`, and the iOS and Android
//!   branches of the other defaults. The default of
//!   `kLocalListsUseSBv5` is the one for a build without Google Chrome
//!   branding (`BUILDFLAG(GOOGLE_CHROME_BRANDING)` false).
//! - `utils.cc`: the Windows and macOS branch of `GetProfileManagementStatus`
//!   (`base::IsManagedDevice`). The ChromeOS branch is ported, and the Linux
//!   branch is the one that returns `UNAVAILABLE`.
//! - `utils.h` includes `sb_protocol_manager_util.h`, `safebrowsing_constants.h`
//!   and `simple_url_loader.h`. This port uses one type from the first of them,
//!   `SBThreatType`, which comes from the `threat_enums` module of
//!   `components-prefs-s2`. Nothing else from the three headers is used, and
//!   the rest of those headers is not ported here.
//!
//! ## Tests not ported
//!
//! Of the three `TEST` names in `utils_unittest.cc`, all are ported:
//! `ShortURLForReportingNonDataUrls`, `ShortURLForReportingDataUrl` and
//! `ShortURLForReportingDoesNotRetainPayloadCapacity`. The other C++ files of
//! this slice have no unit tests.
//!
//! ## Differences from the C++
//!
//! - The feature state is read from a [`chromium_base::feature::FeatureList`]
//!   that the caller passes in. C++ reads the global list.
//! - The `chrome://safe-browsing` status list is built by
//!   [`features::get_feature_status_list`] with the same names and order.
//! - Functions that use the clock, the UMA histograms or SHA-256 take them as
//!   parameters: a [`chromium_base::time::Clock`], a
//!   [`chromium_base::metrics::Histograms`] and a
//!   [`crypto_s1::primitives::Primitives`]. The caller supplies the SHA-256.
//! - [`utils::can_get_reputation_of_url`] takes the URL parser as a
//!   [`url_s2::url_util::UrlFunctions`], because the GURL IP check needs it.
//!   `url_parse_s1::Url::default()` is that value.
//! - [`utils::get_profile_management_status`] takes the platform as a `chromeos`
//!   flag, since C++ chooses the branch at build time. The
//!   `BrowserPolicyConnector` is a trait with one method.
//! - Byte strings are `&[u8]` and `Vec<u8>`: a URL spec, an access token and a
//!   short URL may hold bytes that are not UTF-8.
//! - `NOTREACHED()` paths are panics, marked with `# Panics` in the docs.
//! - Feature names are the C++ identifiers without their leading `k`, as
//!   `base::Feature` builds them. Explicit names are kept.

pub mod features;
pub mod url_loader_factory_params;
pub mod utils;
