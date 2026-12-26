// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tables of `net/http/http_response_headers_unittest.cc`, converted by a
//! script.

use super::super::ValidationType;

/// `kMimeTypeTests`: headers, type, has type, charset, has charset, the whole value.
pub type MimeTypeTestsCase = (
    &'static [u8],
    &'static [u8],
    bool,
    &'static [u8],
    bool,
    &'static [u8],
);
pub const MIME_TYPE_TESTS: &[MimeTypeTestsCase] = &[
    (b"HTTP/1.1 200 OK\nContent-type: text/html\n",
     b"text/html",
     true,
     b"",
     false,
     b"text/html"),
    (b"HTTP/1.1 200 OK\nContent-type: text/html\nContent-type: text/html\n",
     b"text/html",
     true,
     b"",
     false,
     b"text/html, text/html"),
    (b"HTTP/1.1 200 OK\nContent-type: text/plain\nContent-type: text/html\nContent-type: text/plain\nContent-type: text/html\n",
     b"text/html",
     true,
     b"",
     false,
     b"text/plain, text/html, text/plain, text/html"),
    (b"HTTP/1.1 200 OK\nContent-type: text/html\nContent-type: text/html; charset=ISO-8859-1\n",
     b"text/html",
     true,
     b"iso-8859-1",
     true,
     b"text/html, text/html; charset=ISO-8859-1"),
    (b"HTTP/1.1 200 OK\nContent-type: text/html\nContent-type: text/html; charset=\"ISO-8859-1\"\n",
     b"text/html",
     true,
     b"iso-8859-1",
     true,
     b"text/html, text/html; charset=\"ISO-8859-1\""),
    (b"HTTP/1.1 200 OK\nContent-type: text/html;charset=utf-8\nContent-type: text/html\n",
     b"text/html",
     true,
     b"utf-8",
     true,
     b"text/html;charset=utf-8, text/html"),
    (b"HTTP/1.1 200 OK\nContent-type: text/html;charset='utf-8'\nContent-type: text/html\n",
     b"text/html",
     true,
     b"'utf-8'",
     true,
     b"text/html;charset='utf-8', text/html"),
    (b"HTTP/1.1 200 OK\nContent-type: text/html;charset=utf-8\nContent-type: text/html;charset=iso-8859-1\n",
     b"text/html",
     true,
     b"iso-8859-1",
     true,
     b"text/html;charset=utf-8, text/html;charset=iso-8859-1"),
    (b"HTTP/1.1 200 OK\nContent-type: text/plain;charset=utf-8\nContent-type: text/html\n",
     b"text/html",
     true,
     b"",
     false,
     b"text/plain;charset=utf-8, text/html"),
    (b"HTTP/1.1 200 OK\nContent-type: \n",
     b"",
     false,
     b"",
     false,
     b""),
    (b"HTTP/1.1 200 OK\nContent-type: text/html;charset=\n",
     b"text/html",
     true,
     b"",
     false,
     b"text/html;charset="),
    (b"HTTP/1.1 200 OK\nContent-type: text/html;charset=utf-8; charset=iso-8859-1\n",
     b"text/html",
     true,
     b"utf-8",
     true,
     b"text/html;charset=utf-8; charset=iso-8859-1"),
    (b"HTTP/1.1 200 OK\nContent-type: text/html; foo=utf-8; charset=iso-8859-1\n",
     b"text/html",
     true,
     b"iso-8859-1",
     true,
     b"text/html; foo=utf-8; charset=iso-8859-1"),
    (b"HTTP/1.1 200 OK\nContent-type: text/html ; charset=utf-8 ; bar=iso-8859-1\n",
     b"text/html",
     true,
     b"utf-8",
     true,
     b"text/html ; charset=utf-8 ; bar=iso-8859-1"),
    (b"HTTP/1.1 200 OK\nContent-type: text/html ; charset=\"utf-8,text/plain\" ;\n",
     b"text/html",
     true,
     b"utf-8,text/plain",
     true,
     b"text/html ; charset=\"utf-8,text/plain\" ;"),
    (b"HTTP/1.1 200 OK\nContent-type: text/html ; charset= \"utf-8\" ;\n",
     b"text/html",
     true,
     b"utf-8",
     true,
     b"text/html ; charset= \"utf-8\" ;"),
    (b"HTTP/1.1 200 OK\nContent-type: text/html (html)\n",
     b"text/html",
     true,
     b"",
     false,
     b"text/html (html)"),
    (b"HTTP/1.1 200 OK\nContent-type: text/html; char=\n",
     b"text/html",
     true,
     b"",
     false,
     b"text/html; char="),
    (b"HTTP/1.1 200 OK\nContent-type: texthtml\n",
     b"",
     false,
     b"",
     false,
     b"texthtml"),
    (b"HTTP/1.1 200 OK\nContent-type: */*\n",
     b"",
     false,
     b"",
     false,
     b"*/*"),
    (b"HTTP/1.1 200 OK\nContent-Type: text/javascript;charset=windows-1252;\"\nContent-Type: \\\"\nContent-Type: x/x\n",
     b"text/javascript",
     true,
     b"windows-1252",
     true,
     b"text/javascript;charset=windows-1252;\", \\\", x/x"),
    (b"HTTP/1.1 200 OK\nContent-Type: x/x;\"\nContent-Type: x/y;\\\"\nContent-Type: text/javascript;charset=windows-1252;\"\nContent-Type: text/javascript\n",
     b"text/javascript",
     true,
     b"",
     false,
     b"x/x;\", x/y;\\\", text/javascript;charset=windows-1252;\", text/javascript"),
    (b"HTTP/1.1 200 OK\nContent-Type: text/javascript;charset=windows-1252;\",\\\",x/x\n",
     b"text/javascript",
     true,
     b"windows-1252",
     true,
     b"text/javascript;charset=windows-1252;\",\\\",x/x"),
    (b"HTTP/1.1 200 OK\nContent-Type: x/x;\",x/y;\\\",text/javascript;charset=windows-1252;\",text/javascript\n",
     b"text/javascript",
     true,
     b"",
     false,
     b"x/x;\",x/y;\\\",text/javascript;charset=windows-1252;\",text/javascript"),
];

