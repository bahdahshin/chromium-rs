// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `url` component and of `ipc/ipc_listener.h`.
//!
//! C++ files covered:
//!
//! - `url/url_canon.h` (types and the `CanonOutputT` and `Replacements` methods),
//!   and `url/url_canon_internal.cc` helpers as `canon_internal`
//! - `url/url_canon_etc.cc`, `url/url_canon_query.cc`,
//!   `url/url_canon_pathurl.cc`, `url/url_canon_mailtourl.cc`
//! - `url/url_canon_fileurl.cc`, `url/url_canon_non_special_url.cc`,
//!   `url/url_canon_filesystemurl.cc`, through the `canonicalizers` trait
//! - `url/url_constants.h`, `url/url_util_internal.h`, `url/url_parse_internal.h`,
//!   `url/url_file.h`, `url/third_party/mozilla/url_parse.h`
//! - `cc/input/browser_controls_state.h`, `ipc/ipc_listener.h`
//!
//! ## Not ported
//!
//! - `url/url_canon_path.cc`, `url/url_canon_host.cc`, `url/url_canon_ip.cc`,
//!   `url/url_canon_stdurl.cc`, and `url/url_canon_icu.cc`: other files of the
//!   component. The functions that need them are either missing or take them
//!   from the caller through [`canonicalizers::OtherCanonicalizers`].
//! - `url/url_parse.cc`: the parser. Only `Parsed`, `ParsePort` and the
//!   component helpers are in [`parsed`].
//! - `url/url_canon_internal.cc` functions that have a Rust equivalent in
//!   `canon_internal` are rewritten there. The SIMD fast path of
//!   `AppendStringOfType` is omitted, which does not change the output.
//! - `url/url_file.h` `FileDoDriveSpec` and `FindWindowsDriveLetter` are kept
//!   but the Windows-only drive handling is only reached on Windows.
//! - `ipc/ipc_listener.h` `Listener::OnAssociatedInterfaceRequest`, which needs
//!   `mojo::ScopedInterfaceEndpointHandle`, not yet in `chromium-mojom`.
//! - `ToDebugString` and other debug helpers.
//!
//! ## Tests not ported
//!
//! - `url/url_canon_unittest.cc` (3222 lines) is not ported line by line.
//!   Its `ReplacePathUrl` and `ReplaceMailtoUrl` tests are ported with the same
//!   inputs and expected values. Some of its cases for scheme, user info, port,
//!   query, ref and path URL are re-expressed as `#[cfg(test)]` modules in the
//!   files that hold those functions. The other tests are not ported. These
//!   include the replace tests for standard, file and filesystem URLs, which
//!   need files that are not in this crate, and the tests for host, IP and path
//!   canonicalization.
//!
//! ## Differences from the C++
//!
//! - Functions are generic over the unit type: `u8` for narrow text and `u16`
//!   for UTF-16, through [`canon_internal::CanonChar`]. The `_utf16` names are
//!   the UTF-16 overloads of the C++ `Replace*Url` functions.
//! - A missing replacement source is `Option::None`, not a `std::optional`
//!   with no value. [`url_canon::CanonOutputT::at`] returns an `Option`.
//! - `CanonOutputT::set_length` clamps to the buffer. `insert` ignores a
//!   position past the end. Neither can be reached with bad indices from
//!   caller data.
//! - `CanonicalizeNonSpecialUrl` and the file and filesystem functions take an
//!   [`canonicalizers::OtherCanonicalizers`] for the functions that are not in
//!   this crate.
//! - The `Replace*UrlUtf16` functions ignore the result of converting their
//!   text to UTF-8, as the C++ code does.

pub mod browser_controls_state;
pub mod canon_internal;
pub mod canonicalizers;
pub mod ipc_listener;
pub mod parsed;
pub mod url_canon;
pub mod url_canon_etc;
pub mod url_canon_filesystemurl;
pub mod url_canon_fileurl;
pub mod url_canon_mailtourl;
pub mod url_canon_non_special_url;
pub mod url_canon_pathurl;
pub mod url_canon_query;
pub mod url_constants;
pub mod url_file;
pub mod url_parse_internal;
