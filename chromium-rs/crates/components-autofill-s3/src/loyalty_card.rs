// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/data_model/valuables/loyalty_card.h`
//! and `.cc`.

use chromium_base::time::Time;
use components_autofill_s1::valuable_types::{ValuableId, ValuableMetadata};
use components_regional_capabilities_s1::affiliation_utils::{
    is_extended_public_suffix_domain_match, PslExtensions,
};
use components_regional_capabilities_s1::url_env::UrlEnv;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// A loyalty card of the user, for example a rewards card of a shop.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LoyaltyCard {
    // A unique identifier coming from the server, which is used as a primary
    // key for storing loyalty cards in the database.
    id: ValuableId,
    // The merchant name e.g. "Deutsche Bahn".
    merchant_name: String,
    // The loyalty card program name e.g. "BahnBonus".
    program_name: String,
    // The logo icon URL.
    program_logo: GURL,
    // The loyalty card text code.
    loyalty_card_number: String,
    // The list of merchant domains associated to this card.
    merchant_domains: Vec<GURL>,
    // The server-provided URL to view this pass in Google Wallet. Either empty
    // or a valid Wallet management URL.
    pass_view_url: GURL,
    // Metadata for this loyalty card.
    valuable_metadata: ValuableMetadata,
}

/// `LoyaltyCard::AffiliationCategory`.
///
/// A loyalty card is considered `Affiliated` with a specific non-opaque origin
/// if any of its merchant domains match the origin.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AffiliationCategory {
    #[default]
    NonAffiliated = 0,
    Affiliated = 1,
}

impl AffiliationCategory {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Affiliated;
}

