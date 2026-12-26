// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium's `printing` slice `printing-s2`.
//!
//! Covers `printing/print_settings.h` and `printing/print_settings.cc`, in
//! the `print_settings` module.
//!
//! The code that is only compiled for Windows, Apple, Android or Fuchsia is
//! not ported. The Linux and ChromeOS side is.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `PrintSettings::UpdatePrinterPrintableArea`, and the
//!   `printer_language_*` functions and fields: they are only compiled for
//!   Windows.
//! - The `kMacSystemPrintDialogData*` constants, and the macOS value of
//!   `device_units_per_inch` (72). They are only compiled for Apple.
//! - The `PrintSettings::PrintSettings` copy constructor and `operator=` are
//!   ported as `Clone` and `assign_from`. The destructor is not needed in
//!   Rust.
//!
//! ## Tests not ported
//!
//! None. All the tests of `printing/print_settings_unittest.cc` are ported,
//! with the ChromeOS and CUPS tests included.
//!
//! ## Differences from the C++
//!
//! - `RequestedMedia` and `AdvancedSettings` are at module level, not nested
//!   in `PrintSettings`.
//! - The build flags `USE_CUPS`, `USE_CUPS_IPP` and
//!   `ENABLE_OOP_PRINTING_NO_OOP_BASIC_PRINT_DIALOG` are not in the source
//!   tree. The port takes them as on for Linux and ChromeOS.
//! - `CUPS_PRINT_COLOR_MODE_COLOR` and `CUPS_PRINT_COLOR_MODE_MONOCHROME`
//!   are the values of `cups/ipp.h`. The CUPS header is not in the source
//!   tree, so they are not compared with it.
//! - `GetColorModelForModel` returns `(name, value)` instead of writing
//!   through two out-parameters.
//! - `IsColorModelSelected` on `kUnknownColorModel`: its `NOTREACHED()` is a
//!   `debug_assert!`. In a release build the function returns `None`.
//! - `title`, `url` and `device_name` are UTF-16 code units (`Vec<u16>`), as
//!   the C++ `std::u16string` is. The media type, the username and the PIN
//!   are `String`s, so they must be UTF-8.
//! - `new_cookie` uses an atomic counter that wraps around.
//! - `set_margin_type` panics on `kPrecomputedMarginsForBackend`, as the C++
//!   `CHECK_NE` does on ChromeOS. The C++ has no such check on Linux, and the
//!   port checks on both, since it takes ChromeOS as on.

pub mod print_settings;
