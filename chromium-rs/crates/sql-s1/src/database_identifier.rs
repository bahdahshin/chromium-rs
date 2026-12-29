// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/common/database/database_identifier.h` and `.cc`.
//!
//! An identifier is the name of an origin's database on disk. The functions take
//! the URL parser as `deps`, as the other `url` ports do. Use
//! `url_parse_s1::Url::default()`.
//!
//! The C++ `std::string` may hold any bytes, so identifiers are `Vec<u8>` and
//! `&[u8]`.

use url_s1::parsed::{PORT_INVALID, PORT_UNSPECIFIED};
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

/// `EscapeIPv6Hostname`: `[::1]` becomes `[__1]`, so that the colons are not in a
/// file name. Other hosts are returned as they are.
fn escape_ipv6_hostname(hostname: &[u8]) -> Vec<u8> {
    // Shortest IPv6 hostname would be "[::1]".
    if hostname.len() < 5 || hostname.first() != Some(&b'[') || hostname.last() != Some(&b']') {
        return hostname.to_vec();
    }
    // Should be canonicalized before it gets this far.
    // i.e. "[::ffff:8190:3426]" not "[::FFFF:129.144.52.38]"
    debug_assert!(hostname
        .iter()
        .all(|byte| b"[]:0123456789abcdef".contains(byte)));
    hostname
        .iter()
        .map(|&byte| if byte == b':' { b'_' } else { byte })
        .collect()
}

/// `UnescapeIPv6Hostname`: the reverse of [`escape_ipv6_hostname`].
fn unescape_ipv6_hostname(hostname: &[u8]) -> Vec<u8> {
    if hostname.len() < 5 || hostname.first() != Some(&b'[') || hostname.last() != Some(&b']') {
        return hostname.to_vec();
    }
    hostname
        .iter()
        .map(|&byte| if byte == b'_' { b':' } else { byte })
        .collect()
}

/// `SchemeIsUnique`: these schemes are always treated as unique origins.
fn scheme_is_unique(scheme: &[u8]) -> bool {
    matches!(scheme, b"about" | b"data" | b"javascript")
}

/// Parses the port of an identifier, which must be written as `StringToInt` and
/// `NumberToString` would write it: no sign, no leading zeros.
fn parse_canonical_port(port_str: &[u8]) -> Option<i32> {
    let text = std::str::from_utf8(port_str).ok()?;
    let port: i32 = text.parse().ok()?;
    const K_MAX_PORT: i32 = 65535;
    if port <= 0 || port > K_MAX_PORT || port.to_string() != text {
        return None;
    }
    Some(port)
}

/// `DatabaseIdentifier`: the parts of an origin that make its identifier.
#[derive(Clone, Debug, PartialEq, Eq)]
struct DatabaseIdentifier {
    scheme: Vec<u8>,
    hostname: Vec<u8>,
    port: i32,
    is_unique: bool,
    is_file: bool,
}

impl Default for DatabaseIdentifier {
    /// The identifier of an origin that is not valid: a unique one.
    fn default() -> Self {
        Self {
            scheme: Vec::new(),
            hostname: Vec::new(),
            port: PORT_UNSPECIFIED,
            is_unique: true,
            is_file: false,
        }
    }
}

impl DatabaseIdentifier {
    /// `UniqueFileIdentifier`: the identifier of the file origin.
    fn unique_file_identifier() -> Self {
        Self::from_parts(Vec::new(), Vec::new(), PORT_UNSPECIFIED, true, true)
    }

    /// `DatabaseIdentifier(scheme, hostname, port, is_unique, is_file)`. The
    /// hostname is lowercased.
    fn from_parts(
        scheme: Vec<u8>,
        hostname: Vec<u8>,
        port: i32,
        is_unique: bool,
        is_file: bool,
    ) -> Self {
        Self {
            scheme,
            hostname: hostname.to_ascii_lowercase(),
            port,
            is_unique,
            is_file,
        }
    }

