// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the schema files of `components/policy/core/common`:
//!
//! - `components/policy/core/common/schema.h`
//! - `components/policy/core/common/schema.cc`
//!
//! A [`schema::Schema`] says what type a policy value has. It checks and
//! normalizes values against that type, masks sensitive values, and is parsed
//! from JSON with [`schema::Schema::parse`], or wrapped around static tables
//! with [`schema::Schema::wrap`].
//!
//! ## Not ported
//!
//! - The regular expression library (RE2). Patterns of `"pattern"` and
//!   `"patternProperties"` are compiled by a [`schema::RegexEngine`] that the
//!   caller supplies, and matched by a [`schema::CompiledRegex`]. Nothing in
//!   this crate is a regular expression engine.
//! - The `policy_export.h` visibility macros, and the `base::expected`
//!   macros. Errors are `Result<_, String>` instead.
//! - The `scoped_refptr` and `raw_ptr` wrappers. A [`schema::Schema`] owns an
//!   `Arc` of its storage, and the tables are indexed, not pointed to.
//! - `SchemaData` is only read: `Schema::wrap` copies the static tables into
//!   owned storage, so the keys become `String`s.
//!
//! ## Tests not ported
//!
//! None. All 20 tests of `schema_unittest.cc` are ported in `src/tests.rs` and
//! `src/tests/`. Their expected values are the ones of the C++ tests. The tests
//! use a small regular expression engine of their own (see
//! `src/tests.rs`), which supports literal characters, `.`, `?`, `*`, `+`, `^`
//! and `$`, because the patterns of these tests use no other syntax.
//!
//! ## Differences from the C++
//!
//! - Error messages of JSON syntax errors are `"Invalid JSON"`. C++ reports
//!   the position of the error from `base::JSONReader`, which this crate does
//!   not have.
//! - A regular expression that is invalid has the error of the
//!   [`schema::RegexEngine`], not the text of RE2.
//! - Values are `chromium_base::value::Value`, which has no binary type. Keys
//!   are sorted by their bytes, as in `base::Value::Dict`.
//! - `int16_t` indices of the tables are checked. A schema with more than
//!   32767 nodes, properties or required entries is an error, where C++ would
//!   overflow.
//! - Property names are compared whole. C++ compares a property name up to
//!   its first NUL byte. Patterns and enumeration strings do use the text up
//!   to the NUL in matching, as C++ does.
//! - The regular expression cache is behind a `Mutex`, because `Schema` is
//!   `Send` and `Sync`. C++ is single-threaded here.
//! - The iterator of properties may be used at the end: `key()` is then
//!   `""`, `schema()` is invalid, and `advance()` does nothing.
//! - `CHECK` failures in C++ (a schema that is not valid, or the wrong type
//!   for `GetKnownProperty` and similar methods) are panics. Each such method
//!   documents this in a `# Panics` section.

pub mod schema;

#[cfg(test)]
mod tests;
