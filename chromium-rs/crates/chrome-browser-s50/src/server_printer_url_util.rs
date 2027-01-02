// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/webui/ash/settings/pages/printing/server_printer_url_util.{h,cc}`.

use url_parse_s1::Url;
use url_s1::parsed::PORT_UNSPECIFIED;
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;

/// The port of IPP, which `ipp` URLs without an explicit port get.
const IPP_PORT: &[u8] = b"631";

/// `UpdateServerPrinterGURL`: a copy of `gurl` with its scheme replaced by
/// `scheme` (unless it is empty), and with its port set to 631 if
/// `replace_ipp_port` is true.
fn update_server_printer_gurl(gurl: &GURL, scheme: &[u8], replace_ipp_port: bool) -> GURL {
    let mut replacement = Replacements::<u8>::default();
    if !scheme.is_empty() {
        replacement.set_scheme_str(scheme);
    }
    if replace_ipp_port {
        replacement.set_port_str(IPP_PORT);
    }
    gurl.replace_components(&Url::default(), &replacement)
}

/// `HasValidServerPrinterScheme`: true for `http`, `https`, `ipp` and `ipps`.
pub fn has_valid_server_printer_scheme(gurl: &GURL) -> bool {
    gurl.scheme_is_http_or_https() || gurl.scheme_is(b"ipp") || gurl.scheme_is(b"ipps")
}

/// `GenerateServerPrinterUrlWithValidScheme`: parses `url` as a server printer
/// address. An address without a valid scheme is tried as `ipps://`. `ipp` is
/// changed to `http` (with port 631 if the address has no port) and `ipps` to
/// `https`. Returns `None` if the result is not a valid standard URL.
pub fn generate_server_printer_url_with_valid_scheme(url: &[u8]) -> Option<GURL> {
    let mut gurl = GURL::from_bytes(&Url::default(), url);
    if !has_valid_server_printer_scheme(&gurl) {
        // If we're missing a valid scheme, try querying with IPPS first.
        let mut with_scheme = b"ipps://".to_vec();
        with_scheme.extend_from_slice(url);
        gurl = GURL::from_bytes(&Url::default(), &with_scheme);
    }

    if !gurl.is_valid() {
        return None;
    }

    // Replaces IPP/IPPS by HTTP/HTTPS. IPP standard describes protocol built
    // on top of HTTP, so both types of addresses have the same meaning in the
    // context of IPP interface. Moreover, the URL must have HTTP/HTTPS scheme
    // to pass IsStandard() test from GURL library.
    if gurl.scheme_is(b"ipp") {
        gurl = update_server_printer_gurl(&gurl, b"http", false);
        // The default port for IPP is 631. If the schema IPP is replaced by HTTP
        // and the port is not explicitly defined in the URL, the default HTTP
        // port is overwritten with the default IPP port. For IPPS nothing is
        // done, because implementers use the same port for IPPS and HTTPS.
        if gurl.int_port() == PORT_UNSPECIFIED {
            gurl = update_server_printer_gurl(&gurl, b"", true);
        }
    } else if gurl.scheme_is(b"ipps") {
        gurl = update_server_printer_gurl(&gurl, b"https", false);
    }

    // Check validation of the URL address and return `gurl` if valid.
    if gurl.is_standard() {
        Some(gurl)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use url_parse_s1::gurl;

    use super::*;

    #[test]
    fn is_valid_scheme() {
        let gurl1 = gurl("ipp://123.123.11.11:123");
        assert!(has_valid_server_printer_scheme(&gurl1));

        let gurl2 = gurl("http://123.123.11.11:123");
        assert!(has_valid_server_printer_scheme(&gurl2));

        let gurl3 = gurl("ipps://123.123.11.11:123");
        assert!(has_valid_server_printer_scheme(&gurl3));

        let gurl4 = gurl("https://123.123.11.11:123");
        assert!(has_valid_server_printer_scheme(&gurl4));

        // Missing scheme.
        let gurl5 = gurl("123.123.11.11:123");
        assert!(!has_valid_server_printer_scheme(&gurl5));

        // Invalid scheme.
        let gurl6 = gurl("test://123.123.11.11:123");
        assert!(!has_valid_server_printer_scheme(&gurl6));
    }

    #[test]
    fn convert_to_gurl() {
        // Test that a GURL is created with `gurl1` as its source.
        let url1 = b"http://123.123.11.11:631";
        let gurl1 = generate_server_printer_url_with_valid_scheme(url1);
        assert!(gurl1.is_some());
        let gurl1 = gurl1.unwrap_or_default();
        assert_eq!(b"http://123.123.11.11:631/", gurl1.spec());
        assert_eq!(b"http".to_vec(), gurl1.get_scheme());
        assert_eq!(b"631".to_vec(), gurl1.get_port());

        // Test that HTTPS is the default scheme if a scheme is not provided.
        let url2 = b"123.123.11.11:631";
        let gurl2 = generate_server_printer_url_with_valid_scheme(url2);
        assert!(gurl2.is_some());
        let gurl2 = gurl2.unwrap_or_default();
        assert_eq!(b"https".to_vec(), gurl2.get_scheme());
        assert_eq!(b"https://123.123.11.11:631/", gurl2.spec());

        // Test that if a URL has IPP as its scheme, it will create a new GURL with
        // HTTP as its scheme and 631 as its port.
        let url3 = b"ipp://123.123.11.11";
        let gurl3 = generate_server_printer_url_with_valid_scheme(url3);
        assert!(gurl3.is_some());
        let gurl3 = gurl3.unwrap_or_default();
        assert_eq!(b"http".to_vec(), gurl3.get_scheme());
        assert_eq!(b"631".to_vec(), gurl3.get_port());
        assert_eq!(b"http://123.123.11.11:631/", gurl3.spec());

        // Test that if a URL has IPP as its scheme and a specified port, it will
        // create a new GURL with HTTP as the scheme and keeps the same port.
        let url4 = b"ipp://123.123.11.11:321";
        let gurl4 = generate_server_printer_url_with_valid_scheme(url4);
        assert!(gurl4.is_some());
        let gurl4 = gurl4.unwrap_or_default();
        assert_eq!(b"http".to_vec(), gurl4.get_scheme());
        assert_eq!(b"321".to_vec(), gurl4.get_port());
        assert_eq!(b"http://123.123.11.11:321/", gurl4.spec());

        // Test that if a URL has IPPS as its scheme and a specified port, a new GURL
        // is created with the scheme as HTTPS and keeps the same port.
        let url5 = b"ipps://123.123.11.11:555";
        let gurl5 = generate_server_printer_url_with_valid_scheme(url5);
        assert!(gurl5.is_some());
        let gurl5 = gurl5.unwrap_or_default();
        assert_eq!(b"https".to_vec(), gurl5.get_scheme());
        assert_eq!(b"555".to_vec(), gurl5.get_port());
        assert_eq!(b"https://123.123.11.11:555/", gurl5.spec());
    }
}
