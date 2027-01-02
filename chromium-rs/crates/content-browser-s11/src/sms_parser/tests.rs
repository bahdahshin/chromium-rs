// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/sms/sms_parser_unittest.cc`.
//!
//! The C++ test of unicode host names is commented out there, and it is not
//! ported.

use super::*;
use url_parse_s1::Url;

/// The URL parser of the tests.
fn urls() -> Url<'static> {
    Url::default()
}

/// `url::Origin::Create(GURL(url))`.
fn origin_of(url: &str) -> Origin {
    let urls = urls();
    Origin::create(&urls, &GURL::from_bytes(&urls, url.as_bytes()))
}

/// The top origin of a valid parse of `message`, or an opaque origin.
fn parse_origin(message: &str) -> Origin {
    let result = SmsParser::parse(&urls(), message);
    if !result.is_valid() {
        return Origin::new();
    }
    result.top_origin
}

/// The one-time code of a valid parse of `message`, or an empty string.
fn parse_otp(message: &str) -> String {
    let result = SmsParser::parse(&urls(), message);
    if !result.is_valid() {
        return String::new();
    }
    result.one_time_code
}

#[test]
fn no_token() {
    assert!(!SmsParser::parse(&urls(), "foo").is_valid());
}

#[test]
fn with_token_invalid_url() {
    assert!(!SmsParser::parse(&urls(), "@foo").is_valid());
}

#[test]
fn no_space() {
    assert!(!SmsParser::parse(&urls(), "@example.com#12345").is_valid());
}

#[test]
fn multiple_space() {
    assert!(!SmsParser::parse(&urls(), "@example.com  #12345").is_valid());
}

#[test]
fn white_space_that_is_not_space() {
    assert!(!SmsParser::parse(&urls(), "@example.com\t#12345").is_valid());
}

#[test]
fn word_in_between() {
    assert!(!SmsParser::parse(&urls(), "@example.com random #12345").is_valid());
}

#[test]
fn invalid_url() {
    assert!(!SmsParser::parse(&urls(), "@//example.com #123").is_valid());
}

#[test]
fn ftp_scheme() {
    assert!(!SmsParser::parse(&urls(), "@ftp://example.com #123").is_valid());
}

#[test]
fn mailto() {
    assert!(!SmsParser::parse(&urls(), "@mailto:goto@chromium.org #123").is_valid());
}

#[test]
fn missing_one_time_code_parameter() {
    assert!(!SmsParser::parse(&urls(), "@example.com").is_valid());
}

#[test]
fn basic() {
    let result = SmsParser::parse(&urls(), "@example.com #12345");

    assert!(result.is_valid());
    assert_eq!(result.one_time_code, "12345");
    assert_eq!(origin_of("https://example.com"), result.top_origin);
}

#[test]
fn realistic() {
    assert_eq!(
        origin_of("https://example.com"),
        parse_origin("<#> Your OTP is 1234ABC.\n@example.com #12345")
    );
}

#[test]
fn one_time_code() {
    assert_eq!("123", parse_otp("@example.com #123"));
}

#[test]
fn localhost_for_development() {
    assert_eq!(
        origin_of("http://localhost"),
        parse_origin("@localhost #123")
    );
    assert!(!SmsParser::parse(&urls(), "@localhost:8080 #123").is_valid());
    assert!(!SmsParser::parse(&urls(), "@localhost").is_valid());
}

#[test]
fn paths() {
    assert!(!SmsParser::parse(&urls(), "@example.com/foobar #123").is_valid());
}

#[test]
fn message() {
    assert_eq!(
        origin_of("https://example.com"),
        parse_origin("hello world\n@example.com #123")
    );
}

#[test]
fn whitespace() {
    assert_eq!(
        origin_of("https://example.com"),
        parse_origin("hello world\n@example.com #123 ")
    );
}

#[test]
fn dashes() {
    assert_eq!(
        origin_of("https://web-otp-example.com"),
        parse_origin("@web-otp-example.com #123")
    );
}

#[test]
fn capital_letters() {
    assert_eq!(
        origin_of("https://can-contain-CAPITAL.com"),
        parse_origin("@can-contain-CAPITAL.com #123")
    );
}

#[test]
fn numbers() {
    assert_eq!(
        origin_of("https://can-contain-number-9870.com"),
        parse_origin("@can-contain-number-9870.com #123")
    );
}

#[test]
fn forbidden_characters() {
    // Forbidden codepoints https://url.spec.whatwg.org/#forbidden-host-code-point
    let forbidden_chars = [
        '\x00', // null
        '\x09', // TAB
        '\x0A', // LF
        '\x0D', // CR
        ' ', '#', '%', '/', ':', '<', '>', '?', '@', '[', '\\', ']', '^',
    ];
    for c in forbidden_chars {
        let message = format!("@cannot-contain-{c} #123456");
        assert!(!SmsParser::parse(&urls(), &message).is_valid(), "{c:?}");
    }
}

