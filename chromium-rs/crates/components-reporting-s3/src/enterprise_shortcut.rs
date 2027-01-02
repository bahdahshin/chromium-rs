// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/ntp_tiles/enterprise/enterprise_shortcut.{h,cc}`.
//!
//! The C++ title is a `std::u16string`. It is a `String` here, which holds the
//! same text.

use url_s2::gurl::GURL;

/// `ntp_tiles::EnterpriseShortcut`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EnterpriseShortcut {
    pub url: GURL,
    pub title: String,
    pub policy_origin: PolicyOrigin,
    pub is_hidden_by_user: bool,
    pub allow_user_edit: bool,
    pub allow_user_delete: bool,
}

/// `EnterpriseShortcut::PolicyOrigin`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PolicyOrigin {
    #[default]
    NoPolicy = 0,
    NtpShortcuts = 1,
}
