// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files:
//!
//! - `components/optimization_guide/core/hints/hints_processing_util.{h,cc}`:
//!   [`hints_processing_util`].
//! - `components/optimization_guide/core/hints/hints_fetcher.{h,cc}`:
//!   [`hints_fetcher`].
//! - `components/optimization_guide/core/hints/hints_fetcher_factory.{h,cc}`:
//!   [`hints_fetcher_factory`].
//! - `components/optimization_guide/core/hints/optimization_guide_navigation_data.{h,cc}`:
//!   [`optimization_guide_navigation_data`].
//! - `components/optimization_guide/core/model_execution/model_execution_features.{h,cc}`:
//!   [`model_execution_features`].
//! - `components/optimization_guide/core/model_execution/model_execution_fetcher.{h,cc}`:
//!   [`model_execution_fetcher`].
//! - `components/optimization_guide/core/optimization_guide_permissions_util.{h,cc}`:
//!   [`optimization_guide_permissions_util`].
//! - `components/content_settings/core/browser/content_settings_observable_provider.{h,cc}`:
//!   [`content_settings_observable_provider`].
//! - `components/content_settings/core/browser/content_settings_rule.{h,cc}`:
//!   [`content_settings_rule`].
//! - `components/content_settings/core/common/content_settings_rules.{h,cc}`:
//!   [`content_settings_rules`], which re-exports the types that
//!   `services-network-s8` already ports.
//! - `chromeos/ash/components/login/auth/public/session_auth_factors.{h,cc}`:
//!   [`session_auth_factors`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `ukm::builders::OptimizationGuide` (generated code, `services/metrics/public/cpp/ukm_builders.h`).
//!   [`optimization_guide_navigation_data`] takes an
//!   [`OptimizationGuideUkmRecorder`](optimization_guide_navigation_data::OptimizationGuideUkmRecorder)
//!   that records the metrics instead.
//! - `unified_consent::UrlKeyedDataCollectionConsentHelper`
//!   (`components/unified_consent/url_keyed_data_collection_consent_helper.h`).
//!   [`optimization_guide_permissions_util`] takes an
//!   [`AnonymizedDataCollectionConsent`](optimization_guide_permissions_util::AnonymizedDataCollectionConsent).
//! - `network::SimpleURLLoader` and `variations::CreateSimpleURLLoaderWithVariationsHeader`.
//!   [`hints_fetcher`] sends through the
//!   [`HintsFetchTransport`](hints_fetcher::HintsFetchTransport) trait, which the
//!   caller implements.
//! - `net::DefineNetworkTrafficAnnotation`. It only gives metadata for the
//!   network stack, and it has no runtime effect here.
//! - `base::DefaultClock::GetInstance()`. The callers pass the clock.
//! - `features::GetOptimizationGuideServiceAPIKey()`. The caller passes the key.
//!
//! ## Tests not ported
//!
//! None. Every `TEST` and `TEST_P` of the C++ unit tests has a `#[test]` here,
//! with the same inputs and expected values. The 22 cases of
//! `hints_fetcher_unittest.cc` run with `persist_hints_to_disk` both on and off,
//! as the C++ `INSTANTIATE_TEST_SUITE_P` does.
//!
//! ## Differences from the C++
//!
//! - Process globals are parameters. The `FeatureList`, the
//!   `CommandLine`, the `Histograms`, the clock, the IDNA converter and the
//!   API key are passed in, through [`hints_fetcher::HintsFetcherConfig`] and
//!   [`hints_fetcher_factory::SharedDependencies`].
//! - `HintsFetcher` keeps its state in an `Rc<RefCell<_>>`, and its completion
//!   holds a `Weak` to it. A transport must call back later, not from within
//!   `start`.
//! - `HintsFetcher::new` gives `None` where the C++ `CHECK` fails: the URL is
//!   not HTTPS and the get-hints URL switch is not set. The factory's
//!   `build_instance` does the same.
//! - When the API key is empty, the API key header is left out. The C++ asserts
//!   that the key is not empty. The C++ `DCHECK_GT` on the optimization types is
//!   not ported; the empty-types case is handled as a separate branch, as in C++.
//! - Histogram samples are recorded through `Histograms::record`. Enum values
//!   are recorded as their numbers, and times as milliseconds.
//! - `base::PersistentHash` is not in `chromium-base`. It is ported as
//!   `persistent_hash` in [`hints_processing_util`], checked against the
//!   SuperFastHash of `base/third_party/superfasthash`.
//! - `OptimizationGuideNavigationData` is held in an `Rc<RefCell<_>>`. Its UKM is
//!   recorded when the last handle is dropped, as the C++ destructor does.
//! - `ModelExecutionFetcher` has an associated `IdentityManager` type, and it
//!   takes the request metadata already serialized, since the Rust `Message`
//!   trait is not object safe.
//! - `HintsFetcher` times the fetch with `Clock::now_ticks` of the clock it
//!   was given. The C++ uses `base::TimeTicks::Now()`, and `chromium-base` has
//!   no such source of ticks.
//! - `ObservableProvider` keeps its own list of weak observers. The
//!   `ObserverList` of `chromium-base` has no `clear`.
//! - An observer of `ObservableProvider` is borrowed mutably while it is
//!   notified, so an observer that changes the same provider during the
//!   notification panics. The C++ list allows that re-entrance.
//! - `SessionAuthFactors` has two constructors, `from_keys` and `from_factors`,
//!   because the C++ class holds either the keys or the factors.
//! - `test_pref_store` is a copy of the in-memory preference store of
//!   `components-prefs-s2`. That crate keeps it in `#[cfg(test)]`, so it is not
//!   usable from this crate.

pub mod content_settings_observable_provider;
pub mod content_settings_rule;
pub mod content_settings_rules;
pub mod hints_fetcher;
pub mod hints_fetcher_factory;
pub mod hints_processing_util;
pub mod model_execution_features;
pub mod model_execution_fetcher;
pub mod optimization_guide_navigation_data;
pub mod optimization_guide_permissions_util;
pub mod session_auth_factors;
#[cfg(test)]
mod test_pref_store;
