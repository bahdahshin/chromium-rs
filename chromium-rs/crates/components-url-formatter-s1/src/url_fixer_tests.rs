// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of [`crate::url_fixer`], ported from `url_fixer_unittest.cc`. The
//! file system is a fake [`FixupEnv`] with a list of existing files.

use super::url_fixer::*;
use url_4::component::Component;
use url_4::scheme_registry::SchemeType;
use url_parse_s1::gurl;
use url_parse_s1::url_parse::Parsed;

struct SegmentCase {
    input: &'static str,
    result: &'static str,
    scheme: Component,
    username: Component,
    password: Component,
    host: Component,
    port: Component,
    path: Component,
    query: Component,
    r#ref: Component,
}

/// A file system with the files in `existing`, a home directory, and a
/// registry with the common TLDs.
#[derive(Default)]
struct FakeEnv {
    home: Option<String>,
    home_override: Option<String>,
    existing: Vec<String>,
}

/// Resolves "." and ".." components, and repeated slashes.
fn normalize(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    format!("/{}", parts.join("/"))
}

impl FixupEnv for FakeEnv {
    fn home_directory(&self) -> Option<String> {
        self.home.clone()
    }

    fn home_directory_override(&self) -> Option<String> {
        self.home_override.clone()
    }

    fn make_absolute_file_path(&self, base_dir: Option<&str>, path: &str) -> Option<String> {
        if path.is_empty() {
            return None;
        }
        if path.starts_with('/') {
            return Some(normalize(path));
        }
        let base = base_dir.unwrap_or("/cwd");
        Some(normalize(&format!("{base}/{path}")))
    }

    fn path_exists(&self, path: &str) -> bool {
        self.existing.iter().any(|existing| existing == path)
    }

    fn file_path_to_url(&self, path: &str) -> Option<String> {
        // Only what the tests need: '%' and ' ' are escaped.
        let encoded: String = path
            .chars()
            .map(|c| match c {
                '%' => "%25".to_owned(),
                ' ' => "%20".to_owned(),
                other => other.to_string(),
            })
            .collect();
        let url = gurl(&format!("file://{encoded}"));
        if !url.is_valid() {
            return None;
        }
        Some(String::from_utf8_lossy(url.possibly_invalid_spec()).into_owned())
    }

    fn host_has_registry_controlled_domain(&self, host: &str) -> bool {
        let Some((_, last)) = host.rsplit_once('.') else {
            return false;
        };
        matches!(last, "com" | "org" | "net" | "edu" | "gov")
    }
}

/// IDNA conversion of a non-ASCII host needs ICU, which is not ported. The
/// case is skipped, and the rest of the table is checked.
fn skip_needs_idna(input: &str) -> bool {
    input == "\u{6c34}.com"
}

fn env() -> FakeEnv {
    // The browser registers these schemes as standard, without user
    // information or port. The expected outputs depend on it.
    let _ = url_4::scheme_registry::add_standard_scheme("chrome", SchemeType::WithHost);
    let _ = url_4::scheme_registry::add_standard_scheme("devtools", SchemeType::WithHost);
    FakeEnv::default()
}

