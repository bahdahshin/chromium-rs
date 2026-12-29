// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/search_engines/template_url_id.h`.
//!
//! `base::IdType64<TemplateURL>` is a 64-bit ID whose invalid value is 0, the
//! value of a default-constructed ID. No crate has the generic `IdType64`, so
//! this is the part that this header uses.

/// `TemplateURLID`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TemplateUrlId(i64);

/// `kInvalidTemplateURLID`: the default-constructed ID.
pub const INVALID_TEMPLATE_URL_ID: TemplateUrlId = TemplateUrlId(0);

impl TemplateUrlId {
    /// `IdType64::FromUnsafeValue()`.
    pub const fn from_unsafe_value(value: i64) -> Self {
        TemplateUrlId(value)
    }

    /// `IdType64::GetUnsafeValue()`.
    pub const fn get_unsafe_value(self) -> i64 {
        self.0
    }

    /// `explicit operator bool`: true unless the ID is the invalid value.
    pub const fn is_valid(self) -> bool {
        self.0 != 0
    }
}
