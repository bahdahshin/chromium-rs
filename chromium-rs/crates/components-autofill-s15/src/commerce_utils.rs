// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/commerce/core/commerce_utils.{h,cc}`.
//!
//! `OptGuideResultToProductInfo` returns the [`ProductInfo`] by value, where the
//! C++ returns a `std::unique_ptr`. The C++ `ParsedAnyMetadata` is taken as
//! [`parsed_price_tracking_data`], because the orphan rule of Rust does not let
//! this crate implement the `ProtoTypeName` trait for `PriceTrackingData`.

use chromium_base::strings::trim_ascii_whitespace;
use chromium_proto::components::commerce::core::proto::price_tracking::{
    BuyableProduct, PriceTrackingData,
};
use chromium_proto::wire::Message;
use components_bookmarks_s1::commerce_types::ProductInfo;
use components_omnibox_s1::optimization_metadata::OptimizationMetadata;
use url_parse_s1::gurl;

/// The full name that `PriceTrackingData::GetTypeName()` has in C++.
const PRICE_TRACKING_DATA_TYPE_NAME: &str = "commerce.PriceTrackingData";

/// The last part of a type name, split on `.` and `/`, as the C++
/// `base::SplitString` with `TRIM_WHITESPACE` and `SPLIT_WANT_NONEMPTY` gives it.
fn last_name_part(name: &str) -> Option<&str> {
    name.split(['.', '/'])
        .map(trim_ascii_whitespace)
        .rfind(|part| !part.is_empty())
}

/// `optimization_guide::ParsedAnyMetadata<commerce::PriceTrackingData>`: the
/// message of `any_metadata` if its type is `PriceTrackingData` and its value
/// parses as one. The types are compared by the last part of their names.
fn parsed_price_tracking_data(
    any_metadata: &chromium_proto::components::optimization_guide::proto::common_types::Any,
) -> Option<PriceTrackingData> {
    let any_type_name = last_name_part(any_metadata.type_url())?;
    let type_name = last_name_part(PRICE_TRACKING_DATA_TYPE_NAME)?;
    if type_name != any_type_name {
        return None;
    }
    PriceTrackingData::decode(any_metadata.value()).ok()
}

/// `commerce::OptGuideResultToProductInfo`: converts the price tracking data of
/// an Optimization Guide result into a [`ProductInfo`]. Returns `None` if the
/// metadata has no price tracking data.
pub fn opt_guide_result_to_product_info(metadata: &OptimizationMetadata) -> Option<ProductInfo> {
    let any_metadata = metadata.any_metadata()?;
    let price_data = parsed_price_tracking_data(any_metadata)?;
    if !price_data.is_initialized() {
        return None;
    }

    let buyable_product: &BuyableProduct = price_data.buyable_product();
    let mut info = ProductInfo::default();
    if buyable_product.has_title() {
        info.title = buyable_product.title().to_string();
    }
    if buyable_product.has_gpc_title() {
        info.product_cluster_title = buyable_product.gpc_title().to_string();
    }
    if buyable_product.has_image_url() {
        info.server_image_available = true;
        info.image_url = gurl(buyable_product.image_url());
    } else {
        info.server_image_available = false;
    }
    if buyable_product.has_offer_id() {
        info.offer_id = Some(buyable_product.offer_id());
    }
    if buyable_product.has_product_cluster_id() {
        info.product_cluster_id = Some(buyable_product.product_cluster_id());
    }
    if buyable_product.has_current_price() {
        info.currency_code = buyable_product.current_price().currency_code().to_string();
        info.amount_micros = buyable_product.current_price().amount_micros();
    }
    if buyable_product.has_country_code() {
        info.country_code = buyable_product.country_code().to_string();
    }

    // Check to see if there was a price drop associated with this product. Those
    // prices take priority over what BuyableProduct has.
    if price_data.has_product_update() {
        let price_update = price_data.product_update();
        // Both new and old price should exist and have the same currency code.
        let currency_codes_match =
            price_update.new_price().currency_code() == price_update.old_price().currency_code();
        if price_update.has_new_price()
            && info.currency_code == price_update.new_price().currency_code()
            && currency_codes_match
        {
            info.amount_micros = price_update.new_price().amount_micros();
        }
        if price_update.has_old_price()
            && info.currency_code == price_update.old_price().currency_code()
            && currency_codes_match
        {
            info.previous_amount_micros = Some(price_update.old_price().amount_micros());
        }
    }

    if buyable_product.has_category_data() {
        info.category_data = buyable_product.category_data().clone();
    }
    info.price_summary
        .extend(buyable_product.price_summary.iter().cloned());
    if buyable_product.has_price_display_recommendation() {
        info.price_display_recommendation = Some(buyable_product.price_display_recommendation());
    }
    Some(info)
}
