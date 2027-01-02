// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/common/quota/padding_key.{h,cc}`.
//!
//! The padding of a response is a number below `PADDING_RANGE`. A random
//! padding is drawn for each response. A stable padding is derived from a
//! process-wide random key with HMAC-SHA256, so that the same response gets the
//! same padding within one browser session.
//!
//! Differences from the C++:
//!
//! - The random bytes come from a [`SecureRandom`] that the caller passes in.
//!   The C++ calls `crypto::RandBytes`.
//! - The HMAC comes from a [`Primitives`] that the caller passes in.
//! - The C++ process-wide static key is a [`OnceLock`] here, which the first
//!   call to [`compute_stable_response_padding`] fills from the `SecureRandom`
//!   it is given. Later calls use that key, whatever `SecureRandom` they get.
//! - The C++ URL and site functions use the URL parser and the public suffix
//!   list of the process. Here the URL parser is `url_parse_s1::Url`, and the
//!   public suffix list is passed in as a [`SuffixSet`].
//! - The response URL and the request method are bytes, as the C++ strings are.

use std::sync::OnceLock;

use chromium_base::time::Time;
use chromium_mojom::services::network::public::mojom::fetch_api::FetchResponseType;
use crypto_s1::hmac::sign_sha256;
use crypto_s1::primitives::Primitives;
use crypto_s1::random::{rand_bytes, rand_bytes_as_array};
use net_base_s1::registry_controlled_domain::SuffixSet;
use net_base_s1::schemeful_site::SchemefulSite;
use net_base_s1::url_util::simplify_url_for_request;
use net_http_s1::http_request_headers::{GET_METHOD, HEAD_METHOD, POST_METHOD};
use third_party_api::crypto::SecureRandom;
use third_party_blink_s3::storage_key::StorageKey;
use url_parse_s1::Url;
use url_s2::gurl::GURL;

/// `kPaddingRange`: the padding is below this value.
const PADDING_RANGE: u64 = 14431 * 1024;

/// The key of [`compute_stable_response_padding`]. It is made once per process.
static STABLE_PADDING_KEY: OnceLock<[u8; 16]> = OnceLock::new();

/// `ShouldPadResponseType`: whether the responses of this type are padded.
pub fn should_pad_response_type(response_type: FetchResponseType) -> bool {
    response_type == FetchResponseType::kOpaque
        || response_type == FetchResponseType::kOpaqueRedirect
}

/// `ComputeRandomResponsePadding`: a padding drawn from `rng`.
pub fn compute_random_response_padding(rng: &dyn SecureRandom) -> i64 {
    let mut raw_random = [0u8; 8];
    rand_bytes(rng, &mut raw_random);
    (u64::from_ne_bytes(raw_random) % PADDING_RANGE) as i64
}

