// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `net/cookies/cookie_util_unittest.cc`. Each test names the C++ test
//! it ports. The tests use the fixture of `test_support`, which has no IDNA.

use std::collections::BTreeSet;

use chromium_base::time::{Time, TimeDelta};
use net_base_s3::features::COOKIE_DOMAIN_REJECT_NON_ASCII;
use net_cookies_s2::cookie_inclusion_status::{
    CookieInclusionStatus, ExclusionReason, ExclusionReasonBitset,
};
use url_parse_s1::gurl;

use crate::cookie_util::{self, get_cookie_domain_with_string};
use crate::test_support::Fixture;

fn exclusions(reasons: &[ExclusionReason]) -> ExclusionReasonBitset {
    reasons.iter().copied().collect::<BTreeSet<_>>()
}

fn fixture() -> Fixture {
    Fixture::new(Time::from_time_t(1_700_000_000))
}

// Ported from cookie_util_unittest.cc: TestDomainIsHostOnly.
#[test]
fn test_domain_is_host_only() {
    let tests = [("", true), ("www.foo.com", true), (".foo.com", false)];
    for (input, is_host_only) in tests {
        assert_eq!(is_host_only, cookie_util::domain_is_host_only(input));
    }
}

// Ported from cookie_util_unittest.cc: GetCookieDomainWithString_NonASCII.
#[test]
fn get_cookie_domain_with_string_non_ascii() {
    let mut fixture = fixture();
    fixture
        .features
        .set_enabled(&COOKIE_DOMAIN_REJECT_NON_ASCII, true);
    let mut status = CookieInclusionStatus::default();
    assert_eq!(
        get_cookie_domain_with_string(
            &fixture.env(),
            &gurl("http://éxample.com"),
            "éxample.com",
            &mut status
        ),
        None
    );
    assert!(status
        .has_exactly_exclusion_reasons_for_testing(exclusions(&[ExclusionReason::DomainNonAscii])));
}

// Ported from cookie_util_unittest.cc: GetCookieDomainWithString_Empty.
#[test]
fn get_cookie_domain_with_string_empty() {
    let fixture = fixture();
    let mut status = CookieInclusionStatus::default();
    assert_eq!(
        get_cookie_domain_with_string(&fixture.env(), &gurl("http://example.com"), "", &mut status)
            .as_deref(),
        Some("example.com")
    );
    assert!(status.is_include());
}

// Ported from cookie_util_unittest.cc: GetCookieDomainWithString_EmptyNonCanonical.
#[test]
fn get_cookie_domain_with_string_empty_non_canonical() {
    let fixture = fixture();
    let mut status = CookieInclusionStatus::default();
    assert_eq!(
        get_cookie_domain_with_string(&fixture.env(), &gurl("foo://LOCALhost"), "", &mut status)
            .as_deref(),
        Some("localhost")
    );
    assert!(status.is_include());
}

// Ported from cookie_util_unittest.cc: GetCookieDomainWithString_UnknownSchemeUrl.
#[test]
fn get_cookie_domain_with_string_unknown_scheme_url() {
    let fixture = fixture();
    let mut status = CookieInclusionStatus::default();
    let mut status2 = CookieInclusionStatus::default();
    let url = gurl("git://HOST");
    let url2 = gurl("git://%2eHOST");
    assert_eq!(url.spec(), b"git://HOST");
    assert_eq!(url2.spec(), b"git://%2eHOST");
    assert!(get_cookie_domain_with_string(&fixture.env(), &url, "", &mut status).is_some());
    assert!(get_cookie_domain_with_string(&fixture.env(), &url2, "", &mut status2).is_none());
    // `GURL` does not canonicalize "o:" URLs, so %2e stays and the host is
    // rejected.
    let url3 = gurl("o://%2e");
    let mut status3 = CookieInclusionStatus::default();
    assert_eq!(url3.spec(), b"o://%2e");
    assert!(get_cookie_domain_with_string(&fixture.env(), &url3, "", &mut status3).is_none());
}

// Ported from cookie_util_unittest.cc: GetCookieDomainWithString_EmptyNonSpecial.
#[test]
fn get_cookie_domain_with_string_empty_non_special() {
    let fixture = fixture();
    let mut status = CookieInclusionStatus::default();
    assert_eq!(
        get_cookie_domain_with_string(
            &fixture.env(),
            &gurl("foo://\u{5}.localhost"),
            "",
            &mut status
        ),
        None
    );
}

// Ported from cookie_util_unittest.cc: GetCookieDomainWithString_IP.
#[test]
fn get_cookie_domain_with_string_ip() {
    let fixture = fixture();
    let mut status = CookieInclusionStatus::default();
    assert_eq!(
        get_cookie_domain_with_string(
            &fixture.env(),
            &gurl("http://192.0.2.3"),
            "192.0.2.3",
            &mut status
        )
        .as_deref(),
        Some("192.0.2.3")
    );
    assert!(status.is_include());
}

// Ported from cookie_util_unittest.cc: GetCookieDomainWithString_DotIP.
#[test]
fn get_cookie_domain_with_string_dot_ip() {
    let fixture = fixture();
    let mut status = CookieInclusionStatus::default();
    assert_eq!(
        get_cookie_domain_with_string(
            &fixture.env(),
            &gurl("http://192.0.2.3"),
            ".192.0.2.3",
            &mut status
        )
        .as_deref(),
        Some("192.0.2.3")
    );
    assert!(status.is_include());
}

// Ported from cookie_util_unittest.cc: GetCookieDomainWithString_PercentEncoded.
#[test]
fn get_cookie_domain_with_string_percent_encoded() {
    let fixture = fixture();
    let mut status = CookieInclusionStatus::default();
    assert_eq!(
        get_cookie_domain_with_string(
            &fixture.env(),
            &gurl("http://a.test"),
            "a%2Etest",
            &mut status
        ),
        None
    );
    assert!(status.has_exactly_exclusion_reasons_for_testing(exclusions(&[])));
}

// Ported from cookie_util_unittest.cc: GetCookieDomainWithString_UnCanonicalizable.
#[test]
fn get_cookie_domain_with_string_un_canonicalizable() {
    let fixture = fixture();
    let mut status = CookieInclusionStatus::default();
    assert_eq!(
        get_cookie_domain_with_string(
            &fixture.env(),
            &gurl("http://a.test"),
            "a^test",
            &mut status
        ),
        None
    );
    assert!(status.has_exactly_exclusion_reasons_for_testing(exclusions(&[])));
}

// Ported from cookie_util_unittest.cc: GetCookieDomainWithString_ETldMatchesUrl,
// _DotPrefix and _NonCanonical. The fixture's suffix list has "gov.uk".
#[test]
fn get_cookie_domain_with_string_etld_matches_url() {
    let fixture = fixture();
    for domain in ["gov.uk", ".gov.uk", "GoV.Uk"] {
        let mut status = CookieInclusionStatus::default();
        assert_eq!(
            get_cookie_domain_with_string(
                &fixture.env(),
                &gurl("http://gov.uk"),
                domain,
                &mut status
            )
            .as_deref(),
            Some("gov.uk"),
            "{domain}"
        );
        assert!(status.is_include(), "{domain}");
    }
}

// Ported from cookie_util_unittest.cc: GetCookieDomainWithString_ETldDifferentUrl.
#[test]
fn get_cookie_domain_with_string_etld_different_url() {
    let fixture = fixture();
    let mut status = CookieInclusionStatus::default();
    assert_eq!(
        get_cookie_domain_with_string(
            &fixture.env(),
            &gurl("http://nhs.gov.uk"),
            "gov.uk",
            &mut status
        ),
        None
    );
    assert!(status
        .has_exactly_exclusion_reasons_for_testing(exclusions(&[ExclusionReason::DomainMismatch])));
}

// Ported from cookie_util_unittest.cc: GetCookieDomainWithString_DifferentOrgHost.
#[test]
fn get_cookie_domain_with_string_different_org_host() {
    let fixture = fixture();
    let mut status = CookieInclusionStatus::default();
    assert_eq!(
        get_cookie_domain_with_string(
            &fixture.env(),
            &gurl("http://portal.globex.com"),
            "portal.initech.com",
            &mut status
        ),
        None
    );
    assert!(status
        .has_exactly_exclusion_reasons_for_testing(exclusions(&[ExclusionReason::DomainMismatch])));
}

// Ported from cookie_util_unittest.cc: GetCookieDomainWithString_MatchesUrl and
// _MatchesUrlWithDot.
#[test]
fn get_cookie_domain_with_string_matches_url() {
    let fixture = fixture();
    for domain in ["globex.com", ".globex.com"] {
        let mut status = CookieInclusionStatus::default();
        assert_eq!(
            get_cookie_domain_with_string(
                &fixture.env(),
                &gurl("http://globex.com"),
                domain,
                &mut status
            )
            .as_deref(),
            Some(".globex.com"),
            "{domain}"
        );
        assert!(status.is_include(), "{domain}");
    }
}

// Ported from cookie_util_unittest.cc: GetCookieDomainWithString_Subdomain.
#[test]
fn get_cookie_domain_with_string_subdomain() {
    let fixture = fixture();
    let mut status = CookieInclusionStatus::default();
    assert_eq!(
        get_cookie_domain_with_string(
            &fixture.env(),
            &gurl("http://globex.com"),
            "mail.globex.com",
            &mut status
        ),
        None
    );
    assert!(status.has_exactly_exclusion_reasons_for_testing(exclusions(&[])));
}

// Ported from cookie_util_unittest.cc: GetCookieDomainWithString_UrlSubdomain.
#[test]
fn get_cookie_domain_with_string_url_subdomain() {
    let fixture = fixture();
    let mut status = CookieInclusionStatus::default();
    assert_eq!(
        get_cookie_domain_with_string(
            &fixture.env(),
            &gurl("http://mail.globex.com"),
            "globex.com",
            &mut status
        )
        .as_deref(),
        Some(".globex.com")
    );
    assert!(status.is_include());
}

// Ported from cookie_util_unittest.cc:
// GetCookieDomainWithString_SubstringButUrlNotSubdomain.
#[test]
fn get_cookie_domain_with_string_substring_but_url_not_subdomain() {
    let fixture = fixture();
    let mut status = CookieInclusionStatus::default();
    assert_eq!(
        get_cookie_domain_with_string(
            &fixture.env(),
            &gurl("http://myglobex.com"),
            "globex.com",
            &mut status
        ),
        None
    );
    assert!(status
        .has_exactly_exclusion_reasons_for_testing(exclusions(&[ExclusionReason::DomainMismatch])));
}

// Ported from cookie_util_unittest.cc: GetCookieDomainWithString_DifferentSubdomain.
#[test]
fn get_cookie_domain_with_string_different_subdomain() {
    let fixture = fixture();
    let mut status = CookieInclusionStatus::default();
    assert_eq!(
        get_cookie_domain_with_string(
            &fixture.env(),
            &gurl("http://l.globex.com"),
            "portal.globex.com",
            &mut status
        ),
        None
    );
    assert!(status.has_exactly_exclusion_reasons_for_testing(exclusions(&[])));
    assert_eq!(
        get_cookie_domain_with_string(
            &fixture.env(),
            &gurl("http://portal.globex.com"),
            "l.globex.com",
            &mut status
        ),
        None
    );
    assert!(status.has_exactly_exclusion_reasons_for_testing(exclusions(&[])));
}

// Ported from cookie_util_unittest.cc: GetCookieDomainWithString_NoUrlHost.
#[test]
fn get_cookie_domain_with_string_no_url_host() {
    let fixture = fixture();
    let mut status = CookieInclusionStatus::default();
    assert_eq!(
        get_cookie_domain_with_string(
            &fixture.env(),
            &gurl("file:///C:/bar.html"),
            "",
            &mut status
        )
        .as_deref(),
        Some("")
    );
}

// Ported from cookie_util_unittest.cc: GetCookieDomainWithString_TrailingDots.
#[test]
fn get_cookie_domain_with_string_trailing_dots() {
    let fixture = fixture();
    let mut status = CookieInclusionStatus::default();
    assert_eq!(
        get_cookie_domain_with_string(
            &fixture.env(),
            &gurl("http://foo.com../"),
            "foo.com..",
            &mut status
        ),
        None
    );
    assert!(status.has_exactly_exclusion_reasons_for_testing(exclusions(&[])));
}

