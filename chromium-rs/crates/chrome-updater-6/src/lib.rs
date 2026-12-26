// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Metainstaller tags for the updater. Port of the tag parser and binary tag
//! helpers in `chrome/updater`.
//!
//! ## State
//!
//! This crate has not been accepted, because most of the tag writing and some
//! C++ tests are missing.
//!
//! ## C++ files covered
//!
//! - `chrome/updater/tag.h`: the types, `Parse`, `ReadTag`, `ReadTagAndOffset`,
//!   `GetTagFromTagString`, and the binary tag size constants. The binary
//!   read and write helpers take a [`tag::BinaryFormat`] in place of the PE,
//!   MSI and PKG readers.
//! - `chrome/updater/tag.cc`: the same functions, plus the query string
//!   splitter, the internal iterator helpers, and the `operator<<` output.
//! - `chrome/updater/tag_internal.h`: the argument names, in [`tag_internal`].
//!
//! ## Not ported
//!
//! - `tag.cc` `CreateBinary`, `ReadFileTail`, `ReadEntireFile`, and the file
//!   functions `BinaryReadTagString`, `BinaryReadTag` and `BinaryWriteTag`.
//!   Those need the PE, MSI and PKG readers (`pe_*`, `msi_*`, `pkg_tag.h`,
//!   `certificate_tag.h`), which are outside this slice, and they do the file
//!   reads and the final write. The byte-level parts are ported as
//!   [`tag::binary_read_tag_string`], [`tag::binary_read_tag`] and
//!   [`tag::binary_write_tag_contents`]. The caller supplies a
//!   [`tag::BinaryFormat`] for the format work.
//! - `tag.cc` macOS functions `ReadTagFromApplicationInstanceXattr` and
//!   `WriteTagStringToApplicationInstanceXattr`. They call `getxattr` and
//!   `setxattr`, which cannot be tested on this platform.
//! - `chrome/updater/update_service.cc`: `operator<<` and `operator==` on
//!   `UpdateState`. They compare versions with `base::Version`, which is not
//!   in `chromium-base`, and `update_service.h` is not in this slice.
//! - `chrome/updater/update_service_impl.cc`, `update_service_impl.h`: the
//!   EULA and OEM checks. They forward to `UpdateServiceImplImpl`, `PersistedData`
//!   and `Configurator`, none of which is in this slice.
//! - `chrome/updater/remove_uninstalled_apps_task.cc`, `.h` and `_posix.cc`:
//!   the task posts to a thread pool and uses the update client. The
//!   `GetUnregisterReason` check needs `UninstallPingReason`, which is
//!   defined outside this slice.
//! - `chrome/updater/update_block_check.cc`, `.h`: the non-Windows stub only
//!   forwards `false` through a callback, and its signature uses
//!   `UpdateService::Priority`, which is not in this slice.
//! - `chrome/updater/prefs_impl.h`, `registration_data.h`,
//!   `service_proxy_factory.h`, `setup.h`, `setup_linux.cc`: declarations and
//!   forwarding to other slices (prefs, Mojo, process setup).
//!
//! ## Tests not ported
//!
//! - `tag_unittest.cc`: the `ExeTagTest`, `MsiTagTest`, `PkgBinaryTest` and
//!   `PkgTagTest` tests, and the `ExeTagTestExeWriteTagTest` cases. They read
//!   signed test binaries and need the PE, MSI and PKG readers.
//! - `update_service_unittest.cc`: not ported, because the file tests
//!   `update_service_impl` and `UpdateState`, which are not in this slice.
//!
//! ## Differences from the C++
//!
//! - Tag values are `String`, not bytes. Unescaped values, and tag data read
//!   from binaries, are converted with lossy UTF-8. In C++ a `%XX` escape
//!   that is not valid UTF-8 stays as one raw byte. Here it becomes U+FFFD.
//!   ASCII structure and parsing decisions are unchanged.
//! - Splitting trims ASCII whitespace only. This matches C++: the query string
//!   is a `std::string_view` (`char`), and `base::SplitStringPiece` with
//!   `TRIM_WHITESPACE` uses `kWhitespaceASCII` for `char` input. Name and value
//!   trimming is ASCII in both.
//! - `AppArgs::new` returns `Option`. The C++ constructor uses `CHECK` for an
//!   empty app id. The parser never passes an empty one.
//! - `BinaryWriteTag` and `ReadTag` do not log. Errors are `None` or an empty
//!   string, as in C++.
//! - `UnescapeURLComponent` is ported only for the rules the parser uses, in
//!   [`url_unescape`]. The spoofing code point list is copied from base.
//!
pub mod parse;
pub mod query_string;
pub mod tag;
pub mod tag_internal;
pub mod url_unescape;

#[cfg(test)]
mod tag_unittest;
