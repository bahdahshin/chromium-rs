// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net/cookies/cookie_constants.h` and `cookie_constants.cc`.
//!
//! `COOKIE_PRIORITY_DEFAULT` is `CookiePriority::default()`. `kMaxValue` and
//! `COUNT` are left out. The other enums with a default start as the members of
//! `CanonicalCookie` do.

use chromium_base::time::TimeDelta;
use url_s2::gurl::GURL;

/// `kLaxAllowUnsafeMaxAge`.
pub const LAX_ALLOW_UNSAFE_MAX_AGE: TimeDelta = TimeDelta::from_minutes(2);
/// `kShortLaxAllowUnsafeMaxAge`.
pub const SHORT_LAX_ALLOW_UNSAFE_MAX_AGE: TimeDelta = TimeDelta::from_secs(10);
/// `kHistogramSampleProbability`.
pub const HISTOGRAM_SAMPLE_PROBABILITY: f64 = 0.001;
/// `kEmptyCookiePartitionKey`.
pub const EMPTY_COOKIE_PARTITION_KEY: &str = "";

/// `CookiePriority`. The numbers are the C++ values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum CookiePriority {
    Low = 0,
    #[default]
    Medium = 1,
    High = 2,
}

/// `CookieSameSite`. The numbers are the C++ values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum CookieSameSite {
    Unspecified = -1,
    #[default]
    NoRestriction = 0,
    LaxMode = 1,
    StrictMode = 2,
}

/// `CookieSameSiteForMetrics`. The numbers are the C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum CookieSameSiteForMetrics {
    Unspecified = 0,
    NoRestriction = 1,
    LaxMode = 2,
    StrictMode = 3,
}

/// `CookieEffectiveSameSite`. The numbers are the C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum CookieEffectiveSameSite {
    NoRestriction = 0,
    LaxMode = 1,
    StrictMode = 2,
    LaxModeAllowUnsafe = 3,
    Undefined = 4,
}

/// `CookieSameSiteString`. The numbers are the C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum CookieSameSiteString {
    Unspecified = 0,
    EmptyString = 1,
    Unrecognized = 2,
    Lax = 3,
    Strict = 4,
    None = 5,
    Extended = 6,
}

/// `CookieAccessSemantics`. The numbers are the C++ values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum CookieAccessSemantics {
    #[default]
    Unknown = -1,
    Nonlegacy = 0,
    Legacy = 1,
}

/// `CookieScopeSemantics`. The numbers are the C++ values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum CookieScopeSemantics {
    #[default]
    Unknown = -1,
    Nonlegacy = 0,
    Legacy = 1,
}

/// `CookieSourceScheme`. The numbers are the C++ values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum CookieSourceScheme {
    #[default]
    Unset = 0,
    NonSecure = 1,
    Secure = 2,
}

/// `CookiePort`. The numbers are the C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum CookiePort {
    Other = 0,
    Port80 = 1,
    Port81 = 2,
    Port82 = 3,
    Port83 = 4,
    Port84 = 5,
    Port85 = 6,
    Port443 = 7,
    Port444 = 8,
    Port445 = 9,
    Port446 = 10,
    Port447 = 11,
    Port448 = 12,
    Port3000 = 13,
    Port3001 = 14,
    Port3002 = 15,
    Port3003 = 16,
    Port3004 = 17,
    Port3005 = 18,
    Port4200 = 19,
    Port4201 = 20,
    Port4202 = 21,
    Port4203 = 22,
    Port4204 = 23,
    Port4205 = 24,
    Port5000 = 25,
    Port5001 = 26,
    Port5002 = 27,
    Port5003 = 28,
    Port5004 = 29,
    Port5005 = 30,
    Port7000 = 31,
    Port7001 = 32,
    Port7002 = 33,
    Port7003 = 34,
    Port7004 = 35,
    Port7005 = 36,
    Port8000 = 37,
    Port8001 = 38,
    Port8002 = 39,
    Port8003 = 40,
    Port8004 = 41,
    Port8005 = 42,
    Port8080 = 43,
    Port8081 = 44,
    Port8082 = 45,
    Port8083 = 46,
    Port8084 = 47,
    Port8085 = 48,
    Port8090 = 49,
    Port8091 = 50,
    Port8092 = 51,
    Port8093 = 52,
    Port8094 = 53,
    Port8095 = 54,
    Port8100 = 55,
    Port8101 = 56,
    Port8102 = 57,
    Port8103 = 58,
    Port8104 = 59,
    Port8105 = 60,
    Port8200 = 61,
    Port8201 = 62,
    Port8202 = 63,
    Port8203 = 64,
    Port8204 = 65,
    Port8205 = 66,
    Port8443 = 67,
    Port8444 = 68,
    Port8445 = 69,
    Port8446 = 70,
    Port8447 = 71,
    Port8448 = 72,
    Port8888 = 73,
    Port8889 = 74,
    Port8890 = 75,
    Port8891 = 76,
    Port8892 = 77,
    Port8893 = 78,
    Port9000 = 79,
    Port9001 = 80,
    Port9002 = 81,
    Port9003 = 82,
    Port9004 = 83,
    Port9005 = 84,
    Port9090 = 85,
    Port9091 = 86,
    Port9092 = 87,
    Port9093 = 88,
    Port9094 = 89,
    Port9095 = 90,
}

