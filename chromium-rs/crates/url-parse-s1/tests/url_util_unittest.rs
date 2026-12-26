// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `url/url_util_unittest.cc`. The Windows-only test
//! (`TestCanonicalizeWindowsPathWithLeadingNUL`) is left out.

use url_4::component::Component;
use url_4::scheme_registry::SchemeType;
use url_parse_s1::url_parse::{parse_non_special_url, parse_standard_url};
use url_parse_s1::Url;
use url_s1::parsed::Parsed;
use url_s1::url_canon::{CanonOutput, CanonOutputW, Replacements};
use url_s2::url_util::{
    add_referrer_scheme, add_standard_scheme, canonicalize, decode_url_escape_sequences,
    decode_url_escape_sequences_to_string, domain_is, encode_uri_component,
    find_and_compare_scheme, get_standard_scheme_type, get_standard_schemes,
    has_invalid_url_escape_sequences, is_referrer_scheme, is_standard, replace_components,
    resolve_relative, DecodeUrlMode, ScopedSchemeRegistryForTests,
};

fn deps() -> Url<'static> {
    Url::default()
}

/// `Canonicalize(spec, trim_path_end, nullptr, &output, &parsed)`: returns the
/// result and what was written, which C++ also checks when the result is false.
fn canonicalize_bytes(spec: &[u8], trim_path_end: bool) -> (bool, Vec<u8>) {
    let mut output = CanonOutput::new();
    let mut parsed = Parsed::default();
    let ok = canonicalize(&deps(), spec, trim_path_end, None, &mut output, &mut parsed);
    (ok, output.view().to_vec())
}

/// `CanonicalizeSpec` of the C++ tests: `None` when canonicalization fails.
fn canonicalize_spec(spec: &[u8], trim_path_end: bool) -> Option<Vec<u8>> {
    let (ok, out) = canonicalize_bytes(spec, trim_path_end);
    ok.then_some(out)
}

/// `ResolveRelative(base, ParseNonSpecialUrl(base), rel, ...)`.
fn resolve_non_special(base: &[u8], rel: &[u8]) -> (bool, Vec<u8>, Parsed) {
    let base_parsed = parse_non_special_url(base);
    let mut output = CanonOutput::new();
    let mut resolved_parsed = Parsed::default();
    let ok = resolve_relative(
        &deps(),
        base,
        &base_parsed,
        rel,
        None,
        &mut output,
        &mut resolved_parsed,
    );
    (ok, output.view().to_vec(), resolved_parsed)
}

/// `ResolveRelative(base, ParseStandardUrl(base), rel, ...)`.
fn resolve_standard(base: &[u8], rel: &[u8]) -> (bool, Vec<u8>, Parsed) {
    let base_parsed = parse_standard_url(base);
    let mut output = CanonOutput::new();
    let mut resolved_parsed = Parsed::default();
    let ok = resolve_relative(
        &deps(),
        base,
        &base_parsed,
        rel,
        None,
        &mut output,
        &mut resolved_parsed,
    );
    (ok, output.view().to_vec(), resolved_parsed)
}

/// `CheckReplaceScheme`: canonicalizes `base_url`, then replaces its scheme.
fn check_replace_scheme(base_url: &[u8], scheme: &'static [u8]) -> Vec<u8> {
    let mut original = CanonOutput::new();
    let mut original_parsed = Parsed::default();
    canonicalize(
        &deps(),
        base_url,
        true,
        None,
        &mut original,
        &mut original_parsed,
    );

    let mut replacements = Replacements::<u8>::default();
    replacements.set_scheme_str(scheme);

    let mut output = CanonOutput::new();
    let mut output_parsed = Parsed::default();
    replace_components(
        &deps(),
        original.view(),
        &original_parsed,
        &replacements,
        None,
        &mut output,
        &mut output_parsed,
    );
    output.view().to_vec()
}

fn utf16_to_utf8(units: &[u16]) -> String {
    String::from_utf16(units).expect("valid UTF-16 in the test expectations")
}

