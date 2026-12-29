// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/bookmarks/browser/url_and_title.h`.

use url_s2::gurl::GURL;

/// `bookmarks::UrlAndTitle`: a URL with its title. `std::u16string` is `Vec<u16>`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UrlAndTitle {
    pub url: GURL,
    pub title: Vec<u16>,
}
