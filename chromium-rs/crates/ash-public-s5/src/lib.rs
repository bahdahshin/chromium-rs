// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of `ash/public/cpp` and of `ash` in this slice: the
//! ambient preferences and resource names, the Ash typography, the singleton
//! interfaces of the ash public API, the session types and observers, the
//! tab cluster, the shelf constants and delegates, and the Quick Insert media.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files
//!
//! - `ash/public/cpp/ambient/ambient_prefs.h`
//! - `ash/public/cpp/ash_typography.h`, `ash/public/cpp/ash_typography.cc`
//! - `ash/public/cpp/auth/active_session_auth_controller.h` and `.cc`
//! - `ash/public/cpp/clipboard_image_model_factory.h` and `.cc`
//! - `ash/public/cpp/feature_discovery_duration_reporter.h` and `.cc`
//! - `ash/public/cpp/ime_info.h` and `.cc`
//! - `ash/public/cpp/kiosk_app_menu.h` and `.cc`
//! - `ash/public/cpp/message_center/arc_notification_manager_base.h` and `.cc`
//! - `ash/public/cpp/nearby_share_delegate.h`
//! - `ash/public/cpp/night_light_controller.h` and `.cc`
//! - `ash/public/cpp/privacy_screen_dlp_helper.h` and `.cc`
//! - `ash/public/cpp/projector/projector_client.h` and `.cc`
//! - `ash/public/cpp/scanner/scanner_feedback_info.h` and `.cc`
//! - `ash/public/cpp/session/session_observer.h` and `.cc`
//! - `ash/public/cpp/session/user_info.h` and `.cc`
//! - `ash/public/cpp/session/session_types.h` and `.cc`
//! - `ash/public/cpp/style/dark_light_mode_controller.h` and `.cc`
//! - `ash/public/cpp/system/anchored_nudge_manager.h` and `.cc`
//! - `ash/public/cpp/tab_cluster/tab_cluster_ui_item.h` and `.cc`
//! - `ash/public/cpp/tab_cluster/tab_cluster_ui_controller.h` and `.cc`
//! - `ash/public/cpp/wallpaper/wallpaper_controller_observer.h` and `.cc`
//! - `ash/shutdown_reason.h` and `.cc`
//! - `ash/ambient/resources/ambient_animation_resource_constants.h`
//! - `ash/user_education/user_education_delegate.h`
//! - `ash/metrics/deferred_metrics_reporter.h` and `.cc`
//! - `ash/glanceables/classroom/glanceables_classroom_client.h`
//! - `ash/glanceables/common/glanceables_view_id.h`
//! - `ash/app_list/grid_index.h` and `.cc`
//! - `ash/app_list/model/app_list_item_observer.h` and `.cc`
//! - `ash/quick_insert/quick_insert_rich_media.h` and `.cc`
//! - `services/viz/public/cpp/compositing/video_capture_target_mojom_traits.h`
//! - `services/device/generic_sensor/platform_sensor_reader_win_base.h`
//! - `ash/shelf/scrollable_shelf_constants.h`
//! - `ash/shelf/shelf_tooltip_delegate.h`
//!
//! Each C++ file pair is one module with the same name. Names that are the same
//! in two C++ files are kept apart by their folder (for example
//! `session_user_info` for `session/user_info.h`).
//!
//! Singletons (`Foo::Get()`) are a thread-local slot of `Weak` trait objects,
//! in [`singleton`]. The C++ constructor becomes `register`, which returns a
//! guard; dropping the guard is the C++ destructor.
//!
//! ## Not ported
//!
//! - `AnchoredNudgeManager::Get`, its constructor and its destructor. The
//!   singleton slot would need the types `AnchoredNudgeData` and
//!   `ScopedNudgePause`, and `AnchoredNudgeData` has no definition in the
//!   source tree, only a forward declaration.
//! - The dispatch from the `SessionController` of `ash-public-s1` to the
//!   observers. Its `SessionObserver` is a marker trait without methods, so the
//!   methods of [`session_observer::SessionObserver`] cannot be called through
//!   it. [`session_observer::ScopedSessionObserver`] takes the two calls of the
//!   controller, `AddObserver` and `RemoveObserver`, as the trait
//!   [`session_observer::SessionObserverRegistry`].
//! - `AppListItemObserver::~AppListItemObserver`. Its `CHECK` that the observer
//!   has left its list has no equivalent, since `ObserverList` holds weak
//!   references.
//!
//! ## Tests not ported
//!
//! The C++ files of this slice have no unit tests of their own. The unit tests
//! that include these headers test other classes, such as the night light
//! controller of `ash/system`, whose implementation file is not in this slice.
//! The Quick Insert tests only pass the media types of `ash/quick_insert` as
//! inputs to other classes. The tests here check the constants and the logic
//! of this port.
//!
//! ## Differences from the C++
//!
//! - The typography contexts and styles are enums. The C++ numbers continue
//!   those of `views::style`; no code in this crate reads the numbers.
//! - A `views` style that is not an Ash style is `None`.
//! - `std::u16string` fields are `Vec<u16>`.
//! - Observers are `ObserverList`s of `Weak` references, in `chromium-base`.
//! - Classes defined outside this slice are marker traits or associated types:
//!   `ActiveSessionFingerprintClient`, `MessageCenter`,
//!   `ArcNotificationManagerDelegate`, and the types of the user education
//!   delegate and of the anchored nudge manager.
//! - `AuraWindow` stands for `aura::Window`. The C++ `raw_ptr` is a `Weak`.
//! - The non-const C++ methods of `NearbyShareDelegate` and of
//!   `ShelfTooltipDelegate` take `&mut self`. The singleton interfaces take
//!   `&self`, since they are shared through `Rc`.
//! - The views and windows that `ShelfTooltipDelegate` returns as pointers are
//!   returned as borrows of the delegate, not as owned values.
//! - `GetBaseStoragePath` returns `None` where the C++ returns false.
//! - `UserInfo` equality does not compare `is_managed`, as in the C++.
//! - `IsNewUser` returns a copy of the optional, not a reference.
//! - `TabClusterUIController` shares its items as `Rc`, and `AddTabItem` returns
//!   the shared handle.
//! - `NightLightObservers` is the observer list of a `NightLightController`
//!   implementation.
//! - The `mojo` traits of the viz target read their fields through the traits
//!   `SubTargetDataView` and `TargetDataView`, since `chromium-mojom` has no
//!   generated `DataView` for them.
//! - `ScopedPlatformSensorReaderWinBase` is a `Box`, without the
//!   `OnTaskRunnerDeleter`.

