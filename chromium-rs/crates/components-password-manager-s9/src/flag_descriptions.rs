// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/commerce/core/flag_descriptions.{h,cc}`: the names and
//! descriptions of the commerce flags that the about:flags page shows.
//!
//! `kShoppingPageTypesName` and `kShoppingPageTypesDescription` are declared in
//! the header but have no definition in the `.cc` file, so they are not ported.

/// `commerce::flag_descriptions::kProductSpecificationsName`.
pub const K_PRODUCT_SPECIFICATIONS_NAME: &str = "Product Specifications";
/// `commerce::flag_descriptions::kProductSpecificationsDescription`.
pub const K_PRODUCT_SPECIFICATIONS_DESCRIPTION: &str = "Enable the Product Specifications feature.";
/// `commerce::flag_descriptions::kShoppingListName`.
pub const K_SHOPPING_LIST_NAME: &str = "Shopping List";
/// `commerce::flag_descriptions::kShoppingListDescription`.
pub const K_SHOPPING_LIST_DESCRIPTION: &str = "Enable shopping list in bookmarks.";
/// `commerce::flag_descriptions::kPriceInsightsName`.
pub const K_PRICE_INSIGHTS_NAME: &str = "Price Insights";
/// `commerce::flag_descriptions::kPriceInsightsDescription`.
pub const K_PRICE_INSIGHTS_DESCRIPTION: &str = "Enable price insights experiment.";
/// `commerce::flag_descriptions::kDiscountOnNavigationName`.
pub const K_DISCOUNT_ON_NAVIGATION_NAME: &str = "Discounts on navigation";
/// `commerce::flag_descriptions::kDiscountOnNavigationDescription`.
pub const K_DISCOUNT_ON_NAVIGATION_DESCRIPTION: &str =
    "Enable to show available discounts on the page after navigation.";
/// `commerce::flag_descriptions::kPriceTrackingSubscriptionServiceLocaleKeyName`.
pub const K_PRICE_TRACKING_SUBSCRIPTION_SERVICE_LOCALE_KEY_NAME: &str =
    "Price Tracking Subscription Service Local Key";
/// `commerce::flag_descriptions::kPriceTrackingSubscriptionServiceLocaleKeyDescription`.
pub const K_PRICE_TRACKING_SUBSCRIPTION_SERVICE_LOCALE_KEY_DESCRIPTION: &str =
    "Enable the locale key for price tracking subscription service";
/// `commerce::flag_descriptions::kDiscountAutofillName`.
pub const K_DISCOUNT_AUTOFILL_NAME: &str = "Discount Autofill";
/// `commerce::flag_descriptions::kDiscountAutofillDescription`.
pub const K_DISCOUNT_AUTOFILL_DESCRIPTION: &str = "Enable discount autofill experiment.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_descriptions_match_the_cc_file() {
        assert_eq!(K_PRODUCT_SPECIFICATIONS_NAME, "Product Specifications");
        assert_eq!(
            K_PRODUCT_SPECIFICATIONS_DESCRIPTION,
            "Enable the Product Specifications feature."
        );
        assert_eq!(K_SHOPPING_LIST_NAME, "Shopping List");
        assert_eq!(
            K_SHOPPING_LIST_DESCRIPTION,
            "Enable shopping list in bookmarks."
        );
        assert_eq!(K_PRICE_INSIGHTS_NAME, "Price Insights");
        assert_eq!(
            K_PRICE_INSIGHTS_DESCRIPTION,
            "Enable price insights experiment."
        );
        assert_eq!(K_DISCOUNT_ON_NAVIGATION_NAME, "Discounts on navigation");
        assert_eq!(
            K_DISCOUNT_ON_NAVIGATION_DESCRIPTION,
            "Enable to show available discounts on the page after navigation."
        );
        assert_eq!(
            K_PRICE_TRACKING_SUBSCRIPTION_SERVICE_LOCALE_KEY_NAME,
            "Price Tracking Subscription Service Local Key"
        );
        assert_eq!(
            K_PRICE_TRACKING_SUBSCRIPTION_SERVICE_LOCALE_KEY_DESCRIPTION,
            "Enable the locale key for price tracking subscription service"
        );
        assert_eq!(K_DISCOUNT_AUTOFILL_NAME, "Discount Autofill");
        assert_eq!(
            K_DISCOUNT_AUTOFILL_DESCRIPTION,
            "Enable discount autofill experiment."
        );
    }
}
