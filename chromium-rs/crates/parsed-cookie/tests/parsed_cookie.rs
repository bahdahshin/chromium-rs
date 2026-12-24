// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

// Port of net/cookies/parsed_cookie_unittest.cc. Inputs and expected values
// are the same as in the C++ tests.

use parsed_cookie::{
    CookiePriority, CookieSameSite, CookieSameSiteString, ExclusionReason,
    NamelessCookieLineParseType, ParsedCookie, WarningReason,
};

/// Concatenates byte pieces into one line.
fn cat(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}

#[test]
fn test_basic() {
    let pc1 = ParsedCookie::new(b"a=b");
    assert!(pc1.is_valid());
    assert!(!pc1.is_secure());
    assert!(!pc1.is_http_only());
    assert!(!pc1.is_partitioned());
    assert_eq!(pc1.name(), b"a");
    assert_eq!(pc1.value(), b"b");
    assert_eq!(pc1.path(), None);
    assert_eq!(pc1.domain(), None);
    assert_eq!(pc1.expires(), None);
    assert_eq!(pc1.max_age(), None);
    assert_eq!(pc1.same_site().0, CookieSameSite::Unspecified);
    assert_eq!(pc1.priority(), CookiePriority::DEFAULT);

    let pc2 = ParsedCookie::new(
        b"c=d; secure; httponly; path=/foo; domain=bar.test; \
          max-age=60; samesite=lax; priority=high; partitioned;",
    );
    assert!(pc2.is_valid());
    assert!(pc2.is_secure());
    assert!(pc2.is_http_only());
    assert!(pc2.is_partitioned());
    assert_eq!(pc2.name(), b"c");
    assert_eq!(pc2.value(), b"d");
    assert_eq!(pc2.path(), Some(&b"/foo"[..]));
    assert_eq!(pc2.domain(), Some(&b"bar.test"[..]));
    assert_eq!(pc2.expires(), None);
    assert_eq!(pc2.max_age(), Some(&b"60"[..]));
    assert_eq!(pc2.same_site().0, CookieSameSite::Lax);
    assert_eq!(pc2.priority(), CookiePriority::High);
}

#[test]
fn test_empty() {
    let lines: [&[u8]; 15] = [
        b"", b"     ", b"=", b"=;", b" =;", b"= ;", b" = ;", b";", b" ;", b" ; ", b"\t", b"\t;",
        b"\t=\t", b"\t=", b"=\t",
    ];
    for line in lines {
        let pc = ParsedCookie::new(line);
        assert!(!pc.is_valid(), "{:?}", line);
    }
}

#[test]
fn test_set_empty_name_value() {
    let empty = ParsedCookie::new(b"");
    assert!(!empty.is_valid());
    assert_eq!(
        empty.status().exclusion_reason(),
        Some(ExclusionReason::NoCookieContent)
    );
    let mut empty = empty;
    assert!(!empty.set_value(b""));
    assert!(!empty.is_valid());

    let mut empty_value = ParsedCookie::new(b"name=");
    assert!(empty_value.is_valid());
    assert_eq!(empty_value.name(), b"name");
    assert!(!empty_value.set_name(b""));
    assert_eq!(empty_value.name(), b"name");
    assert!(empty_value.is_valid());

    let mut empty_name = ParsedCookie::new(b"value");
    assert!(empty_name.is_valid());
    assert_eq!(empty_name.value(), b"value");
    assert!(!empty_name.set_value(b""));
    assert_eq!(empty_name.value(), b"value");
    assert!(empty_name.is_valid());
}

#[test]
fn parse_value_strings() {
    let valid_values: [&[u8]; 5] = [
        b"httpONLY",
        b"1%7C1624663551161",
        b"<K0<r<C_<G_<S0",
        b"lastRequest=1624663552846&activeDays=%5B0%2C0",
        b"si=8da88dce-5fee-4835",
    ];
    for value in valid_values {
        assert_eq!(ParsedCookie::parse_value_string(value), value);
        assert!(ParsedCookie::value_matches_parsed_value(value));
    }

    let invalid_values: [&[u8]; 11] = [
        b"\nhttpONLYsecure",                               // Newline char at start
        b"httpONLY\nsecure",                               // Newline char in middle
        b"httpONLYsecure\n",                               // Newline char at end
        b"\r<K0<r<C_<G_<S0",                               // Carriage return at start
        b"<K0<r\r<C_<G_<S0",                               // Carriage return in middle
        b"<K0<r<C_<G_<S0\r",                               // Carriage return at end
        b";lastRequest=1624663552846",                     // Token separator at start
        b"lastRequest=1624663552846; activeDays=%5B0%2C0", // Separator in middle
        b"\0abcdef",                                       // 0 byte at start
        b"abc\0def",                                       // 0 byte in middle
        b"abcdef\0",                                       // 0 byte at end
    ];
    for value in invalid_values {
        assert_ne!(ParsedCookie::parse_value_string(value), value);
        assert!(!ParsedCookie::value_matches_parsed_value(value));
    }

    // Strings with leading whitespace should parse OK but
    // ValueMatchesParsedValue() should fail.
    let leading_whitespace_values: [&[u8]; 2] = [
        b" 1%7C1624663551161",  // Space at start
        b"\t1%7C1624663551161", // Tab at start
    ];
    for value in leading_whitespace_values {
        assert_eq!(
            ParsedCookie::parse_value_string(value).len(),
            value.len() - 1
        );
        assert!(!ParsedCookie::value_matches_parsed_value(value));
    }

    // Strings with trailing whitespace or the separator character should parse
    // OK but ValueMatchesParsedValue() should fail.
    let valid_values_with_trailing_chars: [&[u8]; 3] = [
        b"lastRequest=1624663552846 ",  // Space at end
        b"lastRequest=1624663552846\t", // Tab at end
        b"lastRequest=1624663552846;",  // Token separator at end
    ];
    let valid_value_length = valid_values_with_trailing_chars[0].len() - 1;
    for value in valid_values_with_trailing_chars {
        assert_eq!(
            ParsedCookie::parse_value_string(value).len(),
            valid_value_length
        );
        assert!(!ParsedCookie::value_matches_parsed_value(value));
    }

    // A valid value (truncated after the ';') but parses out to a substring.
    let value_with_separator_in_middle: &[u8] = b"lastRequest=1624663552846; activeDays=%5B0%2C0";
    assert_eq!(
        ParsedCookie::parse_value_string(value_with_separator_in_middle).len(),
        value_with_separator_in_middle
            .iter()
            .position(|&c| c == b';')
            .unwrap_or(0)
    );
    assert!(!ParsedCookie::value_matches_parsed_value(
        value_with_separator_in_middle
    ));
}

#[test]
fn test_quoted() {
    // These are some quoting cases which the major browsers all handle
    // differently. We match Internet Explorer and Safari.
    let tests: [(&[u8], &[u8]); 4] = [
        // Trailing whitespace after a quoted value. The whitespace after the
        // quote is stripped in all browsers.
        (b"\"zzz \"  ", b"\"zzz \""),
        // Handling a quoted value with a ';', like FOO="zz;pp"  ;
        (b"\"zz;pp\" ;", b"\"zz"),
        // Handling a value with multiple quoted parts.
        (b"\"zzz \"   \"ppp\" ", b"\"zzz \"   \"ppp\""),
        // A quote in a value that didn't start quoted.
        (b"A\"B", b"A\"B"),
    ];
    for (input, expected) in tests {
        let line = cat(&[b"aBc=", input, b" ; path=\"/\"  ; httponly "]);
        let mut pc = ParsedCookie::new(&line);
        assert!(pc.is_valid());
        assert!(!pc.is_secure());
        assert!(pc.is_http_only());
        assert_eq!(pc.name(), b"aBc");
        assert_eq!(pc.value(), expected);
        let value = pc.value().to_vec();
        assert!(pc.set_value(&value));
        assert_eq!(pc.value(), expected);
        // If a path was quoted, the path attribute keeps the quotes.
        assert_eq!(pc.path(), Some(&b"\"/\""[..]));
    }
}

