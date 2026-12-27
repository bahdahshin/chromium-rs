// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files:
//!
//! - `media/formats/hls/tags.h`: [`tags`].
//! - `media/formats/hls/tags.cc`: [`tags`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! Nothing. Every function and type of `tags.h` and `tags.cc` is ported, and
//! `PORTED.tsv` has one row for each C++ function.
//!
//! ## Tests
//!
//! All 33 `TEST` cases of `media/formats/hls/tags_unittest.cc` are ported, with
//! the same inputs and expected values. They are in `src/tags/tests.rs` and in
//! its submodules `src/tags/tests/part_a.rs` to `part_g.rs`. The C++ fixture
//! helper `ErrorTest` is the `expect_err` helper there.
//!
//! The tests use two stand-ins that exist only in the test code:
//!
//! - `TestTimeParser` implements [`tags::TimeStringParser`] for ISO 8601 text,
//!   in place of NSPR's `PR_ParseTimeString`.
//! - `TestMimeUtil` implements `MimeUtilInternal` with the `SplitCodecs`
//!   behaviour that the tests need. Its other methods are `unreachable!()`.
//!
//! `TagNameIdentity` checks the tag name constants that come from
//! `net-disk-cache-s3`, which ports `media/formats/hls/tag_name.h`.
//!
//! ## Differences from the C++
//!
//! - Resolved strings are kept as [`tags::OwnedResolvedString`], a copy of the
//!   bytes with the line and column. A Rust substitution buffer cannot back
//!   several resolved strings at once.
//! - The C++ `base::Time::FromString` calls NSPR's `PR_ParseTimeString`, which
//!   no crate here ports. The parsers that read dates take the
//!   `TimeStringParser` trait argument from `media-formats-s2` instead.
//! - The codecs, the characteristics and the recently removed date range IDs
//!   are `String`s, not byte strings. They are converted with
//!   `String::from_utf8_lossy`, so invalid UTF-8 becomes U+FFFD.
//! - `SplitCodecs` is a Rust function, `split_codecs`, that takes the
//!   `MimeUtilInternal` trait argument for the codec checks.
//! - `XKeyTag::IVHex` is a `Vec<u64>` of the units of `HexRepr<128>`, as
//!   `media-formats-s2` returns them. The IV is parsed with no leading-zero
//!   extrapolation, and the `0x` prefix is required. This matches the C++
//!   `IVHex::ParseWithoutSubstitution`, which calls `HexRepr::Parse` with
//!   `extrapolate` false and `has_prefix` true.
//! - `XDateRangeTag::attributes` is never filled by `parse`, as in the C++.
//! - `XMediaTag` and `XPlaylistTypeTag` name their type field `r#type`.

pub mod tags;
