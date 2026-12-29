// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/data_model/payments/autofill_offer_data.{h,cc}`.
//!
//! The C++ `IsEligibleForOrigin` uses the global URL parser, IDNA support and
//! public suffix list. Here they come in a [`UrlEnv`], and the public suffix
//! extensions are empty, as the C++ call passes `{}`.
//!
//! The setters that the C++ compiles only for unit tests (`#ifdef UNIT_TEST`)
//! are plain methods here.

use std::cmp::Ordering;

use chromium_base::time::Time;
use components_regional_capabilities_s1::affiliation_utils::{
    is_extended_public_suffix_domain_match, PslExtensions,
};
use components_regional_capabilities_s1::url_env::UrlEnv;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use crate::autofill_clock::system_time_now;

/// Server-driven strings for certain Offer UI elements.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DisplayStrings {
    /// Explains the value of the offer, for example "5% off on shoes. Up to
    /// $50.".
    pub value_prop_text: String,
    /// A message implying or linking to additional details, usually "See
    /// details" or "Terms apply".
    pub see_details_text: String,
    /// Instructs the user how to redeem the offer.
    pub usage_instructions_text: String,
}

/// `AutofillOfferData::OfferType`: the specific type of offer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OfferType {
    /// Default value, should not be used.
    #[default]
    Unknown,
    /// Google Wallet direct offer.
    WalletDirectOffer,
}

/// `AutofillOfferData`: an offer for certain merchants. Offers are redeemable
/// with autofillable promo codes. Merchants are determined by
/// `merchant_origins`.
#[derive(Clone, Debug, Default)]
pub struct AutofillOfferData {
    offer_type: OfferType,
    offer_id: String,
    expiry: Time,
    issue_time: Time,
    offer_details_url: GURL,
    merchant_origins: Vec<GURL>,
    display_strings: DisplayStrings,
    offer_short_title: String,
    promo_code: String,
    issuer_name: String,
}