#[test]
fn test_nameless() {
    let pc = ParsedCookie::new(b"BLAHHH; path=/; secure;");
    assert!(pc.is_valid());
    assert!(pc.is_secure());
    assert_eq!(pc.path(), Some(&b"/"[..]));
    assert_eq!(pc.name(), b"");
    assert_eq!(pc.value(), b"BLAHHH");
    assert_eq!(pc.priority(), CookiePriority::DEFAULT);
    assert_eq!(
        pc.nameless_cookie_line_parse_type(),
        Some(NamelessCookieLineParseType::BareToken)
    );
}

#[test]
fn nameless_matching_attribute_value() {
    let pc = ParsedCookie::new(b"secuRe; path=/;");
    assert!(pc.is_valid());
    assert!(!pc.is_secure());
    assert_eq!(pc.path(), Some(&b"/"[..]));
    assert_eq!(pc.name(), b"");
    assert_eq!(pc.value(), b"secuRe");
    assert_eq!(pc.priority(), CookiePriority::DEFAULT);
    assert_eq!(
        pc.nameless_cookie_line_parse_type(),
        Some(NamelessCookieLineParseType::BareTokenMatchingAttributeName)
    );
}

#[test]
fn test_attribute_case() {
    let pc = ParsedCookie::new(
        b"BLAH; Path=/; sECuRe; httpONLY; sAmESitE=LaX; pRIoRitY=hIgH; pARTitIoNeD;",
    );
    assert!(pc.is_valid());
    assert!(pc.is_secure());
    assert!(pc.is_http_only());
    assert!(pc.is_partitioned());
    assert_eq!(pc.same_site().0, CookieSameSite::Lax);
    assert_eq!(pc.path(), Some(&b"/"[..]));
    assert_eq!(pc.name(), b"");
    assert_eq!(pc.value(), b"BLAH");
    assert_eq!(pc.priority(), CookiePriority::High);
    assert_eq!(pc.number_of_attributes(), 6);
    assert_eq!(
        pc.nameless_cookie_line_parse_type(),
        Some(NamelessCookieLineParseType::BareToken)
    );
}

#[test]
fn test_double_quoted_nameless() {
    let pc = ParsedCookie::new(b"\"BLA\\\"HHH\"; path=/; secure;");
    assert!(pc.is_valid());
    assert!(pc.is_secure());
    assert_eq!(pc.path(), Some(&b"/"[..]));
    assert_eq!(pc.name(), b"");
    assert_eq!(pc.value(), b"\"BLA\\\"HHH\"");
    assert_eq!(pc.priority(), CookiePriority::DEFAULT);
    assert_eq!(pc.number_of_attributes(), 2);
    assert_eq!(
        pc.nameless_cookie_line_parse_type(),
        Some(NamelessCookieLineParseType::BareToken)
    );
}

#[test]
fn quote_off_the_end() {
    let pc = ParsedCookie::new(b"a=\"B");
    assert!(pc.is_valid());
    assert_eq!(pc.name(), b"a");
    assert_eq!(pc.value(), b"\"B");
    assert_eq!(pc.priority(), CookiePriority::DEFAULT);
    assert_eq!(pc.number_of_attributes(), 0);
}

#[test]
fn missing_name() {
    let pc = ParsedCookie::new(b"=ABC");
    assert!(pc.is_valid());
    assert_eq!(pc.name(), b"");
    assert_eq!(pc.value(), b"ABC");
    assert_eq!(pc.priority(), CookiePriority::DEFAULT);
    assert_eq!(pc.number_of_attributes(), 0);
    assert_eq!(
        pc.nameless_cookie_line_parse_type(),
        Some(NamelessCookieLineParseType::EqualsPrecedingToken)
    );

    // Ensure that a preceding equal sign is emitted in the cookie line.
    let mut pc2 = ParsedCookie::new(b"=ABC");
    assert_eq!(pc2.to_cookie_line(), b"=ABC");
    assert!(pc2.set_value(b"param=value"));
    assert_eq!(pc2.to_cookie_line(), b"=param=value");
    assert_eq!(
        pc2.nameless_cookie_line_parse_type(),
        Some(NamelessCookieLineParseType::EqualsPrecedingToken)
    );

    let pc3 = ParsedCookie::new(b"=param=value");
    assert_eq!(pc3.name(), b"");
    assert_eq!(pc3.value(), b"param=value");
    assert_eq!(pc3.to_cookie_line(), b"=param=value");
    assert_eq!(
        pc3.nameless_cookie_line_parse_type(),
        Some(NamelessCookieLineParseType::NamelessWithAmbiguousValue)
    );
}

#[test]
fn missing_value() {
    let pc = ParsedCookie::new(b"ABC=;  path = /wee");
    assert!(pc.is_valid());
    assert_eq!(pc.name(), b"ABC");
    assert_eq!(pc.value(), b"");
    assert_eq!(pc.path(), Some(&b"/wee"[..]));
    assert_eq!(pc.priority(), CookiePriority::DEFAULT);
    assert_eq!(pc.number_of_attributes(), 1);
    assert_eq!(pc.nameless_cookie_line_parse_type(), None);

    // Ensure that a trailing equal sign is emitted in the cookie line.
    let pc2 = ParsedCookie::new(b"ABC=");
    assert_eq!(pc2.to_cookie_line(), b"ABC=");
    assert_eq!(pc2.nameless_cookie_line_parse_type(), None);
}

#[test]
fn whitespace() {
    let pc = ParsedCookie::new(b"  A  = BC  ;secure;;;   samesite = lax     ");
    assert!(pc.is_valid());
    assert_eq!(pc.name(), b"A");
    assert_eq!(pc.value(), b"BC");
    assert_eq!(pc.path(), None);
    assert_eq!(pc.domain(), None);
    assert!(pc.is_secure());
    assert!(!pc.is_http_only());
    assert_eq!(pc.same_site().0, CookieSameSite::Lax);
    assert_eq!(pc.priority(), CookiePriority::DEFAULT);
    // We parse anything between ; as attributes, so we end up with two
    // attributes with an empty string name and value.
    assert_eq!(pc.number_of_attributes(), 4);
    assert_eq!(pc.nameless_cookie_line_parse_type(), None);
}

#[test]
fn leading_whitespace_equals() {
    let pc = ParsedCookie::new(b"    = BC  ;secure;;;   samesite = lax     ");
    assert!(pc.is_valid());
    assert!(pc.name().is_empty());
    assert_eq!(pc.value(), b"BC");
    assert_eq!(pc.path(), None);
    assert_eq!(pc.domain(), None);
    assert!(pc.is_secure());
    assert!(!pc.is_http_only());
    assert_eq!(pc.same_site().0, CookieSameSite::Lax);
    assert_eq!(pc.priority(), CookiePriority::DEFAULT);
    assert_eq!(
        pc.nameless_cookie_line_parse_type(),
        Some(NamelessCookieLineParseType::EqualsPrecedingToken)
    );
}

