// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Partial Rust port of Chromium's renderer-side phishing classifier.
//!
//! Ported from these C++ files at Chromium 162.0.8237.0
//! (`82fdee4bb47d792243af8d5b45839a53d47817dc`), in
//! `components/safe_browsing/content/renderer/phishing_classifier/`:
//!
//! - `murmurhash3_util.{h,cc}`: fully ported, in [`murmurhash3_util`].
//! - `phishing_dom_utils.{h,cc}`: ported in [`phishing_dom_utils`]. The
//!   document URL is parsed with `url_parse_s1::gurl`. The Blink frame is
//!   passed as plain data, see "Differences" below.
//! - `phishing_visual_feature_extractor.{h,cc}`: only the frame-state
//!   classification, in [`phishing_visual_feature_extractor`].
//! - `content_phishing_classifier_delegate.{h,cc}`: only the enums and the
//!   four free functions, in [`content_phishing_classifier_delegate`].
//! - `content_phishing_image_embedder_delegate.cc`: its `StripRef` is the same
//!   function as in the classifier delegate, so it maps to
//!   [`content_phishing_classifier_delegate::strip_ref`].
//!
//! ## State
//!
//! This crate has not been accepted, because 14 of its 18 files are not
//! ported.
//!
//! ## Not ported
//!
//! - `content_phishing_classifier.{h,cc}`: this is the Blink and RenderFrame
//!   layer over `PhishingClassifier`. The base class is in
//!   `components/safe_browsing/core/common/phishing_classifier`, which is not
//!   ported. It also needs `SkBitmap`, `gfx::Image` and tracing.
//! - `content_phishing_classifier_delegate.{h,cc}`, except the helpers above:
//!   the `ContentPhishingClassifierDelegate` class. It is a
//!   `RenderFrameObserver` with Mojo associated receivers, a `ScorerStorage`
//!   observer, a retry timer, feature flags and UMA metrics. It also calls
//!   `ReplaceComponents` with Blink documents.
//! - `content_phishing_image_embedder.{h,cc}` and
//!   `content_phishing_image_embedder_delegate.{h,cc}`, except `StripRef`: the
//!   same kind of glue as the classes above, for the image-embedding path.
//! - `phishing_visual_feature_extractor.{h,cc}`, except the frame-state
//!   classification: `ExtractFeatures` (which records the state in a UMA
//!   histogram and a crash key), `CapturePaintPreview`, `RunCallback`, and the
//!   background Rec. 2020 playback with its histograms. They need Skia,
//!   `cc::PaintRecord`, the paint-preview tracker and the thread pool.
//! - `phishing_model_setter_impl.{h,cc}`: the Mojo associated interface and
//!   the Rust bridge. It creates scorers, which depend on `Scorer` and
//!   `ScorerStorage` from `core/common`, which is not ported.
//! - `scorer_rust_shim.{h,cc}`: the FFI functions that take `base::File` and
//!   install a `Scorer` in `ScorerStorage`. They depend on the same
//!   `core/common` classes, which are not ported.
//!
//! ## Tests not ported
//!
//! - `murmurhash3_util_unittest.cc`: all tests are ported, in
//!   [`murmurhash3_util`].
//! - `phishing_model_setter_unittest.cc`: this is not in the slice. It tests
//!   the Mojo setter, which is not ported.
//! - `client_side_phishing_fuzzer.cc`: this is a fuzzer for the classifier,
//!   which is not ported.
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
//!   given as a spec string, which is parsed with `url_parse_s1::gurl`. The
//!   `GET` check is an exact comparison, as in the C++.
//! - Frame state as booleans. `frame_capture_state` takes three booleans in
//!   place of the Blink frame. The C++ reads those three facts in the same
//!   order, and they have no side effects, so the result is the same. The C++
//!   has this logic inline in `ExtractFeatures`.
//! - Histograms are recorded in a [`chromium_base::metrics::Histograms`]
//!   passed by the caller, not in global UMA.
//! - No `kMaxValue` sentinels are ported. They are for histogram bounds in
//!   the C++.

pub mod content_phishing_classifier_delegate;
pub mod murmurhash3_util;
pub mod phishing_dom_utils;
pub mod phishing_visual_feature_extractor;