#[test]
fn find_and_compare_scheme_cases() {
    let _registry = ScopedSchemeRegistryForTests::new();
    let mut found_scheme = Component::default();

    // Simple case where the scheme is found and matches.
    let str1 = b"http://www.com/";
    assert!(find_and_compare_scheme(&deps(), str1, "http", None));
    assert!(find_and_compare_scheme(
        &deps(),
        str1,
        "http",
        Some(&mut found_scheme)
    ));
    assert_eq!(found_scheme, Component::new(0, 4));

    // A case where the scheme is found and doesn't match.
    assert!(!find_and_compare_scheme(
        &deps(),
        str1,
        "https",
        Some(&mut found_scheme)
    ));
    assert_eq!(found_scheme, Component::new(0, 4));

    // A case where there is no scheme.
    let str2 = b"httpfoobar";
    assert!(!find_and_compare_scheme(
        &deps(),
        str2,
        "http",
        Some(&mut found_scheme)
    ));
    assert_eq!(found_scheme, Component::default());

    // When there is an empty scheme, it should match the empty scheme.
    let str3 = b":foo.com/";
    assert!(find_and_compare_scheme(
        &deps(),
        str3,
        "",
        Some(&mut found_scheme)
    ));
    assert_eq!(found_scheme, Component::new(0, 0));

    // But when there is no scheme, it should fail.
    assert!(!find_and_compare_scheme(
        &deps(),
        b"",
        "",
        Some(&mut found_scheme)
    ));
    assert_eq!(found_scheme, Component::default());

    // When there is a whitespace char in scheme, it should canonicalize the URL
    // before comparison.
    let whtspc_str = b" \r\n\tjav\ra\nscri\tpt:alert(1)";
    assert!(find_and_compare_scheme(
        &deps(),
        whtspc_str,
        "javascript",
        Some(&mut found_scheme)
    ));
    assert_eq!(found_scheme, Component::new(1, 10));

    // Control characters should be stripped out on the ends, and kept in the
    // middle.
    let ctrl_str = b"\x02jav\x02scr\x03ipt:alert(1)";
    assert!(!find_and_compare_scheme(
        &deps(),
        ctrl_str,
        "javascript",
        Some(&mut found_scheme)
    ));
    assert_eq!(found_scheme, Component::new(1, 11));
}

#[test]
fn is_standard_cases() {
    let _registry = ScopedSchemeRegistryForTests::new();
    assert!(is_standard(Some(b"http".as_slice())));
    assert!(!is_standard(Some(b"foo".as_slice())));
}

#[test]
fn is_referrer_scheme_cases() {
    let _registry = ScopedSchemeRegistryForTests::new();
    assert!(is_referrer_scheme(Some(b"http".as_slice())));
    assert!(!is_referrer_scheme(Some(b"foo".as_slice())));
}

#[test]
fn add_referrer_scheme_cases() {
    let _registry = ScopedSchemeRegistryForTests::new();
    assert!(!is_referrer_scheme(Some(b"foo".as_slice())));

    let scoped_registry = ScopedSchemeRegistryForTests::new();
    add_referrer_scheme("foo", SchemeType::WithHost).expect("add referrer scheme");
    assert!(is_referrer_scheme(Some(b"foo".as_slice())));
    drop(scoped_registry);
}

#[test]
fn shutdown_cleans_up_schemes() {
    let _registry = ScopedSchemeRegistryForTests::new();
    assert!(!is_referrer_scheme(Some(b"foo".as_slice())));

    {
        let _scoped_registry = ScopedSchemeRegistryForTests::new();
        add_referrer_scheme("foo", SchemeType::WithHost).expect("add referrer scheme");
        assert!(is_referrer_scheme(Some(b"foo".as_slice())));
    }

    assert!(!is_referrer_scheme(Some(b"foo".as_slice())));
}

#[test]
fn get_standard_scheme_type_cases() {
    let _registry = ScopedSchemeRegistryForTests::new();

    assert_eq!(
        get_standard_scheme_type(Some(b"http".as_slice())),
        Some(SchemeType::WithHostPortAndUserInformation)
    );
    assert_eq!(
        get_standard_scheme_type(Some(b"filesystem".as_slice())),
        Some(SchemeType::WithoutAuthority)
    );
    assert_eq!(get_standard_scheme_type(Some(b"foo".as_slice())), None);
}

