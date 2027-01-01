// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's content/browser (slice 5).
//!
//! ## State
//!
//! This crate has not been accepted, because most of its files are not ported,
//! and no reviewer has compared it with the C++ yet.
//!
//! ## Ported
//!
//! - `content/browser/ai/echo_ai_proofreader`, `echo_ai_rewriter`,
//!   `echo_ai_semantic_embedder`, `echo_ai_summarizer`, `echo_ai_writer`.
//!   The blink mojom interfaces they implement are traits in `blink_ai`.
//! - `content/browser/media/capture/desktop_capture_device_uma_types`.
//!
//! ## Not ported
//!
//! - The other files of the slice, which are not written yet.
//!
//! ## Tests not ported
//!
//! - None of the ported files has C++ unit tests.
//!
//! ## Differences from the C++
//!
//! - The mojo pending responder is passed as `Box<dyn ModelStreamingResponder>`;
//!   the echo implementations call it synchronously, where the C++ sends the
//!   calls over a pipe.
//! - `EchoAIProofreader`, `EchoAISummarizer` and `EchoAISemanticEmbedder` keep
//!   no responder set, since the C++ never uses its set.
//! - `IncrementDesktopCaptureCounter` takes the `Histograms` to record into.

pub mod blink_ai;
pub mod desktop_capture_device_uma_types;
pub mod echo_ai_proofreader;
pub mod echo_ai_rewriter;
pub mod echo_ai_semantic_embedder;
pub mod echo_ai_summarizer;
pub mod echo_ai_writer;
