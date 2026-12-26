// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the content settings files of Chromium's
//! `components/content_settings/core`, and of `components/cbor/diagnostic_writer`.
//!
//! C++ files covered:
//!
//! - `components/content_settings/core/browser/content_settings_type_set.h`:
//!   [`content_settings_type_set`].
//! - `components/content_settings/core/browser/content_settings_observer.{h,cc}`:
//!   [`content_settings_observer`].
//! - `components/content_settings/core/common/content_settings.{h,cc}`:
//!   [`content_settings`].
//! - `components/content_settings/core/common/content_settings_pattern.{h,cc}`:
//!   [`content_settings_pattern`].
//! - `components/content_settings/core/common/content_settings_pattern_parser.{h,cc}`:
//!   [`content_settings_pattern_parser`].
//! - `components/content_settings/core/common/content_settings_utils.{h,cc}`:
//!   [`content_settings_utils`].
//! - `components/cbor/diagnostic_writer.{h,cc}`: [`diagnostic_writer`].
//!
//! Unit tests: `content_settings_pattern_parser_unittest.cc`,
//! `content_settings_pattern_unittest.cc` and `diagnostic_writer_unittest.cc`
//! are ported as `#[test]` functions in the same modules.
//!
//! The crate uses no `unsafe` code, and only the standard library plus the
//! other ported crates it depends on.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - ICU IDNA. `ContentSettingsPattern` canonicalizes host names through the
//!   `Idna` trait of `third-party-api`, and no ICU implementation exists in this
//!   tree. The port passes an `Idna` that rejects every non-ASCII host name, so
//!   the UTS 46 mapping and punycode conversion of host names are not done.
//! - The built-in public suffix list. The C++ code asks the registry-controlled
//!   domain library for the list. In this port the suffix graph is a parameter
//!   of `ContentSettingsPattern::to_domain_wildcard_pattern` and
//!   `from_url_to_schemeful_site_pattern`, so the caller chooses the list.
//! - `content_settings_rules.h`. `RuleEntry` is a stand-in with the fields that
//!   `SettingInfo` reads (see [`content_settings`]).
//! - Mojo serialization of `ContentSettingsPattern`. The header makes
//!   `mojo::StructTraits` a friend, and `content_settings_mojom_traits.{h,cc}`
//!   converts patterns to and from the mojom type. Those files are not in this
//!   crate, and nothing here reads or writes that type.
//!
//! ## Tests not ported
//!
//! No test is left out as a whole. These lines are left out of ported tests,
//! because they need ICU IDNA (see above) and their expected values cannot be
//! produced without it:
//!
//! - `content_settings_pattern_unittest.cc`, `FromString_Canonicalized`: the
//!   lines with UTF-8 host names and punycode (`xn--`) results. Only the file
//!   path case is checked.
//! - `TrimTrailingDotsFromHost`: the lines with non-ASCII host names.
//! - `CanonicalizePattern_Legacy`: the lines with non-ASCII host names
//!   (`[*.]\xC4\x87ira.com` and similar). The file path, ASCII host and invalid
//!   pattern lines are checked.
//!
//! ## Differences from the C++
//!
//! - The non-wildcard domain, non-port scheme list is per thread
//!   (`thread_local!`), not process-wide. The same goes for the scheme registry
//!   of `url`, which the tests set up with `ScopedSchemeRegistryForTests`.
//! - The suffix list is passed as a `SuffixSet` argument instead of being read
//!   from the built-in list (see "Not ported").
//! - The clock and the feature list are passed as arguments instead of being
//!   read from globals: `ContentSettingPatternSource::is_expired` takes a
//!   `&dyn Clock`, and `geolocation_content_settings_type` takes a
//!   `&FeatureList`.
//! - `ContentSettingsPattern::PrintTo` and `ToString` are `Display`
//!   (`fmt`), and comparison is `PartialEq`, `Ord` and `compare`.
//! - `BuilderInterface` methods return `&mut dyn BuilderInterface` and
//!   `build` takes `&mut self`.
//! - `ContentSettingsPattern::Builder` checks the `DCHECK`s with
//!   `debug_assert!`.
//! - `escape_json_string` in `diagnostic_writer` is private and mirrors
//!   `base::EscapeJSONString`.
//! - `ToPermissionOption`: the C++ default case is `NOTREACHED()`. This port
//!   returns `PermissionOption::Ask` there, and documents it.
//! - `ContentSetting` and `PermissionOption` are `#[repr(i32)]` enums, and the
//!   `operator<<` overloads are `Display` impls that print the same values.
//! - The `Display` of `ContentSettingPatternSource` prints the setting value
//!   as compact JSON (`to_json`). The C++ prints `Value::DebugString()`, which
//!   is pretty-printed JSON. Only the debug text differs.

pub mod content_settings;
pub mod content_settings_observer;
pub mod content_settings_pattern;
pub mod content_settings_pattern_parser;
pub mod content_settings_type_set;
pub mod content_settings_utils;
pub mod diagnostic_writer;

#[cfg(test)]
mod content_settings_pattern_unittest;
