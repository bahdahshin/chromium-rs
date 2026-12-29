// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/database_utils/url_converter.h` and `.cc`.

use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;

/// `database_utils::GurlToDatabaseUrl()`: the spec of `url` without its
/// username and password. The C++ `std::string` may hold any bytes, so the
/// result is bytes.
pub fn gurl_to_database_url<D: UrlFunctions>(deps: &D, gurl: &GURL) -> Vec<u8> {
    let mut replacements = Replacements::<u8>::default();
    replacements.clear_username();
    replacements.clear_password();
    gurl.replace_components(deps, &replacements).spec().to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_username_and_password() {
        let url = url_parse_s1::gurl("https://user:secret@example.com/path?q=1#frag");
        let deps = url_parse_s1::Url::default();
        assert_eq!(
            gurl_to_database_url(&deps, &url),
            b"https://example.com/path?q=1#frag".to_vec()
        );
    }

    #[test]
    fn keeps_url_without_credentials() {
        let url = url_parse_s1::gurl("https://example.com/");
        let deps = url_parse_s1::Url::default();
        assert_eq!(
            gurl_to_database_url(&deps, &url),
            b"https://example.com/".to_vec()
        );
    }
}
