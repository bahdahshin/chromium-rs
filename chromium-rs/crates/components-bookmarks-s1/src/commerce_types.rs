// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/commerce/core/commerce_types.{h,cc}`.
//!
//! The C++ `std::string` fields are `String`. `std::u16string` is `Vec<u16>`.
//! The callbacks are boxed `FnOnce`s.

use std::collections::BTreeMap;

use chromium_proto::components::commerce::core::proto::price_tracking::{
    BuyableProduct_PriceDisplayRecommendation, PriceSummary, ProductReviews,
};
use chromium_proto::components::commerce::core::proto::product_category::CategoryData;
use url_s2::gurl::GURL;

/// `commerce::DiscountClusterType`: the discount cluster types. These values are
/// persisted to logs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum DiscountClusterType {
    #[default]
    Unspecified = 0,
    OfferLevel = 1,
    PageLevel = 2,
}

impl DiscountClusterType {
    pub const MAX_VALUE: Self = Self::PageLevel;
}

/// `commerce::DiscountType`: the discount types. These values are persisted to
/// logs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum DiscountType {
    #[default]
    Unspecified = 0,
    FreeListingWithCode = 1,
    CrawledPromotion = 2,
}

impl DiscountType {
    pub const MAX_VALUE: Self = Self::CrawledPromotion;
}

/// `commerce::DiscountInfo`: information returned by the discount APIs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DiscountInfo {
    pub cluster_type: DiscountClusterType,
    pub r#type: DiscountType,
    pub language_code: String,
    pub description_detail: String,
    pub terms_and_conditions: Option<String>,
    pub value_in_text: String,
    pub discount_code: Option<String>,
    pub id: u64,
    pub is_merchant_wide: bool,
    pub expiry_time_sec: Option<f64>,
    pub offer_id: u64,
}

/// `commerce::MerchantInfo`: information returned by the merchant info APIs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MerchantInfo {
    pub star_rating: f32,
    pub count_rating: u32,
    pub details_page_url: GURL,
    pub has_return_policy: bool,
    pub non_personalized_familiarity_score: f32,
    pub contains_sensitive_content: bool,
    pub proactive_message_disabled: bool,
}

/// `commerce::PriceBucket`: the position of the current price with respect to the
/// typical price range.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum PriceBucket {
    #[default]
    Unknown = 0,
    LowPrice = 1,
    TypicalPrice = 2,
    HighPrice = 3,
}

impl PriceBucket {
    pub const MAX_VALUE: Self = Self::HighPrice;
}

/// `commerce::PriceInsightsInfo`: information returned by the price insights APIs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PriceInsightsInfo {
    pub product_cluster_id: Option<u64>,
    pub currency_code: String,
    pub typical_low_price_micros: Option<i64>,
    pub typical_high_price_micros: Option<i64>,
    pub catalog_attributes: Option<String>,
    pub catalog_history_prices: Vec<(String, i64)>,
    pub jackpot_url: Option<GURL>,
    pub price_bucket: PriceBucket,
    pub has_multiple_catalogs: bool,
}

/// `commerce::ProductInfo`: information returned by the product info APIs.
///
/// The C++ `friend class ShoppingService` is only an access rule, so the fields
/// are public here.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProductInfo {
    pub title: String,
    pub product_cluster_title: String,
    pub image_url: GURL,
    pub product_cluster_id: Option<u64>,
    pub offer_id: Option<u64>,
    pub currency_code: String,
    pub amount_micros: i64,
    pub previous_amount_micros: Option<i64>,
    pub country_code: String,
    pub category_data: CategoryData,
    pub price_display_recommendation: Option<BuyableProduct_PriceDisplayRecommendation>,
    pub price_summary: Vec<PriceSummary>,
    // The C++ source notes (crbug.com/404335872) that the shopping service does
    // not populate product_reviews yet.
    pub product_reviews: Option<ProductReviews>,
    // This is used to track whether the server provided an image with the rest of
    // the product info. This value being true does not necessarily mean an image
    // is available in the ProductInfo (it is flag gated). It is mainly used for
    // recording metrics.
    pub server_image_available: bool,
}

/// `commerce::UrlInfo`: details about a particular URL. `std::u16string` is
/// `Vec<u16>`.
#[derive(Clone, Debug, Default)]
pub struct UrlInfo {
    pub url: GURL,
    pub title: Vec<u16>,
    pub favicon_url: Option<GURL>,
    pub thumbnail_url: Option<GURL>,
    pub preview_text: Option<String>,
}

impl UrlInfo {
    /// `UrlInfo(url, title, favicon_url, thumbnail_url, previewText)`. The C++
    /// defaults of the three optional arguments are `None`, which callers pass
    /// explicitly.
    pub fn new(
        url: GURL,
        title: &[u16],
        favicon_url: Option<GURL>,
        thumbnail_url: Option<GURL>,
        preview_text: Option<String>,
    ) -> Self {
        Self {
            url,
            title: title.to_vec(),
            favicon_url,
            thumbnail_url,
            preview_text,
        }
    }
}

