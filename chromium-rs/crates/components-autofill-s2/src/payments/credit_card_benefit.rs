// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/data_model/payments/credit_card_benefit.h`
//! and `.cc`.

// The merchant domains are sets of tuple origins. Their nonce is None, so their
// order does not read the cell that gives Origin interior mutability.
#![allow(clippy::mutable_key_type)]

use chromium_base::time::{Time, TimeDelta};
use chromium_mojom::components::autofill::core::browser::data_model::payments::enum_types::BenefitCategory;
use components_autofill_s1::autofill_clock::AutofillClock;
use std::collections::BTreeSet;
use std::ops::Deref;
use url_s3::origin::Origin;

/// The unique identifier of a benefit. Generated in the sync server.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BenefitId(pub String);

/// The unique identifier of the credit card linked to a benefit. Zero is not a
/// valid identifier.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LinkedCardInstrumentId(pub u64);

impl LinkedCardInstrumentId {
    /// `operator bool()`: whether the identifier is set.
    pub fn is_set(self) -> bool {
        self.0 != 0
    }
}

/// `CreditCardBenefitType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CreditCardBenefitType {
    #[default]
    Unknown = 0,
    FlatRate = 1,
    Category = 2,
    Merchant = 3,
}

/// `CreditCardBenefit`: a credit-card-linked benefit, of any of the three types.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CreditCardBenefit {
    FlatRate(CreditCardFlatRateBenefit),
    Category(CreditCardCategoryBenefit),
    Merchant(CreditCardMerchantBenefit),
}

/// `GetTypeForCardBenefit()`.
pub fn get_type_for_card_benefit(benefit: &CreditCardBenefit) -> CreditCardBenefitType {
    match benefit {
        CreditCardBenefit::FlatRate(_) => CreditCardBenefitType::FlatRate,
        CreditCardBenefit::Category(_) => CreditCardBenefitType::Category,
        CreditCardBenefit::Merchant(_) => CreditCardBenefitType::Merchant,
    }
}

/// The fields shared by all benefit types. `CreditCardBenefitBase` in C++.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CreditCardBenefitBase {
    // Represents the unique identifier for this benefit. Generated in sync
    // server.
    benefit_id: BenefitId,
    // Represents the unique identifier for the credit card linked to this
    // benefit.
    linked_card_instrument_id: LinkedCardInstrumentId,
    // The benefit description to be shown in the Autofill UI.
    benefit_description: String,
    // When the benefit is first active and should be displayed.
    start_time: Time,
    // When the benefit is no longer active and should no longer be displayed.
    expiry_time: Time,
}

impl CreditCardBenefitBase {
    fn new(
        benefit_id: BenefitId,
        linked_card_instrument_id: LinkedCardInstrumentId,
        benefit_description: String,
        start_time: Time,
        expiry_time: Time,
    ) -> Self {
        Self {
            benefit_id,
            linked_card_instrument_id,
            benefit_description,
            start_time,
            expiry_time,
        }
    }

    /// `benefit_id()`.
    pub fn benefit_id(&self) -> &BenefitId {
        &self.benefit_id
    }

    /// `linked_card_instrument_id()`.
    pub fn linked_card_instrument_id(&self) -> LinkedCardInstrumentId {
        self.linked_card_instrument_id
    }

    /// `benefit_description()`.
    pub fn benefit_description(&self) -> &str {
        &self.benefit_description
    }

    /// `start_time()`.
    pub fn start_time(&self) -> Time {
        self.start_time
    }

    /// `expiry_time()`.
    pub fn expiry_time(&self) -> Time {
        self.expiry_time
    }

    /// `IsActiveBenefit()`: whether the current time is within the benefit's
    /// start and expiry times.
    pub fn is_active_benefit(&self) -> bool {
        let current_time = AutofillClock::now();
        current_time >= self.start_time && current_time < self.expiry_time
    }

    /// `IsValidForWriteFromSync()` of the base class.
    fn is_valid_for_write_from_sync(&self) -> bool {
        self.linked_card_instrument_id.is_set()
            && !self.benefit_id.0.is_empty()
            && !self.benefit_description.is_empty()
            && AutofillClock::now() < self.expiry_time
    }
}

/// Credit-card-linked benefit that is available to users on any online
/// purchases.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CreditCardFlatRateBenefit {
    base: CreditCardBenefitBase,
}

