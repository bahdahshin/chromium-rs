// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files of `third_party/blink` in the public and common
//! directories (storage keys, service worker status codes, user activation,
//! associated interfaces, loader time conversion, navigation policy, link to
//! text and safe URL pattern traits, and the URL loader factory bundle).
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported
//!
//! - `third_party/blink/public/common/storage_key/storage_key.h` and
//!   `third_party/blink/common/storage_key/storage_key.cc` (the part in this
//!   slice), in [`storage_key`].
//! - `third_party/blink/public/common/service_worker/service_worker_status_code.h`
//!   and `third_party/blink/common/service_worker/service_worker_status_code.cc`,
//!   in [`service_worker_status_code`].
//! - `third_party/blink/public/common/loader/inter_process_time_ticks_converter.h`
//!   and `third_party/blink/common/loader/inter_process_time_ticks_converter.cc`,
//!   in [`inter_process_time_ticks_converter`].
//! - `third_party/blink/public/common/frame/frame_ad_evidence.h` and
//!   `third_party/blink/common/frame/frame_ad_evidence.cc`, in
//!   [`frame_ad_evidence`].
//! - `third_party/blink/public/common/associated_interfaces/associated_interface_registry.h`
//!   and `.cc`, in [`associated_interface_registry`].
//! - `third_party/blink/public/common/associated_interfaces/associated_interface_provider.h`
//!   and `.cc`, in [`associated_interface_provider`].
//! - `third_party/blink/public/common/bluetooth/web_bluetooth_device_id.h` and
//!   `third_party/blink/common/bluetooth/web_bluetooth_device_id.cc`, in
//!   [`web_bluetooth_device_id`].
//! - `third_party/blink/public/common/frame/user_activation_state.h` and
//!   `third_party/blink/common/frame/user_activation_state.cc`, in
//!   [`user_activation_state`].
//! - `third_party/blink/public/common/navigation/navigation_policy.h` and
//!   `third_party/blink/common/navigation/navigation_policy.cc`, in
//!   [`navigation_policy`]. The `ResourceInterceptPolicy` enum of
//!   `resource_intercept_policy.h` is there too.
//! - `third_party/blink/common/navigation/navigation_policy_mojom_traits.cc`,
//!   in [`navigation_policy_mojom_traits`].
//! - `third_party/blink/common/link_to_text/link_to_text_mojom_traits.cc`, in
//!   [`link_to_text_mojom_traits`], with the two enums of
//!   `components/shared_highlighting/core/common/shared_highlighting_metrics.h`
//!   in [`shared_highlighting_metrics`].
//! - `third_party/blink/common/safe_url_pattern_mojom_traits.cc`, in
//!   [`safe_url_pattern_mojom_traits`].
//! - `third_party/blink/common/indexeddb/indexeddb_key.cc`, in
//!   [`indexeddb_key`]: the helpers and `CompareTo`. The methods of the key are in
//!   `third_party_blink_s1::indexeddb_key`.
//! - `third_party/blink/public/common/manifest/manifest_mojom_traits.h`, in
//!   [`manifest_mojom_traits`]: the getters of the `StructTraits` and
//!   `UnionTraits` of the manifest types, and the `mojo::internal` truncation
//!   helpers. The `Read` functions are not here (see "Not ported").
//! - `third_party/blink/public/common/loader/url_loader_factory_bundle.h` and
//!   `third_party/blink/common/loader/url_loader_factory_bundle.cc`, in
//!   [`url_loader_factory_bundle`].
//!
//! ## Not ported
//!
//! - `third_party/blink/public/common/manifest/manifest_mojom_traits.h`: the
//!   `Read` functions that the header declares (`StructTraits` and `UnionTraits`
//!   with `Read`, and `UnionTraits::GetTag`) are defined in
//!   `third_party/blink/common/manifest/manifest_mojom_traits.cc`, which is not in
//!   this slice. They are ported in `third_party_blink_s8::manifest_mojom_traits`
//!   (with the `ValidateInvariants` check and the `ManifestInvariantError` as the
//!   custom code). That crate depends on this one, so they are not copied here.
//! - `third_party/blink/public/common/storage_key/storage_key.cc` functions
//!   that are not in this slice: only the parts listed above are ported.
//!
//! ## Tests not ported
//!
//! - `third_party/blink/common/manifest/manifest_mojom_traits_unittest.cc` (11
//!   tests): in `third_party_blink_s8::manifest_mojom_traits_tests`, since they
//!   test the `Read` functions of the `.cc` file, which that crate ports.
//!
//! The tests of the ported files are ported: `storage_key_unittest.cc` in
//! `tests/storage_key.rs`, `inter_process_time_ticks_converter_unittest.cc` in
//! `tests/inter_process_time_ticks_converter.rs`, and `indexeddb_key_unittest.cc`
//! in `tests/indexeddb_key.rs`. `user_activation_state_unittest.cc` (4 tests) is
//! in the test module of [`user_activation_state`], and
//! `web_bluetooth_device_id_unittest.cc` (6 tests) is in the test module of
//! [`web_bluetooth_device_id`].
//!
//! ## Differences from the C++
//!
//! - `storage_key`: `Origin::GetNonceForSerialization` is private in `url-s3`, so
//!   the nonce is read with `get_nonce_for_testing`. `SchemefulSite::registrable_domain_or_host`
//!   is private in `net-base-s1`, so the host of `internal_value()` is used.
//!   The C++ default argument of `Create` is an explicit `bool` parameter.
//!   `get_memory_dump_string` takes no environment. `from_wire` returns `Option`
//!   instead of a `bool` and an out parameter.
//! - `url_loader_factory_bundle`: the local resource loader config is a generic
//!   parameter (no generated mojom type), mojo pipes need a `TaskQueue`, the bundle
//!   is not a `SharedURLLoaderFactory` (inherent methods instead), and the fallback
//!   factory is a per-bundle `OnceCell`.
//! - `navigation_policy`: `NavigationDownloadTypes` is a `u8` bitset, and
//!   `NavigationDownloadType` values are its bit positions. The
//!   `ResourceInterceptPolicy` enum is defined here, as no other crate has it.
//!   `NavigationDownloadPolicy` is `Copy`, and its methods are methods of the
//!   struct.
//! - `associated_interface_provider`: the task runner is the `RemotePoster` of
//!   `chromium_base::task`, and it is `None` where the C++ passes `nullptr`. The
//!   empty provider of `GetEmptyAssociatedInterfaceProvider` has no task runner,
//!   and there is one per thread (`thread_local!`), since the provider is not
//!   `Sync`; `with_empty_associated_interface_provider` gives it to a closure.
//!   A binder runs after the provider's borrow has ended, so it may change
//!   the binders of the provider.
//!   `GetInterface(mojo::AssociatedRemote*)` takes the trait
//!   `AssociatedRemoteBinder`.
//! - `associated_interface_registry`: `GetWeakPtr` is
//!   `AssociatedInterfaceRegistry::get_weak_ptr`, which takes the `Rc` that holds
//!   the registry and returns a `Weak`.
//! - `url_loader_factory_bundle`: the C++ `Clone(PendingReceiver)` is
//!   `URLLoaderFactoryBundle::clone_to_receiver`, which panics, as `NOTREACHED()`
//!   does.
//! - `url_loader_factory_bundle`: the scheme of a request is read from the text
//!   of its URL (the part before the first `:`, in lower case), because the
//!   mojom URL is a string here. The C++ `GURL::GetScheme()` of an invalid URL
//!   is empty, so for an invalid URL this port can pick a scheme factory that
//!   the C++ does not pick.
//! - `url_loader_factory_bundle`: `PendingURLLoaderFactoryBundle::into_bundle`
//!   does not move the local resource loader config, as C++ `CreateFactory()`
//!   does not.
//! - `manifest_mojom_traits`: the C++ `StructTraits` specializations are structs
//!   with associated functions named after the mojom type, such as
//!   `ManifestImageResourceTraits::src`. The C++ `const&` results are borrows.
//!   `TruncateString16` cuts to 4 KiB UTF-16 units, as the C++ does.
//!   `HomeTabUnionTraits::visibility` and `params` return `None` where C++
//!   `std::get` throws for the other alternative. `ManifestTraits` takes the
//!   manifest as a generic `Manifest<P>`.
//! - `safe_url_pattern_mojom_traits`: the `liburlpattern::Part` type is local, with
//!   `String` fields, and the mojom structs are written in the module.
//! - `link_to_text_mojom_traits`: the mojom enums are local, with the values of
//!   `link_to_text.mojom`.
//! - `indexeddb_key`: `DebugString` is `third_party_blink_s1`'s: numbers are written
//!   with Rust's `Display` format, and a string is converted with
//!   `String::from_utf16_lossy`. `CompareTo` is derived from the public
//!   `equals` and `is_less_than`, with the same sign.

pub mod associated_interface_provider;
pub mod associated_interface_registry;
pub mod frame_ad_evidence;
pub mod indexeddb_key;
pub mod inter_process_time_ticks_converter;
pub mod link_to_text_mojom_traits;
pub mod manifest_mojom_traits;
pub mod navigation_policy;
pub mod navigation_policy_mojom_traits;
pub mod safe_url_pattern_mojom_traits;
pub mod shared_highlighting_metrics;
pub mod url_loader_factory_bundle;

pub mod service_worker_status_code;
pub mod storage_key;
pub mod user_activation_state;
pub mod web_bluetooth_device_id;