/// `ComputeStableResponsePadding`: a padding that depends only on the storage
/// key, the response URL, the response time, the request method and the side
/// data size. The inputs that are not valid give a random padding instead.
///
/// `graph` is the public suffix list, and `rng` makes the key the first time
/// the function is called.
#[allow(clippy::too_many_arguments)]
pub fn compute_stable_response_padding(
    primitives: &dyn Primitives,
    rng: &dyn SecureRandom,
    graph: &dyn SuffixSet,
    storage_key: &StorageKey,
    response_url: &[u8],
    response_time: Time,
    request_method: &[u8],
    side_data_size: i64,
) -> i64 {
    let padding_key = STABLE_PADDING_KEY.get_or_init(|| rand_bytes_as_array::<16>(rng));

    // Random padding for an invalid time, for a method that is not safelisted,
    // and for a URL that does not parse.
    let epoch = Time::UNIX_EPOCH;
    let method_is_safelisted = request_method == GET_METHOD
        || request_method == HEAD_METHOD
        || request_method == POST_METHOD;
    if response_time <= epoch || !method_is_safelisted {
        return compute_random_response_padding(rng);
    }

    let url_deps = Url::default();
    let url = GURL::from_bytes(&url_deps, response_url);
    if !url.is_valid() {
        return compute_random_response_padding(rng);
    }
    let simplified_url = simplify_url_for_request(&url_deps, &url);
    debug_assert!(simplified_url.is_valid());
    let site = SchemefulSite::from_origin(&url_deps, graph, storage_key.origin());
    let microseconds = (response_time - epoch).in_micros();

    // `StringPrintf("%s-%" PRId64 "-%s-%s-%" PRId64, ...)`.
    let mut key: Vec<u8> = Vec::new();
    key.extend_from_slice(simplified_url.spec());
    key.extend_from_slice(format!("-{microseconds}-").as_bytes());
    key.extend_from_slice(&site.serialize());
    key.push(b'-');
    key.extend_from_slice(request_method);
    key.extend_from_slice(format!("-{side_data_size}").as_bytes());

    let hmac = sign_sha256(primitives, padding_key, &key);
    let head = hmac
        .first_chunk::<8>()
        .map_or(0, |bytes| u64::from_ne_bytes(*bytes));
    (head % PADDING_RANGE) as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;
    use crypto_s1::reference::ReferencePrimitives;
    use net_base_s1::registry_controlled_domain::RuleList;
    use std::cell::Cell;
    use third_party_blink_s3::storage_key::StorageKeyEnv;

    /// A `SecureRandom` that fills every byte with `value`, so that the output
    /// does not depend on how often it is called.
    struct ConstantRandom {
        value: u8,
        calls: Cell<usize>,
    }

    impl SecureRandom for ConstantRandom {
        fn fill(&self, out: &mut [u8]) {
            self.calls.set(self.calls.get() + 1);
            out.fill(self.value);
        }
    }

    fn constant_random(value: u8) -> ConstantRandom {
        ConstantRandom {
            value,
            calls: Cell::new(0),
        }
    }

    fn storage_key() -> StorageKey {
        let deps = Url::default();
        let graph = RuleList::new(&[], &[]);
        let features = FeatureList::default();
        let env = StorageKeyEnv {
            deps: &deps,
            graph: &graph,
            features: &features,
        };
        StorageKey::create_from_string_for_testing(&env, "https://example.com")
    }

    /// The padding of `value` bytes, computed from the reference formula.
    fn expected_random_padding_for_value(value: u8) -> i64 {
        (u64::from_ne_bytes([value; 8]) % PADDING_RANGE) as i64
    }

    #[test]
    fn only_opaque_response_types_are_padded() {
        assert!(should_pad_response_type(FetchResponseType::kOpaque));
        assert!(should_pad_response_type(FetchResponseType::kOpaqueRedirect));
        assert!(!should_pad_response_type(FetchResponseType::kBasic));
        assert!(!should_pad_response_type(FetchResponseType::kCors));
        assert!(!should_pad_response_type(FetchResponseType::kDefault));
        assert!(!should_pad_response_type(FetchResponseType::kError));
    }

    #[test]
    fn random_padding_is_below_the_range() {
        let rng = constant_random(0xff);
        assert_eq!(
            expected_random_padding_for_value(0xff),
            compute_random_response_padding(&rng)
        );
        assert!(compute_random_response_padding(&rng) < PADDING_RANGE as i64);
        assert_eq!(0, compute_random_response_padding(&constant_random(0)));
    }

    #[test]
    fn invalid_inputs_give_the_random_padding() {
        let primitives = ReferencePrimitives;
        let graph = RuleList::new(&[], &[]);
        let key = storage_key();
        let rng = constant_random(0x5a);
        let random = expected_random_padding_for_value(0x5a);
        let time = Time::UNIX_EPOCH + chromium_base::time::TimeDelta::from_secs(1);

        // A time at the epoch.
        let padding = compute_stable_response_padding(
            &primitives,
            &rng,
            &graph,
            &key,
            b"https://example.com/a",
            Time::UNIX_EPOCH,
            GET_METHOD,
            0,
        );
        assert_eq!(random, padding);

        // A method that is not safelisted.
        let padding = compute_stable_response_padding(
            &primitives,
            &rng,
            &graph,
            &key,
            b"https://example.com/a",
            time,
            b"PUT",
            0,
        );
        assert_eq!(random, padding);

        // A URL that does not parse.
        let padding = compute_stable_response_padding(
            &primitives,
            &rng,
            &graph,
            &key,
            b"not a url",
            time,
            GET_METHOD,
            0,
        );
        assert_eq!(random, padding);
    }

    #[test]
    fn stable_padding_is_the_same_for_the_same_inputs() {
        let primitives = ReferencePrimitives;
        let graph = RuleList::new(&[], &[]);
        let key = storage_key();
        let rng = constant_random(0x11);
        let time = Time::UNIX_EPOCH + chromium_base::time::TimeDelta::from_secs(1000);
        let compute = |side_data_size: i64| {
            compute_stable_response_padding(
                &primitives,
                &rng,
                &graph,
                &key,
                b"https://example.com/a?b#c",
                time,
                HEAD_METHOD,
                side_data_size,
            )
        };

        let first = compute(0);
        assert!(first >= 0);
        assert!(first < PADDING_RANGE as i64);
        assert_eq!(first, compute(0));
        // The side data size is part of the input.
        assert_ne!(first, compute(1));
    }
}
