// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `url/url_parse_unittest.cc`. The Windows-only cases are left out.

use url_4::component::Component;
use url_parse_s1::parse_file_url;
use url_parse_s1::url_parse::{
    count_characters_before, extract_file_name, extract_query_key_value, get_content, length,
    parse_authority, parse_file_system_url, parse_mailto_url, parse_non_special_url,
    parse_path_url, parse_standard_url, ComponentType, ParserMode,
};
use url_s1::parsed::{parse_port, ComponentExt, Parsed, PORT_UNSPECIFIED};

type Str = Option<&'static str>;
type UrlCase = (Str, Str, Str, Str, Str, i32, Str, Str, Str);
type PathCase = (Str, Str, Str);
type MailtoCase = (Str, Str, Str, Str);

const CASES: &[UrlCase] = &[
    (
        Some("http://user:pass@foo:21/bar;par?b#c"),
        Some("http"),
        Some("user"),
        Some("pass"),
        Some("foo"),
        21,
        Some("/bar;par"),
        Some("b"),
        Some("c"),
    ),
    (
        Some("http:foo.com"),
        Some("http"),
        None,
        None,
        Some("foo.com"),
        -1,
        None,
        None,
        None,
    ),
    (
        Some("\t   :foo.com   \n"),
        Some(""),
        None,
        None,
        Some("foo.com"),
        -1,
        None,
        None,
        None,
    ),
    (
        Some(" foo.com  "),
        None,
        None,
        None,
        Some("foo.com"),
        -1,
        None,
        None,
        None,
    ),
    (
        Some("a:\t foo.com"),
        Some("a"),
        None,
        None,
        Some("\t foo.com"),
        -1,
        None,
        None,
        None,
    ),
    (
        Some("http://f:21/ b ? d # e "),
        Some("http"),
        None,
        None,
        Some("f"),
        21,
        Some("/ b "),
        Some(" d "),
        Some(" e"),
    ),
    (
        Some("http://f:/c"),
        Some("http"),
        None,
        None,
        Some("f"),
        -1,
        Some("/c"),
        None,
        None,
    ),
    (
        Some("http://f:0/c"),
        Some("http"),
        None,
        None,
        Some("f"),
        0,
        Some("/c"),
        None,
        None,
    ),
    (
        Some("http://f:00000000000000/c"),
        Some("http"),
        None,
        None,
        Some("f"),
        0,
        Some("/c"),
        None,
        None,
    ),
    (
        Some("http://f:00000000000000000000080/c"),
        Some("http"),
        None,
        None,
        Some("f"),
        80,
        Some("/c"),
        None,
        None,
    ),
    (
        Some("http://f:b/c"),
        Some("http"),
        None,
        None,
        Some("f"),
        -2,
        Some("/c"),
        None,
        None,
    ),
    (
        Some("http://f: /c"),
        Some("http"),
        None,
        None,
        Some("f"),
        -2,
        Some("/c"),
        None,
        None,
    ),
    (
        Some("http://f:\n/c"),
        Some("http"),
        None,
        None,
        Some("f"),
        -2,
        Some("/c"),
        None,
        None,
    ),
    (
        Some("http://f:fifty-two/c"),
        Some("http"),
        None,
        None,
        Some("f"),
        -2,
        Some("/c"),
        None,
        None,
    ),
    (
        Some("http://f:999999/c"),
        Some("http"),
        None,
        None,
        Some("f"),
        -2,
        Some("/c"),
        None,
        None,
    ),
    (
        Some("http://f: 21 / b ? d # e "),
        Some("http"),
        None,
        None,
        Some("f"),
        -2,
        Some("/ b "),
        Some(" d "),
        Some(" e"),
    ),
    (Some(""), None, None, None, None, -1, None, None, None),
    (Some("  \t"), None, None, None, None, -1, None, None, None),
    (
        Some(":foo.com/"),
        Some(""),
        None,
        None,
        Some("foo.com"),
        -1,
        Some("/"),
        None,
        None,
    ),
    (
        Some(":foo.com\\"),
        Some(""),
        None,
        None,
        Some("foo.com"),
        -1,
        Some("\\"),
        None,
        None,
    ),
    (Some(":"), Some(""), None, None, None, -1, None, None, None),
    (
        Some(":a"),
        Some(""),
        None,
        None,
        Some("a"),
        -1,
        None,
        None,
        None,
    ),
    (Some(":/"), Some(""), None, None, None, -1, None, None, None),
    (
        Some(":\\"),
        Some(""),
        None,
        None,
        None,
        -1,
        None,
        None,
        None,
    ),
    (
        Some(":#"),
        Some(""),
        None,
        None,
        None,
        -1,
        None,
        None,
        Some(""),
    ),
    (Some("#"), None, None, None, None, -1, None, None, Some("")),
    (
        Some("#/"),
        None,
        None,
        None,
        None,
        -1,
        None,
        None,
        Some("/"),
    ),
    (
        Some("#\\"),
        None,
        None,
        None,
        None,
        -1,
        None,
        None,
        Some("\\"),
    ),
    (
        Some("#;?"),
        None,
        None,
        None,
        None,
        -1,
        None,
        None,
        Some(";?"),
    ),
    (Some("?"), None, None, None, None, -1, None, Some(""), None),
    (Some("/"), None, None, None, None, -1, None, None, None),
    (
        Some(":23"),
        Some(""),
        None,
        None,
        Some("23"),
        -1,
        None,
        None,
        None,
    ),
    (
        Some("/:23"),
        Some("/"),
        None,
        None,
        Some("23"),
        -1,
        None,
        None,
        None,
    ),
    (Some("//"), None, None, None, None, -1, None, None, None),
    (Some("::"), Some(""), None, None, None, -1, None, None, None),
    (
        Some("::23"),
        Some(""),
        None,
        None,
        None,
        23,
        None,
        None,
        None,
    ),
    (
        Some("foo://"),
        Some("foo"),
        None,
        None,
        None,
        -1,
        None,
        None,
        None,
    ),
    (
        Some("http://a:b@c:29/d"),
        Some("http"),
        Some("a"),
        Some("b"),
        Some("c"),
        29,
        Some("/d"),
        None,
        None,
    ),
    (
        Some("http://a@c:29/d"),
        Some("http"),
        Some("a"),
        None,
        Some("c"),
        29,
        Some("/d"),
        None,
        None,
    ),
    (
        Some("http://@c:29/d"),
        Some("http"),
        Some(""),
        None,
        Some("c"),
        29,
        Some("/d"),
        None,
        None,
    ),
    (
        Some("http::@c:29"),
        Some("http"),
        Some(""),
        Some(""),
        Some("c"),
        29,
        None,
        None,
        None,
    ),
    (
        Some("http://&a:foo(b]c@d:2/"),
        Some("http"),
        Some("&a"),
        Some("foo(b]c"),
        Some("d"),
        2,
        Some("/"),
        None,
        None,
    ),
    (
        Some("http://::@c@d:2"),
        Some("http"),
        Some(""),
        Some(":@c"),
        Some("d"),
        2,
        None,
        None,
        None,
    ),
    (
        Some("http://foo.com:b@d/"),
        Some("http"),
        Some("foo.com"),
        Some("b"),
        Some("d"),
        -1,
        Some("/"),
        None,
        None,
    ),
    (
        Some("http://foo.com/\\@"),
        Some("http"),
        None,
        None,
        Some("foo.com"),
        -1,
        Some("/\\@"),
        None,
        None,
    ),
    (
        Some("http:\\\\foo.com\\"),
        Some("http"),
        None,
        None,
        Some("foo.com"),
        -1,
        Some("\\"),
        None,
        None,
    ),
    (
        Some("http:\\\\a\\b:c\\d@foo.com\\"),
        Some("http"),
        None,
        None,
        Some("a"),
        -1,
        Some("\\b:c\\d@foo.com\\"),
        None,
        None,
    ),
    (
        Some("foo:/"),
        Some("foo"),
        None,
        None,
        None,
        -1,
        None,
        None,
        None,
    ),
    (
        Some("foo:/bar.com/"),
        Some("foo"),
        None,
        None,
        Some("bar.com"),
        -1,
        Some("/"),
        None,
        None,
    ),
    (
        Some("foo://///////"),
        Some("foo"),
        None,
        None,
        None,
        -1,
        None,
        None,
        None,
    ),
    (
        Some("foo://///////bar.com/"),
        Some("foo"),
        None,
        None,
        Some("bar.com"),
        -1,
        Some("/"),
        None,
        None,
    ),
    (
        Some("foo:////://///"),
        Some("foo"),
        None,
        None,
        None,
        -1,
        Some("/////"),
        None,
        None,
    ),
    (
        Some("c:/foo"),
        Some("c"),
        None,
        None,
        Some("foo"),
        -1,
        None,
        None,
        None,
    ),
    (
        Some("//foo/bar"),
        None,
        None,
        None,
        Some("foo"),
        -1,
        Some("/bar"),
        None,
        None,
    ),
    (
        Some("http://foo/path;a??e#f#g"),
        Some("http"),
        None,
        None,
        Some("foo"),
        -1,
        Some("/path;a"),
        Some("?e"),
        Some("f#g"),
    ),
    (
        Some("http://foo/abcd?efgh?ijkl"),
        Some("http"),
        None,
        None,
        Some("foo"),
        -1,
        Some("/abcd"),
        Some("efgh?ijkl"),
        None,
    ),
    (
        Some("http://foo/abcd#foo?bar"),
        Some("http"),
        None,
        None,
        Some("foo"),
        -1,
        Some("/abcd"),
        None,
        Some("foo?bar"),
    ),
    (
        Some("[61:24:74]:98"),
        Some("[61"),
        None,
        None,
        Some("24:74]"),
        98,
        None,
        None,
        None,
    ),
    (
        Some("http://[61:27]:98"),
        Some("http"),
        None,
        None,
        Some("[61:27]"),
        98,
        None,
        None,
        None,
    ),
    (
        Some("http:[61:27]/:foo"),
        Some("http"),
        None,
        None,
        Some("[61:27]"),
        -1,
        Some("/:foo"),
        None,
        None,
    ),
    (
        Some("http://[1::2]:3:4"),
        Some("http"),
        None,
        None,
        Some("[1::2]:3"),
        4,
        None,
        None,
        None,
    ),
    (
        Some("http://2001::1"),
        Some("http"),
        None,
        None,
        Some("2001:"),
        1,
        None,
        None,
        None,
    ),
    (
        Some("http://[2001::1"),
        Some("http"),
        None,
        None,
        Some("[2001::1"),
        -1,
        None,
        None,
        None,
    ),
    (
        Some("http://2001::1]"),
        Some("http"),
        None,
        None,
        Some("2001::1]"),
        -1,
        None,
        None,
        None,
    ),
    (
        Some("http://2001::1]:80"),
        Some("http"),
        None,
        None,
        Some("2001::1]"),
        80,
        None,
        None,
        None,
    ),
    (
        Some("http://[2001::1]"),
        Some("http"),
        None,
        None,
        Some("[2001::1]"),
        -1,
        None,
        None,
        None,
    ),
    (
        Some("http://[2001::1]:80"),
        Some("http"),
        None,
        None,
        Some("[2001::1]"),
        80,
        None,
        None,
        None,
    ),
    (
        Some("http://[[::]]"),
        Some("http"),
        None,
        None,
        Some("[[::]]"),
        -1,
        None,
        None,
        None,
    ),
];

