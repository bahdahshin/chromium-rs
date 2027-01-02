// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of `third_party/blink` in the common and public
//! directories that concern notifications, fetch request bodies, frame ad
//! evidence, accelerated images, the URL loader bundle, navigation policy,
//! opaque origins, storage key proto conversion, web request utilities,
//! web ranges and IndexedDB key ranges.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported
//!
//! - `common/indexeddb/indexeddb_key_range.cc`, in [`indexeddb_key_range`].
//!   The three methods are an extension trait, because the struct is in
//!   `third-party-blink-s8`.
//! - `common/notifications/notification_mojom_traits.cc`, in
//!   [`notification_mojom_traits`], with the `NotificationResources` struct of
//!   `public/common/notifications/notification_resources.h` in
//!   [`notification_resources`]. The unit test of the `.cc` is ported in the
//!   tests of that module.
//! - `public/common/fetch/fetch_api_request_body_mojom_traits.h`, in
//!   [`fetch_api_request_body_mojom_traits`].
//! - `common/frame/frame_ad_evidence_mojom_traits.cc` and
//!   `public/common/frame/frame_ad_evidence_mojom_traits.h`, in
//!   [`frame_ad_evidence_mojom_traits`].
//! - `common/messaging/accelerated_static_bitmap_image_mojom_traits.cc` and
//!   `public/common/messaging/accelerated_static_bitmap_image_mojom_traits.h`,
//!   in [`accelerated_static_bitmap_image_mojom_traits`].
//! - `public/common/loader/url_loader_factory_bundle_mojom_traits.h`, in
//!   [`url_loader_factory_bundle_mojom_traits`]. Its functions forward to the
//!   port in `third-party-blink-s8`.
//! - `public/common/navigation/navigation_policy_mojom_traits.h`, in
//!   [`navigation_policy_mojom_traits`]. Its functions forward to the port in
//!   `third-party-blink-s3`.
//! - `public/common/security/opaque_origin_trustworthiness.h`, in
//!   [`opaque_origin_trustworthiness`], with the unit tests of its `.cc`.
//! - `public/common/storage_key/storage_key_proto_converter.h` and `.cc`, in
//!   [`storage_key_proto_converter`]. The proto messages are defined in that
//!   module, as `chromium-proto` does not have them.
//! - `public/platform/web_url_request_util.h`, in [`web_url_request_util`],
//!   with the `WebHTTPBody` that it uses, in [`web_http_body`].
//! - `public/web/web_range.h`, in [`web_range`], with the two constructors of
//!   `renderer/core/exported/web_range.cc`. They take the `EphemeralRange` and
//!   `PlainTextRange` of the renderer through the traits
//!   [`web_range::EphemeralRangeOffsets`] and
//!   [`web_range::PlainTextRangeOffsets`], because neither type is in a crate.
//!   `CreateEphemeralRange` is [`web_range::WebRange::create_ephemeral_range`],
//!   which takes the frame through the trait [`web_range::WebRangeFrame`].
//!
//! ## Not ported
//!
//! These files are in the slice, and each is ported in its owning crate, so
//! they are not copied here. They are listed as missing in `PORTED.tsv`:
//!
//! - `common/bluetooth/web_bluetooth_device_id.cc`: `third-party-blink-s3`.
//! - `common/page/content_to_visible_time_reporter.cc`:
//!   `third-party-blink-s6`.
//! - `common/permissions_policy/policy_value.cc`: `third-party-blink-s8`.
//! - `common/storage_key/storage_key.cc`: `third-party-blink-s3`.
//! - `common/thread_safe_browser_interface_broker_proxy.cc`:
//!   `third-party-blink-s6`.
//! - `common/unique_name/unique_name_helper.cc`: `third-party-blink-s4`.
//!
//! The `services/network` DataElement traits that the fetch request body
//! reads are not in any crate. The fetch body read takes them as a closure,
//! [`fetch_api_request_body_mojom_traits::read_fetch_api_request_body`].
//! The release callback of the accelerated image uses a [`ReceiverSet`] that
//! the caller owns, in place of `mojo::MakeSelfOwnedReceiver`.
//!
//! [`ReceiverSet`]: chromium_mojom::bindings::ReceiverSet
//!
//! ## Tests not ported
//!
//! The unit tests of the files that are not ported here are in their owning
//! crates: `web_bluetooth_device_id_unittest.cc`,
//! `content_to_visible_time_reporter_unittest.cc`,
//! `policy_value_unittest.cc`, `storage_key_unittest.cc` and
//! `unique_name_helper_unittest.cc`. `storage_key_proto_fuzzer.cc` is a fuzzer
//! and not a unit test, so it is not ported. The converter has no unit test of
//! its own, and its tests here are from the behaviour of the fuzzer's
//! conversion.
//!
//! ## Differences from the C++
//!
//! - `WebRange(int start, int length)` computes the end with wrapping
//!   arithmetic, where the C++ addition is a signed addition.
//! - The `DCHECK`s are `debug_assert!`s, and the null-body setters of
//!   [`web_http_body::WebHttpBody`] panic, as their C++ `CHECK`s do.
//! - `IndexedDBKeyRange::TakeOnlyKey` returns a clone of the lower key, since
//!   the range is not moved out of its struct.
//! - The `WebHTTPBody` handles are shared through `Rc`, so a copy of a body
//!   shares its elements, as the C++ `scoped_refptr` does.
//! - A `WebHTTPBody` element that is a released data pipe getter is skipped
//!   when the body is converted.
//! - `get_request_body_for_web_url_request` checks that a GET or HEAD request
//!   has no body with `debug_assert!`, where the C++ `DCHECK` is a
//!   case-insensitive comparison of the method.
//! - `NotificationData::show_trigger_timestamp` is read with a fixed time in
//!   the unit test, where the C++ test uses `Time::Now()`.
//! - The feature `kDataUrlSubframeSecureContext` has no definition in the tree,
//!   so [`opaque_origin_trustworthiness::is_origin_opaque_and_potentially_trustworthy`]
//!   takes its value as a parameter.
//! - `generate_request_id` keeps the C++ `static` initial value in a
//!   `OnceLock`, and the sequence in an `AtomicI32`, with wrapping addition.

pub mod accelerated_static_bitmap_image_mojom_traits;
pub mod fetch_api_request_body_mojom_traits;
pub mod frame_ad_evidence_mojom_traits;
pub mod indexeddb_key_range;
pub mod navigation_policy_mojom_traits;
pub mod notification_mojom_traits;
pub mod notification_resources;
pub mod opaque_origin_trustworthiness;
pub mod storage_key_proto_converter;
#[cfg(test)]
mod test_url_deps;
pub mod url_loader_factory_bundle_mojom_traits;
pub mod web_http_body;
pub mod web_range;
pub mod web_url_request_util;
