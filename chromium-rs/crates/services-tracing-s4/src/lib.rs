// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium's `services/tracing`, and of the files
//! that its slice covers from `services/image_annotation` and
//! `services/metrics`.
//!
//! ## State
//!
//! This crate has not been accepted, because callbacks run at once, where the
//! C++ posts them.
//!
//! ## Files ported
//!
//! - `services/tracing/public/mojom/data_source_config_mojom_traits.h` and
//!   `.cc`, in [`data_source_config_mojom_traits`].
//! - `services/tracing/public/mojom/data_source_descriptor_mojom_traits.h` and
//!   `.cc`, in [`data_source_descriptor_mojom_traits`].
//! - `services/tracing/public/mojom/interceptor_config_mojom_traits.h` and
//!   `.cc`, in [`interceptor_config_mojom_traits`].
//! - `services/tracing/public/mojom/trace_config_mojom_traits.h` and `.cc`, in
//!   [`trace_config_mojom_traits`].
//! - `services/tracing/trace_json_exporter_service.h` and `.cc`, in
//!   [`trace_json_exporter_service`]. Its worker is not ported, see below.
//! - `services/image_annotation/image_annotation_utils.h` and `.cc`, in
//!   [`image_annotation_utils`].
//! - `services/image_annotation/image_annotation_metrics.h` and `.cc`, in
//!   [`image_annotation_metrics`].
//! - `services/image_annotation/public/cpp/image_processor.h` and `.cc`, in
//!   [`image_processor`].
//! - `services/metrics/public/cpp/metrics_utils.h` and `.cc`, in
//!   [`metrics_utils`].
//! - `services/metrics/public/cpp/ukm_recorder_impl_utils.h` and `.cc`, in
//!   [`ukm_recorder_impl_utils`].
//! - `services/metrics/public/cpp/ukm_source.h` and `.cc`, in [`ukm_source`].
//!
//! Two modules are not C++ files of the slice. [`perfetto`] holds plain structs
//! for the Perfetto config classes that the traits convert, since Perfetto is
//! not ported. [`uma`] stands in for the `UMA_HISTOGRAM_*` macros and records
//! into a per-thread histogram store.
//!
//! ## Not ported
//!
//! - `services/metrics/public/cpp/metrics_export.h`: the `METRICS_EXPORT`
//!   macro only sets symbol visibility, which Rust does not need.
//! - `TraceJsonExporterService::Worker::CreateTaskRunner`: it makes a
//!   background sequence. This port runs the export on the calling thread.
//! - The trace processor (Perfetto's `TraceProcessorStorage` and its JSON
//!   export) is not ported. [`trace_json_exporter_service::TraceProcessor`] is
//!   the trait that the caller supplies.
//! - `LOG(WARNING)` and `DVLOG` calls, which only log. The messages are not
//!   written anywhere.
//! - `DCHECK_CALLED_ON_VALID_SEQUENCE`, because there are no sequence checks.
//! - Skia drawing and JPEG encoding. [`image_processor::ImageBackend`] and
//!   [`ui_gfx_codec_s1::skia::SkiaCodecs`] are supplied by the caller.
//!
//! ## Tests not ported
//!
//! - `services/image_annotation/public/cpp/image_processor_unittest.cc`:
//!   `ImageContent` needs a real JPEG codec, and compares decoded pixels.
//!   `DestroyedDuringGetPixels` needs mojo disconnects and the thread pool.
//!   `NullImage` is ported as `null_image_gives_empty_bytes_and_records_zero_pixels`.
//! - `services/tracing/trace_json_exporter_service_unittest.cc`: all four
//!   tests (`ExportValidTraceToJson`, `ExportWithAgentLabelFilter`,
//!   `ExportMalformedTraceDoesNotCrash` and `ExportHandlesJsonConsumerDisconnect`)
//!   use real Perfetto traces and protos. The export and the buffering are
//!   tested with a fake processor in `trace_json_exporter_service::tests`.
//! - `services/metrics/public/cpp/metrics_utils_unittest.cc`: all tests are
//!   ported in [`metrics_utils`].
//!
//! ## Differences from the C++
//!
//! - `base::TimeTicks::Now()` is not a process-wide function here. The caller
//!   gives the time to [`ukm_source::UkmSource::new`] and
//!   [`ukm_source::UkmSource::from_navigation_data`].
//! - The Android activity type state is per thread, where the C++ has one
//!   global. [`ukm_source::UkmSource::set_android_activity_type_state`] sets it
//!   for the calling thread.
//! - An activity type that is not listed is not written to the proto, where the
//!   C++ hits `NOTREACHED`.
//! - A URL spec is converted to a proto string with lossy UTF-8. Canonical
//!   specs are ASCII, so nothing is lost in practice.
//! - The trace exporter runs synchronously. A data pipe cannot be waited on, so
//!   an empty proto pipe that is still open, or a full JSON pipe, fails the
//!   export. A second `ExportJson` during an export is ignored, and its
//!   callback is not run.
//! - The image processor scales and encodes on the calling thread, and calls
//!   the callback before `get_jpg_image_data` returns.
//! - The image processor always calls the callback. The C++ drops it, and does
//!   not call it, when the processor is destroyed during `get_pixels`. In this
//!   port the processor is borrowed during that call, so it cannot be destroyed
//!   there. That is why `DestroyedDuringGetPixels` is not ported.
//! - `ImageProcessor::get_pending_remote` takes the task queue that the pipe
//!   is made on, and an `Rc` of the processor, which the receiver set keeps.

pub mod data_source_config_mojom_traits;
pub mod data_source_descriptor_mojom_traits;
pub mod image_annotation_metrics;
pub mod image_annotation_utils;
pub mod image_processor;
pub mod interceptor_config_mojom_traits;
pub mod metrics_utils;
pub mod perfetto;
pub mod trace_config_mojom_traits;
pub mod trace_json_exporter_service;
pub mod ukm_recorder_impl_utils;
pub mod ukm_source;
pub mod uma;
