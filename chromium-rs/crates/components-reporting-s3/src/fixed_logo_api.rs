// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/search_provider_logos/fixed_logo_api.{h,cc}`.

use std::rc::Rc;

use chromium_base::time::{Time, TimeDelta};
use components_search_provider_logos_s1::logo_common::{EncodedLogo, MAX_TIME_TO_LIVE_MS};
use url_s2::gurl::GURL;

/// `UseFixedLogoUrl`: the fixed logo uses the logo URL as it is.
pub fn use_fixed_logo_url(logo_url: &GURL, _fingerprint: &str) -> GURL {
    logo_url.clone()
}

/// `ParseFixedLogoResponse`: the response is the image. Its expiration is set
/// as far as possible in the future, because the logo can be shown after it
/// expires. `parsing_failed` is always set to false.
pub fn parse_fixed_logo_response(
    response: Vec<u8>,
    response_time: Time,
    parsing_failed: &mut bool,
) -> Box<EncodedLogo> {
    let mut logo = Box::new(EncodedLogo {
        encoded_image: Some(Rc::new(response)),
        ..Default::default()
    });
    // If `can_show_after_expiration` is true, the expiration time has little
    // effect. Set it as far as possible in the future just as an approximation.
    logo.metadata.expiration_time = response_time + TimeDelta::from_millis(MAX_TIME_TO_LIVE_MS);
    logo.metadata.can_show_after_expiration = true;
    *parsing_failed = false;
    logo
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_search_provider_logos_s1::logo_common::LogoType;

    #[test]
    fn test_basic_parse() {
        let response = "test";
        let mut failed = false;
        let logo =
            parse_fixed_logo_response(response.as_bytes().to_vec(), Time::default(), &mut failed);
        assert!(!failed);
        assert_eq!(logo.metadata.type_, LogoType::Logo);
        assert!(logo.metadata.can_show_after_expiration);
    }

    #[test]
    fn use_fixed_logo_url_keeps_the_url() {
        let url = GURL::default();
        assert_eq!(use_fixed_logo_url(&url, "fingerprint"), url);
    }
}
