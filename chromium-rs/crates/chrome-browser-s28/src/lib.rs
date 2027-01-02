// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of slice 28 of Chromium's `chrome/browser` (the TTC
//! debug and core files, and a set of `ui/` files).
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//! - `chrome/browser/ttc/core/session_inactivity_detector.h` and `.cc`
//! - `chrome/browser/ttc/debug/ttc_session_audio_recorder.h` and `.cc`
//! - `chrome/browser/ui/ash/input_method/input_method_menu_manager.h` and `.cc`
//! - `chrome/browser/ui/ash/read_write_cards/read_write_cards_manager.h` and `.cc`
//! - `chrome/browser/ui/ash/shelf/arc_app_shelf_id.h` and `.cc`
//! - `chrome/browser/ui/bookmarks/bookmark_drag_drop.h` and `.cc`
//! - `chrome/browser/ui/browser_window/public/browser_collection.h`, as the trait `BrowserCollection`,
//!   and the methods of `chrome/browser/ui/browser_window/internal/browser_collection.cc`
//! - `chrome/browser/ui/commerce/commerce_page_action_controller.h` and `.cc`
//! - `chrome/browser/ui/search/ntp_user_data_types.h`
//! - `chrome/browser/ui/side_panel/side_panel_entry_scope.h` and `.cc`
//! - `chrome/browser/ui/signin/signin_modal_dialog.h` and `.cc`
//! - `chrome/browser/ui/simple_message_box.h`
//! - `chrome/browser/ui/tab_modal_confirm_dialog_delegate.h` and `.cc`
//! - `chrome/browser/ui/views/autofill/payments/dialog_view_ids.h`
//! - `chrome/browser/ui/views/payments/validation_delegate.h` and `.cc`
//! - `chrome/browser/ui/views/relaunch_notification/relaunch_required_timer_internal.h` and `.cc`
//! - `chrome/browser/ui/views/relaunch_notification/relaunch_required_timer.h` and `.cc`
//! - `chrome/browser/ui/views/web_apps/isolated_web_apps/callback_delayer.h` and `.cc`
//! - `chrome/browser/ui/webui/ash/mako/url_constants.h` and `.cc`
//! - `chrome/browser/ui/webui/ash/parent_access/parent_access_state_tracker.h` and `.cc`
//! - `chrome/browser/ui/webui/history/history_ui_platform_handlers.h`, as the constants and the trait `HistoryUiPlatformHandlers`
//! - `chrome/browser/ui/webui/intro/finish_or_continue_handler.h` and `.cc`
//! - `chrome/browser/ui/webui/metrics_handler.h` and `.cc`
//! - `chrome/browser/ui/webui/settings/settings_element_ids.h` and `.cc`
//! - `chrome/browser/ui/webui/top_chrome/webui_contents_warmup_level.h` and `.cc`
//!
//! ## Tests ported
//! - `ttc/debug/ttc_session_audio_recorder_unittest.cc` (13 tests)
//! - `ui/ash/input_method/input_method_menu_manager_unittest.cc` (3 tests)
//! - `ui/ash/shelf/arc_app_shelf_id_unittest.cc` (2 tests, plus one for `Ord`)
//! - `ui/views/relaunch_notification/relaunch_required_timer_internal_unittest.cc` (2 tests)
//! - `ui/views/web_apps/isolated_web_apps/callback_delayer_unittest.cc` (3 tests)
//!
//! ## Not ported
//! - `browser_collection.h`: the trait takes the accessors of the browser type
//!   (its native window, session id and tab host) as trait methods, since
//!   `BrowserWindowInterface` and `TabInterface` are not ported here.
//! - `history_ui_platform_handlers.h`: the six functions are the trait
//!   `HistoryUiPlatformHandlers`. Its implementations are per platform, and
//!   they create mojom handlers that no crate has, so only the types are
//!   associated types.
//! - `simple_message_box.h`: the functions are implemented per platform. The
//!   trait `SimpleMessageBox` has their signatures, and no implementation.
//! - `bookmark_drag_drop.h`: `DragBookmarks` and `DragBookmarksForTest` are
//!   defined in `chrome/browser/ui/views/bookmarks/bookmark_drag_drop_views.cc`,
//!   which is in another slice.
//! - `tab_modal_confirm_dialog_delegate.h`: `content::WebContentsObserver` is
//!   not a base class. `did_start_loading` is called by the WebContents.
//!
//! ## Differences from the C++
//! - Singletons (`InputMethodMenuManager::GetInstance`) are `thread_local!`
//!   instances, one per thread.
//! - `ReadWriteCardsManager` keeps its global instance in a
//!   `ReadWriteCardsManagerSlot` that the owner holds, as the C++ keeps
//!   `g_instance`.
//! - Observers and callbacks that C++ holds as raw pointers are held as `Weak`.
//!   Timers are tasks on a `TaskQueue`, cancelled by their `TaskId`.
//! - `SessionInactivityDetector` reads its feature parameters from a
//!   `FeatureList` passed to its constructor, and holds the controller as an `Rc`.
//! - `RelaunchRequiredTimer` and `CallbackDelayer` take the `TaskQueue` that
//!   supplies their time and timers.
//! - The text of `IDS_OK` and `IDS_CANCEL` comes from a lookup in the trait of
//!   `TabModalConfirmDialogDelegate`. Resource numbers are not invented.
//! - `MetricsHandler` records histograms in a `Histograms` and computed actions
//!   in a log, which are global in C++. `recordInHistogram` checks its maximum,
//!   but does not store it, since `Histograms` keeps only the samples.
//! - `CommercePageActionControllerBase::notify_host` posts to the queue passed
//!   to its constructor, instead of the current sequence.

pub mod arc_app_shelf_id;
pub mod bookmark_drag_drop;
pub mod browser_collection;
pub mod callback_delayer;
pub mod commerce_page_action_controller;
pub mod dialog_view_ids;
pub mod finish_or_continue_handler;
pub mod history_ui_platform_handlers;
pub mod input_method_menu_manager;
pub mod mako_url_constants;
pub mod metrics_handler;
pub mod ntp_user_data_types;
pub mod parent_access_state_tracker;
pub mod read_write_cards_manager;
pub mod relaunch_required_timer;
pub mod relaunch_required_timer_internal;
pub mod session_inactivity_detector;
pub mod settings_element_ids;
pub mod side_panel_entry_scope;
pub mod signin_modal_dialog;
pub mod simple_message_box;
pub mod tab_modal_confirm_dialog_delegate;
pub mod ttc_session_audio_recorder;
pub mod validation_delegate;
pub mod webui_contents_warmup_level;
