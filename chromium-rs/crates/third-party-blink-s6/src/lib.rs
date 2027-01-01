// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files of `third_party/blink` in this slice: public headers of
//! `public/common`, `public/platform`, `public/web`, and the enums, constants
//! and mojom traits of `common/` and `renderer/core`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported
//!
//! - `third_party/blink/public/common/loader/loading_behavior_flag.h`, in
//!   [`loading_behavior_flag`].
//! - `third_party/blink/renderer/core/css/kleene_value.h`, in [`kleene_value`].
//! - `third_party/blink/renderer/core/style/text_indent_flags.h`, in
//!   [`text_indent_flags`].
//! - `third_party/blink/renderer/core/layout/selection_state.h` and `.cc`, in
//!   [`selection_state`]. The test `SelectionStateTest.StreamOutput` is
//!   `prints_the_names` there.
//! - `third_party/blink/renderer/core/fullscreen/fullscreen_request_type.h` and
//!   `.cc`, in [`fullscreen_request_type`].
//! - `third_party/blink/renderer/core/editing/state_machines/text_segmentation_machine_state.h`
//!   and `.cc`, in [`text_segmentation_machine_state`].
//! - `third_party/blink/common/page/source_effect_allowed_mojom_util.cc`, in
//!   [`source_effect_allowed`].
//! - `third_party/blink/common/crash_helpers.h` and `.cc`, in [`crash_helpers`].
//! - `third_party/blink/renderer/bindings/modules/v8/serialization/web_crypto_sub_tags.h`,
//!   in [`web_crypto_sub_tags`].
//! - `third_party/blink/public/common/page/v8_compile_hints_histograms.h`, in
//!   [`v8_compile_hints_histograms`].
//! - `third_party/blink/renderer/core/accessibility/histogram_macros.h`, in
//!   [`histogram_macros`].
//! - `third_party/blink/public/common/webrtc/rtc_logging_utils.h`, in
//!   [`rtc_logging_utils`].
//! - `third_party/blink/public/common/user_agent/user_agent_mojom_traits.h` and
//!   `third_party/blink/common/user_agent/user_agent_mojom_traits.cc`, in
//!   [`user_agent_mojom_traits`]. The domain types are in
//!   `third_party_blink_s4::user_agent_metadata`.
//! - `third_party/blink/public/common/frame/frame_visual_properties_mojom_traits.h`,
//!   in [`frame_visual_properties_mojom_traits`].
//! - `third_party/blink/public/common/page/record_content_to_visible_time_request_mojom_traits.h`,
//!   in [`record_content_to_visible_time_request_mojom_traits`]: the getters,
//!   on the domain types of `third_party_blink_s4`.
//! - `third_party/blink/common/tokens/tokens_mojom_traits.cc`, in
//!   [`tokens_mojom_traits`].
//! - `third_party/blink/common/frame/view_transition_state_mojom_traits.cc`, in
//!   [`view_transition_state_mojom_traits`].
//! - `third_party/blink/public/common/web_package/web_package_request_matcher.h`,
//!   as the trait [`web_package_request_matcher::WebPackageRequestMatcher`].
//! - `third_party/blink/public/web/web_security_policy.h`, as the trait
//!   [`web_security_policy::WebSecurityPolicy`].
//! - `third_party/blink/public/common/manifest/manifest_util.h` and
//!   `third_party/blink/common/manifest/manifest_util.cc`, in [`manifest_util`].
//!   The `net` MIME functions are behind the trait `manifest_util::MimeUtil`.
//! - `third_party/blink/public/common/page/content_to_visible_time_reporter.h` and
//!   `.cc`, in [`content_to_visible_time_reporter`], with its unit test. The
//!   tracing test is not ported, see below.
//! - `third_party/blink/public/common/frame/frame_visual_properties.h`: the static
//!   accessors and `ResetForTesting`, in [`frame_visual_properties`]. The feature
//!   list is a parameter of each accessor.
//! - `third_party/blink/public/common/thread_safe_browser_interface_broker_proxy.h`,
//!   in [`thread_safe_browser_interface_broker_proxy`]: `GetInterface` and
//!   `SetBinderForTesting`.
//! - `third_party/blink/public/platform/web_time_range.h` and
//!   `third_party/blink/renderer/platform/exported/web_time_range.cc`: the methods
//!   of `WebTimeRanges`, in [`web_time_range`].
//! - `third_party/blink/renderer/core/dom/rare_data_update.h`, in
//!   [`rare_data_update`]: `RefreshNode` and `RefreshNodeAndUnwrap` call the
//!   trait `rare_data_update::SetRareData`. The conversion from an update of a
//!   derived field type is `RareDataUpdate::upcast`, which uses `AsMut<T>`, since
//!   Rust has no inheritance.
//! - `third_party/blink/common/service_worker/service_worker_router_rule_mojom_traits.cc`,
//!   in [`service_worker_router_rule_mojom_traits`]: the `Read` functions and
//!   `GetTag`, on mirror types that stand in for the generated messages.
//! - `third_party/blink/common/page/record_content_to_visible_time_request_mojom_traits.cc`,
//!   in [`record_content_to_visible_time_request_mojom_traits`]: the `Read`
//!   functions and `GetTag`, on mirror types.
//! - `third_party/blink/common/tokens/tokens_mojom_traits.cc`, in
//!   [`tokens_mojom_traits`], with `ContinuationToken` and
//!   `IsValidContinuationToken`.
//!
//! ## Not ported
//!
//! - `third_party/blink/common/associated_interfaces/associated_interface_provider.cc`:
//!   the class is ported in `third-party-blink-s3`, in
//!   `associated_interface_provider.rs`. Its private `LocalProvider` is not
//!   reachable from this crate, so the rows are not counted here.
//! - The generated mojom messages of `blink::mojom::ServiceWorkerRouter*` and of
//!   `widget/record_content_to_visible_time_request.mojom` are not in
//!   `chromium-mojom`. Their `Read` functions are here, on mirror types, and the
//!   wire encoding is not.
//!
//! ## Tests not ported
//!
//! - `third_party/blink/public/common/page/content_to_visible_time_reporter_unittest.cc`,
//!   `PresentationBeforeStartHasZeroDuration`: it checks trace events, and the
//!   port has no tracing.
//! - `third_party/blink/common/tokens/tokens_mojom_traits_unittest.cc`
//!   (`FrameTokenTest`, `WorkerTokenTest`, `WorkletTokenTest`,
//!   `ExecutionContextTokenTest`, `ContinuationTokenTest.MojomTraits` and
//!   `ContinuationTokenTest.MojomTraitsRejectNonV4Uuids`): the tests here check
//!   the readers and the UUID validity rules directly. The round trip through
//!   `mojo::test::SerializeAndDeserialize` is not here, because Mojo serialization
//!   is not in the port.
//!
//! ## Differences from the C++
//!
//! - `CrashIntentionally` and `BadCastCrashIntentionally` abort the process.
//! - The histogram macro records the sample by name in
//!   `chromium_base::metrics::Histograms`. The bounds and the bucket count are
//!   evaluated, but they are not used.
//! - Mojom unions and structs are plain data, and a string in Rust is UTF-8, so
//!   the `Read` functions copy the message. Where the traits of a field of the
//!   C++ message reject a value, the Rust `Read` gives `None`, as the C++ gives
//!   `false`: the `ContinuationToken` reader for a UUID that is not a valid
//!   continuation token, the union readers of `tokens_mojom_traits` for an empty
//!   token, and the view transition readers for an empty token, an inconsistent
//!   resource id, a non-finite or negative rect, size or matrix, and a non-finite
//!   offset. The mojom enums are not checked here, because the generated decoder
//!   has checked them.
//! - `WebTimeRanges::front` and `back` return `None` for an empty list, where
//!   C++ has no check. `get` and `get_mut` return `None` for an index that is
//!   out of range.
//! - `SourceEffectAllowed` is written here, because `drag.mojom` is not in
//!   `chromium-mojom`.
//! - `RtcMetadataValidator::validate` takes any list of key and value pairs, and
//!   counts the bytes of each key and value.
//! - `ThreadSafeBrowserInterfaceBrokerProxy::get_interface` releases the lock on
//!   the binder map before it calls a binder or `get_interface_impl`, so that a
//!   binder may call back into the proxy.
//! - The trace events of `ContentToVisibleTimeReporter` are not ported.
//! - The service worker router test `SimpleRoundTrip` writes the two parts `/test/`
//!   and `*` by hand, in place of the `liburlpattern` parse, which is not in the
//!   source tree. The parse is not reproduced, so the round trip is checked on
//!   those parts only.

pub mod content_to_visible_time_reporter;
pub mod crash_helpers;
pub mod frame_visual_properties;
pub mod frame_visual_properties_mojom_traits;
pub mod fullscreen_request_type;
pub mod histogram_macros;
pub mod kleene_value;
pub mod loading_behavior_flag;
pub mod manifest_util;
pub mod rare_data_update;
pub mod record_content_to_visible_time_request_mojom_traits;
pub mod rtc_logging_utils;
pub mod selection_state;
pub mod service_worker_router_rule_mojom_traits;
pub mod source_effect_allowed;
pub mod text_indent_flags;
pub mod text_segmentation_machine_state;
pub mod thread_safe_browser_interface_broker_proxy;
pub mod tokens_mojom_traits;
pub mod user_agent_mojom_traits;
pub mod v8_compile_hints_histograms;
pub mod view_transition_state_mojom_traits;
pub mod web_crypto_sub_tags;
pub mod web_package_request_matcher;
pub mod web_security_policy;
pub mod web_time_range;