impl CreditCardFlatRateBenefit {
    /// The constructor.
    pub fn new(
        benefit_id: BenefitId,
        linked_card_instrument_id: LinkedCardInstrumentId,
        benefit_description: String,
        start_time: Time,
        expiry_time: Time,
    ) -> Self {
        Self {
            base: CreditCardBenefitBase::new(
                benefit_id,
                linked_card_instrument_id,
                benefit_description,
                start_time,
                expiry_time,
            ),
        }
    }

    /// `IsValidForWriteFromSync()`.
    pub fn is_valid_for_write_from_sync(&self) -> bool {
        self.base.is_valid_for_write_from_sync()
    }
}

impl Deref for CreditCardFlatRateBenefit {
    type Target = CreditCardBenefitBase;
    fn deref(&self) -> &CreditCardBenefitBase {
        &self.base
    }
}

/// Credit-card-linked benefit that users receive when making an online purchase
/// in specific shopping categories.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CreditCardCategoryBenefit {
    base: CreditCardBenefitBase,
    // Represents the category of purchases that the benefit can be applied to.
    benefit_category: BenefitCategory,
}

impl CreditCardCategoryBenefit {
    /// `IsTravelSubcategory()`: whether the category is a travel subcategory.
    pub fn is_travel_subcategory(benefit_category: BenefitCategory) -> bool {
        matches!(
            benefit_category,
            BenefitCategory::kFlights | BenefitCategory::kHotels | BenefitCategory::kCarRentals
        )
    }

    /// The constructor.
    pub fn new(
        benefit_id: BenefitId,
        linked_card_instrument_id: LinkedCardInstrumentId,
        benefit_category: BenefitCategory,
        benefit_description: String,
        start_time: Time,
        expiry_time: Time,
    ) -> Self {
        Self {
            base: CreditCardBenefitBase::new(
                benefit_id,
                linked_card_instrument_id,
                benefit_description,
                start_time,
                expiry_time,
            ),
            benefit_category,
        }
    }

    /// `IsValidForWriteFromSync()`.
    pub fn is_valid_for_write_from_sync(&self) -> bool {
        self.base.is_valid_for_write_from_sync()
            && self.benefit_category != BenefitCategory::kUnknownBenefitCategory
    }

    /// `benefit_category()`.
    pub fn benefit_category(&self) -> BenefitCategory {
        self.benefit_category
    }
}

impl Deref for CreditCardCategoryBenefit {
    type Target = CreditCardBenefitBase;
    fn deref(&self) -> &CreditCardBenefitBase {
        &self.base
    }
}

/// Credit-card-linked benefit that users receive when purchasing from specific
/// merchant websites.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CreditCardMerchantBenefit {
    base: CreditCardBenefitBase,
    // The merchant domains that the benefit is eligible on. Expecting one
    // element in the list in general cases.
    merchant_domains: BTreeSet<Origin>,
}

impl CreditCardMerchantBenefit {
    /// The constructor.
    pub fn new(
        benefit_id: BenefitId,
        linked_card_instrument_id: LinkedCardInstrumentId,
        benefit_description: String,
        merchant_domains: BTreeSet<Origin>,
        start_time: Time,
        expiry_time: Time,
    ) -> Self {
        Self {
            base: CreditCardBenefitBase::new(
                benefit_id,
                linked_card_instrument_id,
                benefit_description,
                start_time,
                expiry_time,
            ),
            merchant_domains,
        }
    }

    /// `IsValidForWriteFromSync()`.
    pub fn is_valid_for_write_from_sync(&self) -> bool {
        self.base.is_valid_for_write_from_sync() && !self.merchant_domains.is_empty()
    }

    /// `merchant_domains()`.
    pub fn merchant_domains(&self) -> &BTreeSet<Origin> {
        &self.merchant_domains
    }
}

impl Deref for CreditCardMerchantBenefit {
    type Target = CreditCardBenefitBase;
    fn deref(&self) -> &CreditCardBenefitBase {
        &self.base
    }
}