#[test]
fn get_standard_schemes_cases() {
    let _registry = ScopedSchemeRegistryForTests::new();
    let expected = [
        "https",
        "http",
        "file",
        "ftp",
        "wss",
        "ws",
        "filesystem",
        "foo",
    ];
    add_standard_scheme("foo", SchemeType::WithoutAuthority).expect("add standard scheme");
    assert_eq!(get_standard_schemes(), expected);
}

#[test]
fn replace_components_does_not_crash_on_empty_input() {
    let _registry = ScopedSchemeRegistryForTests::new();
    let parsed = Parsed::default();
    let mut output = CanonOutput::new();
    let mut new_parsed = Parsed::default();

    // Check that the following calls do not cause crash.
    let mut replacements = Replacements::<u8>::default();
    replacements.set_ref_str(b"test");
    replace_components(
        &deps(),
        b"",
        &parsed,
        &replacements,
        None,
        &mut output,
        &mut new_parsed,
    );
    replacements.clear_ref();
    replacements.set_host_str(b"test");
    replace_components(
        &deps(),
        b"",
        &parsed,
        &replacements,
        None,
        &mut output,
        &mut new_parsed,
    );

    replacements.clear_host();
    replace_components(
        &deps(),
        b"",
        &parsed,
        &replacements,
        None,
        &mut output,
        &mut new_parsed,
    );
    replace_components(
        &deps(),
        b"",
        &parsed,
        &replacements,
        None,
        &mut output,
        &mut new_parsed,
    );
}

#[test]
fn replace_scheme() {
    let _registry = ScopedSchemeRegistryForTests::new();
    let check = |base: &[u8], scheme: &'static str| -> String {
        String::from_utf8(check_replace_scheme(base, scheme.as_bytes()))
            .expect("the test outputs are UTF-8")
    };

    assert_eq!(check(b"http://google.com/", "https"), "https://google.com/");
    assert_eq!(check(b"http://google.com/", "file"), "file://google.com/");
    assert_eq!(check(b"file:///Home/Build", "http"), "http://home/Build");
    assert_eq!(check(b"about:foo", "javascript"), "javascript:foo");
    assert_eq!(check(b"http://google.com/", ""), "://google.com/");
    assert_eq!(check(b"about:google.com", "http"), "http://google.com/");
    assert_eq!(check(b"", "http"), "http:");

    // This will probably change to "about://google.com/" when we fix
    // http://crbug.com/160 which should also be an acceptable result.
    assert_eq!(check(b"http://google.com/", "about"), "about://google.com/");

    assert_eq!(
        check(b"myscheme:example.com/ hello # world ", "http"),
        "http://example.com/%20hello%20#%20world"
    );
}