/// Returns -1, 0 or 1, the sign of the comparison.
fn sign(ordering: Ordering) -> i32 {
    match ordering {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}

impl AutofillOfferData {
    /// Constructs an `AutofillOfferData` for a Google Wallet direct offer. The
    /// C++ constructor takes the same nine values, in the same order.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        offer_id: String,
        expiry: Time,
        merchant_origins: Vec<GURL>,
        offer_details_url: GURL,
        display_strings: DisplayStrings,
        promo_code: String,
        offer_short_title: String,
        issue_time: Time,
        issuer_name: String,
    ) -> Self {
        Self {
            offer_type: OfferType::WalletDirectOffer,
            offer_id,
            expiry,
            issue_time,
            offer_details_url,
            merchant_origins,
            display_strings,
            offer_short_title,
            promo_code,
            issuer_name,
        }
    }

    /// Compares two offers by their member fields. Returns 0 if they are the
    /// same. Otherwise returns the sign of the comparison of the first field
    /// that differs. The merchant origins are compared after sorting, so their
    /// order does not matter.
    pub fn compare(&self, other: &AutofillOfferData) -> i32 {
        let comparison = self.offer_id.cmp(&other.offer_id);
        if comparison != Ordering::Equal {
            return sign(comparison);
        }
        let comparison = self.offer_short_title.cmp(&other.offer_short_title);
        if comparison != Ordering::Equal {
            return sign(comparison);
        }
        if self.expiry < other.expiry {
            return -1;
        }
        if self.expiry > other.expiry {
            return 1;
        }
        if self.issue_time < other.issue_time {
            return -1;
        }
        if self.issue_time > other.issue_time {
            return 1;
        }
        let comparison = self
            .offer_details_url
            .spec()
            .cmp(other.offer_details_url.spec());
        if comparison != Ordering::Equal {
            return sign(comparison);
        }
        let mut merchant_origins = self.merchant_origins.clone();
        let mut other_merchant_origins = other.merchant_origins.clone();
        merchant_origins.sort();
        other_merchant_origins.sort();
        match merchant_origins.cmp(&other_merchant_origins) {
            Ordering::Less => return -1,
            Ordering::Greater => return 1,
            Ordering::Equal => {}
        }
        let comparison = self.promo_code.cmp(&other.promo_code);
        if comparison != Ordering::Equal {
            return sign(comparison);
        }
        let comparison = self
            .display_strings
            .value_prop_text
            .cmp(&other.display_strings.value_prop_text);
        if comparison != Ordering::Equal {
            return sign(comparison);
        }
        let comparison = self
            .display_strings
            .see_details_text
            .cmp(&other.display_strings.see_details_text);
        if comparison != Ordering::Equal {
            return sign(comparison);
        }
        let comparison = self
            .display_strings
            .usage_instructions_text
            .cmp(&other.display_strings.usage_instructions_text);
        if comparison != Ordering::Equal {
            return sign(comparison);
        }
        sign(self.issuer_name.cmp(&other.issuer_name))
    }

    /// Returns true if the offer is not expired.
    pub fn is_active(&self) -> bool {
        self.expiry > system_time_now()
    }

    /// Returns true if `origin` is non-opaque and has the same eTLD+1 as one of
    /// the `merchant_origins`. For example, a merchant origin of
    /// `https://store.example.com/` matches `https://example.com/` and
    /// `https://www.example.com/`, but not `https://notexample.com/`. This is
    /// the same matching as for loyalty cards.
    pub fn is_eligible_for_origin(&self, env: &UrlEnv, origin: &Origin) -> bool {
        if origin.opaque() {
            return false;
        }
        let origin_url = origin.get_url(&env.url());
        let no_extensions = PslExtensions::new();
        self.merchant_origins.iter().any(|merchant_origin| {
            is_extended_public_suffix_domain_match(
                env,
                merchant_origin,
                &origin_url,
                &no_extensions,
            )
        })
    }

    /// The `offer_type` getter.
    pub fn offer_type(&self) -> OfferType {
        self.offer_type
    }

    /// The `offer_id` getter.
    pub fn offer_id(&self) -> &str {
        &self.offer_id
    }

    /// The `expiry` getter.
    pub fn expiry(&self) -> Time {
        self.expiry
    }

    /// The `issue_time` getter. The time is null when it is unknown.
    pub fn issue_time(&self) -> Time {
        self.issue_time
    }

    /// The `merchant_origins` getter.
    pub fn merchant_origins(&self) -> &[GURL] {
        &self.merchant_origins
    }

    /// The `offer_details_url` getter.
    pub fn offer_details_url(&self) -> &GURL {
        &self.offer_details_url
    }

    /// The `display_strings` getter.
    pub fn display_strings(&self) -> &DisplayStrings {
        &self.display_strings
    }

    /// The `offer_short_title` getter.
    pub fn offer_short_title(&self) -> &str {
        &self.offer_short_title
    }

    /// The `promo_code` getter.
    pub fn promo_code(&self) -> &str {
        &self.promo_code
    }

    /// The `issuer_name` getter.
    pub fn issuer_name(&self) -> &str {
        &self.issuer_name
    }

    /// `SetOfferIdForTesting`.
    pub fn set_offer_id_for_testing(&mut self, offer_id: String) {
        self.offer_id = offer_id;
    }

    /// `SetMerchantOriginForTesting`.
    pub fn set_merchant_origin_for_testing(&mut self, merchant_origins: &[GURL]) {
        self.merchant_origins = merchant_origins.to_vec();
    }

    /// `SetPromoCode`.
    pub fn set_promo_code(&mut self, promo_code: &str) {
        self.promo_code = promo_code.to_owned();
    }

    /// `SetValuePropTextInDisplayStrings`.
    pub fn set_value_prop_text_in_display_strings(&mut self, value_prop_text: &str) {
        self.display_strings.value_prop_text = value_prop_text.to_owned();
    }

    /// `SetOfferDetailsUrl`.
    pub fn set_offer_details_url(&mut self, offer_details_url: &GURL) {
        self.offer_details_url = offer_details_url.clone();
    }
}

impl PartialEq for AutofillOfferData {
    /// `operator==`: the same as `Compare() == 0`.
    fn eq(&self, other: &AutofillOfferData) -> bool {
        self.compare(other) == 0
    }
}