// Ported from cookie_util_unittest.cc: IsCookieUrlHostValid.
#[test]
fn is_cookie_url_host_valid() {
    let fixture = fixture();
    let long_label = "a".repeat(64);
    let max_label = "a".repeat(63);
    let tests: Vec<(String, bool)> = vec![
        // Invalid hosts.
        ("http://a!b.example.com:8080/".into(), false),
        ("https://a!b.example.com/".into(), false),
        ("ws://a!b.example.com/".into(), false),
        ("wss://a$b.example.com/".into(), false),
        ("http://example._com/".into(), false),
        ("http://_intranet/".into(), false),
        ("http://foo.com../".into(), false),
        (format!("http://{long_label}.example.com/"), false),
        // Valid hosts.
        (format!("http://{max_label}.example.com/"), true),
        ("http://example.com/".into(), true),
        ("https://x.example.com:8080/".into(), true),
        ("http://example.com./".into(), true),
        ("http://_foo.example.com/".into(), true),
        ("http://127.0.0.1:8080/".into(), true),
        ("http://[::1]:8080/".into(), true),
        ("https://[2001:db8::1]/".into(), true),
        ("file:///C:/bar.html".into(), true),
        ("file://server/share/file.html".into(), true),
        ("file://my%20server/share/file.html".into(), true),
        (
            "chrome-extension://abcdefghijklmnopabcdefghijklmnop/index.html".into(),
            true,
        ),
        ("foo://LOCALhost".into(), true),
        ("git://HOST".into(), true),
        ("custom://a!b.example.com/".into(), true),
    ];
    for (url, expected) in tests {
        assert_eq!(
            cookie_util::is_cookie_url_host_valid(&fixture.env(), &gurl(&url)),
            expected,
            "{url}"
        );
    }
}

// Ported from cookie_util_unittest.cc:
// GetCookieDomainWithString_TrailingDots_NotMatchingUrlHost.
#[test]
fn get_cookie_domain_with_string_trailing_dots_not_matching_url_host() {
    let fixture = fixture();
    let mut status = CookieInclusionStatus::default();
    assert_eq!(
        get_cookie_domain_with_string(
            &fixture.env(),
            &gurl("http://foo.com/"),
            ".foo.com..",
            &mut status
        ),
        None
    );
    assert!(status
        .has_exactly_exclusion_reasons_for_testing(exclusions(&[ExclusionReason::DomainMismatch])));
    assert_eq!(
        get_cookie_domain_with_string(
            &fixture.env(),
            &gurl("http://foo.com/"),
            ".foo.com.",
            &mut status
        ),
        None
    );
    assert!(status
        .has_exactly_exclusion_reasons_for_testing(exclusions(&[ExclusionReason::DomainMismatch])));
}

// Ported from cookie_util_unittest.cc: GetCookieDomainWithString_UrlHostIP.
#[test]
fn get_cookie_domain_with_string_url_host_ip() {
    let fixture = fixture();
    let mut status = CookieInclusionStatus::default();
    assert_eq!(
        get_cookie_domain_with_string(
            &fixture.env(),
            &gurl("http://192.0.2.3/"),
            "192.0.2.3",
            &mut status
        )
        .as_deref(),
        Some("192.0.2.3")
    );
}

// Ported from cookie_util_unittest.cc: GetCookieDomainWithString_UrlHostIP_DomainCookie.
#[test]
fn get_cookie_domain_with_string_url_host_ip_domain_cookie() {
    let fixture = fixture();
    let mut status = CookieInclusionStatus::default();
    assert_eq!(
        get_cookie_domain_with_string(
            &fixture.env(),
            &gurl("http://192.0.2.3/"),
            ".192.0.2.3",
            &mut status
        )
        .as_deref(),
        // No dot.
        Some("192.0.2.3")
    );
}

// Ported from cookie_util_unittest.cc:
// GetCookieDomainWithString_Invalid_UrlHostIP_SubDomain.
#[test]
fn get_cookie_domain_with_string_invalid_url_host_ip_sub_domain() {
    let fixture = fixture();
    let mut status = CookieInclusionStatus::default();
    assert_eq!(
        get_cookie_domain_with_string(
            &fixture.env(),
            &gurl("http://192.0.2.3/"),
            "192",
            &mut status
        ),
        None
    );
    assert_eq!(
        get_cookie_domain_with_string(
            &fixture.env(),
            &gurl("http://0.0.16.0/0000000"),
            "00000000",
            &mut status
        ),
        None
    );
}

// Ported from cookie_util_unittest.cc: GetCookieDomainWithString_UnknownRegistry.
#[test]
fn get_cookie_domain_with_string_unknown_registry() {
    let fixture = fixture();
    let mut status = CookieInclusionStatus::default();
    assert_eq!(
        get_cookie_domain_with_string(&fixture.env(), &gurl("http://bar/"), "bar", &mut status)
            .as_deref(),
        Some("bar")
    );
}

fn epoch_seconds(time: Time) -> f64 {
    (time - Time::UNIX_EPOCH).in_secs_f64()
}

// Ported from cookie_util_unittest.cc: TestCookieDateParsing.
#[test]
fn test_cookie_date_parsing() {
    let tests: &[(&str, bool, f64)] = &[
        ("Sat, 15-Apr-17 21:01:22 GMT", true, 1492290082.0),
        ("Thu, 19-Apr-2007 16:00:00 GMT", true, 1176998400.0),
        ("Wed, 25 Apr 2007 21:02:13 GMT", true, 1177534933.0),
        ("Thu, 19/Apr\\2007 16:00:00 GMT", true, 1176998400.0),
        ("Fri, 1 Jan 2010 01:01:50 GMT", true, 1262307710.0),
        ("Wednesday, 1-Jan-2003 00:00:00 GMT", true, 1041379200.0),
        (", 1-Jan-2003 00:00:00 GMT", true, 1041379200.0),
        (" 1-Jan-2003 00:00:00 GMT", true, 1041379200.0),
        ("1-Jan-2003 00:00:00 GMT", true, 1041379200.0),
        ("Wed,18-Apr-07 22:50:12 GMT", true, 1176936612.0),
        ("WillyWonka  , 18-Apr-07 22:50:12 GMT", true, 1176936612.0),
        ("WillyWonka  , 18-Apr-07 22:50:12", true, 1176936612.0),
        ("WillyWonka  ,  18-apr-07   22:50:12", true, 1176936612.0),
        ("Mon, 18-Apr-1977 22:50:13 GMT", true, 230251813.0),
        ("Mon, 18-Apr-77 22:50:13 GMT", true, 230251813.0),
        // If the cookie came in with the expiration quoted (which in terms of
        // the RFC you shouldn't do), we will get string quoted.  Bug 1261605.
        ("\"Sat, 15-Apr-17\\\"21:01:22\\\"GMT\"", true, 1492290082.0),
        // Test with full month names and partial names.
        ("Partyday, 18- April-07 22:50:12", true, 1176936612.0),
        ("Partyday, 18 - Apri-07 22:50:12", true, 1176936612.0),
        ("Wednes, 1-Januar-2003 00:00:00 GMT", true, 1041379200.0),
        // Test that we always take GMT even with other time zones or bogus
        // values.  The RFC says everything should be GMT, and in the worst case
        // we are 24 hours off because of zone issues.
        ("Sat, 15-Apr-17 21:01:22", true, 1492290082.0),
        ("Sat, 15-Apr-17 21:01:22 GMT-2", true, 1492290082.0),
        ("Sat, 15-Apr-17 21:01:22 GMT BLAH", true, 1492290082.0),
        ("Sat, 15-Apr-17 21:01:22 GMT-0400", true, 1492290082.0),
        ("Sat, 15-Apr-17 21:01:22 GMT-0400 (EDT)", true, 1492290082.0),
        ("Sat, 15-Apr-17 21:01:22 DST", true, 1492290082.0),
        ("Sat, 15-Apr-17 21:01:22 -0400", true, 1492290082.0),
        ("Sat, 15-Apr-17 21:01:22 (hello there)", true, 1492290082.0),
        // Test that if we encounter multiple : fields, that we take the first
        // that correctly parses.
        ("Sat, 15-Apr-17 21:01:22 11:22:33", true, 1492290082.0),
        ("Sat, 15-Apr-17 ::00 21:01:22", true, 1492290082.0),
        ("Sat, 15-Apr-17 boink:z 21:01:22", true, 1492290082.0),
        // We take the first, which in this case is invalid.
        ("Sat, 15-Apr-17 91:22:33 21:01:22", false, 0.0),
        // amazon.com formats their cookie expiration like this.
        ("Thu Apr 18 22:50:12 2007 GMT", true, 1176936612.0),
        // Test that hh:mm:ss can occur anywhere.
        ("22:50:12 Thu Apr 18 2007 GMT", true, 1176936612.0),
        ("Thu 22:50:12 Apr 18 2007 GMT", true, 1176936612.0),
        ("Thu Apr 22:50:12 18 2007 GMT", true, 1176936612.0),
        ("Thu Apr 18 22:50:12 2007 GMT", true, 1176936612.0),
        ("Thu Apr 18 2007 22:50:12 GMT", true, 1176936612.0),
        ("Thu Apr 18 2007 GMT 22:50:12", true, 1176936612.0),
        // Test that the day and year can be anywhere if they are unambigious.
        ("Sat, 15-Apr-17 21:01:22 GMT", true, 1492290082.0),
        ("15-Sat, Apr-17 21:01:22 GMT", true, 1492290082.0),
        ("15-Sat, Apr 21:01:22 GMT 17", true, 1492290082.0),
        ("15-Sat, Apr 21:01:22 GMT 2017", true, 1492290082.0),
        ("15 Apr 21:01:22 2017", true, 1492290082.0),
        ("15 17 Apr 21:01:22", true, 1492290082.0),
        ("Apr 15 17 21:01:22", true, 1492290082.0),
        ("Apr 15 21:01:22 17", true, 1492290082.0),
        ("2017 April 15 21:01:22", true, 1492290082.0),
        ("15 April 2017 21:01:22", true, 1492290082.0),
        // Test two-digit abbreviated year numbers.
        ("1-Jan-71 00:00:00 GMT", true, 31536000.0), // 1971
        ("1-Jan-70 00:00:00 GMT", true, 0.0),        // 1970
        ("1-Jan-69 00:00:00 GMT", true, 3124224000.0), // 2069
        ("1-Jan-68 00:00:00 GMT", true, 3092601600.0), // 2068
        // Some invalid dates
        ("98 April 17 21:01:22", false, 0.0),
        ("Thu, 012-Aug-2008 20:49:07 GMT", false, 0.0),
        ("Thu, 12-Aug-9999999999 20:49:07 GMT", false, 0.0),
        ("Thu, 999999999999-Aug-2007 20:49:07 GMT", false, 0.0),
        ("Thu, 12-Aug-2007 20:61:99999999999 GMT", false, 0.0),
        ("IAintNoDateFool", false, 0.0),
        ("1600 April 33 21:01:22", false, 0.0),
        ("1970 April 33 21:01:22", false, 0.0),
        ("Thu, 33-Aug-31841 20:49:07 GMT", false, 0.0),
    ];
    for &(input, valid, epoch) in tests {
        let parsed_time = cookie_util::parse_cookie_expiration_time(input);
        if !valid {
            assert!(parsed_time.is_null(), "{input}");
            continue;
        }
        assert!(!parsed_time.is_null(), "{input}");
        assert_eq!(epoch, epoch_seconds(parsed_time), "{input}");
    }
}

// Ported from cookie_util_unittest.cc: ParseCookieExpirationTimeBeyond2038.
#[test]
fn parse_cookie_expiration_time_beyond_2038() {
    let tests = [
        "Thu, 12-Aug-31841 20:49:07 GMT",
        "2039 April 15 21:01:22",
        "2039 April 15 21:01:22",
        "2038 April 15 21:01:22",
        "15 April 69 21:01:22",
        "15 April 68, 21:01:22",
    ];
    // Jan 2038 is 365 * 68 days after the Unix epoch, roughly.
    let almost_jan_2038 = Time::UNIX_EPOCH + TimeDelta::from_secs(365 * 68 * 86_400);
    for test in tests {
        let parsed_time = cookie_util::parse_cookie_expiration_time(test);
        assert!(!parsed_time.is_null(), "{test}");
        assert!(almost_jan_2038 < parsed_time, "{test}");
    }
}

