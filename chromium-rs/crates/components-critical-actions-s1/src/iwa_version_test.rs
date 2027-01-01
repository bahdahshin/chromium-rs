// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webapps/isolated_web_apps/types/iwa_version_unittest.cc`.

use std::cmp::Ordering;

use crate::iwa_version::{IwaVersion, IwaVersionParseError};

/// The components of `version`, as `version().components()`.
fn components_of(version: &IwaVersion) -> Vec<u32> {
    version.version().components().to_vec()
}

#[test]
fn parse_valid_version_strings() {
    let cases: &[(&str, &[u32])] = &[
        ("1", &[1]),
        ("0", &[0]),
        ("1.2", &[1, 2]),
        ("1.2.3", &[1, 2, 3]),
        ("1.2.3.4", &[1, 2, 3, 4]),
        ("0.0.0", &[0, 0, 0]),
        ("10.20.30", &[10, 20, 30]),
        ("4294967295", &[4_294_967_295]),
        (
            "4294967295.4294967294.4294967293",
            &[4_294_967_295, 4_294_967_294, 4_294_967_293],
        ),
        ("1.2.0.3", &[1, 2, 0, 3]),
    ];
    for (text, expected) in cases {
        let result = IwaVersion::create_from_string(text)
            .unwrap_or_else(|error| panic!("{text:?} failed with {error:?}"));
        assert_eq!(components_of(&result), *expected, "{text:?}");
        assert!(result.version().is_valid(), "{text:?}");
    }
}

#[test]
fn parse_invalid_version_strings() {
    use IwaVersionParseError::*;
    let cases: &[(&str, IwaVersionParseError)] = &[
        ("", NoComponents),
        ("  ", NonDigit),
        ("1.2.3.4.5", TooManyComponents),
        // This is bigger than what uint32_t can handle.
        ("4294967296", CannotConvertToNumber),
        ("999994294967295.2.3", CannotConvertToNumber),
        ("1.-2.3", NonDigit),
        ("1..2.3", EmptyComponent),
        (".1", EmptyComponent),
        ("1.", EmptyComponent),
        ("1.--2.3", NonDigit),
        ("1.+2.3", NonDigit),
        ("a.2.3", NonDigit),
        ("1.a.3", NonDigit),
        ("1.2.a", NonDigit),
        ("1.2.3-a", NonDigit),
        ("1.2.3+a", NonDigit),
        ("1.2.3-a+a", NonDigit),
        ("01.2.3", LeadingZero),
        ("1.02.3", LeadingZero),
        ("1.2.03", LeadingZero),
    ];
    for (text, expected) in cases {
        assert_eq!(
            IwaVersion::create_from_string(text).err(),
            Some(*expected),
            "{text:?}"
        );
    }
}

#[test]
fn create_from_valid_components() {
    let cases: &[(&[u32], &[u32])] = &[
        (&[1], &[1]),
        (&[0], &[0]),
        (&[1, 2], &[1, 2]),
        (&[1, 2, 3], &[1, 2, 3]),
        (&[1, 2, 3, 4], &[1, 2, 3, 4]),
        (&[0, 0, 0], &[0, 0, 0]),
        (&[10, 20, 30], &[10, 20, 30]),
        (&[4_294_967_295], &[4_294_967_295]),
    ];
    for (input, expected) in cases {
        let result = IwaVersion::create_from_components(input.to_vec())
            .unwrap_or_else(|error| panic!("{input:?} failed with {error:?}"));
        assert_eq!(components_of(&result), *expected, "{input:?}");
        assert!(result.version().is_valid(), "{input:?}");
    }
}

#[test]
fn create_from_invalid_components() {
    assert_eq!(
        IwaVersion::create_from_components(Vec::new()).err(),
        Some(IwaVersionParseError::NoComponents)
    );
    assert_eq!(
        IwaVersion::create_from_components(vec![1, 2, 3, 4, 5]).err(),
        Some(IwaVersionParseError::TooManyComponents)
    );
}

#[test]
fn get_error_string_describes_each_error() {
    let cases: &[(IwaVersionParseError, &str)] = &[
        (
            IwaVersionParseError::NoComponents,
            "must consist of at least one number",
        ),
        (
            IwaVersionParseError::EmptyComponent,
            "component may not be empty",
        ),
        (
            IwaVersionParseError::NonDigit,
            "component may only contain digits",
        ),
        (
            IwaVersionParseError::LeadingZero,
            "component may not have leading zeros",
        ),
        (
            IwaVersionParseError::TooManyComponents,
            "may not contain more than",
        ),
        (
            IwaVersionParseError::CannotConvertToNumber,
            "could not be converted into a number",
        ),
    ];
    for (error, expected) in cases {
        assert!(
            IwaVersion::get_error_string(*error).contains(expected),
            "{error:?}"
        );
    }
}

#[test]
fn comparisons_handle_trailing_zeros() {
    let version_1_2 = IwaVersion::create_from_string("1.2").unwrap_or_else(|_| unreachable_test());
    let version_1_2_0 =
        IwaVersion::create_from_string("1.2.0").unwrap_or_else(|_| unreachable_test());
    let version_1_3 = IwaVersion::create_from_string("1.3").unwrap_or_else(|_| unreachable_test());

    assert_eq!(version_1_2, version_1_2_0);
    assert!(version_1_2 == version_1_2_0);
    assert_eq!(version_1_2.cmp(&version_1_2_0), Ordering::Equal);
    assert!(!(version_1_2 < version_1_2_0));
    assert!(!(version_1_2 > version_1_2_0));
    assert_ne!(version_1_2, version_1_3);
    assert!(version_1_2 < version_1_3);
    assert_eq!(version_1_2.cmp(&version_1_3), Ordering::Less);
    assert_eq!(version_1_3.cmp(&version_1_2), Ordering::Greater);
}

/// Stops a test whose input is known to be valid.
fn unreachable_test() -> ! {
    panic!("the version of a test is valid")
}
