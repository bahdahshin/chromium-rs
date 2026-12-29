// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_server_properties_manager.h` and
//! `net/http/http_server_properties_manager.cc`, which read and write the
//! `HttpServerProperties` through a pref delegate, and of
//! `media/gpu/av1_decoder.h` and `media/gpu/av1_decoder.cc`, the AV1 decoder
//! that drives an accelerator.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - libgav1 (`third_party/libgav1`) is not ported: the OBU parser, the buffer
//!   pool and the decoder state. [`av1_decoder`] takes the part that the
//!   decoder uses as the traits `Libgav1Backend`, `Libgav1Parser` and
//!   `Libgav1DecoderState`. No crate implements these traits, so the decoder
//!   cannot parse a stream yet. The tests use a fake parser.
//! - `media/gpu/av1_decoder.cc` `DCHECK_CALLED_ON_VALID_SEQUENCE` and the
//!   `SEQUENCE_CHECKER`: the decoder is not `Send`, so it is used on one thread.
//! - The `DVLOG` and `DLOG` messages are not written.
//!
//! ## Tests not ported
//!
//! `media/gpu/av1_decoder_unittest.cc`: the tests below read an AV1 test data
//! file (`av1-*.ivf`, `bear-av1*.webm`, `bear_av1_720p_*.ivf`,
//! `reference-frame-scaling-test.ivf`). These files are not in the source tree,
//! and the tests check what libgav1 makes of their streams, which is not
//! ported here. They are not ported:
//!
//! - `DecodeSimpleStream`, `DecodeShowExistingPictureStream`, `Decode10bitStream`,
//!   `DecodeTemporalLayerStream`, `DecodeSVCStream`,
//!   `DecodeRtpWildcardOperatingPointSingleLayerStream`,
//!   `DecodeNonWildcardLevel20ExceedingMaxPicSizeFails`,
//!   `DecodeSVCStreamWithRtpWildcardOperatingPoint`,
//!   `DecodeSVCStreamWithZeroOperatingPointIdc`,
//!   `DecodeStreamWithSpatialLayersSideData`, `DecodeSVCStreamWithSpatialLayerSupport`
//! - `DecodeSVCStreamWithRtpWildcardOperatingPointAndSpatialLayerSupport`,
//!   `DecodeSVCStreamWithZeroOperatingPointIdcAndSpatialLayerSupport`,
//!   `DecodeStreamWithSpatialLayersSideDataAndSpatialLayerSupport`,
//!   `RejectTwoShownFramesInOneSpatialLayerWithSpatialLayerSupport`,
//!   `RejectDecreasingSpatialIdInTemporalUnitWithSpatialLayerSupport`
//! - `Decode8bProfile1`, `Decode10bProfile1`, `DecodeFilmGrain`, `ConfigChange`,
//!   `Reset`, `ResetAndConfigChange`, `InconsistentReferenceFrameState`,
//!   `TryAgainSubmitDecode`, `DecodeWithFrameSizeChange`,
//!   `DecodeStreamWithAgtmMetadata`, `DecodeShowExistingPictureStreamWithAgtmMetadata`
//! - `DecodeDoesNotCrash` and the fuzz test that uses `GetAV1Seeds`: they need
//!   the fuzztest crate and the seed files.
//!
//! The tests that are ported are in `av1_decoder_tests`: `DecodeInvalidOBU`,
//! `DecodeEmptyOBU`, `DecodeOneIFrame` (scripted, not the 320x240 file),
//! `ConfigChangeOnSequenceHeaderToolFlags` and
//! `ResetThenConfigChangeOnSequenceHeaderToolFlags` (scripted sequence headers,
//! not the byte strings), and `AV1PictureTest.DuplicatePreservesDynamicHdrMetadata`.
//! Their fake parser yields the frames the test scripts, so they test the
//! decoder's handling of the parser's output, not the parsing.
//!
//! The 43 `TEST_F`s of `net/http/http_server_properties_manager_unittest.cc`
//! are ported in `http_server_properties_manager_unittest.rs`, one Rust test
//! per C++ test, named in snake case. The fixture uses `HttpServerProperties`
//! with a mock pref delegate and a mock clock, and the due tasks of the
//! timers are fired by hand.
//!
//! ## Differences from the C++
//!
//! - One [`chromium_base::time::Clock`] gives both `base::Time::Now()` and
//!   `clock_->NowTicks()`. The C++ takes the wall clock from the system.
//! - The process-wide feature list, the IDNA library and the public suffix list
//!   are passed to [`http_server_properties_manager::HttpServerPropertiesManager::new`].
//! - `NetLog` must be `'static`, because the pref-load callback holds the
//!   manager's state.
//! - `ReadPrefs` returns a `LoadedPrefs` value instead of out-parameters.
//! - `WaitForPrefLoad` holds a `Weak` to the state. If the delegate runs the
//!   callback during `wait_for_pref_load`, the callback runs after the
//!   constructor has released the state.
//! - `PRIVACY_MODE_DISABLED` has no path in `PrivacyModeToPathString`. The C++
//!   `NOTREACHED` is not reached, because `QuicServerIdToString` handles this
//!   mode first. The Rust returns an empty path for it.
//! - A serialized origin that is not UTF-8 is skipped when the prefs are
//!   written. A serialized origin is ASCII, so this does not happen.
//! - The `DVLOG` messages are not written.
//! - The AV1 decoder takes the libgav1 backend as a type parameter and the
//!   accelerator as a `Box<dyn AV1Accelerator>`. Its constructor also takes the
//!   AGTM parser and the state of the `kHdrAgtmParseOldSyntax` feature, which
//!   the C++ reads from its own globals.
//! - `absl::Cleanup` is replaced by an explicit step result: the current frame is
//!   kept on the returns where C++ cancels the cleanup.
//! - The AV1 decoder's pictures are `Rc<RefCell<AV1Picture<ObuFrameHeader>>>`.
//!   Where the C++ `CHECK`s a value that comes from the stream (a bit depth, a
//!   frame index, a reference slot), the Rust returns a decode error.
//! - The C++ `SetStream` takes a `scoped_refptr<DecoderBuffer>`. The Rust takes
//!   an `Rc<DecoderBuffer>` and copies no data.

pub mod av1_decoder;
pub mod http_server_properties_manager;

#[cfg(test)]
mod av1_decoder_tests;
#[cfg(test)]
mod http_server_properties_manager_unittest;