// Ported from cookie_util_unittest.cc: ParseCookieExpirationTimeBefore1970.
#[test]
fn parse_cookie_expiration_time_before_1970() {
    let tests = [
        // Times around the Unix epoch.
        "1970 Jan 1 00:00:00",
        "1969 March 3 21:01:22",
        // Two digit year abbreviations.
        "1-Jan-70 00:00:00",
        "Jan 1, 70 00:00:00",
        // Times around the Windows epoch.
        "1601 Jan 1 00:00:00",
        "1600 April 15 21:01:22",
        // Times around kExplodedMinYear on Mac.
        "1902 Jan 1 00:00:00",
        "1901 Jan 1 00:00:00",
    ];
    for test in tests {
        let parsed_time = cookie_util::parse_cookie_expiration_time(test);
        assert!(!parsed_time.is_null(), "{test}");
        assert!(parsed_time <= Time::UNIX_EPOCH, "{test}");
    }
}

// The parse and serialize cases of `RequestCookieParsingTest` (C++).
type ParsedPairs = Vec<(String, String)>;

fn pairs(items: &[(&str, &str)]) -> Vec<(String, String)> {
    items
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

// Ported from cookie_util_unittest.cc: TestRequestCookieParsing.
#[test]
fn test_request_cookie_parsing() {
    let tests: [(&str, Vec<(String, String)>); 5] = [
        ("key=value", pairs(&[("key", "value")])),
        (
            "key1=value1; key2=value2",
            pairs(&[("key1", "value1"), ("key2", "value2")]),
        ),
        (
            "key=; otherkey=1234",
            pairs(&[("key", ""), ("otherkey", "1234")]),
        ),
        (
            "key=; a2=s=(./&t=:&u=a#$; a3=+~",
            pairs(&[("key", ""), ("a2", "s=(./&t=:&u=a#$"), ("a3", "+~")]),
        ),
        (
            "key=\"abcdef\"; otherkey=1234",
            pairs(&[("key", "\"abcdef\""), ("otherkey", "1234")]),
        ),
    ];
    for (i, (input, parsed)) in tests.iter().enumerate() {
        assert_eq!(
            &cookie_util::parse_request_cookie_line(input),
            parsed,
            "test {i}"
        );
        assert_eq!(
            &cookie_util::serialize_request_cookie_line(parsed),
            input,
            "test {i}"
        );
    }
}

// Ported from cookie_util_unittest.cc: TestRequestCookieParsing_Malformed.
#[test]
fn test_request_cookie_parsing_malformed() {
    // (input, parsed, serialized)
    let tests: [(&str, ParsedPairs, &str); 5] = [
        ("key", pairs(&[("key", "")]), "key="),
        ("key=\"abcdef", pairs(&[]), ""),
        ("key=\"abcdef; otherkey=1234", pairs(&[]), ""),
        (
            "key=\"abcdef; otherkey=\"1234\"",
            pairs(&[("key", "\"abcdef; otherkey=\""), ("234\"", "")]),
            "key=\"abcdef; otherkey=\"; 234\"=",
        ),
        (
            "key=abcdef; otherkey=\"1234",
            pairs(&[("key", "abcdef")]),
            "key=abcdef",
        ),
    ];
    for (i, (input, parsed, serialized)) in tests.iter().enumerate() {
        assert_eq!(
            &cookie_util::parse_request_cookie_line(input),
            parsed,
            "test {i}"
        );
        assert_eq!(
            &cookie_util::serialize_request_cookie_line(parsed),
            serialized,
            "test {i}"
        );
    }
}

// Ported from cookie_util_unittest.cc: TestGetEffectiveDomain.
#[test]
fn test_get_effective_domain() {
    let fixture = fixture();
    let env = fixture.env();
    assert_eq!(
        cookie_util::get_effective_domain(&env, "http", "www.example.com"),
        "example.com"
    );
    assert_eq!(
        cookie_util::get_effective_domain(&env, "https", "www.example.com"),
        "example.com"
    );
    assert_eq!(
        cookie_util::get_effective_domain(&env, "ws", "www.example.com"),
        "example.com"
    );
    assert_eq!(
        cookie_util::get_effective_domain(&env, "wss", "www.example.com"),
        "example.com"
    );
    assert_eq!(
        cookie_util::get_effective_domain(&env, "ftp", "www.example.com"),
        "www.example.com"
    );
}

// Ported from cookie_util_unittest.cc: CookieDomainAndPathToURL.
#[test]
fn cookie_domain_and_path_to_url() {
    let tests = [
        ("a.com", "/", true, "https://a.com/"),
        ("a.com", "/", false, "http://a.com/"),
        (".a.com", "/", true, "https://a.com/"),
        (".a.com", "/", false, "http://a.com/"),
        ("b.a.com", "/", true, "https://b.a.com/"),
        ("b.a.com", "/", false, "http://b.a.com/"),
        ("a.com", "/example/path", true, "https://a.com/example/path"),
        (
            ".a.com",
            "/example/path",
            false,
            "http://a.com/example/path",
        ),
        (
            "b.a.com",
            "/example/path",
            true,
            "https://b.a.com/example/path",
        ),
        (
            ".b.a.com",
            "/example/path",
            false,
            "http://b.a.com/example/path",
        ),
    ];
    for (domain, path, is_https, expected_url) in tests {
        let url1 = cookie_util::cookie_domain_and_path_to_url_for_is_https(domain, path, is_https);
        let url2 = cookie_util::cookie_domain_and_path_to_url_for_scheme(
            domain,
            path,
            if is_https { "https" } else { "http" },
        );
        // Both overloads give the same URL.
        assert_eq!(url1.spec(), url2.spec(), "{domain} {path}");
        assert_eq!(url1.spec(), gurl(expected_url).spec(), "{domain} {path}");
    }
}

// Ported from cookie_util_unittest.cc: SimulatedCookieSource.
#[test]
fn simulated_cookie_source() {
    use crate::canonical_cookie::CanonicalCookie;
    use net_cookies_s2::cookie_constants::CookieSourceType;

    let fixture = fixture();
    let env = fixture.env();
    let secure_url = gurl("https://b.a.com");
    let insecure_url = gurl("http://b.a.com");
    let tests = [
        ("cookie=foo", "http", "http://b.a.com/"),
        ("cookie=foo", "https", "https://b.a.com/"),
        ("cookie=foo", "wss", "wss://b.a.com/"),
        ("cookie=foo", "file", "file://b.a.com/"),
        ("cookie=foo; Domain=b.a.com", "https", "https://b.a.com/"),
        ("cookie=foo; Domain=a.com", "https", "https://a.com/"),
        ("cookie=foo; Domain=.b.a.com", "https", "https://b.a.com/"),
        ("cookie=foo; Domain=.a.com", "https", "https://a.com/"),
        ("cookie=foo; Path=/", "https", "https://b.a.com/"),
        ("cookie=foo; Path=/bar", "https", "https://b.a.com/bar"),
        (
            "cookie=foo; Domain=b.a.com; Path=/",
            "https",
            "https://b.a.com/",
        ),
        (
            "cookie=foo; Domain=b.a.com; Path=/bar",
            "https",
            "https://b.a.com/bar",
        ),
        (
            "cookie=foo; Domain=a.com; Path=/",
            "https",
            "https://a.com/",
        ),
        (
            "cookie=foo; Domain=a.com; Path=/bar",
            "https",
            "https://a.com/bar",
        ),
    ];
    for (line, source_scheme, expected) in tests {
        // It does not depend on the cookie's secureness or actual source scheme.
        let cookies = [
            (&insecure_url, line.to_owned()),
            (&secure_url, line.to_owned()),
            (&secure_url, format!("{line}; Secure")),
        ];
        for (url, cookie_line) in cookies {
            let cookie = CanonicalCookie::create_for_testing(
                &env,
                url,
                &cookie_line,
                fixture.now,
                CookieSourceType::Other,
                None,
                None,
                None,
            )
            .expect("the cookie is valid");
            let simulated_source = cookie_util::simulated_cookie_source(&cookie, source_scheme);
            assert_eq!(
                simulated_source.spec(),
                gurl(expected).spec(),
                "{cookie_line} {source_scheme}"
            );
        }
    }
}

// Ported from cookie_util_unittest.cc: PrefixedCookies.
#[test]
fn prefixed_cookies() {
    use net_cookies_s2::cookie_constants::CookiePrefix;
    use url_s2::gurl::GURL;

    let secure_url = gurl("https://b.a.com");
    let insecure_url = gurl("http://b.a.com");
    let trusted_url = gurl("http://localhost");
    // (prefix, url, expect_success, secure, domain, path, http_only)
    let tests: Vec<(CookiePrefix, &GURL, bool, bool, &str, &str, bool)> = vec![
        (CookiePrefix::Host, &secure_url, true, true, "", "/", true),
        (
            CookiePrefix::Host,
            &insecure_url,
            false,
            true,
            "",
            "/",
            true,
        ),
        (CookiePrefix::Host, &trusted_url, true, true, "", "/", true),
        (CookiePrefix::Secure, &secure_url, true, true, "", "/", true),
        (
            CookiePrefix::Secure,
            &insecure_url,
            false,
            true,
            "",
            "/",
            true,
        ),
        (
            CookiePrefix::Secure,
            &trusted_url,
            true,
            true,
            "",
            "/",
            true,
        ),
        (CookiePrefix::Host, &secure_url, false, false, "", "/", true),
        (
            CookiePrefix::Host,
            &trusted_url,
            false,
            false,
            "",
            "/",
            true,
        ),
        (
            CookiePrefix::Secure,
            &secure_url,
            false,
            false,
            "",
            "/",
            true,
        ),
        (
            CookiePrefix::Secure,
            &trusted_url,
            false,
            false,
            "",
            "/",
            true,
        ),
        (
            CookiePrefix::Host,
            &secure_url,
            false,
            true,
            "foo.com",
            "/",
            true,
        ),
        (
            CookiePrefix::Host,
            &trusted_url,
            false,
            true,
            "foo.com",
            "/",
            true,
        ),
        (
            CookiePrefix::Host,
            &secure_url,
            false,
            true,
            "",
            "/path",
            true,
        ),
        (
            CookiePrefix::Host,
            &trusted_url,
            false,
            true,
            "",
            "/path",
            true,
        ),
        (CookiePrefix::Http, &secure_url, true, true, "", "/", true),
        (
            CookiePrefix::Http,
            &secure_url,
            true,
            true,
            "",
            "/cookies/",
            true,
        ),
        (
            CookiePrefix::Http,
            &insecure_url,
            false,
            true,
            "",
            "/",
            true,
        ),
        (CookiePrefix::Http, &secure_url, false, false, "", "/", true),
        (
            CookiePrefix::Http,
            &secure_url,
            true,
            true,
            "",
            "/cookies/",
            true,
        ),
        (CookiePrefix::Http, &trusted_url, true, true, "", "/", true),
        (
            CookiePrefix::Http,
            &trusted_url,
            true,
            true,
            "",
            "/cookies/",
            true,
        ),
        (CookiePrefix::Http, &secure_url, false, true, "", "/", false),
        (
            CookiePrefix::Http,
            &trusted_url,
            false,
            true,
            "",
            "/",
            false,
        ),
        (CookiePrefix::Http, &secure_url, false, true, "", "/", false),
        (
            CookiePrefix::Http,
            &trusted_url,
            false,
            true,
            "",
            "/",
            false,
        ),
        (
            CookiePrefix::Http,
            &insecure_url,
            false,
            true,
            "",
            "/",
            true,
        ),
        (CookiePrefix::Http, &secure_url, false, false, "", "/", true),
        (
            CookiePrefix::Http,
            &secure_url,
            false,
            false,
            "",
            "/cookies/",
            true,
        ),
        (
            CookiePrefix::HostHttp,
            &secure_url,
            true,
            true,
            "",
            "/",
            true,
        ),
        (
            CookiePrefix::HostHttp,
            &trusted_url,
            true,
            true,
            "",
            "/",
            true,
        ),
        (
            CookiePrefix::HostHttp,
            &secure_url,
            false,
            true,
            "foo.com",
            "/",
            true,
        ),
        (
            CookiePrefix::HostHttp,
            &trusted_url,
            false,
            true,
            "foo.com",
            "/",
            true,
        ),
        (
            CookiePrefix::HostHttp,
            &secure_url,
            false,
            true,
            "",
            "/",
            false,
        ),
        (
            CookiePrefix::HostHttp,
            &trusted_url,
            false,
            true,
            "",
            "/",
            false,
        ),
    ];
    let fixture = fixture();
    let deps = fixture.env().deps;
    for (prefix, url, expect_success, secure, domain, path, http_only) in tests {
        assert_eq!(
            cookie_util::is_cookie_prefix_valid(
                deps,
                prefix,
                Some(url),
                secure,
                http_only,
                domain,
                path
            ),
            expect_success,
            "{prefix:?} {} {secure} {domain} {path} {http_only}",
            url.spec().escape_ascii()
        );
    }
}

// Ported from cookie_util_unittest.cc: PrefixedCookiesWithoutUrl.
#[test]
fn prefixed_cookies_without_url() {
    use net_cookies_s2::cookie_constants::CookiePrefix;

    // (prefix, expect_success, secure, http_only, domain, path). The domain is
    // the normalized host-only form, "example.com", unless a test changes it.
    let tests: Vec<(CookiePrefix, bool, bool, bool, &str, &str)> = vec![
        (CookiePrefix::Secure, true, true, true, "example.com", "/"),
        (CookiePrefix::Secure, false, false, true, "example.com", "/"),
        (CookiePrefix::Host, true, true, true, "example.com", "/"),
        (CookiePrefix::Host, false, false, true, "example.com", "/"),
        (CookiePrefix::Host, false, true, true, ".example.com", "/"),
        (CookiePrefix::Host, false, true, true, "", "/"),
        (
            CookiePrefix::Host,
            false,
            true,
            true,
            "example.com",
            "/path",
        ),
        (CookiePrefix::Http, true, true, true, "example.com", "/"),
        (CookiePrefix::Http, false, false, true, "example.com", "/"),
        (CookiePrefix::Http, false, true, false, "example.com", "/"),
        (CookiePrefix::Http, true, true, true, "example.com", "/path"),
        (CookiePrefix::HostHttp, true, true, true, "example.com", "/"),
        (
            CookiePrefix::HostHttp,
            false,
            false,
            true,
            "example.com",
            "/",
        ),
        (
            CookiePrefix::HostHttp,
            false,
            true,
            false,
            "example.com",
            "/",
        ),
        (
            CookiePrefix::HostHttp,
            false,
            true,
            true,
            ".example.com",
            "/",
        ),
        (CookiePrefix::HostHttp, false, true, true, "", "/"),
        (
            CookiePrefix::HostHttp,
            false,
            true,
            true,
            "example.com",
            "/path",
        ),
        (CookiePrefix::None, true, true, true, "example.com", "/"),
    ];
    let fixture = fixture();
    let deps = fixture.env().deps;
    for (prefix, expect_success, secure, http_only, domain, path) in tests {
        assert_eq!(
            cookie_util::is_cookie_prefix_valid(
                deps, prefix, None, secure, http_only, domain, path
            ),
            expect_success,
            "{prefix:?} {secure} {http_only} {domain} {path}"
        );
    }
}

// Ported from cookie_util_unittest.cc: IsCookiePartitionedValid.
#[test]
fn is_cookie_partitioned_valid() {
    use net_cookies_s2::cookie_partition_key::{AncestorChainBit, CookiePartitionKey};
    use url_s2::gurl::GURL;

    let fixture = fixture();
    let env = fixture.env();
    let key = |url: &GURL, bit: AncestorChainBit, nonce: Option<_>| {
        CookiePartitionKey::from_url_for_testing(env.deps, env.suffixes, url, bit, nonce)
    };
    let http = gurl("http://example.com");
    let localhost = gurl("http://localhost");
    let https = gurl("https://example.com");
    let unnonced = key(&gurl("https://site.com"), AncestorChainBit::SameSite, None);
    let nonced = key(
        &gurl("https://site.com"),
        AncestorChainBit::CrossSite,
        Some(chromium_base::token::UnguessableToken::create(
            &chromium_base::token::SystemRandom,
        )),
    );
    // (url, secure, partition key, expected)
    let cases: Vec<(Option<&GURL>, bool, Option<&CookiePartitionKey>, bool)> = vec![
        (None, false, None, true),
        (None, false, Some(&unnonced), false),
        (None, false, Some(&nonced), true),
        (None, true, None, true),
        (None, true, Some(&unnonced), true),
        (None, true, Some(&nonced), true),
        (Some(&http), false, None, true),
        (Some(&http), false, Some(&unnonced), false),
        (Some(&http), false, Some(&nonced), true),
        (Some(&http), true, None, true),
        (Some(&http), true, Some(&unnonced), false),
        (Some(&http), true, Some(&nonced), true),
        (Some(&localhost), false, None, true),
        (Some(&localhost), false, Some(&unnonced), false),
        (Some(&localhost), false, Some(&nonced), true),
        (Some(&localhost), true, None, true),
        (Some(&localhost), true, Some(&unnonced), true),
        (Some(&localhost), true, Some(&nonced), true),
        (Some(&https), false, None, true),
        (Some(&https), false, Some(&unnonced), false),
        (Some(&https), false, Some(&nonced), true),
        (Some(&https), true, None, true),
        (Some(&https), true, Some(&unnonced), true),
        (Some(&https), true, Some(&nonced), true),
    ];
    for (url, secure, partition_key, expected) in cases {
        assert_eq!(
            cookie_util::is_cookie_partitioned_valid(url, secure, partition_key),
            expected,
            "{url:?} {secure} {partition_key:?}"
        );
    }
}

// Ported from cookie_util_unittest.cc: TestHasHiddenPrefixName.
#[test]
fn test_has_hidden_prefix_name() {
    let cases: &[(&str, bool)] = &[
        ("", false),
        ("  ", false),
        ("foobar=", false),
        ("foo=bar", false),
        (" \t ", false),
        ("\t", false),
        ("__Secure=-", false),
        ("__Secure=-abc", false),
        ("__Secur=e-abc", false),
        ("__Secureabc", false),
        ("__Host=-", false),
        ("__Host=-abc", false),
        ("__Hos=t-abc", false),
        ("_Host", false),
        ("a__Host-abc=123", false),
        ("a__Secure-abc=123", false),
        ("__Secure-abc", true),
        ("__Host-abc", true),
        ("   __Secure-abc", true),
        ("\t__Host-", true),
        ("__Host-=", true),
        ("__Host-=123", true),
        ("__host-=123", true),
        ("__HOST-=123", true),
        ("__HoSt-=123", true),
        ("__Host-abc=", true),
        ("__Host-abc=123", true),
        (" __Host-abc=123", true),
        ("    __Host-abc=", true),
        ("\t\t\t\t\t__Host-abc=123", true),
        ("\t __Host-abc=", true),
        ("__Secure-=", true),
        ("__Secure-=123", true),
        ("__secure-=123", true),
        ("__SECURE-=123", true),
        ("__SeCuRe-=123", true),
        ("__Secure-abc=", true),
        ("__Secure-abc=123", true),
        (" __Secure-abc=123", true),
        ("    __Secure-abc=", true),
        ("\t\t\t\t\t__Secure-abc=123", true),
        ("\t __Secure-abc=", true),
        ("__Secure-abc=123=d=4=fg=", true),
    ];
    for &(value, result) in cases {
        assert_eq!(
            cookie_util::has_hidden_prefix_name(value),
            result,
            "{value}"
        );
    }
}

// Ported from cookie_util_unittest.cc: TestHasHiddenPrefixNameWithHttpPrefix.
#[test]
fn test_has_hidden_prefix_name_with_http_prefix() {
    let cases: &[(&str, bool)] = &[
        ("", false),
        ("foobar=", false),
        ("foo=bar", false),
        ("__Http=-abc", false),
        ("__Htt=p-abc", false),
        ("__Httpabc", false),
        ("a__Http-abc=123", false),
        ("__Http-", true),
        ("__Http-abc", true),
        ("__Http-abc=", true),
        ("__Http-abc=123", true),
        ("   __Http-abc", true),
        ("\t__Http-", true),
        ("__Http-=", true),
        ("__Http-=123", true),
        ("__http-=123", true),
        ("__HTTP-=123", true),
        ("__HtTp-=123", true),
        (" __Http-abc=123", true),
        ("    __Http-abc=", true),
        ("\t\t\t\t\t__Http-abc=123", true),
        ("\t __Http-abc=", true),
        ("__Http-abc=123=d=4=fg=", true),
    ];
    for &(value, result) in cases {
        assert_eq!(
            cookie_util::has_hidden_prefix_name(value),
            result,
            "{value}"
        );
    }
}

// Ported from cookie_util_unittest.cc: TestHasHiddenPrefixNameWithHostHttpPrefix.
#[test]
fn test_has_hidden_prefix_name_with_host_http_prefix() {
    let cases: &[(&str, bool)] = &[
        ("", false),
        ("foobar=", false),
        ("foo=bar", false),
        ("a__Host-Http-abc=123", false),
        ("__Host-", true),
        ("__Host-abc", true),
        ("__Host-Htt=p-abc", true),
        ("__Host-Httpabc", true),
        ("__Host-Http-", true),
        ("__Host-Http-abc", true),
        ("__Host-Http-abc=", true),
        ("__Host-Http-abc=123", true),
        ("   __Host-Http-abc", true),
        ("\t__Host-Http-", true),
        ("__Host-Http-=", true),
        ("__Host-Http-=123", true),
        ("__host-http-=123", true),
        ("__HOST-HTTP-=123", true),
        ("__HoSt-HtTp-=123", true),
        (" __Host-Http-abc=123", true),
        ("    __Host-Http-abc=", true),
        ("\t\t\t\t\t__Host-Http-abc=123", true),
        ("\t __Host-Http-abc=", true),
        ("__Host-Http-abc=123=d=4=fg=", true),
    ];
    for &(value, result) in cases {
        assert_eq!(
            cookie_util::has_hidden_prefix_name(value),
            result,
            "{value}"
        );
    }
}

// The `CookieUtilComputeSameSiteContextTest` fixture (C++). Each test runs for
// the four combinations of its two parameters: whether the results are
// schemeful, and whether SameSite considers the redirect chain.
mod same_site {
    use net_cookies_s2::cookie_options::{
        ContextDowngradeType, ContextRedirectTypeBug1221316, ContextType, SameSiteCookieContext,
    };
    use net_cookies_s2::site_for_cookies::SiteForCookies;
    use url_parse_s1::gurl;
    use url_s2::gurl::GURL;
    use url_s3::origin::Origin;

    use crate::test_support::Fixture;

    use super::fixture;

    // The four (schemeful, considers redirect chain) parameter combinations.
    pub(super) const PARAMS: [(bool, bool); 4] =
        [(false, false), (false, true), (true, false), (true, true)];

    pub(super) struct Suite {
        pub(super) fixture: Fixture,
        pub(super) schemeful: bool,
        pub(super) urls: Urls,
    }

    pub(super) struct Urls {
        pub(super) site: GURL,
        pub(super) site_with_path: GURL,
        pub(super) secure_site: GURL,
        pub(super) cross_site: GURL,
        pub(super) secure_cross_site: GURL,
        pub(super) subdomain: GURL,
        pub(super) secure_subdomain: GURL,
        pub(super) ws: GURL,
        pub(super) wss: GURL,
        pub(super) null_sfc: SiteForCookies,
        pub(super) site_sfc: SiteForCookies,
        pub(super) secure_site_sfc: SiteForCookies,
        pub(super) cross_site_sfc: SiteForCookies,
        pub(super) secure_cross_site_sfc: SiteForCookies,
        pub(super) browser_initiated: Option<Origin>,
        pub(super) opaque_initiator: Option<Origin>,
        pub(super) site_initiator: Option<Origin>,
        pub(super) secure_site_initiator: Option<Origin>,
        pub(super) cross_site_initiator: Option<Origin>,
        pub(super) secure_cross_site_initiator: Option<Origin>,
        pub(super) subdomain_initiator: Option<Origin>,
        pub(super) secure_subdomain_initiator: Option<Origin>,
        pub(super) unrelated_initiator: Option<Origin>,
    }

    impl Suite {
        pub(super) fn new(schemeful: bool, considers_redirect_chain: bool) -> Self {
            let mut fixture = fixture();
            fixture.features.set_enabled(
                &net_base_s3::features::COOKIE_SAME_SITE_CONSIDERS_REDIRECT_CHAIN,
                considers_redirect_chain,
            );
            let env = fixture.env();
            let deps = env.deps;
            let graph = env.suffixes;
            let site = gurl("http://example.test/");
            let secure_site = gurl("https://example.test/");
            let cross_site = gurl("http://notexample.test/");
            let secure_cross_site = gurl("https://notexample.test/");
            let subdomain = gurl("http://subdomain.example.test/");
            let secure_subdomain = gurl("https://subdomain.example.test/");
            let origin = |url: &GURL| Some(Origin::create(deps, url));
            let urls = Urls {
                site_sfc: SiteForCookies::from_url(deps, graph, &site),
                secure_site_sfc: SiteForCookies::from_url(deps, graph, &secure_site),
                cross_site_sfc: SiteForCookies::from_url(deps, graph, &cross_site),
                secure_cross_site_sfc: SiteForCookies::from_url(deps, graph, &secure_cross_site),
                null_sfc: SiteForCookies::default(),
                browser_initiated: None,
                opaque_initiator: Some(Origin::new()),
                site_initiator: origin(&site),
                secure_site_initiator: origin(&secure_site),
                cross_site_initiator: origin(&cross_site),
                secure_cross_site_initiator: origin(&secure_cross_site),
                subdomain_initiator: origin(&subdomain),
                secure_subdomain_initiator: origin(&secure_subdomain),
                unrelated_initiator: origin(&gurl("https://unrelated.test/")),
                site_with_path: gurl("http://example.test/path"),
                ws: gurl("ws://example.test/"),
                wss: gurl("wss://example.test/"),
                site,
                secure_site,
                cross_site,
                secure_cross_site,
                subdomain,
                secure_subdomain,
            };
            Self {
                fixture,
                schemeful,
                urls,
            }
        }

        pub(super) fn deps(&self) -> &url_parse_s1::Url<'static> {
            self.fixture.env().deps
        }

        /// `ContextTypeIs()`: the context type of the schemeful or schemeless mode.
        pub(super) fn context_is(
            &self,
            actual: &SameSiteCookieContext,
            expected: ContextType,
        ) -> bool {
            let context = if self.schemeful {
                actual.schemeful_context
            } else {
                actual.context
            };
            context == expected
        }

        pub(super) fn assert_context(
            &self,
            actual: &SameSiteCookieContext,
            expected: ContextType,
            message: &str,
        ) {
            assert!(
                self.context_is(actual, expected),
                "{message}: expected {expected:?}, got {actual:?} (schemeful: {})",
                self.schemeful
            );
        }

        /// `CrossSiteRedirectMetadataCorrectWithSchemefulMode()`. The C++ matcher
        /// takes an HTTP method that it does not use.
        pub(super) fn redirect_metadata_correct(
            &self,
            actual: &SameSiteCookieContext,
            without_chain: ContextType,
            with_chain: ContextType,
            redirect_type: ContextRedirectTypeBug1221316,
            has_null_initiator: bool,
        ) -> bool {
            let metadata = if self.schemeful {
                &actual.schemeful_metadata
            } else {
                &actual.metadata
            };
            if metadata.redirect_type_bug_1221316 != redirect_type {
                return false;
            }
            if metadata.has_null_initiator != has_null_initiator {
                return false;
            }
            match metadata.cross_site_redirect_downgrade {
                ContextDowngradeType::NoDowngrade => without_chain == with_chain,
                ContextDowngradeType::StrictToLax => {
                    without_chain == ContextType::SameSiteStrict
                        && (with_chain == ContextType::SameSiteLax
                            || with_chain == ContextType::SameSiteLaxMethodUnsafe)
                }
                ContextDowngradeType::StrictToCross => {
                    without_chain == ContextType::SameSiteStrict
                        && with_chain == ContextType::CrossSite
                }
                ContextDowngradeType::LaxToCross => {
                    (without_chain == ContextType::SameSiteLax
                        || without_chain == ContextType::SameSiteLaxMethodUnsafe)
                        && with_chain == ContextType::CrossSite
                }
            }
        }

        fn spec(url: &GURL) -> Vec<u8> {
            url.spec().to_vec()
        }

        fn sfc_key(&self, sfc: &SiteForCookies) -> Vec<u8> {
            sfc.representative_url(self.deps()).spec().to_vec()
        }

        pub(super) fn all_urls(&self) -> Vec<GURL> {
            let u = &self.urls;
            vec![
                u.site.clone(),
                u.site_with_path.clone(),
                u.secure_site.clone(),
                u.cross_site.clone(),
                u.secure_cross_site.clone(),
                u.subdomain.clone(),
                u.secure_subdomain.clone(),
                u.ws.clone(),
                u.wss.clone(),
            ]
        }

        pub(super) fn same_site_urls(&self) -> Vec<GURL> {
            let u = &self.urls;
            // Same-site-same-scheme URLs are always same-site. (ws counts as
            // same-scheme with http.)
            let mut same_site = vec![
                u.site.clone(),
                u.site_with_path.clone(),
                u.subdomain.clone(),
                u.ws.clone(),
            ];
            // If schemeless, the cross-scheme URLs are also same-site.
            if !self.schemeful {
                same_site.push(u.secure_site.clone());
                same_site.push(u.secure_subdomain.clone());
                same_site.push(u.wss.clone());
            }
            same_site
        }

        pub(super) fn cross_site_urls(&self) -> Vec<GURL> {
            let same_site: Vec<Vec<u8>> = self.same_site_urls().iter().map(Self::spec).collect();
            self.all_urls()
                .into_iter()
                .filter(|url| !same_site.contains(&Self::spec(url)))
                .collect()
        }

        pub(super) fn all_sites_for_cookies(&self) -> Vec<SiteForCookies> {
            let u = &self.urls;
            vec![
                u.null_sfc.clone(),
                u.site_sfc.clone(),
                u.secure_site_sfc.clone(),
                u.cross_site_sfc.clone(),
                u.secure_cross_site_sfc.clone(),
            ]
        }

        pub(super) fn same_site_sites_for_cookies(&self) -> Vec<SiteForCookies> {
            let mut same_site = vec![self.urls.site_sfc.clone()];
            // If schemeless, the cross-scheme SFC is also same-site.
            if !self.schemeful {
                same_site.push(self.urls.secure_site_sfc.clone());
            }
            same_site
        }

        pub(super) fn cross_site_sites_for_cookies(&self) -> Vec<SiteForCookies> {
            let same_site: Vec<Vec<u8>> = self
                .same_site_sites_for_cookies()
                .iter()
                .map(|sfc| self.sfc_key(sfc))
                .collect();
            self.all_sites_for_cookies()
                .into_iter()
                .filter(|sfc| !same_site.contains(&self.sfc_key(sfc)))
                .collect()
        }

        pub(super) fn all_initiators(&self) -> Vec<Option<Origin>> {
            let u = &self.urls;
            vec![
                u.browser_initiated.clone(),
                u.opaque_initiator.clone(),
                u.site_initiator.clone(),
                u.secure_site_initiator.clone(),
                u.cross_site_initiator.clone(),
                u.secure_cross_site_initiator.clone(),
                u.subdomain_initiator.clone(),
                u.secure_subdomain_initiator.clone(),
                u.unrelated_initiator.clone(),
            ]
        }

        pub(super) fn same_site_initiators(&self) -> Vec<Option<Origin>> {
            let u = &self.urls;
            let mut same_site = vec![
                u.browser_initiated.clone(),
                u.site_initiator.clone(),
                u.subdomain_initiator.clone(),
            ];
            // If schemeless, the cross-scheme origins are also same-site.
            if !self.schemeful {
                same_site.push(u.secure_site_initiator.clone());
                same_site.push(u.secure_subdomain_initiator.clone());
            }
            same_site
        }

        pub(super) fn cross_site_initiators(&self) -> Vec<Option<Origin>> {
            let same_site = self.same_site_initiators();
            self.all_initiators()
                .into_iter()
                .filter(|initiator| !same_site.contains(initiator))
                .collect()
        }

        /// Redirect chains that end in `url` and are completely same-site.
        pub(super) fn same_site_url_chains(&self, url: &GURL) -> Vec<Vec<GURL>> {
            let mut chains = Vec::new();
            let same_site = self.same_site_urls();
            for same_site_url in &same_site {
                chains.push(vec![same_site_url.clone(), url.clone()]);
                for other in &same_site {
                    chains.push(vec![other.clone(), same_site_url.clone(), url.clone()]);
                }
            }
            chains
        }

        /// Redirect chains that end in `url` and contain a cross-site URL.
        pub(super) fn cross_site_url_chains(&self, url: &GURL) -> Vec<Vec<GURL>> {
            let mut chains = Vec::new();
            let same_site = self.same_site_urls();
            for cross_site_url in &self.cross_site_urls() {
                chains.push(vec![cross_site_url.clone(), url.clone()]);
                for same in &same_site {
                    chains.push(vec![cross_site_url.clone(), same.clone(), url.clone()]);
                    chains.push(vec![same.clone(), cross_site_url.clone(), url.clone()]);
                }
            }
            chains
        }

        /// `IsMainFrameNavigationPossibleValues()`.
        pub(super) fn main_frame_values(&self, url: &GURL, sfc: &SiteForCookies) -> Vec<bool> {
            let env = self.fixture.env();
            let can_be_main_frame = (sfc.is_null()
                || sfc.is_first_party_with_schemeful_mode(env.deps, env.suffixes, url, true))
                && !url.scheme_is_ws_or_wss();
            if can_be_main_frame {
                vec![false, true]
            } else {
                vec![false]
            }
        }

        /// `CanBeMainFrameNavigation()`.
        pub(super) fn can_be_main_frame(&self, url: &GURL, sfc: &SiteForCookies) -> bool {
            self.main_frame_values(url, sfc).contains(&true)
        }
    }

    pub(super) fn chain_to_string(chain: &[GURL]) -> String {
        chain
            .iter()
            .map(|url| format!(" {}", String::from_utf8_lossy(url.spec())))
            .collect()
    }

    pub(super) fn initiator_to_string(initiator: &Option<Origin>) -> String {
        match initiator {
            Some(origin) => format!("{origin:?}"),
            None => "nullopt".to_owned(),
        }
    }

    pub(super) fn ctx(
        context: ContextType,
        schemeful_context: ContextType,
    ) -> SameSiteCookieContext {
        SameSiteCookieContext::from_contexts(context, schemeful_context)
    }
}

