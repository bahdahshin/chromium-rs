// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/network/public/cpp/connection_allowlist_mojom_traits.{h,cc}.
//!
//! The C++ `StructTraits` getters and `Read` functions become two functions
//! per struct: `*_to_mojom` and `*_from_mojom`. A `Read` that fails in C++
//! returns `None` here, and the caller rejects the message.

use chromium_base::token::UnguessableToken;
use chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken as wire_token;
use chromium_mojom::services::network::public::mojom::connection_allowlist as wire;
use chromium_mojom::url::mojom::url::Url as wire_url;
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

use crate::connection_allowlist::{
    ConnectionAllowlist, ConnectionAllowlists, RedirectBehavior, WebRtcBehavior,
};

fn redirect_behavior_to_mojom(behavior: RedirectBehavior) -> wire::RedirectBehavior {
    match behavior {
        RedirectBehavior::Allow => wire::RedirectBehavior::kAllow,
        RedirectBehavior::Block => wire::RedirectBehavior::kBlock,
    }
}

fn redirect_behavior_from_mojom(behavior: wire::RedirectBehavior) -> RedirectBehavior {
    match behavior {
        wire::RedirectBehavior::kAllow => RedirectBehavior::Allow,
        wire::RedirectBehavior::kBlock => RedirectBehavior::Block,
    }
}

fn webrtc_behavior_to_mojom(behavior: WebRtcBehavior) -> wire::WebRtcBehavior {
    match behavior {
        WebRtcBehavior::Allow => wire::WebRtcBehavior::kAllow,
        WebRtcBehavior::Block => wire::WebRtcBehavior::kBlock,
    }
}

fn webrtc_behavior_from_mojom(behavior: wire::WebRtcBehavior) -> WebRtcBehavior {
    match behavior {
        wire::WebRtcBehavior::kAllow => WebRtcBehavior::Allow,
        wire::WebRtcBehavior::kBlock => WebRtcBehavior::Block,
    }
}

/// The getters of `StructTraits<ConnectionAllowlistDataView, ConnectionAllowlist>`.
pub fn connection_allowlist_to_mojom(allowlist: &ConnectionAllowlist) -> wire::ConnectionAllowlist {
    wire::ConnectionAllowlist {
        allowlist: allowlist.allowlist.clone(),
        reporting_endpoint: allowlist.reporting_endpoint.clone(),
        issues: allowlist.issues.clone(),
        redirect_behavior: redirect_behavior_to_mojom(allowlist.redirect_behavior),
        webrtc_behavior: webrtc_behavior_to_mojom(allowlist.webrtc_behavior),
        match_response_origin: allowlist.match_response_origin,
        serialized_value: allowlist.serialized_value.clone(),
    }
}

/// `StructTraits<ConnectionAllowlistDataView, ConnectionAllowlist>::Read`.
/// Every field is read without a check, as in C++, so this cannot fail.
pub fn connection_allowlist_from_mojom(input: wire::ConnectionAllowlist) -> ConnectionAllowlist {
    ConnectionAllowlist {
        allowlist: input.allowlist,
        reporting_endpoint: input.reporting_endpoint,
        issues: input.issues,
        redirect_behavior: redirect_behavior_from_mojom(input.redirect_behavior),
        webrtc_behavior: webrtc_behavior_from_mojom(input.webrtc_behavior),
        match_response_origin: input.match_response_origin,
        serialized_value: input.serialized_value,
    }
}

/// The maximum length of a URL, `url::kMaxURLChars` in `url/url_constants.h`.
const K_MAX_URL_CHARS: usize = 2 * 1024 * 1024;