/// `base::Time::Min()`.
pub fn time_min() -> Time {
    Time::from_origin(TimeDelta::MIN)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;
    use url_parse_s1::gurl;

    // The arbitrary values of the C++ test.

    fn arbitrary_benefit_id() -> BenefitId {
        BenefitId("id".to_string())
    }

    fn arbitrary_instrument_id() -> LinkedCardInstrumentId {
        LinkedCardInstrumentId(1234)
    }

    fn arbitrary_past_time() -> Time {
        AutofillClock::now() - TimeDelta::from_days(10)
    }

    fn arbitrary_future_time() -> Time {
        AutofillClock::now() + TimeDelta::from_days(10)
    }

    fn arbitrary_benefit_category() -> BenefitCategory {
        BenefitCategory::kDining
    }

    fn origin(url: &str) -> Origin {
        Origin::create(&url_parse_s1::Url::default(), &gurl(url))
    }

    fn flat_rate(
        id: BenefitId,
        instrument: LinkedCardInstrumentId,
        description: &str,
        start: Time,
        expiry: Time,
    ) -> CreditCardFlatRateBenefit {
        CreditCardFlatRateBenefit::new(id, instrument, description.to_string(), start, expiry)
    }

    fn category(
        id: BenefitId,
        instrument: LinkedCardInstrumentId,
        category: BenefitCategory,
        description: &str,
        start: Time,
        expiry: Time,
    ) -> CreditCardCategoryBenefit {
        CreditCardCategoryBenefit::new(
            id,
            instrument,
            category,
            description.to_string(),
            start,
            expiry,
        )
    }

    fn merchant(
        id: BenefitId,
        instrument: LinkedCardInstrumentId,
        description: &str,
        domains: BTreeSet<Origin>,
        start: Time,
        expiry: Time,
    ) -> CreditCardMerchantBenefit {
        CreditCardMerchantBenefit::new(
            id,
            instrument,
            description.to_string(),
            domains,
            start,
            expiry,
        )
    }

    // Test equals when flat rate benefits are different.
    #[test]
    fn compare_flat_rate_benefits() {
        let benefit = flat_rate(
            arbitrary_benefit_id(),
            arbitrary_instrument_id(),
            "description",
            arbitrary_past_time(),
            arbitrary_future_time(),
        );
        let mut other = benefit.clone();
        assert!(benefit == other);
        assert_eq!(benefit.cmp(&other), std::cmp::Ordering::Equal);

        // Different IDs.
        other.base.benefit_id = BenefitId("id2".to_string());
        assert!(benefit != other);
        assert_ne!(benefit.cmp(&other), std::cmp::Ordering::Equal);
        other.base.benefit_id = benefit.benefit_id().clone();
        assert!(benefit == other);

        // Different instrument IDs.
        other.base.linked_card_instrument_id = LinkedCardInstrumentId(2234);
        assert!(benefit != other);
        other.base.linked_card_instrument_id = benefit.linked_card_instrument_id();
        assert!(benefit == other);

        // Different benefit descriptions.
        other.base.benefit_description = "description2".to_string();
        assert!(benefit != other);
        other.base.benefit_description = benefit.benefit_description().to_string();
        assert!(benefit == other);

        // Different start times.
        other.base.start_time = time_min();
        assert!(benefit != other);
        other.base.start_time = benefit.start_time();
        assert!(benefit == other);

        // Different expiry times.
        other.base.expiry_time = AutofillClock::now() + TimeDelta::from_days(1);
        assert!(benefit != other);
        other.base.expiry_time = benefit.expiry_time();
        assert!(benefit == other);

        // Different benefit type.
        let other_type_benefit = CreditCardBenefit::Category(category(
            arbitrary_benefit_id(),
            arbitrary_instrument_id(),
            arbitrary_benefit_category(),
            "description",
            arbitrary_past_time(),
            arbitrary_future_time(),
        ));
        let this_benefit = CreditCardBenefit::FlatRate(benefit);
        assert!(other_type_benefit != this_benefit);
    }

    // Test equals when category benefits are different.
    #[test]
    fn compare_category_benefits() {
        let benefit = category(
            arbitrary_benefit_id(),
            arbitrary_instrument_id(),
            arbitrary_benefit_category(),
            "description",
            arbitrary_past_time(),
            arbitrary_future_time(),
        );
        let mut other = benefit.clone();
        assert!(benefit == other);

        other.base.benefit_id = BenefitId("id2".to_string());
        assert!(benefit != other);
        other.base.benefit_id = benefit.benefit_id().clone();
        assert!(benefit == other);

        other.base.linked_card_instrument_id = LinkedCardInstrumentId(2234);
        assert!(benefit != other);
        other.base.linked_card_instrument_id = benefit.linked_card_instrument_id();
        assert!(benefit == other);

        // Different benefit categories.
        other.benefit_category = BenefitCategory::kFlights;
        assert!(benefit != other);
        other.benefit_category = benefit.benefit_category();
        assert!(benefit == other);

        other.base.benefit_description = "description2".to_string();
        assert!(benefit != other);
        other.base.benefit_description = benefit.benefit_description().to_string();
        assert!(benefit == other);

        other.base.start_time = time_min();
        assert!(benefit != other);
        other.base.start_time = benefit.start_time();
        assert!(benefit == other);

        other.base.expiry_time = AutofillClock::now() + TimeDelta::from_days(1);
        assert!(benefit != other);
        other.base.expiry_time = benefit.expiry_time();
        assert!(benefit == other);

        // Different benefit type.
        let other_type_benefit = CreditCardBenefit::FlatRate(flat_rate(
            arbitrary_benefit_id(),
            arbitrary_instrument_id(),
            "description",
            arbitrary_past_time(),
            arbitrary_future_time(),
        ));
        let this_benefit = CreditCardBenefit::Category(benefit);
        assert!(other_type_benefit != this_benefit);
    }

    // Test equals when merchant benefits are different.
    #[test]
    fn compare_merchant_benefits() {
        let domains = BTreeSet::from([origin("http://www.example.com")]);
        let benefit = merchant(
            arbitrary_benefit_id(),
            arbitrary_instrument_id(),
            "description",
            domains.clone(),
            arbitrary_past_time(),
            arbitrary_future_time(),
        );
        let mut other = benefit.clone();
        assert!(benefit == other);

        other.base.benefit_id = BenefitId("id2".to_string());
        assert!(benefit != other);
        other.base.benefit_id = benefit.benefit_id().clone();
        assert!(benefit == other);

        other.base.linked_card_instrument_id = LinkedCardInstrumentId(2234);
        assert!(benefit != other);
        other.base.linked_card_instrument_id = benefit.linked_card_instrument_id();
        assert!(benefit == other);

        other.base.benefit_description = "description2".to_string();
        assert!(benefit != other);
        other.base.benefit_description = benefit.benefit_description().to_string();
        assert!(benefit == other);

        // Different merchant domains.
        other.merchant_domains = BTreeSet::from([origin("http://www.example2.com")]);
        assert!(benefit != other);
        other.merchant_domains = benefit.merchant_domains().clone();
        assert!(benefit == other);

        other.base.start_time = time_min();
        assert!(benefit != other);
        other.base.start_time = benefit.start_time();
        assert!(benefit == other);

        other.base.expiry_time = AutofillClock::now() + TimeDelta::from_days(1);
        assert!(benefit != other);
        other.base.expiry_time = benefit.expiry_time();
        assert!(benefit == other);

        let other_type_benefit = CreditCardBenefit::FlatRate(flat_rate(
            arbitrary_benefit_id(),
            arbitrary_instrument_id(),
            "description",
            arbitrary_past_time(),
            arbitrary_future_time(),
        ));
        let this_benefit = CreditCardBenefit::Merchant(benefit);
        assert!(other_type_benefit != this_benefit);
    }

    // Test that `IsValid` returns true for valid benefits.
    #[test]
    fn benefit_validation_valid_benefits() {
        assert!(flat_rate(
            arbitrary_benefit_id(),
            arbitrary_instrument_id(),
            "description",
            arbitrary_past_time(),
            arbitrary_future_time()
        )
        .is_valid_for_write_from_sync());
        assert!(category(
            arbitrary_benefit_id(),
            arbitrary_instrument_id(),
            arbitrary_benefit_category(),
            "description",
            arbitrary_past_time(),
            arbitrary_future_time()
        )
        .is_valid_for_write_from_sync());
        assert!(merchant(
            arbitrary_benefit_id(),
            arbitrary_instrument_id(),
            "description",
            BTreeSet::from([origin("http://www.example.com")]),
            arbitrary_past_time(),
            arbitrary_future_time()
        )
        .is_valid_for_write_from_sync());
    }

    // Test that `IsValid` returns false for benefits without IDs.
    #[test]
    fn benefit_validation_empty_benefit_id() {
        let empty_id = BenefitId::default();
        let domains = BTreeSet::from([origin("http://www.example.com")]);
        assert!(!flat_rate(
            empty_id.clone(),
            arbitrary_instrument_id(),
            "description",
            arbitrary_past_time(),
            arbitrary_future_time()
        )
        .is_valid_for_write_from_sync());
        assert!(!category(
            empty_id.clone(),
            arbitrary_instrument_id(),
            arbitrary_benefit_category(),
            "description",
            arbitrary_past_time(),
            arbitrary_future_time()
        )
        .is_valid_for_write_from_sync());
        assert!(!merchant(
            empty_id,
            arbitrary_instrument_id(),
            "description",
            domains,
            arbitrary_past_time(),
            arbitrary_future_time()
        )
        .is_valid_for_write_from_sync());
    }

    // Test that `IsValid` returns false for benefits without instrument ID.
    #[test]
    fn benefit_validation_empty_instrument_id() {
        let empty_instrument_id = LinkedCardInstrumentId::default();
        let domains = BTreeSet::from([origin("http://www.example.com")]);
        assert!(!flat_rate(
            arbitrary_benefit_id(),
            empty_instrument_id,
            "description",
            arbitrary_past_time(),
            arbitrary_future_time()
        )
        .is_valid_for_write_from_sync());
        assert!(!category(
            arbitrary_benefit_id(),
            empty_instrument_id,
            arbitrary_benefit_category(),
            "description",
            arbitrary_past_time(),
            arbitrary_future_time()
        )
        .is_valid_for_write_from_sync());
        assert!(!merchant(
            arbitrary_benefit_id(),
            empty_instrument_id,
            "description",
            domains,
            arbitrary_past_time(),
            arbitrary_future_time()
        )
        .is_valid_for_write_from_sync());
    }

    // Test that `IsValid` returns false for benefits with empty description.
    #[test]
    fn benefit_validation_empty_descriptions() {
        let domains = BTreeSet::from([origin("http://www.example.com")]);
        assert!(!flat_rate(
            arbitrary_benefit_id(),
            arbitrary_instrument_id(),
            "",
            arbitrary_past_time(),
            arbitrary_future_time()
        )
        .is_valid_for_write_from_sync());
        assert!(!category(
            arbitrary_benefit_id(),
            arbitrary_instrument_id(),
            arbitrary_benefit_category(),
            "",
            arbitrary_past_time(),
            arbitrary_future_time()
        )
        .is_valid_for_write_from_sync());
        assert!(!merchant(
            arbitrary_benefit_id(),
            arbitrary_instrument_id(),
            "",
            domains,
            arbitrary_past_time(),
            arbitrary_future_time()
        )
        .is_valid_for_write_from_sync());
    }

    // Test that `IsValid` returns false for expired benefits.
    #[test]
    fn benefit_validation_invalid_end_dates() {
        let expired_time = AutofillClock::now() - TimeDelta::from_days(5);
        let domains = BTreeSet::from([origin("http://www.example.com")]);
        assert!(!flat_rate(
            arbitrary_benefit_id(),
            arbitrary_instrument_id(),
            "description",
            arbitrary_past_time(),
            expired_time
        )
        .is_valid_for_write_from_sync());
        assert!(!category(
            arbitrary_benefit_id(),
            arbitrary_instrument_id(),
            arbitrary_benefit_category(),
            "description",
            arbitrary_past_time(),
            expired_time
        )
        .is_valid_for_write_from_sync());
        assert!(!merchant(
            arbitrary_benefit_id(),
            arbitrary_instrument_id(),
            "description",
            domains,
            arbitrary_past_time(),
            expired_time
        )
        .is_valid_for_write_from_sync());
    }

    // Test that `IsValid` returns false for category benefit with unknown category.
    #[test]
    fn benefit_validation_unknown_category() {
        assert!(!category(
            arbitrary_benefit_id(),
            arbitrary_instrument_id(),
            BenefitCategory::kUnknownBenefitCategory,
            "description",
            arbitrary_past_time(),
            arbitrary_future_time()
        )
        .is_valid_for_write_from_sync());
    }

    // Test that `IsValid` returns false for merchant benefit with empty merchant
    // domain list.
    #[test]
    fn benefit_validation_empty_domain_list() {
        assert!(!merchant(
            arbitrary_benefit_id(),
            arbitrary_instrument_id(),
            "description",
            BTreeSet::new(),
            arbitrary_past_time(),
            arbitrary_future_time()
        )
        .is_valid_for_write_from_sync());
    }

    #[test]
    fn travel_subcategories() {
        assert!(CreditCardCategoryBenefit::is_travel_subcategory(
            BenefitCategory::kFlights
        ));
        assert!(CreditCardCategoryBenefit::is_travel_subcategory(
            BenefitCategory::kHotels
        ));
        assert!(CreditCardCategoryBenefit::is_travel_subcategory(
            BenefitCategory::kCarRentals
        ));
        assert!(!CreditCardCategoryBenefit::is_travel_subcategory(
            BenefitCategory::kDining
        ));
    }

    #[test]
    fn type_of_a_benefit() {
        let flat = CreditCardBenefit::FlatRate(flat_rate(
            arbitrary_benefit_id(),
            arbitrary_instrument_id(),
            "description",
            arbitrary_past_time(),
            arbitrary_future_time(),
        ));
        assert_eq!(
            get_type_for_card_benefit(&flat),
            CreditCardBenefitType::FlatRate
        );
    }
}
