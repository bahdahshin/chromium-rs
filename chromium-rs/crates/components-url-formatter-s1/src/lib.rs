// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of Chromium's `components/url_formatter`.
//!
//! ## Files ported
//!
//! - `components/url_formatter/url_fixer.h` and `url_fixer.cc`, in
//!   [`url_fixer`]. The file system, file URL formatting and registry lookups
//!   are the [`url_fixer::FixupEnv`] trait.
//!
//! ## Not ported
//!
//! - `url_formatter::FormatUrl` and `net::FilePathToFileURL`. The file URL
//!   step is [`url_fixer::FixupEnv::file_path_to_url`], which the caller
//!   implements.
//! - `net::registry_controlled_domains`. The lookup is
//!   [`url_fixer::FixupEnv::host_has_registry_controlled_domain`].
//! - The Windows branches of `url_fixer.cc`: drive letters, UNC paths, and
//!   the `\` separators. The Linux branch is ported.
//! - `base::PathService`, `base::MakeAbsoluteFilePath`, `base::PathExists` and
//!   the current directory. These are the methods of [`url_fixer::FixupEnv`].
//! - The `home_directory_override` global. It is
//!   [`url_fixer::FixupEnv::home_directory_override`].
//!
//! ## Tests not ported
//!
//! - The tests of `url_fixer_unittest.cc` that need real files and directories
//!   are ported with a fake [`url_fixer::FixupEnv`] that has its own file
//!   list. The tests that check the file system (`FixupFile` on Windows,
//!   `FixupRelativeFile` with real files) use the same cases.
//!
//! ## Differences from the C++
//!
//! - Strings are UTF-8. Component offsets are byte offsets into the `&str`.
//!   The UTF-16 variant [`url_fixer::segment_url_utf16`] gives offsets in
//!   UTF-16 code units.
//! - Paths are `&str`. A file name that is not valid UTF-8 is not a file
//!   path here.
//! - IDNA conversion of a non-ASCII host (`"水.com"` to `xn--1rw.com`) needs
//!   ICU, which is not ported. The URL parser leaves such a host as it is.
//!   The table case is skipped in the tests.
//! - Whitespace is `char::is_whitespace`, which is the set of
//!   `base::IsUnicodeWhitespace`.
//! - [`url_fixer::segment_url`] does not change its input. The C++ code
//!   changes a ';' to ':' in its text, which is internal there.

pub mod url_fixer;

#[cfg(test)]
mod url_fixer_tests;
