// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

// Ports of TestCookieDateParsing, ParseCookieExpirationTimeBeyond2038 and
// ParseCookieExpirationTimeBefore1970 from net/cookies/cookie_util_unittest.cc.

use parsed_cookie::parse_cookie_expiration_time;

#[test]
fn test_cookie_date_parsing() {
    // (input, valid, expected Unix seconds)
    let tests: &[(&[u8], bool, i64)] = &[
        (b"Sat, 15-Apr-17 21:01:22 GMT", true, 1492290082),
        (b"Thu, 19-Apr-2007 16:00:00 GMT", true, 1176998400),
        (b"Wed, 25 Apr 2007 21:02:13 GMT", true, 1177534933),
        (b"Thu, 19/Apr\\2007 16:00:00 GMT", true, 1176998400),
        (b"Fri, 1 Jan 2010 01:01:50 GMT", true, 1262307710),
        (b"Wednesday, 1-Jan-2003 00:00:00 GMT", true, 1041379200),
        (b", 1-Jan-2003 00:00:00 GMT", true, 1041379200),
        (b" 1-Jan-2003 00:00:00 GMT", true, 1041379200),
        (b"1-Jan-2003 00:00:00 GMT", true, 1041379200),
        (b"Wed,18-Apr-07 22:50:12 GMT", true, 1176936612),
        (b"WillyWonka  , 18-Apr-07 22:50:12 GMT", true, 1176936612),
        (b"WillyWonka  , 18-Apr-07 22:50:12", true, 1176936612),
        (b"WillyWonka  ,  18-apr-07   22:50:12", true, 1176936612),
        (b"Mon, 18-Apr-1977 22:50:13 GMT", true, 230251813),
        (b"Mon, 18-Apr-77 22:50:13 GMT", true, 230251813),
        // If the cookie came in with the expiration quoted (which in terms of
        // the RFC you shouldn't do), we will get string quoted. Bug 1261605.
        (b"\"Sat, 15-Apr-17\\\"21:01:22\\\"GMT\"", true, 1492290082),
        // Test with full month names and partial names.
        (b"Partyday, 18- April-07 22:50:12", true, 1176936612),
        (b"Partyday, 18 - Apri-07 22:50:12", true, 1176936612),
        (b"Wednes, 1-Januar-2003 00:00:00 GMT", true, 1041379200),
        // Test that we always take GMT even with other time zones or bogus
        // values. The RFC says everything should be GMT, and in the worst case
        // we are 24 hours off because of zone issues.
        (b"Sat, 15-Apr-17 21:01:22", true, 1492290082),
        (b"Sat, 15-Apr-17 21:01:22 GMT-2", true, 1492290082),
        (b"Sat, 15-Apr-17 21:01:22 GMT BLAH", true, 1492290082),
        (b"Sat, 15-Apr-17 21:01:22 GMT-0400", true, 1492290082),
        (b"Sat, 15-Apr-17 21:01:22 GMT-0400 (EDT)", true, 1492290082),
        (b"Sat, 15-Apr-17 21:01:22 DST", true, 1492290082),
        (b"Sat, 15-Apr-17 21:01:22 -0400", true, 1492290082),
        (b"Sat, 15-Apr-17 21:01:22 (hello there)", true, 1492290082),
        // Test that if we encounter multiple : fields, that we take the first
        // that correctly parses.
        (b"Sat, 15-Apr-17 21:01:22 11:22:33", true, 1492290082),
        (b"Sat, 15-Apr-17 ::00 21:01:22", true, 1492290082),
        (b"Sat, 15-Apr-17 boink:z 21:01:22", true, 1492290082),
        // We take the first, which in this case is invalid.
        (b"Sat, 15-Apr-17 91:22:33 21:01:22", false, 0),
        // amazon.com formats their cookie expiration like this.
        (b"Thu Apr 18 22:50:12 2007 GMT", true, 1176936612),
        // Test that hh:mm:ss can occur anywhere.
        (b"22:50:12 Thu Apr 18 2007 GMT", true, 1176936612),
        (b"Thu 22:50:12 Apr 18 2007 GMT", true, 1176936612),
        (b"Thu Apr 22:50:12 18 2007 GMT", true, 1176936612),
        (b"Thu Apr 18 22:50:12 2007 GMT", true, 1176936612),
        (b"Thu Apr 18 2007 22:50:12 GMT", true, 1176936612),
        (b"Thu Apr 18 2007 GMT 22:50:12", true, 1176936612),
        // Test that the day and year can be anywhere if they are unambigious.
        (b"Sat, 15-Apr-17 21:01:22 GMT", true, 1492290082),
        (b"15-Sat, Apr-17 21:01:22 GMT", true, 1492290082),
        (b"15-Sat, Apr 21:01:22 GMT 17", true, 1492290082),
        (b"15-Sat, Apr 21:01:22 GMT 2017", true, 1492290082),
        (b"15 Apr 21:01:22 2017", true, 1492290082),
        (b"15 17 Apr 21:01:22", true, 1492290082),
        (b"Apr 15 17 21:01:22", true, 1492290082),
        (b"Apr 15 21:01:22 17", true, 1492290082),
        (b"2017 April 15 21:01:22", true, 1492290082),
        (b"15 April 2017 21:01:22", true, 1492290082),
        // Test two-digit abbreviated year numbers.
        (b"1-Jan-71 00:00:00 GMT", true, 31536000), // 1971
        (b"1-Jan-70 00:00:00 GMT", true, 0),        // 1970
        (b"1-Jan-69 00:00:00 GMT", true, 3124224000), // 2069
        (b"1-Jan-68 00:00:00 GMT", true, 3092601600), // 2068
        // Some invalid dates
        (b"98 April 17 21:01:22", false, 0),
        (b"Thu, 012-Aug-2008 20:49:07 GMT", false, 0),
        (b"Thu, 12-Aug-9999999999 20:49:07 GMT", false, 0),
        (b"Thu, 999999999999-Aug-2007 20:49:07 GMT", false, 0),
        (b"Thu, 12-Aug-2007 20:61:99999999999 GMT", false, 0),
        (b"IAintNoDateFool", false, 0),
        (b"1600 April 33 21:01:22", false, 0),
        (b"1970 April 33 21:01:22", false, 0),
        (b"Thu, 33-Aug-31841 20:49:07 GMT", false, 0),
    ];

    for (input, valid, epoch) in tests {
        let parsed = parse_cookie_expiration_time(input);
        let input_text = String::from_utf8_lossy(input);
        if *valid {
            assert_eq!(parsed, Some(*epoch), "{input_text}");
        } else {
            assert_eq!(parsed, None, "{input_text}");
        }
    }
}

