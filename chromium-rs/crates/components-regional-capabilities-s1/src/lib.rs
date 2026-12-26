// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the C++ regional capabilities code of
//! `components/regional_capabilities` and of the URL helpers of
//! `components/google/core/common/google_util` and
//! `components/affiliations/core/browser/affiliation_utils`.
//!
//! Files covered:
//! - `components/regional_capabilities/program_settings.h`
//! - `components/regional_capabilities/regional_capabilities_service.h` and `.cc`
//!   (partly, see below)
//! - `components/google/core/common/google_util.h` and `.cc` (partly)
//! - `components/affiliations/core/browser/affiliation_utils.h` and `.cc`
//!
//! ## Not ported
//!
//! - The `base::i18n::LanguageTag` overloads of `google_util`. The `&str`
//!   overloads are ported.
//! - `CommandLineURLFetcher`: the command-line Google base URLs are read on each
//!   call, there is no cache of the parsed URL.
//! - The prepopulated search engines (`TemplateURLPrepopulateData`), the
//!   choice screen design strings (`GetChoiceScreenDesign` and the grit string
//!   IDs), `GetInternalsData` and the country ID holder (`GetCountryId` and
//!   `CountryIdHolder`), which need files in other crates.
//! - The `regional_capabilities_prefs`, `regional_capabilities_metrics`,
//!   `regional_capabilities_utils` and `regional_capabilities_switches`
//!   sources. Their constants and the parts used here are copied into the
//!   modules that use them, see `switches` and `metrics`.
//! - The Android, iOS, Windows and Apple branches. `Program::Taiyaki` is
//!   reported as not compatible with the Linux build, and asking for its settings
//!   panics, as the C++ `NOTREACHED` does.
//! - The Java and JNI objects of Android.
//! - The `google_switches.h` and `google_tld_list.h` headers: the switch names
//!   are copied into `google_util`, and the TLD lists are copied into it as
//!   `GOOGLE_TLDS` and `YOUTUBE_TLDS`.
//!
//! ## Tests not ported
//!
//! - `regional_capabilities_service_unittest.cc`: only the
//!   `ClientIsInSearchEngineChoiceScreenRegionTest` cases are ported
//!   (`regional_capabilities_service_tests.rs`). The others need a `PrefService`
//!   (sync preferences test support), the prepopulated search engines or
//!   `ui::GetDeviceFormFactor`, which this crate does not have.
//! - `regional_capabilities_country_id_unittest.cc`,
//!   `regional_capabilities_metrics_unittest.cc` and
//!   `regional_capabilities_utils_unittest.cc`: their sources are not in this
//!   crate.
//! - The `affiliation_utils_unittest` case with a non-ASCII host needs ICU
//!   IDNA, which the test IDNA support of this crate does not have.
//!
//! ## Differences from the C++
//!
//! - The URL parser, the IDNA support and the public suffix list are passed
//!   explicitly as [`url_env::UrlEnv`], instead of being globals.
//! - The feature states are passed as a `FeatureList` value (the Google helpers
//!   take a `GoogleEnv`). `RegionalCapabilitiesService` keeps the list it is
//!   given, through an `Rc`, so the feature states are fixed when it is built.
//! - The command line is passed as a `CommandLine` value, instead of
//!   `base::CommandLine::ForCurrentProcess()`.
//! - Histograms are written to a `Histograms` value that the caller gives.
//! - `CHECK` becomes `assert!` and `DCHECK` becomes `debug_assert!`.
//! - Callbacks are boxed `FnOnce` closures. The callback that stores the
//!   country keeps a `Weak` pointer to the preferences, so it does nothing once
//!   they are dropped.
//! - `FacetUriHash` uses the standard `DefaultHasher`, so the hash values differ
//!   from the C++ ones.
//! - `FacetUri` keeps the spec as bytes. Its `Display` implementation converts
//!   the bytes lossily to UTF-8.

pub mod affiliation_utils;
#[cfg(test)]
mod affiliation_utils_tests;
pub mod google_util;
#[cfg(test)]
mod google_util_tests;
pub mod metrics;
pub mod program_settings;
pub mod regional_capabilities_service;
#[cfg(test)]
mod regional_capabilities_service_tests;
pub mod switches;
#[cfg(test)]
mod test_support;
pub mod url_env;
