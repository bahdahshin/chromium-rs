// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/hints/hints_fetcher_factory.h`
//! and `hints_fetcher_factory.cc`.
//!
//! The C++ stores a `scoped_refptr<network::SharedURLLoaderFactory>`. The Rust
//! side takes the [`HintsFetchTransport`] that the fetcher sends through, and the
//! other dependencies of [`HintsFetcher`].

use std::rc::Rc;

use chromium_base::command_line::CommandLine;
use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::Clock;
use components_optimization_guide_s1::optimization_guide_logger::OptimizationGuideLogger;
use components_prefs_s2::pref_service::PrefService;
use third_party_api::icu::Idna;
use url_s2::gurl::GURL;

use crate::hints_fetcher::{HintsFetchTransport, HintsFetcher, HintsFetcherConfig};

/// `HintsFetcherFactory`. It holds what each [`HintsFetcher`] needs, and
/// builds one per call of [`Self::build_instance`].
#[derive(Clone)]
pub struct HintsFetcherFactory {
    /// `url_loader_factory_`.
    transport: Rc<dyn HintsFetchTransport>,
    /// `optimization_guide_service_url_`.
    optimization_guide_service_url: GURL,
    /// `pref_service_`.
    pref_service: Rc<PrefService>,
    /// The dependencies that the C++ gets from its globals, kept here so that
    /// [`HintsFetcher`] has no globals.
    shared: SharedDependencies,
}

/// The dependencies that every [`HintsFetcher`] built by the factory gets.
#[derive(Clone)]
pub struct SharedDependencies {
    /// `features::GetOptimizationGuideServiceAPIKey()`, or empty.
    pub api_key: String,
    /// The command line of the process.
    pub command_line: CommandLine,
    /// Whether the platform is ChromeOS, for the origin info.
    pub is_chromeos: bool,
    /// The clock, which the C++ gets from `base::DefaultClock`.
    pub clock: Rc<dyn Clock>,
    /// The histograms, which the C++ records into globally.
    pub histograms: Histograms,
    /// The feature list, which the C++ reads from the global `FeatureList`.
    pub feature_list: Rc<FeatureList>,
    /// The IDNA converter for host canonicalization.
    pub idna: Rc<dyn Idna>,
}

impl HintsFetcherFactory {
    /// `HintsFetcherFactory(url_loader_factory, optimization_guide_service_url,
    /// pref_service)`.
    pub fn new(
        transport: Rc<dyn HintsFetchTransport>,
        optimization_guide_service_url: GURL,
        pref_service: Rc<PrefService>,
        shared: SharedDependencies,
    ) -> Self {
        Self {
            transport,
            optimization_guide_service_url,
            pref_service,
            shared,
        }
    }

    /// `BuildInstance(optimization_guide_logger)`. Gives `None` where the C++
    /// `CHECK` in [`HintsFetcher::new`] would fail: the URL is not HTTPS and the
    /// get-hints URL switch is not set.
    pub fn build_instance(
        &self,
        logger: Option<Rc<OptimizationGuideLogger>>,
    ) -> Option<HintsFetcher> {
        HintsFetcher::new(HintsFetcherConfig {
            transport: self.transport.clone(),
            optimization_guide_service_url: self.optimization_guide_service_url.clone(),
            pref_service: self.pref_service.clone(),
            optimization_guide_logger: logger,
            shared: self.shared.clone(),
        })
    }

    /// `OverrideOptimizationGuideServiceUrlForTesting(url)`.
    pub fn override_optimization_guide_service_url_for_testing(&mut self, url: GURL) {
        self.optimization_guide_service_url = url;
    }
}
