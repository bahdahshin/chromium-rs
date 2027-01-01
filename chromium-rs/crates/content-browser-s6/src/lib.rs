// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files of Chromium's content/browser, in the prefetch,
//! renderer_host, service_worker, speech, webauth and site-isolation folders.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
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
//! - content/browser/preloading/prefetch/prefetch_data_pipe_tee.h and .cc:
//!   `prefetch_data_pipe_tee`, with its tests in `prefetch_data_pipe_tee::tests`
//!   (all 7 C++ tests, each run with both parameter values).
//! - content/browser/service_worker/service_worker_cache_writer.h and .cc:
//!   `service_worker_cache_writer`, with its tests in
//!   `service_worker_cache_writer::tests` (all 29 single C++ tests, and the
//!   2 parameterized tests with their 4 instances).
//!
//! ## Not ported
//!
//! - content/browser/speech/speech_recognition_engine.h: only the interface is
//!   ported, as above. The network engine implementations are in other files.
//!
//! ## Tests not ported
//!
//! - content/browser/web_exposed_isolation_info_unittest.cc: ported in the
//!   `web_exposed_isolation_info` tests.
//! - content/browser/service_worker/service_worker_cache_writer_unittest.cc
//!   and content/browser/preloading/prefetch/prefetch_data_pipe_tee_unittest.cc:
//!   ported, as above.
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
//! - The mojo interfaces of the service worker cache writer (`ResourceReader`,
//!   `ResourceWriter`, `DataPipeConsumer`, `WriteObserver`) and the mojo data
//!   pipes of the prefetch tee (`SourcePipe`, `TargetPipe`, `PipeFactory`) are
//!   traits, because the tree has no bindings with the same behavior. Their
//!   fakes in the tests complete each operation as a task, as mojo does.
//! - The tasks that C++ posts (and the watcher callbacks) run on a
//!   `chromium_base::task::TaskQueue`, which the caller passes in. The cache
//!   writer's `create_for_*` functions also take `crypto_s1::primitives`,
//!   because the SHA-256 checksum is computed with `crypto_s1::hash::Hasher`
//!   rather than with the C++ `crypto::hash::Hasher` class.
//! - `writer_resource_id()` checks, as the C++ `CHECK_NE` does, that the id is
//!   not `kInvalidServiceWorkerResourceId`. That constant is `-1`, from
//!   third_party/blink/public/mojom/service_worker/service_worker_database.mojom.
//! - The prefetch tee's `UmaHistogram*` calls record into a `HistogramSink`,
//!   and its destructor records the state in `Drop` for `Inner`. Tracing
//!   (`TRACE_EVENT` and `perfetto::Flow`) is not ported.
//! - The prefetch tests' fake source pipe holds 1024 bytes, as the C++ test
//!   pipe does. `GetTotalCountsForPrefix` is checked as a check of the two
//!   `CloneFailed` histogram names, since `Histograms` has no prefix query.

pub mod client_capabilities;
pub mod prefetch_data_pipe_tee;
pub mod render_frame_host_owner;
pub mod screen_state;
pub mod service_worker_cache_writer;
pub mod site_shard;
pub mod speech_recognition_engine;
pub mod speech_recognizer;
pub mod web_exposed_isolation_info;