use net_cookies_s2::cookie_options::{ContextRedirectTypeBug1221316 as Redirect, ContextType};
use same_site::{chain_to_string, ctx, initiator_to_string, Suite, PARAMS};
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

// Ported from cookie_util_unittest.cc: UrlAndSiteForCookiesCrossSite.
#[test]
fn same_site_url_and_site_for_cookies_cross_site() {
    for (schemeful, redirect) in PARAMS {
        let s = Suite::new(schemeful, redirect);
        let env = s.fixture.env();
        // If the SiteForCookies and URL are cross-site, then the context is
        // always cross-site.
        for url in s.same_site_urls() {
            for sfc in s.cross_site_sites_for_cookies() {
                for initiator in s.all_initiators() {
                    for method in ["GET", "POST", "PUT", "HEAD"] {
                        let i = initiator.as_ref();
                        let r = cookie_util::compute_same_site_context_for_script_get(
                            &env, &url, &sfc, i, false,
                        );
                        s.assert_context(&r, ContextType::CrossSite, "script get");
                        let r = cookie_util::compute_same_site_context_for_script_set(
                            &env, &url, &sfc, false,
                        );
                        s.assert_context(&r, ContextType::CrossSite, "script set");
                        for is_main in s.main_frame_values(&url, &sfc) {
                            let r = cookie_util::compute_same_site_context_for_request(
                                &env,
                                method,
                                std::slice::from_ref(&url),
                                &sfc,
                                i,
                                is_main,
                                false,
                                false,
                            );
                            s.assert_context(&r, ContextType::CrossSite, "request");
                            let r = cookie_util::compute_same_site_context_for_response(
                                &env,
                                std::slice::from_ref(&url),
                                &sfc,
                                i,
                                is_main,
                                false,
                            );
                            s.assert_context(&r, ContextType::CrossSite, "response");
                            // If the current request URL is cross-site to the
                            // site-for-cookies, the request context is always
                            // cross-site even if the URL chain contains members
                            // that are same-site to the site-for-cookies.
                            let rep = sfc.representative_url(env.deps);
                            let chain = [rep.clone(), url.clone()];
                            let r = cookie_util::compute_same_site_context_for_request(
                                &env, method, &chain, &sfc, i, is_main, false, false,
                            );
                            s.assert_context(&r, ContextType::CrossSite, "request chain");
                            let r = cookie_util::compute_same_site_context_for_response(
                                &env, &chain, &sfc, i, is_main, false,
                            );
                            s.assert_context(&r, ContextType::CrossSite, "response chain");
                        }
                        let r = cookie_util::compute_same_site_context_for_subresource(
                            &env, &url, &sfc, false,
                        );
                        s.assert_context(&r, ContextType::CrossSite, "subresource");
                    }
                }
            }
        }
    }
}

