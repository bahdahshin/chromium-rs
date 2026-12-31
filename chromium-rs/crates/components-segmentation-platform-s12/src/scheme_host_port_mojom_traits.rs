// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `url/mojom/scheme_host_port_mojom_traits.{h,cc}`.
//!
//! `StructTraits<url::mojom::SchemeHostPortDataView, url::SchemeHostPort>`.
//! The C++ generated serializer calls the traits. Here the mojom struct is a
//! plain Rust struct, so `to_mojom` and `read` are the two directions.
//!
//! The C++ `SchemeHostPort` constructor uses the global IDNA of ICU. Here
//! `read` takes it as `&dyn Idna`, which the caller supplies.

use chromium_mojom::url::mojom::scheme_host_port::SchemeHostPort as MojomSchemeHostPort;
use third_party_api::icu::Idna;
use url_s3::scheme_host_port::SchemeHostPort;

/// `StructTraits<url::mojom::SchemeHostPortDataView, url::SchemeHostPort>`.
pub struct SchemeHostPortTraits;

impl SchemeHostPortTraits {
    /// `StructTraits::scheme`: the scheme bytes.
    pub fn scheme(r: &SchemeHostPort) -> &[u8] {
        r.scheme()
    }

    /// `StructTraits::host`: the host bytes.
    pub fn host(r: &SchemeHostPort) -> &[u8] {
        r.host()
    }

    /// `StructTraits::port`.
    pub fn port(r: &SchemeHostPort) -> u16 {
        r.port()
    }

    /// The write direction. The mojom `string` fields must hold UTF-8, so
    /// `None` is returned when the scheme or the host is not UTF-8.
    pub fn to_mojom(r: &SchemeHostPort) -> Option<MojomSchemeHostPort> {
        Some(MojomSchemeHostPort {
            scheme: String::from_utf8(Self::scheme(r).to_vec()).ok()?,
            host: String::from_utf8(Self::host(r).to_vec()).ok()?,
            port: Self::port(r),
        })
    }

    /// `StructTraits::Read`. Builds the `SchemeHostPort` from the mojom data.
    /// Returns `None` where the C++ returns false: the result is not valid,
    /// and not all of the received values are empty. The C++ writes `*out` in
    /// both cases; the Rust port returns no value for the rejected case.
    pub fn read(data: &MojomSchemeHostPort, idna: &dyn Idna) -> Option<SchemeHostPort> {
        let out = SchemeHostPort::new(
            idna,
            data.scheme.as_bytes(),
            data.host.as_bytes(),
            data.port,
        );
        // Consider it an error if the output SchemeHostPort is not valid, but
        // non-empty values were received over Mojo.
        let all_empty = data.scheme.is_empty() && data.host.is_empty() && data.port == 0;
        if out.is_valid() || all_empty {
            Some(out)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// IDNA for ASCII hosts. None of the test hosts reach it, since they are
    /// all ASCII. Non-ASCII hosts report no conversion.
    struct NoIdna;

    impl Idna for NoIdna {
        fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
            None
        }
    }

    /// `TestRoundTrip`. The C++ serializes through Mojo; here the write and
    /// read directions are applied in turn.
    fn test_round_trip(input: &SchemeHostPort) {
        let mojom = SchemeHostPortTraits::to_mojom(input).expect("UTF-8 input");
        let result = SchemeHostPortTraits::read(&mojom, &NoIdna).expect("read");
        assert_eq!(input, &result);
    }

    /// `SchemeHostPortMojomTraitsTest.RoundTrip`.
    #[test]
    fn round_trip() {
        test_round_trip(&SchemeHostPort::default());
        test_round_trip(&SchemeHostPort::new(&NoIdna, b"http", b"test", 80));
        test_round_trip(&SchemeHostPort::new(&NoIdna, b"https", b"foo.test", 443));
        test_round_trip(&SchemeHostPort::new(&NoIdna, b"file", b"", 0));
    }

    #[test]
    fn read_rejects_invalid_non_empty_data() {
        // A host is required for "http", so the constructed value is invalid
        // while the received scheme is not empty.
        let mojom = MojomSchemeHostPort {
            scheme: "http".to_string(),
            host: String::new(),
            port: 80,
        };
        assert!(SchemeHostPortTraits::read(&mojom, &NoIdna).is_none());
    }

    #[test]
    fn to_mojom_rejects_non_utf8() {
        let value = SchemeHostPort::new_with_policy(
            &NoIdna,
            b"http".to_vec(),
            vec![0xff, b'a'],
            80,
            url_s3::scheme_host_port::ConstructPolicy::AlreadyCanonicalized,
        );
        assert!(SchemeHostPortTraits::to_mojom(&value).is_none());
    }
}
