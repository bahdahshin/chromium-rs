// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/filename_util_unittest.cc`, for POSIX: the test
//! `FilenameUtilTest.FileURLConversion`, with the same inputs and expected
//! values. The C++ `wchar_t` strings are the UTF-8 of the same characters, which
//! is how a POSIX `FilePath` holds them.
//!
//! The other five tests are not here, because each needs a function from a file
//! that is in no slice, or from `net/base/mime_util.cc`, which no crate has:
//! - `IsSafePortablePathComponent`, `IsSafePortableRelativePath` and
//!   `GenerateFileName` are defined in `net/base/filename_util_icu.cc`. The
//!   tests `IsSafePortablePathComponent`, `IsSafePortableRelativePath` and
//!   `GenerateFileName` run them.
//! - `GenerateSafeFileName` checks file names that come from `EnsureSafeExtension`,
//!   which is defined in `net/base/filename_util_internal.cc`. A stand-in for it
//!   would prove nothing.
//! - `GenerateFileName_Assumptions` calls `GetPreferredExtensionForMimeType`,
//!   which is defined in `net/base/mime_util.cc`.

use url_parse_s1::gurl;
use url_s2::gurl::GURL;

use crate::file_path::FilePath;
use crate::filename_util::{file_path_to_file_url, file_url_to_file_path};

/// Makes a path from text, for the POSIX cases.
fn path(text: &str) -> FilePath {
    FilePath::new(text.as_bytes().to_vec())
}