const FILE_CASES: &[UrlCase] = &[
    (
        Some("file:"),
        Some("file"),
        None,
        None,
        None,
        -1,
        None,
        None,
        None,
    ),
    (
        Some("file:path"),
        Some("file"),
        None,
        None,
        None,
        -1,
        Some("path"),
        None,
        None,
    ),
    (
        Some("file:path/"),
        Some("file"),
        None,
        None,
        None,
        -1,
        Some("path/"),
        None,
        None,
    ),
    (
        Some("file:path/f.txt"),
        Some("file"),
        None,
        None,
        None,
        -1,
        Some("path/f.txt"),
        None,
        None,
    ),
    (
        Some("file:/"),
        Some("file"),
        None,
        None,
        None,
        -1,
        Some("/"),
        None,
        None,
    ),
    (
        Some("file:/path"),
        Some("file"),
        None,
        None,
        None,
        -1,
        Some("/path"),
        None,
        None,
    ),
    (
        Some("file:/path/"),
        Some("file"),
        None,
        None,
        None,
        -1,
        Some("/path/"),
        None,
        None,
    ),
    (
        Some("file:/path/f.txt"),
        Some("file"),
        None,
        None,
        None,
        -1,
        Some("/path/f.txt"),
        None,
        None,
    ),
    (
        Some("file://"),
        Some("file"),
        None,
        None,
        None,
        -1,
        None,
        None,
        None,
    ),
    (
        Some("file://server"),
        Some("file"),
        None,
        None,
        Some("server"),
        -1,
        None,
        None,
        None,
    ),
    (
        Some("file://server/"),
        Some("file"),
        None,
        None,
        Some("server"),
        -1,
        Some("/"),
        None,
        None,
    ),
    (
        Some("file://server/f.txt"),
        Some("file"),
        None,
        None,
        Some("server"),
        -1,
        Some("/f.txt"),
        None,
        None,
    ),
    (
        Some("file:///"),
        Some("file"),
        None,
        None,
        None,
        -1,
        Some("/"),
        None,
        None,
    ),
    (
        Some("file:///path"),
        Some("file"),
        None,
        None,
        None,
        -1,
        Some("/path"),
        None,
        None,
    ),
    (
        Some("file:///path/"),
        Some("file"),
        None,
        None,
        None,
        -1,
        Some("/path/"),
        None,
        None,
    ),
    (
        Some("file:///path/f.txt"),
        Some("file"),
        None,
        None,
        None,
        -1,
        Some("/path/f.txt"),
        None,
        None,
    ),
    (
        Some("file:////"),
        Some("file"),
        None,
        None,
        None,
        -1,
        Some("/"),
        None,
        None,
    ),
    (
        Some("file:////path"),
        Some("file"),
        None,
        None,
        None,
        -1,
        Some("/path"),
        None,
        None,
    ),
    (
        Some("file:////path/"),
        Some("file"),
        None,
        None,
        None,
        -1,
        Some("/path/"),
        None,
        None,
    ),
    (
        Some("file:////path/f.txt"),
        Some("file"),
        None,
        None,
        None,
        -1,
        Some("/path/f.txt"),
        None,
        None,
    ),
    (
        Some("path/f.txt"),
        None,
        None,
        None,
        None,
        -1,
        Some("path/f.txt"),
        None,
        None,
    ),
    (
        Some("path:80/f.txt"),
        Some("path"),
        None,
        None,
        None,
        -1,
        Some("80/f.txt"),
        None,
        None,
    ),
    (
        Some("path/f.txt:80"),
        Some("path/f.txt"),
        None,
        None,
        None,
        -1,
        Some("80"),
        None,
        None,
    ),
    (
        Some("/path/f.txt"),
        None,
        None,
        None,
        None,
        -1,
        Some("/path/f.txt"),
        None,
        None,
    ),
    (
        Some("/path:80/f.txt"),
        None,
        None,
        None,
        None,
        -1,
        Some("/path:80/f.txt"),
        None,
        None,
    ),
    (
        Some("/path/f.txt:80"),
        None,
        None,
        None,
        None,
        -1,
        Some("/path/f.txt:80"),
        None,
        None,
    ),
    (
        Some("//server/f.txt"),
        None,
        None,
        None,
        Some("server"),
        -1,
        Some("/f.txt"),
        None,
        None,
    ),
    (
        Some("//server:80/f.txt"),
        None,
        None,
        None,
        Some("server:80"),
        -1,
        Some("/f.txt"),
        None,
        None,
    ),
    (
        Some("//server/f.txt:80"),
        None,
        None,
        None,
        Some("server"),
        -1,
        Some("/f.txt:80"),
        None,
        None,
    ),
    (
        Some("///path/f.txt"),
        None,
        None,
        None,
        None,
        -1,
        Some("/path/f.txt"),
        None,
        None,
    ),
    (
        Some("///path:80/f.txt"),
        None,
        None,
        None,
        None,
        -1,
        Some("/path:80/f.txt"),
        None,
        None,
    ),
    (
        Some("///path/f.txt:80"),
        None,
        None,
        None,
        None,
        -1,
        Some("/path/f.txt:80"),
        None,
        None,
    ),
    (
        Some("////path/f.txt"),
        None,
        None,
        None,
        None,
        -1,
        Some("/path/f.txt"),
        None,
        None,
    ),
    (
        Some("////path:80/f.txt"),
        None,
        None,
        None,
        None,
        -1,
        Some("/path:80/f.txt"),
        None,
        None,
    ),
    (
        Some("////path/f.txt:80"),
        None,
        None,
        None,
        None,
        -1,
        Some("/path/f.txt:80"),
        None,
        None,
    ),
    (
        Some("file:///foo.html?#"),
        Some("file"),
        None,
        None,
        None,
        -1,
        Some("/foo.html"),
        Some(""),
        Some(""),
    ),
    (
        Some("file:///foo.html?q=y#ref"),
        Some("file"),
        None,
        None,
        None,
        -1,
        Some("/foo.html"),
        Some("q=y"),
        Some("ref"),
    ),
];

