// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `third_party/blink` and `ui/base`.
//!
//! ## State
//!
//! This crate has not been accepted, because the context menu traits and the
//! service worker loader helpers are not ported, and one file has not been
//! compared with the C++.
//!
//! ## Files ported
//! - `ui/base/accelerators/menu_label_accelerator_util_linux.{h,cc}`:
//!   [`menu_label_accelerator_util_linux`].
//! - `third_party/blink/public/common/context_menu_data/menu_item_info.h`:
//!   [`menu_item_info`]. The text fields are UTF-16 code units, as
//!   `std::u16string` is.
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
//! - `third_party/blink/public/common/manifest/manifest_icon_selector.h`: the
//!   two parameter and result structs and the enum, in
//!   [`manifest_icon_selector`], with the two static functions of the class:
//!   `find_best_matching_icon` and `is_icon_svg`. Those functions are defined
//!   in `third_party/blink/common/manifest/manifest_icon_selector.cc`, which is
//!   not in this slice. Its MIME helpers are the trait `IconMimeTypes`.
//! - `third_party/blink/common/messaging/message_port_descriptor_mojom_traits.cc`:
//!   [`message_port_descriptor_mojom_traits`], over a trait for the generated
//!   data view, which is not in `chromium-mojom`.
//! - `third_party/blink/common/frame/frame_visual_properties_mojom_traits.cc`:
//!   [`frame_visual_properties_mojom_traits::read`], over a trait for the
//!   generated data view. The getters are in `third-party-blink-s6`.
//! - `third_party/blink/public/platform/browser_interface_broker_proxy.h`:
//!   [`browser_interface_broker_proxy`], as a trait. The C++ function
//!   `GetEmptyBrowserInterfaceBroker()` is not ported (see below).
//! - `third_party/blink/renderer/platform/loader/fetch/trust_token_params_conversion.{h,cc}`:
//!   [`trust_token_params_conversion`], over a trait for the blink struct.
//! - `third_party/blink/renderer/platform/loader/fetch/url_loader/content_decoding_url_loader_throttle.{h,cc}`:
//!   [`content_decoding_url_loader_throttle`]. The interceptor and the worker
//!   are passed to the constructor.
//!
//! ## Not ported
//! - `third_party/blink/common/context_menu_data/context_menu_mojom_traits.cc`:
//!   the mojom reader of `UntrustworthyContextMenuParams`. That struct is
//!   declared in `third_party/blink/public/mojom/context_menu/context_menu.mojom`
//!   but is not generated in `chromium-mojom`, so it needs a Rust type first.
//! - `third_party/blink/public/common/service_worker/service_worker_loader_helpers.h`:
//!   the static functions. `FetchAPIResponse` and `URLResponseHead` are in
//!   `chromium-mojom`; the bodies are in
//!   `third_party/blink/common/service_worker/service_worker_loader_helpers.cc`
//!   (291 lines). It is not ported in this round. It needs the fields of
//!   `FetchAPIResponse` and `URLResponseHead`, `net::HttpResponseHeaders::Builder`,
//!   `net::RedirectInfo`, and a trait for the blob reader and its data pipe.
//! - `third_party/blink/common/messaging/cloneable_message_mojom_traits.cc`:
//!   the reader is in `third-party-blink-s8`.
//! - `third_party/blink/common/frame/user_activation_state.cc`: in
//!   `third-party-blink-s3`.
//! - `third_party/blink/common/loader/url_loader_throttle.cc`: the defaults
//!   of the trait are in `third-party-blink-s1`.
//! - `third_party/blink/common/messaging/cloneable_message.cc`: in
//!   `third-party-blink-s1`.
//! - `third_party/blink/common/service_worker/service_worker_router_rule.cc`:
//!   the comparisons are in `third-party-blink-s1`.
//! - `GetEmptyBrowserInterfaceBroker()` of `browser_interface_broker_proxy.h`:
//!   the definition is not in the source tree that this port reads.
//! - `ui/base/interaction/expect_call_in_scope.h`: gtest macros.
//! - `ui/base/wayland/wayland_input_types_impl.h`: macro tables over the
//!   generated Wayland protocol enums.
//! - The export macro headers `core_export.h`, `extensions_webview_export.h`
//!   and `modules_export.h` define only macros.
//!
//! ## Tests ported
//! - `third_party/blink/common/frame/user_activation_state_unittest.cc`: in
//!   `user_activation_state_unittest`, over `UserActivationState` of
//!   `third-party-blink-s3`, with a clock that moves 1 microsecond per read.
//! - `ui/base/interaction/anchored_dialog_registry_unittest.cc`: all four
//!   tests, in the tests of `anchored_dialog_registry`. The C++
//!   `test::TestElement` and `test::TestElementOtherFramework` are small
//!   elements in that module.
//! - `third_party/blink/common/manifest/manifest_icon_selector_unittest.cc`:
//!   all 14 tests, each run in both modes of the C++ `TEST_P`, in the
//!   `unittest` module of `manifest_icon_selector`. The MIME helpers are a
//!   table in that module, not the blink list: it has the image types of the
//!   blink list without the build-flagged ones, and the extensions that the
//!   tests use.
//! - `ui/base/accelerators/menu_label_accelerator_util_linux_unittest.cc`,
//!   `ui/base/ime/ash/typing_session_manager_unittest.cc`,
//!   `ui/base/prediction/least_squares_predictor_unittest.cc` and
//!   `ui/base/prediction/linear_predictor_unittest.cc`: in the tests of their
//!   modules. The predictor tests use `prediction_test_helpers`.
//!
//! ## Tests not ported
//! - None of the C++ tests of this slice's test files is left out. Each test
//!   is ported with the same inputs and expected values.
//!
//! ## Differences from the C++
//! - Byte strings are `&[u8]` and `Vec<u8>`: the accelerator labels are not
//!   decoded as text.
//! - Histograms are recorded into a [`chromium_base::metrics::Histograms`]
//!   that the caller passes in, not into the global UMA store.
//! - A C++ raw pointer to a clock is a borrowed `&dyn Clock` in Rust.
//! - Callbacks are `Rc<dyn Fn>`, and a null callback is `None`.
//! - `MenuItemInfo::label`, `feature_name` and `tool_tip` are `Vec<u16>`, so
//!   that unpaired surrogates are kept.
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
//! - `ContentDecodingURLLoaderThrottle::new` takes the interceptor and the
//!   worker queue. The C++ keeps them in static functions.
//! - The content decoding throttle cancels the request with an empty reason
//!   where the C++ passes none, and also when the delegate returns no source
//!   endpoints, which the C++ does not check.
//! - The trust token conversion takes the blink struct through
//!   [`trust_token_params_conversion::BlinkTrustTokenParams`]. The generated
//!   `additional_signed_headers` is a `String`, so the Latin-1 text is kept
//!   as text by the implementation of that trait.

pub mod anchored_dialog_registry;
pub mod browser_interface_broker_proxy;
pub mod content_decoding_url_loader_throttle;
pub mod empty_predictor;
pub mod frame_visual_properties_mojom_traits;
pub mod least_squares_predictor;
pub mod linear_predictor;
pub mod manifest_icon_selector;
pub mod menu_item_info;
pub mod menu_label_accelerator_util_linux;
pub mod message_port_descriptor_mojom_traits;
pub mod notification_metrics;
#[cfg(test)]
mod prediction_test_helpers;
pub mod scoped_startup_resource_bundle;
pub mod storage_key_mojom_traits;
pub mod trust_token_params_conversion;
pub mod typing_session_manager;
#[cfg(test)]
mod user_activation_state_unittest;
pub mod video_capture;
pub mod video_capturer_source;