#[test]
fn file_url_conversion() {
    // a list of test file names and the corresponding URLs
    let round_trip_cases: &[(&str, &str)] = &[
        ("/foo/bar.txt", "file:///foo/bar.txt"),
        ("/foo/BAR.txt", "file:///foo/BAR.txt"),
        ("/C:/foo/bar.txt", "file:///C:/foo/bar.txt"),
        ("/foo/bar?.txt", "file:///foo/bar%3F.txt"),
        ("/foo/\u{7}\tbar\n ", "file:///foo/%07%09bar%0A%20"),
        // %5C ('\\') is not special on POSIX, and is therefore decoded as normal.
        ("/foo/..\\bar", "file:///foo/..%5Cbar"),
        (
            "/some computer/foo/bar.txt",
            "file:///some%20computer/foo/bar.txt",
        ),
        (
            "/Name;with%some symbols*#",
            "file:///Name%3Bwith%25some%20symbols*%23",
        ),
        (
            "/latin1/caf\u{00E9}\u{00DD}.txt",
            "file:///latin1/caf%C3%A9%C3%9D.txt",
        ),
        (
            "/otherlatin/caf\u{0119}.txt",
            "file:///otherlatin/caf%C4%99.txt",
        ),
        (
            "/greek/\u{03B1}\u{03B2}\u{03B3}.txt",
            "file:///greek/%CE%B1%CE%B2%CE%B3.txt",
        ),
        (
            "/Chinese/\u{6240}\u{6709}\u{4e2d}\u{6587}\u{7f51}\u{9875}.doc",
            "file:///Chinese/%E6%89%80%E6%9C%89%E4%B8%AD%E6%96%87%E7%BD%91%E9%A1%B5.doc",
        ),
        (
            "/plane1/\u{1D400}\u{1D401}.txt", // Math alphabet "AB"
            "file:///plane1/%F0%9D%90%80%F0%9D%90%81.txt",
        ),
        // Other percent-encoded characters that are left alone when displaying a
        // URL are decoded in a file path (https://crbug.com/585422).
        ("/foo/\u{1F512}.txt", "file:///foo/%F0%9F%94%92.txt"), // Blocked.
        ("/foo/\u{2001}.txt", "file:///foo/%E2%80%81.txt"),     // Blocked.
    ];

    // First, we'll test that we can round-trip all of the above cases of URLs
    let mut output = FilePath::default();
    for (file, url) in round_trip_cases {
        // convert to the file URL
        let file_url: GURL = file_path_to_file_url(&path(file));
        assert_eq!(file_url.spec(), url.as_bytes());

        // Back to the filename.
        assert!(file_url_to_file_path(&file_url, &mut output));
        assert_eq!(output.value(), file.as_bytes());
    }

    // Test that various file: URLs get decoded into the correct file type
    let url_cases: &[(Option<&str>, &str)] = &[
        (None, "http://foo/bar.txt"),
        (None, "http://localhost/foo/bar.txt"),
        (None, "https://localhost/foo/bar.txt"),
        (Some("/c:/foo/bar.txt"), "file:/c:/foo/bar.txt"),
        (Some("/c:/foo/bar.txt"), "file:///c:/foo/bar.txt"),
        (Some("/foo/bar.txt"), "file:/foo/bar.txt"),
        (Some("/c:/foo/bar.txt"), r"file:\\\c:/foo/bar.txt"),
        (Some("/foo/bar.txt"), "file:foo/bar.txt"),
        (Some("/foo/bar.txt"), "file:///foo/bar.txt"),
        (Some("/foo/bar.txt"), "file:////foo/bar.txt"),
        (Some("/foo/bar.txt"), "file:////foo//bar.txt"),
        (Some("/foo/bar.txt"), "file:////foo///bar.txt"),
        (Some("/foo/bar.txt"), "file:////foo////bar.txt"),
        (Some("/c:/foo/bar.txt"), r"file:\\\c:/foo/bar.txt"),
        (Some("/c:/foo/bar.txt"), "file:c:/foo/bar.txt"),
        // %2F ('/') should fail, because it can't be represented in a POSIX
        // filename (and should not be considered a path separator).
        (None, "file:///foo%2f../bar"),
        // %00 should fail, because it represents a null byte in a filename.
        (None, "file:///foo/%00bar.txt"),
        // Other percent-encoded characters that are left alone when displaying a
        // URL are decoded in a file path (https://crbug.com/585422).
        (Some("/foo/\n.txt"), "file:///foo/%0A.txt"), // Control char.
        (Some("/foo/a=$b.txt"), "file:///foo/a%3D%24b.txt"), // Reserved.
        // Make sure that '+' isn't converted into ' '.
        (
            Some("/foo/romeo+juliet.txt"),
            "file:///foo/romeo+juliet.txt",
        ),
        // Backslashes in a file URL are normalized as forward slashes.
        (Some("/bar.txt"), "file://\\bar.txt"),
        (Some("/c|/foo/bar.txt"), "file:c|/foo\\bar.txt"),
        (Some("/foo/bar.txt"), "file:////foo\\bar.txt"),
        // Accept obviously-local file URLs.
        (Some("/foo/bar.txt"), "file:///foo/bar.txt"),
        (Some("/foo/bar.txt"), "file://localhost/foo/bar.txt"),
        (Some("/foo/bar.txt"), "file://127.0.0.1/foo/bar.txt"),
        (Some("/foo/bar.txt"), "file://[::1]/foo/bar.txt"),
        // Reject non-local file URLs.
        (None, "file://foo/bar.txt"),
        (None, "file://example.com/bar.txt"),
        (None, "file://192.168.1.1/foo/bar.txt"),
        (
            None,
            "file://[2001:0db8:85a3:0000:0000:8a2e:0370:7334]/foo/bar.txt",
        ),
    ];
    for (file, url) in url_cases {
        let url = gurl(url);
        assert_eq!(file.is_some(), file_url_to_file_path(&url, &mut output));
        match file {
            Some(file) => assert_eq!(output.value(), file.as_bytes()),
            None => assert!(output.is_empty()),
        }
    }

    // Invalid UTF-8 bytes in input. The bytes are not converted, and they are
    // kept when converting back to a URL.
    let invalid_utf8 = GURL::from_bytes(
        &url_parse_s1::Url::default(),
        b"file:///d:/Blah/\x85\x99.doc",
    );
    assert!(file_url_to_file_path(&invalid_utf8, &mut output));
    let expected_output: &[u8] = b"/d:/Blah/\x85\x99.doc";
    assert_eq!(output.value(), expected_output);
    assert_eq!(
        file_path_to_file_url(&output).spec(),
        b"file:///d:/Blah/%85%99.doc".as_slice()
    );

    // Invalid UTF-8 percent-encoded bytes in input.
    let invalid_utf8 = gurl("file:///d:/Blah/%85%99.doc");
    assert!(file_url_to_file_path(&invalid_utf8, &mut output));
    assert_eq!(output.value(), expected_output);
    assert_eq!(
        file_path_to_file_url(&output).spec(),
        b"file:///d:/Blah/%85%99.doc".as_slice()
    );

    // Test that if a file URL is malformed, we get a failure
    assert!(!file_url_to_file_path(&gurl("filefoobar"), &mut output));
}