const NON_SPECIAL_CASES: &[UrlCase] = &[
    (
        Some("git://user:pass@foo:21/bar;par?b#c"),
        Some("git"),
        Some("user"),
        Some("pass"),
        Some("foo"),
        21,
        Some("/bar;par"),
        Some("b"),
        Some("c"),
    ),
    (
        Some("git://host"),
        Some("git"),
        None,
        None,
        Some("host"),
        -1,
        None,
        None,
        None,
    ),
    (
        Some("git://host/a/../b"),
        Some("git"),
        None,
        None,
        Some("host"),
        -1,
        Some("/a/../b"),
        None,
        None,
    ),
    (
        Some("git://host/a b"),
        Some("git"),
        None,
        None,
        Some("host"),
        -1,
        Some("/a b"),
        None,
        None,
    ),
    (
        Some("git://ho\\st/"),
        Some("git"),
        None,
        None,
        Some("ho\\st"),
        -1,
        Some("/"),
        None,
        None,
    ),
    (
        Some("git://@host"),
        Some("git"),
        Some(""),
        None,
        Some("host"),
        -1,
        None,
        None,
        None,
    ),
    (
        Some("git://@"),
        Some("git"),
        Some(""),
        None,
        None,
        -1,
        None,
        None,
        None,
    ),
    (
        Some("git://:80"),
        Some("git"),
        None,
        None,
        None,
        80,
        None,
        None,
        None,
    ),
    (
        Some("git://"),
        Some("git"),
        None,
        None,
        Some(""),
        -1,
        None,
        None,
        None,
    ),
    (
        Some("git:///"),
        Some("git"),
        None,
        None,
        Some(""),
        -1,
        Some("/"),
        None,
        None,
    ),
    (
        Some("git:////"),
        Some("git"),
        None,
        None,
        Some(""),
        -1,
        Some("//"),
        None,
        None,
    ),
    (
        Some("git:/"),
        Some("git"),
        None,
        None,
        None,
        -1,
        Some("/"),
        None,
        None,
    ),
    (
        Some("git:/trailing-space "),
        Some("git"),
        None,
        None,
        None,
        -1,
        Some("/trailing-space"),
        None,
        None,
    ),
];