#[test]
fn decode_url_escape_sequences_cases() {
    let decode_cases: &[(&str, &str)] = &[
        ("hello, world", "hello, world"),
        (
            "%01%02%03%04%05%06%07%08%09%0a%0B%0C%0D%0e%0f/",
            "\x01\x02\x03\x04\x05\x06\x07\x08\x09\x0a\x0B\x0C\x0D\x0e\x0f/",
        ),
        (
            "%10%11%12%13%14%15%16%17%18%19%1a%1B%1C%1D%1e%1f/",
            "\x10\x11\x12\x13\x14\x15\x16\x17\x18\x19\x1a\x1B\x1C\x1D\x1e\x1f/",
        ),
        (
            "%20%21%22%23%24%25%26%27%28%29%2a%2B%2C%2D%2e%2f/",
            " !\"#$%&'()*+,-.//",
        ),
        (
            "%30%31%32%33%34%35%36%37%38%39%3a%3B%3C%3D%3e%3f/",
            "0123456789:;<=>?/",
        ),
        (
            "%40%41%42%43%44%45%46%47%48%49%4a%4B%4C%4D%4e%4f/",
            "@ABCDEFGHIJKLMNO/",
        ),
        (
            "%50%51%52%53%54%55%56%57%58%59%5a%5B%5C%5D%5e%5f/",
            "PQRSTUVWXYZ[\\]^_/",
        ),
        (
            "%60%61%62%63%64%65%66%67%68%69%6a%6B%6C%6D%6e%6f/",
            "`abcdefghijklmno/",
        ),
        (
            "%70%71%72%73%74%75%76%77%78%79%7a%7B%7C%7D%7e%7f/",
            "pqrstuvwxyz{|}~\x7f/",
        ),
        ("%e4%bd%a0%e5%a5%bd", "\u{4f60}\u{597d}"),
        // U+FFFF (Noncharacter) should not be replaced with U+FFFD (Replacement
        // Character) (http://crbug.com/1416021).
        ("%ef%bf%bf", "\u{ffff}"),
        // U+FDD0 (Noncharacter).
        ("%ef%b7%90", "\u{fdd0}"),
        // U+FFFD (Replacement Character).
        ("%ef%bf%bd", "\u{fffd}"),
    ];

    for &(input, output) in decode_cases {
        let mut out = CanonOutputW::new();
        decode_url_escape_sequences(input.as_bytes(), DecodeUrlMode::Utf8OrIsomorphic, &mut out);
        assert_eq!(output, utf16_to_utf8(out.view()));
        assert_eq!(
            output.as_bytes(),
            decode_url_escape_sequences_to_string(
                input.as_bytes(),
                DecodeUrlMode::Utf8OrIsomorphic
            )
            .as_bytes()
        );

        let mut out_utf8 = CanonOutputW::new();
        decode_url_escape_sequences(input.as_bytes(), DecodeUrlMode::Utf8, &mut out_utf8);
        assert_eq!(output, utf16_to_utf8(out_utf8.view()));
        assert_eq!(
            output,
            decode_url_escape_sequences_to_string(input.as_bytes(), DecodeUrlMode::Utf8)
        );
    }

    // Our decode should decode %00.
    let mut zero_output = CanonOutputW::new();
    decode_url_escape_sequences(b"%00", DecodeUrlMode::Utf8, &mut zero_output);
    assert_ne!(utf16_to_utf8(zero_output.view()), "%00");
    assert_ne!(
        decode_url_escape_sequences_to_string(b"%00", DecodeUrlMode::Utf8),
        "%00"
    );

    // Test the error behavior for invalid UTF-8.
    // Each case: input, expected ISO-8859-1 mapping, expected UTF-8 mapping.
    let utf8_decode_cases: &[(&str, &[u16], &[u16])] = &[
        // %e5%a5%bd is a valid UTF-8 sequence. U+597D.
        (
            "%e4%a0%e5%a5%bd",
            &[0x00e4, 0x00a0, 0x00e5, 0x00a5, 0x00bd],
            &[0xfffd, 0x597d],
        ),
        (
            "%e5%a5%bd%e4%a0",
            &[0x00e5, 0x00a5, 0x00bd, 0x00e4, 0x00a0],
            &[0x597d, 0xfffd],
        ),
        (
            "%e4%a0%e5%bd",
            &[0x00e4, 0x00a0, 0x00e5, 0x00bd],
            &[0xfffd, 0xfffd],
        ),
    ];

    for &(input, expected_iso, expected_utf8) in utf8_decode_cases {
        let mut output_iso = CanonOutputW::new();
        decode_url_escape_sequences(
            input.as_bytes(),
            DecodeUrlMode::Utf8OrIsomorphic,
            &mut output_iso,
        );
        assert_eq!(expected_iso, output_iso.view(), "{input}");

        let mut output_utf8 = CanonOutputW::new();
        decode_url_escape_sequences(input.as_bytes(), DecodeUrlMode::Utf8, &mut output_utf8);
        assert_eq!(expected_utf8, output_utf8.view(), "{input}");
    }
}

#[test]
fn test_encode_uri_component() {
    let encode_cases: &[(&str, &str)] = &[
        ("hello, world", "hello%2C%20world"),
        (
            "\x01\x02\x03\x04\x05\x06\x07\x08\x09\x0A\x0B\x0C\x0D\x0E\x0F",
            "%01%02%03%04%05%06%07%08%09%0A%0B%0C%0D%0E%0F",
        ),
        (
            "\x10\x11\x12\x13\x14\x15\x16\x17\x18\x19\x1A\x1B\x1C\x1D\x1E\x1F",
            "%10%11%12%13%14%15%16%17%18%19%1A%1B%1C%1D%1E%1F",
        ),
        (" !\"#$%&'()*+,-./", "%20!%22%23%24%25%26%27()*%2B%2C-.%2F"),
        ("0123456789:;<=>?", "0123456789%3A%3B%3C%3D%3E%3F"),
        ("@ABCDEFGHIJKLMNO", "%40ABCDEFGHIJKLMNO"),
        ("PQRSTUVWXYZ[\\]^_", "PQRSTUVWXYZ%5B%5C%5D%5E_"),
        ("`abcdefghijklmno", "%60abcdefghijklmno"),
        ("pqrstuvwxyz{|}~\x7f", "pqrstuvwxyz%7B%7C%7D~%7F"),
    ];

    for &(input, output) in encode_cases {
        let mut buffer = CanonOutput::new();
        encode_uri_component(input.as_bytes(), &mut buffer);
        assert_eq!(output.as_bytes(), buffer.view());
    }
}