#[test]
fn newlines() {
    assert_eq!(
        origin_of("https://example.com"),
        parse_origin("hello world\n@example.com #123\n")
    );
}

#[test]
fn two_tokens() {
    assert_eq!(
        origin_of("https://b.com"),
        parse_origin("@a.com @b.com #123")
    );
    assert_eq!(
        origin_of("https://a.com"),
        parse_origin("@a.com #123 @b.com")
    );
}

#[test]
fn ports() {
    assert!(!SmsParser::parse(&urls(), "@a.com:8443 #123").is_valid());
}

#[test]
fn username() {
    assert!(!SmsParser::parse(&urls(), "@username@a.com #123").is_valid());
}

#[test]
fn query_params() {
    assert!(!SmsParser::parse(&urls(), "@a.com/?foo=123 #123").is_valid());
}

#[test]
fn harmless_origins_but_invalid() {
    assert!(!SmsParser::parse(&urls(), "@data://123").is_valid());
}

#[test]
fn app_hash() {
    assert_eq!(
        origin_of("https://example.com"),
        parse_origin("<#> Hello World\nApp Hash: s3LhKBB0M33\n@example.com #123")
    );
}

#[test]
fn one_time_code_char_ranges() {
    assert_eq!(
        "cannot-contain-hashes",
        parse_otp("@example.com #cannot-contain-hashes#yes")
    );
    assert_eq!(
        "can-contain-numbers-like-123",
        parse_otp("@example.com #can-contain-numbers-like-123")
    );
    assert_eq!(
        "can-contain-utf8-like-🤷",
        parse_otp("@example.com #can-contain-utf8-like-🤷")
    );
    assert_eq!(
        "can-contain-chars-like-*^$@",
        parse_otp("@example.com #can-contain-chars-like-*^$@")
    );
    assert_eq!(
        "human-readable-words-like-sillyface",
        parse_otp("@example.com #human-readable-words-like-sillyface")
    );
    assert_eq!(
        "can-it-be-super-lengthy-like-a-lot",
        parse_otp("@example.com #can-it-be-super-lengthy-like-a-lot")
    );
    assert_eq!("1", parse_otp("@example.com #1 can be short"));
    assert_eq!("otp", parse_otp("@example.com #otp with space"));
    assert_eq!("otp", parse_otp("@example.com #otp\twith with tab"));
}

#[test]
fn embedded_i_frame_after_single_space() {
    let result = SmsParser::parse(&urls(), "@top.com #123 @embedded.com");
    assert_eq!(origin_of("https://top.com"), result.top_origin);
    assert_eq!(origin_of("https://embedded.com"), result.embedded_origin);
    assert_eq!("123", result.one_time_code);
}

#[test]
fn embedded_i_frame_after_multiple_spaces() {
    let result = SmsParser::parse(&urls(), "@top.com #123  @embedded.com");
    assert_eq!(origin_of("https://top.com"), result.top_origin);
    assert!(result.embedded_origin.opaque());
    assert_eq!("123", result.one_time_code);
}

#[test]
fn embedded_i_frame_after_tab() {
    let result = SmsParser::parse(&urls(), "@top.com #123\t@embedded.com");
    assert_eq!(origin_of("https://top.com"), result.top_origin);
    assert!(result.embedded_origin.opaque());
    assert_eq!("123", result.one_time_code);
}

#[test]
fn embedded_i_frame_after_new_line() {
    let result = SmsParser::parse(&urls(), "@top.com #123\n@embedded.com");
    assert_eq!(origin_of("https://top.com"), result.top_origin);
    assert!(result.embedded_origin.opaque());
    assert_eq!("123", result.one_time_code);
}

#[test]
fn embedded_i_frame_after_non_white_space() {
    let result = SmsParser::parse(&urls(), "@top.com #123@embedded.com");
    assert_eq!(origin_of("https://top.com"), result.top_origin);
    assert!(result.embedded_origin.opaque());
    assert_eq!("123@embedded.com", result.one_time_code);
}

#[test]
fn only_first_non_top_domain_considered() {
    let result = SmsParser::parse(&urls(), "@top.com #123 @embedded.com @nested.com");
    assert_eq!(origin_of("https://top.com"), result.top_origin);
    assert_eq!(origin_of("https://embedded.com"), result.embedded_origin);
    assert_eq!("123", result.one_time_code);
}

#[test]
fn embedded_i_frame_with_incorrect_token() {
    let result = SmsParser::parse(&urls(), "@top.com #123 %embedded.com");
    assert_eq!(origin_of("https://top.com"), result.top_origin);
    assert!(result.embedded_origin.opaque());
    assert_eq!("123", result.one_time_code);
}