#[test]
fn multiple_equals() {
    let pc = ParsedCookie::new(b"  A=== BC  ;secure;;;   httponly");
    assert!(pc.is_valid());
    assert_eq!(pc.name(), b"A");
    assert_eq!(pc.value(), b"== BC");
    assert_eq!(pc.path(), None);
    assert_eq!(pc.domain(), None);
    assert!(pc.is_secure());
    assert!(pc.is_http_only());
    assert_eq!(pc.same_site().0, CookieSameSite::Unspecified);
    assert_eq!(pc.priority(), CookiePriority::DEFAULT);
    assert_eq!(pc.number_of_attributes(), 4);
    assert_eq!(pc.nameless_cookie_line_parse_type(), None);
}

#[test]
fn quoted_trailing_whitespace() {
    let pc = ParsedCookie::new(
        b"ANCUUID=\"zohNumRKgI0oxyhSsV3Z7D\"  ; \
          expires=Sun, 18-Apr-2027 21:06:29 GMT ; \
          path=/  ;  ",
    );
    assert!(pc.is_valid());
    assert_eq!(pc.name(), b"ANCUUID");
    // Stripping whitespace after the quotes matches all other major browsers.
    assert_eq!(pc.value(), b"\"zohNumRKgI0oxyhSsV3Z7D\"");
    assert!(pc.expires().is_some());
    assert_eq!(pc.path(), Some(&b"/"[..]));
    assert_eq!(pc.priority(), CookiePriority::DEFAULT);
    assert_eq!(pc.number_of_attributes(), 2);
    assert_eq!(pc.nameless_cookie_line_parse_type(), None);
}

#[test]
fn trailing_whitespace() {
    let pc = ParsedCookie::new(
        b"ANCUUID=zohNumRKgI0oxyhSsV3Z7D  ; \
          expires=Sun, 18-Apr-2027 21:06:29 GMT ; \
          path=/  ;  ",
    );
    assert!(pc.is_valid());
    assert_eq!(pc.name(), b"ANCUUID");
    assert_eq!(pc.value(), b"zohNumRKgI0oxyhSsV3Z7D");
    assert!(pc.expires().is_some());
    assert_eq!(pc.path(), Some(&b"/"[..]));
    assert_eq!(pc.priority(), CookiePriority::DEFAULT);
    assert_eq!(pc.number_of_attributes(), 2);
    assert_eq!(pc.nameless_cookie_line_parse_type(), None);
}

#[test]
fn lots_of_pairs() {
    for i in 1..100 {
        let mut line = b"a=b;".to_vec();
        line.extend(std::iter::repeat_n(b';', i));
        line.extend_from_slice(b"secure");
        let c = ParsedCookie::new(&line);
        assert_eq!(c.name(), b"a");
        assert_eq!(c.value(), b"b");
        assert!(c.is_valid());
        assert!(c.is_secure());
    }
}

