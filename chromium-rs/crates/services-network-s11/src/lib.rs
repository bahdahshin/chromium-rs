// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of four C++ files of the network service and base, with their
//! unit tests:
//!
//! - `services/network/public/cpp/load_timing_internal_info_mojom_traits.{h,cc}`,
//!   in [`load_timing_internal_info_mojom_traits`].
//! - `services/network/public/cpp/signed_certificate_timestamp_mojom_traits.{h,cc}`,
//!   in [`signed_certificate_timestamp_mojom_traits`].
//! - `services/network/shared_dictionary/shared_dictionary_storage.{h,cc}`, in
//!   [`shared_dictionary_storage`].
//! - `base/json/json_value_converter.{h,cc}`, in [`json_value_converter`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The `mojo::test::SerializeAndDeserialize` wire form. The mojom traits
//!   convert between the `net::` values and the mojom values, and the wire
//!   encoding and validation are outside this crate.
//! - The C++ `DVLOG` messages of `json_value_converter`.
//! - The C++ `COMPONENT_EXPORT` macros and the `#include` lines.
//! - `SSL_SIGN_ML_DSA_44`, which the C++ mojom traits test round-trips. The
//!   value is not confirmed in the source tree, so the Rust test leaves it out.
//!
//! ## Tests not ported
//!
//! - `base/json/json_value_converter_unittest.cc`: all six tests are ported,
//!   in `src/json_value_converter/tests.rs`.
//! - `load_timing_internal_info_mojom_traits_unittest.cc`: all tests are ported,
//!   in `load_timing_internal_info_mojom_traits::tests`. The round trips are
//!   the mapping functions, without the wire form.
//! - `signed_certificate_timestamp_mojom_traits_unittest.cc`: both tests are
//!   ported, in `signed_certificate_timestamp_mojom_traits::tests`. The
//!   `SSL_SIGN_ML_DSA_44` value of the first test is left out, see above.
//!
//! ## Differences from the C++
//!
//! - The `net::` enums that are the mojom enums in the Rust crates are
//!   identities here. The `net::` enum `NextProto` of `net-ssl-s1` is a
//!   separate Rust type, so it is mapped by a `match`.
//! - `net::ct::SignedCertificateTimestamp::Version` and `Origin` are integers in
//!   the Rust crate, so a value without a mojom name gives `None` where the C++
//!   reaches `NOTREACHED()`.
//! - A mojom `string` must be valid UTF-8. A `log_id` or `log_description` that
//!   is not valid UTF-8 has no mojom form, so `sct_to_mojom` gives `None`.
//! - `HttpConnectionInfoCoarse` is the mojom enum here. The enum of the same name
//!   in `net-http-9` is a different type and is not used by these traits.
//! - `SharedDictionaryStorage` is generic over the URL pattern engine, and the
//!   global `FeatureList` and clock are passed in. See
//!   [`shared_dictionary_storage`].
//! - `std::u16string` is `Vec<u16>` in [`json_value_converter::U16String`].

pub mod json_value_converter;
pub mod load_timing_internal_info_mojom_traits;
pub mod shared_dictionary_storage;
pub mod signed_certificate_timestamp_mojom_traits;
