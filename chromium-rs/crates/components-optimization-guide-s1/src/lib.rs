// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the parts of Chromium's optimization guide, commerce and metrics
//! code that this slice covers.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/optimization_guide/content/browser/autofill_annotations_provider.h`,
//!   `.cc`: [`autofill_annotations_provider`].
//! - `components/optimization_guide/core/feature_registry/feature_keys.h`, `.cc`:
//!   [`feature_keys`].
//! - `components/optimization_guide/core/filters/hints_component_info.h`:
//!   [`hints_component_info`].
//! - `components/optimization_guide/core/hints/prefs.h`, `.cc`: [`hints_prefs`].
//! - `components/optimization_guide/core/model_execution/on_device_model_names.h`,
//!   `.cc`: [`on_device_model_names`].
//! - `components/optimization_guide/core/model_execution/on_device_prefs.h`, `.cc`:
//!   [`on_device_prefs`].
//! - `components/optimization_guide/core/optimization_guide_logger.h`, `.cc`:
//!   [`optimization_guide_logger`].
//! - `components/commerce/core/commerce_constants.h`: [`commerce_constants`].
//! - `components/commerce/core/pref_names.h`: [`commerce_pref_names`].
//! - `components/commerce/core/subscriptions/commerce_subscription.h`, `.cc`:
//!   [`commerce_subscription`].
//! - `components/commerce/core/subscriptions/subscriptions_observer.h`:
//!   [`subscriptions_observer`].
//! - `components/metrics/metrics_features.h`, `.cc`: [`metrics_features`].
//! - `components/metrics/metrics_switches.h`, `.cc`: [`metrics_switches`].
//! - `components/metrics/profile_metrics_service.h`, `.cc`:
//!   [`profile_metrics_service`].
//! - `components/metrics/startup_visibility.h`: [`startup_visibility`].
//!
//! ## Not ported
//!
//! Nothing in the listed files is left out. The C++ `DVLOG` lines are left out,
//! as all logging is. The Android-only features and preference names are here on
//! every platform, and nothing reads them except on Android.
//!
//! ## Tests not ported
//!
//! Every `TEST` and `TEST_F` of these files is ported:
//!
//! - `components/metrics/metrics_features_unittest.cc`: 1 test, in
//!   [`metrics_features`].
//! - `components/metrics/profile_metrics_service_unittest.cc`: 5 tests, in
//!   [`profile_metrics_service`].
//! - `components/optimization_guide/core/optimization_guide_logger_unittest.cc`:
//!   1 test, in [`optimization_guide_logger`].
//!
//! ## Differences from the C++
//!
//! - Process-wide state is passed in. `CommandLine::ForCurrentProcess()` does not
//!   exist here, so [`metrics_switches`] takes the command line. The logger's
//!   `GetInstance` is one per thread and reads the command line on its first call.
//! - Histograms are recorded in a [`chromium_base::metrics::Histograms`] that the
//!   caller passes in. Exact linear samples at or above the limit are recorded at
//!   the limit, and a negative one as 0. The two-argument
//!   `UmaHistogramEnumeration` has no `kMaxValue` to read, so it records the
//!   sample as it is; `uma_histogram_enumeration_with_max` takes the maximum and
//!   gives the C++ clamp. Custom times are recorded in
//!   milliseconds, without the bucket limits. The histogram test checks that no
//!   suffixed histogram exists by naming the suffixes, since the stand-in cannot
//!   list names.
//! - [`metrics_features`]: the stand-in `FeatureList` has no runtime mutability.
//!   [`metrics_features::RuntimeMutableFeatures`] records which features are
//!   runtime mutable. The observer callback only logs, so it is a no-op.
//! - The logger's messages are bytes (`Vec<u8>`), as C++ `std::string` is, and
//!   a GURL is written as its possibly invalid spec. The current time is read
//!   from the system clock. A message's file and line are those of the Rust call
//!   site, given by [`optimization_guide_logger!`].
//! - [`autofill_annotations_provider`]: `RenderFrameHost` and
//!   `ConvertAIPageContentToProtoSession` are type parameters of the trait, as
//!   they have no port here. The provider is stored in the `WebContents` user
//!   data, keyed by a `TypeId`.
//! - [`on_device_prefs::GenAILocalFoundationalModelEnterprisePolicySettings`] is a
//!   newtype over the stored number, so a value that is not listed is kept. A
//!   component key in [`on_device_model_names`] is bytes.
//! - [`hints_component_info::HintsComponentInfo`] takes the `Version` of
//!   `components-update-client-s1` and a `PathBuf`.
//! - [`commerce_subscription`]: the C++ field `type` is `subscription_type`, since
//!   `type` is a Rust keyword. The strings of a subscription are `String`s, and
//!   the conversion functions take bytes. `long` is `i64`.
//! - Feature names are the strings that `BASE_FEATURE` uses. The C++ `kName`
//!   constants are `NAME` here, and enumerators keep their numbers.

pub mod autofill_annotations_provider;
pub mod commerce_constants;
pub mod commerce_pref_names;
pub mod commerce_subscription;
pub mod feature_keys;
pub mod hints_component_info;
pub mod hints_prefs;
pub mod metrics_features;
pub mod metrics_switches;
pub mod on_device_model_names;
pub mod on_device_prefs;
pub mod optimization_guide_logger;
pub mod profile_metrics_service;
pub mod startup_visibility;
pub mod subscriptions_observer;