#[test]
fn enforce_size_constraints() {
    let max_name = vec![b'a'; ParsedCookie::MAX_COOKIE_NAME_PLUS_VALUE_SIZE];
    let max_value = vec![b'b'; ParsedCookie::MAX_COOKIE_NAME_PLUS_VALUE_SIZE];
    let almost_max_name = max_name[1..].to_vec();
    let almost_max_value = max_value[1..].to_vec();

    // Test name + value size limits enforced by the constructor.
    let pc1 = ParsedCookie::new(&cat(&[&max_name, b"="]));
    assert!(pc1.is_valid());
    assert_eq!(pc1.name(), &max_name[..]);

    let pc2 = ParsedCookie::new(&cat(&[&max_name, b"=; path=/foo;"]));
    assert!(pc2.is_valid());
    assert_eq!(pc2.name(), &max_name[..]);

    let pc3 = ParsedCookie::new(&cat(&[&max_name, b"X="]));
    assert!(!pc3.is_valid());
    assert_eq!(
        pc3.status().exclusion_reason(),
        Some(ExclusionReason::NameValuePairExceedsMaxSize)
    );

    let pc4 = ParsedCookie::new(&cat(&[b"=", &max_value]));
    assert!(pc4.is_valid());
    assert_eq!(pc4.value(), &max_value[..]);

    let pc5 = ParsedCookie::new(&cat(&[b"=", &max_value, b"; path=/foo;"]));
    assert!(pc5.is_valid());
    assert_eq!(pc5.value(), &max_value[..]);

    let pc6 = ParsedCookie::new(&cat(&[b"=", &max_value, b"X"]));
    assert!(!pc6.is_valid());
    assert_eq!(
        pc6.status().exclusion_reason(),
        Some(ExclusionReason::NameValuePairExceedsMaxSize)
    );

    let pc7 = ParsedCookie::new(&cat(&[&almost_max_name, b"=x"]));
    assert!(pc7.is_valid());
    assert_eq!(pc7.name(), &almost_max_name[..]);
    assert_eq!(pc7.value(), b"x");

    let pc8 = ParsedCookie::new(&cat(&[&almost_max_name, b"=x; path=/foo;"]));
    assert!(pc8.is_valid());
    assert_eq!(pc8.name(), &almost_max_name[..]);
    assert_eq!(pc8.value(), b"x");

    let pc9 = ParsedCookie::new(&cat(&[&almost_max_name, b"=xX"]));
    assert!(!pc9.is_valid());
    assert_eq!(
        pc9.status().exclusion_reason(),
        Some(ExclusionReason::NameValuePairExceedsMaxSize)
    );

    let pc10 = ParsedCookie::new(&cat(&[b"x=", &almost_max_value]));
    assert!(pc10.is_valid());
    assert_eq!(pc10.name(), b"x");
    assert_eq!(pc10.value(), &almost_max_value[..]);

    let pc11 = ParsedCookie::new(&cat(&[b"x=", &almost_max_value, b"; path=/foo;"]));
    assert!(pc11.is_valid());
    assert_eq!(pc11.name(), b"x");
    assert_eq!(pc11.value(), &almost_max_value[..]);

    let pc12 = ParsedCookie::new(&cat(&[b"xX=", &almost_max_value]));
    assert!(!pc12.is_valid());
    assert_eq!(
        pc12.status().exclusion_reason(),
        Some(ExclusionReason::NameValuePairExceedsMaxSize)
    );

    // Test attribute value size limits enforced by the constructor.
    let almost_max_path = vec![b'c'; ParsedCookie::MAX_COOKIE_ATTRIBUTE_VALUE_SIZE - 1];
    let max_path = cat(&[b"/", &almost_max_path]);
    let too_long_path = cat(&[b"/X", &almost_max_path]);

    let pc20 = ParsedCookie::new(&cat(&[b"name=value; path=", &max_path]));
    assert!(pc20.is_valid());
    assert_eq!(pc20.path(), Some(&max_path[..]));

    let pc21 = ParsedCookie::new(&cat(&[b"name=value; path=", &too_long_path]));
    assert!(pc21.is_valid());
    assert_eq!(pc21.path(), None);
    assert!(pc21
        .status()
        .has_warning(WarningReason::AttributeValueExceedsMaxSize));

    // NOTE: max_domain is based on the max attribute value as defined in
    // RFC6525bis. ParsedCookie does not restrict domains to the smaller size
    // recommended by RFC1123.
    let mut max_domain = vec![b'd'; ParsedCookie::MAX_COOKIE_ATTRIBUTE_VALUE_SIZE];
    let domain_tail_start = ParsedCookie::MAX_COOKIE_ATTRIBUTE_VALUE_SIZE - 4;
    max_domain[domain_tail_start..].copy_from_slice(b".com");
    let too_long_domain = cat(&[b"x", &max_domain]);

    let pc30 = ParsedCookie::new(&cat(&[b"name=value; domain=", &max_domain]));
    assert!(pc30.is_valid());
    assert_eq!(pc30.domain(), Some(&max_domain[..]));

    let pc31 = ParsedCookie::new(&cat(&[b"name=value; domain=", &too_long_domain]));
    assert!(pc31.is_valid());
    assert_eq!(pc31.domain(), None);
    assert!(pc31
        .status()
        .has_warning(WarningReason::AttributeValueExceedsMaxSize));

    let pc40_suffix: &[u8] = b"; domain=example.com";
    let mut pc40 = ParsedCookie::new(&cat(&[b"a=b", pc40_suffix]));
    assert!(pc40.is_valid());

    // Test name + value size limits enforced by SetName / SetValue.
    assert!(!pc40.set_name(&max_name));
    assert_eq!(pc40.to_cookie_line(), cat(&[b"a=b", pc40_suffix]));
    assert!(pc40.is_valid());

    assert!(!pc40.set_value(&max_value));
    assert_eq!(pc40.to_cookie_line(), cat(&[b"a=b", pc40_suffix]));
    assert!(pc40.is_valid());

    assert!(pc40.set_name(&almost_max_name));
    assert_eq!(
        pc40.to_cookie_line(),
        cat(&[&almost_max_name, b"=b", pc40_suffix])
    );
    assert!(pc40.is_valid());

    assert!(!pc40.set_value(b"xX"));
    assert_eq!(
        pc40.to_cookie_line(),
        cat(&[&almost_max_name, b"=b", pc40_suffix])
    );
    assert!(pc40.is_valid());

    assert!(pc40.set_name(b"a"));
    assert!(pc40.set_value(&almost_max_value));
    assert_eq!(
        pc40.to_cookie_line(),
        cat(&[b"a=", &almost_max_value, pc40_suffix])
    );
    assert!(pc40.is_valid());

    assert!(!pc40.set_name(b"xX"));
    assert_eq!(
        pc40.to_cookie_line(),
        cat(&[b"a=", &almost_max_value, pc40_suffix])
    );
    assert!(pc40.is_valid());

    let lots_of_spaces = vec![b' '; ParsedCookie::MAX_COOKIE_NAME_PLUS_VALUE_SIZE];
    let test_str: &[u8] = b"test";
    let padded_test_str = cat(&[&lots_of_spaces, test_str, &lots_of_spaces]);

    // Ensure that leading/trailing whitespace gets stripped before the length
    // calculations are enforced.
    let mut pc41 = ParsedCookie::new(b"name=value");
    assert!(pc41.set_name(&padded_test_str));
    assert!(pc41.set_value(&padded_test_str));
    assert_eq!(pc41.name(), test_str);
    assert_eq!(pc41.value(), test_str);

    let name_equals_value: &[u8] = b"name=value";
    let mut pc50 = ParsedCookie::new(name_equals_value);
    assert!(pc50.set_path(&max_path));
    assert_eq!(pc50.path(), Some(&max_path[..]));
    assert_eq!(
        pc50.to_cookie_line(),
        cat(&[name_equals_value, b"; path=", &max_path])
    );
    assert!(pc50.is_valid());

    // Test attribute value size limits enforced by SetPath.
    assert!(!pc50.set_path(&too_long_path));
    assert_eq!(pc50.path(), Some(&max_path[..]));
    assert_eq!(
        pc50.to_cookie_line(),
        cat(&[name_equals_value, b"; path=", &max_path])
    );
    assert!(pc50.is_valid());

    let test_path: &[u8] = b"/test";
    let padded_test_path = cat(&[&lots_of_spaces, test_path, &lots_of_spaces]);
    assert!(pc50.set_path(&padded_test_path));
    assert_eq!(pc50.path(), Some(test_path));

    let mut pc51 = ParsedCookie::new(name_equals_value);
    assert!(pc51.set_domain(&max_domain));
    assert_eq!(pc51.domain(), Some(&max_domain[..]));
    assert_eq!(
        pc51.to_cookie_line(),
        cat(&[name_equals_value, b"; domain=", &max_domain])
    );
    assert!(pc51.is_valid());

    // Test attribute value size limits enforced by SetDomain.
    assert!(!pc51.set_domain(&too_long_domain));
    assert_eq!(pc51.domain(), Some(&max_domain[..]));
    assert_eq!(
        pc51.to_cookie_line(),
        cat(&[name_equals_value, b"; domain=", &max_domain])
    );
    assert!(pc51.is_valid());

    let test_domain: &[u8] = b"example.com";
    let padded_test_domain = cat(&[&lots_of_spaces, test_domain, &lots_of_spaces]);
    assert!(pc51.set_domain(&padded_test_domain));
    assert_eq!(pc51.domain(), Some(test_domain));
}

#[test]
fn embedded_terminator() {
    let pc1 = ParsedCookie::new(b"AAA=BB\0ZYX");
    let pc2 = ParsedCookie::new(b"AAA=BB\rZYX");
    let pc3 = ParsedCookie::new(b"AAA=BB\nZYX");
    assert!(!pc1.is_valid());
    assert!(!pc2.is_valid());
    assert!(!pc3.is_valid());
    assert_eq!(
        pc1.status().exclusion_reason(),
        Some(ExclusionReason::DisallowedCharacter)
    );
    assert_eq!(
        pc2.status().exclusion_reason(),
        Some(ExclusionReason::DisallowedCharacter)
    );
    assert_eq!(
        pc3.status().exclusion_reason(),
        Some(ExclusionReason::DisallowedCharacter)
    );
}

#[test]
fn parse_tokens_and_values() {
    assert_eq!(ParsedCookie::parse_token_string(b"hello\nworld"), b"hello");
    assert_eq!(
        ParsedCookie::parse_token_string(b"fs!!@;helloworld"),
        b"fs!!@"
    );
    assert_eq!(
        ParsedCookie::parse_token_string(b"hello world\tgood\rbye"),
        b"hello world\tgood"
    );
    assert_eq!(ParsedCookie::parse_token_string(b"A=B=C;D=E"), b"A");

    assert_eq!(ParsedCookie::parse_value_string(b"hello\nworld"), b"hello");
    assert_eq!(
        ParsedCookie::parse_value_string(b"fs!!@;helloworld"),
        b"fs!!@"
    );
    assert_eq!(
        ParsedCookie::parse_value_string(b"hello world\tgood\rbye"),
        b"hello world\tgood"
    );
    assert_eq!(ParsedCookie::parse_value_string(b"A=B=C;D=E"), b"A=B=C");
}

