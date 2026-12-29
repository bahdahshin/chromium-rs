// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the file system files of `storage/`: `storage/browser/file_system`
//! and `storage/common/file_system`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `storage/browser/file_system/file_system_url.h` and `.cc`: [`file_system_url`].
//! - `storage/browser/file_system/file_stream_writer.h`: [`file_stream_writer`].
//! - `storage/browser/file_system/mount_points.h` and `.cc`: [`mount_points`].
//! - `storage/common/file_system/file_system_types.h`: [`file_system_types`].
//! - `storage/common/file_system/file_system_util.h` and `.cc`: [`file_system_util`].
//!
//! ## Not ported
//!
//! - `FileStreamWriter::CreateForLocalFile` is declared in `file_stream_writer.h`,
//!   but its definition is in `file_stream_writer.cc`, which is not in the source
//!   tree. It has a `missing` row in `PORTED.tsv`, so `file_stream_writer.h` does
//!   not count.
//! - `storage/common/file_system/file_system_info.h` and
//!   `third_party/blink/public/mojom/quota/quota_types.mojom.h`, which the header
//!   `file_system_util.h` includes. Nothing in `file_system_util.cc` uses them.
//! - The Android branches of `FileSystemURL::CreateSibling` and
//!   `FileSystemURL::IsInSameFileSystem`, which are for content URIs. They are
//!   compiled only for Android.
//! - The Windows branches: drive letters in `base::FilePath`, the case-insensitive
//!   comparison of components, and the Windows separators.
//! - The fast path of `base::FilePath::IsParent`, which the C++ enables by default
//!   through `features::kFastFilePathIsParent`, is not ported. The slow path is
//!   ported, and it is the path that the C++ takes when the feature is off.
//! - The implementations of [`mount_points::MountPoints`] and of
//!   [`file_stream_writer::FileStreamWriter`]. They are in other slices, or made by
//!   the callers.
//!
//! ## Tests not ported
//!
//! - `FileSystemURLTest.CreateSiblingNotSupportedForContentUri` is compiled only
//!   for Android.
//! - The Windows part of `FileSystemURLTest.LocalRootScope`, which is compiled
//!   only for Windows. The rest of the test is ported.
//! - The Android part of `FileSystemURLTest.IsInSameFileSystem`, which is
//!   compiled only for Android. The rest of the test is ported.
//! - In `FileSystemUtilTest`, the cases with a `\` separator in `VirtualPathDirName`,
//!   `GetNormalizedFilePath`, `VirtualPathGetComponents` and `IsRootPath` are
//!   compiled only for Windows, and are not run. The other cases of these tests
//!   are ported.
//!
//! ## Differences from the C++
//!
//! - `base::FilePath` is [`file_path::FilePath`]: a sequence of bytes with the
//!   POSIX rules of `base/files/file_path.cc`. `std::path::PathBuf` is not used,
//!   since it normalizes its input. `base::SafeBaseName` is
//!   [`file_path::SafeBaseName`].
//! - The C++ `std::string` is `&[u8]` or `Vec<u8>`, since it may hold any bytes.
//!   A `String` is used only for a `GURL` spec or a percent-escaped string, which
//!   are ASCII. `FileSystemURL::debug_string` returns bytes.
//! - `blink::WebFileSystemType` is [`file_system_types::WebFileSystemType`]. Its
//!   header is in the source tree, and the four values are the same as in it. The
//!   public `FileSystemType` values are the same numbers as these.
//! - `blink::StorageKey` is the mojom struct, with the helpers of
//!   [`storage_key`]. The class is not ported. The top-level site and the
//!   third-party fields are first-party values, and the default key has a new
//!   opaque origin. `GetDebugString` is the debug string of the origin only.
//! - `url::Origin` is [`url_s3::origin::Origin`] and `GURL` is
//!   [`url_s2::gurl::GURL`]. The URLs that this code makes are parsed by
//!   `url-parse-s1`.
//! - `base::File::Error` is the mojom `FileError`, which has the same values.
//! - The C++ `NOTREACHED()` calls do not stop the program here. A function gives
//!   an empty `GURL` or a `false` result, as documented on each function. The
//!   internal enum markers of `FileSystemType` are not variants here.
//! - `FileSystemURL::Comparator` is [`file_system_url::Comparator`]. It orders
//!   differently from `operator<=>`, which is `Ord`. `FileSystemURLSet` is a
//!   `BTreeSet` of [`file_system_url::ComparatorOrdered`], so that it is ordered
//!   by the comparator.
//! - `operator==` compares the bucket and not the virtual path, as in C++.
//! - The moved-from value of the C++ move constructor is not checked, since a
//!   Rust move consumes the source. The moved value is checked.
//! - The `DCHECK`s are `debug_assert!`s. `DCHECK(url.inner_url())` makes
//!   `parse_file_system_scheme_url` return `false`.

pub mod file_path;
pub mod file_stream_writer;
pub mod file_system_types;
pub mod file_system_url;
pub mod file_system_util;
pub mod mount_points;
pub mod storage_key;
