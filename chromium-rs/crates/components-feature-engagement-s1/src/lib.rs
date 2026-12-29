// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/` directory: feature
//! engagement constants, keyed services, version strings, session IDs, search
//! engine checks, promo types, one-time tokens and device reauthentication.
//!
//! The port targets the Linux and ChromeOS builds.
//!
//! ## C++ files covered
//!
//! - `components/feature_engagement/public/feature_constants.h` and `.cc`:
//!   [`feature_constants`]
//! - `components/keyed_service/core/keyed_service.h`: [`keyed_service`]
//! - `components/version_info/version_info_with_user_agent.h` and `.cc`:
//!   [`version_info_with_user_agent`]
//! - `components/version_info/channel.h` and `version_info.h`: these only
//!   include headers of `base/version_info`, so they have no code of their own.
//! - `components/sessions/core/session_id.h` and `.cc`: [`session_id`]
//! - `components/search/search.h` and `.cc`: [`search`]
//! - `components/desktop_to_mobile_promos/promos_types.h`: [`promos_types`]
//! - `components/desktop_to_mobile_promos/features.h`: [`features`]
//! - `components/one_time_tokens/core/browser/one_time_token_type.h`:
//!   [`one_time_token_type`]
//! - `components/one_time_tokens/core/browser/one_time_token.h` and `.cc`:
//!   [`one_time_token`]
//! - `components/device_reauth/device_auth_availability_checker.h`:
//!   [`device_auth_availability_checker`]
//! - `components/device_reauth/device_reauth_metrics_util.h`:
//!   [`device_reauth_metrics_util`]
//! - `components/device_reauth/device_authenticator.h` and `.cc`:
//!   [`device_authenticator`]
//!
//! ## Not ported
//!
//! - `feature_constants`: the feature definitions and parameters that the C++
//!   builds only for Android, iOS, Windows, or Google Chrome branding. These
//!   include `kOnDeviceStorage` (iOS), the Android enums and parameters, and the
//!   search promotion (Windows). `IsOnDeviceStorageEnabled()` is ported as
//!   `false`, which is its result on Linux and ChromeOS. The C++ `ENABLE_EXTENSIONS_CORE`
//!   features are ported, as on desktop Linux builds.
//! - `device_auth_availability_checker` and `device_authenticator`: the
//!   Android-only `BiometricStatus` enum and `GetBiometricAvailabilityStatus()`.
//! - `search`: the Android branches of `IsInstantExtendedAPIEnabled()`. The
//!   feature check there is not ported; on Linux the C++ returns `true`.
//! - `features`: `features.cc` is not in this slice, but it is ported here with
//!   `features.h`, so that the promo functions and the feature names are complete.
//!   `kEnableCrossDevicePrefTracker` is defined in `sync_preferences/features.cc`,
//!   which no crate ports, so [`features::ENABLE_CROSS_DEVICE_PREF_TRACKER`] is
//!   defined here with the desktop default.
//! - `keyed_service`: the C++ destructor only deletes the object, which Rust
//!   does with `Drop`.
//!
//! ## Tests not ported
//!
//! - `components/search/search_unittest.cc`: `TemplateURLIsGoogle` tests need
//!   `TemplateURL`, `TemplateURLData` and `SearchTermsData`, which are not
//!   ported. Only `InstantExtendedAPIEnabled` is ported.
//!
//! ## Differences from the C++
//!
//! - Feature names are the C++ identifier without its leading `k`, as
//!   `BASE_FEATURE` derives them. Rust constants are named in upper case, such as
//!   `IPH_DEMO_MODE`.
//! - The C++ `base::FeatureParam<std::string>` is a `FeatureParam<&'static str>`
//!   read with `get_string`.
//! - `base::TimeTicks::Now()` and `base::Time::Now()` are not ported. The tests
//!   use fixed times.
//! - Functions that read a global in C++ take the value they need. The version
//!   numbers come from [`version_info_with_user_agent::BaseVersionInfo`], the
//!   session IDs from [`session_id::SessionIdGenerator`], and the template URL
//!   checks from [`search::TemplateUrl`] and [`search::TemplateUrlService`].
//! - Callbacks are `Box<dyn FnOnce(bool)>`.
//! - `OneTimeToken` keeps its value and sender address as bytes, because the C++
//!   `std::string` can hold any bytes. `IsPotentialOtp` takes UTF-16 code units,
//!   as `std::u16string_view` does.
//! - The C++ `EnumSet` is a `BTreeSet`.
//! - The functions in `features` take the `FeatureList` they read. In C++ that is
//!   the global list. `GetMobilePromoOnDesktopForcePromoType()` returns `None` for
//!   an integer that is not a listed value, where C++ returns an out-of-range enum.
//! - The tests of `features` put the pref-tracker feature and each test's features
//!   in one `FeatureList`, so the states they check are the ones the C++ fixture
//!   sets up.
//! - The C++ `CHECK`s in the `OneTimeToken` constructor are `assert!`s, documented
//!   under `# Panics`.

pub mod device_auth_availability_checker;
pub mod device_authenticator;
pub mod device_reauth_metrics_util;
pub mod feature_constants;
pub mod features;
pub mod keyed_service;
pub mod one_time_token;
pub mod one_time_token_type;
pub mod promos_types;
pub mod search;
pub mod session_id;
pub mod version_info_with_user_agent;
