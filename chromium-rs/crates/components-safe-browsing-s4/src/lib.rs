// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Safe Browsing database utilities, the variations HTTP header helpers and
//! synthetic field trial groups, ported from Chromium.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `components/safe_browsing/core/browser/db/sb_protocol_manager_util.{h,cc}`
//!   is [`sb_protocol_manager_util`].
//! - `components/safe_browsing/core/browser/db/prefix_iterator.{h,cc}` is
//!   [`prefix_iterator`].
//! - `components/safe_browsing/core/browser/db/util.{h,cc}` is [`util`].
//! - `components/variations/net/variations_http_headers.{h,cc}` is
//!   [`variations_http_headers`].
//! - `components/variations/synthetic_trials.{h,cc}` is [`synthetic_trials`].
//!
//! ## Not ported
//!
//! - `SetVariationsRedirectCallback` and `CreateSimpleURLLoaderWithVariationsHeader`
//!   in `variations_http_headers.cc`. The redirect callback removes the header
//!   when the redirect's new URL is not a variations URL, and that URL is
//!   `redirect_info.new_url`. `services_network_s7::simple_url_loader::OnRedirectCallback`
//!   gets the URL before the redirect, the response head and the header list,
//!   but not the new URL, and the loader never calls the callback (its redirect
//!   handling fails the request). The mojom `URLRequestRedirectInfo` is also an
//!   empty placeholder in the bindings. The two functions need that callback
//!   with the new URL, so they wait for `services-network-s7`.
//! - The `Hash` and `ostream` specializations of the C++ `std::hash` for the
//!   protocol enums. Rust derives `Hash` where it is needed. The `ostream` text
//!   of `ListIdentifier` is ported as `Display`.
//! - The `VariationsIdsProvider` interface (`variations_ids_provider.h`), the
//!   `variations.mojom` types and `network::mojom` types. No crate provides
//!   them, so small stand-ins are defined in `variations_http_headers.rs`.
//! - The `URLRequest` isolation-info setter. `URLRequest` has no
//!   `set_isolation_info`, so the cases of `PopulateRequestContextHistogramURLRequestTest`
//!   that need one (entries 3 and 6 of its `kCases`) cannot be built.
//!
//! ## Tests not ported
//!
//! - `ShouldAppendVariationsHeaderLocalhost` in `variations_http_headers_unittest.cc`
//!   is compiled only for iOS (`#if BUILDFLAG(IS_IOS)`). It is not built for the
//!   Linux target of this crate.
//! - Entries 3 and 6 of `PopulateRequestContextHistogramURLRequestTest::kCases` in
//!   `variations_http_headers_unittest.cc`: they set the isolation info on the
//!   `URLRequest`, which has no setter in this port. Entries 1, 2, 4 and 5 are
//!   ported as `populate_request_context_histogram_url_request` in
//!   `tests/variations_http_headers.rs`.
//!
//! The other tests of the C++ test files are ported with the same inputs and
//! expected values:
//!
//! - `sb_protocol_manager_util_unittest.cc`, in `sb_protocol_manager_util_tests.rs`:
//!   `TestBackOffLogic` is `test_back_off_logic`, `TestGetRequestUrlAndUpdateHeaders`
//!   is `test_get_request_url_and_update_headers`, `UrlParsing` (v4 and v5) is
//!   `url_parsing_v4` and `url_parsing_v5`, `NonCanonicalizableUrls` is
//!   `non_canonicalizable_urls_v4` and `_v5`, `UrlToFullHashes_CanonicalizableEdgeCases`
//!   is `url_to_full_hashes_canonicalizable_edge_cases_v4` and `_v5`,
//!   `CanonicalizeUrl` is `canonicalize_url`, `TestFullHashToHashPrefix` is
//!   `full_hash_to_hash_prefix`, `TestGetHashPrefix` is `get_hash_prefix`, and
//!   `SetV5UserAgentHeader` is `set_v5_user_agent_header`. The `TEST_P` tests run
//!   with `LOCAL_LISTS_USE_S_BV5` off and on, as the C++ parameter does.
//! - `util_unittest.cc`, in `util.rs`: `ThreatMetadataTest.Equality` is
//!   `equality`, `Inequality` is `inequality`, and `ToTracedValue` is
//!   `to_traced_value`.
//! - `variations_http_headers_unittest.cc`, in `tests/variations_http_headers.rs`:
//!   `ShouldAppendVariationsHeader` is `should_append_variations_header_table`,
//!   `PopulateDomainOwnerHistogram` is `populate_domain_owner_histogram`,
//!   `PopulateRequestContextHistogram` is `populate_request_context_histogram`, and
//!   `IsFirstPartyContext_IsolatedWorldOriginIsNotFirstParty` is
//!   `is_first_party_context_isolated_world_origin_is_not_first_party`. The
//!   URLRequest overloads that the C++ file has without a test are tested by
//!   `is_first_party_context_for_url_request_cases` and the three
//!   `append_variations_header_for_url_request_*` tests.
//!
//! ## Differences from the C++
//!
//! - `SbProtocolManagerUtil` is a unit struct with associated functions. Global
//!   state is passed in as arguments: feature flags as `&FeatureList`, the
//!   public suffix list as `&dyn SuffixSet`, SHA-256 as `&dyn Primitives`,
//!   SHA-1 as `&dyn ObsoletePrimitives`, the API key cache as `&dyn ApiKeyCache`
//!   and the random source as `&dyn Random`.
//! - The public suffix list of the tests is a small list. The inputs of the
//!   tests use only these suffixes, so each input host gets the eTLD+1 that the
//!   full list gives.
//! - `GenerateHostsToCheck` is `pub` here. In C++ it is private, and only the
//!   tests call it. `GeneratePathsToCheck` is compiled only for tests.
//! - `ListIdentifier::hash_value` and `StoreAndHashPrefix::hash_value` use
//!   `hash_ints64` and `DefaultHasher`, not `std::hash`. The values are not
//!   persisted, so the difference is not visible. `ListIdentifier`'s `Display`
//!   prints this hash value, so its hash number differs from the C++ text.
//! - The test-only URL prefix overrides of the C++ code are thread-local.
//! - Binary hashes, prefixes and digests are `Vec<u8>`, not `std::string`.
//! - `PrefixIterator` returns an empty slice for a position outside the data, and
//!   when the byte offset overflows.
//! - `ThreatMetadata::to_traced_value` returns the JSON text that the C++
//!   `TracedValue` would produce. `TracedValue` is not in any crate.
//! - `CHECK` failures are `assert!` panics. The panics are documented on each
//!   function that has one. The histogram sample checks, which are `DCHECK`s in
//!   the C++, are `debug_assert!`s. `NOTREACHED` is a panic.
//! - `SyntheticTrialGroup` starts with a default `TimeTicks`, as the C++ member
//!   does. `set_start_time` stores the value it is given.
//! - `IsFirstPartyContext` for a `URLRequest` takes a reference, so the C++
//!   null check (which returns false) has no counterpart.
//! - `RemoveVariationsHeaderIfNeeded` takes the redirect's new URL. The C++
//!   function reads only `redirect_info.new_url` from its `RedirectInfo`, and it
//!   does not read the response head, so the port does not take the head.
//! - `GetHeaderValue` panics if the visibility is missing from the header map.
//!   If the top frame origin of an isolation info is missing, the request is
//!   treated as not Google-associated.
//! - The `kMaxValue` constants are `Owner::MAX_VALUE` and
//!   `RequestContextCategory::MAX_VALUE`. The histogram helpers check the sample
//!   against them in debug builds, as the C++ histogram helpers do.

pub mod prefix_iterator;
pub mod sb_protocol_manager_util;
pub mod synthetic_trials;
pub mod util;
pub mod variations_http_headers;
