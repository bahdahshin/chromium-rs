// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/wallet/core/browser/data_models/data_model_utils.h` and
//! `.cc`. The unit tests of `wallet_pass` use this function; the file itself is
//! not in the slice.

use crate::wallet_pass::PassCategory;

/// `wallet::PassCategoryToString`.
pub fn pass_category_to_string(category: PassCategory) -> &'static str {
    match category {
        PassCategory::LoyaltyCard => "LoyaltyCard",
        PassCategory::EventPass => "EventPass",
        PassCategory::TransitTicket => "TransitTicket",
        PassCategory::BoardingPass => "BoardingPass",
        PassCategory::Unspecified => "Unspecified",
    }
}