impl LoyaltyCard {
    /// Creates a loyalty card. Its metadata gets the same id.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: ValuableId,
        merchant_name: String,
        program_name: String,
        program_logo: GURL,
        loyalty_card_number: String,
        merchant_domains: Vec<GURL>,
        use_date: Time,
        use_count: i64,
    ) -> Self {
        let valuable_metadata = ValuableMetadata::new(id.clone(), use_date, use_count);
        Self {
            id,
            merchant_name,
            program_name,
            program_logo,
            loyalty_card_number,
            merchant_domains,
            pass_view_url: GURL::default(),
            valuable_metadata,
        }
    }

    /// `id()`.
    pub fn id(&self) -> &ValuableId {
        &self.id
    }

    /// `set_id()`.
    pub fn set_id(&mut self, id: ValuableId) {
        self.id = id;
    }

    /// `merchant_name()`.
    pub fn merchant_name(&self) -> &str {
        &self.merchant_name
    }

    /// `set_merchant_name()`.
    pub fn set_merchant_name(&mut self, merchant_name: &str) {
        self.merchant_name = merchant_name.to_string();
    }

    /// `program_name()`.
    pub fn program_name(&self) -> &str {
        &self.program_name
    }

    /// `set_program_name()`.
    pub fn set_program_name(&mut self, program_name: &str) {
        self.program_name = program_name.to_string();
    }

    /// `program_logo()`.
    pub fn program_logo(&self) -> &GURL {
        &self.program_logo
    }

    /// `set_program_logo()`.
    pub fn set_program_logo(&mut self, program_logo: GURL) {
        self.program_logo = program_logo;
    }

    /// `loyalty_card_number()`.
    pub fn loyalty_card_number(&self) -> &str {
        &self.loyalty_card_number
    }

    /// `set_loyalty_card_number()`.
    pub fn set_loyalty_card_number(&mut self, loyalty_card_number: &str) {
        self.loyalty_card_number = loyalty_card_number.to_string();
    }

    /// `merchant_domains()`.
    pub fn merchant_domains(&self) -> &[GURL] {
        &self.merchant_domains
    }

    /// `set_merchant_domains()`.
    pub fn set_merchant_domains(&mut self, merchant_domains: Vec<GURL>) {
        self.merchant_domains = merchant_domains;
    }

    /// `pass_view_url()`.
    pub fn pass_view_url(&self) -> &GURL {
        &self.pass_view_url
    }

    /// `set_pass_view_url()`.
    pub fn set_pass_view_url(&mut self, pass_view_url: GURL) {
        self.pass_view_url = pass_view_url;
    }

    /// `use_date()`: the last time the card was used to fill a form.
    pub fn use_date(&self) -> Time {
        self.valuable_metadata.use_date
    }

    /// `use_count()`: how often the card was used to fill a form.
    pub fn use_count(&self) -> i64 {
        self.valuable_metadata.use_count
    }

    /// `metadata()`.
    pub fn metadata(&self) -> &ValuableMetadata {
        &self.valuable_metadata
    }

    /// `set_metadata()`.
    ///
    /// # Panics
    ///
    /// Panics if the id of `metadata` is not the id of this card, the `CHECK`
    /// of the C++.
    pub fn set_metadata(&mut self, metadata: ValuableMetadata) {
        assert_eq!(self.id, metadata.valuable_id);
        self.valuable_metadata = metadata;
    }

    /// Updates the last time the loyalty card was used to fill a form and
    /// increases the use count. The count saturates at `i64::MAX`.
    pub fn record_loyalty_card_used(&mut self, date: Time) {
        self.valuable_metadata.use_date = date;
        self.valuable_metadata.use_count = self.valuable_metadata.use_count.saturating_add(1);
    }

    /// Checks if this loyalty card is valid. A valid loyalty card contains a
    /// non-empty loyalty card id and a logo URL which should be either empty or
    /// valid.
    pub fn is_valid(&self) -> bool {
        !self.id.0.is_empty()
            && !self.loyalty_card_number.is_empty()
            && !self.merchant_name.is_empty()
            && (self.program_logo.is_empty() || self.program_logo.is_valid())
    }

    /// Returns whether the card is an affiliated card for `origin`, i.e.
    /// whether `origin` is non-opaque and any of its merchant domains match
    /// `origin` via extended public suffix domain matching. No extra public
    /// suffixes are used.
    pub fn get_affiliation_category(
        &self,
        env: &UrlEnv<'_>,
        origin: &Origin,
    ) -> AffiliationCategory {
        if origin.opaque() || self.merchant_domains.is_empty() {
            return AffiliationCategory::NonAffiliated;
        }
        let origin_url = origin.get_url(&env.url());
        let psl_extensions = PslExtensions::new();
        let has_affiliated_domain = self.merchant_domains.iter().any(|merchant_url| {
            is_extended_public_suffix_domain_match(env, merchant_url, &origin_url, &psl_extensions)
        });
        if has_affiliated_domain {
            AffiliationCategory::Affiliated
        } else {
            AffiliationCategory::NonAffiliated
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;
    use net_base_s1::registry_controlled_domain::RuleList;
    use third_party_api::icu::Idna;

    /// Returns the host as it is. The C++ tests use the real IDNA tables, which
    /// this crate does not have. The hosts the tests use are ASCII.
    struct AsciiIdna;

    impl Idna for AsciiIdna {
        fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
            Some(host.to_vec())
        }
    }

    fn suffixes() -> RuleList {
        RuleList::new(&["com", "org", "example"], &[])
    }

    /// `test::CreateLoyaltyCard()` of `valuables_data_test_util.cc`.
    fn create_loyalty_card() -> LoyaltyCard {
        LoyaltyCard::new(
            ValuableId("loyalty_card_id_1".to_string()),
            "Deutsche Bahn".to_string(),
            "BahnBonus".to_string(),
            url_parse_s1::gurl("https://empty.url.com"),
            "1234".to_string(),
            vec![url_parse_s1::gurl("https://domain.example")],
            Time::default(),
            0,
        )
    }

    /// `test::CreateLoyaltyCard2()` of `valuables_data_test_util.cc`.
    fn create_loyalty_card2() -> LoyaltyCard {
        LoyaltyCard::new(
            ValuableId("loyalty_card_id_2".to_string()),
            "Lidl".to_string(),
            "CustomerCard".to_string(),
            url_parse_s1::gurl("https://empty.url.com"),
            "4321".to_string(),
            vec![url_parse_s1::gurl("https://domain.example")],
            Time::default(),
            0,
        )
    }

    #[test]
    fn is_valid() {
        let mut card = create_loyalty_card();
        assert!(card.is_valid());
        card.set_id(ValuableId(String::new()));
        assert!(!card.is_valid());
        card.set_id(ValuableId("123".to_string()));
        assert!(card.is_valid());
        card.set_loyalty_card_number("");
        assert!(!card.is_valid());
        card.set_loyalty_card_number("123456");
        assert!(card.is_valid());
        card.set_merchant_name("");
        assert!(!card.is_valid());
        card.set_merchant_name("Merchant");
        assert!(card.is_valid());
        card.set_program_logo(url_parse_s1::gurl("http:://google.com"));
        assert!(!card.is_valid());
    }

    #[test]
    fn get_affiliation_category() {
        let idna = AsciiIdna;
        let rules = suffixes();
        let env = UrlEnv::new(&idna, &rules);
        let make_origin = |url: &str| Origin::create(&env.url(), &env.gurl(url.as_bytes()));
        let mut card = create_loyalty_card();
        card.set_merchant_domains(vec![env.gurl(b"https://merchant.com")]);
        let merchant_origin = make_origin("https://merchant.com");
        use AffiliationCategory::{Affiliated, NonAffiliated};
        assert_eq!(
            card.get_affiliation_category(&env, &merchant_origin),
            Affiliated
        );
        assert_eq!(
            card.get_affiliation_category(&env, &make_origin("https://sub.merchant.com")),
            Affiliated
        );
        assert_eq!(
            card.get_affiliation_category(&env, &make_origin("http://merchant.com")),
            Affiliated
        );
        assert_eq!(
            card.get_affiliation_category(
                &env,
                &make_origin("blob:https://merchant.com/550e8400-e29b-41d4-a716-446655440000")
            ),
            Affiliated
        );
        assert_eq!(
            card.get_affiliation_category(&env, &make_origin("https://other.com")),
            NonAffiliated
        );
        assert_eq!(
            card.get_affiliation_category(&env, &Origin::new()),
            NonAffiliated
        );
        assert_eq!(
            card.get_affiliation_category(&env, &merchant_origin.derive_new_opaque_origin()),
            NonAffiliated
        );
        assert_eq!(
            card.get_affiliation_category(&env, &make_origin("file://merchant.com/page.html")),
            NonAffiliated
        );
        assert_eq!(
            card.get_affiliation_category(
                &env,
                &make_origin("blob:null/550e8400-e29b-41d4-a716-446655440000")
            ),
            NonAffiliated
        );
    }

    #[test]
    fn equality() {
        let card1 = create_loyalty_card();
        assert_eq!(card1, create_loyalty_card());
        assert_ne!(card1, create_loyalty_card2());
    }

    #[test]
    fn record_loyalty_card_used() {
        let mut card = create_loyalty_card();
        let initial_count = card.use_count();
        let time = Time::default() + TimeDelta::from_secs(5);
        card.record_loyalty_card_used(time);
        assert_eq!(card.use_count(), initial_count + 1);
        assert_eq!(card.use_date(), time);
    }
}