#[test]
fn serialize_cookie_line() {
    let input = b"ANCUUID=zohNumRKgI0oxyhSsV3Z7D  ; \
                  expires=Sun, 18-Apr-2027 21:06:29 GMT ; \
                  path=/  ;  priority=low  ;  ";
    let output = b"ANCUUID=zohNumRKgI0oxyhSsV3Z7D; \
                   expires=Sun, 18-Apr-2027 21:06:29 GMT; \
                   path=/; priority=low";
    let pc = ParsedCookie::new(input);
    assert_eq!(pc.to_cookie_line(), output);
}

#[test]
fn set_name_and_value() {
    let mut cookie = ParsedCookie::new(b"a=b");
    assert!(cookie.is_valid());
    assert!(cookie.set_domain(b"foobar.com"));
    assert!(cookie.set_name(b"name"));
    assert!(cookie.set_value(b"value"));
    assert_eq!(cookie.to_cookie_line(), b"name=value; domain=foobar.com");
    assert!(cookie.is_valid());

    let mut pc = ParsedCookie::new(b"name=value");
    assert!(pc.is_valid());

    // Set invalid name / value.
    assert!(!pc.set_name(b"foo\nbar"));
    assert_eq!(pc.to_cookie_line(), b"name=value");
    assert!(pc.is_valid());

    assert!(!pc.set_name(b"foo\rbar"));
    assert_eq!(pc.to_cookie_line(), b"name=value");
    assert!(pc.is_valid());

    assert!(!pc.set_value(b"foo\0bar"));
    assert_eq!(pc.to_cookie_line(), b"name=value");
    assert!(pc.is_valid());

    // Set previously invalid name / value.
    assert!(pc.set_name(b"@foobar"));
    assert_eq!(pc.to_cookie_line(), b"@foobar=value");
    assert!(pc.is_valid());

    assert!(pc.set_name(b"foo bar"));
    assert_eq!(pc.to_cookie_line(), b"foo bar=value");
    assert!(pc.is_valid());

    assert!(pc.set_name(b"\"foobar"));
    assert_eq!(pc.to_cookie_line(), b"\"foobar=value");
    assert!(pc.is_valid());

    assert!(pc.set_value(b"foo bar"));
    assert_eq!(pc.to_cookie_line(), b"\"foobar=foo bar");
    assert!(pc.is_valid());

    assert!(pc.set_value(b"\"foobar"));
    assert_eq!(pc.to_cookie_line(), b"\"foobar=\"foobar");
    assert!(pc.is_valid());

    assert!(pc.set_name(b"  foo bar  "));
    assert_eq!(pc.to_cookie_line(), b"foo bar=\"foobar");
    assert!(pc.is_valid());

    assert!(pc.set_value(b"  foo bar  "));
    assert_eq!(pc.to_cookie_line(), b"foo bar=foo bar");
    assert!(pc.is_valid());

    // Set valid name / value.
    assert!(pc.set_value(b"value"));
    assert!(pc.set_name(b""));
    assert_eq!(pc.to_cookie_line(), b"=value");
    assert!(pc.is_valid());

    assert!(pc.set_name(b"test"));
    assert_eq!(pc.to_cookie_line(), b"test=value");
    assert!(pc.is_valid());

    assert!(pc.set_value(b"\"foobar\""));
    assert_eq!(pc.to_cookie_line(), b"test=\"foobar\"");
    assert!(pc.is_valid());

    assert!(pc.set_value(b""));
    assert_eq!(pc.to_cookie_line(), b"test=");
    assert!(pc.is_valid());

    // Ensure that failure occurs when trying to set a name containing '='.
    assert!(!pc.set_name(b"invalid=name"));
    assert_eq!(pc.to_cookie_line(), b"test=");
    assert!(pc.is_valid());

    // Ensure that trying to set a name containing ';' fails.
    assert!(!pc.set_name(b"invalid;name"));
    assert_eq!(pc.to_cookie_line(), b"test=");
    assert!(pc.is_valid());

    assert!(!pc.set_value(b"invalid;value"));
    assert_eq!(pc.to_cookie_line(), b"test=");
    assert!(pc.is_valid());

    // Ensure tab characters are treated as control characters.
    assert!(!pc.set_name(b"\tinvalid\t"));
    assert_eq!(pc.to_cookie_line(), b"test=");
    assert!(pc.is_valid());

    assert!(!pc.set_value(b"\tinvalid\t"));
    assert_eq!(pc.to_cookie_line(), b"test=");
    assert!(pc.is_valid());

    assert!(!pc.set_name(b"na\tme"));
    assert_eq!(pc.to_cookie_line(), b"test=");
    assert!(pc.is_valid());

    assert!(!pc.set_value(b"val\tue"));
    assert_eq!(pc.to_cookie_line(), b"test=");
    assert!(pc.is_valid());
}

#[test]
fn set_attributes() {
    let mut pc = ParsedCookie::new(b"name=value");
    assert!(pc.is_valid());

    // Clear an unset attribute.
    assert!(pc.set_domain(b""));
    assert_eq!(pc.domain(), None);
    assert_eq!(pc.to_cookie_line(), b"name=value");
    assert!(pc.is_valid());

    // Set a string containing an invalid character.
    assert!(!pc.set_domain(b"foo;bar"));
    assert_eq!(pc.domain(), None);
    assert_eq!(pc.to_cookie_line(), b"name=value");
    assert!(pc.is_valid());

    // Set all other attributes and check that they are appended in order.
    assert!(pc.set_domain(b"domain.com"));
    assert!(pc.set_path(b"/"));
    assert!(pc.set_expires(b"Sun, 18-Apr-2027 21:06:29 GMT"));
    assert!(pc.set_max_age(b"12345"));
    assert!(pc.set_is_secure(true));
    assert!(pc.set_is_http_only(true));
    assert!(pc.set_is_http_only(true));
    assert!(pc.set_same_site(b"LAX"));
    assert!(pc.set_priority(b"HIGH"));
    assert!(pc.set_is_partitioned(true));
    assert_eq!(
        pc.to_cookie_line(),
        b"name=value; domain=domain.com; path=/; \
          expires=Sun, 18-Apr-2027 21:06:29 GMT; max-age=12345; secure; \
          httponly; samesite=LAX; priority=HIGH; partitioned"
    );
    assert!(pc.domain().is_some());
    assert!(pc.path().is_some());
    assert!(pc.expires().is_some());
    assert!(pc.max_age().is_some());
    assert!(pc.is_secure());
    assert!(pc.is_http_only());
    assert_eq!(pc.same_site().0, CookieSameSite::Lax);
    assert_eq!(pc.priority(), CookiePriority::High);

    // Modify one attribute in the middle.
    assert!(pc.set_path(b"/foo"));
    assert!(pc.domain().is_some());
    assert_eq!(pc.path(), Some(&b"/foo"[..]));
    assert!(pc.expires().is_some());
    assert!(pc.is_secure());
    assert!(pc.is_http_only());
    assert_eq!(
        pc.to_cookie_line(),
        b"name=value; domain=domain.com; path=/foo; \
          expires=Sun, 18-Apr-2027 21:06:29 GMT; max-age=12345; secure; \
          httponly; samesite=LAX; priority=HIGH; partitioned"
    );

    // Set priority to medium.
    assert!(pc.set_priority(b"medium"));
    assert_eq!(pc.priority(), CookiePriority::Medium);
    assert_eq!(
        pc.to_cookie_line(),
        b"name=value; domain=domain.com; path=/foo; \
          expires=Sun, 18-Apr-2027 21:06:29 GMT; max-age=12345; secure; \
          httponly; samesite=LAX; priority=medium; partitioned"
    );

    // Clear attribute from the end.
    assert!(pc.set_is_partitioned(false));
    assert!(!pc.is_partitioned());
    assert_eq!(
        pc.to_cookie_line(),
        b"name=value; domain=domain.com; path=/foo; \
          expires=Sun, 18-Apr-2027 21:06:29 GMT; max-age=12345; secure; \
          httponly; samesite=LAX; priority=medium"
    );

    // Clear the rest and change the name and value.
    assert!(pc.set_domain(b""));
    assert!(pc.set_path(b""));
    assert!(pc.set_expires(b""));
    assert!(pc.set_max_age(b""));
    assert!(pc.set_is_secure(false));
    assert!(pc.set_is_http_only(false));
    assert!(pc.set_same_site(b""));
    assert!(pc.set_name(b"name2"));
    assert!(pc.set_value(b"value2"));
    assert!(pc.set_priority(b""));
    assert_eq!(pc.domain(), None);
    assert_eq!(pc.path(), None);
    assert_eq!(pc.expires(), None);
    assert_eq!(pc.max_age(), None);
    assert!(!pc.is_secure());
    assert!(!pc.is_http_only());
    assert_eq!(pc.same_site().0, CookieSameSite::Unspecified);
    assert!(pc.set_is_partitioned(false));
    assert_eq!(pc.to_cookie_line(), b"name2=value2");
    assert!(!pc.is_partitioned());
}