// Dates beyond 2038 must still parse, with a value past 2038-01-19. This
// checks the bound from the C++ test, not an exact value.
#[test]
fn parse_cookie_expiration_time_beyond_2038() {
    let tests: [&[u8]; 6] = [
        b"Thu, 12-Aug-31841 20:49:07 GMT",
        b"2039 April 15 21:01:22",
        b"2039 April 15 21:01:22",
        b"2038 April 15 21:01:22",
        b"15 April 69 21:01:22",
        b"15 April 68, 21:01:22",
    ];
    // UnixEpoch + Days(365 * 68).
    let almost_jan_2038: i64 = 365 * 68 * 86_400;
    for test in tests {
        let parsed = parse_cookie_expiration_time(test);
        let text = String::from_utf8_lossy(test);
        match parsed {
            Some(seconds) => assert!(almost_jan_2038 < seconds, "{text}"),
            None => panic!("expected a value for {text}"),
        }
    }
}

// Dates around or before 1970 must parse and be at or before the Unix epoch.
#[test]
fn parse_cookie_expiration_time_before_1970() {
    let tests: [&[u8]; 8] = [
        // Times around the Unix epoch.
        b"1970 Jan 1 00:00:00",
        b"1969 March 3 21:01:22",
        // Two digit year abbreviations.
        b"1-Jan-70 00:00:00",
        b"Jan 1, 70 00:00:00",
        // Times around the Windows epoch.
        b"1601 Jan 1 00:00:00",
        b"1600 April 15 21:01:22",
        // Times around kExplodedMinYear on Mac.
        b"1902 Jan 1 00:00:00",
        b"1901 Jan 1 00:00:00",
    ];
    for test in tests {
        let text = String::from_utf8_lossy(test);
        match parse_cookie_expiration_time(test) {
            Some(seconds) => assert!(seconds <= 0, "{text}"),
            None => panic!("expected a value for {text}"),
        }
    }
}

// The Windows epoch date is returned exactly, as Unix seconds. The C++ code
// returns base::Time(1) for this date, which is one microsecond after
// 1601-01-01, so the whole-second value is the same.
#[test]
fn windows_epoch_date_is_exact() {
    assert_eq!(
        parse_cookie_expiration_time(b"1601 Jan 1 00:00:00"),
        Some(-11_644_473_600)
    );
}

// Second 60 is rejected, as are a day past the end of the month and a
// February 29 in a common year.
#[test]
fn non_canonical_dates_are_rejected() {
    assert_eq!(parse_cookie_expiration_time(b"1 Jan 2010 00:00:60"), None);
    assert_eq!(parse_cookie_expiration_time(b"31 Apr 2010 00:00:00"), None);
    assert_eq!(parse_cookie_expiration_time(b"29 Feb 2010 00:00:00"), None);
    assert_eq!(
        parse_cookie_expiration_time(b"29 Feb 2012 00:00:00"),
        Some(1_330_473_600)
    );
}