const NON_SPECIAL_OPAQUE_CASES: &[UrlCase] = &[
    (
        Some("git:"),
        Some("git"),
        None,
        None,
        None,
        -1,
        None,
        None,
        None,
    ),
    (
        Some("git:opaque"),
        Some("git"),
        None,
        None,
        None,
        -1,
        Some("opaque"),
        None,
        None,
    ),
    (
        Some("git:opaque?a=b#c"),
        Some("git"),
        None,
        None,
        None,
        -1,
        Some("opaque"),
        Some("a=b"),
        Some("c"),
    ),
    (
        Some("git: o p a q u e "),
        Some("git"),
        None,
        None,
        None,
        -1,
        Some(" o p a q u e"),
        None,
        None,
    ),
    (
        Some("git:opa\\que"),
        Some("git"),
        None,
        None,
        None,
        -1,
        Some("opa\\que"),
        None,
        None,
    ),
];

const PATH_CASES: &[PathCase] = &[
    (Some(""), None, None),
    (Some(":"), Some(""), None),
    (Some(":/"), Some(""), Some("/")),
    (Some("/"), None, Some("/")),
    (
        Some(" This is \\interesting// \t"),
        None,
        Some("This is \\interesting// \t"),
    ),
    (Some("about:"), Some("about"), None),
    (Some("about:blank"), Some("about"), Some("blank")),
    (Some("  about: blank "), Some("about"), Some(" blank ")),
    (
        Some("javascript :alert(\"He:/l\\l#o?foo\"); "),
        Some("javascript "),
        Some("alert(\"He:/l\\l#o?foo\"); "),
    ),
];