impl Eq for AutofillOfferData {}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;
    use net_base_s1::registry_controlled_domain::RuleList;
    use third_party_api::icu::Idna;

    use crate::autofill_clock::AutofillClock;

    /// IDNA support for the tests, whose host names are ASCII.
    struct NoIdna;

    impl Idna for NoIdna {
        fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
            None
        }
    }

    /// `test::GetPromoCodeOfferData()` from `autofill_test_util.cc`.
    fn get_promo_code_offer_data(
        env: &UrlEnv,
        origin: GURL,
        is_expired: bool,
        offer_id: &str,
    ) -> AutofillOfferData {
        // Sets the expiry to be later if not expired, or earlier if expired.
        let expiry = if is_expired {
            AutofillClock::now() - TimeDelta::from_days(1)
        } else {
            AutofillClock::now() + TimeDelta::from_days(35)
        };
        let display_strings = DisplayStrings {
            value_prop_text: "5% off on shoes. Up to $50.".to_owned(),
            see_details_text: "See details".to_owned(),
            usage_instructions_text: "Click the promo code field at checkout to autofill it."
                .to_owned(),
        };
        AutofillOfferData::new(
            offer_id.to_owned(),
            expiry,
            vec![origin],
            env.gurl(b"https://pay.google.com"),
            display_strings,
            "5PCTOFFSHOES".to_owned(),
            "5% off on shoes.".to_owned(),
            Time::default(),
            "Shoe Store".to_owned(),
        )
    }

    /// The public suffix list of the tests. The C++ tests use the whole list;
    /// these two rules cover the domains that the tests use.
    fn suffixes() -> RuleList {
        RuleList::new(&["com", "org"], &[])
    }

    #[test]
    fn is_eligible_for_origin_matches_same_domain() {
        let idna = NoIdna;
        let rules = suffixes();
        let env = UrlEnv::new(&idna, &rules);
        let offer =
            get_promo_code_offer_data(&env, env.gurl(b"https://example.com/"), false, "offer");
        let origin = |url: &str| Origin::create(&env.url(), &env.gurl(url.as_bytes()));
        assert!(offer.is_eligible_for_origin(&env, &origin("https://example.com/")));
        assert!(offer.is_eligible_for_origin(&env, &origin("https://example.com/shop?item=1#top")));
        assert!(offer.is_eligible_for_origin(&env, &origin("http://example.com/")));
        assert!(offer.is_eligible_for_origin(&env, &origin("https://www.example.com/")));
        assert!(offer.is_eligible_for_origin(&env, &origin("https://store.example.com/shop")));
        assert!(offer.is_eligible_for_origin(&env, &origin("https://a.b.example.com/")));
        assert!(offer.is_eligible_for_origin(
            &env,
            &origin("blob:https://example.com/550e8400-e29b-41d4-a716-446655440000")
        ));
        assert!(!offer.is_eligible_for_origin(&env, &origin("https://notexample.com/")));
        assert!(!offer.is_eligible_for_origin(&env, &origin("https://example.com.evil.com/")));
        assert!(!offer.is_eligible_for_origin(&env, &origin("https://example.org/")));
    }

    #[test]
    fn is_eligible_for_origin_subdomain_matches_parent_and_siblings() {
        let idna = NoIdna;
        let rules = suffixes();
        let env = UrlEnv::new(&idna, &rules);
        let offer = get_promo_code_offer_data(
            &env,
            env.gurl(b"https://store.example.com/"),
            false,
            "offer",
        );
        let origin = |url: &str| Origin::create(&env.url(), &env.gurl(url.as_bytes()));
        assert!(offer.is_eligible_for_origin(&env, &origin("https://store.example.com/shop")));
        assert!(offer.is_eligible_for_origin(&env, &origin("https://example.com/")));
        assert!(offer.is_eligible_for_origin(&env, &origin("https://www.example.com/")));
        assert!(!offer.is_eligible_for_origin(&env, &origin("https://notexample.com/")));
    }

    #[test]
    fn is_eligible_for_origin_rejects_opaque_and_file_origins() {
        let idna = NoIdna;
        let rules = suffixes();
        let env = UrlEnv::new(&idna, &rules);
        let offer =
            get_promo_code_offer_data(&env, env.gurl(b"https://www.example.com/"), false, "offer");
        let origin = |url: &str| Origin::create(&env.url(), &env.gurl(url.as_bytes()));
        let example_origin = origin("https://www.example.com/shop");
        assert!(!offer.is_eligible_for_origin(&env, &example_origin.derive_new_opaque_origin()));
        assert!(!offer.is_eligible_for_origin(&env, &Origin::new()));
        assert!(!offer.is_eligible_for_origin(&env, &origin("file://www.example.com/shop.html")));
        assert!(!offer.is_eligible_for_origin(
            &env,
            &origin("blob:null/550e8400-e29b-41d4-a716-446655440000")
        ));
    }

    #[test]
    fn is_eligible_for_origin_with_empty_merchant_origins() {
        let idna = NoIdna;
        let rules = suffixes();
        let env = UrlEnv::new(&idna, &rules);
        let mut offer =
            get_promo_code_offer_data(&env, env.gurl(b"https://www.example.com/"), false, "offer");
        offer.set_merchant_origin_for_testing(&[]);
        let origin = Origin::create(&env.url(), &env.gurl(b"https://www.example.com/"));
        assert!(!offer.is_eligible_for_origin(&env, &origin));
    }
}