/// `kRequiresValidationTests`: headers, validation.
pub type RequiresValidationTestsCase = (&'static [u8], ValidationType);
pub const REQUIRES_VALIDATION_TESTS: &[RequiresValidationTestsCase] = &[
    (b"HTTP/1.1 200 OK\n\n",
     ValidationType::Synchronous),
    (b"HTTP/1.1 200 OK\n\n",
     ValidationType::Synchronous),
    (b"HTTP/1.1 200 OK\ncache-control: max-age=10000\n\n",
     ValidationType::None),
    (b"HTTP/1.1 200 OK\ndate: Wed, 28 Nov 2007 00:40:11 GMT\nexpires: Wed, 28 Nov 2007 01:00:00 GMT\n\n",
     ValidationType::None),
    (b"HTTP/1.1 200 OK\ndate: Wed, 28 Nov 2007 00:40:11 GMT\nexpires: Wed, 28 Nov 2007 00:00:00 GMT\n\n",
     ValidationType::Synchronous),
    (b"HTTP/1.1 200 OK\ndate: Wed, 28 Nov 2007 00:40:11 GMT\nexpires: Wed, 28 Nov 2007 00:00:00 GMT\ncache-control: max-age=10000\n\n",
     ValidationType::None),
    (b"HTTP/1.1 200 OK\ndate: Wed, 28 Nov 2007 00:40:11 GMT\nlast-modified: Wed, 27 Nov 2007 08:00:00 GMT\n\n",
     ValidationType::None),
    (b"HTTP/1.1 203 Non-Authoritative Information\ndate: Wed, 28 Nov 2007 00:40:11 GMT\nlast-modified: Wed, 27 Nov 2007 08:00:00 GMT\n\n",
     ValidationType::None),
    (b"HTTP/1.1 206 Partial Content\ndate: Wed, 28 Nov 2007 00:40:11 GMT\nlast-modified: Wed, 27 Nov 2007 08:00:00 GMT\n\n",
     ValidationType::None),
    (b"HTTP/1.1 200 OK\ndate: Wed, 28 Nov 2007 00:40:11 GMT\nlast-modified: Tue, 27 Nov 2007 08:00:00 GMT\nexpires: 0\n\n",
     ValidationType::Synchronous),
    (b"HTTP/1.1 200 OK\ndate: Wed, 28 Nov 2007 00:40:11 GMT\nlast-modified: Tue, 27 Nov 2007 08:00:00 GMT\nexpires:  0 \n\n",
     ValidationType::Synchronous),
    (b"HTTP/1.1 200 OK\ndate: Wed, 28 Nov 2007 00:40:11 GMT\nlast-modified: Tue, 27 Nov 2007 08:00:00 GMT\nexpires: banana \n\n",
     ValidationType::None),
    (b"HTTP/1.1 200 OK\ndate: Wed, 28 Nov 2007 00:40:11 GMT\nlast-modified: Wed, 28 Nov 2007 00:40:10 GMT\n\n",
     ValidationType::Synchronous),
    (b"HTTP/1.1 203 Non-Authoritative Information\ndate: Wed, 28 Nov 2007 00:40:11 GMT\nlast-modified: Wed, 28 Nov 2007 00:40:10 GMT\n\n",
     ValidationType::Synchronous),
    (b"HTTP/1.1 206 Partial Content\ndate: Wed, 28 Nov 2007 00:40:11 GMT\nlast-modified: Wed, 28 Nov 2007 00:40:10 GMT\n\n",
     ValidationType::Synchronous),
    (b"HTTP/1.1 301 Moved Permanently\n\n",
     ValidationType::None),
    (b"HTTP/1.1 308 Permanent Redirect\n\n",
     ValidationType::None),
    (b"HTTP/1.1 300 Multiple Choices\nCache-Control: no-cache\n\n",
     ValidationType::Synchronous),
    (b"HTTP/1.1 410 Gone\n\n",
     ValidationType::None),
    (b"HTTP/1.1 302 Found\n\n",
     ValidationType::Synchronous),
    (b"HTTP/1.1 302 Found\ncache-control: max-age=10000\n\n",
     ValidationType::None),
    (b"HTTP/1.1 200 OK\ndate: Wed, 28 Nov 2007 00:40:11 GMT\nexpires: Wed, 28 Nov 2007 00:20:11 GMT\ncache-control: max-age=10000\n\n",
     ValidationType::None),
    (b"HTTP/1.1 200 OK\ndate: Wed, 28 Nov 2007 00:40:11 GMT\nexpires: Wed, 29 Nov 2007 00:40:11 GMT\ncache-control: no-store,private,no-cache=\"foo\"\n\n",
     ValidationType::Synchronous),
    (b"HTTP/1.1 200 OK\ndate: Wed, 28 Nov 2007 00:40:11 GMT\nlast-modified: Wed, 27 Nov 2007 08:00:00 GMT\npragma: no-cache\n\n",
     ValidationType::Synchronous),
    (b"HTTP/1.1 200 OK\ndate: Wed, 28 Nov 2007 00:40:11 GMT\ncache-control: max-age=300\n\n",
     ValidationType::Synchronous),
    (b"HTTP/1.1 200 OK\ndate: Wed, 28 Nov 2007 00:40:11 GMT\ncache-control: max-age=300, stale-while-revalidate=3600\n\n",
     ValidationType::Asynchronous),
    (b"HTTP/1.1 200 OK\ndate: Wed, 28 Nov 2007 00:40:11 GMT\ncache-control: max-age=300, stale-while-revalidate=5\n\n",
     ValidationType::Synchronous),
    (b"HTTP/1.1 200 OK\ndate: Wed, 28 Nov 2007 00:40:11 GMT\ncache-control: max-age=0, stale-while-revalidate=360\n\n",
     ValidationType::Asynchronous),
    (b"HTTP/1.1 200 OK\ndate: Wed, 28 Nov 2007 00:40:11 GMT\ncache-control: no-cache, stale-while-revalidate=360\n\n",
     ValidationType::Synchronous),
    (b"HTTP/1.1 200 OK\ndate: Wed, 28 Nov 2007 00:40:11 GMT\ncache-control: max-age=3600, stale-while-revalidate=3600\n\n",
     ValidationType::None),
    (b"HTTP/1.1 200 OK\ndate: Wed, 28 Nov 2007 00:40:11 GMT\ncache-control: must-revalidate, max-age=300, stale-while-revalidate=3600\n\n",
     ValidationType::Synchronous),
    (b"HTTP/1.1 200 OK\ndate: Wed, 28 Nov 2007 00:40:11 GMT\ncache-control: must-revalidate, max-age=300, stale-while-revalidate=3600\n\n",
     ValidationType::Synchronous),
    (b"HTTP/1.1 200 OK\ndate: Wed, 28 Nov 2007 00:40:11 GMT\ncache-control: stale-while-revalidate=30, must-revalidate\n\n",
     ValidationType::Synchronous),
];

/// `kUpdateTests`: original, new, expected.
pub type UpdateTestsCase = (&'static [u8], &'static [u8], &'static [u8]);
pub const UPDATE_TESTS: &[UpdateTestsCase] = &[
    (b"HTTP/1.1 200 OK\n",
     b"HTTP/1/1 304 Not Modified\nconnection: keep-alive\nCache-control: max-age=10000\n",
     b"HTTP/1.1 200 OK\nCache-control: max-age=10000\n"),
    (b"HTTP/1.1 200 OK\nFoo: 1\nCache-control: private\n",
     b"HTTP/1/1 304 Not Modified\nconnection: keep-alive\nCache-control: max-age=10000\n",
     b"HTTP/1.1 200 OK\nCache-control: max-age=10000\nFoo: 1\n"),
    (b"HTTP/1.1 200 OK\nFoo: 1\nCache-control: private\n",
     b"HTTP/1/1 304 Not Modified\nconnection: keep-alive\nCache-CONTROL: max-age=10000\n",
     b"HTTP/1.1 200 OK\nCache-CONTROL: max-age=10000\nFoo: 1\n"),
    (b"HTTP/1.1 200 OK\nContent-Length: 450\n",
     b"HTTP/1/1 304 Not Modified\nconnection: keep-alive\nCache-control:      max-age=10001   \n",
     b"HTTP/1.1 200 OK\nCache-control: max-age=10001\nContent-Length: 450\n"),
    (b"HTTP/1.1 200 OK\nX-Frame-Options: DENY\n",
     b"HTTP/1/1 304 Not Modified\nX-Frame-Options: ALLOW\n",
     b"HTTP/1.1 200 OK\nX-Frame-Options: DENY\n"),
    (b"HTTP/1.1 200 OK\nX-WebKit-CSP: default-src 'none'\n",
     b"HTTP/1/1 304 Not Modified\nX-WebKit-CSP: default-src *\n",
     b"HTTP/1.1 200 OK\nX-WebKit-CSP: default-src 'none'\n"),
    (b"HTTP/1.1 200 OK\nX-XSS-Protection: 1\n",
     b"HTTP/1/1 304 Not Modified\nX-XSS-Protection: 0\n",
     b"HTTP/1.1 200 OK\nX-XSS-Protection: 1\n"),
    (b"HTTP/1.1 200 OK\n",
     b"HTTP/1/1 304 Not Modified\nX-Content-Type-Options: nosniff\n",
     b"HTTP/1.1 200 OK\n"),
    (b"HTTP/1.1 200 OK\nContent-Encoding: identity\nContent-Length: 100\nContent-Type: text/html\nContent-Security-Policy: default-src 'none'\n",
     b"HTTP/1/1 304 Not Modified\nContent-Encoding: gzip\nContent-Length: 200\nContent-Type: text/xml\nContent-Security-Policy: default-src 'self'\n",
     b"HTTP/1.1 200 OK\nContent-Security-Policy: default-src 'self'\nContent-Encoding: identity\nContent-Length: 100\nContent-Type: text/html\n"),
    (b"HTTP/1.1 200 OK\nContent-Location: /example_page.html\n",
     b"HTTP/1/1 304 Not Modified\nContent-Location: /not_example_page.html\n",
     b"HTTP/1.1 200 OK\nContent-Location: /example_page.html\n"),
];

/// `kEnumerateHeaderTests`: headers, expected lines.
pub type EnumerateHeaderTestsCase = (&'static [u8], &'static [u8]);
pub const ENUMERATE_HEADER_TESTS: &[EnumerateHeaderTestsCase] = &[
    (b"HTTP/1.1 200 OK\n", b""),
    (b"HTTP/1.1 200 OK\nFoo: 1\n", b"Foo: 1\n"),
    (
        b"HTTP/1.1 200 OK\nFoo: 1\nBar: 2\nFoo: 3\n",
        b"Foo: 1\nBar: 2\nFoo: 3\n",
    ),
    (b"HTTP/1.1 200 OK\nFoo: 1, 2, 3\n", b"Foo: 1, 2, 3\n"),
    (
        b"HTTP/1.1 200 OK\nFoo: ,, 1,, 2, 3,, \n",
        b"Foo: ,, 1,, 2, 3,,\n",
    ),
];

/// `kIsRedirectTests`: headers, location, is redirect.
pub type IsRedirectTestsCase = (&'static [u8], &'static [u8], bool);
pub const IS_REDIRECT_TESTS: &[IsRedirectTestsCase] = &[
    (b"HTTP/1.1 200 OK\n", b"", false),
    (
        b"HTTP/1.1 301 Moved\nLocation: http://foopy/\n",
        b"http://foopy/",
        true,
    ),
    (b"HTTP/1.1 301 Moved\nLocation: \t \n", b"", false),
    (
        b"HTTP/1.1 301 Moved\nLocation: http://foo/\nLocation: http://bar/\n",
        b"http://foo/",
        true,
    ),
    (
        b"HTTP/1.1 301 Moved\nLocation: \nLocation: http://bar/\n",
        b"http://bar/",
        true,
    ),
    (
        b"HTTP/1.1 301 Moved\nLocation: http://foo/bar,baz.html\n",
        b"http://foo/bar,baz.html",
        true,
    ),
    (
        b"HTTP/1.1 301 Moved\nLocation: http://foo/bar?key=\xe4\xf6\xfc\n",
        b"http://foo/bar?key=%E4%F6%FC",
        true,
    ),
    (
        b"HTTP/1.1 301 Moved\nLocation: http://foo/bar?key=\x81^\xd8\xbf\n",
        b"http://foo/bar?key=%81^%D8%BF",
        true,
    ),
    (
        b"HTTP/1.1 301 Moved\nLocation: http://foo/bar?key=\x82@\xbd\xc4\n",
        b"http://foo/bar?key=%82@%BD%C4",
        true,
    ),
    (
        b"HTTP/1.1 301 Moved\nLocation: http://foo/bar?key=\x83\\\x82]\xcb\xd7\n",
        b"http://foo/bar?key=%83\\%82]%CB%D7",
        true,
    ),
];

/// `kHasStorageAccessTetryTests`: headers, expected origin, result.
pub type HasStorageAccessTetryTestsCase = (&'static [u8], Option<&'static [u8]>, bool);
pub const STORAGE_ACCESS_RETRY_TESTS: &[HasStorageAccessTetryTestsCase] = &[
    (b"HTTP/1.1 200 OK\nActivate-Storage-Access: retry; allowed-origin=\"https://example.com:123\"\n",
     None,
     false),
    (b"HTTP/1.1 200 OK\nActivate-Storage-Access: retry; allowed-origin=*\n",
     None,
     true),
    (b"HTTP/1.1 200 OK\nActivate-Storage-Access: retry\n",
     None,
     false),
    (b"HTTP/1.1 200 OK\nActivate-Storage-Access: retry\n",
     Some(b"https://example.com"),
     false),
    (b"HTTP/1.1 200 OK\nActivate-Storage-Access: retry, allowed-origin:\"https://example.com:123\"\n",
     Some(b"https://example.com:123"),
     false),
    (b"HTTP/1.1 200 OK\nActivate-Storage-Access: retry; frobnify=\"https://example.com:123\"\n",
     Some(b"https://example.com:123"),
     false),
    (b"HTTP/1.1 200 OK\nActivate-Storage-Access: retry; frobnify=*; allowed-origin=\"https://example.com:123\"\n",
     Some(b"https://example.com:123"),
     true),
    (b"HTTP/1.1 200 OK\nActivate-Storage-Access: retry; allowed-origin=\"https://example.com:123\"\n",
     Some(b"https://example.com:123"),
     true),
    (b"HTTP/1.1 200 OK\nActivate-Storage-Access: retry; allowed-origin=\"https://example.com\"\n",
     Some(b"https://example.com:123"),
     false),
    (b"HTTP/1.1 200 OK\nActivate-Storage-Access: foo, retry; allowed-origin=*, bar\n",
     Some(b"https://example.com"),
     false),
    (b"HTTP/1.1 200 OK\nActivate-Storage-Access: foo\nActivate-Storage-Access: retry; allowed-origin=*, bar\n",
     Some(b"https://example.com"),
     false),
];

/// `kContentLengthTests`: headers, length.
pub type ContentLengthTestsCase = (&'static [u8], Option<i64>);
pub const CONTENT_LENGTH_TESTS: &[ContentLengthTestsCase] = &[
    (b"HTTP/1.1 200 OK\n", None),
    (b"HTTP/1.1 200 OK\nContent-Length: 0\n", Some(0)),
    (b"HTTP/1.1 200 OK\nContent-Length: 10\n", Some(10)),
    (b"HTTP/1.1 200 OK\nContent-Length: \n", None),
    (b"HTTP/1.1 200 OK\nContent-Length: abc\n", None),
    (b"HTTP/1.1 200 OK\nContent-Length: -10\n", None),
    (b"HTTP/1.1 200 OK\nContent-Length:  +10\n", None),
    (b"HTTP/1.1 200 OK\nContent-Length: 23xb5\n", None),
    (b"HTTP/1.1 200 OK\nContent-Length: 0xA\n", None),
    (b"HTTP/1.1 200 OK\nContent-Length: 010\n", Some(10)),
    (
        b"HTTP/1.1 200 OK\nContent-Length: 40000000000000000000\n",
        None,
    ),
    (b"HTTP/1.1 200 OK\nContent-Length:       10\n", Some(10)),
    (b"HTTP/1.1 200 OK\nContent-Length: 10  \n", Some(10)),
    (b"HTTP/1.1 200 OK\nContent-Length: \t10\n", Some(10)),
    (b"HTTP/1.1 200 OK\nContent-Length: \x0b10\n", None),
    (b"HTTP/1.1 200 OK\nContent-Length: \x0c10\n", None),
    (b"HTTP/1.1 200 OK\ncOnTeNt-LENgth: 33\n", Some(33)),
    (b"HTTP/1.1 200 OK\nContent-Length: 34\r\n", None),
];

/// `kGetInt64HeaderValueTests`: headers, value.
pub type GetInt64HeaderValueTestsCase = (&'static [u8], Option<i64>);
pub const INT64_HEADER_TESTS: &[GetInt64HeaderValueTestsCase] = &[
    (b"HTTP/1.1 200 OK\n", None),
    (b"HTTP/1.1 200 OK\nNot-Header: 10\n", None),
    (b"HTTP/1.1 200 OK\nHeader: 0\n", Some(0)),
    (b"HTTP/1.1 200 OK\nHeader: 10\n", Some(10)),
    (b"HTTP/1.1 200 OK\nHeader: \n", None),
    (b"HTTP/1.1 200 OK\nHeader: abc\n", None),
    (b"HTTP/1.1 200 OK\nHeader: -10\n", None),
    (b"HTTP/1.1 200 OK\nHeader:  +10\n", None),
    (b"HTTP/1.1 200 OK\nHeader: 23xb5\n", None),
    (b"HTTP/1.1 200 OK\nHeader: 0xA\n", None),
    (b"HTTP/1.1 200 OK\nHeader: 010\n", Some(10)),
    (b"HTTP/1.1 200 OK\nHeader: 40000000000000000000\n", None),
    (b"HTTP/1.1 200 OK\nHeader:       10\n", Some(10)),
    (b"HTTP/1.1 200 OK\nHeader: 10  \n", Some(10)),
    (b"HTTP/1.1 200 OK\nHeader: \t10\n", Some(10)),
    (b"HTTP/1.1 200 OK\nHeader: \x0b10\n", None),
    (b"HTTP/1.1 200 OK\nHeader: \x0c10\n", None),
    (b"HTTP/1.1 200 OK\nhEaDeR: 33\n", Some(33)),
    (b"HTTP/1.1 200 OK\nHeader: 34\r\n", None),
    (b"HTTP/1.1 200 OK\nBar: 1\nHeader: 34\nFoo: 10\n", Some(34)),
    (
        b"HTTP/1.1 200 OK\nHeader: 1\nHeader: 2\nHeader: 3\n",
        Some(1),
    ),
    (b"HTTP/1.1 200 OK\nHeader: 1, 2, 3\n", Some(1)),
];

/// `kContentRangeTests`: headers, result, first, last, size.
pub type ContentRangeTestsCase = (&'static [u8], bool, i64, i64, i64);
pub const CONTENT_RANGE_TESTS: &[ContentRangeTestsCase] = &[
    (b"HTTP/1.1 206 Partial Content", false, -1, -1, -1),
    (
        b"HTTP/1.1 206 Partial Content\nContent-Range:",
        false,
        -1,
        -1,
        -1,
    ),
    (
        b"HTTP/1.1 206 Partial Content\nContent-Range: bytes 0-50/51",
        true,
        0,
        50,
        51,
    ),
    (
        b"HTTP/1.1 206 Partial Content\nContent-Range: bytes 50-0/51",
        false,
        -1,
        -1,
        -1,
    ),
    (
        b"HTTP/1.1 416 Requested range not satisfiable\nContent-Range: bytes */*",
        false,
        -1,
        -1,
        -1,
    ),
    (
        b"HTTP/1.1 206 Partial Content\nContent-Range: bytes 0-50/*",
        false,
        -1,
        -1,
        -1,
    ),
];

/// `kKeepAliveTests`: headers, keep alive.
pub type KeepAliveTestsCase = (&'static [u8], bool);
pub const KEEP_ALIVE_TESTS: &[KeepAliveTestsCase] = &[
    (b"HTTP/0.9 200 OK", false),
    (b"HTTP/0.9 200 OK\nconnection: keep-alive\n", true),
    (b"HTTP/1.1 200 OK\n", true),
    (b"HTTP/1.0 200 OK\n", false),
    (b"HTTP/1.0 200 OK\nconnection: close\n", false),
    (b"HTTP/1.0 200 OK\nconnection: keep-alive\n", true),
    (b"HTTP/1.0 200 OK\nconnection: kEeP-AliVe\n", true),
    (b"HTTP/1.0 200 OK\nconnection: keep-aliveX\n", false),
    (b"HTTP/1.1 200 OK\nconnection: close\n", false),
    (b"HTTP/1.1 200 OK\nconnection: keep-alive\n", true),
    (b"HTTP/1.0 200 OK\nproxy-connection: close\n", false),
    (b"HTTP/1.0 200 OK\nproxy-connection: keep-alive\n", true),
    (b"HTTP/1.1 200 OK\nproxy-connection: close\n", false),
    (b"HTTP/1.1 200 OK\nproxy-connection: keep-alive\n", true),
    (b"HTTP/1.1 200 OK\nConnection: Upgrade, close\n", false),
    (b"HTTP/1.1 200 OK\nConnection: Upgrade, keep-alive\n", true),
    (
        b"HTTP/1.1 200 OK\nConnection: Upgrade\nConnection: close\n",
        false,
    ),
    (
        b"HTTP/1.1 200 OK\nConnection: Upgrade\nConnection: keep-alive\n",
        true,
    ),
    (b"HTTP/1.1 200 OK\nConnection: close, Upgrade\n", false),
    (b"HTTP/1.1 200 OK\nConnection: keep-alive, Upgrade\n", true),
    (
        b"HTTP/1.1 200 OK\nConnection: Upgrade\nProxy-Connection: close\n",
        false,
    ),
    (
        b"HTTP/1.1 200 OK\nConnection: Upgrade\nProxy-Connection: keep-alive\n",
        true,
    ),
    (
        b"HTTP/1.1 200 OK\nConnection: close\nConnection: keep-alive\n",
        false,
    ),
    (
        b"HTTP/1.1 200 OK\nConnection: keep-alive\nConnection: close\n",
        true,
    ),
    (
        b"HTTP/1.0 200 OK\nConnection: close\nConnection: keep-alive\n",
        false,
    ),
    (
        b"HTTP/1.0 200 OK\nConnection: keep-alive\nConnection: close\n",
        true,
    ),
    (
        b"HTTP/1.0 200 OK\nProxy-Connection: keep-alive\nConnection: close\n",
        false,
    ),
    (
        b"HTTP/1.1 200 OK\nProxy-Connection: close\nConnection: keep-alive\n",
        true,
    ),
    (
        b"HTTP/1.1 200 OK\nProxy-Connection: close\nConnection: Transfer-Encoding\n",
        false,
    ),
];

/// `kStrongValidatorsTest`: headers, result.
pub type StrongValidatorsTestCase = (&'static [u8], bool);
pub const STRONG_VALIDATORS_TESTS: &[StrongValidatorsTestCase] = &[
    (b"HTTP/0.9 200 OK",
     false),
    (b"HTTP/1.0 200 OK\nDate: Wed, 28 Nov 2007 01:40:10 GMT\nLast-Modified: Wed, 28 Nov 2007 00:40:10 GMT\nETag: \"foo\"\n",
     false),
    (b"HTTP/1.1 200 OK\nDate: Wed, 28 Nov 2007 01:40:10 GMT\nLast-Modified: Wed, 28 Nov 2007 00:40:10 GMT\nETag: \"foo\"\n",
     true),
    (b"HTTP/1.1 200 OK\nDate: Wed, 28 Nov 2007 00:41:10 GMT\nLast-Modified: Wed, 28 Nov 2007 00:40:10 GMT\n",
     true),
    (b"HTTP/1.1 200 OK\nDate: Wed, 28 Nov 2007 00:41:09 GMT\nLast-Modified: Wed, 28 Nov 2007 00:40:10 GMT\n",
     false),
    (b"HTTP/1.1 200 OK\nETag: \"foo\"\n",
     true),
    (b"HTTP/1.1 200 OK\netag: \"w/foo\"\n",
     true),
    (b"HTTP/1.1 200 OK\netag: w/\"foo\"\n",
     false),
    (b"HTTP/1.1 200 OK\netag:    W  /   \"foo\"\n",
     false),
];

/// `kRemoveHeaderTests`: original, name, expected.
pub type RemoveHeaderTestsCase = (&'static [u8], &'static [u8], &'static [u8]);
pub const REMOVE_HEADER_TESTS: &[RemoveHeaderTestsCase] = &[
    (b"HTTP/1.1 200 OK\nconnection: keep-alive\nCache-control: max-age=10000\nContent-Length: 450\n",
     b"Content-Length",
     b"HTTP/1.1 200 OK\nconnection: keep-alive\nCache-control: max-age=10000\n"),
    (b"HTTP/1.1 200 OK\nconnection: keep-alive  \nContent-Length  : 450  \nCache-control: max-age=10000\n",
     b"Content-Length",
     b"HTTP/1.1 200 OK\nconnection: keep-alive\nCache-control: max-age=10000\n"),
];

/// `kRemoveHeadersTests`: original, names, expected.
pub type RemoveHeadersTestsCase = (&'static [u8], &'static [&'static [u8]], &'static [u8]);
pub const REMOVE_HEADERS_TESTS: &[RemoveHeadersTestsCase] = &[
    (b"HTTP/1.1 200 OK\nconnection: keep-alive\nCache-control: max-age=10000\nContent-Length: 450\n",
     &[b"Content-Length", b"CACHE-control"],
     b"HTTP/1.1 200 OK\nconnection: keep-alive\n"),
    (b"HTTP/1.1 200 OK\nconnection: keep-alive\nContent-Length: 450\n",
     &[b"foo", b"bar"],
     b"HTTP/1.1 200 OK\nconnection: keep-alive\nContent-Length: 450\n"),
    (b"HTTP/1.1 404 Kinda not OK\nconnection: keep-alive  \n",
     &[],
     b"HTTP/1.1 404 Kinda not OK\nconnection: keep-alive\n"),
];

/// `kRemoveIndividualHeaderTests`: original, name, value, expected.
pub type RemoveIndividualHeaderTestsCase =
    (&'static [u8], &'static [u8], &'static [u8], &'static [u8]);
pub const REMOVE_INDIVIDUAL_HEADER_TESTS: &[RemoveIndividualHeaderTestsCase] = &[
    (b"HTTP/1.1 200 OK\nconnection: keep-alive\nCache-control: max-age=10000\nContent-Length: 450\n",
     b"Content-Length",
     b"450",
     b"HTTP/1.1 200 OK\nconnection: keep-alive\nCache-control: max-age=10000\n"),
    (b"HTTP/1.1 200 OK\nconnection: keep-alive  \nContent-Length  : 450  \nCache-control: max-age=10000\n",
     b"Content-Length",
     b"450",
     b"HTTP/1.1 200 OK\nconnection: keep-alive\nCache-control: max-age=10000\n"),
    (b"HTTP/1.1 200 OK\nconnection: keep-alive  \nContent-Length: 450\nCache-control: max-age=10000\n",
     b"Content-Length",
     b"999",
     b"HTTP/1.1 200 OK\nconnection: keep-alive\nContent-Length: 450\nCache-control: max-age=10000\n"),
    (b"HTTP/1.1 200 OK\nconnection: keep-alive  \nFoo: bar, baz\nFoo: bar\nCache-control: max-age=10000\n",
     b"Foo",
     b"bar, baz",
     b"HTTP/1.1 200 OK\nconnection: keep-alive\nFoo: bar\nCache-control: max-age=10000\n"),
    (b"HTTP/1.1 200 OK\nconnection: keep-alive  \nFoo: bar, baz\nCache-control: max-age=10000\n",
     b"Foo",
     b"baz",
     b"HTTP/1.1 200 OK\nconnection: keep-alive\nFoo: bar, baz\nCache-control: max-age=10000\n"),
];

/// `kReplaceStatusTests`: original, status, expected.
pub type ReplaceStatusTestsCase = (&'static [u8], &'static [u8], &'static [u8]);
pub const REPLACE_STATUS_TESTS: &[ReplaceStatusTestsCase] = &[
    (b"HTTP/1.1 206 Partial Content\nconnection: keep-alive\nCache-control: max-age=10000\nContent-Length: 450\n",
     b"HTTP/1.1 200 OK",
     b"HTTP/1.1 200 OK\nconnection: keep-alive\nCache-control: max-age=10000\nContent-Length: 450\n"),
    (b"HTTP/1.1 200 OK\nconnection: keep-alive\n",
     b"HTTP/1.1 304 Not Modified",
     b"HTTP/1.1 304 Not Modified\nconnection: keep-alive\n"),
    (b"HTTP/1.1 200 OK\nconnection: keep-alive  \nContent-Length  : 450   \nCache-control: max-age=10000\n",
     b"HTTP/1//1 304 Not Modified",
     b"HTTP/1.0 304 Not Modified\nconnection: keep-alive\nContent-Length: 450\nCache-control: max-age=10000\n"),
];

/// `kUpdateRangeTests`: original, expected, expected with a new status line.
pub type UpdateRangeTestsCase = (&'static [u8], &'static [u8], &'static [u8]);
pub const UPDATE_RANGE_TESTS: &[UpdateRangeTestsCase] = &[
    (
        b"HTTP/1.1 200 OK\nContent-Length: 450\n",
        b"HTTP/1.1 200 OK\nContent-Range: bytes 3-5/450\nContent-Length: 3\n",
        b"HTTP/1.1 206 Partial Content\nContent-Range: bytes 3-5/450\nContent-Length: 3\n",
    ),
    (
        b"HTTP/1.1 200 OK\nContent-Length: 5\n",
        b"HTTP/1.1 200 OK\nContent-Range: bytes 3-5/5\nContent-Length: 3\n",
        b"HTTP/1.1 206 Partial Content\nContent-Range: bytes 3-5/5\nContent-Length: 3\n",
    ),
];

/// `kMaxAgeTests`: text, seconds.
pub type MaxAgeTestsCase = (&'static [u8], Option<i64>);
pub const MAX_AGE_TESTS: &[MaxAgeTestsCase] = &[
    (b" 1 ", Some(1)),
    (b"-1", None),
    (b"--1", None),
    (b"2s", None),
    (b"3 days", None),
    (b"'4'", None),
    (b"\"5\"", None),
    (b"0x6", None),
    (b"7F", None),
    (b"010", Some(10)),
    (b"9223372036853", Some(9223372036853)),
    (b"9223372036854", Some(9223372036854)),
    (b"9223372036855", Some(9223372036854)),
    (b"9223372036854775806", Some(9223372036854)),
    (b"9223372036854775807", Some(9223372036854)),
    (b"20000000000000000000", Some(9223372036854)),
];

/// `kGetCurrentAgeTests`: headers, request, response and current time, age.
pub type GetCurrentAgeTestsCase = (
    &'static [u8],
    &'static [u8],
    &'static [u8],
    &'static [u8],
    i64,
);
pub const CURRENT_AGE_TESTS: &[GetCurrentAgeTestsCase] = &[
    (
        b"HTTP/1.1 200 OK\nAge: 2",
        b"Fri, 20 Jan 2011 10:40:08 GMT",
        b"Fri, 20 Jan 2011 10:40:12 GMT",
        b"Fri, 20 Jan 2011 10:40:14 GMT",
        8,
    ),
    (
        b"HTTP/1.1 200 OK\nDate: Fri, 20 Jan 2011 10:40:10 GMT\n",
        b"Fri, 20 Jan 2011 10:40:08 GMT",
        b"Fri, 20 Jan 2011 10:40:12 GMT",
        b"Fri, 20 Jan 2011 10:40:14 GMT",
        6,
    ),
    (
        b"HTTP/1.1 200 OK\nDate: Fri, 20 Jan 2011 10:40:14 GMT\nAge: 2\n",
        b"Fri, 20 Jan 2011 10:40:08 GMT",
        b"Fri, 20 Jan 2011 10:40:12 GMT",
        b"Fri, 20 Jan 2011 10:40:14 GMT",
        8,
    ),
    (
        b"HTTP/1.1 200 OK\nDate: Fri, 20 Jan 2011 10:40:14 GMT\n",
        b"Fri, 20 Jan 2011 10:40:08 GMT",
        b"Fri, 20 Jan 2011 10:40:12 GMT",
        b"Fri, 20 Jan 2011 10:40:14 GMT",
        6,
    ),
    (
        b"HTTP/1.1 200 OK\nDate: Fri, 20 Jan 2011 10:40:07 GMT\nAge: 0\n",
        b"Fri, 20 Jan 2011 10:40:08 GMT",
        b"Fri, 20 Jan 2011 10:40:12 GMT",
        b"Fri, 20 Jan 2011 10:40:14 GMT",
        7,
    ),
];

/// `kBuilderStatusLineTests`: status, status line, code, text.
pub type BuilderStatusLineTestsCase = (&'static [u8], &'static [u8], i64, &'static [u8]);
pub const BUILDER_STATUS_LINE_TESTS: &[BuilderStatusLineTestsCase] = &[
    (b"200 OK", b"HTTP/1.1 200 OK", 200, b"OK"),
    (b"200", b"HTTP/1.1 200", 200, b""),
    (b"", b"HTTP/1.1 200", 200, b""),
    (b" ", b"HTTP/1.1 200", 200, b""),
    (
        b"    204       No content   ",
        b"HTTP/1.1 204 No content",
        204,
        b"No content",
    ),
    (
        b"204   \t  No  content \t ",
        b"HTTP/1.1 204 \t  No  content \t",
        204,
        b"\t  No  content \t",
    ),
    (b"426Smush", b"HTTP/1.1 426 Smush", 426, b"Smush"),
    (
        b"501\tStatus\t",
        b"HTTP/1.1 501 \tStatus\t",
        501,
        b"\tStatus\t",
    ),
    (b"0 Zero", b"HTTP/1.1 0 Zero", 0, b"Zero"),
    (
        b"20230904 Monday",
        b"HTTP/1.1 20230904 Monday",
        20230904,
        b"Monday",
    ),
    (
        b"9123456789 Overflow",
        b"HTTP/1.1 9123456789 Overflow",
        2147483647,
        b"Overflow",
    ),
];

/// `kBuilderHeadersTests`: headers, expected.
pub type BuilderHeadersTestsCase = (&'static [(&'static [u8], &'static [u8])], &'static [u8]);
pub const BUILDER_HEADERS_TESTS: &[BuilderHeadersTestsCase] = &[
    (
        &[(b"Content-Type", b"text/html")],
        b"HTTP/1.1 200\nContent-Type: text/html\n",
    ),
    (
        &[
            (b"Content-Type", b"text/html"),
            (b"Content-Length", b"6"),
            (b"Set-Cookie", b"a=1"),
        ],
        b"HTTP/1.1 200\nContent-Type: text/html\nContent-Length: 6\nSet-Cookie: a=1\n",
    ),
    (&[(b"Pragma", b"")], b"HTTP/1.1 200\nPragma: \n"),
    (
        &[(b"Cache-Control", b"no-cache, no-store")],
        b"HTTP/1.1 200\nCache-Control: no-cache, no-store\n",
    ),
    (
        &[(b"X-Commas", b"   ,  ,    ")],
        b"HTTP/1.1 200\nX-Commas: ,  ,\n",
    ),
    (
        &[(b"Pragma", b"     no-cache   ")],
        b"HTTP/1.1 200\nPragma: no-cache\n",
    ),
    (
        &[(b"Location", b"   http://example.com/   ")],
        b"HTTP/1.1 200\nLocation: http://example.com/\n",
    ),
];
