// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the C++ files of this slice.
//!
//! Covered files (`chrome/browser/...`):
//! - `safe_browsing/extension_telemetry/extension_telemetry_persister`
//! - `safe_browsing/incident_reporting/platform_state_store`
//! - `selection/area_of_interest`
//! - `selection/metrics_logger`
//! - `serial/serial_blocklist`
//! - `signin/bound_session_credentials/bound_session_switches`
//! - `smart_card/smart_card_reader_tracker`
//! - `speech/speech_audio_level_observer`
//! - `speech/speech_recognizer_delegate`
//! - `sync_file_system/drive_backend/callback_helper`
//! - `sync_file_system/local/local_file_sync_status`
//! - `sync_file_system/logger`
//! - `tab_list/tab_removed_reason`
//! - `text_selection/browser/selection_action_provider`
//! - `text_selection/features`
//! - `thumbnail/cc/thumbnail_capture_tracker`
//! - `ttc/core/session_controller`
//! - `ttc/core/warning_codes`
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The Windows-only functions of `platform_state_store.cc`: they build and read
//!   protobufs for the incident store. Only the Linux `Load` and `Store`, which
//!   return nothing, are ported.
//! - `SerialBlocklist::Get()`: it is a singleton over the process-wide feature
//!   list. The port takes the list in `SerialBlocklist::new`.
//! - `SpeechAudioLevelObserver` as `WebContentsUserData`: the attachment to a
//!   `WebContents` belongs to the content layer.
//! - `TabInterface`, `RenderFrameHost`, `ToolResponse`, `PendingToolCall`,
//!   `ToolDefinition`, `SessionJournal` and `Profile`: no crate has them. They
//!   are marker traits or associated types.
//! - `PromptEndpointId` of the metrics logger: no crate has its mojom, so it is
//!   defined here.
//! - Sequence and thread checks (`DCHECK_CALLED_ON_VALID_SEQUENCE`,
//!   `CHECK_CURRENTLY_ON`, `RunsTasksInCurrentSequence`): there are no threads
//!   to check here.
//! - Console logging and source locations of `sync_file_system/logger`.
//! - `SmartCardError`: defined here from the mojom, because no crate without
//!   `content-browser-s4` has it.
//!
//! ## Tests not ported
//!
//! - `platform_state_store_unittest.cc`: it is built only with
//!   `USE_PLATFORM_STATE_STORE`, which is Windows only.
//!
//! ## Differences from the C++
//!
//! - Singletons and globals are passed in: `FeatureList`, `Histograms` and
//!   `CommandLine` are arguments. The logger is the only process-wide value, in a
//!   `OnceLock`.
//! - Observers are `Rc` references, and `WeakPtr` is `Weak`. The observer lists
//!   use `RefCell`, so methods take `&self`, and no borrow is held while an
//!   observer runs.
//! - `CHECK` is `assert!`, `DCHECK` is `debug_assert!`, and `NOTREACHED` panics.
//! - Byte strings are `Vec<u8>`, and UTF-16 strings are `Vec<u16>`.
//! - Variadic callbacks take one argument: a tuple when there are several.

pub mod area_of_interest;
pub mod bound_session_switches;
pub mod callback_helper;
pub mod extension_telemetry_persister;
pub mod local_file_sync_status;
pub mod logger;
pub mod metrics_logger;
pub mod platform_state_store;
pub mod selection_action_provider;
pub mod serial_blocklist;
pub mod session_controller;
pub mod smart_card_reader_tracker;
pub mod speech_audio_level_observer;
pub mod speech_recognizer_delegate;
pub mod tab_removed_reason;
pub mod text_selection_features;
pub mod thumbnail_capture_tracker;
pub mod warning_codes;

#[cfg(test)]
mod test_util;
