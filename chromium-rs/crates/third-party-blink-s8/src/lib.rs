// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files of `third_party/blink` in the common and public
//! directories: loader, permissions policy, service worker, widgets,
//! notifications and input attribution.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported
//!
//! - `third_party/blink/public/common/frame/fenced_frame_sandbox_flags.h`, in
//!   [`fenced_frame_sandbox_flags`], with its two `static_assert`s as tests.
//! - `third_party/blink/public/common/indexeddb/indexeddb_key_range.h`, in
//!   [`indexeddb_key_range`]. The methods `IsOnlyKey`, `IsEmpty` and
//!   `TakeOnlyKey` are defined in a `.cc` file of another slice.
//! - `third_party/blink/public/common/input/web_input_event_attribution.h`, in
//!   [`web_input_event_attribution`].
//! - `third_party/blink/common/service_worker/service_worker_status_code.cc`,
//!   in [`service_worker_status_code`]. The enum is ported in
//!   `third-party-blink-s3`, and the function calls that port.
//! - `third_party/blink/public/common/notifications/platform_notification_data.h`,
//!   in [`platform_notification_data`].
//! - `third_party/blink/public/common/service_worker/service_worker_subresource_load_metrics.h`,
//!   in [`service_worker_subresource_load_metrics`].
//! - `third_party/blink/public/common/widget/device_emulation_params.h` and
//!   `device_emulation_params_mojom_traits.h`, in [`device_emulation_params`].
//!   The enums of the `.mojom` files are written in that module, since
//!   `chromium-mojom` has no generated code for them.
//! - `third_party/blink/public/common/permissions_policy/policy_value.h`, in
//!   [`policy_value`]. The methods of its `.cc` file are ported there too.
//! - `third_party/blink/common/permissions_policy/policy_value_mojom_traits.h`
//!   and `policy_value_mojom_traits.cc`, in [`policy_value_mojom_traits`].
//! - `third_party/blink/common/switches.cc`, in [`switches`].
//! - `third_party/blink/common/manifest/manifest_mojom_traits.cc`, in
//!   [`manifest_mojom_traits`]. The wire structs of `manifest.mojom` are
//!   written in that module, since `chromium-mojom` has no generated code for
//!   them. Its unit tests are in `manifest_mojom_traits_tests`.
//! - `third_party/blink/common/widget/visual_properties_mojom_traits.cc`, in
//!   [`visual_properties_mojom_traits`], with `blink::VisualProperties` in
//!   [`visual_properties`].
//! - `third_party/blink/common/loader/url_loader_factory_bundle.cc`, in
//!   [`url_loader_factory_bundle`]. The types are those of
//!   `third-party-blink-s3`, re-exported there; the functions are C++-named
//!   wrappers over that port. Its unit tests are in the same module.
//! - `third_party/blink/common/loader/url_loader_factory_bundle_mojom_traits.cc`,
//!   in [`url_loader_factory_bundle_mojom_traits`].
//! - `third_party/blink/public/common/loader/mime_sniffing_url_loader.h` and
//!   `third_party/blink/common/loader/mime_sniffing_url_loader.cc`, in
//!   [`mime_sniffing_url_loader`]. Its unit tests are in
//!   `mime_sniffing_url_loader_tests`.
//! - `third_party/blink/public/common/loader/network_utils.h`, in
//!   [`network_utils`], with the definitions of `network_utils.cc`.
//! - `third_party/blink/public/common/messaging/cloneable_message_mojom_traits.h`
//!   and its `.cc` file, in [`cloneable_message_mojom_traits`].
//! - `third_party/blink/public/common/safe_url_pattern_mojom_traits.h`, in
//!   [`safe_url_pattern_mojom_traits`]. The read side is in
//!   `third-party-blink-s3`.
//! - `third_party/blink/public/platform/web_graphics_context_3d_provider.h`, in
//!   [`web_graphics_context_3d_provider`].
//! - `third_party/blink/public/platform/weak_wrapper_resource_load_info_notifier.h`,
//!   in [`weak_wrapper_resource_load_info_notifier`].
//! - `third_party/blink/public/platform/modules/service_worker/web_service_worker_network_provider.h`,
//!   in [`web_service_worker_network_provider`].
//!
//! ## Not ported
//!
//! - `URLLoaderFactoryBundle::GetFactory` of
//!   `third_party/blink/common/loader/url_loader_factory_bundle.cc`: the
//!   `get_factory` of `third-party-blink-s3` is private, so this crate cannot
//!   reach it. It needs a public accessor in that crate.
//!
//! ## Tests ported
//!
//! - `third_party/blink/common/permissions_policy/policy_value_unittest.cc`, in
//!   `policy_value_tests`, with the same inputs and expected values.
//!
//! ## Differences from the C++
//!
//! - `PlatformNotificationData` keeps its `std::u16string` fields as `String`,
//!   so a lone surrogate can not be kept.
//! - `PolicyValue` is an enum with the alternatives `Null`, `Bool`, `DecDouble`
//!   and `Enum`. `visit` takes one function for each alternative.
//! - `get_tag` of the policy value traits returns `None` for a null value,
//!   where the C++ calls `NOTREACHED()`. `create_max_policy_value` and
//!   `create_min_policy_value` return `None` for types that C++ does not allow.
//! - `is_scrollbar_type_override_supported` takes the platform condition as a
//!   parameter, since the C++ `#if` is on the operating system.
//! - `WebInputEventAttribution::get_hash` uses `hash_ints64`, not the 32-bit
//!   variant. The number is not compared with a C++ value.
//! - `MimeSniffingURLLoader` takes the mojo watchers, the throttle and the
//!   MIME sniffer as traits. The data pipe has no view, so the bytes that are
//!   not written are kept and written on the next writable event.
//! - `WeakWrapperResourceLoadInfoNotifier::new` returns an `Rc`, so that
//!   `as_weak_ptr` can hand out a `Weak`. The thread checker is not ported.
//!   The C++ wrapper holds a raw pointer that its owner keeps alive; the port
//!   holds an `Rc`, so the notifier lives as long as the wrapper does.
//! - `kEnableOverlaysAndLowLatencyUsageForWebGL` is defined in
//!   [`switches`] on every platform. In the C++ it is defined only when
//!   `BUILDFLAG(IS_CHROMEOS)` is set.
//! - The `blink::PolicyValue` accessors `bool_value`, `double_value` and
//!   `enum_value` return `false`, `0.0` and `0` for a value of another type,
//!   which the C++ callers must not ask for. The port does not panic.
//! - The mojo error trace (`error_trace().size()`) is not ported, only the
//!   custom code of the manifest mojom traits.
//! - The manifest localized-map keys and `lang` are kept as text, without the
//!   `LanguageTag` validation of the typemap, which is in a header that is not
//!   in the tree. Duplicate keys in a map are handled by `BTreeMap` and
//!   `HashMap`, and that behavior is not compared with the C++ map.
//! - `BindPendingRemoteMapToRemoteMap` has no `if (pending_factory)` test: an
//!   entry of the pending map of this port is always a bound pipe, so each key
//!   gets a remote, and the old remote of the key is released first.
//! - `PlatformNotificationData::lang` and `tag` are `std::string` in the C++,
//!   and `String` here. Bytes that are not UTF-8 can not be kept.
//! - `mojom_traits::read` of `device_emulation_params_mojom_traits.cc` returns
//!   `None` for a `viewport_offset` that is not finite, as the C++ `gfx::PointF`
//!   read does. `gfx::Size` and `gfx::Rect` clamp a negative size to zero when
//!   they are made, so they are not checked again here.
//! - `CloneableMessage` read of `cloneable_message_mojom_traits.cc` returns
//!   `None` for an all-zero `sender_agent_cluster_id`, where the C++
//!   `UnguessableToken` traits reject it. The read is never partial.
//! - The mojom enums that `chromium-mojom` does not generate (service worker
//!   modes, GPU types) are associated types of their traits.

pub mod cloneable_message_mojom_traits;
pub mod device_emulation_params;
pub mod fenced_frame_sandbox_flags;
pub mod indexeddb_key_range;
pub mod manifest_mojom_traits;
#[cfg(test)]
mod manifest_mojom_traits_tests;
pub mod mime_sniffing_url_loader;
#[cfg(test)]
mod mime_sniffing_url_loader_tests;
pub mod network_utils;
pub mod platform_notification_data;
pub mod policy_value;
pub mod policy_value_mojom_traits;
#[cfg(test)]
mod policy_value_tests;
pub mod safe_url_pattern_mojom_traits;
pub mod service_worker_status_code;
pub mod service_worker_subresource_load_metrics;
pub mod switches;
pub mod url_loader_factory_bundle;
pub mod url_loader_factory_bundle_mojom_traits;
pub mod visual_properties;
pub mod visual_properties_mojom_traits;
pub mod weak_wrapper_resource_load_info_notifier;
pub mod web_graphics_context_3d_provider;
pub mod web_input_event_attribution;
pub mod web_service_worker_network_provider;