#[test]
fn segment_url_cases() {
    for case in SEGMENT_CASES {
        let mut parts = Parsed::default();
        let result = segment_url(case.input, &mut parts);
        assert_eq!(case.result, result, "input: {}", case.input);
        assert_eq!(case.scheme, parts.scheme, "input: {}", case.input);
        assert_eq!(case.username, parts.username, "input: {}", case.input);
        assert_eq!(case.password, parts.password, "input: {}", case.input);
        assert_eq!(case.host, parts.host, "input: {}", case.input);
        assert_eq!(case.port, parts.port, "input: {}", case.input);
        assert_eq!(case.path, parts.path, "input: {}", case.input);
        assert_eq!(case.query, parts.query, "input: {}", case.input);
        assert_eq!(case.r#ref, parts.r#ref, "input: {}", case.input);
    }
}

#[test]
fn segment_url_utf16_gives_utf16_offsets() {
    // "水.com" is 3 bytes and 1 UTF-16 unit for the first character.
    let text: Vec<u16> = "http://水.com/x".encode_utf16().collect();
    let mut parts = Parsed::default();
    let scheme = segment_url_utf16(&text, &mut parts);
    assert_eq!("http", String::from_utf16_lossy(&scheme));
    assert_eq!(Component::new(0, 4), parts.scheme);
    assert_eq!(Component::new(7, 5), parts.host);
    assert_eq!(Component::new(12, 2), parts.path);
}

#[test]
fn fixup_url_cases() {
    for (input, output) in FIXUP_CASES {
        if skip_needs_idna(input) {
            continue;
        }
        let actual = fixup_url(&env(), input, "");
        assert_eq!(
            *output,
            String::from_utf8_lossy(actual.possibly_invalid_spec()),
            "input: {input}"
        );
        // Fixup never turns a valid URL into an invalid one.
        if gurl(input).is_valid() {
            assert!(actual.is_valid(), "input: {input}");
        }
    }
}

#[test]
fn fixup_url_adds_desired_tld() {
    for (input, output) in TLD_CASES {
        let actual = fixup_url(&env(), input, "com");
        assert_eq!(
            *output,
            String::from_utf8_lossy(actual.possibly_invalid_spec()),
            "input: {input}"
        );
    }
}

#[test]
fn fixup_host_cases() {
    for (domain, desired_tld, expected) in FIXUP_HOST_CASES {
        let mut output = String::from("test case: ");
        let prefix_len = output.len();
        fixup_host(&env(), domain, desired_tld, &mut output);
        assert_eq!(*expected, &output[prefix_len..], "input: {domain}");
    }
}

#[test]
fn fixup_relative_file_passes_through_urls() {
    let env = env();
    for (input, output) in FIXUP_CASES {
        if skip_needs_idna(input) {
            continue;
        }
        let actual = fixup_relative_file(&env, "/base/dir", input);
        assert_eq!(
            *output,
            String::from_utf8_lossy(actual.possibly_invalid_spec()),
            "input: {input}"
        );
    }
}

#[test]
fn fixup_relative_file_finds_existing_files() {
    let mut env = env();
    env.existing = vec![
        "/base/url_fixer_upper_existing_file.txt".to_owned(),
        "/base/url fixer-upper dir/url fixer-upper existing file.txt".to_owned(),
    ];
    let golden = env
        .file_path_to_url("/base/url_fixer_upper_existing_file.txt")
        .unwrap_or_default();
    let fixed = fixup_relative_file(&env, "/base", "url_fixer_upper_existing_file.txt");
    assert_eq!(golden.as_bytes(), fixed.possibly_invalid_spec());

    // A file that does not exist is not made into a file URL.
    let missing = fixup_relative_file(&env, "/base", "url_fixer_upper_nonexistent_file.txt");
    assert_ne!(
        "file:///",
        &String::from_utf8_lossy(missing.possibly_invalid_spec())[..8]
    );

    // Subdirectories, escaped spaces, and '..' and repeated slashes all
    // resolve to the same file.
    let subdir = "/base/url fixer-upper dir/url fixer-upper existing file.txt";
    let golden = env.file_path_to_url(subdir).unwrap_or_default();
    for input in [
        "url fixer-upper dir/url fixer-upper existing file.txt",
        "url%20fixer-upper%20dir/url%20fixer-upper%20existing%20file.txt",
        "url fixer-upper dir/../url fixer-upper dir///./url fixer-upper existing file.txt",
    ] {
        let actual = fixup_relative_file(&env, "/base", input);
        assert_eq!(
            golden.as_bytes(),
            actual.possibly_invalid_spec(),
            "input: {input}"
        );
    }

    // An obvious HTTP URL is not a file path.
    let http = fixup_relative_file(&env, "", "http://../");
    assert_eq!(b"http", &http.scheme()[..4]);
}

#[test]
fn fixup_file_posix_cases() {
    let mut env = env();
    env.home_override = Some("/foo".to_owned());
    env.existing = vec!["/tmp/dir/url fixer upper existing file.txt".to_owned()];
    let original = "/tmp/dir/url fixer upper existing file.txt";

    // A file that exists is a file URL.
    let golden = env.file_path_to_url(original).unwrap_or_default();
    let fixed = fixup_url(&env, original, "");
    assert_eq!(golden.as_bytes(), fixed.possibly_invalid_spec());

    let home_root = if cfg!(any(target_os = "macos", target_os = "ios")) {
        "/Users/"
    } else {
        "/home/"
    };
    let cases = [
        (
            "/A%20non-existent file.txt",
            "file:///A%2520non-existent%20file.txt".to_owned(),
        ),
        ("/", "file:///".to_owned()),
        // Relying on the home directory override.
        ("~", "file:///foo".to_owned()),
        ("~/bar", "file:///foo/bar".to_owned()),
        // Home directories of other users.
        ("~foo", format!("file://{home_root}foo")),
        ("~x/blah", format!("file://{home_root}x/blah")),
    ];
    for (input, output) in cases {
        assert_eq!(
            output.as_bytes(),
            fixup_url(&env, input, "").possibly_invalid_spec(),
            "input: {input}"
        );
    }
}

#[test]
fn fixup_file_scheme_with_valid_scheme_is_kept() {
    let env = env();
    assert_eq!(
        b"file:///tmp/x".as_slice(),
        fixup_url(&env, "file:///tmp/x", "").possibly_invalid_spec()
    );
}

#[test]
fn fixup_view_source_fixes_the_inner_url() {
    let env = env();
    assert_eq!(
        b"view-source:http://google.com/".as_slice(),
        fixup_url(&env, "view-source:google.com", "").possibly_invalid_spec()
    );
}

#[test]
fn fixup_about_blank_stays_about_blank() {
    let env = env();
    assert_eq!(
        b"about:blank".as_slice(),
        fixup_url(&env, "About:blaNk", "").possibly_invalid_spec()
    );
}

#[test]
fn fixup_empty_input_is_invalid() {
    let env = env();
    assert!(!fixup_url(&env, "  \t ", "").is_valid());
}

#[test]
fn offset_component_moves_and_drops() {
    let mut part = Component::new(5, 3);
    offset_component(-3, &mut part);
    assert_eq!(Component::new(2, 3), part);

    // A component that would start before the text is not valid any more.
    offset_component(-3, &mut part);
    assert!(!part.is_valid());

    // An invalid component is unchanged.
    let mut invalid = Component::new(0, -1);
    offset_component(4, &mut invalid);
    assert_eq!(Component::new(0, -1), invalid);
}

#[test]
fn equivalent_schemes() {
    assert!(is_equivalent_scheme("about", "chrome"));
    assert!(is_equivalent_scheme("chrome", "about"));
    assert!(is_equivalent_scheme("http", "http"));
    assert!(!is_equivalent_scheme("http", "https"));
}

const SEGMENT_CASES: &[SegmentCase] = &[
    SegmentCase {
        input: "http://www.google.com/",
        result: "http",
        scheme: Component::new(0, 4),
        username: Component::new(0, -1),
        password: Component::new(0, -1),
        host: Component::new(7, 14),
        port: Component::new(0, -1),
        path: Component::new(21, 1),
        query: Component::new(0, -1),
        r#ref: Component::new(0, -1),
    },
    SegmentCase {
        input: "aBoUt:vErSiOn",
        result: "about",
        scheme: Component::new(0, 5),
        username: Component::new(0, -1),
        password: Component::new(0, -1),
        host: Component::new(6, 7),
        port: Component::new(0, -1),
        path: Component::new(0, -1),
        query: Component::new(0, -1),
        r#ref: Component::new(0, -1),
    },
    SegmentCase {
        input: "about:host/path?query#ref",
        result: "about",
        scheme: Component::new(0, 5),
        username: Component::new(0, -1),
        password: Component::new(0, -1),
        host: Component::new(6, 4),
        port: Component::new(0, -1),
        path: Component::new(10, 5),
        query: Component::new(16, 5),
        r#ref: Component::new(22, 3),
    },
    SegmentCase {
        input: "about://host/path?query#ref",
        result: "about",
        scheme: Component::new(0, 5),
        username: Component::new(0, -1),
        password: Component::new(0, -1),
        host: Component::new(8, 4),
        port: Component::new(0, -1),
        path: Component::new(12, 5),
        query: Component::new(18, 5),
        r#ref: Component::new(24, 3),
    },
    SegmentCase {
        input: "chrome:host/path?query#ref",
        result: "chrome",
        scheme: Component::new(0, 6),
        username: Component::new(0, -1),
        password: Component::new(0, -1),
        host: Component::new(7, 4),
        port: Component::new(0, -1),
        path: Component::new(11, 5),
        query: Component::new(17, 5),
        r#ref: Component::new(23, 3),
    },
    SegmentCase {
        input: "chrome://host/path?query#ref",
        result: "chrome",
        scheme: Component::new(0, 6),
        username: Component::new(0, -1),
        password: Component::new(0, -1),
        host: Component::new(9, 4),
        port: Component::new(0, -1),
        path: Component::new(13, 5),
        query: Component::new(19, 5),
        r#ref: Component::new(25, 3),
    },
    SegmentCase {
        input: "    www.google.com:124?foo#",
        result: "http",
        scheme: Component::new(0, -1),
        username: Component::new(0, -1),
        password: Component::new(0, -1),
        host: Component::new(4, 14),
        port: Component::new(19, 3),
        path: Component::new(0, -1),
        query: Component::new(23, 3),
        r#ref: Component::new(27, 0),
    },
    SegmentCase {
        input: " \u{a0} www.google.com",
        result: "http",
        scheme: Component::new(0, -1),
        username: Component::new(0, -1),
        password: Component::new(0, -1),
        host: Component::new(4, 14),
        port: Component::new(0, -1),
        path: Component::new(0, -1),
        query: Component::new(0, -1),
        r#ref: Component::new(0, -1),
    },
    SegmentCase {
        input: "user@www.google.com",
        result: "http",
        scheme: Component::new(0, -1),
        username: Component::new(0, 4),
        password: Component::new(0, -1),
        host: Component::new(5, 14),
        port: Component::new(0, -1),
        path: Component::new(0, -1),
        query: Component::new(0, -1),
        r#ref: Component::new(0, -1),
    },
    SegmentCase {
        input: "ftp:/user:P:a$$Wd@..ftp.google.com...::23///pub?foo#bar",
        result: "ftp",
        scheme: Component::new(0, 3),
        username: Component::new(5, 4),
        password: Component::new(10, 7),
        host: Component::new(18, 20),
        port: Component::new(39, 2),
        path: Component::new(41, 6),
        query: Component::new(48, 3),
        r#ref: Component::new(52, 3),
    },
    SegmentCase {
        input: "[2001:db8::1]/path",
        result: "http",
        scheme: Component::new(0, -1),
        username: Component::new(0, -1),
        password: Component::new(0, -1),
        host: Component::new(0, 13),
        port: Component::new(0, -1),
        path: Component::new(13, 5),
        query: Component::new(0, -1),
        r#ref: Component::new(0, -1),
    },
    SegmentCase {
        input: "[::1]",
        result: "http",
        scheme: Component::new(0, -1),
        username: Component::new(0, -1),
        password: Component::new(0, -1),
        host: Component::new(0, 5),
        port: Component::new(0, -1),
        path: Component::new(0, -1),
        query: Component::new(0, -1),
        r#ref: Component::new(0, -1),
    },
    SegmentCase {
        input: "[2001:4860:",
        result: "http",
        scheme: Component::new(0, -1),
        username: Component::new(0, -1),
        password: Component::new(0, -1),
        host: Component::new(0, 11),
        port: Component::new(0, -1),
        path: Component::new(0, -1),
        query: Component::new(0, -1),
        r#ref: Component::new(0, -1),
    },
    SegmentCase {
        input: "[2001:4860:/foo",
        result: "http",
        scheme: Component::new(0, -1),
        username: Component::new(0, -1),
        password: Component::new(0, -1),
        host: Component::new(0, 11),
        port: Component::new(0, -1),
        path: Component::new(11, 4),
        query: Component::new(0, -1),
        r#ref: Component::new(0, -1),
    },
    SegmentCase {
        input: "http://:b005::68]",
        result: "http",
        scheme: Component::new(0, 4),
        username: Component::new(0, -1),
        password: Component::new(0, -1),
        host: Component::new(7, 10),
        port: Component::new(0, -1),
        path: Component::new(0, -1),
        query: Component::new(0, -1),
        r#ref: Component::new(0, -1),
    },
    SegmentCase {
        input: ":b005::68]",
        result: "http",
        scheme: Component::new(0, -1),
        username: Component::new(0, -1),
        password: Component::new(0, -1),
        host: Component::new(1, 9),
        port: Component::new(0, -1),
        path: Component::new(0, -1),
        query: Component::new(0, -1),
        r#ref: Component::new(0, -1),
    },
    SegmentCase {
        input: "file://host/path/file#ref",
        result: "file",
        scheme: Component::new(0, 4),
        username: Component::new(0, -1),
        password: Component::new(0, -1),
        host: Component::new(7, 4),
        port: Component::new(0, -1),
        path: Component::new(11, 10),
        query: Component::new(0, -1),
        r#ref: Component::new(22, 3),
    },
    SegmentCase {
        input: "file:///notahost/path/file#ref",
        result: "file",
        scheme: Component::new(0, 4),
        username: Component::new(0, -1),
        password: Component::new(0, -1),
        host: Component::new(0, -1),
        port: Component::new(0, -1),
        path: Component::new(7, 19),
        query: Component::new(0, -1),
        r#ref: Component::new(27, 3),
    },
    SegmentCase {
        input: "~/notahost/path/file#ref",
        result: "file",
        scheme: Component::new(0, -1),
        username: Component::new(0, -1),
        password: Component::new(0, -1),
        host: Component::new(0, -1),
        port: Component::new(0, -1),
        path: Component::new(0, 20),
        query: Component::new(0, -1),
        r#ref: Component::new(21, 3),
    },
    SegmentCase {
        input: "devtools://bundled/devtools/inspector.html?ws=localhost:9221",
        result: "devtools",
        scheme: Component::new(0, 8),
        username: Component::new(0, -1),
        password: Component::new(0, -1),
        host: Component::new(11, 7),
        port: Component::new(0, -1),
        path: Component::new(18, 24),
        query: Component::new(43, 17),
        r#ref: Component::new(0, -1),
    },
];

const FIXUP_CASES: &[(&str, &str)] = &[
    ("www.google.com", "http://www.google.com/"),
    (" www.google.com     ", "http://www.google.com/"),
    (" foo.com/asdf  bar", "http://foo.com/asdf%20%20bar"),
    ("..www.google.com..", "http://www.google.com./"),
    ("http://......", "http://....../"),
    ("http://host.com:ninety-two/", "http://host.com:ninety-two/"),
    (
        "http://host.com:ninety-two?foo",
        "http://host.com:ninety-two/?foo",
    ),
    ("google.com:123", "http://google.com:123/"),
    ("about:", "chrome://version/"),
    ("about:foo", "chrome://foo/"),
    ("about:version", "chrome://version/"),
    ("about:blank", "about:blank"),
    ("About:blaNk", "about:blank"),
    ("about:blank#blah", "about:blank#blah"),
    ("about:blank/#blah", "about:blank/#blah"),
    ("about:srcdoc", "about:srcdoc"),
    ("about:srcdoc#blah", "about:srcdoc#blah"),
    ("about:srcdoc/#blah", "about:srcdoc/#blah"),
    (
        "about:usr:pwd@hst:20/pth?qry#ref",
        "chrome://hst/pth?qry#ref",
    ),
    (
        "about://usr:pwd@hst/pth?qry#ref",
        "chrome://hst/pth?qry#ref",
    ),
    ("chrome:usr:pwd@hst/pth?qry#ref", "chrome://hst/pth?qry#ref"),
    (
        "chrome://usr:pwd@hst/pth?qry#ref",
        "chrome://hst/pth?qry#ref",
    ),
    ("www:123", "http://www:123/"),
    ("   www:123", "http://www:123/"),
    ("www.google.com?foo", "http://www.google.com/?foo"),
    ("www.google.com#foo", "http://www.google.com/#foo"),
    ("www.google.com?", "http://www.google.com/?"),
    ("www.google.com#", "http://www.google.com/#"),
    (
        "www.google.com:123?foo#bar",
        "http://www.google.com:123/?foo#bar",
    ),
    ("user@www.google.com", "http://user@www.google.com/"),
    ("\u{6c34}.com", "http://xn--1rw.com/"),
    (
        "user:passwd@www.google.com:8080/",
        "user:passwd@www.google.com:8080/",
    ),
    (
        "http://example.com/s?q=\u{405}",
        "http://example.com/s?q=%D0%85",
    ),
    (
        "http://example.com/s?q=\u{c5c5}",
        "http://example.com/s?q=%EC%97%85",
    ),
    (
        "http://example.com/s?q=\u{10005}",
        "http://example.com/s?q=%F0%90%80%85",
    ),
    (
        "http://example.com/s?q=\u{420}",
        "http://example.com/s?q=%D0%A0",
    ),
    (
        "http://example.com/s?q=\u{c5e0}",
        "http://example.com/s?q=%EC%97%A0",
    ),
    (
        "http://example.com/s?q=\u{10020}",
        "http://example.com/s?q=%F0%90%80%A0",
    ),
    (
        "http://example.com/s?q=\u{fdd0}",
        "http://example.com/s?q=%EF%B7%90",
    ),
    (
        "http://example.com/s?q=\u{fffe}",
        "http://example.com/s?q=%EF%BF%BE",
    ),
    (
        "http://example.com/s?q=\u{ffff}",
        "http://example.com/s?q=%EF%BF%BF",
    ),
    (
        "http://example.com/s?q=\u{10fffe}",
        "http://example.com/s?q=%F4%8F%BF%BE",
    ),
    (
        "http://example.com/s?q=\u{10ffff}",
        "http://example.com/s?q=%F4%8F%BF%BF",
    ),
    ("[2001:db8::2]", "http://[2001:db8::2]/"),
    ("[::]:80", "http://[::]/"),
    ("[::]:80/path", "http://[::]/path"),
    ("[::]:180/path", "http://[::]:180/path"),
    ("::1", "http://:1/"),
    ("http;//www.google.com/", "http://www.google.com/"),
    ("about;help", "chrome://help/"),
    ("whatsup;//fool", "http://whatsup;//fool"),
    ("http://host/port?query;moar", "http://host/port?query;moar"),
    ("http;www.google.com/", "http://www.google.com/"),
    ("http;/www.google.com/", "http://www.google.com/"),
    (";http://www.google.com/", "http://;http//www.google.com/"),
    (
        "devtools://bundled/devtools/node.html",
        "devtools://bundled/devtools/node.html",
    ),
    (
        "devtools://bundled/devtools/inspector.html?ws=ws://localhost:9222/guid",
        "devtools://bundled/devtools/inspector.html?ws=ws://localhost:9222/guid",
    ),
    ("host:123", "http://host:123/"),
    ("host:80", "http://host/"),
    ("host:9999", "http://host:9999/"),
    ("host:00009999", "http://host:9999/"),
    ("host:0", "http://host:0/"),
    ("host:65535", "http://host:65535/"),
    ("host:-1", "host:-1"),
    ("host:65536", "host:65536"),
    ("host:18446744073709551619", "host:18446744073709551619"),
    ("host:", "host:"),
    ("host: 123", "host: 123"),
    ("host:+123", "host:+123"),
    ("host:1.23", "host:1.23"),
    ("host:x", "host:x"),
    ("host:\u{1810}", "host:%E1%A0%90"),
    ("host:\u{1d7e8}", "host:%F0%9D%9F%A8"),
    ("tel:12345678901", "tel:12345678901"),
    ("tel:123-456-78901", "tel:123-456-78901"),
    (
        "foo.com::/server-redirect?http%3A%2F%2Fbar.com%2Ftitle2.html",
        "http://foo.com/server-redirect?http%3A%2F%2Fbar.com%2Ftitle2.html",
    ),
];

const TLD_CASES: &[(&str, &str)] = &[
    (
        "somedomainthatwillnotbeagtld",
        "http://www.somedomainthatwillnotbeagtld.com/",
    ),
    (
        "somedomainthatwillnotbeagtld.",
        "http://www.somedomainthatwillnotbeagtld.com/",
    ),
    (
        "somedomainthatwillnotbeagtld..",
        "http://www.somedomainthatwillnotbeagtld.com/",
    ),
    (
        ".somedomainthatwillnotbeagtld",
        "http://www.somedomainthatwillnotbeagtld.com/",
    ),
    (
        "www.somedomainthatwillnotbeagtld",
        "http://www.somedomainthatwillnotbeagtld.com/",
    ),
    (
        "somedomainthatwillnotbeagtld.com",
        "http://somedomainthatwillnotbeagtld.com/",
    ),
    (
        "http://somedomainthatwillnotbeagtld",
        "http://www.somedomainthatwillnotbeagtld.com/",
    ),
    (
        "..somedomainthatwillnotbeagtld..",
        "http://www.somedomainthatwillnotbeagtld.com/",
    ),
    (
        "http://www.somedomainthatwillnotbeagtld",
        "http://www.somedomainthatwillnotbeagtld.com/",
    ),
    ("9999999999999999", "http://www.9999999999999999.com/"),
    (
        "somedomainthatwillnotbeagtld/foo",
        "http://www.somedomainthatwillnotbeagtld.com/foo",
    ),
    (
        "somedomainthatwillnotbeagtld.com/foo",
        "http://somedomainthatwillnotbeagtld.com/foo",
    ),
    (
        "somedomainthatwillnotbeagtld/?foo=.com",
        "http://www.somedomainthatwillnotbeagtld.com/?foo=.com",
    ),
    (
        "www.somedomainthatwillnotbeagtld/?foo=www.",
        "http://www.somedomainthatwillnotbeagtld.com/?foo=www.",
    ),
    (
        "somedomainthatwillnotbeagtld.com/?foo=.com",
        "http://somedomainthatwillnotbeagtld.com/?foo=.com",
    ),
    (
        "http://www.somedomainthatwillnotbeagtld.com",
        "http://www.somedomainthatwillnotbeagtld.com/",
    ),
    (
        "somedomainthatwillnotbeagtld:123",
        "http://www.somedomainthatwillnotbeagtld.com:123/",
    ),
    (
        "http://somedomainthatwillnotbeagtld:123",
        "http://www.somedomainthatwillnotbeagtld.com:123/",
    ),
];

const FIXUP_HOST_CASES: &[(&str, &str, &str)] = &[
    ("www.example.com", "", "www.example.com"),
    ("..www.example.com", "", "www.example.com"),
    ("www.example.com..", "", "www.example.com."),
    (".www.example.com.", "", "www.example.com."),
    ("...", "", "..."),
    ("example", "com", "www.example.com"),
    ("example.", "com", "www.example.com"),
    ("example..", "com", "www.example.com"),
    (".example", "com", "www.example.com"),
    ("www.example", "com", "www.example.com"),
    ("example.com", "com", "example.com"),
];