/// `commerce::UrlInfo::operator==`: two URL infos are equal when their URLs and
/// titles are equal. The other fields are not compared.
impl PartialEq for UrlInfo {
    fn eq(&self, other: &Self) -> bool {
        self.url == other.url && self.title == other.title
    }
}

/// `commerce::ProductSpecifications`: information provided by the product
/// specifications backend.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProductSpecifications {
    /// A map of each product dimension ID to its human readable name.
    pub product_dimension_map: BTreeMap<product_specifications::ProductDimensionId, String>,
    /// The list of products in the specification group.
    pub products: Vec<product_specifications::Product>,
}

/// The types nested in `ProductSpecifications` in C++.
pub mod product_specifications {
    use std::collections::BTreeMap;

    use url_s2::gurl::GURL;

    use crate::commerce_types::UrlInfo;

    /// `ProductSpecifications::ProductDimensionId`.
    pub type ProductDimensionId = u64;

    /// Text content with a URL for more context.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct DescriptionText {
        pub text: String,
        pub urls: Vec<UrlInfo>,
    }

    /// `ProductSpecifications::Description::Option`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct DescriptionOption {
        /// The primary descriptions to display for this option.
        pub descriptions: Vec<DescriptionText>,
    }

    /// `ProductSpecifications::Description`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Description {
        /// A list of options that apply to this description.
        pub options: Vec<DescriptionOption>,
        /// Optional label or title for the descriptions.
        pub label: String,
        /// Optional alternative text with additional context for the descriptions.
        pub alt_text: String,
    }

    /// `ProductSpecifications::Value`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Value {
        pub descriptions: Vec<Description>,
        pub summary: Vec<DescriptionText>,
    }

    /// `ProductSpecifications::Product`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Product {
        pub product_cluster_id: u64,
        pub mid: String,
        pub title: String,
        pub image_url: GURL,
        pub product_dimension_values: BTreeMap<ProductDimensionId, Value>,
        pub summary: Vec<DescriptionText>,
        pub buying_options_url: GURL,
    }
}

/// `commerce::EntryPointInfo`: the tap strip entry point.
#[derive(Clone, Debug, PartialEq)]
pub struct EntryPointInfo {
    /// The title of the product group to be clustered.
    pub title: String,
    /// The candidate products that are similar and can be clustered into one
    /// product group. The key is the product URL and the value is the product
    /// cluster ID.
    pub similar_candidate_products: BTreeMap<GURL, u64>,
}

impl EntryPointInfo {
    pub fn new(title: String, similar_candidate_products: BTreeMap<GURL, u64>) -> Self {
        Self {
            title,
            similar_candidate_products,
        }
    }
}

/// `commerce::DiscountInfoCallback`.
pub type DiscountInfoCallback = Box<dyn FnOnce(&GURL, Vec<DiscountInfo>)>;

/// `commerce::MerchantInfoCallback`.
pub type MerchantInfoCallback = Box<dyn FnOnce(&GURL, Option<MerchantInfo>)>;

/// `commerce::PriceInsightsInfoCallback`.
pub type PriceInsightsInfoCallback = Box<dyn FnOnce(&GURL, &Option<PriceInsightsInfo>)>;

/// `commerce::ProductInfoCallback`.
pub type ProductInfoCallback = Box<dyn FnOnce(&GURL, &Option<ProductInfo>)>;

/// `commerce::ProductInfoBatchCallback`.
pub type ProductInfoBatchCallback = Box<dyn FnOnce(BTreeMap<GURL, Option<ProductInfo>>)>;

/// `commerce::ProductSpecificationsCallback`.
pub type ProductSpecificationsCallback = Box<dyn FnOnce(Vec<u64>, Option<ProductSpecifications>)>;

/// `commerce::IsShoppingPageCallback`.
pub type IsShoppingPageCallback = Box<dyn FnOnce(&GURL, Option<bool>)>;

#[cfg(test)]
mod tests {
    use super::*;

    fn url(spec: &str) -> GURL {
        url_parse_s1::gurl(spec)
    }

    #[test]
    fn url_info_equality_compares_only_url_and_title() {
        let a = UrlInfo::new(url("https://a.com/"), &[0x61], None, None, None);
        let b = UrlInfo::new(
            url("https://a.com/"),
            &[0x61],
            Some(url("https://a.com/favicon.ico")),
            None,
            Some("preview".to_owned()),
        );
        assert_eq!(a, b);
        let c = UrlInfo::new(url("https://a.com/"), &[0x62], None, None, None);
        assert_ne!(a, c);
    }

    #[test]
    fn default_discount_and_price_values() {
        let info = DiscountInfo::default();
        assert_eq!(info.cluster_type, DiscountClusterType::Unspecified);
        assert_eq!(info.r#type, DiscountType::Unspecified);
        assert_eq!(info.expiry_time_sec, None);
        let insights = PriceInsightsInfo::default();
        assert_eq!(insights.price_bucket, PriceBucket::Unknown);
    }
}