    /// `CreateFromOrigin`: the identifier of the origin of `origin`.
    fn create_from_origin(origin: &GURL) -> Self {
        if !origin.is_valid()
            || origin.is_empty()
            || !origin.is_standard()
            || scheme_is_unique(&origin.get_scheme())
        {
            return Self::default();
        }

        if origin.scheme_is_file() {
            return Self::unique_file_identifier();
        }

        let port = origin.int_port();
        if port == PORT_INVALID {
            return Self::default();
        }

        Self::from_parts(
            origin.get_scheme(),
            origin.get_host(),
            port,
            false, /* unique */
            false, /* file */
        )
    }

    /// `Parse`: the identifier that `identifier` names. An identifier that is not
    /// valid gives the default, which is a unique origin.
    fn parse<D: UrlFunctions>(deps: &D, identifier: &[u8]) -> Self {
        if !identifier.is_ascii() {
            return Self::default();
        }

        if identifier.windows(2).any(|pair| pair == b"..") {
            return Self::default();
        }

        if identifier
            .iter()
            .any(|&byte| matches!(byte, b'\\' | b'/' | b':' | 0))
        {
            return Self::default();
        }

        let Some(first_underscore) = identifier.iter().position(|&byte| byte == b'_') else {
            return Self::default();
        };
        if first_underscore == 0 {
            return Self::default();
        }

        let Some(last_underscore) = identifier.iter().rposition(|&byte| byte == b'_') else {
            return Self::default();
        };
        if last_underscore == first_underscore || last_underscore + 1 == identifier.len() {
            return Self::default();
        }

        let Some((scheme, _)) = identifier.split_at_checked(first_underscore) else {
            return Self::default();
        };
        if scheme == b"file" {
            return Self::unique_file_identifier();
        }

        // This magical set of schemes is always treated as unique.
        if scheme_is_unique(scheme) {
            return Self::default();
        }

        let Some(port_str) = identifier.get(last_underscore + 1..) else {
            return Self::default();
        };
        let port = if port_str == b"0" {
            PORT_UNSPECIFIED
        } else if port_str == b"00" {
            0
        } else {
            match parse_canonical_port(port_str) {
                Some(port) => port,
                None => return Self::default(),
            }
        };

        let Some(host_text) = identifier.get(first_underscore + 1..last_underscore) else {
            return Self::default();
        };
        let hostname = unescape_ipv6_hostname(host_text);

        let url_text = [scheme, &b"://"[..], hostname.as_slice(), &b"/"[..]].concat();
        let url = GURL::from_bytes(deps, &url_text);
        // If a url doesn't parse cleanly or doesn't round trip, reject it.
        if !url.is_valid() || url.get_scheme() != scheme || url.get_host() != hostname {
            return Self::default();
        }

        // Clear hostname for a non-special URL. This behavior existed before
        // non-special URLs are properly supported, and we're keeping this for
        // compatibility reasons.
        let hostname = if url.is_standard() {
            hostname
        } else {
            Vec::new()
        };

        Self::from_parts(scheme.to_vec(), hostname, port, false, false)
    }

    /// `ToString`: the identifier, as the file name of the database.
    fn to_identifier(&self) -> Vec<u8> {
        if self.is_file {
            return b"file__0".to_vec();
        }
        if self.is_unique {
            return b"__0".to_vec();
        }

        // For historical reasons, the default/unspecified port is encoded as "0". An
        // explicit port 0 is encoded as "00" so that e.g. http://example.com and
        // http://example.com:0 do not collide. (Notably, 0 is on net's list of
        // `kRestrictedPorts`, so this should generally be hard to reach.)
        let port_str = if self.port == PORT_UNSPECIFIED {
            "0".to_owned()
        } else if self.port == 0 {
            "00".to_owned()
        } else {
            self.port.to_string()
        };
        [
            self.scheme.as_slice(),
            &b"_"[..],
            escape_ipv6_hostname(&self.hostname).as_slice(),
            &b"_"[..],
            port_str.as_bytes(),
        ]
        .concat()
    }

