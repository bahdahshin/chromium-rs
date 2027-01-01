// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `third_party/blink` and `ui/base`.
//!
//! ## State
//!
//! This crate has not been accepted, because several files are not ported,
//! though what they need exists.
//!
//! ## Files ported
//! - `ui/base/accelerators/menu_label_accelerator_util_linux.{h,cc}`:
//!   [`menu_label_accelerator_util_linux`].
//! - `third_party/blink/public/common/context_menu_data/menu_item_info.h`:
//!   [`menu_item_info`].
//! - `ui/base/interaction/anchored_dialog_registry.{h,cc}`:
//!   [`anchored_dialog_registry`], with its unit tests.
//! - `third_party/blink/renderer/modules/notifications/notification_metrics.{h,cc}`:
//!   [`notification_metrics`].
//! - `ui/base/ime/ash/typing_session_manager.{h,cc}`: [`typing_session_manager`].
//! - `ui/base/prediction/empty_predictor.{h,cc}`: [`empty_predictor`].
//! - `ui/base/prediction/linear_predictor.{h,cc}`: [`linear_predictor`].
//! - `ui/base/prediction/least_squares_predictor.{h,cc}`:
//!   [`least_squares_predictor`].
//! - `ui/base/resource/scoped_startup_resource_bundle.{h,cc}`:
//!   [`scoped_startup_resource_bundle`].
//! - `third_party/blink/public/platform/media/video_capture.h`:
//!   [`video_capture`].
//! - `third_party/blink/renderer/platform/video_capture/video_capturer_source.{h,cc}`:
//!   [`video_capturer_source`].
//! - `third_party/blink/public/common/storage_key/storage_key_mojom_traits.h`:
//!   [`storage_key_mojom_traits`].
//!
//! ## Not ported
//! - `third_party/blink/common/context_menu_data/context_menu_mojom_traits.cc`:
//!   the mojom reader of `UntrustworthyContextMenuParams`.
//! - `third_party/blink/common/frame/frame_visual_properties_mojom_traits.cc`,
//!   `third_party/blink/common/messaging/cloneable_message_mojom_traits.cc`:
//!   the readers are in `third-party-blink-s6` and `third-party-blink-s8`.
//! - `third_party/blink/common/messaging/message_port_descriptor_mojom_traits.cc`:
//!   the mojom accessors of `MessagePortDescriptor`.
//! - `third_party/blink/common/frame/user_activation_state.cc`: in
//!   `third-party-blink-s3`.
//! - `third_party/blink/common/loader/url_loader_throttle.cc`: the defaults
//!   of the trait are in `third-party-blink-s1`.
//! - `third_party/blink/common/messaging/cloneable_message.cc`: in
//!   `third-party-blink-s1`.
//! - `third_party/blink/common/service_worker/service_worker_router_rule.cc`:
//!   the comparisons are in `third-party-blink-s1`.
//! - `third_party/blink/public/common/manifest/manifest_icon_selector.h`:
//!   the structs and the selector functions.
//! - `third_party/blink/public/common/service_worker/service_worker_loader_helpers.h`.
//! - `third_party/blink/public/platform/browser_interface_broker_proxy.h`.
//! - `third_party/blink/renderer/platform/loader/fetch/trust_token_params_conversion.{h,cc}`.
//! - `third_party/blink/renderer/platform/loader/fetch/url_loader/content_decoding_url_loader_throttle.{h,cc}`.
//! - `ui/base/interaction/expect_call_in_scope.h`: gtest macros.
//! - `ui/base/wayland/wayland_input_types_impl.h`: macro tables over the
//!   generated Wayland protocol enums.
//! - The export macro headers `core_export.h`, `extensions_webview_export.h`
//!   and `modules_export.h` define only macros.
//!
//! ## Tests not ported
//! - `third_party/blink/common/frame/user_activation_state_unittest.cc`: the
//!   tests drive `UserActivationState`, which is implemented in
//!   `third-party-blink-s3`.
//! - `ui/base/interaction/anchored_dialog_registry_unittest.cc`: all four
//!   tests are ported. The C++ `test::TestElement` and
//!   `test::TestElementOtherFramework` are small elements in the test module.
//!
//! ## Differences from the C++
//! - Byte strings are `&[u8]` and `Vec<u8>`: the accelerator labels are not
//!   decoded as text.
//! - Histograms are recorded into a [`chromium_base::metrics::Histograms`]
//!   that the caller passes in, not into the global UMA store.
//! - A C++ raw pointer to a clock is a borrowed `&dyn Clock` in Rust.
//! - Callbacks are `Rc<dyn Fn>`, and a null callback is `None`.
//! - `MenuItemInfo::force_show_accelerator_for_item` has no initializer in
//!   C++. Rust starts it at `false`.
//! - `LinearPredictor::events_dt` has no initializer in C++. Rust starts it at
//!   zero.
//! - `AnchoredDialogRegistry::FocusTarget` is passed as `Rc<dyn FocusTarget>`,
//!   and `GetInstance()` is a per-thread instance used through
//!   `with_instance`. The registry is borrowed while a backend runs.
//! - `TypingSessionManager` has no copy constructor. The C++ copy constructor
//!   leaves all members unset.
//! - The two `StorageKey` readers that depend on third-party storage
//!   partitioning take a `StorageKeyEnv`, which the copy function needs.
//! - `LeastSquaresPredictor::SIZE` is the C++ `kSize`.

pub mod anchored_dialog_registry;
pub mod empty_predictor;
pub mod least_squares_predictor;
pub mod linear_predictor;
pub mod menu_item_info;
pub mod menu_label_accelerator_util_linux;
pub mod notification_metrics;
#[cfg(test)]
mod prediction_test_helpers;
pub mod scoped_startup_resource_bundle;
pub mod storage_key_mojom_traits;
pub mod typing_session_manager;
pub mod video_capture;
pub mod video_capturer_source;
