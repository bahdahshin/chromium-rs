// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files of one slice of Chromium's segmentation platform and
//! WebM parser.
//!
//! The module of a file is its path under `components/` or `media/`, so
//! `components/segmentation_platform/internal/execution/processing/feature_aggregator_impl.h`
//! is `segmentation_platform::internal::execution::processing::feature_aggregator_impl`
//! and `media/formats/webm/opus_packet_builder.h` is `media::formats::webm::opus_packet_builder`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `components/segmentation_platform/internal/execution/processing/sync_device_info_observer.h`:
//!   the `InputDelegate` trait of `components-segmentation-platform-s1` is not
//!   implemented. That trait takes an empty `FeatureProcessorState`
//!   placeholder, while the observer needs the `FeatureProcessorState` of
//!   `components-variations-s4`. The observer has an inherent `process` method
//!   with that state instead.
//! - `ModelProvider` keeps no update callback in the Rust trait. The C++
//!   provider keeps the `ModelUpdatedCallback` it got from `InitAndFetchModel`
//!   and calls it later. The manager keeps a copy of the callback it gives to
//!   each server provider.
//! - The `LOG`, `VLOG` and `DVLOG` messages are not ported, in any file of the
//!   slice. The `MEDIA_LOG` messages of `webm_content_encodings_client` are
//!   written to the `MediaLog` of `media-base-s6`, with the same text.
//! - The `kOpusFrameDurationsMu` table of `webm_cluster_parser.h` is not
//!   ported as a module. Its values are copied into
//!   `media::formats::webm::opus_packet_builder`.
//! - The HDR metadata of `webm_colour_parser`, `SetCLLI` and `SetMDCV`, is
//!   ported through the `chromium-mojom` types, which are added to
//!   `Cargo.toml` for that purpose.
//!
//! ## Tests not ported
//!
//! No listed test is missing. The sync observer test module has one extra
//! test, `registration_is_removed_on_drop`, for the `Drop` of the observer.
//!
//! ## Differences from the C++
//!
//! - Module paths are the C++ paths under `components/` or `media/`. The
//!   crate has no `components/` or `media/` directories of its own.
//! - `ModelManagerImpl` owns its segment ids, and shares the clock and the
//!   database through `Rc`. The database callbacks hold a `Weak` pointer to the
//!   shared state, as the C++ `WeakPtr`s do. The database is a local trait,
//!   `SegmentInfoStore`, which `SegmentInfoDatabase` implements.
//! - `FeatureAggregatorImpl`: an unknown aggregation (C++ `NOTREACHED`) gives
//!   `None`. A zero bucket duration skips the samples, instead of dividing by
//!   zero. A bucket count that does not fit a `usize` gives `None`.
//! - `SyncDeviceInfoObserver::new` takes the tracker as an `Rc` and the task
//!   queue as a `TaskQueue`. The C++ `CHECK`s are `assert_eq!`s. Its clock is
//!   the wall clock, because the `system_clock` of the scheduler port is
//!   private.
//! - `ModelExecutionSchedulerImpl` takes its collaborators in a
//!   `SchedulerDependencies` struct. The executor's callback queues the result,
//!   and the owner calls `run_completed_executions` to run
//!   `on_model_execution_completed`. A cancelled request is never queued.
//! - `webm_colour_parser`: `WebMParserClient::on_list_start` accepts the list,
//!   and `list_client` returns the child client, as the C++ `OnListStart`
//!   returns a pointer.
//! - `webm_content_encodings_client`: `ContentEncoding` is defined in the module,
//!   with `scope` as a bit mask, because the `Scope` enum of
//!   `media-parsers-s1` cannot hold combined values. `content_encodings()`
//!   returns `None` before the list is ready.
//! - `opus_packet_builder`: `OpusPacket::new` returns `None` for an out-of-range
//!   config or frame count, instead of reading past the table.
//! - The C++ `DCHECK`s on the order of the WebM elements are checked at run
//!   time, and return `false`.

pub mod media;
pub mod segmentation_platform;