#[test]
fn potentially_dangling_markup() {
    let cases: &[(&str, &str, bool, &str)] = &[
        (
            "https://example.com/",
            "/path<",
            false,
            "https://example.com/path%3C",
        ),
        (
            "https://example.com/",
            "\n/path<",
            true,
            "https://example.com/path%3C",
        ),
        (
            "https://example.com/",
            "\r/path<",
            true,
            "https://example.com/path%3C",
        ),
        (
            "https://example.com/",
            "\t/path<",
            true,
            "https://example.com/path%3C",
        ),
        (
            "https://example.com/",
            "/pa\nth<",
            true,
            "https://example.com/path%3C",
        ),
        (
            "https://example.com/",
            "/pa\rth<",
            true,
            "https://example.com/path%3C",
        ),
        (
            "https://example.com/",
            "/pa\tth<",
            true,
            "https://example.com/path%3C",
        ),
        (
            "https://example.com/",
            "/path\n<",
            true,
            "https://example.com/path%3C",
        ),
        (
            "https://example.com/",
            "/path\r<",
            true,
            "https://example.com/path%3C",
        ),
        (
            "https://example.com/",
            "/path\r<",
            true,
            "https://example.com/path%3C",
        ),
        (
            "https://example.com/",
            "\n/<path",
            true,
            "https://example.com/%3Cpath",
        ),
        (
            "https://example.com/",
            "\r/<path",
            true,
            "https://example.com/%3Cpath",
        ),
        (
            "https://example.com/",
            "\t/<path",
            true,
            "https://example.com/%3Cpath",
        ),
        (
            "https://example.com/",
            "/<pa\nth",
            true,
            "https://example.com/%3Cpath",
        ),
        (
            "https://example.com/",
            "/<pa\rth",
            true,
            "https://example.com/%3Cpath",
        ),
        (
            "https://example.com/",
            "/<pa\tth",
            true,
            "https://example.com/%3Cpath",
        ),
        (
            "https://example.com/",
            "/<path\n",
            true,
            "https://example.com/%3Cpath",
        ),
        (
            "https://example.com/",
            "/<path\r",
            true,
            "https://example.com/%3Cpath",
        ),
        (
            "https://example.com/",
            "/<path\r",
            true,
            "https://example.com/%3Cpath",
        ),
    ];

    for &(base, rel, dangling, out) in cases {
        let (ok, resolved, resolved_parsed) = resolve_standard(base.as_bytes(), rel.as_bytes());
        assert!(ok, "{base}, {rel}");
        assert_eq!(
            dangling, resolved_parsed.potentially_dangling_markup,
            "{base}, {rel}"
        );
        assert_eq!(out.as_bytes(), resolved, "{base}, {rel}");
    }
}

