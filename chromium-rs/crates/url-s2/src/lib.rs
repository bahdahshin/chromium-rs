// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `url` component: the canonicalizer
//! character helpers, the `url_util` entry points, the `GURL` class, and the
//! `ipc/ipc_listener.cc` debug name.
//!
//! C++ files covered:
//!
//! - `url/url_canon_stdstring.h` and `url/url_canon_stdstring.cc` as
//!   [`url_canon_stdstring`]
//! - `url/url_canon_internal.h` and `url/url_canon_internal.cc` as
//!   [`url_canon_internal`]
//! - `url/url_util.h` and `url/url_util.cc` as [`url_util`]
//! - `url/gurl.h`, `url/gurl.cc` as [`gurl`]
//! - `url/gurl_debug.h` and `url/gurl_debug.cc` as [`gurl_debug`]
//! - `ipc/ipc_listener.cc` as [`ipc_listener`]
//!
//! ## Not ported
//!
//! - The mozilla URL parser, `url/third_party/mozilla/url_parse.cc`, and
//!   `url/url_canon_relative.cc`, `url/url_canon_ip.cc` and
//!   `url/url_canon_stdurl.cc`. These are not in a crate yet, so
//!   [`url_util::UrlFunctions`] stands for them. The caller supplies it. The
//!   logic that calls them is all here.
//! - The scheme registry's state, its locking and its scoped reset, which
//!   `url-4` holds in `scheme_registry.rs`. The functions here that use it
//!   call `url-4`.
//! - The SSE2 fast path of `FindInitialQuerySafeString` is a scalar loop that
//!   returns the same value. The `DEBUG_ALIAS_FOR_GURL` macro is not ported. It
//!   only keeps a value in a crash dump.
//! - The `DCHECK` checks, such as the consistency check in
//!   `GURL::InitializeFromCanonicalSpec`, and the logging in `GURL::spec()`.
//!
//! ## Tests not ported
//!
//! - `url/gurl_unittest.cc` and `url/url_util_unittest.cc` are not ported line
//!   by line. Almost all of their cases parse and canonicalize a URL, which
//!   needs the parser above. Tests here cover the helpers that do not parse,
//!   the `GURL` accessors on a default URL, and the defaults of the scheme
//!   checks. The rest of the expected values wait for the parser.
//!
//! ## Differences from the C++
//!
//! - Templates over `char` and `char16_t` are generic over
//!   [`url_s1::canon_internal::CanonChar`]. The `_wide` and `_narrow` suffixes
//!   mark the overloads that differ.
//! - `url::Component` is [`url_4::component::Component`], and `Parsed`,
//!   `Replacements` and the canonical output are the `url-s1` types.
//! - Functions that the C++ takes a `CharsetConverter*`, a parser or a
//!   canonicalizer for, take a `deps` argument that implements
//!   [`url_util::UrlFunctions`]. It is a trait method call, not a global.
//! - `std::string` is `Vec<u8>` and `std::string_view` is `&[u8]`, so that
//!   invalid UTF-8 is kept as in C++. `GURL::spec()` returns an empty slice
//!   for an invalid URL, where the C++ logs and returns an empty string.
//! - `base::debug::CrashKeyString` is the [`gurl_debug::CrashKeyString`] trait.
//!   The crash key is supplied by the caller.
//! - `GURL::WriteIntoTrace` takes a [`gurl::TracedValue`] trait object in place
//!   of `perfetto::TracedValue`.
//! - `base_icu::UChar32` is `u32`. Code points here are never negative.
//! - `ClearSchemesForTests` and the other registry changes return the
//!   `url-4` error, where the C++ code uses `DCHECK`.

pub mod gurl;
pub mod gurl_debug;
pub mod ipc_listener;
pub mod url_canon_internal;
pub mod url_canon_stdstring;
pub mod url_util;