    /// `ToOrigin`: the URL of the origin. A unique identifier gives the empty URL.
    fn to_origin<D: UrlFunctions>(&self, deps: &D) -> GURL {
        if self.is_file {
            return GURL::from_bytes(deps, b"file:///");
        }
        if self.is_unique {
            return GURL::default();
        }
        let mut spec = [
            self.scheme.as_slice(),
            &b"://"[..],
            self.hostname.as_slice(),
        ]
        .concat();
        if self.port != PORT_UNSPECIFIED {
            spec.push(b':');
            spec.extend_from_slice(self.port.to_string().as_bytes());
        }
        GURL::from_bytes(deps, &spec)
    }
}

/// `GetIdentifierFromOrigin(const GURL& origin)`: the identifier of the origin of
/// `origin`. A URL that is not a valid origin gives the identifier of a unique
/// origin.
pub fn get_identifier_from_gurl(origin: &GURL) -> Vec<u8> {
    DatabaseIdentifier::create_from_origin(origin).to_identifier()
}

/// `GetIdentifierFromOrigin(const url::Origin& origin)`.
pub fn get_identifier_from_origin<D: UrlFunctions>(deps: &D, origin: &Origin) -> Vec<u8> {
    get_identifier_from_gurl(&origin.get_url(deps))
}

/// `GetOriginFromIdentifier`: the origin that `identifier` names.
pub fn get_origin_from_identifier<D: UrlFunctions>(deps: &D, identifier: &[u8]) -> Origin {
    Origin::create(deps, &get_origin_url_from_identifier(deps, identifier))
}

/// `GetOriginURLFromIdentifier`: the URL of the origin that `identifier` names. An
/// identifier that is not valid gives the empty URL.
pub fn get_origin_url_from_identifier<D: UrlFunctions>(deps: &D, identifier: &[u8]) -> GURL {
    DatabaseIdentifier::parse(deps, identifier).to_origin(deps)
}

/// `IsValidOriginIdentifier`: whether `identifier` names an origin.
pub fn is_valid_origin_identifier<D: UrlFunctions>(deps: &D, identifier: &[u8]) -> bool {
    get_origin_url_from_identifier(deps, identifier).is_valid()
}

#[cfg(test)]
mod tests {
    use super::*;
    use third_party_api::icu::Idna;
    use url_parse_s1::Url;

    /// Encodes one label with punycode, as RFC 3492 describes it.
    fn punycode_encode(input: &[char]) -> String {
        const BASE: u32 = 36;
        const T_MIN: u32 = 1;
        const T_MAX: u32 = 26;
        const SKEW: u32 = 38;
        const DAMP: u32 = 700;
        const INITIAL_BIAS: u32 = 72;
        const INITIAL_N: u32 = 128;

        fn digit(value: u32) -> char {
            if value < 26 {
                char::from(b'a' + value as u8)
            } else {
                char::from(b'0' + (value - 26) as u8)
            }
        }

        fn adapt(delta: u32, num_points: u32, first_time: bool) -> u32 {
            let mut delta = if first_time { delta / DAMP } else { delta / 2 };
            delta += delta / num_points;
            let mut k = 0;
            while delta > ((BASE - T_MIN) * T_MAX) / 2 {
                delta /= BASE - T_MIN;
                k += BASE;
            }
            k + (BASE - T_MIN + 1) * delta / (delta + SKEW)
        }

        let mut output: String = input.iter().filter(|c| c.is_ascii()).collect();
        let basic = output.len() as u32;
        let mut handled = basic;
        if basic > 0 {
            output.push('-');
        }
        let mut n = INITIAL_N;
        let mut delta: u32 = 0;
        let mut bias = INITIAL_BIAS;
        let total = input.len() as u32;
        while handled < total {
            let m = input
                .iter()
                .map(|&c| c as u32)
                .filter(|&c| c >= n)
                .min()
                .unwrap_or(n);
            delta += (m - n) * (handled + 1);
            n = m;
            for &c in input {
                let c = c as u32;
                if c < n {
                    delta += 1;
                }
                if c == n {
                    let mut q = delta;
                    let mut k = BASE;
                    loop {
                        let t = if k <= bias {
                            T_MIN
                        } else if k >= bias + T_MAX {
                            T_MAX
                        } else {
                            k - bias
                        };
                        if q < t {
                            break;
                        }
                        output.push(digit(t + (q - t) % (BASE - t)));
                        q = (q - t) / (BASE - t);
                        k += BASE;
                    }
                    output.push(digit(q));
                    bias = adapt(delta, handled + 1, handled == basic);
                    delta = 0;
                    handled += 1;
                }
            }
            delta += 1;
            n += 1;
        }
        output
    }