/// `CookieAccessScheme`. The numbers are the C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum CookieAccessScheme {
    NonCryptographic = 0,
    Cryptographic = 1,
    Trustworthy = 2,
}

/// `CookieSourceSchemeName`. The numbers are the C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum CookieSourceSchemeName {
    Other = 0,
    AboutBlankURL = 1,
    AboutSrcdocURL = 2,
    AboutBlankPath = 3,
    AboutSrcdocPath = 4,
    AboutScheme = 5,
    BlobScheme = 6,
    ContentScheme = 7,
    ContentIDScheme = 8,
    DataScheme = 9,
    FileScheme = 10,
    FileSystemScheme = 11,
    FtpScheme = 12,
    HttpScheme = 13,
    HttpsScheme = 14,
    JavaScriptScheme = 15,
    MailToScheme = 16,
    QuicTransportSchemeObsoleted = 17,
    TelScheme = 18,
    UrnScheme = 19,
    WsScheme = 20,
    WssScheme = 21,
    ChromeExtensionScheme = 22,
}

/// `CookiesAllowedForUrlsUsage`. The numbers are the C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum CookiesAllowedForUrlsUsage {
    ExplicitOnly = 0,
    WildcardPrimaryOnly = 1,
    WildcardSecondaryOnly = 2,
    ExplicitAndPrimaryWildcard = 3,
    ExplicitAndSecondaryWildcard = 4,
    WildcardOnly = 5,
    AllPresent = 6,
}

/// `CookieSourceType`. The numbers are the C++ values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum CookieSourceType {
    HTTP = 1,
    Script = 2,
    #[default]
    Other = 3,
}

/// `CookiePrefix`. The numbers are the C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum CookiePrefix {
    None = 0,
    Secure = 1,
    Host = 2,
    Http = 3,
    HostHttp = 4,
}

/// `NamelessCookieLineParseType`. The numbers are the C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum NamelessCookieLineParseType {
    BareToken = 0,
    BareTokenMatchingAttributeName = 1,
    EqualsPrecedingToken = 2,
    NamelessWithAmbiguousValue = 3,
}

/// `CookiePriorityToString`.
pub fn cookie_priority_to_string(priority: CookiePriority) -> &'static str {
    match priority {
        CookiePriority::High => "high",
        CookiePriority::Medium => "medium",
        CookiePriority::Low => "low",
    }
}

/// `StringToCookiePriority`: ignores case. The default if it is not known.
pub fn string_to_cookie_priority(priority: &str) -> CookiePriority {
    match priority.to_ascii_lowercase().as_str() {
        "high" => CookiePriority::High,
        "low" => CookiePriority::Low,
        _ => CookiePriority::Medium,
    }
}

/// `CookieSameSiteToString`.
pub fn cookie_same_site_to_string(same_site: CookieSameSite) -> &'static str {
    match same_site {
        CookieSameSite::LaxMode => "lax",
        CookieSameSite::StrictMode => "strict",
        CookieSameSite::NoRestriction => "none",
        CookieSameSite::Unspecified => "unspecified",
    }
}

/// `StringToCookieSameSite`: ignores case.
pub fn string_to_cookie_same_site(same_site: &str) -> (CookieSameSite, CookieSameSiteString) {
    use CookieSameSite::{LaxMode, NoRestriction, StrictMode, Unspecified};
    match same_site.to_ascii_lowercase().as_str() {
        "none" => (NoRestriction, CookieSameSiteString::None),
        "lax" => (LaxMode, CookieSameSiteString::Lax),
        "strict" => (StrictMode, CookieSameSiteString::Strict),
        "extended" => (Unspecified, CookieSameSiteString::Extended),
        "" => (Unspecified, CookieSameSiteString::EmptyString),
        _ => (Unspecified, CookieSameSiteString::Unrecognized),
    }
}