const MAILTO_CASES: &[MailtoCase] = &[
    (
        Some("mailto:foo@gmail.com"),
        Some("mailto"),
        Some("foo@gmail.com"),
        None,
    ),
    (Some("  mailto: to  \t"), Some("mailto"), Some(" to"), None),
    (
        Some("mailto:addr1%2C%20addr2 "),
        Some("mailto"),
        Some("addr1%2C%20addr2"),
        None,
    ),
    (
        Some("Mailto:addr1, addr2 "),
        Some("Mailto"),
        Some("addr1, addr2"),
        None,
    ),
    (
        Some("mailto:addr1:addr2 "),
        Some("mailto"),
        Some("addr1:addr2"),
        None,
    ),
    (
        Some("mailto:?to=addr1,addr2"),
        Some("mailto"),
        None,
        Some("to=addr1,addr2"),
    ),
    (
        Some("mailto:?to=addr1%2C%20addr2"),
        Some("mailto"),
        None,
        Some("to=addr1%2C%20addr2"),
    ),
    (
        Some("mailto:addr1?to=addr2"),
        Some("mailto"),
        Some("addr1"),
        Some("to=addr2"),
    ),
    (
        Some("mailto:?body=#foobar#"),
        Some("mailto"),
        None,
        Some("body=#foobar#"),
    ),
    (
        Some("mailto:#?body=#foobar#"),
        Some("mailto"),
        Some("#"),
        Some("body=#foobar#"),
    ),
];

/// `ComponentMatches`: `reference` is `None` when the component must be absent.
fn assert_component(input: &str, reference: Option<&str>, component: Component, what: &str) {
    assert!(
        component.is_valid() || component.len == -1,
        "{what}: -1 is the only allowed negative value for len"
    );
    assert!(component.begin >= 0, "{what}: begin must be non-negative");
    let Some(reference) = reference else {
        assert_eq!(component.len, -1, "{what}: len should be -1");
        return;
    };
    assert!(component.is_valid(), "{what}: component should be valid");
    assert_eq!(
        reference.len(),
        usize::try_from(component.len).unwrap_or(usize::MAX),
        "{what}: lengths do not match"
    );
    assert_eq!(
        component.maybe_as_view_on(input.as_bytes()),
        Some(reference.as_bytes()),
        "{what}: characters do not match"
    );
}

fn expect_invalid_component(component: Component) {
    assert_eq!(component.begin, 0);
    assert_eq!(component.len, -1);
}