/// The getters of `StructTraits<ConnectionAllowlistsDataView, ConnectionAllowlists>`.
/// Returns `None` if the response URL is not valid UTF-8, since the mojom URL
/// is a string. A canonical GURL spec is always ASCII.
///
/// The URL is sent as an empty string when it is not valid or too long, as the
/// C++ `url` getter of `StructTraits<url::mojom::UrlDataView, GURL>` does.
pub fn connection_allowlists_to_mojom(
    allowlists: &ConnectionAllowlists,
) -> Option<wire::ConnectionAllowlists> {
    let response_url = &allowlists.response_url;
    let spec = if response_url.possibly_invalid_spec().len() > K_MAX_URL_CHARS
        || !response_url.is_valid()
    {
        &[][..]
    } else {
        response_url.possibly_invalid_spec()
    };
    let url = std::str::from_utf8(spec).ok()?.to_owned();
    Some(wire::ConnectionAllowlists {
        response_url: wire_url { url },
        enforced: allowlists
            .enforced
            .as_ref()
            .map(connection_allowlist_to_mojom),
        report_only: allowlists
            .report_only
            .as_ref()
            .map(connection_allowlist_to_mojom),
        reporting_source: allowlists.reporting_source.map(|token| {
            let token = token.token();
            wire_token {
                high: token.high,
                low: token.low,
            }
        }),
    })
}

/// `StructTraits<ConnectionAllowlistsDataView, ConnectionAllowlists>::Read`.
/// The C++ reads the reporting source as a null-able token, which is `None`
/// for a message that has no source. A source of zero is a failure, since
/// the C++ `UnguessableToken` traits refuse a zero token.
///
/// The response URL is refused if it is too long, or if it is not empty and
/// not valid, as the C++ `Read` of `StructTraits<url::mojom::UrlDataView, GURL>`.
pub fn connection_allowlists_from_mojom(
    input: wire::ConnectionAllowlists,
) -> Option<ConnectionAllowlists> {
    let url = input.response_url.url.as_str();
    if url.len() > K_MAX_URL_CHARS {
        return None;
    }
    let response_url: GURL = gurl(url);
    if !url.is_empty()
        && (!response_url.is_valid()
            || response_url.possibly_invalid_spec().len() > K_MAX_URL_CHARS)
    {
        return None;
    }
    let reporting_source = match input.reporting_source {
        None => None,
        Some(token) => Some(UnguessableToken::deserialize(token.high, token.low)?),
    };
    Some(ConnectionAllowlists {
        response_url,
        enforced: input.enforced.map(connection_allowlist_from_mojom),
        report_only: input.report_only.map(connection_allowlist_from_mojom),
        reporting_source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wire_allowlists(
        url: &str,
        reporting_source: Option<wire_token>,
    ) -> wire::ConnectionAllowlists {
        wire::ConnectionAllowlists {
            response_url: wire_url {
                url: url.to_owned(),
            },
            enforced: None,
            report_only: None,
            reporting_source,
        }
    }

    #[test]
    fn response_url_must_be_valid_or_empty() {
        assert!(connection_allowlists_from_mojom(wire_allowlists("", None)).is_some());
        assert!(
            connection_allowlists_from_mojom(wire_allowlists("https://a.example/", None)).is_some()
        );
        assert!(connection_allowlists_from_mojom(wire_allowlists("http://[", None)).is_none());
        let too_long = format!("https://a.example/{}", "a".repeat(K_MAX_URL_CHARS));
        assert!(connection_allowlists_from_mojom(wire_allowlists(&too_long, None)).is_none());
    }

    #[test]
    fn invalid_response_url_is_sent_empty() {
        let allowlists = ConnectionAllowlists {
            response_url: gurl("http://["),
            ..Default::default()
        };
        let wire = connection_allowlists_to_mojom(&allowlists).expect("it converts");
        assert_eq!(wire.response_url.url, "");
    }

    #[test]
    fn reporting_source_must_not_be_zero() {
        let zero = wire_token { high: 0, low: 0 };
        assert!(connection_allowlists_from_mojom(wire_allowlists("", Some(zero))).is_none());
        let token = wire_token { high: 1, low: 2 };
        let read = connection_allowlists_from_mojom(wire_allowlists("", Some(token)))
            .expect("a non-zero token reads");
        assert_eq!(read.reporting_source, UnguessableToken::deserialize(1, 2));
    }
}
