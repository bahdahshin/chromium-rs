// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Helpers from Chromium's `url` component, ported from C++.
//!
//! Covered C++ files (partly, see "Not ported"):
//!
//! - `url/url_constants.h`: [`url_constants`].
//! - `url/url_features.{h,cc}`: [`url_features`].
//! - `url/url_file.h`: the drive-letter helpers in [`url_file`].
//! - `url/url_parse_internal.h`: the inline helpers in [`url_parse_internal`].
//! - `url/url_util_internal.h`: [`url_util_internal::compare_scheme_component`].
//! - `url/url_util.h` and `url/url_util.cc`: the scheme registry in
//!   [`scheme_registry`], and the string helpers in [`url_util`].
//! - `url/url_util_unittest.cc`: some of its tests, see "Tests not ported".
//!
//! The crate uses no `unsafe` code and only the standard library, plus
//! `chromium-base` for feature flags.
//!
//! ## Not ported
//!
//! Most of `url` is about parsing and canonicalizing whole URLs. Those files
//! call the parser and the canonicalizers for each URL component, and those
//! are in other C++ files that are not part of this crate. A port of these
//! would need a large trait with one method per component, and it could not
//! be checked against the real parser here.
//!
//! - `url/url_canon_relative.cc`: relative URL resolution (`ResolveRelative`).
//!   Its path logic is mixed with calls to the path, query and host
//!   canonicalizers in `url_canon_path.cc`, `url_canon_query.cc` and
//!   `url_canon_host.cc`.
//! - `url/url_canon_stdurl.cc`: canonicalizing and replacing components of
//!   standard URLs. It only calls the parser and the canonicalizers.
//! - `url/url_parse_file.cc`: parsing file URLs. It produces the `Parsed`
//!   structure of `url_parse.h`, and it ends by calling `ParsePathInternal`,
//!   which is in `url_parse.cc`.
//! - `url/url_canon_stdstring.{h,cc}`: an adapter from `std::string` to the
//!   `CanonOutput` class of `url_canon.h`. Rust callers write into a `String`
//!   or a `Vec` directly, so there is nothing to adapt.
//! - `url/url_idna_icu.cc` and `url/url_idna_icu_alternatives_*`: IDNA
//!   processing through ICU, which is not available in this crate.
//! - `url/url_util.cc`, the functions `Canonicalize`, `ResolveRelative`,
//!   `ReplaceComponents`, `HostIsIPAddress` and `FindAndCompareScheme`. They
//!   need the whitespace removal, scheme extraction and IP address parser of
//!   the canonicalizer, which are not here. The opaque non-special scheme list
//!   (`opaque_non_special_schemes`) is used only by these functions, so it is
//!   not ported either.
//! - `url/url_util.h`: the `Replacements`, `Parsed` and `CanonOutput` types
//!   and the `CharsetConverter` argument they use.
//! - `url/url_file.h`: `DoesBeginUncPath`, which exists only in the Windows
//!   build.
//! - `url/url_parse_internal.h`: `ParsePathInternal`, `ParseNonSpecialUrlInternal`,
//!   `ParseAfterSpecialScheme` and `ParseAfterNonSpecialScheme`. They are
//!   defined in `url_parse.cc`.
//! - The `url_constants.h` UTF-16 names (`kAboutBlankURL16` and so on). Rust
//!   strings are UTF-8, so only the narrow names are needed.
//!
//! ## Tests not ported
//!
//! Of the 23 tests in `url/url_util_unittest.cc`, these 10 are ported: the
//! `IsStandard`, `IsReferrerScheme`, `AddReferrerScheme`,
//! `ShutdownCleansUpSchemes`, `GetStandardSchemeType`, `GetStandardSchemes`,
//! `DecodeURLEscapeSequences`, `TestEncodeURIComponent`, `TestDomainIs` and
//! `TestHasInvalidUrlEscapeSequences` tests.
//!
//! These 13 are not ported, because they call the canonicalizer, the
//! relative resolver or `ReplaceComponents`, or the Windows path rules:
//! `FindAndCompareScheme`, `ReplaceComponents`, `ReplaceScheme`,
//! `PotentiallyDanglingMarkup`, `DataURLWhitespaceHandlingIsSchemeCaseInsensitive`,
//! `PotentiallyDanglingMarkupAfterReplacement`,
//! `PotentiallyDanglingMarkupAfterSchemeOnlyReplacement`,
//! `TestCanonicalizeWindowsPathWithLeadingNUL`,
//! `TestCanonicalizeIdempotencyWithLeadingControlCharacters`,
//! `TestResolveRelativeWithNonStandardBase`, `Cannolicalize`,
//! `TestResolveRelativeWithNonSpecialBase` and `OpaqueNonSpecialScheme`.
//!
//! ## Differences from the C++
//!
//! - The scheme registry is global, as in C++, and it is guarded by a
//!   `Mutex`. The lists are returned as copies, not as references.
//! - The C++ `DCHECK`s that guard the registry are not aborts here. A change
//!   that would fail a `DCHECK` returns a [`scheme_registry::SchemeRegistryError`]
//!   and is not made. The C++ release build makes the change anyway.
//! - The C++ code marks the registry as used only in debug builds. Here it is
//!   always marked.
//! - The C++ `CHECK` in `does_contain_windows_drive_spec_until` (where start
//!   is past max) aborts. Here it returns `None`.
//! - Functions that take a `std::optional<std::string_view>` take an
//!   `Option<&str>`. Functions that return a bool and an output parameter
//!   return an `Option`.
//! - `DecodeUrlEscapeSequences` and `EncodeUriComponent` return a new `Vec<u16>`
//!   or `String`. They do not append to a caller's output buffer.
//! - Input text is `&str`, which is always valid UTF-8. The C++ `string_view`
//!   can hold any bytes. The byte-level helpers take `&[u8]` or `&[u16]`.
//! - The escape helpers that `url_canon_internal.h` defines inline are written
//!   again in `canon_internal`. That module is private to the crate.
//! - `url::Component` is written again as [`component::Component`], because
//!   `url_parse.h` is not part of this crate.

mod canon_internal;
pub mod component;
pub mod scheme_registry;
pub mod url_constants;
pub mod url_features;
pub mod url_file;
pub mod url_parse_internal;
pub mod url_util;
pub mod url_util_internal;
