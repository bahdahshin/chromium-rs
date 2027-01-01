// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files of Chromium's content/browser, in the prefetch,
//! renderer_host, service_worker, speech, webauth and site-isolation folders.
//!
//! ## State
//!
//! This crate has not been accepted, because its larger files are not ported,
//! and no reviewer has compared it with the C++ yet.
//!
//! ## Ported
//!
//! - content/browser/site_shard.h and site_shard.cc: `site_shard`.
//! - content/browser/webauth/client_capabilities.h: `client_capabilities`.
//! - content/browser/renderer_host/screen_state.h and screen_state.cc:
//!   `screen_state`.
//! - content/browser/renderer_host/render_frame_host_owner.h:
//!   `render_frame_host_owner` (an interface, as a trait).
//! - content/browser/web_exposed_isolation_info.h and
//!   web_exposed_isolation_info.cc: `web_exposed_isolation_info`.
//! - content/browser/speech/speech_recognition_engine.h and
//!   speech_recognition_engine.cc: `speech_recognition_engine`.
//! - content/browser/speech/speech_recognizer.h and speech_recognizer.cc:
//!   `speech_recognizer`.
//!
//! ## Not ported
//!
//! - content/browser/preloading/prefetch/prefetch_data_pipe_tee.h and .cc:
//!   the session ended before this class was written. The chromium-mojom data
//!   pipes have no `SimpleWatcher` and no two-phase read, so the class needs a
//!   small trait for them.
//! - content/browser/service_worker/service_worker_cache_writer.h and .cc:
//!   the session ended before this class was written.
//! - content/browser/speech/speech_recognition_engine.h: only the interface is
//!   ported, as above. The network engine implementations are in other files.
//!
//! ## Tests not ported
//!
//! - content/browser/web_exposed_isolation_info_unittest.cc: ported in the
//!   `web_exposed_isolation_info` tests.
//! - content/browser/preloading/prefetch/prefetch_data_pipe_tee_unittest.cc:
//!   not ported, because the class is not ported (see above).
//! - content/browser/service_worker/service_worker_cache_writer_unittest.cc:
//!   not ported, because the class is not ported (see above).
//!
//! ## Differences from the C++
//!
//! - `RenderFrameHostOwner` takes the classes of other files as associated
//!   types.
//! - `SpeechRecognitionEngine` holds its delegate as a `Weak` reference, and
//!   the delegate is called through `RefCell`.
//! - `WebExposedIsolationInfo::write_into_trace` writes into a trait instead
//!   of a perfetto proto, and the origin is passed as bytes.
//! - `SpeechRecognizerBase` takes its listener as a generic type, because a
//!   listener cannot be null in Rust. `new` panics on `None`, as `CHECK` does.

pub mod client_capabilities;
pub mod render_frame_host_owner;
pub mod screen_state;
pub mod site_shard;
pub mod speech_recognition_engine;
pub mod speech_recognizer;
pub mod web_exposed_isolation_info;
