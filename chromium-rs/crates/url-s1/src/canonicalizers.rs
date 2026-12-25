// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The canonicalizers that other files of `url` define, and that the file,
//! non-special and filesystem URL functions call.
//!
//! They are `CanonicalizePath` from `url/url_canon_path.cc`,
//! `CanonicalizeFileHost` and `CanonicalizeNonSpecialHost` from
//! `url/url_canon_host.cc`, and `CanonicalizeStandardUrl` from
//! `url/url_canon_stdurl.cc`. None of those files is in this crate yet. So the
//! functions that need them take an implementation of
//! [`OtherCanonicalizers`], which the caller supplies. The logic of the
//! functions is all here.

use url_4::component::Component;

use crate::canon_internal::CanonChar;
use crate::parsed::Parsed;
use crate::url_canon::CanonMode;
use crate::url_canon::CanonOutput;
use crate::url_canon::CharsetConverter;
use crate::url_canon::SchemeType;

/// The canonicalizers of the other `url` files. Each one returns true when the
/// input was valid, as its C++ counterpart does.
pub trait OtherCanonicalizers {
    /// `CanonicalizePath` with a mode (`url_canon_path.cc`). Appends the path
    /// and sets `out_path` to it.
    fn canonicalize_path<T: CanonChar>(
        &self,
        path: Option<&[T]>,
        canon_mode: CanonMode,
        output: &mut CanonOutput,
        out_path: &mut Component,
    ) -> bool;

    /// `CanonicalizePath` without a mode, which is the special URL mode
    /// (`url_canon_path.cc`).
    fn canonicalize_path_special<T: CanonChar>(
        &self,
        path: Option<&[T]>,
        output: &mut CanonOutput,
        out_path: &mut Component,
    ) -> bool {
        self.canonicalize_path(path, CanonMode::SpecialUrl, output, out_path)
    }

    /// `CanonicalizeFileHost` (`url_canon_host.cc`). Appends the host of `spec`
    /// at `host`, and sets `out_host` to it.
    fn canonicalize_file_host<T: CanonChar>(
        &self,
        spec: &[T],
        host: &Component,
        output: &mut CanonOutput,
        out_host: &mut Component,
    ) -> bool;

    /// `CanonicalizeNonSpecialHost` (`url_canon_host.cc`).
    fn canonicalize_non_special_host<T: CanonChar>(
        &self,
        spec: &[T],
        host: &Component,
        output: &mut CanonOutput,
        out_host: &mut Component,
    ) -> bool;

    /// `CanonicalizeStandardUrl` (`url_canon_stdurl.cc`). Canonicalizes the
    /// standard URL `spec`, whose components are `parsed`.
    fn canonicalize_standard_url<T: CanonChar>(
        &self,
        spec: &[T],
        parsed: &Parsed,
        scheme_type: SchemeType,
        query_converter: Option<&mut dyn CharsetConverter>,
        output: &mut CanonOutput,
        new_parsed: &mut Parsed,
    ) -> bool;
}