// Setting the domain attribute to the empty string should be valid.
#[test]
fn empty_domain_attribute_valid() {
    let pc = ParsedCookie::new(b"name=value; domain=");
    assert!(pc.is_valid());
}

// Set the domain attribute twice in a cookie line. If the second attribute's
// value is empty, it should equal the empty string.
#[test]
fn multiple_domain_attributes() {
    let pc1 = ParsedCookie::new(b"name=value; domain=foo.com; domain=bar.com");
    assert_eq!(pc1.domain(), Some(&b"bar.com"[..]));

    let pc2 = ParsedCookie::new(b"name=value; domain=foo.com; domain=");
    assert_eq!(pc2.domain(), Some(&b""[..]));
}

// The last SameSite attribute determines the mode, even if preceding or
// succeeding attributes are unrecognized or invalid.
#[test]
fn multiple_same_site_attributes() {
    let cases: [(&[u8], CookieSameSite, CookieSameSiteString); 8] = [
        (
            b"name=value; SameSite=None; SameSite=blah",
            CookieSameSite::Unspecified,
            CookieSameSiteString::Unrecognized,
        ),
        (
            b"name=value; SameSite=blah; SameSite=None",
            CookieSameSite::NoRestriction,
            CookieSameSiteString::None,
        ),
        (
            b"name=value; SameSite=None; SameSite=Lax",
            CookieSameSite::Lax,
            CookieSameSiteString::Lax,
        ),
        (
            b"name=value; SameSite=Lax; SameSite=Strict",
            CookieSameSite::Strict,
            CookieSameSiteString::Strict,
        ),
        (
            b"name=value; SameSite=Strict; SameSite=None",
            CookieSameSite::NoRestriction,
            CookieSameSiteString::None,
        ),
        (
            b"name=value; SameSite=blah; SameSite=invalid",
            CookieSameSite::Unspecified,
            CookieSameSiteString::Unrecognized,
        ),
        (
            b"name=value; SameSite=None; SameSite=",
            CookieSameSite::Unspecified,
            CookieSameSiteString::EmptyString,
        ),
        (
            b"name=value; SameSite=; SameSite=None",
            CookieSameSite::NoRestriction,
            CookieSameSiteString::None,
        ),
    ];
    for (line, mode, raw) in cases {
        let pc = ParsedCookie::new(line);
        assert!(pc.is_valid());
        assert_eq!(pc.same_site(), (mode, raw));
    }
}

#[test]
fn set_priority() {
    let mut pc = ParsedCookie::new(b"name=value");
    assert!(pc.is_valid());
    assert_eq!(pc.to_cookie_line(), b"name=value");
    assert_eq!(pc.priority(), CookiePriority::DEFAULT);

    // Test each priority, expect case-insensitive compare.
    assert!(pc.set_priority(b"high"));
    assert_eq!(pc.to_cookie_line(), b"name=value; priority=high");
    assert_eq!(pc.priority(), CookiePriority::High);

    assert!(pc.set_priority(b"mEDium"));
    assert_eq!(pc.to_cookie_line(), b"name=value; priority=mEDium");
    assert_eq!(pc.priority(), CookiePriority::Medium);

    assert!(pc.set_priority(b"LOW"));
    assert_eq!(pc.to_cookie_line(), b"name=value; priority=LOW");
    assert_eq!(pc.priority(), CookiePriority::Low);

    // Interpret invalid priority values as the default.
    assert!(pc.set_priority(b"Blah"));
    assert_eq!(pc.to_cookie_line(), b"name=value; priority=Blah");
    assert_eq!(pc.priority(), CookiePriority::DEFAULT);

    assert!(pc.set_priority(b"lowerest"));
    assert_eq!(pc.to_cookie_line(), b"name=value; priority=lowerest");
    assert_eq!(pc.priority(), CookiePriority::DEFAULT);

    assert!(pc.set_priority(b""));
    assert_eq!(pc.to_cookie_line(), b"name=value");
    assert_eq!(pc.priority(), CookiePriority::DEFAULT);
}

#[test]
fn set_same_site() {
    let mut pc = ParsedCookie::new(b"name=value");
    assert!(pc.is_valid());
    assert_eq!(pc.to_cookie_line(), b"name=value");
    assert_eq!(pc.same_site().0, CookieSameSite::Unspecified);

    // Test each samesite directive, expect case-insensitive compare.
    assert!(pc.set_same_site(b"strict"));
    assert_eq!(pc.to_cookie_line(), b"name=value; samesite=strict");
    assert_eq!(pc.same_site().0, CookieSameSite::Strict);
    assert!(pc.is_valid());

    assert!(pc.set_same_site(b"lAx"));
    assert_eq!(pc.to_cookie_line(), b"name=value; samesite=lAx");
    assert_eq!(pc.same_site().0, CookieSameSite::Lax);
    assert!(pc.is_valid());

    assert!(pc.set_same_site(b"LAX"));
    assert_eq!(pc.to_cookie_line(), b"name=value; samesite=LAX");
    assert_eq!(pc.same_site().0, CookieSameSite::Lax);
    assert!(pc.is_valid());

    assert!(pc.set_same_site(b"None"));
    assert_eq!(pc.to_cookie_line(), b"name=value; samesite=None");
    assert_eq!(pc.same_site().0, CookieSameSite::NoRestriction);
    assert!(pc.is_valid());

    assert!(pc.set_same_site(b"NONE"));
    assert_eq!(pc.to_cookie_line(), b"name=value; samesite=NONE");
    assert_eq!(pc.same_site().0, CookieSameSite::NoRestriction);
    assert!(pc.is_valid());

    // Remove the SameSite attribute.
    assert!(pc.set_same_site(b""));
    assert_eq!(pc.to_cookie_line(), b"name=value");
    assert_eq!(pc.same_site().0, CookieSameSite::Unspecified);
    assert!(pc.is_valid());

    assert!(pc.set_same_site(b"Blah"));
    assert_eq!(pc.to_cookie_line(), b"name=value; samesite=Blah");
    assert_eq!(pc.same_site().0, CookieSameSite::Unspecified);
    assert!(pc.is_valid());
}

