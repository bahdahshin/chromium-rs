// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the C++ files of `chrome/browser/ui` in this slice.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//! - `chrome/browser/ui/extensions/settings_overridden_dialog_controller.h` and `.cc`
//! - `chrome/browser/ui/immersive/immersive_mode_controller.h` and `.cc`
//! - `chrome/browser/ui/omnibox/omnibox_popup_state_manager.h` and `.cc`
//! - `chrome/browser/ui/page_action/page_action_icon_type.h`
//! - `chrome/browser/ui/read_anything/read_anything_enums.h`
//! - `chrome/browser/ui/search_promotion/register_search_promotion_task.h` and `.cc`
//! - `chrome/browser/ui/side_panel/side_panel_enums_utils.h`
//! - `chrome/browser/ui/signin/chrome_signout_confirmation_prompt.h` and `.cc`
//! - `chrome/browser/ui/tabs/vertical_tab_strip_metrics.h` and `.cc`
//! - `chrome/browser/ui/views/media_preview/media_preview_metrics.h` and `.cc`
//! - `chrome/browser/ui/views/payments/payment_request_dialog_view_ids.h`
//! - `chrome/browser/ui/webui/ash/edu_coexistence/edu_coexistence_state_tracker.h` and `.cc`
//! - `chrome/browser/ui/webui/ash/lobster/lobster_mojom_traits.h`
//! - `chrome/browser/ui/webui/ash/parent_access/parent_access_metrics_utils.h` and `.cc`
//! - `chrome/browser/ui/webui/ash/settings/constants/constants_util.h` and `.cc`
//! - `chrome/browser/ui/webui/drive_picker_host/drive_picker_host_request.h` and `.cc`
//! - `chrome/browser/ui/webui/search_engine_choice/search_engine_choice_handler.h` and `.cc`
//!
//! ## Not ported
//! - `immersive_mode_controller.h`: `chrome::CreateImmersiveModeController` has a
//!   Mac branch, which is not ported. On ChromeOS and Linux it makes
//!   `ImmersiveModeControllerChromeos` or `ImmersiveModeControllerStub`, which are
//!   classes of `chrome/browser/ui/views/frame` that no crate has. The function
//!   takes them through `ImmersiveModeControllerFactory`.
//!
//! ## Tests not ported
//! None. The only unit test of the slice, `media_preview_metrics_unittest.cc`,
//! is ported in full.
//!
//! ## Differences from the C++
//! - Histograms and user actions go to a recorder that is per thread (`uma`).
//!   Custom-range histograms record the lower bound of the bucket, and the
//!   linear histograms record the sample as given: their bucket layout is not
//!   modelled. Tests read the samples with `uma::histograms()`.
//! - `EduCoexistenceStateTracker::Get()` is a thread-local singleton, used
//!   through `with_instance`. Methods that C++ calls a callback return it as a
//!   closure, which the caller runs after the borrow of the singleton has ended.
//!   `on_dialog_closed` returns one such call: the pending consent callback with
//!   `false`, then the histogram and the removal of the state, in the order of
//!   the C++ code. The state is still there while the callback runs.
//! - The `CHECK`s with `base::NotFatalUntil::M162` of the tracker are `assert!`s,
//!   so they always panic when they fail.
//! - Observers are held as `Rc`, with weak references in the observer list, as
//!   `chromium_base::observers::ObserverList` does.
//! - `std::u16string` text is a `Vec<u16>`, so that unpaired surrogates are kept.
//! - `ImmersiveModeController::From` is the generic `from_browser::<C>`, which
//!   returns the concrete controller type. The registration in the host is the
//!   `register_controller` guard, which the concrete controller keeps.
//! - `image_fetcher::ImageFetcher` and `BrowserView` are empty stand-in traits.
//! - Generated mojom types that are not in `chromium-mojom` are declared here with
//!   the values of their `.mojom` files: `ReadAnythingOpenTrigger`,
//!   `parent_access_ui::mojom::ParentAccessParams::FlowType`, the `lobster::mojom`
//!   enums `StatusCode` and `WebUIMetricEvent` (in `lobster_mojom_traits::mojom`),
//!   the `chromeos::settings::mojom` enums `Section`, `Subpage` and `Setting` (in
//!   `constants_util::mojom`, with their lists generated from the `.mojom` files),
//!   and the interface `search_engine_choice::mojom::PageHandler` with its
//!   `ScrollState` (in `search_engine_choice_handler`). Rust names drop the `k`,
//!   and a name that starts with a digit gets a `K` in front, as in `K24HourClock`.
//! - `lobster_mojom_traits`: the C++ `EnumTraits::FromMojom` functions return
//!   `None` for the values that have no Rust result: `kOk` of `StatusCode`, and
//!   `kUnknown` of `WebUIMetricEvent`. The data view of `FeedbackPreviewDataView`
//!   is not in `chromium-mojom`, so `feedback_preview_read` takes no input and
//!   always returns false.
//! - `SearchEngineChoiceHandler::new` returns an `Rc`. The receiver is bound to a
//!   target that holds a `Weak` reference to the handler, so the receiver does not
//!   keep the handler alive.
//! - `DrivePickerHostRequest` takes the type of the pending remote as a parameter.
//! - Android-only values (`kWindowResized`) and deprecated page action icon values
//!   are left out.

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

mod uma;

pub mod chrome_signout_confirmation_prompt;
pub mod constants_util;
pub mod drive_picker_host_request;
pub mod edu_coexistence_state_tracker;
pub mod immersive_mode_controller;
pub mod lobster_mojom_traits;
pub mod media_preview_metrics;
pub mod omnibox_popup_state_manager;
pub mod page_action_icon_type;
pub mod parent_access_metrics_utils;
pub mod payment_request_dialog_view_ids;
pub mod read_anything_enums;
pub mod register_search_promotion_task;
pub mod search_engine_choice_handler;
pub mod settings_overridden_dialog_controller;
pub mod side_panel_enums_utils;
pub mod vertical_tab_strip_metrics;
