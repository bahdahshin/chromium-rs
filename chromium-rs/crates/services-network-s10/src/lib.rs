// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's services/network/public/cpp.
//!
//! - `services/network/public/cpp/connection_allowlist.{h,cc}`:
//!   [`connection_allowlist`]
//! - `services/network/public/cpp/connection_allowlist_mojom_traits.{h,cc}`:
//!   [`connection_allowlist_mojom_traits`]
//! - `services/network/public/cpp/cookie_manager_mojom_traits.{h,cc}`:
//!   [`cookie_manager_mojom_traits`]
//! - `services/network/public/cpp/load_timing_info_mojom_traits.{h,cc}`:
//!   [`load_timing_info_mojom_traits`]
//! - `services/network/public/cpp/network_interface_mojom_traits.{h,cc}`:
//!   [`network_interface_mojom_traits`]
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `services/network/public/cpp/connection_allowlist_parser.{h,cc}` is in no
//!   slice. The tests of `connection_allowlist_unittest.cc` that parse a
//!   header are not ported for that reason.
//! - `services/network/public/cpp/cookie_manager_shared_mojom_traits.{h,cc}`
//!   is in no crate. Only its `CookieInclusionStatus` part is ported, in
//!   [`cookie_manager_shared_mojom_traits`], because the cookie traits call it.
//!   Its `SiteForCookies` traits are not ported.
//! - `url/mojom` (origin, GURL), `services/network/public/cpp/ip_address_mojom_traits`
//!   and `schemeful_site_mojom_traits` are not in this slice. Their conversions
//!   are written here, as far as the traits in this slice need them.
//! - `liburlpattern` and `re2` are not ported. [`connection_allowlist_matches_url`]
//!   takes the engine as a parameter, the trait `UrlPatternEngine`.
//!
//! ## Tests not ported
//!
//! - `connection_allowlist_unittest.cc`: `ConnectionAllowlistParserTest.NoHeaders`,
//!   `EmptyHeaders`, `MalformedHeader`, `ValidAllowlists`,
//!   `ValidReportToEndpoint`, `RedirectsParam`, `WebRtcParam`, `MultipleLists`,
//!   `ParseConnectionAllowlistSingleValue`,
//!   `ParseConnectionAllowlistDeferResponseOrigin`,
//!   `ParseAllowConnectionAllowlistFrom` and `AllowsBlanketEnforcement` call
//!   the header parser, `ConnectionAllowlistParser`. Its implementation,
//!   `connection_allowlist_parser.cc`, is in no slice.
//! - `connection_allowlist_unittest.cc`: `ConnectionAllowlistParserTest.IsAllowlisted`
//!   checks URL patterns such as `https://*.b.example/*`. The pattern parser
//!   is `liburlpattern`, which is not ported. The engine is a parameter of
//!   [`connection_allowlist_matches_url`], and the only engine in the tree is
//!   test helpers of `components-sync-device-info-s1` and `services-network-s11`,
//!   which are not public.
//!   The test is not ported for that reason. The fuzz test
//!   `ConnectionAllowlistFuzz.FuzzConnectionAllowlistParser` is a fuzz test of
//!   the parser, not a unit test.
//! - `cookie_manager_mojom_traits_unittest.cc`: all 20 tests are ported in
//!   `cookie_manager_mojom_traits_tests`. A round trip is `to_mojom` and then
//!   `from_mojom`, with no Mojo message bytes.
//! - `connection_allowlist_unittest.cc`: `ConnectionAllowlistParserTest.Subsumes`
//!   and `SubsumesRedirectAndWebRtcStrictness` are ported in
//!   `connection_allowlist::tests`.
//!
//! ## Differences from the C++
//!
//! - A `Read` that fails in C++ returns `None` here. The C++ `NOTREACHED` for
//!   an enum value outside the range cannot happen: the Rust mojom enums hold
//!   only known values.
//! - The IP address of a network interface is checked for 0, 4 or 16 bytes,
//!   as the C++ `Read` of `ip_address_mojom_traits.cc` does. That file is in
//!   no slice, so its other functions are not ported here.
//! - The origin of a cookie partition key is read as the C++ origin traits
//!   read it: scheme, host, port and `nonce_if_opaque`, through the
//!   `unsafely_create_*_origin_without_normalization` functions of `url-s3`,
//!   with IDNA that converts nothing. An opaque site, with a nonce, is
//!   sent and read back. The C++ `SchemefulSite::FromWire` check is then made.
//!   The nonce is read through `url-s3`'s `get_nonce_for_testing`, the only
//!   public accessor of the nonce, which returns the token the C++ writes.
//! - The response URL of a `ConnectionAllowlists` is read with
//!   `url_parse_s1::gurl`. It is refused when it is too long, or when it is not
//!   empty and not valid, and an invalid URL is sent as an empty string, as the
//!   C++ URL traits do. The other functions of `url/mojom` are not in this slice.
//! - The reporting source of a `ConnectionAllowlists` is refused when it is a
//!   zero token, as the C++ `UnguessableToken` traits refuse it.

pub mod connection_allowlist;
pub mod connection_allowlist_mojom_traits;
pub mod cookie_manager_mojom_traits;
#[cfg(test)]
mod cookie_manager_mojom_traits_tests;
pub mod cookie_manager_shared_mojom_traits;
pub mod load_timing_info_mojom_traits;
pub mod network_interface_mojom_traits;
