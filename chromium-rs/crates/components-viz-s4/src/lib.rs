// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of a slice of Chromium's `components/` tree: the viz overlay and
//! resource types, the viz compositing mode reporter, the D3D output device
//! backing, the app service icon cache and file handler info, the patch service
//! client, the cast API bindings and message ports, and the wallet pass and
//! boarding pass data models.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files
//!
//! - `components/viz/common/display/overlay_strategy.{h,cc}`: `overlay_strategy`
//! - `components/viz/common/resources/returned_resource.{h,cc}`:
//!   `returned_resource`
//! - `components/viz/common/surfaces/frame_sink_bundle_id.h`:
//!   `frame_sink_bundle_id`
//! - `components/viz/host/compositing_mode_reporter_impl.{h,cc}`:
//!   `compositing_mode_reporter_impl`, `compositing_mode_watcher`
//! - `components/viz/service/display_embedder/output_device_backing.{h,cc}`:
//!   `output_device_backing`
//! - `components/services/app_service/public/cpp/file_handler_info.{h,cc}`:
//!   `file_handler_info`
//! - `components/services/app_service/public/cpp/icon_cache.{h,cc}`:
//!   `icon_cache`
//! - `components/services/app_service/public/cpp/icon_effects.h`: `icon_effects`
//! - `components/services/patch/public/cpp/patch.{h,cc}`: `patch`
//! - `components/cast/message_port/message_port.{h,cc}`: `message_port`
//! - `components/cast/api_bindings/manager.{h,cc}`: `manager`
//! - `components/cast/api_bindings/scoped_api_binding.{h,cc}`:
//!   `scoped_api_binding`
//! - `components/wallet/core/browser/data_models/wallet_barcode.h`:
//!   `wallet_barcode`
//! - `components/wallet/core/browser/data_models/boarding_pass.{h,cc}`:
//!   `boarding_pass`
//! - `components/wallet/core/browser/data_models/wallet_pass.{h,cc}`:
//!   `wallet_pass`
//! - `components/wallet/core/common/wallet_features.{h,cc}`: `wallet_features`
//!
//! `data_model_utils` holds `PassCategoryToString` from
//! `components/wallet/core/browser/data_models/data_model_utils.cc`. That file is
//! not in the slice. It is ported because `wallet_pass_unittest.cc` needs it.
//!
//! The unit tests of the slice are ported in the `#[cfg(test)]` modules of the
//! files above. Their C++ files are `components/cast/api_bindings/manager_unittest.cc`,
//! `components/cast/message_port/message_port_unittest.cc`,
//! `components/services/app_service/public/cpp/icon_cache_unittest.cc`,
//! `components/viz/common/display/overlay_strategy_unittest.cc`,
//! `components/viz/service/display_embedder/output_device_backing_unittest.cc`,
//! `components/wallet/core/browser/data_models/boarding_pass_unittest.cc` and
//! `components/wallet/core/browser/data_models/wallet_pass_unittest.cc`.
//!
//! ## Not ported
//!
//! - The platform message ports are not ported. Their implementation files are in
//!   no crate of this slice: `components/cast/message_port/platform_message_port.cc`,
//!   `cast/message_port_cast.cc`, `cast_core/message_port_core.cc`,
//!   `fuchsia/message_port_fuchsia.cc` and `blink_message_port_adapter.cc`. Their
//!   conversions to and from Blink, Fuchsia, Core and Cast are not ported.
//!   `message_port` defines the interfaces, and the tests use an in-memory pair.
//! - The Windows-only device code of `output_device_backing`: the D3D11, DXGI and
//!   DirectComposition calls are a trait, `OutputDeviceBackend`. The real device
//!   implementation is not ported, and neither is the mapping of the shared
//!   memory region to Windows handles.
//! - The Mojo compositing mode interfaces (`CompositingModeReporter` and
//!   `CompositingModeWatcher`) are not in `chromium-mojom`. They are defined as
//!   the traits `compositing_mode_watcher::CompositingModeReporter` and
//!   `compositing_mode_watcher::CompositingModeWatcher`, and the generated code is
//!   not ported.
//! - The Cast overlay strategy, `OverlayStrategy::kUnderlayCast`, is compiled only
//!   with the Cargo feature `cast-overlay-strategy`, which replaces the
//!   `ENABLE_CAST_OVERLAY_STRATEGY` build flag. Without the feature the variant
//!   does not exist.
//! - Logging and checks: `DCHECK`, `DVLOG`, `LOG` and the sequence checkers are
//!   not ported. `debug_assert!` is used where an invariant is checked.
//! - The histogram `Apps.IconLoadingMethod` of `icon_cache` goes through the
//!   `chromium-base` `Histograms` stand-in.
//!
//! ## Tests not ported
//!
//! In `components/cast/message_port/message_port_unittest.cc`, the tests below are
//! not ported because they run a variant whose port type is in no crate of this
//! slice (see "Not ported"):
//!
//! - `MessagePortTest.WrapPlatformPort` and `MessagePortTest.UnwrapPlatformPort`:
//!   they create ports with `blink::WebMessagePort` or with the Cast, Core and
//!   Fuchsia port types, and those types are not ported.
//! - `ParameterizedMessagePortTest.Close`, `OnError`, `OnErrorOnClose`,
//!   `PostMessage`, `PostMessageMultiple` and `PostMessageWithTransferables`, for
//!   the parameter values `PLATFORM_TO_BLINK`, `BLINK_TO_PLATFORM`, `FUCHSIA`,
//!   `CORE` and `CAST`: each needs the Blink adapter or a platform port type that
//!   is not ported. The `PLATFORM` value is ported as `platform_close`,
//!   `platform_on_error`, `platform_on_error_on_close`, `platform_post_message`,
//!   `platform_post_message_multiple` and `platform_post_message_with_transferables`
//!   in `message_port`.
//!
//! ## Differences from the C++
//!
//! - Ownership: `std::unique_ptr` of a port is `Rc<dyn MessagePort>` (`Port`), a
//!   `WeakPtr` is a `Weak`, and a raw back pointer to a receiver is a `Weak` to it.
//!   A callback that must not keep its owner alive holds a `Weak`, as `WeakPtr`
//!   does. State is in a `RefCell`, and a callback into a client or a port runs
//!   after the borrow is released.
//! - `BoardingPass` text fields and message bodies are `Vec<u8>`, not
//!   `std::string`. The bytes are kept as they are, without a UTF-8 check.
//! - `BoardingPass::from_barcode` reads the system clock, as the C++ reads
//!   `base::Time::Now()`. `from_barcode_with_now` takes the time as an argument,
//!   so that tests are deterministic.
//! - `patch` uses the generated `FilePatcher` and `ZucchiniStatus` mojom types and
//!   the `ReadOnlyFile` and `File` handle types of `chromium-mojom`, in place of
//!   `base::File`.
//! - `output_device_backing` is generic over an `OutputDeviceBackend` trait. The
//!   D3D device objects and the staging texture are created through it. The C++
//!   `Client` is the `Client` trait, with `get_viewport_pixel_size` and
//!   `release_canvas`.
//! - `icon_cache` keeps its state in an `Rc<RefCell<_>>`. The C++ `Value` is the
//!   struct `Value`, and the C++ constructors are struct literals or `new`.
//! - The icon effects are a `u32` newtype with `BitOr`, `BitAnd` and their assign
//!   forms, in place of the C++ `enum` with operators.
//! - The `MessagePort` tests run on an in-memory pair from
//!   `message_port::test_support`. It delivers messages as tasks of a `TaskQueue`,
//!   so the tests call `run_until_idle` where the C++ tests run a `RunLoop`.
//! - `Manager` is generic over a `BindingsBackend` in place of the abstract
//!   `AddBinding` method.

pub mod boarding_pass;
pub mod compositing_mode_reporter_impl;
pub mod compositing_mode_watcher;
pub mod data_model_utils;
pub mod file_handler_info;
pub mod frame_sink_bundle_id;
pub mod icon_cache;
pub mod icon_effects;
pub mod manager;
pub mod message_port;
pub mod output_device_backing;
pub mod overlay_strategy;
pub mod patch;
pub mod returned_resource;
pub mod scoped_api_binding;
pub mod wallet_barcode;
pub mod wallet_features;
pub mod wallet_pass;