// Ported from cookie_util_unittest.cc: SiteForCookiesNotSchemefullySame.
#[test]
fn same_site_site_for_cookies_not_schemefully_same() {
    for (schemeful, redirect) in PARAMS {
        // If the SiteForCookies is not schemefully_same, even if its value is
        // schemefully same-site, the schemeful context type is cross-site.
        if !schemeful {
            continue;
        }
        let s = Suite::new(schemeful, redirect);
        let env = s.fixture.env();
        let mut sites = s.all_sites_for_cookies();
        for sfc in &mut sites {
            sfc.set_schemefully_same_for_testing(false);
        }
        for url in s.same_site_urls() {
            for sfc in &sites {
                for initiator in s.all_initiators() {
                    let i = initiator.as_ref();
                    for method in ["GET", "POST", "PUT", "HEAD"] {
                        let r = cookie_util::compute_same_site_context_for_script_get(
                            &env, &url, sfc, i, false,
                        );
                        s.assert_context(&r, ContextType::CrossSite, "script get");
                        let r = cookie_util::compute_same_site_context_for_script_set(
                            &env, &url, sfc, false,
                        );
                        s.assert_context(&r, ContextType::CrossSite, "script set");
                        // If the site-for-cookies isn't schemefully_same, this
                        // cannot be a main frame navigation.
                        let r = cookie_util::compute_same_site_context_for_request(
                            &env,
                            method,
                            std::slice::from_ref(&url),
                            sfc,
                            i,
                            false,
                            false,
                            false,
                        );
                        s.assert_context(&r, ContextType::CrossSite, "request");
                        let r = cookie_util::compute_same_site_context_for_response(
                            &env,
                            std::slice::from_ref(&url),
                            sfc,
                            i,
                            false,
                            false,
                        );
                        s.assert_context(&r, ContextType::CrossSite, "response");
                        let r = cookie_util::compute_same_site_context_for_subresource(
                            &env, &url, sfc, false,
                        );
                        s.assert_context(&r, ContextType::CrossSite, "subresource");
                    }
                }
            }
        }
    }
}

