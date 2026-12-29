// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the rel32 and abs32 reference code of Chromium's
//! `components/zucchini`.
//!
//! The C++ files ported here, with the crate module for each:
//!
//! - `abs32_utils.{h,cc}`: [`abs32_utils`]
//! - `arm_utils.{h,cc}`: [`arm_utils`]
//! - `binary_data_histogram.{h,cc}`: [`binary_data_histogram`]
//! - `rel32_finder.{h,cc}`: [`rel32_finder`]
//! - `rel32_utils.{h,cc}`: [`rel32_utils`]
//!
//! The unit tests are ported with them, in the `tests` module of each file.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! No functions are left out. Every function of the five C++ files has a row
//! in `PORTED.tsv`. The C++ logging (`LOG`) is not ported: the messages that
//! the C++ writes are written to standard error instead, see the differences
//! below.
//!
//! ## Tests not ported
//!
//! None. All 47 `TEST` cases in the five C++ unit test files are ported, as
//! `#[test]` functions named after the C++ tests in snake case. The seven
//! `EXPECT_DEATH` checks, in the C++ Win32 read test, check for a panic with
//! `std::panic::catch_unwind`.
//!
//! ## Differences from the C++
//!
//! - `CHECK` is `assert!`, and `DCHECK` is `debug_assert!`. The functions that
//!   can panic say so under `# Panics`.
//! - Regions are [`components_signin_s1::buffer_view::BufferRegion`]s (an
//!   offset and a size within the image), not views. `Abs32GapFinder::gap`
//!   returns the gap in that form.
//! - The C++ base class `Rel32Finder` with a virtual `Scan()` is the
//!   [`rel32_finder::Rel32Finder`] trait. Its `scan()` method is the virtual
//!   `Scan()`. The C++ accessors `image()` and `offset_to_rva()` are fields
//!   of [`rel32_finder::Rel32FinderBase`].
//! - The C++ iterator and pointer arithmetic is `usize` positions. Where the C++
//!   compares a signed `end - cursor >= N`, the port compares
//!   `cursor + N <= end`, which cannot underflow.
//! - The `LOG` messages of `rel32_utils` are written to standard error.
//! - `binary_data_histogram`: `RenderStats()` writes NaN as `NaN`, where
//!   `printf` writes `nan`.
//! - The tests give the abs32 widths as literal numbers, 4 for X86 and
//!   AArch32 and 8 for X64 and AArch64. The C++ takes them from the
//!   disassembler's `kVAWidth`, which is not a dependency of this crate.
//! - C++ constants such as `kAddrA24` become Rust enum variants, and the
//!   `AddrType` enums are `AArch32AddrType` and `AArch64AddrType`.
//! - `get_thumb2_instruction_size` returns a `usize`, where the C++ returns
//!   an `int`.

pub mod abs32_utils;
pub mod arm_utils;
pub mod binary_data_histogram;
pub mod rel32_finder;
pub mod rel32_utils;