/// Checks every component of `parsed` against a row of a URL case table.
/// Columns: input, scheme, username, password, host, port, path, query, ref.
fn check_url_case(expected: &UrlCase, parsed: &Parsed, input: &str) {
    let ctx = format!("url: {input:?}");
    assert_component(input, expected.1, parsed.scheme, &ctx);
    assert_component(input, expected.2, parsed.username, &ctx);
    assert_component(input, expected.3, parsed.password, &ctx);
    assert_component(input, expected.4, parsed.host, &ctx);
    assert_eq!(
        expected.5,
        parse_port(input.as_bytes(), &parsed.port),
        "{ctx}"
    );
    assert_component(input, expected.6, parsed.path, &ctx);
    assert_component(input, expected.7, parsed.query, &ctx);
    assert_component(input, expected.8, parsed.r#ref, &ctx);
}

#[test]
fn component_predicates() {
    let invalid = Component::default();
    assert!(!invalid.is_valid());
    assert!(invalid.is_empty());
    assert!(!invalid.is_nonempty());

    let empty = Component::new(3, 0);
    assert!(empty.is_valid());
    assert!(empty.is_empty());
    assert!(!empty.is_nonempty());

    let nonempty = Component::new(3, 1);
    assert!(nonempty.is_valid());
    assert!(!nonempty.is_empty());
    assert!(nonempty.is_nonempty());
}

fn utf16(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

#[test]
fn username_only_userinfo_utf16() {
    let url = utf16("http://a@c:29/d");
    let parsed = parse_standard_url(&url);
    assert_eq!(Component::new(7, 1), parsed.username);
    expect_invalid_component(parsed.password);
    assert_eq!(Component::new(9, 1), parsed.host);
    assert_eq!(29, parse_port(&url, &parsed.port));
    assert_eq!(Component::new(13, 2), parsed.path);
}

#[test]
fn empty_username_userinfo_utf16() {
    let url = utf16("http://@c:29/d");
    let parsed = parse_standard_url(&url);
    assert_eq!(Component::new(7, 0), parsed.username);
    expect_invalid_component(parsed.password);
    assert_eq!(Component::new(8, 1), parsed.host);
    assert_eq!(29, parse_port(&url, &parsed.port));
    assert_eq!(Component::new(12, 2), parsed.path);
}

#[test]
fn parse_authority_does_not_inspect_before_component() {
    let spec = b"@host:29";
    let [username, password, hostname, port_num] =
        parse_authority(spec, &Component::new(1, 7), ParserMode::SpecialUrl);
    expect_invalid_component(username);
    expect_invalid_component(password);
    assert_eq!(Component::new(1, 4), hostname);
    assert_eq!(Component::new(6, 2), port_num);
    assert_eq!(29, parse_port(spec, &port_num));
}

#[test]
fn length_matches_input() {
    let length_cases = [
        "http://user:pass@host:99/foo?bar#baz",
        "",
        "http://user:pass@host:99/foo?bar#",
        "http://user:pass@host:99/foo?bar",
        "http://user:pass@host:99/foo?",
        "http://user:pass@host:99/foo",
        "http://user:pass@host:99/",
        "http://user:pass@host:99",
        "http://user:pass@host:",
        "http://user:pass@host",
        "http://host",
        "http://user@",
        "http:",
    ];
    for case in length_cases {
        let parsed = parse_standard_url(case.as_bytes());
        assert_eq!(
            i32::try_from(case.len()).unwrap_or(-1),
            length(&parsed),
            "{case:?}"
        );
    }
}

#[test]
fn count_characters_before_component() {
    use ComponentType::*;
    let cases: &[(&str, ComponentType, bool, i32)] = &[
        ("http://u:p@h:8/p?q#r", Scheme, true, 0),
        ("http://u:p@h:8/p?q#r", Scheme, false, 0),
        ("http://u:p@h:8/p?q#r", Username, true, 7),
        ("http://u:p@h:8/p?q#r", Username, false, 7),
        ("http://u:p@h:8/p?q#r", Password, true, 9),
        ("http://u:p@h:8/p?q#r", Password, false, 9),
        ("http://u:p@h:8/p?q#r", Host, true, 11),
        ("http://u:p@h:8/p?q#r", Host, false, 11),
        ("http://u:p@h:8/p?q#r", Port, true, 12),
        ("http://u:p@h:8/p?q#r", Port, false, 13),
        ("http://u:p@h:8/p?q#r", Path, false, 14),
        ("http://u:p@h:8/p?q#r", Path, true, 14),
        ("http://u:p@h:8/p?q#r", Query, true, 16),
        ("http://u:p@h:8/p?q#r", Query, false, 17),
        ("http://u:p@h:8/p?q#r", Ref, true, 18),
        ("http://u:p@h:8/p?q#r", Ref, false, 19),
        ("http://u:p@h:8/p?", Ref, true, 17),
        ("http://u:p@h:8/p?q", Ref, true, 18),
        ("http://u:p@h:8/p#r", Query, true, 16),
        ("http://u:p@h:8#r", Path, true, 14),
        ("http://u:p@h/", Port, true, 12),
        ("http://u:p@/", Host, true, 11),
        ("http://u@h/", Password, true, 9),
        ("http://h/", Username, true, 7),
        ("http:", Username, true, 5),
        ("", Scheme, true, 0),
        ("", Ref, true, 0),
        ("file:///c:/foo", Username, true, 7),
        ("file:///c:/foo", Password, true, 7),
        ("file:///c:/foo", Host, true, 7),
        ("file:///c:/foo", Path, true, 7),
        ("", Path, true, 0),
        ("", Query, true, 0),
        ("", Host, true, 0),
        ("", Port, true, 0),
        ("", Username, true, 0),
    ];
    for &(url, component, include_delimiter, expected) in cases {
        let parsed = if url.starts_with('f') {
            parse_file_url(url.as_bytes())
        } else {
            parse_standard_url(url.as_bytes())
        };
        assert_eq!(
            expected,
            count_characters_before(&parsed, component, include_delimiter),
            "{url:?} {component:?} {include_delimiter}"
        );
    }
}

#[test]
fn standard() {
    for case in CASES {
        let input = case.0.expect("every case has an input");
        let parsed = parse_standard_url(input.as_bytes());
        check_url_case(case, &parsed, input);
    }
}

#[test]
fn path_url() {
    for (i, case) in PATH_CASES.iter().enumerate() {
        let url = case.0.expect("every case has an input");
        let parsed = parse_path_url(url.as_bytes(), false);
        assert_component(url, case.1, parsed.scheme, &format!("{i}"));
        assert_component(url, case.2, get_content(&parsed), &format!("{i}"));
        expect_invalid_component(parsed.username);
        expect_invalid_component(parsed.password);
        expect_invalid_component(parsed.host);
        expect_invalid_component(parsed.port);
    }
}

#[test]
fn parse_file_url_cases() {
    for case in FILE_CASES {
        let input = case.0.expect("every case has an input");
        let parsed = parse_file_url(input.as_bytes());
        check_url_case(case, &parsed, input);
        assert!(!parsed.has_opaque_path, "{input:?}");
    }
}

#[test]
fn extract_file_name_cases() {
    let cases: [(&str, Option<&str>); 15] = [
        ("http://www.google.com", None),
        ("http://www.google.com/", Some("")),
        ("http://www.google.com/search", Some("search")),
        ("http://www.google.com/search/", Some("")),
        (
            "http://www.google.com/foo/bar.html?baz=22",
            Some("bar.html"),
        ),
        ("http://www.google.com/foo/bar.html#ref", Some("bar.html")),
        ("http://www.google.com/search/;param", Some("")),
        (
            "http://www.google.com/foo/bar.html;param#ref",
            Some("bar.html"),
        ),
        (
            "http://www.google.com/foo/bar.html;foo;param#ref",
            Some("bar.html"),
        ),
        (
            "http://www.google.com/foo/bar.html?query#ref",
            Some("bar.html"),
        ),
        ("http://www.google.com/foo;/bar.html", Some("bar.html")),
        ("http://www.google.com/foo;/", Some("")),
        ("http://www.google.com/foo;", Some("foo")),
        ("http://www.google.com/;", Some("")),
        ("http://www.google.com/foo;bar;html", Some("foo")),
    ];
    for (url, expected) in cases {
        let parsed = parse_standard_url(url.as_bytes());
        let file_name = extract_file_name(url.as_bytes(), &parsed.path);
        assert_component(url, expected, file_name, url);
    }
}

/// `NthParameterIs`: whether the `parameter`th key/value pair of the query is
/// `expected_key`/`expected_value`. `None` for the key means there is no such pair.
fn nth_parameter_is(url: &str, parameter: usize, expected: Option<(&str, &str)>) -> bool {
    let parsed = parse_standard_url(url.as_bytes());
    let mut query = parsed.query;
    for i in 1..=parameter {
        let Some((key, value)) = extract_query_key_value(url.as_bytes(), &mut query) else {
            return parameter >= i && expected.is_none();
        };
        if i == parameter {
            let Some((expected_key, expected_value)) = expected else {
                return false;
            };
            return key.maybe_as_view_on(url.as_bytes()) == Some(expected_key.as_bytes())
                && value.maybe_as_view_on(url.as_bytes()) == Some(expected_value.as_bytes());
        }
    }
    expected.is_none()
}

#[test]
fn extract_query_key_value_cases() {
    assert!(nth_parameter_is("http://www.google.com", 1, None));

    let a = "http://www.google.com?arg1=1&arg2=2&bar";
    assert!(nth_parameter_is(a, 1, Some(("arg1", "1"))));
    assert!(nth_parameter_is(a, 2, Some(("arg2", "2"))));
    assert!(nth_parameter_is(a, 3, Some(("bar", ""))));
    assert!(nth_parameter_is(a, 4, None));

    let b = "http://www.google.com?foo=bar&";
    assert!(nth_parameter_is(b, 1, Some(("foo", "bar"))));
    assert!(nth_parameter_is(b, 2, None));

    let c = "http://www.google.com?&foo=bar";
    assert!(nth_parameter_is(c, 1, Some(("", ""))));
    assert!(nth_parameter_is(c, 2, Some(("foo", "bar"))));
    assert!(nth_parameter_is(c, 3, None));

    let d = "http://www.google.com?=foo";
    assert!(nth_parameter_is(d, 1, Some(("", "foo"))));
    assert!(nth_parameter_is(d, 2, None));

    let e = "http://www.google.com?foo=";
    assert!(nth_parameter_is(e, 1, Some(("foo", ""))));
    assert!(nth_parameter_is(e, 2, None));

    let f = "http://www.google.com?&&==&=";
    assert!(nth_parameter_is(f, 1, Some(("", ""))));
    assert!(nth_parameter_is(f, 2, Some(("", ""))));
    assert!(nth_parameter_is(f, 3, Some(("", "="))));
    assert!(nth_parameter_is(f, 4, Some(("", ""))));
    assert!(nth_parameter_is(f, 5, None));
}

#[test]
fn mailto_url() {
    for case in MAILTO_CASES {
        let url = case.0.expect("every case has an input");
        let parsed = parse_mailto_url(url.as_bytes());
        assert_component(url, case.1, parsed.scheme, url);
        assert_component(url, case.2, parsed.path, url);
        assert_component(url, case.3, parsed.query, url);
        assert_eq!(PORT_UNSPECIFIED, parse_port(url.as_bytes(), &parsed.port));
        assert!(!parsed.has_opaque_path, "{url:?}");
        expect_invalid_component(parsed.username);
        expect_invalid_component(parsed.password);
        expect_invalid_component(parsed.port);
        expect_invalid_component(parsed.r#ref);
    }
}

#[test]
fn file_system_url() {
    // (input, inner scheme, inner username, inner password, inner host,
    //  inner port, inner path, path, query, ref)
    type FsCase = (&'static str, Str, Str, Str, Str, i32, Str, Str, Str, Str);
    let cases: [FsCase; 6] = [
        (
            "filesystem:http://user:pass@foo:21/temporary/bar;par?b#c",
            Some("http"),
            Some("user"),
            Some("pass"),
            Some("foo"),
            21,
            Some("/temporary"),
            Some("/bar;par"),
            Some("b"),
            Some("c"),
        ),
        (
            "filesystem:https://foo/persistent/bar;par/",
            Some("https"),
            None,
            None,
            Some("foo"),
            -1,
            Some("/persistent"),
            Some("/bar;par/"),
            None,
            None,
        ),
        (
            "filesystem:file:///persistent/bar;par/",
            Some("file"),
            None,
            None,
            None,
            -1,
            Some("/persistent"),
            Some("/bar;par/"),
            None,
            None,
        ),
        (
            "filesystem:file:///persistent/bar;par/?query#ref",
            Some("file"),
            None,
            None,
            None,
            -1,
            Some("/persistent"),
            Some("/bar;par/"),
            Some("query"),
            Some("ref"),
        ),
        (
            "filesystem:file:///persistent",
            Some("file"),
            None,
            None,
            None,
            -1,
            Some("/persistent"),
            Some(""),
            None,
            None,
        ),
        (
            "filesystem:",
            None,
            None,
            None,
            None,
            -1,
            None,
            None,
            None,
            None,
        ),
    ];
    for case in cases {
        let url = case.0;
        let parsed = parse_file_system_url(url.as_bytes());
        assert_component(url, Some("filesystem"), parsed.scheme, url);
        assert_eq!(case.1.is_none(), parsed.inner_parsed().is_none(), "{url:?}");
        if let Some(inner) = parsed.inner_parsed() {
            assert_component(url, case.1, inner.scheme, url);
            assert_component(url, case.2, inner.username, url);
            assert_component(url, case.3, inner.password, url);
            assert_component(url, case.4, inner.host, url);
            assert_eq!(case.5, parse_port(url.as_bytes(), &inner.port), "{url:?}");
            expect_invalid_component(inner.query);
            expect_invalid_component(inner.r#ref);
        }
        assert_component(url, case.7, parsed.path, url);
        assert_component(url, case.8, parsed.query, url);
        assert_component(url, case.9, parsed.r#ref, url);
        assert!(!parsed.has_opaque_path, "{url:?}");
        expect_invalid_component(parsed.username);
        expect_invalid_component(parsed.password);
        expect_invalid_component(parsed.host);
        expect_invalid_component(parsed.port);
    }
}

#[test]
fn non_special() {
    for case in NON_SPECIAL_CASES {
        let input = case.0.expect("every case has an input");
        let parsed = parse_non_special_url(input.as_bytes());
        check_url_case(case, &parsed, input);
        assert!(!parsed.has_opaque_path, "url: {input:?}");
    }
}

#[test]
fn non_special_opaque_path() {
    for case in NON_SPECIAL_OPAQUE_CASES {
        let input = case.0.expect("every case has an input");
        let parsed = parse_non_special_url(input.as_bytes());
        check_url_case(case, &parsed, input);
        assert!(parsed.has_opaque_path, "url: {input:?}");
    }
}