pub mod active_session_auth_controller;
pub mod ambient_animation_resource_constants;
pub mod ambient_prefs;
pub mod anchored_nudge_manager;
pub mod app_list_item_observer;
pub mod arc_notification_manager_base;
pub mod ash_typography;
pub mod clipboard_image_model_factory;
pub mod dark_light_mode_controller;
pub mod deferred_metrics_reporter;
pub mod feature_discovery_duration_reporter;
pub mod glanceables_classroom_client;
pub mod glanceables_view_id;
pub mod grid_index;
pub mod ime_info;
pub mod kiosk_app_menu;
pub mod nearby_share_delegate;
pub mod night_light_controller;
pub mod platform_sensor_reader_win_base;
pub mod privacy_screen_dlp_helper;
pub mod projector_client;
pub mod quick_insert_rich_media;
pub mod scanner_feedback_info;
pub mod scrollable_shelf_constants;
pub mod session_observer;
pub mod session_types;
pub mod session_user_info;
pub mod shelf_tooltip_delegate;
pub mod shutdown_reason;
pub mod singleton;
pub mod tab_cluster_ui_controller;
pub mod tab_cluster_ui_item;
pub mod user_education_delegate;
pub mod video_capture_target_mojom_traits;
pub mod wallpaper_controller_observer;
