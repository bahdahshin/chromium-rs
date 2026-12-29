// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The fixture of the cookie tests: the URL functions without IDNA, a small
//! public suffix list, default features and a fixed clock.

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::Time;
use net_base_s1::registry_controlled_domain::RuleList;
use net_cookies_s1::cookie_util::CookieEnv;
use third_party_api::icu::Idna;
use url_parse_s1::Url;

/// IDNA without ICU: no host that is not ASCII can be converted.
struct NoIdna;

impl Idna for NoIdna {
    fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
        None
    }
}

/// The state that a `CookieEnv` borrows.
pub struct Fixture {
    pub features: FeatureList,
    pub histograms: Histograms,
    pub now: Time,
    deps: Url<'static>,
    idna: NoIdna,
    suffixes: RuleList,
    should_record: Box<dyn Fn() -> bool>,
}

impl Fixture {
    /// A fixture whose clock reads `now`.
    pub fn new(now: Time) -> Self {
        Self {
            features: FeatureList::default(),
            histograms: Histograms::default(),
            now,
            deps: Url::default(),
            idna: NoIdna,
            suffixes: RuleList::new(&["com", "net", "org", "uk", "gov.uk", "de", "vu"], &[]),
            should_record: Box::new(|| true),
        }
    }

    /// The environment that the code under test receives.
    pub fn env(&self) -> CookieEnv<'_, Url<'static>> {
        CookieEnv {
            deps: &self.deps,
            idna: &self.idna,
            suffixes: &self.suffixes,
            features: &self.features,
            now: self.now,
            histograms: &self.histograms,
            should_record_subsampled: &*self.should_record,
        }
    }
}