// The raw SameSite form is reported alongside the mode.
#[test]
fn cookie_same_site_string_enum() {
    let mut pc = ParsedCookie::new(b"name=value; SameSite");
    assert_eq!(
        pc.same_site(),
        (
            CookieSameSite::Unspecified,
            CookieSameSiteString::EmptyString
        )
    );

    pc.set_same_site(b"Strict");
    assert_eq!(
        pc.same_site(),
        (CookieSameSite::Strict, CookieSameSiteString::Strict)
    );

    pc.set_same_site(b"Lax");
    assert_eq!(
        pc.same_site(),
        (CookieSameSite::Lax, CookieSameSiteString::Lax)
    );

    pc.set_same_site(b"None");
    assert_eq!(
        pc.same_site(),
        (CookieSameSite::NoRestriction, CookieSameSiteString::None)
    );

    pc.set_same_site(b"Extended");
    assert_eq!(
        pc.same_site(),
        (CookieSameSite::Unspecified, CookieSameSiteString::Extended)
    );

    pc.set_same_site(b"Bananas");
    assert_eq!(
        pc.same_site(),
        (
            CookieSameSite::Unspecified,
            CookieSameSiteString::Unrecognized
        )
    );

    let pc2 = ParsedCookie::new(b"no_samesite=1");
    assert_eq!(
        pc2.same_site(),
        (
            CookieSameSite::Unspecified,
            CookieSameSiteString::Unspecified
        )
    );
}

#[test]
fn setters_input_validation() {
    let mut pc = ParsedCookie::new(b"name=foobar");
    assert!(pc.set_path(b"baz"));
    assert_eq!(pc.to_cookie_line(), b"name=foobar; path=baz");
    assert!(pc.set_path(b"  baz "));
    assert_eq!(pc.to_cookie_line(), b"name=foobar; path=baz");
    assert!(pc.set_path(b"     "));
    assert_eq!(pc.to_cookie_line(), b"name=foobar");
    assert!(pc.set_domain(b"  baz "));
    assert_eq!(pc.to_cookie_line(), b"name=foobar; domain=baz");

    // Invalid characters.
    assert!(!pc.set_path(b"  baz\n "));
    assert!(!pc.set_path(b"f;oo"));
    assert!(!pc.set_path(b"\r"));
    assert!(!pc.set_path(b"\x07"));
    assert!(!pc.set_path(b"\t"));
    assert!(!pc.set_same_site(b"\r"));
}

#[test]
fn to_cookie_line_special_tokens() {
    // Special tokens "secure" and "httponly" are treated as any other name when
    // they are in the first position.
    {
        let mut pc = ParsedCookie::new(b"");
        pc.set_name(b"secure");
        assert_eq!(pc.to_cookie_line(), b"secure=");
    }
    {
        let pc = ParsedCookie::new(b"secure");
        assert_eq!(pc.to_cookie_line(), b"=secure");
    }
    {
        let pc = ParsedCookie::new(b"secure=foo");
        assert_eq!(pc.to_cookie_line(), b"secure=foo");
    }
    {
        let pc = ParsedCookie::new(b"foo=secure");
        assert_eq!(pc.to_cookie_line(), b"foo=secure");
    }
    {
        let pc = ParsedCookie::new(b"httponly=foo");
        assert_eq!(pc.to_cookie_line(), b"httponly=foo");
    }
    {
        let mut pc = ParsedCookie::new(b"foo");
        pc.set_name(b"secure");
        assert_eq!(pc.to_cookie_line(), b"secure=foo");
    }
    {
        let mut pc = ParsedCookie::new(b"bar");
        pc.set_name(b"httponly");
        assert_eq!(pc.to_cookie_line(), b"httponly=bar");
    }
    {
        let pc = ParsedCookie::new(b"foo=bar; baz=bob");
        assert_eq!(pc.to_cookie_line(), b"foo=bar; baz=bob");
    }
    // Outside of the first position, the value associated with a special name
    // should not be printed.
    {
        let pc = ParsedCookie::new(b"name=foo; secure");
        assert_eq!(pc.to_cookie_line(), b"name=foo; secure");
    }
    {
        let pc = ParsedCookie::new(b"name=foo; secure=bar");
        assert_eq!(pc.to_cookie_line(), b"name=foo; secure");
    }
    {
        let pc = ParsedCookie::new(b"name=foo; httponly=baz");
        assert_eq!(pc.to_cookie_line(), b"name=foo; httponly");
    }
    {
        let pc = ParsedCookie::new(b"name=foo; bar=secure");
        assert_eq!(pc.to_cookie_line(), b"name=foo; bar=secure");
    }
    // Repeated instances of the special tokens are also fine.
    {
        let pc = ParsedCookie::new(b"name=foo; secure; secure=yesplease; secure; secure");
        assert!(pc.is_valid());
        assert!(pc.is_secure());
        assert!(!pc.is_http_only());
    }
    {
        let pc = ParsedCookie::new(b"partitioned=foo");
        assert_eq!(pc.name(), b"partitioned");
        assert_eq!(pc.value(), b"foo");
        assert!(!pc.is_partitioned());
    }
    {
        let pc = ParsedCookie::new(b"partitioned=");
        assert_eq!(pc.name(), b"partitioned");
        assert_eq!(pc.value(), b"");
        assert!(!pc.is_partitioned());
    }
    {
        let pc = ParsedCookie::new(b"=partitioned");
        assert_eq!(pc.name(), b"");
        assert_eq!(pc.value(), b"partitioned");
        assert!(!pc.is_partitioned());
    }
    {
        let pc = ParsedCookie::new(b"partitioned; partitioned; secure; httponly; httponly; secure");
        assert_eq!(pc.name(), b"");
        assert_eq!(pc.value(), b"partitioned");
        assert!(pc.is_partitioned());
    }
}

#[test]
fn same_site_values() {
    let cases: [(&[u8], bool, CookieSameSite); 6] = [
        (b"n=v; samesite=strict", true, CookieSameSite::Strict),
        (b"n=v; samesite=lax", true, CookieSameSite::Lax),
        (b"n=v; samesite=none", true, CookieSameSite::NoRestriction),
        (b"n=v; samesite=boo", true, CookieSameSite::Unspecified),
        (b"n=v; samesite", true, CookieSameSite::Unspecified),
        (b"n=v", true, CookieSameSite::Unspecified),
    ];
    for (cookie, valid, mode) in cases {
        let pc = ParsedCookie::new(cookie);
        assert_eq!(pc.is_valid(), valid);
        assert_eq!(pc.same_site().0, mode);
    }
}

#[test]
fn invalid_non_alphanumeric_chars() {
    let cases: [&[u8]; 15] = [
        b"name=\x05",
        b"name=foo\x1cbar",
        b"name=foobar\x11",
        b"name=\x02foobar",
        b"\x05=value",
        b"foo\x05bar=value",
        b"foobar\x05=value",
        b"\x05foobar=value",
        b"foo\x05bar=foo\x05bar",
        b"foo=ba,ba\x05z=boo",
        b"foo=ba,baz=bo\x05o",
        b"foo=ba,ba\x05z=bo\x05o",
        b"foo=ba,ba\x7Fz=bo",
        b"fo\x7Fo=ba,z=bo",
        b"foo=bar\x7F;z=bo",
    ];
    for (i, case) in cases.iter().enumerate() {
        let pc = ParsedCookie::new(case);
        assert!(!pc.is_valid(), "case {}", i + 1);
        assert_eq!(
            pc.status().exclusion_reason(),
            Some(ExclusionReason::DisallowedCharacter),
            "case {}",
            i + 1
        );
    }
}