/// `ReducePortRangeForCookieHistogram`.
pub fn reduce_port_range_for_cookie_histogram(port: i32) -> CookiePort {
    match port {
        80 => CookiePort::Port80,
        81 => CookiePort::Port81,
        82 => CookiePort::Port82,
        83 => CookiePort::Port83,
        84 => CookiePort::Port84,
        85 => CookiePort::Port85,
        443 => CookiePort::Port443,
        444 => CookiePort::Port444,
        445 => CookiePort::Port445,
        446 => CookiePort::Port446,
        447 => CookiePort::Port447,
        448 => CookiePort::Port448,
        3000 => CookiePort::Port3000,
        3001 => CookiePort::Port3001,
        3002 => CookiePort::Port3002,
        3003 => CookiePort::Port3003,
        3004 => CookiePort::Port3004,
        3005 => CookiePort::Port3005,
        4200 => CookiePort::Port4200,
        4201 => CookiePort::Port4201,
        4202 => CookiePort::Port4202,
        4203 => CookiePort::Port4203,
        4204 => CookiePort::Port4204,
        4205 => CookiePort::Port4205,
        5000 => CookiePort::Port5000,
        5001 => CookiePort::Port5001,
        5002 => CookiePort::Port5002,
        5003 => CookiePort::Port5003,
        5004 => CookiePort::Port5004,
        5005 => CookiePort::Port5005,
        7000 => CookiePort::Port7000,
        7001 => CookiePort::Port7001,
        7002 => CookiePort::Port7002,
        7003 => CookiePort::Port7003,
        7004 => CookiePort::Port7004,
        7005 => CookiePort::Port7005,
        8000 => CookiePort::Port8000,
        8001 => CookiePort::Port8001,
        8002 => CookiePort::Port8002,
        8003 => CookiePort::Port8003,
        8004 => CookiePort::Port8004,
        8005 => CookiePort::Port8005,
        8080 => CookiePort::Port8080,
        8081 => CookiePort::Port8081,
        8082 => CookiePort::Port8082,
        8083 => CookiePort::Port8083,
        8084 => CookiePort::Port8084,
        8085 => CookiePort::Port8085,
        8090 => CookiePort::Port8090,
        8091 => CookiePort::Port8091,
        8092 => CookiePort::Port8092,
        8093 => CookiePort::Port8093,
        8094 => CookiePort::Port8094,
        8095 => CookiePort::Port8095,
        8100 => CookiePort::Port8100,
        8101 => CookiePort::Port8101,
        8102 => CookiePort::Port8102,
        8103 => CookiePort::Port8103,
        8104 => CookiePort::Port8104,
        8105 => CookiePort::Port8105,
        8200 => CookiePort::Port8200,
        8201 => CookiePort::Port8201,
        8202 => CookiePort::Port8202,
        8203 => CookiePort::Port8203,
        8204 => CookiePort::Port8204,
        8205 => CookiePort::Port8205,
        8443 => CookiePort::Port8443,
        8444 => CookiePort::Port8444,
        8445 => CookiePort::Port8445,
        8446 => CookiePort::Port8446,
        8447 => CookiePort::Port8447,
        8448 => CookiePort::Port8448,
        8888 => CookiePort::Port8888,
        8889 => CookiePort::Port8889,
        8890 => CookiePort::Port8890,
        8891 => CookiePort::Port8891,
        8892 => CookiePort::Port8892,
        8893 => CookiePort::Port8893,
        9000 => CookiePort::Port9000,
        9001 => CookiePort::Port9001,
        9002 => CookiePort::Port9002,
        9003 => CookiePort::Port9003,
        9004 => CookiePort::Port9004,
        9005 => CookiePort::Port9005,
        9090 => CookiePort::Port9090,
        9091 => CookiePort::Port9091,
        9092 => CookiePort::Port9092,
        9093 => CookiePort::Port9093,
        9094 => CookiePort::Port9094,
        9095 => CookiePort::Port9095,
        _ => CookiePort::Other,
    }
}