#[test]
fn data_url_whitespace_handling_is_scheme_case_insensitive() {
    // Whitespace removal is skipped for data: URLs so that the body is
    // preserved verbatim. Scheme matching is ASCII case-insensitive, so the
    // skip must apply regardless of the case used to spell the scheme, and
    // regardless of any tab/CR/LF preceding it.
    let cases: &[(&str, &str, bool)] = &[
        ("data:text/html,a\nb", "data:text/html,a%0Ab", false),
        ("DATA:text/html,a\nb", "data:text/html,a%0Ab", false),
        ("Data:text/html,a\nb", "data:text/html,a%0Ab", false),
        ("dAtA:text/html,a\nb", "data:text/html,a%0Ab", false),
        ("data:text/html,<a\nb", "data:text/html,<a%0Ab", false),
        ("DATA:text/html,<a\nb", "data:text/html,<a%0Ab", false),
        ("\tdata:text/html,a\nb", "data:text/html,a%0Ab", false),
        ("\tDATA:text/html,a\nb", "data:text/html,a%0Ab", false),
        ("\r\n\tdata:text/html,<a\nb", "data:text/html,<a%0Ab", false),
        // Inputs that merely contain "data:" later still have whitespace
        // removed as usual.
        ("dat\ta:text/html,<ab", "data:text/html,<ab", true),
    ];

    for &(input, canonicalized, dangling) in cases {
        // Direct canonicalization.
        let (ok, out) = canonicalize_bytes(input.as_bytes(), true);
        assert!(ok, "{input}");
        assert_eq!(canonicalized.as_bytes(), out, "{input}");

        // Resolution against a base URL.
        let (ok, resolved, parsed) = resolve_standard(b"https://example.com/", input.as_bytes());
        assert!(ok, "{input}");
        assert_eq!(canonicalized.as_bytes(), resolved, "{input}");
        assert_eq!(dangling, parsed.potentially_dangling_markup, "{input}");

        // The flag from direct canonicalization.
        let mut direct = CanonOutput::new();
        let mut direct_parsed = Parsed::default();
        assert!(canonicalize(
            &deps(),
            input.as_bytes(),
            true,
            None,
            &mut direct,
            &mut direct_parsed
        ));
        assert_eq!(
            dangling, direct_parsed.potentially_dangling_markup,
            "{input}"
        );
    }
}

#[test]
fn potentially_dangling_markup_after_replacement() {
    // Parse a URL with potentially dangling markup.
    let mut original = CanonOutput::new();
    let mut original_parsed = Parsed::default();
    canonicalize(
        &deps(),
        b"htt\nps://example.com/<path",
        false,
        None,
        &mut original,
        &mut original_parsed,
    );
    assert!(original_parsed.potentially_dangling_markup);

    // Perform a replacement, and validate that the potentially_dangling_markup
    // flag carried over to the new Parsed object.
    let mut replacements = Replacements::<u8>::default();
    replacements.clear_ref();
    let mut replaced = CanonOutput::new();
    let mut replaced_parsed = Parsed::default();
    replace_components(
        &deps(),
        original.view(),
        &original_parsed,
        &replacements,
        None,
        &mut replaced,
        &mut replaced_parsed,
    );
    assert!(replaced_parsed.potentially_dangling_markup);
}

#[test]
fn potentially_dangling_markup_after_scheme_only_replacement() {
    // Parse a URL with potentially dangling markup.
    let mut original = CanonOutput::new();
    let mut original_parsed = Parsed::default();
    canonicalize(
        &deps(),
        b"http://example.com/\n/<path",
        false,
        None,
        &mut original,
        &mut original_parsed,
    );
    assert!(original_parsed.potentially_dangling_markup);

    // Perform a replacement, and validate that the potentially_dangling_markup
    // flag carried over to the new Parsed object.
    let mut replacements = Replacements::<u8>::default();
    replacements.set_scheme_str(b"https");
    let mut replaced = CanonOutput::new();
    let mut replaced_parsed = Parsed::default();
    replace_components(
        &deps(),
        original.view(),
        &original_parsed,
        &replacements,
        None,
        &mut replaced,
        &mut replaced_parsed,
    );
    assert!(replaced_parsed.potentially_dangling_markup);
}

#[test]
fn test_domain_is() {
    // (canonicalized host, lower-ASCII domain, expected).
    let cases: &[(&str, &str, bool)] = &[
        ("google.com", "google.com", true),
        ("www.google.com", "google.com", true), // Subdomain is ignored.
        ("www.google.com.cn", "google.com", false), // Different TLD.
        ("www.google.comm", "google.com", false),
        ("www.iamnotgoogle.com", "google.com", false), // Different hostname.
        ("www.google.com", "Google.com", false),       // The input is not lower-cased.
        // If the host ends with a dot, it matches domains with or without a dot.
        ("www.google.com.", "google.com", true),
        ("www.google.com.", "google.com.", true),
        ("www.google.com.", ".com", true),
        ("www.google.com.", ".com.", true),
        // But, if the host doesn't end with a dot and the input domain does, then
        // it's considered to not match.
        ("www.google.com", "google.com.", false),
        // If the host ends with two dots, it doesn't match.
        ("www.google.com..", "google.com", false),
        // Empty parameters.
        ("www.google.com", "", false),
        ("", "www.google.com", false),
        ("", "", false),
    ];

    for &(host, domain, expected) in cases {
        assert_eq!(
            expected,
            domain_is(host.as_bytes(), domain.as_bytes()),
            "(host, domain): ({host}, {domain})"
        );
    }
}