#[test]
fn valid_non_alphanumeric_chars() {
    let pc1_literal = "name=العربية".as_bytes();
    let pc2_literal = "name=普通話".as_bytes();
    let pc3_literal = "name=ภาษาไทย".as_bytes();
    let pc4_literal = "name=עִבְרִית".as_bytes();
    let pc5_literal = "العربية=value".as_bytes();
    let pc6_literal = "普通話=value".as_bytes();
    let pc7_literal = "ภาษาไทย=value".as_bytes();
    let pc8_literal = "עִבְרִית=value".as_bytes();
    let pc9_literal = b"@foo=bar";

    let mut pc1 = ParsedCookie::new(pc1_literal);
    let mut pc2 = ParsedCookie::new(pc2_literal);
    let mut pc3 = ParsedCookie::new(pc3_literal);
    let mut pc4 = ParsedCookie::new(pc4_literal);
    let mut pc5 = ParsedCookie::new(pc5_literal);
    let mut pc6 = ParsedCookie::new(pc6_literal);
    let mut pc7 = ParsedCookie::new(pc7_literal);
    let mut pc8 = ParsedCookie::new(pc8_literal);
    let mut pc9 = ParsedCookie::new(pc9_literal);

    assert!(pc1.is_valid());
    assert_eq!(pc1.to_cookie_line(), pc1_literal);
    assert!(pc2.is_valid());
    assert_eq!(pc2.to_cookie_line(), pc2_literal);
    assert!(pc3.is_valid());
    assert_eq!(pc3.to_cookie_line(), pc3_literal);
    assert!(pc4.is_valid());
    assert_eq!(pc4.to_cookie_line(), pc4_literal);
    assert!(pc5.is_valid());
    assert_eq!(pc5.to_cookie_line(), pc5_literal);
    assert!(pc6.is_valid());
    assert_eq!(pc6.to_cookie_line(), pc6_literal);
    assert!(pc7.is_valid());
    assert_eq!(pc7.to_cookie_line(), pc7_literal);
    assert!(pc8.is_valid());
    assert_eq!(pc8.to_cookie_line(), pc8_literal);
    assert!(pc9.is_valid());
    assert_eq!(pc9.to_cookie_line(), pc9_literal);

    let v1 = pc1.value().to_vec();
    assert!(pc1.set_value(&v1));
    assert_eq!(pc1.to_cookie_line(), pc1_literal);
    assert!(pc1.is_valid());

    let v2 = pc2.value().to_vec();
    assert!(pc2.set_value(&v2));
    assert_eq!(pc2.to_cookie_line(), pc2_literal);
    assert!(pc2.is_valid());

    let v3 = pc3.value().to_vec();
    assert!(pc3.set_value(&v3));
    assert_eq!(pc3.to_cookie_line(), pc3_literal);
    assert!(pc3.is_valid());

    let v4 = pc4.value().to_vec();
    assert!(pc4.set_value(&v4));
    assert_eq!(pc4.to_cookie_line(), pc4_literal);
    assert!(pc4.is_valid());

    let n5 = pc5.name().to_vec();
    assert!(pc5.set_name(&n5));
    assert_eq!(pc5.to_cookie_line(), pc5_literal);
    assert!(pc5.is_valid());

    let n6 = pc6.name().to_vec();
    assert!(pc6.set_name(&n6));
    assert_eq!(pc6.to_cookie_line(), pc6_literal);
    assert!(pc6.is_valid());

    let n7 = pc7.name().to_vec();
    assert!(pc7.set_name(&n7));
    assert_eq!(pc7.to_cookie_line(), pc7_literal);
    assert!(pc7.is_valid());

    let n8 = pc8.name().to_vec();
    assert!(pc8.set_name(&n8));
    assert_eq!(pc8.to_cookie_line(), pc8_literal);
    assert!(pc8.is_valid());

    let n9 = pc9.name().to_vec();
    assert!(pc9.set_name(&n9));
    assert_eq!(pc9.to_cookie_line(), pc9_literal);
    assert!(pc9.is_valid());
}

#[test]
fn previously_truncating_char_in_cookie_line() {
    // Control characters may appear at the start, middle and end of a cookie
    // line: NUL, CR, LF, HT and ESC. (The C++ test lists these as \x0, \xD,
    // \xA, \x9 and \x1B.)
    let tests: [(u8, bool); 5] = [
        (0x00, true),
        (0x0D, true),
        (0x0A, true),
        (0x09, false),
        (0x1B, false),
    ];
    for (ctl, invalid_character) in tests {
        let ctl_string = [ctl];

        let ctl_at_start_cookie_string = cat(&[&ctl_string, b"foo=bar"]);
        let ctl_at_start_cookie = ParsedCookie::new(&ctl_at_start_cookie_string);
        // For the tab character, leading whitespace is valid and is removed, so
        // the cookie is valid. Other control characters make it invalid.
        assert_eq!(ctl_at_start_cookie.is_valid(), ctl == 0x09, "ctl {ctl:#x}");

        let ctl_at_middle_cookie_string = cat(&[b"foo=bar;", &ctl_string, b"secure"]);
        let ctl_at_middle_cookie = ParsedCookie::new(&ctl_at_middle_cookie_string);
        if invalid_character {
            assert!(!ctl_at_middle_cookie.is_valid(), "ctl {ctl:#x}");
        }

        let ctl_at_end_cookie_string = cat(&[b"foo=bar;", b"secure;", &ctl_string]);
        let ctl_at_end_cookie = ParsedCookie::new(&ctl_at_end_cookie_string);
        if invalid_character {
            assert!(!ctl_at_end_cookie.is_valid(), "ctl {ctl:#x}");
        }
    }

    // Test if there are multiple control characters that terminate.
    let ctls_cookie = ParsedCookie::new(b"foo=bar;\n\r");
    assert!(!ctls_cookie.is_valid());
}

#[test]
fn for_each_attribute() {
    let pc = ParsedCookie::new(b"a=b; secure; httponly; path=/foo; domain=bar.test");
    let mut attributes: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
    assert!(pc.for_each_attribute(|attribute, value| {
        attributes.push((attribute.to_vec(), value.to_vec()));
        true
    }));
    let expected: Vec<(Vec<u8>, Vec<u8>)> = vec![
        (b"secure".to_vec(), b"".to_vec()),
        (b"httponly".to_vec(), b"".to_vec()),
        (b"path".to_vec(), b"/foo".to_vec()),
        (b"domain".to_vec(), b"bar.test".to_vec()),
    ];
    assert_eq!(attributes, expected);

    attributes.clear();
    assert!(!pc.for_each_attribute(|attribute, value| {
        attributes.push((attribute.to_vec(), value.to_vec()));
        attribute != b"httponly"
    }));
    let expected: Vec<(Vec<u8>, Vec<u8>)> = vec![
        (b"secure".to_vec(), b"".to_vec()),
        (b"httponly".to_vec(), b"".to_vec()),
    ];
    assert_eq!(attributes, expected);
}
