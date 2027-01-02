// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/arc/fileapi/chrome_content_provider_url_util.{h,cc}`.

use chromium_base::escape::{
    escape_query_param_value, unescape_binary_url_component, unescape_rule,
};
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;

/// The prefix of the `content://` URLs of the ARC chrome content provider.
const CHROME_CONTENT_PROVIDER_URL: &str = "content://org.chromium.arc.chromecontentprovider/";

/// `arc::EncodeToChromeContentProviderUrl`: the URL, escaped as a query
/// parameter value and put after the provider prefix.
#[must_use]
pub fn encode_to_chrome_content_provider_url(url: &GURL) -> GURL {
    let escaped = escape_query_param_value(url.spec(), false);
    gurl(CHROME_CONTENT_PROVIDER_URL).resolve(&Url::default(), escaped.as_bytes())
}

/// `arc::DecodeFromChromeContentProviderUrl`: the URL that the prefix was put
/// in front of. An empty GURL is returned when the prefix is missing.
#[must_use]
pub fn decode_from_chrome_content_provider_url(chrome_content_provider_url: &GURL) -> GURL {
    let spec = chrome_content_provider_url.spec();
    let Some(remainder) = spec.strip_prefix(CHROME_CONTENT_PROVIDER_URL.as_bytes()) else {
        return GURL::default();
    };
    let unescaped = unescape_binary_url_component(remainder, unescape_rule::NORMAL);
    GURL::from_bytes(&Url::default(), &unescaped)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(original: &GURL) {
        let encoded = encode_to_chrome_content_provider_url(original);
        assert!(encoded.is_valid());
        let decoded = decode_from_chrome_content_provider_url(&encoded);
        assert!(decoded.is_valid());
        assert_eq!(*original, decoded);
    }

    #[test]
    fn encode_and_decode() {
        round_trip(&gurl("externalfile://foo/bar/baz"));
        round_trip(&gurl(
            "externalfile://foo/!@#$%^&*()_+|~-=\\`[]{};':\"<>?,. /",
        ));
        // HIRAGANA_LETTER_HO and HIRAGANA_LETTER_GE.
        round_trip(&gurl("externalfile://foo/\u{307b}\u{3052}"));
    }

    #[test]
    fn decode_without_prefix_is_empty() {
        let decoded = decode_from_chrome_content_provider_url(&gurl("https://example.com/"));
        assert!(!decoded.is_valid());
    }
}
