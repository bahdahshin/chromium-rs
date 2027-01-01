// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of a slice of `chrome/browser` (the files listed below).
//!
//! ## State
//!
//! This crate has not been accepted, because no reviewer has compared it with
//! the C++ yet.
//!
//! ## Files ported
//!
//! - `chrome/browser/pwc/pwc_content_settings_policy.h` and `.cc`:
//!   [`pwc_content_settings_policy`].
//! - `chrome/browser/safe_browsing/incident_reporting/incident.h` and `.cc`:
//!   [`safe_browsing_incident`].
//! - `chrome/browser/search_integrity/search_integrity_allowlist.h` and `.cc`:
//!   [`search_integrity_allowlist`].
//! - `chrome/browser/selection/features.h` and `.cc`: [`selection_features`].
//! - `chrome/browser/speech/extension_api/tts_extension_api_constants.h`:
//!   [`tts_extension_api_constants`].
//! - `chrome/browser/sync_file_system/drive_backend/drive_backend_constants.h`
//!   and `.cc`: [`drive_backend_constants`].
//! - `chrome/browser/sync_file_system/subtree_set.h` and `.cc`: [`subtree_set`].
//! - `chrome/browser/sync_file_system/drive_backend/task_dependency_manager.h`
//!   and `.cc`: [`task_dependency_manager`].
//! - `chrome/browser/tab/storage_id.h` and `.cc`: [`tab_storage_id`].
//! - `chrome/browser/tips/core/tips_types.h` and `.cc`: [`tips_types`].
//! - `chrome/browser/ttc/app/public/audio_controller.h` and `.cc`:
//!   [`ttc_app_audio_controller`].
//! - `chrome/browser/ttc/core/features.h` and `.cc`: [`ttc_core_features`].
//! - `chrome/browser/ttc/core/speech/speech_source.h`: [`ttc_core_speech_source`].
//! - `chrome/browser/ttc/core/states.h` and `.cc`: [`ttc_core_states`].
//! - `chrome/browser/ui/ash/input_method/input_method_menu_item.h` and `.cc`:
//!   [`input_method_menu_item`].
//! - `chrome/browser/tab_contents/web_contents_collection.h` and `.cc`:
//!   [`tab_contents_web_contents_collection`].
//! - `chrome/browser/text_selection/selection_classifier.h` and `.cc`:
//!   [`text_selection_selection_classifier`].
//! - `chrome/browser/ttc/core/eval_audio_controller.h` and `.cc`:
//!   [`ttc_core_eval_audio_controller`].
//! - `chrome/browser/ttc/core/voice_focused_contents_tracker.h` and `.cc`:
//!   [`ttc_core_voice_focused_contents_tracker`].
//! - `chrome/browser/ui/download/download_display.h` and `.cc`:
//!   [`ui_download_download_display`].
//! - `chrome/browser/ui/find_bar/find_bar.h`: [`ui_find_bar_find_bar`].
//! - `chrome/browser/ui/autofill/bubble_controller_base.h`:
//!   [`ui_autofill_bubble_controller_base`].
//! - `chrome/browser/ui/autofill/payments/payments_view_factory.h`:
//!   [`ui_autofill_payments_payments_view_factory`].
//!
//! ## Not ported
//!
//! - `VoiceFocusedContentsTracker::Create()` is declared in
//!   `voice_focused_contents_tracker.h` and defined in the desktop and Android
//!   files, `voice_focused_contents_tracker_desktop.cc` and
//!   `voice_focused_contents_tracker_android.cc`. Those files need the profile
//!   and its browser window list, which no crate has. They are not in this
//!   crate. The tracker base is [`ttc_core_voice_focused_contents_tracker`].
//!
//! ## Tests not ported
//!
//! All tests of the ported files are ported: the four `TEST`s of
//! `task_dependency_manager_unittest.cc`, the `TEST` of `subtree_set_unittest.cc`
//! and `input_method_menu_item_unittest.cc`, which has no tests.
//!
//! The files added in this round have no C++ unit test of their own. They have
//! the tests written here, whose expected values are read from the C++. The
//! C++ tests in their folders are browser tests, and tests of other files, and
//! `voice_focused_contents_tracker_android_unittest.cc`, which is compiled for
//! Android only. None of them is ported.
//!
//! ## Differences from the C++
//!
//! - `WebContentsCollection` keeps its forwarders in a map, as the C++ does.
//!   The event methods of [`tab_contents_web_contents_collection`] are called by
//!   the event dispatcher of the contents. The C++ forwarder is itself a
//!   `WebContentsObserver`.
//! - The text selection, eval audio and voice tracker classes use `Rc` and
//!   `Weak` where the C++ uses raw or weak pointers.
//! - `EvalAudioController::GetWeakPtr()` takes the `Rc` that owns the controller.
//! - The voice tracker gets the [`chromium_base::task::TaskQueue`] to post its
//!   first notification to, as the C++ uses the current sequence.
//! - `ProgressInfo` has a `Default` with `progress_certain` true, as the C++
//!   default member initializer has.
//! - The payments view factory, the download display, the find bar and the
//!   bubble controller are traits. Their classes belong to other slices, and
//!   are associated types.
//! - `base::Singleton<SearchEngineAllowlist>` is a thread-local instance, used
//!   through `with_instance`.
//! - `tabs_pb::Token` has no Rust module in `chromium-proto`. The token
//!   conversions in [`tab_storage_id`] take it through a small trait.
//! - `ui::ime::InputMethodMenuItem::ToString` prints the `bool` as `0` or `1`,
//!   as the C++ stream does.
//! - `TaskDependencyManager` checks the C++ destructor conditions in `Drop`.
//! - `Incident` is a trait, and the payload is held by `IncidentBase`.
//! - `ttc::SpeechSource`, `ttc::AudioController` and its observer are traits,
//!   because their implementations are in other files.
//! - The `static_assert` on `BUILDFLAG(ENABLE_EXTENSIONS_CORE)` in
//!   `tts_extension_api_constants.h` is not repeated.

pub mod drive_backend_constants;
pub mod input_method_menu_item;
pub mod pwc_content_settings_policy;
pub mod safe_browsing_incident;
pub mod search_integrity_allowlist;
pub mod selection_features;
pub mod subtree_set;
pub mod tab_contents_web_contents_collection;
pub mod tab_storage_id;
pub mod task_dependency_manager;
pub mod text_selection_selection_classifier;
pub mod tips_types;
pub mod ttc_app_audio_controller;
pub mod ttc_core_eval_audio_controller;
pub mod ttc_core_features;
pub mod ttc_core_speech_source;
pub mod ttc_core_states;
pub mod ttc_core_voice_focused_contents_tracker;
pub mod tts_extension_api_constants;
pub mod ui_autofill_bubble_controller_base;
pub mod ui_autofill_payments_payments_view_factory;
pub mod ui_download_download_display;
pub mod ui_find_bar_find_bar;
