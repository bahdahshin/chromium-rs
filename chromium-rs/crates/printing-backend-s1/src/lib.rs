// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of Chromium's `printing/backend` and the JSON helpers it uses.
//!
//! C++ files covered:
//!
//! - `printing/backend/cups_helper.{h,cc}` in [`cups_helper`]
//! - `printing/backend/mojom/print_backend_mojom_traits.{h,cc}` in
//!   [`print_backend_mojom_traits`]
//! - `base/json/json_string_value_serializer.{h,cc}` in
//!   [`json_string_value_serializer`]
//! - `base/json/json_writer.{h,cc}` in [`json_writer`]
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `kDestinationsFilterMask` in `cups_helper.h`: its
//!   `CUPS_PRINTER_FAX`, `CUPS_PRINTER_SCANNER` and `CUPS_PRINTER_DISCOVERED`
//!   values come from the CUPS headers, which are not in the tree.
//! - The CUPS PPD and HTTP implementation. `cups_helper` takes it through the
//!   `PpdLibrary`, `PpdFile` and `CupsHttp` traits. The caller provides the
//!   PPD temporary file, so the cleanup that `ParsePpdCapabilities` performs
//!   on it is also the caller's job.
//! - The `BuildJSONString` overload for binary values in `json_writer.cc`.
//!   `chromium_base::value::Value` has no binary type.
//! - The `AF_UNSPEC` family argument of `http_connect2` is the constant `0`
//!   in the Rust code. No system header of `AF_UNSPEC` is in the tree, so the
//!   value is not compared with one.
//!
//! ## Tests not ported
//!
//! - `BinaryValues` in `base/json/json_writer_unittest.cc`, for the reason
//!   above.
//! - `NoTempFileLeftBehind` in `printing/backend/cups_helper_unittest.cc`. It
//!   checks that `ParsePpdCapabilities` leaves no file in the temporary
//!   directory. This port does not create that file: the caller writes the
//!   PPD to a file, and the calls for the temporary directory and the file
//!   are not in this port.
//!
//! ## Differences from the C++
//!
//! - `ValueSerializer` and `ValueDeserializer` are defined in
//!   [`json_string_value_serializer`], because no crate in the tree provides
//!   the `base/values` serializer base classes.
//! - The JSON parse error message is always `"Invalid JSON"`. The
//!   `chromium_base` JSON parser does not report an error position.
//! - `JsonStringValueDeserializer` maps only the option bits that
//!   `chromium_base::value::JsonOptions` supports. Other bits are ignored.
//! - `OPTIONS_OMIT_BINARY_VALUES` has no effect, because there are no binary
//!   values.
//! - Double formatting follows the shortest-representation rules that the
//!   C++ double-conversion library uses, as implemented in [`json_writer`].
//! - PPD names and values are `Vec<u8>`, not `std::string`. Choice matching
//!   in `PpdOption::find_choice` is ASCII case-insensitive.
//! - The vendor ID of a paper is a `String`, because `Paper::vendor_id` is one.
//!   A PPD paper size name that is not UTF-8 is converted with invalid bytes
//!   replaced by U+FFFD. The display name is taken only when its text is
//!   valid UTF-8, as in C++.
//! - The width and the height of a printable area are computed with wrapping
//!   subtraction, and the result is clamped by `Rect::from_xywh`.
//! - C++ `CHECK` failures are Rust `panic!` calls, and the code avoids
//!   `unwrap` and `expect` outside of tests.
//! - The mojom traits use plain Rust functions instead of mojo data views.
//!   `write` builds the mojom value, and `read` returns `None` where the C++
//!   `Read` returns `false`. The ChromeOS-only fields and checks are ported
//!   unconditionally, because the Rust mojom structs always have those fields.
//! - The mojo `SerializeAndDeserialize` round trip in the unit tests is
//!   `write` followed by `read`. The sample values from
//!   `print_backend_test_constants` are copied into the test module, because
//!   that file is not part of this slice.

pub mod cups_helper;
pub mod json_string_value_serializer;
pub mod json_writer;
pub mod print_backend_mojom_traits;