// Ported from cookie_util_unittest.cc: ForScriptGet.
#[test]
fn same_site_for_script_get() {
    for (schemeful, redirect) in PARAMS {
        let s = Suite::new(schemeful, redirect);
        let env = s.fixture.env();
        for url in s.same_site_urls() {
            // Same-site site-for-cookies.
            for sfc in s.same_site_sites_for_cookies() {
                // Cross-site initiator -> it's same-site lax.
                for initiator in s.cross_site_initiators() {
                    let r = cookie_util::compute_same_site_context_for_script_get(
                        &env,
                        &url,
                        &sfc,
                        initiator.as_ref(),
                        false,
                    );
                    s.assert_context(&r, ContextType::SameSiteLax, "cross-site initiator");
                }
                // Same-site initiator -> it's same-site strict.
                for initiator in s.same_site_initiators() {
                    let r = cookie_util::compute_same_site_context_for_script_get(
                        &env,
                        &url,
                        &sfc,
                        initiator.as_ref(),
                        false,
                    );
                    s.assert_context(&r, ContextType::SameSiteStrict, "same-site initiator");
                }
            }
        }
    }
}

// Ported from cookie_util_unittest.cc: ForScriptGet_SchemefulDowngrade.
#[test]
fn same_site_for_script_get_schemeful_downgrade() {
    for (schemeful, redirect) in PARAMS {
        let s = Suite::new(schemeful, redirect);
        let env = s.fixture.env();
        let u = &s.urls;
        let site = gurl("http://example.test/");
        let secure_site = gurl("https://example.test/");
        assert_eq!(
            ctx(ContextType::SameSiteStrict, ContextType::SameSiteLax),
            cookie_util::compute_same_site_context_for_script_get(
                &env,
                &site,
                &u.site_sfc,
                u.secure_site_initiator.as_ref(),
                false
            )
        );
        assert_eq!(
            ctx(ContextType::SameSiteStrict, ContextType::SameSiteLax),
            cookie_util::compute_same_site_context_for_script_get(
                &env,
                &secure_site,
                &u.secure_site_sfc,
                u.site_initiator.as_ref(),
                false
            )
        );
        assert_eq!(
            ctx(ContextType::SameSiteLax, ContextType::CrossSite),
            cookie_util::compute_same_site_context_for_script_get(
                &env,
                &secure_site,
                &u.site_sfc,
                u.cross_site_initiator.as_ref(),
                false
            )
        );
        assert_eq!(
            ctx(ContextType::SameSiteLax, ContextType::CrossSite),
            cookie_util::compute_same_site_context_for_script_get(
                &env,
                &site,
                &u.secure_site_sfc,
                u.cross_site_initiator.as_ref(),
                false
            )
        );
    }
}

// Ported from cookie_util_unittest.cc: ForScriptGet_WebSocketSchemes.
#[test]
fn same_site_for_script_get_web_socket_schemes() {
    for (schemeful, redirect) in PARAMS {
        let s = Suite::new(schemeful, redirect);
        let env = s.fixture.env();
        let u = &s.urls;
        let r = cookie_util::compute_same_site_context_for_script_get(
            &env,
            &u.wss,
            &u.secure_site_sfc,
            u.secure_site_initiator.as_ref(),
            false,
        );
        s.assert_context(&r, ContextType::SameSiteStrict, "wss same-site initiator");
        let r = cookie_util::compute_same_site_context_for_script_get(
            &env,
            &u.wss,
            &u.secure_site_sfc,
            u.secure_cross_site_initiator.as_ref(),
            false,
        );
        s.assert_context(&r, ContextType::SameSiteLax, "wss cross-site initiator");
        let r = cookie_util::compute_same_site_context_for_script_get(
            &env,
            &u.ws,
            &u.site_sfc,
            u.site_initiator.as_ref(),
            false,
        );
        s.assert_context(&r, ContextType::SameSiteStrict, "ws same-site initiator");
        let r = cookie_util::compute_same_site_context_for_script_get(
            &env,
            &u.ws,
            &u.site_sfc,
            u.cross_site_initiator.as_ref(),
            false,
        );
        s.assert_context(&r, ContextType::SameSiteLax, "ws cross-site initiator");
    }
}

// Ported from cookie_util_unittest.cc: ForRequest.
#[test]
fn same_site_for_request() {
    for (schemeful, redirect) in PARAMS {
        let s = Suite::new(schemeful, redirect);
        let env = s.fixture.env();
        for url in s.same_site_urls() {
            // Same-site site-for-cookies.
            for sfc in s.same_site_sites_for_cookies() {
                // Same-site initiator -> it's same-site strict.
                for initiator in s.same_site_initiators() {
                    for method in ["GET", "POST", "PUT", "HEAD"] {
                        for is_main in s.main_frame_values(&url, &sfc) {
                            let r = cookie_util::compute_same_site_context_for_request(
                                &env,
                                method,
                                std::slice::from_ref(&url),
                                &sfc,
                                initiator.as_ref(),
                                is_main,
                                false,
                                false,
                            );
                            s.assert_context(
                                &r,
                                ContextType::SameSiteStrict,
                                "same-site initiator",
                            );
                        }
                    }
                }
                // Cross-site initiator -> it's same-site lax iff the method is safe.
                for initiator in s.cross_site_initiators() {
                    let i = initiator.as_ref();
                    // For main frame navigations, the context is Lax (or Lax-unsafe).
                    for method in ["GET", "HEAD"] {
                        if !s.can_be_main_frame(&url, &sfc) {
                            break;
                        }
                        let r = cookie_util::compute_same_site_context_for_request(
                            &env,
                            method,
                            std::slice::from_ref(&url),
                            &sfc,
                            i,
                            true,
                            false,
                            false,
                        );
                        s.assert_context(&r, ContextType::SameSiteLax, "safe main frame");
                    }
                    for method in ["POST", "PUT"] {
                        if !s.can_be_main_frame(&url, &sfc) {
                            break;
                        }
                        let r = cookie_util::compute_same_site_context_for_request(
                            &env,
                            method,
                            std::slice::from_ref(&url),
                            &sfc,
                            i,
                            true,
                            false,
                            false,
                        );
                        s.assert_context(
                            &r,
                            ContextType::SameSiteLaxMethodUnsafe,
                            "unsafe main frame",
                        );
                        let r = cookie_util::compute_same_site_context_for_request(
                            &env,
                            method,
                            std::slice::from_ref(&url),
                            &sfc,
                            i,
                            true,
                            false,
                            true,
                        );
                        s.assert_context(&r, ContextType::SameSiteLax, "ignored unsafe method");
                    }
                    // For non-main-frame-navigation requests, the context is cross-site.
                    for method in ["GET", "POST", "PUT", "HEAD"] {
                        let r = cookie_util::compute_same_site_context_for_request(
                            &env,
                            method,
                            std::slice::from_ref(&url),
                            &sfc,
                            i,
                            false,
                            false,
                            false,
                        );
                        s.assert_context(&r, ContextType::CrossSite, "non-main-frame");
                    }
                }
            }
        }
    }
}

// Ported from cookie_util_unittest.cc: ForRequest_SchemefulDowngrade.
#[test]
fn same_site_for_request_schemeful_downgrade() {
    for (schemeful, redirect) in PARAMS {
        let s = Suite::new(schemeful, redirect);
        let env = s.fixture.env();
        let u = &s.urls;
        let site = gurl("http://example.test/");
        let secure_site = gurl("https://example.test/");
        // Cross-scheme URL and site-for-cookies with a same-site initiator.
        for method in ["GET", "POST"] {
            assert_eq!(
                ctx(ContextType::SameSiteStrict, ContextType::CrossSite),
                cookie_util::compute_same_site_context_for_request(
                    &env,
                    method,
                    std::slice::from_ref(&secure_site),
                    &u.site_sfc,
                    u.site_initiator.as_ref(),
                    false,
                    false,
                    false,
                )
            );
            assert_eq!(
                ctx(ContextType::SameSiteStrict, ContextType::CrossSite),
                cookie_util::compute_same_site_context_for_request(
                    &env,
                    method,
                    std::slice::from_ref(&site),
                    &u.secure_site_sfc,
                    u.site_initiator.as_ref(),
                    false,
                    false,
                    false,
                )
            );
        }
        // Schemefully same-site URL and site-for-cookies with a cross-scheme initiator.
        for is_main in [false, true] {
            let lax_if_main = if is_main {
                ContextType::SameSiteLax
            } else {
                ContextType::CrossSite
            };
            let lax_unsafe_if_main = if is_main {
                ContextType::SameSiteLaxMethodUnsafe
            } else {
                ContextType::CrossSite
            };
            assert_eq!(
                ctx(ContextType::SameSiteStrict, lax_if_main),
                cookie_util::compute_same_site_context_for_request(
                    &env,
                    "GET",
                    std::slice::from_ref(&secure_site),
                    &u.secure_site_sfc,
                    u.site_initiator.as_ref(),
                    is_main,
                    false,
                    false,
                )
            );
            assert_eq!(
                ctx(ContextType::SameSiteStrict, lax_if_main),
                cookie_util::compute_same_site_context_for_request(
                    &env,
                    "GET",
                    std::slice::from_ref(&site),
                    &u.site_sfc,
                    u.secure_site_initiator.as_ref(),
                    is_main,
                    false,
                    false,
                )
            );
            assert_eq!(
                ctx(ContextType::SameSiteStrict, lax_unsafe_if_main),
                cookie_util::compute_same_site_context_for_request(
                    &env,
                    "POST",
                    std::slice::from_ref(&secure_site),
                    &u.secure_site_sfc,
                    u.site_initiator.as_ref(),
                    is_main,
                    false,
                    false,
                )
            );
            assert_eq!(
                ctx(ContextType::SameSiteStrict, lax_unsafe_if_main),
                cookie_util::compute_same_site_context_for_request(
                    &env,
                    "POST",
                    std::slice::from_ref(&site),
                    &u.site_sfc,
                    u.secure_site_initiator.as_ref(),
                    is_main,
                    false,
                    false,
                )
            );
        }
        // Cross-scheme URL and site-for-cookies with a cross-site initiator.
        for (method, url, sfc) in [
            ("GET", &site, &u.secure_site_sfc),
            ("GET", &secure_site, &u.site_sfc),
            ("POST", &site, &u.secure_site_sfc),
            ("POST", &secure_site, &u.site_sfc),
        ] {
            assert_eq!(
                ctx(ContextType::CrossSite, ContextType::CrossSite),
                cookie_util::compute_same_site_context_for_request(
                    &env,
                    method,
                    std::slice::from_ref(url),
                    sfc,
                    u.cross_site_initiator.as_ref(),
                    false,
                    false,
                    false,
                )
            );
        }
    }
}

