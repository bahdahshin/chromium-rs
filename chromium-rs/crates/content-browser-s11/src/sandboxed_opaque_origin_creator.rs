// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/sandboxed_opaque_origin_creator.h` and `.cc`.
//!
//! The C++ takes a `base::PassKey` so that only `RenderFrameHostImpl` and
//! the test can call it. Rust has no PassKey here, so both functions are
//! plain functions, and the callers are not restricted.

use chromium_base::token::UnguessableToken;
use url_s3::origin::Origin;
use url_s3::scheme_host_port::SchemeHostPort;

/// `SandboxedOpaqueOriginCreator::CreateOriginForSandboxedFrame`: an opaque
/// origin with the given nonce and precursor tuple.
pub fn create_origin_for_sandboxed_frame(nonce: UnguessableToken, tuple: SchemeHostPort) -> Origin {
    Origin::create_with_nonce(nonce, tuple)
}

/// `SandboxedOpaqueOriginCreator::CreateOriginForSandboxedFrameForTesting`.
/// Same as [`create_origin_for_sandboxed_frame`].
pub fn create_origin_for_sandboxed_frame_for_testing(
    nonce: UnguessableToken,
    tuple: SchemeHostPort,
) -> Origin {
    Origin::create_with_nonce(nonce, tuple)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::token::{TestRandom, UnguessableToken};
    use std::cell::Cell;
    use url_parse_s1::{gurl, Url};
    use url_s3::origin::Origin;
    use url_s3::scheme_host_port::SchemeHostPort;

    fn token(seed: u64) -> UnguessableToken {
        UnguessableToken::create(&TestRandom(Cell::new(seed)))
    }

    /// The tuple of `url`, as `SchemeHostPort::from_gurl` gives it.
    fn tuple(url: &str) -> SchemeHostPort {
        SchemeHostPort::from_gurl(&Url::default(), &gurl(url))
    }

    #[test]
    fn same_nonce_and_tuple_produce_same_origin() {
        let nonce = token(1);
        let origin1 = create_origin_for_sandboxed_frame_for_testing(nonce, tuple("https://a.com/"));
        let origin2 = create_origin_for_sandboxed_frame_for_testing(nonce, tuple("https://a.com/"));
        assert!(origin1.opaque());
        assert!(origin2.opaque());
        assert_eq!(origin1, origin2);
    }

    #[test]
    fn different_nonces_produce_different_origins() {
        let origin1 =
            create_origin_for_sandboxed_frame_for_testing(token(1), tuple("https://a.com/"));
        let origin2 =
            create_origin_for_sandboxed_frame_for_testing(token(2), tuple("https://a.com/"));
        assert!(origin1.opaque());
        assert!(origin2.opaque());
        assert_ne!(origin1, origin2);
    }

    #[test]
    fn different_tuples_produce_different_origins() {
        let nonce = token(1);
        let origin1 = create_origin_for_sandboxed_frame_for_testing(nonce, tuple("https://a.com/"));
        let origin2 = create_origin_for_sandboxed_frame_for_testing(nonce, tuple("https://b.com/"));
        assert!(origin1.opaque());
        assert!(origin2.opaque());
        assert_ne!(origin1, origin2);
    }

    #[test]
    fn create_opaque_origins_for_various_urls() {
        struct TestCase {
            url: &'static str,
            is_opaque: bool,
        }
        let cases = [
            TestCase {
                url: "http://a.com",
                is_opaque: false,
            },
            TestCase {
                url: "https://a.com",
                is_opaque: false,
            },
            TestCase {
                url: "data:text/html,foo",
                is_opaque: true,
            },
            TestCase {
                url: "about:blank",
                is_opaque: true,
            },
            TestCase {
                url: "about:srcdoc",
                is_opaque: true,
            },
            TestCase {
                url: "blob:https://a.com/foo",
                is_opaque: false,
            },
            TestCase {
                url: "",
                is_opaque: true,
            },
        ];
        for (i, test_case) in cases.iter().enumerate() {
            let nonce = token(i as u64 + 1);
            let creator_origin = Origin::create(&Url::default(), &gurl(test_case.url));
            let origin = create_origin_for_sandboxed_frame_for_testing(
                nonce,
                creator_origin
                    .get_tuple_or_precursor_tuple_if_opaque()
                    .clone(),
            );
            assert!(origin.opaque());
            // The precursor tuple is preserved from the input origin.
            assert_eq!(
                origin.get_tuple_or_precursor_tuple_if_opaque().is_valid(),
                !test_case.is_opaque
            );
        }
    }
}