/// `GetSchemeNameEnum`.
pub fn get_scheme_name_enum(url: &GURL) -> CookieSourceSchemeName {
    use CookieSourceSchemeName::*;
    match url.scheme() {
        b"https" => HttpsScheme,
        b"http" => HttpScheme,
        b"wss" => WssScheme,
        b"ws" => WsScheme,
        b"chrome-extension" => ChromeExtensionScheme,
        b"file" => FileScheme,
        b"about:blank" => AboutBlankURL,
        b"about:srcdoc" => AboutSrcdocURL,
        b"blank" => AboutBlankPath,
        b"srcdoc" => AboutSrcdocPath,
        b"about" => AboutScheme,
        b"blob" => BlobScheme,
        b"content" => ContentScheme,
        b"cid" => ContentIDScheme,
        b"data" => DataScheme,
        b"filesystem" => FileSystemScheme,
        b"ftp" => FtpScheme,
        b"javascript" => JavaScriptScheme,
        b"mailto" => MailToScheme,
        b"tel" => TelScheme,
        b"urn" => UrnScheme,
        _ => Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `CookieConstantsTest.TestCookiePriority`.
    #[test]
    fn test_cookie_priority() {
        // Basic cases.
        assert_eq!("low", cookie_priority_to_string(CookiePriority::Low));
        assert_eq!("medium", cookie_priority_to_string(CookiePriority::Medium));
        assert_eq!("high", cookie_priority_to_string(CookiePriority::High));
        assert_eq!(CookiePriority::Low, string_to_cookie_priority("low"));
        assert_eq!(CookiePriority::Medium, string_to_cookie_priority("medium"));
        assert_eq!(CookiePriority::High, string_to_cookie_priority("high"));
        // Case insensitivity of string_to_cookie_priority().
        assert_eq!(CookiePriority::Low, string_to_cookie_priority("LOW"));
        assert_eq!(CookiePriority::Medium, string_to_cookie_priority("Medium"));
        assert_eq!(CookiePriority::High, string_to_cookie_priority("hiGH"));
        // Value of the default priority.
        assert_eq!(CookiePriority::Medium, CookiePriority::Medium);
        // Numeric values.
        assert!(CookiePriority::Low < CookiePriority::Medium);
        assert!(CookiePriority::Medium < CookiePriority::High);
        // Unrecognized tokens are interpreted as the default priority.
        for bad_token in ["", "lo", "lowerest", "high ", " high", "0"] {
            assert_eq!(CookiePriority::Medium, string_to_cookie_priority(bad_token));
        }
    }

    /// `CookieConstantsTest.TestCookieSameSite`.
    #[test]
    fn test_cookie_same_site() {
        // Test case insensitivity.
        for token in ["None", "none", "NONE"] {
            assert_eq!(
                (CookieSameSite::NoRestriction, CookieSameSiteString::None),
                string_to_cookie_same_site(token)
            );
        }
        for token in ["Lax", "LAX", "lAx"] {
            assert_eq!(
                (CookieSameSite::LaxMode, CookieSameSiteString::Lax),
                string_to_cookie_same_site(token)
            );
        }
        for token in ["Strict", "STRICT", "sTrIcT"] {
            assert_eq!(
                (CookieSameSite::StrictMode, CookieSameSiteString::Strict),
                string_to_cookie_same_site(token)
            );
        }
        for token in ["extended", "EXTENDED", "ExtenDED"] {
            assert_eq!(
                (CookieSameSite::Unspecified, CookieSameSiteString::Extended),
                string_to_cookie_same_site(token)
            );
        }
        // Unrecognized tokens are interpreted as unspecified.
        let bad_tokens = [
            ("", CookieSameSiteString::EmptyString),
            ("foo", CookieSameSiteString::Unrecognized),
            ("none ", CookieSameSiteString::Unrecognized),
            ("strictest", CookieSameSiteString::Unrecognized),
            (" none", CookieSameSiteString::Unrecognized),
            ("0", CookieSameSiteString::Unrecognized),
        ];
        for (bad_token, expected_samesite_string) in bad_tokens {
            assert_eq!(
                (CookieSameSite::Unspecified, expected_samesite_string),
                string_to_cookie_same_site(bad_token),
                "Token: {bad_token:?}"
            );
        }
    }

    /// `CookieConstantsTest.TestReducePortRangeForCookieHistogram`.
    #[test]
    fn test_reduce_port_range_for_cookie_histogram() {
        let test_values = [
            (-1234, CookiePort::Other),
            (0, CookiePort::Other),
            (1, CookiePort::Other),
            (79, CookiePort::Other),
            (80, CookiePort::Port80),
            (445, CookiePort::Port445),
            (3001, CookiePort::Port3001),
            (4200, CookiePort::Port4200),
            (5002, CookiePort::Port5002),
            (7003, CookiePort::Port7003),
            (8001, CookiePort::Port8001),
            (8080, CookiePort::Port8080),
            (8086, CookiePort::Other),
            (8095, CookiePort::Port8095),
            (8100, CookiePort::Port8100),
            (8201, CookiePort::Port8201),
            (8445, CookiePort::Port8445),
            (8888, CookiePort::Port8888),
            (9004, CookiePort::Port9004),
            (9091, CookiePort::Port9091),
            (65535, CookiePort::Other),
            (655356, CookiePort::Other),
        ];
        for (input_port, expected_enum) in test_values {
            assert_eq!(
                expected_enum,
                reduce_port_range_for_cookie_histogram(input_port)
            );
        }
    }
}
