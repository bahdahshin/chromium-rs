// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the tests of `components/regional_capabilities/regional_capabilities_service_unittest.cc`
//! that need neither a `PrefService` nor the prepopulated search engines. The
//! `ClientIsInSearchEngineChoiceScreenRegionTest` cases are here. The other
//! cases of that file are not ported, see the crate documentation.

use chromium_base::feature::FeatureList;
use components_prefs_s1::country_codes::CountryId;

use crate::regional_capabilities_service::{
    is_in_any_search_engine_choice_screen_region_for_client, Client, CountryIdCallback,
};

/// The test client of the C++ `AsyncRegionalCapabilitiesServiceClient`. The
/// fetched country is given to the callback at once if it is set, or on the
/// next `set_fetched_country`.
struct AsyncTestClient {
    fallback_country_id: CountryId,
    variations_latest_country_id: CountryId,
    fetched_country_id: Option<CountryId>,
    cached_country_id_callback: Option<CountryIdCallback>,
}

impl AsyncTestClient {
    fn new(fallback_country_id: CountryId) -> Self {
        Self {
            fallback_country_id,
            variations_latest_country_id: CountryId::default(),
            fetched_country_id: None,
            cached_country_id_callback: None,
        }
    }

    /// `SetFetchedCountry`: sets the country and runs the callback that waits
    /// for it, if any.
    fn set_fetched_country(&mut self, fetched_country_id: Option<CountryId>) {
        self.fetched_country_id = fetched_country_id;
        if let (Some(callback), Some(country_id)) =
            (self.cached_country_id_callback.take(), fetched_country_id)
        {
            callback(country_id);
        }
    }
}

impl Client for AsyncTestClient {
    fn get_variations_latest_country_id(&mut self) -> CountryId {
        self.variations_latest_country_id
    }

    fn get_fallback_country_id(&mut self) -> CountryId {
        self.fallback_country_id
    }

    fn fetch_country_id(&mut self, country_id_fetched_callback: CountryIdCallback) {
        assert!(
            self.cached_country_id_callback.is_none(),
            "Test setup error"
        );
        match self.fetched_country_id {
            Some(country_id) => country_id_fetched_callback(country_id),
            None => self.cached_country_id_callback = Some(country_id_fetched_callback),
        }
    }
}

#[test]
fn client_is_in_search_engine_choice_screen_region_fetched_country_in_region() {
    let mut client = AsyncTestClient::new(CountryId::default());
    client.set_fetched_country(Some(CountryId::new("FR")));
    assert!(is_in_any_search_engine_choice_screen_region_for_client(
        &mut client,
        &FeatureList::default()
    ));
}

#[test]
fn client_is_in_search_engine_choice_screen_region_fetched_country_not_in_region() {
    let mut client = AsyncTestClient::new(CountryId::default());
    client.set_fetched_country(Some(CountryId::new("US")));
    assert!(!is_in_any_search_engine_choice_screen_region_for_client(
        &mut client,
        &FeatureList::default()
    ));
}

#[test]
fn client_is_in_search_engine_choice_screen_region_fallback_country_in_region() {
    let mut client = AsyncTestClient::new(CountryId::new("FR"));
    assert!(is_in_any_search_engine_choice_screen_region_for_client(
        &mut client,
        &FeatureList::default()
    ));
}

#[test]
fn client_is_in_search_engine_choice_screen_region_fallback_country_not_in_region() {
    let mut client = AsyncTestClient::new(CountryId::new("US"));
    assert!(!is_in_any_search_engine_choice_screen_region_for_client(
        &mut client,
        &FeatureList::default()
    ));
}
