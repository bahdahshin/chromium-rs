// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Stand-in for `components/commerce/core/commerce_heuristics_data.h`.
//!
//! The C++ class is a process singleton that the component updater fills from
//! JSON. Here it is a plain value that the caller passes in. Only the four
//! accessors that `commerce_feature_list.cc` calls are here. The JSON loading
//! is in `commerce_heuristics_data.cc`, which no crate ports.

use chromium_base::time::TimeDelta;

use crate::re2::Re2Pattern;

/// The heuristics that `commerce_feature_list.cc` reads. A `None` field is an
/// accessor that returns `nullptr` or `std::nullopt` in C++.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommerceHeuristicsData {
    /// `GetRuleDiscountPartnerMerchantPattern()`. The global patterns of the
    /// component are case insensitive.
    pub rule_discount_partner_merchant_pattern: Option<Re2Pattern>,
    /// `GetCouponDiscountPartnerMerchantPattern()`.
    pub coupon_discount_partner_merchant_pattern: Option<Re2Pattern>,
    /// `GetNoDiscountMerchantPattern()`.
    pub no_discount_merchant_pattern: Option<Re2Pattern>,
    /// `GetDiscountFetchDelay()`.
    pub discount_fetch_delay: Option<TimeDelta>,
}