#[test]
fn test_canonicalize_idempotency_with_leading_control_characters() {
    // Loop over all C0 control characters and the space character.
    for c in 0u8..=b' ' {
        // Overwrite the first character of `spec`. Replacing the first
        // character with NUL does not change the length.
        let spec = [c, b'w', b':'];

        for trim_path_end in [false, true] {
            let canonicalized = canonicalize_spec(&spec, trim_path_end)
                .unwrap_or_else(|| panic!("c: {c}, trim_path_end: {trim_path_end}"));
            assert_eq!(
                Some(canonicalized.clone()),
                canonicalize_spec(&canonicalized, trim_path_end),
                "c: {c}, trim_path_end: {trim_path_end}"
            );
        }
    }
}

#[test]
fn test_has_invalid_url_escape_sequences() {
    let cases: &[(&[u8], bool)] = &[
        // Edge cases.
        (b"", false),
        (b"%", true),
        // Single regular chars with no escaping are valid.
        (b"a", false),
        (b"g", false),
        (b"A", false),
        (b"G", false),
        (b":", false),
        (b"]", false),
        (b"\x00", false),
        (b"\x01", false),
        (b"\xC2\xA3", false), // UTF-8 encoded pound sign.
        // Longer strings without escaping are valid.
        (b"Hello world", false),
        (
            b"Here: [%25] <-- a percent-encoded percent character.",
            false,
        ),
        // Valid %-escaped sequences ('%' followed by two hex digits).
        (b"%00", false),
        (b"%20", false),
        (b"%02", false),
        (b"%ff", false),
        (b"%FF", false),
        (b"%0a", false),
        (b"%0A", false),
        (b"abc%FF", false),
        (b"%FFabc", false),
        (b"abc%FFabc", false),
        (b"hello %FF world", false),
        (b"%20hello%20world", false),
        (b"%25", false),
        (b"%25%25", false),
        (b"%250", false),
        (b"%259", false),
        (b"%25A", false),
        (b"%25F", false),
        (b"%0a:", false),
        // '%' followed by a single character is never a valid sequence.
        (b"%%", true),
        (b"%2", true),
        (b"%a", true),
        (b"%A", true),
        (b"%g", true),
        (b"%G", true),
        (b"%:", true),
        (b"%[", true),
        (b"%F", true),
        (b"%\xC2\xA3", true),
        // String ends on a potential escape sequence but without two hex-digits
        // is invalid.
        (b"abc%", true),
        (b"abc%%", true),
        (b"abc%%%", true),
        (b"abc%a", true),
        // One hex and one non-hex digit is invalid.
        (b"%a:", true),
        (b"%:a", true),
        (b"%::", true),
        (b"%ag", true),
        (b"%ga", true),
        (b"%-1", true),
        (b"%1-", true),
        (b"%0\xC2\xA3", true),
    ];

    for &(input, is_invalid) in cases {
        assert_eq!(
            is_invalid,
            has_invalid_url_escape_sequences(input),
            "Invalid result for {:?}",
            String::from_utf8_lossy(input)
        );
    }
}

