// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/commerce/core/commerce_constants.h`.

pub const CHROME_UI_COMMERCE_INTERNALS_HOST: &str = "commerce-internals";
pub const CHROME_UI_SHOPPING_INSIGHTS_SIDE_PANEL_HOST: &str =
    "shopping-insights-side-panel.top-chrome";
pub const CHROME_UI_SHOPPING_INSIGHTS_SIDE_PANEL_URL: &str =
    "chrome://shopping-insights-side-panel.top-chrome";
pub const CONTENT_TYPE: &str = "application/json; charset=UTF-8";
pub const DELETE_HTTP_METHOD: &str = "DELETE";
pub const EMPTY_POST_DATA: &str = "";
pub const GET_HTTP_METHOD: &str = "GET";
pub const OG_IMAGE: &str = "image";
pub const OG_PRICE_AMOUNT: &str = "price:amount";
pub const OG_PRICE_CURRENCY: &str = "price:currency";
pub const OG_PRODUCT_LINK: &str = "product_link";
pub const OG_TITLE: &str = "title";
pub const OG_TYPE: &str = "type";
pub const OG_TYPE_OG_PRODUCT: &str = "product";
pub const OG_TYPE_PRODUCT_ITEM: &str = "product.item";
pub const POST_HTTP_METHOD: &str = "POST";
/// `kToMicroCurrency`: the number of micro units in a currency unit.
pub const TO_MICRO_CURRENCY: i64 = 1_000_000;
