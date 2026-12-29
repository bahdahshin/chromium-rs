// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `url` component: the IP address and host
//! canonicalizers, the standard URL canonicalizer, the ICU character set
//! converter, the origin and the scheme-host-port tuple.
//!
//! C++ files covered:
//!
//! - `url/url_canon_ip.h` and `url/url_canon_ip.cc` as [`url_canon_ip`]
//! - `url/url_canon_host.cc` as [`url_canon_host`]
//! - `url/url_canon_stdurl.cc` as [`url_canon_stdurl`]
//! - `url/url_canon_icu.h` and `url/url_canon_icu.cc` as [`url_canon_icu`]
//! - `url/scheme_host_port.h` and `url/scheme_host_port.cc` as
//!   [`scheme_host_port`]
//! - `url/origin.h` and `url/origin.cc` as [`origin`]
//! - `url/origin_debug.h` and `url/origin_debug.cc` as [`origin_debug`]
//!
//! ## Not ported
//!
//! - `url/url_canon_path.cc`, `url/url_canon_relative.cc` and
//!   `url/url_idna_icu.cc`, which are other slices. The path canonicalizer is
//!   [`url_s1::canonicalizers::OtherCanonicalizers`], and IDNA is
//!   [`third_party_api::icu::Idna`]. The caller supplies both.
//! - The ICU callback that `url/url_canon_icu.cc` installs
//!   (`AppendHandlerInstaller`). It belongs to the
//!   [`third_party_api::icu::Charset`] implementation.
//! - `url/origin.h` `PassKey` on `CreateWithNonce`, the friend classes, and the
//!   Android JNI functions.
//! - `DEBUG_ALIAS_FOR_ORIGIN`, which only keeps a value in a crash dump.
//! - The `CHECK` calls. Where the C++ aborts, this port does not. Callers in
//!   this crate never reach those cases with a valid tuple or origin. Some
//!   `DCHECK`s are kept as `debug_assert!`.
//! - The `const char*` overload of `CanonicalizeHostVerbose`, which is the
//!   slice overload with the text up to the host's end.
//!
//! ## Tests not ported
//!
//! - `url/origin_unittest.cc`, `url/scheme_host_port_unittest.cc` and
//!   `url/url_canon_icu_unittest.cc` are not ported line by line. Most of their
//!   cases parse a URL with `GURL`, which needs the URL parser, and some set up
//!   the scheme registry or the Android WebView hack. Tests here cover the
//!   canonicalizers, the tuples and origins built from text, the pickle format
//!   and the ICU escape text. The rest wait for the parser.
//!
//! ## Differences from the C++
//!
//! - Functions are generic over the unit type: `u8` for narrow text and `u16`
//!   for UTF-16, through [`url_4::url_parse_internal::UrlUnit`] and the
//!   [`url_canon_host::HostUnit`] trait.
//! - IDNA is the `idna` argument of every host function, and the `deps`
//!   argument of every function that parses or creates a URL. They are trait
//!   objects or generic arguments supplied by the caller, not globals.
//! - `CanonHostInfo::AddressSpan` is the free function
//!   [`url_canon_ip::address_span`], because `CanonHostInfo` is in `url-s1`.
//! - `std::string` is `Vec<u8>` and `std::string_view` is `&[u8]`, so that
//!   non-UTF-8 bytes are kept as in C++. `Origin::serialize` and the debug
//!   string return bytes for the same reason.
//! - `base::Pickle` is written out in [`pickle`], since `chromium-base` has no
//!   pickle. The format follows `base/pickle.cc`.
//! - `RawCanonOutput` stack buffers are plain `CanonOutput` values.
//! - `SchemeHostPort::EstimateMemoryUsage` and `Origin::EstimateMemoryUsage`
//!   count the capacity of the strings, not the allocator's view.
//! - `Origin::Nonce` keeps its lazily made token in a `Cell`, so a nonce is not
//!   `Sync`. The token is made with the system random source.
//! - `Origin` is ordered and hashed by the tuple, then by the nonce, as in C++.

pub mod origin;
pub mod origin_debug;
pub mod scheme_host_port;
pub mod url_canon_host;
pub mod url_canon_icu;
pub mod url_canon_ip;
pub mod url_canon_stdurl;

pub(crate) mod pickle;