#[test]
fn test_resolve_relative_with_non_standard_base() {
    // This tests non-standard (in the sense that IsStandard() == false)
    // hierarchical schemes. Each case: base, relative, is_valid, output.
    let cases: &[(&str, &str, bool, &str)] = &[
        // Resolving a relative path against a non-hierarchical URL should fail.
        ("scheme:opaque_data", "/path", false, ""),
        // Resolving a relative path against a non-standard authority-based base
        // URL doesn't alter the authority section.
        (
            "scheme://Authority/",
            "../path",
            true,
            "scheme://Authority/path",
        ),
        // A non-standard hierarchical base is resolved with path URL
        // canonicalization rules.
        (
            "data:/Blah:Blah/",
            "file.html",
            true,
            "data:/Blah:Blah/file.html",
        ),
        (
            "data:/Path/../part/part2",
            "file.html",
            true,
            "data:/Path/../part/file.html",
        ),
        (
            "data://text/html,payload",
            "//user:pass@host:33////payload22",
            true,
            "data://user:pass@host:33////payload22",
        ),
        // Path URL canonicalization rules also apply to non-standard authority-
        // based URLs.
        (
            "custom://Authority/",
            "file.html",
            true,
            "custom://Authority/file.html",
        ),
        (
            "custom://Authority/",
            "other://Auth/",
            true,
            "other://Auth/",
        ),
        (
            "custom://Authority/",
            "../../file.html",
            true,
            "custom://Authority/file.html",
        ),
        (
            "custom://Authority/path/",
            "file.html",
            true,
            "custom://Authority/path/file.html",
        ),
        (
            "custom://Authority:NoCanon/path/",
            "file.html",
            true,
            "custom://Authority:NoCanon/path/file.html",
        ),
        // A path with an authority section gets canonicalized under standard URL
        // rules, even though the base was non-standard. Host case sensitivity
        // should be preserved and trailing slash after a host should be removed.
        (
            "content://content.Provider/",
            "//other.Provider",
            true,
            "content://other.Provider",
        ),
        // Resolving an absolute URL doesn't cause canonicalization of the
        // result.
        (
            "about:blank",
            "custom://Authority",
            true,
            "custom://Authority",
        ),
        // Fragment URLs can be resolved against a non-standard base.
        (
            "scheme://Authority/path",
            "#fragment",
            true,
            "scheme://Authority/path#fragment",
        ),
        (
            "scheme://Authority/",
            "#fragment",
            true,
            "scheme://Authority/#fragment",
        ),
        // Test resolving a fragment (only) against any kind of base-URL.
        ("about:blank", "#id42", true, "about:blank#id42"),
        ("about:blank", " #id42", true, "about:blank#id42"),
        (
            "about:blank#oldfrag",
            "#newfrag",
            true,
            "about:blank#newfrag",
        ),
        ("about:blank", " #id:42", true, "about:blank#id:42"),
        // A surprising side effect of allowing fragments to resolve against
        // any URL scheme is we might break javascript: URLs by doing so.
        (
            "javascript:alert('foo#bar')",
            "#badfrag",
            true,
            "javascript:alert('foo#badfrag",
        ),
    ];

    for &(base, rel, is_valid, out) in cases {
        let (valid, resolved, _) = resolve_non_special(base.as_bytes(), rel.as_bytes());
        assert_eq!(is_valid, valid, "base: {base}, rel: {rel}");
        if is_valid && valid {
            assert_eq!(out.as_bytes(), resolved, "base: {base}, rel: {rel}");
        }
    }
}

#[test]
fn cannolicalize() {
    // Verify that the feature flag changes canonicalization behavior,
    // focusing on key cases here as comprehensive testing is covered in other
    // unit tests.
    let cases: &[(&str, &str, bool)] = &[
        ("git://host/..", "git://host/", true),
        ("git:// /", "git:///", false),
        ("git:/..", "git:/", true),
        ("mailto:/..", "mailto:/", true),
    ];
    for &(input, expected, success) in cases {
        let (ok, out) = canonicalize_bytes(input.as_bytes(), false);
        assert_eq!(success, ok, "{input}");
        assert_eq!(expected.as_bytes(), out, "{input}");
    }
}

#[test]
fn test_resolve_relative_with_non_special_base() {
    let (ok, resolved, _) = resolve_non_special(b"scheme://Authority", b"path");
    assert!(ok);
    assert_eq!(resolved, b"scheme://Authority/path");
}

#[test]
fn opaque_non_special_scheme() {
    // Ensure that the behavior of "android:" scheme URL is preserved, which is
    // not URL Standard compliant.
    //
    // URL Standard-wise, "android://a b" is an invalid URL because the host part
    // includes a space character, which is not allowed.
    let res = canonicalize_spec(b"android://a b", false);
    assert_eq!(res.as_deref(), Some(b"android://a b".as_slice()));

    // Test a "git:" scheme URL for comparison.
    // This is correct behavior because "git://a b" is an invalid URL.
    assert_eq!(canonicalize_spec(b"git://a b", false), None);
}
