// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium's `printing` slice `printing-s1`, and of
//! four files in `content/browser/indexed_db`.
//!
//! Covers `printing/`: `client_info_helpers`, `cups_printer_status_reason_ash`,
//! `image`, `metafile`, `metafile_agent`, `native_drawing_context`,
//! `nup_parameters`, `page_number`, `page_range`, `page_setup`,
//! `pdf_render_settings`, `print_job_constants`, `print_job_constants_cups`,
//! `printer_query_result`, `printer_status`, `printing_features`,
//! `pwg_raster_settings`, `units` and `windows_types`. It also covers
//! `content/browser/indexed_db/indexed_db_data_loss_info`,
//! `indexed_db_database_error`, `instance/blob_endpoint` and
//! `instance/lock_request_data`.
//!
//! Code that is only compiled for Windows, Apple, Android or Fuchsia is not
//! ported. The Linux and ChromeOS side is.
//!
//! ## Not ported
//!
//! - `native_drawing_context.h`: the Windows `HDC` and the Apple `CGContextRef`
//!   types. The Linux `void*` type is ported.
//! - `print_job_constants_cups.h`: `PpdColorSetting` and
//!   `GetKnownPpdColorSettings`, which are macOS only.
//! - `units.h`: `kDefaultMacDpi` is macOS only.
//! - `metafile.h`: `MetafilePlayer::SafePlayback`, `Playback` and
//!   `Metafile::Playback` are Windows only; `MetafilePlayer::RenderPage` is
//!   Apple only; `MetafilePlayer::SaveToFileDescriptor` is Android only.
//! - `printing_features.h`: `kPrintWithPostScriptType42Fonts`,
//!   `kPrintWithReducedRasterization` and `kEnableOopPrintDriversSingleProcess`
//!   are Windows only.
//! - `printer_status.h`: the CUPS header `cups/cups.h`. `ipp_pstate_t` is
//!   kept as an integer, `IppPstate`.
//! - `metafile.h`: the implementations of `MetafilePlayer` and `Metafile`
//!   (the PDF and Skia recorders). Only the interfaces are here.
//! - `base::File` and `base::MappedReadOnlyRegion` are not in `chromium-base`.
//!   They are the traits `MetafileFile` and `ReadOnlyRegionMaker`, which the
//!   caller supplies.
//! - `base::SupportsUserData`, the base class of `LockRequestData`. It is not
//!   in `chromium-base`; `LockRequestData` is a plain struct.
//!
//! ## Tests not ported
//!
//! - `printing/client_info_helpers_unittest.cc`,
//!   `ValidateClientInfoItemInvalidRange`: its last two cases set `client_type`
//!   to the values just below and above the enum. A Rust enum cannot hold
//!   those values. The other cases of that test are ported.
//!
//! ## Differences from the C++
//!
//! - `page_number`: `PageNumber` borrows the page ranges, as the C++ keeps a
//!   pointer to them. It has no `operator++`: the method is `increment`, and
//!   `operator<<` is the `Display` implementation.
//! - `page_setup`: the random test in `printing/page_setup_unittest.cc` uses
//!   `base::test::InsecureRandomGenerator` with the time as seed. Here a
//!   xorshift generator is used with 500 fixed seeds, and the expected values
//!   are computed the same way. Arithmetic on margins and sizes wraps, where
//!   C++ is undefined, and the printable area check is done in 64 bits.
//! - `units`: `ConvertUnit` truncates to an integer, and float to integer
//!   conversion saturates, where the C++ conversion is undefined.
//! - `metafile_agent`: the user agent string is kept per thread. `get_agent`
//!   returns a copy.
//! - `metafile`: `GetDataAsVector` uses `Vec<u8>`, where the C++ uses
//!   `std::vector<char>`. `GetData` takes a slice, whose length is the
//!   buffer size.
//! - `image`: `pixel_at` checks its bounds and the row length with `assert!`,
//!   as the C++ `CHECK`s do.
//! - `printing_features`: the features are ported as if `ENABLE_OOP_PRINTING`
//!   is on. That is the default on Linux.
//! - `page_range`: `Normalize` adds one to `to` with wrapping, as the unsigned
//!   C++ arithmetic does.
//! - `indexed_db_data_loss_info`: the message is a `String`, so it must be
//!   UTF-8. `indexed_db_database_error`: the message is a `Vec<u16>`, as the
//!   `std::u16string` is. Bytes that are not UTF-8 are replaced by U+FFFD.
//! - `print_job_constants`: the `kSetting...` names are `K_SETTING...`, and the
//!   enumerators are in CamelCase.
//! - `nup_parameters`: an unsupported `pages_per_sheet` is a debug assertion
//!   (`DCHECK`). In release builds the defaults are kept, as in C++.

pub mod blob_endpoint;
pub mod client_info_helpers;
pub mod cups_printer_status_reason_ash;
pub mod image;
pub mod indexed_db_data_loss_info;
pub mod indexed_db_database_error;
pub mod lock_request_data;
pub mod metafile;
pub mod metafile_agent;
pub mod native_drawing_context;
pub mod nup_parameters;
pub mod page_number;
pub mod page_range;
pub mod page_setup;
pub mod pdf_render_settings;
pub mod print_job_constants;
pub mod print_job_constants_cups;
pub mod printer_query_result;
pub mod printer_status;
pub mod printing_features;
pub mod pwg_raster_settings;
pub mod units;
pub mod windows_types;
