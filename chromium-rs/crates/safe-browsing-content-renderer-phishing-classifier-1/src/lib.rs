// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Partial Rust port of Chromium's renderer-side phishing classifier.
//!
//! Ported from these C++ files at Chromium 162.0.8237.0
//! (`82fdee4bb47d792243af8d5b45839a53d47817dc`), in
//! `components/safe_browsing/content/renderer/phishing_classifier/`:
//!
//! - `murmurhash3_util.{h,cc}`: [`murmurhash3_util::murmurhash3_string`].
//! - `phishing_dom_utils.{h,cc}`: [`phishing_dom_utils`]. The frame is passed
//!   as plain data, see "Differences" below.
//! - `phishing_visual_feature_extractor.{h,cc}`: only the frame-state
//!   classification, in [`phishing_visual_feature_extractor`].
//!
//! ## Not ported
//!
//! - `content_phishing_classifier.{h,cc}`: this is the Blink and RenderFrame
//!   layer over `PhishingClassifier`. It needs the base class and its
//!   `Result` enum, which are outside this slice, and it also uses
//!   `SkBitmap`, `gfx::Image` and tracing.
//! - `content_phishing_classifier_delegate.{h,cc}`: the frame observer. It
//!   has Mojo receivers, retry timers, feature flags, UMA metrics and the
//!   browser-side URL bookkeeping. It also calls `GURL::GetWithoutRef`, which
//!   has no equivalent here. Its state machine is not ported in this pass.
//! - `content_phishing_image_embedder.{h,cc}` and
//!   `content_phishing_image_embedder_delegate.{h,cc}`: the same kind of glue
//!   as the two classes above, for the image-embedding path.
//! - `phishing_visual_feature_extractor.{h,cc}`, except the frame-state
//!   classification: the paint-preview capture, the Rec. 2020 playback on the
//!   thread pool, the histograms and the crash key are not ported. They need
//!   Skia, `cc::PaintRecord` and the paint-preview tracker.
//! - `phishing_model_setter_impl.{h,cc}`: the Mojo associated interface and
//!   the Rust bridge. It creates scorers, which depend on `Scorer` and
//!   `ScorerStorage` from `core/common`, outside this slice.
//! - `scorer_rust_shim.{h,cc}`: these are FFI functions that take
//!   `base::File` and install a `Scorer` in `ScorerStorage`. Their logic is
//!   only the calls into `Scorer`, so there is nothing to port here.
//!
//! ## Tests not ported
//!
//! - `murmurhash3_util_unittest.cc`: all tests are ported. See
//!   [`murmurhash3_util`].
//! - `phishing_model_setter_unittest.cc`: this is not in the slice. It tests
//!   the Mojo setter, which is not ported.
//!
//! The C++ files `phishing_dom_utils` and `phishing_visual_feature_extractor`
//! have no unit tests in this slice. The tests in those modules were written
//! by reading the C++ branches.
//!
//! ## Differences from the C++
//!
//! - Byte input. `MurmurHash3String` takes `&[u8]`, not `std::string`. Both
//!   are bytes, so the hash is the same.
//! - Plain frame data. `CanPerformPhishingDetection` takes
//!   `Option<&FrameState>`. `None` is the null frame. The document URL is
//!   given as its canonical lowercase scheme, because the parsing of `GURL`
//!   is not ported. The caller must do that parsing. The `GET` check is an
//!   exact comparison, as in the C++.
//! - Frame state as booleans. `frame_capture_state` takes three booleans in
//!   place of the Blink frame. The C++ reads those three facts in the same
//!   order, and they have no side effects, so the result is the same.
//! - No `kMaxValue` sentinels are ported. They are for histogram bounds in
//!   the C++.

pub mod murmurhash3_util;
pub mod phishing_dom_utils;
pub mod phishing_visual_feature_extractor;
