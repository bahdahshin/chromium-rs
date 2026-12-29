// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of Chromium's `components/url_formatter/url_formatter` and
//! `components/signin/public/identity_manager/account_capabilities`.
//!
//! The C++ files covered are `components/url_formatter/url_formatter.{h,cc}`
//! and `components/signin/public/identity_manager/account_capabilities.{h,cc}`.
//! The `offset_adjuster` module holds the `base::OffsetAdjuster` and the
//! unescape helpers that `url_formatter.cc` uses from `base/`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The IDN spoof checker (`IDNSpoofChecker`, from `idn_spoof_checker.cc`) and
//!   ICU's UIDNA are not in any slice. They are the traits `IdnSpoofChecker`
//!   and `Uidna`, which the caller implements. Behavior that depends on them
//!   (IDN to Unicode conversion, skeletons, top domains, diacritics) is ported
//!   only as the trait calls.
//! - Windows-only code: the `file:` path handling in `format_url` (the
//!   `C:/`-style branch) and the Windows-only `view-source` rows.
//! - iOS-only code: the mobile prefix table cases that are compiled only for
//!   iOS.
//! - `AccountCapabilities::can_sign_in_to_chrome`,
//!   `must_fetch_apple_age_range_in_chrome` and
//!   `must_skip_apple_age_range_in_chrome` are Apple-only and are listed in
//!   `PORTED.tsv` as other-system.
//! - The Java conversion functions (`ConvertFromJavaAccountCapabilities`,
//!   `ConvertToJavaAccountCapabilities`) and the JNI test helpers are Android
//!   only. `ConvertToAccountCapabilitiesIOS` is Apple only.
//!
//! ## Tests not ported
//!
//! `url_formatter_unittest.cc`:
//! - `FormatUrl`: the rows whose input host is an IDN (`xn--` or Unicode)
//!   are not ported, because they check the IDN conversion and the spoof
//!   checker, which are traits here. The rows are "Japanese IDN with ja",
//!   "mailto: with Japanese IDN", "file: with Japanese IDN",
//!   "ftp: with Japanese IDN", "Do not unescape", "Unescape normally",
//!   "view-source", "view-source of view-source" and "omit trivial subdomains
//!   - sanity check for IDN". Every other row is ported.
//! - `FormatUrlParsed`: the IDN check for `xn--qcka1pmc.jp` is not ported for
//!   the same reason. The other cases are ported.
//! - `FormatUrlWithOffsets`: the calls whose input host is an IDN
//!   (`http://xn--l8jvb1ey91xtjb.jp/foo/`,
//!   `http://test.xn--cy2a840a.xn--1lq90ic7f1rc.test/` and
//!   `http://www.xn--l8jvb1ey91xtjb.jp/foo/`) are not ported. The rest are
//!   ported with the same expected offsets.
//! - `FormatUrlRoundTripPathASCII`, `FormatUrlRoundTripPathEscaped`,
//!   `FormatUrlRoundTripQueryASCII`, `FormatUrlRoundTripQueryEscaped`,
//!   `StripWWWFromHostComponent`, `FormatUrlLongTextFragmentDirective`: ported.
//!
//! `account_capabilities_unittest.cc`:
//! - `CanSignInToChrome`, `MustFetchAppleAgeRangeInChrome` and
//!   `MustSkipAppleAgeRangeInChrome`: these accessors are Apple only, so their
//!   tests are not built here.
//! - `ConversionWithJNI_TriboolTrue`, `ConversionWithJNI_TriboolFalse` and
//!   `ConversionWithJNI_TriboolUnknown`: they test the Android Java conversion,
//!   which is not ported.
//!
//! ## Differences from the C++
//!
//! - The IDN spoof checker and UIDNA are traits (`IdnSpoofChecker`, `Uidna`).
//!   `FormatterEnv` passes them in, with the URL environment.
//! - `base::npos` is `usize::MAX` (`offset_adjuster::NPOS`). Offsets are
//!   `usize`, and offset arithmetic wraps where the C++ wraps.
//! - Strings are UTF-16 (`Vec<u16>`) as in C++, but `StripWWW` and the
//!   host-component helpers take `&str`.
//! - `url::Component` values are used as they are in the URL crates. The
//!   default component is begin 0, length -1.
//! - The `view-source` handling and the text-fragment directive handling
//!   follow the C++ logic.
//! - The `account_capabilities_test_mutator.cc` helpers are replaced by
//!   `set_capability` and `set_all_supported_capabilities` in the tests. They
//!   write the same maps.
//! - `capability_display_name` panics on an unknown name, as the C++
//!   `NOTREACHED` does. Caller data does not reach any other panic.

pub mod account_capabilities;
pub mod offset_adjuster;
pub mod url_formatter;

#[cfg(test)]
mod account_capabilities_tests;
#[cfg(test)]
mod url_formatter_tests;
