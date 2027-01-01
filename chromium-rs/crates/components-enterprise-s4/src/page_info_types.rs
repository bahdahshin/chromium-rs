// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/page_info/core/page_info_types.h` and `.cc`.
//!
//! `base::OnceCallback` is written as a boxed `FnOnce`.

use url_s2::gurl::GURL;

/// `page_info::MerchantData`: the rating and review summary of a merchant.
/// The C++ copy, move and destructor are `builtin` in Rust (`Clone`, `Drop`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MerchantData {
    pub star_rating: f32,
    pub count_rating: u32,
    pub page_url: GURL,
    pub reviews_summary: String,
}

/// `page_info::MerchantDataCallback`: called with the URL and the optional
/// merchant data.
pub type MerchantDataCallback = Box<dyn FnOnce(&GURL, Option<MerchantData>)>;