// Ported from cookie_util_unittest.cc: ForRequest_WebSocketSchemes.
#[test]
fn same_site_for_request_web_socket_schemes() {
    for (schemeful, redirect) in PARAMS {
        let s = Suite::new(schemeful, redirect);
        let env = s.fixture.env();
        let u = &s.urls;
        let check = |url: &GURL, sfc, init: &Option<Origin>| {
            cookie_util::compute_same_site_context_for_request(
                &env,
                "GET",
                std::slice::from_ref(url),
                sfc,
                init.as_ref(),
                false,
                false,
                false,
            )
        };
        let r = check(&u.wss, &u.secure_site_sfc, &u.secure_site_initiator);
        s.assert_context(&r, ContextType::SameSiteStrict, "wss same-site");
        let r = check(&u.wss, &u.secure_site_sfc, &u.secure_cross_site_initiator);
        s.assert_context(&r, ContextType::CrossSite, "wss cross-site");
        let r = check(&u.ws, &u.site_sfc, &u.site_initiator);
        s.assert_context(&r, ContextType::SameSiteStrict, "ws same-site");
        let r = check(&u.ws, &u.site_sfc, &u.cross_site_initiator);
        s.assert_context(&r, ContextType::CrossSite, "ws cross-site");
    }
}

// Ported from cookie_util_unittest.cc: ForRequest_Redirect.
type RequestRedirectCase = (
    &'static str,
    bool,
    bool,
    bool,
    ContextType,
    ContextType,
    ContextType,
    ContextType,
    Redirect,
);

#[test]
fn same_site_for_request_redirect() {
    use ContextType::{
        CrossSite as Cross, SameSiteLax as Lax, SameSiteLaxMethodUnsafe as LaxUnsafe,
        SameSiteStrict as Strict,
    };
    // (method, url chain is same-site, site-for-cookies is same-site,
    // initiator is same-site, context, context for a main frame navigation,
    // context without the chain, context for a main frame navigation without
    // the chain, redirect type with the chain)
    let cases: [RequestRedirectCase; 16] = [
        (
            "GET",
            true,
            true,
            true,
            Strict,
            Strict,
            Strict,
            Strict,
            Redirect::AllSameSiteRedirect,
        ),
        (
            "GET",
            true,
            true,
            false,
            Cross,
            Lax,
            Cross,
            Lax,
            Redirect::CrossSiteRedirect,
        ),
        (
            "GET",
            true,
            false,
            true,
            Cross,
            Cross,
            Cross,
            Cross,
            Redirect::CrossSiteRedirect,
        ),
        (
            "GET",
            true,
            false,
            false,
            Cross,
            Cross,
            Cross,
            Cross,
            Redirect::CrossSiteRedirect,
        ),
        (
            "GET",
            false,
            true,
            true,
            Cross,
            Lax,
            Strict,
            Strict,
            Redirect::PartialSameSiteRedirect,
        ),
        (
            "GET",
            false,
            true,
            false,
            Cross,
            Lax,
            Cross,
            Lax,
            Redirect::CrossSiteRedirect,
        ),
        (
            "GET",
            false,
            false,
            true,
            Cross,
            Cross,
            Cross,
            Cross,
            Redirect::CrossSiteRedirect,
        ),
        (
            "GET",
            false,
            false,
            false,
            Cross,
            Cross,
            Cross,
            Cross,
            Redirect::CrossSiteRedirect,
        ),
        (
            "POST",
            true,
            true,
            true,
            Strict,
            Strict,
            Strict,
            Strict,
            Redirect::AllSameSiteRedirect,
        ),
        (
            "POST",
            true,
            true,
            false,
            Cross,
            LaxUnsafe,
            Cross,
            LaxUnsafe,
            Redirect::CrossSiteRedirect,
        ),
        (
            "POST",
            true,
            false,
            true,
            Cross,
            Cross,
            Cross,
            Cross,
            Redirect::CrossSiteRedirect,
        ),
        (
            "POST",
            true,
            false,
            false,
            Cross,
            Cross,
            Cross,
            Cross,
            Redirect::CrossSiteRedirect,
        ),
        (
            "POST",
            false,
            true,
            true,
            Cross,
            LaxUnsafe,
            Strict,
            Strict,
            Redirect::PartialSameSiteRedirect,
        ),
        (
            "POST",
            false,
            true,
            false,
            Cross,
            LaxUnsafe,
            Cross,
            LaxUnsafe,
            Redirect::CrossSiteRedirect,
        ),
        (
            "POST",
            false,
            false,
            true,
            Cross,
            Cross,
            Cross,
            Cross,
            Redirect::CrossSiteRedirect,
        ),
        (
            "POST",
            false,
            false,
            false,
            Cross,
            Cross,
            Cross,
            Cross,
            Redirect::CrossSiteRedirect,
        ),
    ];
    for (schemeful, considers_redirect_chain) in PARAMS {
        let s = Suite::new(schemeful, considers_redirect_chain);
        let env = s.fixture.env();
        for (method, chain_same, sfc_same, init_same, exp, exp_mf, exp_wo, exp_mf_wo, redirect) in
            cases
        {
            let chains = if chain_same {
                s.same_site_url_chains(&s.urls.site)
            } else {
                s.cross_site_url_chains(&s.urls.site)
            };
            let sfcs = if sfc_same {
                s.same_site_sites_for_cookies()
            } else {
                s.cross_site_sites_for_cookies()
            };
            let initiators = if init_same {
                s.same_site_initiators()
            } else {
                s.cross_site_initiators()
            };
            let expected = if considers_redirect_chain {
                exp
            } else {
                exp_wo
            };
            let expected_mf = if considers_redirect_chain {
                exp_mf
            } else {
                exp_mf_wo
            };
            for chain in &chains {
                for sfc in &sfcs {
                    for initiator in &initiators {
                        let i = initiator.as_ref();
                        let message = format!(
                            "{method}{} {:?} {}",
                            chain_to_string(chain),
                            sfc,
                            initiator_to_string(initiator)
                        );
                        let r = cookie_util::compute_same_site_context_for_request(
                            &env, method, chain, sfc, i, false, false, false,
                        );
                        s.assert_context(&r, expected, &message);
                        assert!(
                            s.redirect_metadata_correct(
                                &r,
                                exp_wo,
                                exp,
                                redirect,
                                initiator.is_none()
                            ),
                            "{message}: {r:?}"
                        );
                        if !s.can_be_main_frame(chain.last().unwrap_or(&s.urls.site), sfc) {
                            continue;
                        }
                        let r = cookie_util::compute_same_site_context_for_request(
                            &env, method, chain, sfc, i, true, false, false,
                        );
                        s.assert_context(&r, expected_mf, &message);
                        assert!(
                            s.redirect_metadata_correct(
                                &r,
                                exp_mf_wo,
                                exp_mf,
                                redirect,
                                initiator.is_none()
                            ),
                            "{message} main frame: {r:?}"
                        );
                    }
                }
            }
        }
    }
}

// Ported from cookie_util_unittest.cc: ForScriptSet.
#[test]
fn same_site_for_script_set() {
    for (schemeful, redirect) in PARAMS {
        let s = Suite::new(schemeful, redirect);
        let env = s.fixture.env();
        for url in s.same_site_urls() {
            for sfc in s.same_site_sites_for_cookies() {
                // Same-site site-for-cookies -> it's same-site lax.
                let r =
                    cookie_util::compute_same_site_context_for_script_set(&env, &url, &sfc, false);
                s.assert_context(&r, ContextType::SameSiteLax, "script set");
            }
        }
    }
}

// Ported from cookie_util_unittest.cc: ForScriptSet_SchemefulDowngrade.
#[test]
fn same_site_for_script_set_schemeful_downgrade() {
    for (schemeful, redirect) in PARAMS {
        let s = Suite::new(schemeful, redirect);
        let env = s.fixture.env();
        let u = &s.urls;
        let site = gurl("http://example.test/");
        let secure_site = gurl("https://example.test/");
        assert_eq!(
            ctx(ContextType::SameSiteLax, ContextType::CrossSite),
            cookie_util::compute_same_site_context_for_script_set(
                &env,
                &site,
                &u.secure_site_sfc,
                false
            )
        );
        assert_eq!(
            ctx(ContextType::SameSiteLax, ContextType::CrossSite),
            cookie_util::compute_same_site_context_for_script_set(
                &env,
                &secure_site,
                &u.site_sfc,
                false
            )
        );
    }
}

// Ported from cookie_util_unittest.cc: ForScriptSet_WebSocketSchemes.
#[test]
fn same_site_for_script_set_web_socket_schemes() {
    for (schemeful, redirect) in PARAMS {
        let s = Suite::new(schemeful, redirect);
        let env = s.fixture.env();
        let u = &s.urls;
        let r = cookie_util::compute_same_site_context_for_script_set(
            &env,
            &u.wss,
            &u.secure_site_sfc,
            false,
        );
        s.assert_context(&r, ContextType::SameSiteLax, "wss");
        let r =
            cookie_util::compute_same_site_context_for_script_set(&env, &u.ws, &u.site_sfc, false);
        s.assert_context(&r, ContextType::SameSiteLax, "ws");
    }
}

// Ported from cookie_util_unittest.cc: ForResponse.
#[test]
fn same_site_for_response() {
    for (schemeful, redirect) in PARAMS {
        let s = Suite::new(schemeful, redirect);
        let env = s.fixture.env();
        for url in s.same_site_urls() {
            for sfc in s.same_site_sites_for_cookies() {
                // For main frame navigations, setting all SameSite cookies is
                // allowed regardless of initiator.
                for initiator in s.all_initiators() {
                    if !s.can_be_main_frame(&url, &sfc) {
                        break;
                    }
                    let r = cookie_util::compute_same_site_context_for_response(
                        &env,
                        std::slice::from_ref(&url),
                        &sfc,
                        initiator.as_ref(),
                        true,
                        false,
                    );
                    s.assert_context(&r, ContextType::SameSiteLax, "main frame");
                }
                // For non-main-frame-navigation requests, the context is lax iff
                // the initiator is same-site, and cross-site otherwise.
                for initiator in s.same_site_initiators() {
                    let r = cookie_util::compute_same_site_context_for_response(
                        &env,
                        std::slice::from_ref(&url),
                        &sfc,
                        initiator.as_ref(),
                        false,
                        false,
                    );
                    s.assert_context(&r, ContextType::SameSiteLax, "same-site initiator");
                }
                for initiator in s.cross_site_initiators() {
                    let r = cookie_util::compute_same_site_context_for_response(
                        &env,
                        std::slice::from_ref(&url),
                        &sfc,
                        initiator.as_ref(),
                        false,
                        false,
                    );
                    s.assert_context(&r, ContextType::CrossSite, "cross-site initiator");
                }
            }
        }
    }
}