    /// An IDNA that encodes each non-ASCII label with punycode. ICU is not ported,
    /// and the full UTS #46 mapping is not done. Labels that are ASCII are kept.
    struct PunycodeIdna;

    impl Idna for PunycodeIdna {
        fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
            let text: String = char::decode_utf16(host.iter().copied())
                .collect::<Result<String, _>>()
                .ok()?;
            let labels: Vec<String> = text
                .split('.')
                .map(|label| {
                    if label.is_ascii() {
                        label.to_owned()
                    } else {
                        let chars: Vec<char> = label.to_lowercase().chars().collect();
                        format!("xn--{}", punycode_encode(&chars))
                    }
                })
                .collect();
            Some(labels.join(".").encode_utf16().collect())
        }
    }

    static IDNA: PunycodeIdna = PunycodeIdna;

    /// The URL parser that the tests use.
    fn deps() -> Url<'static> {
        Url::with_idna(&IDNA)
    }

    fn gurl(spec: &[u8]) -> GURL {
        GURL::from_bytes(&deps(), spec)
    }

    fn origin_of(url: &GURL) -> Origin {
        Origin::create(&deps(), url)
    }

    fn identifier_of(origin_url: &GURL) -> Vec<u8> {
        get_identifier_from_gurl(origin_url)
    }

    #[test]
    fn create_identifier_from_origin() {
        let cases: [(&[u8], &str); 26] = [
            (b"http://google.com", "http_google.com_0"),
            (b"http://google.com:80", "http_google.com_0"),
            (b"http://google.com:0", "http_google.com_00"),
            (b"http://google.com:443", "http_google.com_443"),
            (b"http://google.com:65535", "http_google.com_65535"),
            (b"https://www.google.com", "https_www.google.com_0"),
            (b"https://www.google.com:443", "https_www.google.com_0"),
            (b"https://www.google.com:0", "https_www.google.com_00"),
            (b"https://www.google.com:80", "https_www.google.com_80"),
            (b"http://foo_bar_baz.org", "http_foo_bar_baz.org_0"),
            (b"http://foo_bar_baz.org:0", "http_foo_bar_baz.org_00"),
            (
                b"http://nondefaultport.net:8001",
                "http_nondefaultport.net_8001",
            ),
            (b"http://invalidportnumber.org:70000", "__0"),
            (b"http://invalidportnumber.org:-6", "__0"),
            (
                b"http://%E2%98%83.unicode.com",
                "http_xn--n3h.unicode.com_0",
            ),
            (
                b"http://\xe2\x98\x83.unicode.com",
                "http_xn--n3h.unicode.com_0",
            ),
            (
                b"http://\xf0\x9f\x92\xa9.unicode.com",
                "http_xn--ls8h.unicode.com_0",
            ),
            (b"file:///", "file__0"),
            (b"data:", "__0"),
            (b"about:blank", "__0"),
            (b"non-standard://foobar.com", "__0"),
            (b"http://[::1]", "http_[__1]_0"),
            (b"http://[::1]:8080", "http_[__1]_8080"),
            (b"http://[::1]:0", "http_[__1]_00"),
            (
                b"http://[3ffe:2a00:100:7031::1]",
                "http_[3ffe_2a00_100_7031__1]_0",
            ),
            (b"http://[::ffff:8190:3426]", "http_[__ffff_8190_3426]_0"),
        ];
        for (origin_text, expected_identifier) in cases {
            let origin_url = gurl(origin_text);
            let origin = origin_of(&origin_url);
            assert_eq!(
                identifier_of(&origin_url),
                expected_identifier.as_bytes(),
                "origin {origin_text:?}"
            );
            let identifier = get_identifier_from_origin(&deps(), &origin);
            assert_eq!(identifier, expected_identifier.as_bytes());
            if !origin.opaque() {
                assert!(is_valid_origin_identifier(&deps(), &identifier));
                assert_eq!(origin, get_origin_from_identifier(&deps(), &identifier));
            }
        }
    }

    #[test]
    fn create_identifier_all_host_chars() {
        // Each case is a hostname, its identifier, and whether the identifier
        // round trips back to the origin.
        let cases: [(&[u8], &[u8], bool); 98] = [
            (b"x\x1Fx", b"__0", false),
            (b"x\x20x", b"http_x%20x_0", false),
            (b"x\x21x", b"http_x!x_0", false),
            (b"x\x22x", b"http_x\"x_0", false),
            (b"x\x23x", b"http_x_0", false),
            (b"x\x24x", b"http_x$x_0", false),
            (b"x\x25x", b"__0", false),
            (b"x\x26x", b"http_x&x_0", false),
            (b"x\x27x", b"http_x'x_0", false),
            (b"x\x28x", b"http_x(x_0", false),
            (b"x\x29x", b"http_x)x_0", false),
            (b"x\x2ax", b"http_x%2ax_0", false),
            (b"x\x2bx", b"http_x+x_0", false),
            (b"x\x2cx", b"http_x,x_0", false),
            (b"x\x2dx", b"http_x-x_0", true),
            (b"x\x2ex", b"http_x.x_0", true),
            (b"x\x2fx", b"http_x_0", false),
            (b"x\x30x", b"http_x0x_0", true),
            (b"x\x31x", b"http_x1x_0", true),
            (b"x\x32x", b"http_x2x_0", true),
            (b"x\x33x", b"http_x3x_0", true),
            (b"x\x34x", b"http_x4x_0", true),
            (b"x\x35x", b"http_x5x_0", true),
            (b"x\x36x", b"http_x6x_0", true),
            (b"x\x37x", b"http_x7x_0", true),
            (b"x\x38x", b"http_x8x_0", true),
            (b"x\x39x", b"http_x9x_0", true),
            (b"x\x3ax", b"__0", false),
            (b"x\x3bx", b"http_x;x_0", false),
            (b"x\x3cx", b"__0", false),
            (b"x\x3dx", b"http_x=x_0", false),
            (b"x\x3ex", b"__0", false),
            (b"x\x3fx", b"http_x_0", false),
            (b"x\x40x", b"http_x_0", false),
            (b"x\x41x", b"http_xax_0", true),
            (b"x\x42x", b"http_xbx_0", true),
            (b"x\x43x", b"http_xcx_0", true),
            (b"x\x44x", b"http_xdx_0", true),
            (b"x\x45x", b"http_xex_0", true),
            (b"x\x46x", b"http_xfx_0", true),
            (b"x\x47x", b"http_xgx_0", true),
            (b"x\x48x", b"http_xhx_0", true),
            (b"x\x49x", b"http_xix_0", true),
            (b"x\x4ax", b"http_xjx_0", true),
            (b"x\x4bx", b"http_xkx_0", true),
            (b"x\x4cx", b"http_xlx_0", true),
            (b"x\x4dx", b"http_xmx_0", true),
            (b"x\x4ex", b"http_xnx_0", true),
            (b"x\x4fx", b"http_xox_0", true),
            (b"x\x50x", b"http_xpx_0", true),
            (b"x\x51x", b"http_xqx_0", true),
            (b"x\x52x", b"http_xrx_0", true),
            (b"x\x53x", b"http_xsx_0", true),
            (b"x\x54x", b"http_xtx_0", true),
            (b"x\x55x", b"http_xux_0", true),
            (b"x\x56x", b"http_xvx_0", true),
            (b"x\x57x", b"http_xwx_0", true),
            (b"x\x58x", b"http_xxx_0", true),
            (b"x\x59x", b"http_xyx_0", true),
            (b"x\x5ax", b"http_xzx_0", true),
            (b"x\x5bx", b"__0", false),
            (b"x\x5cx", b"http_x_0", false),
            (b"x\x5dx", b"__0", false),
            (b"x\x5ex", b"__0", false),
            (b"x\x5fx", b"http_x_x_0", true),
            (b"x\x60x", b"http_x`x_0", false),
            (b"x\x61x", b"http_xax_0", true),
            (b"x\x62x", b"http_xbx_0", true),
            (b"x\x63x", b"http_xcx_0", true),
            (b"x\x64x", b"http_xdx_0", true),
            (b"x\x65x", b"http_xex_0", true),
            (b"x\x66x", b"http_xfx_0", true),
            (b"x\x67x", b"http_xgx_0", true),
            (b"x\x68x", b"http_xhx_0", true),
            (b"x\x69x", b"http_xix_0", true),
            (b"x\x6ax", b"http_xjx_0", true),
            (b"x\x6bx", b"http_xkx_0", true),
            (b"x\x6cx", b"http_xlx_0", true),
            (b"x\x6dx", b"http_xmx_0", true),
            (b"x\x6ex", b"http_xnx_0", true),
            (b"x\x6fx", b"http_xox_0", true),
            (b"x\x70x", b"http_xpx_0", true),
            (b"x\x71x", b"http_xqx_0", true),
            (b"x\x72x", b"http_xrx_0", true),
            (b"x\x73x", b"http_xsx_0", true),
            (b"x\x74x", b"http_xtx_0", true),
            (b"x\x75x", b"http_xux_0", true),
            (b"x\x76x", b"http_xvx_0", true),
            (b"x\x77x", b"http_xwx_0", true),
            (b"x\x78x", b"http_xxx_0", true),
            (b"x\x79x", b"http_xyx_0", true),
            (b"x\x7ax", b"http_xzx_0", true),
            (b"x\x7bx", b"http_x{x_0", false),
            (b"x\x7cx", b"__0", false),
            (b"x\x7dx", b"http_x}x_0", false),
            (b"x\x7ex", b"http_x~x_0", false),
            (b"x\x7fx", b"__0", false),
            (b"x\x80x", b"__0", false),
        ];
        for (index, (hostname, expected, should_round_trip)) in cases.iter().enumerate() {
            let hostname = [&b"http://"[..], *hostname].concat();
            let origin_url = gurl(&hostname);
            let origin = origin_of(&origin_url);
            assert_eq!(identifier_of(&origin_url), *expected, "test case {index}");
            assert_eq!(
                get_identifier_from_origin(&deps(), &origin),
                *expected,
                "test case {index}"
            );
            assert_eq!(
                identifier_of(&origin_url),
                get_identifier_from_origin(&deps(), &origin)
            );
            if *should_round_trip {
                assert_eq!(
                    get_origin_url_from_identifier(&deps(), &identifier_of(&origin_url)),
                    origin_url
                );
                assert_eq!(
                    get_origin_from_identifier(
                        &deps(),
                        &get_identifier_from_origin(&deps(), &origin)
                    ),
                    origin
                );
            }
        }
    }

    #[test]
    fn extract_origin_data_from_identifier() {
        let valid_cases: [(&[u8], &str); 19] = [
            (b"http_google.com_0", "http://google.com"),
            (b"http_google.com_00", "http://google.com:0"),
            (b"https_google.com_0", "https://google.com"),
            (b"https_google.com_00", "https://google.com:0"),
            (b"ftp_google.com_0", "ftp://google.com"),
            (b"unknown_google.com_0", "unknown://"),
            (
                b"http_nondefaultport.net_8001",
                "http://nondefaultport.net:8001",
            ),
            (b"file__0", "file:///"),
            (b"http_foo_bar_baz.org_0", "http://foo_bar_baz.org"),
            (b"http_xn--n3h.unicode.com_0", "http://xn--n3h.unicode.com"),
            (b"http_dot.com_0", "http://dot.com"),
            (b"http_escaped=fun.com_0", "http://escaped=fun.com"),
            (b"http_escaped%20fun.com_0", "http://escaped%20fun.com"),
            (b"http_escaped%2Afun.com_0", "http://escaped%2afun.com"),
            (b"http_[__1]_8080", "http://[::1]:8080"),
            (b"http_[__1]_00", "http://[::1]:0"),
            (
                b"http_[3ffe_2a00_100_7031__1]_0",
                "http://[3ffe:2a00:100:7031::1]",
            ),
            (b"http_[__ffff_8190_3426]_0", "http://[::ffff:8190:3426]"),
            (b"__0", ""),
        ];
        for (identifier, expected_origin) in valid_cases {
            let expected = if expected_origin.is_empty() {
                GURL::default()
            } else {
                gurl(expected_origin.as_bytes())
            };
            let actual_origin = get_origin_url_from_identifier(&deps(), identifier);
            assert_eq!(
                actual_origin,
                expected,
                "test case {}",
                String::from_utf8_lossy(identifier)
            );
        }

        let bogus_components: [&[u8]; 21] = [
            b"",
            b"_",
            b"__",
            &b"\x00"[..1],
            &b"http_\x00_0"[..8],
            b"ht\x7ctp_badscheme.com_0",
            b"http_unescaped_percent_%.com_0",
            b"http_port_too_big.net_75000",
            b"http_port_too_small.net_-25",
            b"http_shouldbeescaped\x7c.com_0",
            b"http_latin1\x8a.org_8001",
            b"http_\xe2\x98\x83.unicode.com_0",
            b"http_dot%252ecom_0",
            b"HtTp_NonCanonicalRepresenTation_0",
            b"http_non_ascii.\xa1.com_0",
            b"http_not_canonical_escape%3d_0",
            b"http_bytes_after_port_0abcd",
            b"http_google.com_000",
            b"http_google.com_080",
            b"http_google.com_+80",
            b"http_google.com_-0",
        ];
        for bogus_component in bogus_components {
            let actual_origin = get_origin_url_from_identifier(&deps(), bogus_component);
            assert_eq!(
                actual_origin,
                gurl(b"null"),
                "test case {:?}",
                bogus_component
            );
        }
    }

    #[test]
    fn origin_identifiers() {
        let file_origin_url = gurl(b"file:///").deprecated_get_origin_as_url(&deps());
        let http_origin_url = gurl(b"http://bar/").deprecated_get_origin_as_url(&deps());
        let file_origin = origin_of(&file_origin_url);
        let http_origin = origin_of(&http_origin_url);

        let file_round_trip =
            get_origin_url_from_identifier(&deps(), &identifier_of(&file_origin_url));
        assert_eq!(file_origin_url, file_round_trip);
        let http_round_trip =
            get_origin_url_from_identifier(&deps(), &identifier_of(&http_origin_url));
        assert_eq!(http_origin_url, http_round_trip);

        let file_origin_round_trip =
            get_origin_from_identifier(&deps(), &get_identifier_from_origin(&deps(), &file_origin));
        assert_eq!(file_origin, file_origin_round_trip);
        let http_origin_round_trip =
            get_origin_from_identifier(&deps(), &get_identifier_from_origin(&deps(), &http_origin));
        assert_eq!(http_origin, http_origin_round_trip);
    }

    #[test]
    fn is_valid_origin_identifier_cases() {
        let cases: [(bool, &[u8]); 10] = [
            (true, b"http_bar_0"),
            (true, b"http_bar_00"),
            (false, b""),
            (false, b"bad..id"),
            (false, b"bad/id"),
            (false, b"bad\\id"),
            (false, b"http_bad:0_2"),
            (false, b"http_bar_000"),
            (false, b"http_bar_080"),
            (false, b"bad\0id"),
        ];
        for (expected, id) in cases {
            assert_eq!(
                expected,
                is_valid_origin_identifier(&deps(), id),
                "id {id:?}"
            );
        }
    }
}
