// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/default_user_image.h` and `.cc`.

use url_s2::gurl::GURL;

/// Only relevant for a few deprecated avatar images that users can no longer
/// select.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeprecatedSourceInfo {
    pub author: String,
    pub website: GURL,
}

impl DeprecatedSourceInfo {
    pub fn new(author: String, website: GURL) -> Self {
        Self { author, website }
    }
}

/// A default avatar image.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DefaultUserImage {
    pub index: i32,
    pub title: String,
    /// The gstatic URL of the avatar image.
    pub url: GURL,
    /// Deprecated. Only used for older avatar images that users can no longer
    /// select.
    pub source_info: Option<DeprecatedSourceInfo>,
}

impl DefaultUserImage {
    pub fn new(
        index: i32,
        title: String,
        url: GURL,
        source_info: Option<DeprecatedSourceInfo>,
    ) -> Self {
        Self {
            index,
            title,
            url,
            source_info,
        }
    }
}