// Ported from cookie_util_unittest.cc: ForResponse_SchemefulDowngrade.
#[test]
fn same_site_for_response_schemeful_downgrade() {
    for (schemeful, redirect) in PARAMS {
        let s = Suite::new(schemeful, redirect);
        let env = s.fixture.env();
        let u = &s.urls;
        let site = gurl("http://example.test/");
        let secure_site = gurl("https://example.test/");
        // With a same-site initiator.
        assert_eq!(
            ctx(ContextType::SameSiteLax, ContextType::CrossSite),
            cookie_util::compute_same_site_context_for_response(
                &env,
                std::slice::from_ref(&site),
                &u.secure_site_sfc,
                u.site_initiator.as_ref(),
                false,
                false,
            )
        );
        assert_eq!(
            ctx(ContextType::SameSiteLax, ContextType::CrossSite),
            cookie_util::compute_same_site_context_for_response(
                &env,
                std::slice::from_ref(&secure_site),
                &u.site_sfc,
                u.secure_site_initiator.as_ref(),
                false,
                false,
            )
        );
        // With a cross-site initiator.
        assert_eq!(
            ctx(ContextType::CrossSite, ContextType::CrossSite),
            cookie_util::compute_same_site_context_for_response(
                &env,
                std::slice::from_ref(&site),
                &u.secure_site_sfc,
                u.cross_site_initiator.as_ref(),
                false,
                false,
            )
        );
        assert_eq!(
            ctx(ContextType::CrossSite, ContextType::CrossSite),
            cookie_util::compute_same_site_context_for_response(
                &env,
                std::slice::from_ref(&secure_site),
                &u.site_sfc,
                u.cross_site_initiator.as_ref(),
                false,
                false,
            )
        );
        // Schemefully same-site URL and site-for-cookies with a cross-scheme initiator.
        for is_main in [false, true] {
            let lax_if_main = if is_main {
                ContextType::SameSiteLax
            } else {
                ContextType::CrossSite
            };
            assert_eq!(
                ctx(ContextType::SameSiteLax, lax_if_main),
                cookie_util::compute_same_site_context_for_response(
                    &env,
                    std::slice::from_ref(&site),
                    &u.site_sfc,
                    u.secure_site_initiator.as_ref(),
                    is_main,
                    false,
                )
            );
            assert_eq!(
                ctx(ContextType::SameSiteLax, lax_if_main),
                cookie_util::compute_same_site_context_for_response(
                    &env,
                    std::slice::from_ref(&secure_site),
                    &u.secure_site_sfc,
                    u.site_initiator.as_ref(),
                    is_main,
                    false,
                )
            );
        }
    }
}

// Ported from cookie_util_unittest.cc: ForResponse_WebSocketSchemes.
#[test]
fn same_site_for_response_web_socket_schemes() {
    for (schemeful, redirect) in PARAMS {
        let s = Suite::new(schemeful, redirect);
        let env = s.fixture.env();
        let u = &s.urls;
        // Same-site initiators.
        for initiator in s.same_site_initiators() {
            let r = cookie_util::compute_same_site_context_for_response(
                &env,
                std::slice::from_ref(&u.ws),
                &u.site_sfc,
                initiator.as_ref(),
                false,
                false,
            );
            s.assert_context(&r, ContextType::SameSiteLax, "same-site initiator");
        }
        // Cross-site initiators.
        for initiator in s.cross_site_initiators() {
            let r = cookie_util::compute_same_site_context_for_response(
                &env,
                std::slice::from_ref(&u.ws),
                &u.site_sfc,
                initiator.as_ref(),
                false,
                false,
            );
            s.assert_context(&r, ContextType::CrossSite, "cross-site initiator");
        }
    }
}

// Ported from cookie_util_unittest.cc: ForResponse_Redirect.
type ResponseRedirectCase = (
    bool,
    bool,
    bool,
    ContextType,
    ContextType,
    ContextType,
    ContextType,
    Redirect,
);

#[test]
fn same_site_for_response_redirect() {
    use ContextType::{CrossSite as Cross, SameSiteLax as Lax};
    // (url chain is same-site, site-for-cookies is same-site, initiator is
    // same-site, context, context for a main frame navigation, context without
    // the chain, context for a main frame navigation without the chain,
    // redirect type with the chain)
    let cases: [ResponseRedirectCase; 8] = [
        (
            true,
            true,
            true,
            Lax,
            Lax,
            Lax,
            Lax,
            Redirect::AllSameSiteRedirect,
        ),
        (
            true,
            true,
            false,
            Cross,
            Lax,
            Cross,
            Lax,
            Redirect::CrossSiteRedirect,
        ),
        (
            true,
            false,
            true,
            Cross,
            Cross,
            Cross,
            Cross,
            Redirect::CrossSiteRedirect,
        ),
        (
            true,
            false,
            false,
            Cross,
            Cross,
            Cross,
            Cross,
            Redirect::CrossSiteRedirect,
        ),
        (
            false,
            true,
            true,
            Cross,
            Lax,
            Lax,
            Lax,
            Redirect::PartialSameSiteRedirect,
        ),
        (
            false,
            true,
            false,
            Cross,
            Lax,
            Cross,
            Lax,
            Redirect::CrossSiteRedirect,
        ),
        (
            false,
            false,
            true,
            Cross,
            Cross,
            Cross,
            Cross,
            Redirect::CrossSiteRedirect,
        ),
        (
            false,
            false,
            false,
            Cross,
            Cross,
            Cross,
            Cross,
            Redirect::CrossSiteRedirect,
        ),
    ];
    for (schemeful, considers_redirect_chain) in PARAMS {
        let s = Suite::new(schemeful, considers_redirect_chain);
        let env = s.fixture.env();
        for (chain_same, sfc_same, init_same, exp, exp_mf, exp_wo, exp_mf_wo, redirect) in cases {
            let chains = if chain_same {
                s.same_site_url_chains(&s.urls.site)
            } else {
                s.cross_site_url_chains(&s.urls.site)
            };
            let sfcs = if sfc_same {
                s.same_site_sites_for_cookies()
            } else {
                s.cross_site_sites_for_cookies()
            };
            let initiators = if init_same {
                s.same_site_initiators()
            } else {
                s.cross_site_initiators()
            };
            let expected = if considers_redirect_chain {
                exp
            } else {
                exp_wo
            };
            let expected_mf = if considers_redirect_chain {
                exp_mf
            } else {
                exp_mf_wo
            };
            for chain in &chains {
                for sfc in &sfcs {
                    for initiator in &initiators {
                        let i = initiator.as_ref();
                        let message = format!(
                            "response{} {:?} {}",
                            chain_to_string(chain),
                            sfc,
                            initiator_to_string(initiator)
                        );
                        let r = cookie_util::compute_same_site_context_for_response(
                            &env, chain, sfc, i, false, false,
                        );
                        s.assert_context(&r, expected, &message);
                        assert!(
                            s.redirect_metadata_correct(
                                &r,
                                exp_wo,
                                exp,
                                redirect,
                                initiator.is_none()
                            ),
                            "{message}: {r:?}"
                        );
                        if !s.can_be_main_frame(chain.last().unwrap_or(&s.urls.site), sfc) {
                            continue;
                        }
                        let r = cookie_util::compute_same_site_context_for_response(
                            &env, chain, sfc, i, true, false,
                        );
                        s.assert_context(&r, expected_mf, &message);
                        assert!(
                            s.redirect_metadata_correct(
                                &r,
                                exp_mf_wo,
                                exp_mf,
                                redirect,
                                initiator.is_none()
                            ),
                            "{message} main frame: {r:?}"
                        );
                    }
                }
            }
        }
    }
}

// Ported from cookie_util_unittest.cc: ForSubresource.
#[test]
fn same_site_for_subresource() {
    for (schemeful, redirect) in PARAMS {
        let s = Suite::new(schemeful, redirect);
        let env = s.fixture.env();
        for url in s.same_site_urls() {
            for sfc in s.same_site_sites_for_cookies() {
                let r =
                    cookie_util::compute_same_site_context_for_subresource(&env, &url, &sfc, false);
                s.assert_context(&r, ContextType::SameSiteStrict, "subresource");
            }
        }
    }
}

// Ported from cookie_util_unittest.cc: ForSubresource_SchemefulDowngrade.
#[test]
fn same_site_for_subresource_schemeful_downgrade() {
    for (schemeful, redirect) in PARAMS {
        let s = Suite::new(schemeful, redirect);
        let env = s.fixture.env();
        let u = &s.urls;
        let site = gurl("http://example.test/");
        let secure_site = gurl("https://example.test/");
        assert_eq!(
            ctx(ContextType::SameSiteStrict, ContextType::CrossSite),
            cookie_util::compute_same_site_context_for_subresource(
                &env,
                &site,
                &u.secure_site_sfc,
                false
            )
        );
        assert_eq!(
            ctx(ContextType::SameSiteStrict, ContextType::CrossSite),
            cookie_util::compute_same_site_context_for_subresource(
                &env,
                &secure_site,
                &u.site_sfc,
                false
            )
        );
    }
}

// Ported from cookie_util_unittest.cc: ForSubresource_WebSocketSchemes.
#[test]
fn same_site_for_subresource_web_socket_schemes() {
    for (schemeful, redirect) in PARAMS {
        let s = Suite::new(schemeful, redirect);
        let env = s.fixture.env();
        let u = &s.urls;
        let r = cookie_util::compute_same_site_context_for_subresource(
            &env,
            &u.wss,
            &u.secure_site_sfc,
            false,
        );
        s.assert_context(&r, ContextType::SameSiteStrict, "wss");
        let r =
            cookie_util::compute_same_site_context_for_subresource(&env, &u.ws, &u.site_sfc, false);
        s.assert_context(&r, ContextType::SameSiteStrict, "ws");
    }
}

// Ported from cookie_util_unittest.cc: ForceIgnoreSiteForCookies.
#[test]
fn same_site_force_ignore_site_for_cookies() {
    for (schemeful, redirect) in PARAMS {
        let s = Suite::new(schemeful, redirect);
        let env = s.fixture.env();
        // force_ignore_site_for_cookies overrides all checks and returns
        // same-site (STRICT for get or LAX for set).
        for url in s.all_urls() {
            for sfc in s.all_sites_for_cookies() {
                for initiator in s.all_initiators() {
                    let i = initiator.as_ref();
                    for method in ["GET", "POST", "PUT", "HEAD"] {
                        let r = cookie_util::compute_same_site_context_for_script_get(
                            &env, &url, &sfc, i, true,
                        );
                        s.assert_context(&r, ContextType::SameSiteStrict, "script get");
                        let r = cookie_util::compute_same_site_context_for_script_set(
                            &env, &url, &sfc, true,
                        );
                        s.assert_context(&r, ContextType::SameSiteLax, "script set");
                        for is_main in s.main_frame_values(&url, &sfc) {
                            let r = cookie_util::compute_same_site_context_for_request(
                                &env,
                                method,
                                std::slice::from_ref(&url),
                                &sfc,
                                i,
                                is_main,
                                true,
                                false,
                            );
                            s.assert_context(&r, ContextType::SameSiteStrict, "request");
                            let r = cookie_util::compute_same_site_context_for_response(
                                &env,
                                std::slice::from_ref(&url),
                                &sfc,
                                i,
                                is_main,
                                true,
                            );
                            s.assert_context(&r, ContextType::SameSiteLax, "response");
                            let rep = sfc.representative_url(env.deps);
                            let chain = [rep, url.clone()];
                            let r = cookie_util::compute_same_site_context_for_request(
                                &env, method, &chain, &sfc, i, is_main, true, false,
                            );
                            s.assert_context(&r, ContextType::SameSiteStrict, "request chain");
                            let r = cookie_util::compute_same_site_context_for_response(
                                &env, &chain, &sfc, i, is_main, true,
                            );
                            s.assert_context(&r, ContextType::SameSiteLax, "response chain");
                        }
                        let r = cookie_util::compute_same_site_context_for_subresource(
                            &env, &url, &sfc, true,
                        );
                        s.assert_context(&r, ContextType::SameSiteStrict, "subresource");
                    }
                }
            }
        }
    }
}

// Ported from cookie_util_unittest.cc: IsCookieAccessResultInclude.
#[test]
fn is_cookie_access_result_include() {
    use net_cookies_s2::cookie_access_result::CookieAccessResult;

    let excluded = CookieAccessResult {
        status: CookieInclusionStatus::make_from_reasons_for_testing(
            exclusions(&[ExclusionReason::UnknownError]),
            BTreeSet::new(),
            Default::default(),
        ),
        ..Default::default()
    };
    assert!(!cookie_util::is_cookie_access_result_include(&excluded));
    assert!(cookie_util::is_cookie_access_result_include(
        &CookieAccessResult::default()
    ));
}

// Ported from cookie_util_unittest.cc: NameValueSizeBytes.
#[test]
fn name_value_size_bytes() {
    use crate::canonical_cookie::CanonicalCookie;
    use net_cookies_s2::cookie_constants::{
        CookiePriority, CookieSameSite, CookieSourceScheme, CookieSourceType,
    };

    let cookie = CanonicalCookie::create_unsafe_cookie_for_testing(
        "name",
        "value123",
        "www.example.com",
        "/",
        Time::default(),
        Time::default(),
        Time::default(),
        Time::default(),
        true,
        false,
        CookieSameSite::NoRestriction,
        CookiePriority::Medium,
        CookieSourceType::Other,
        None,
        // The C++ defaults: no source scheme and PORT_UNSPECIFIED.
        CookieSourceScheme::Unset,
        -1,
    );
    assert_eq!(12, cookie_util::name_value_size_bytes(&cookie));
}
