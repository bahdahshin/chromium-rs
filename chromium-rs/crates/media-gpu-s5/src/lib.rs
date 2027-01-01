// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of files of `media/gpu/v4l2`, `media/video` and Blink text code.
//!
//! The modules are:
//!
//! - `mt21_util`: the MT21 decompressor helpers from `media/gpu/v4l2/mt21`,
//!   with the NEON code emulated on the scalar path.
//! - `vp9_bool_decoder`: the VP9 boolean decoder from `media/gpu/v4l2/vp9`.
//! - `video_encoder_fallback`: the fallback encoder from `media/video`.
//! - `character_property_data`, `hanging_punctuation` and `writing_mode`: the
//!   text helpers from Blink's platform text code.
//! - `convert_to_8bit_hash_reader`: the 8-bit hash reader from WTF.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `kSerializedCharacterData` in `character_property_data.h`. It is a trie
//!   that Chromium generates at build time, so there is no source to port.
//!   The tables that are written out in the header are ported.
//! - `ICU u_charType` in `hanging_punctuation.cc`. No crate in this
//!   workspace has Unicode general categories, so `hanging_punctuation` takes
//!   them through the `CharacterCategories` trait. The caller provides the
//!   categories.
//! - The `#error` guards in `mt21_util.h` that allow only ARM and only GCC or
//!   Clang. The port runs the same logic on every host, so the decompressor
//!   can be tested without an ARM device.
//! - `DVLOG` logging in `vp9_bool_decoder.cc`.
//! - The `main()` of gtest in `mt21_util_unittest.cc`. The Rust test harness
//!   provides it.
//!
//! ## Tests not ported
//!
//! None. Every `TEST` and `TEST_F` of the three test files is ported as a
//! `#[test]` function, with the same scenario.
//!
//! - `mt21_util_unittest.cc`: each `TEST` is a `#[test]` in `mt21_util.rs`,
//!   named after it in snake case.
//! - `video_encoder_fallback_test.cc`: each `TEST_F` is a `#[test]` in
//!   `video_encoder_fallback.rs`. The gmock encoders are replaced by
//!   `FakeEncoder`, whose hooks are closures. `BindPostTask` and `RunLoop`
//!   are replaced by a FIFO queue that `run_loop` drains. The `EXPECT_CALL`
//!   counts of the mocks (`WillOnce`, `Times`) are not enforced, and the
//!   destructor expectations of the fixture's `SetUp` (`Dtor()`) are not
//!   checked.
//! - `hanging_punctuation_test.cc` has one `TEST`,
//!   `HangingPunctuationTest.IsHangingPunctuation`. It is split into several
//!   `#[test]` functions, one per mode, with a fake `CharacterCategories`.
//!
//! ## Differences from the C++
//!
//! - Pointers are offsets into slices. `MT21BitstreamReader` and the
//!   subblock types keep a `&[u8]` and a `usize` offset, and reads outside
//!   the slice return 0 while writes outside it are dropped.
//! - The NEON vector types are arrays. `V32` is `[u32; 4]` and `V8` is
//!   `[u8; 16]`. The shifts follow the NEON rules: a signed count is taken
//!   from its low byte, and a count of 32 or more gives 0.
//! - `SubblockGather` clamps its length to 64 bytes.
//! - `ConvertTo8BitHashReader` assumes a little-endian host, as the C++ does
//!   on the platforms it builds for.
//! - `VideoEncoderFallback` keeps its state in `Rc<RefCell<...>>` and holds
//!   `Weak` references in its callbacks, so a callback that runs after the
//!   fallback is destroyed does nothing. The C++ uses `WeakPtr` for this.
//! - `VideoEncoderFallback::ChangeOptions` always replaces the output callback
//!   of the fallback, because `OutputCb` has no null value. The C++ keeps the
//!   old callback when it is given a null one.
//! - When the fallback encoder cannot be created, the failed encode gets only
//!   the status code of the main encoder's error, as in the C++, which passes
//!   `main_encoder_status.code()`.
//! - `Vp9BoolDecoder` borrows its data with a lifetime instead of holding a
//!   pointer.
//! - `WritingMode` is an enum. Its `operator<<` is a `Display` impl that
//!   prints the CSS names.

pub mod character_property_data;
pub mod convert_to_8bit_hash_reader;
pub mod hanging_punctuation;
pub mod mt21_util;
pub mod video_encoder_fallback;
pub mod vp9_bool_decoder;
pub mod writing_mode;
