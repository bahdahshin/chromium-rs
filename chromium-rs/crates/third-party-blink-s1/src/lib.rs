// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the public headers of `third_party/blink/public/common`
//! (messaging, permissions, indexeddb, loader, manifest, service worker router),
//! and of `third_party/blink/common/permissions/permission_utils.cc`.
//!
//! ## State
//!
//! This crate has not been accepted, because the 34 C++ tests of the
//! throttling URL loader and the language tags are not ported, and some of its
//! files have not been compared with the C++.
//!
//! ## Ported
//!
//! - `third_party/blink/public/common/messaging/cloneable_message.h`, with
//!   `ShallowClone` and `EnsureDataIsOwned` from `cloneable_message.cc`.
//!   `ShallowClone` takes the clone of each mojo pending remote from a
//!   [`cloneable_message::PendingRemoteCloner`], since the mojo `Clone()` calls
//!   are not in this port.
//! - `third_party/blink/public/common/permissions/permission_utils.h`
//! - `third_party/blink/common/permissions/permission_utils.cc`
//! - `third_party/blink/public/common/indexeddb/indexeddb_key.h`
//! - `third_party/blink/common/indexeddb/indexeddb_key.cc`: the constructors are
//!   the `IndexedDBKey::from_*` functions, `Clone()` is `Clone`, and the rest is
//!   ported as written.
//! - `third_party/blink/public/common/loader/url_loader_throttle.h`, with the
//!   default bodies of `third_party/blink/common/loader/url_loader_throttle.cc`.
//! - `third_party/blink/public/common/loader/throttling_url_loader.h`: only the
//!   trait `ClientReceiverDelegate` and `kFollowRedirectReason`. The file is not
//!   complete, see below.
//! - `third_party/blink/public/common/manifest/manifest_invariants.h`, with the
//!   string table of `third_party/blink/common/manifest/manifest_invariants.cc`.
//! - `third_party/blink/public/common/safe_url_pattern.h`
//! - `third_party/blink/public/common/manifest/manifest.h`: the data, the
//!   getters, the `Builder` setters, `Build` and `BuildChecked`, the
//!   constructors, `CreateDefault`, `GetDefaultScope`, `ValidateInvariants` and
//!   the `operator==` functions, in [`manifest_builder`] and `manifest.rs`.
//! - `third_party/blink/common/manifest/manifest.cc` and
//!   `manifest_invariants.cc`: the functions of those files, in
//!   [`manifest_builder`] and `manifest_invariants.rs`.
//! - `third_party/blink/common/manifest/manifest_unittest.cc`: all 19 tests
//!   (`ManifestInvariantsTest` Invariant1 to Invariant14, and `ManifestTest`
//!   CreateDefault, GetDefaultScope, ToBuilderRoundTrip,
//!   SharedDataCopyAndBuilderIsolation and Equality), in `manifest_unittest.rs`.
//!   The helpers are a fake, whose MIME type, control character, scheme and
//!   display mode rules follow the C++ helpers (see that file). The language
//!   tags are kept as written, so the tests use `LanguageTag` without
//!   validation (see below).
//! - `third_party/blink/public/common/messaging/message_port_descriptor.h` and
//!   `message_port_descriptor.cc`: the descriptor, its pair, the instrumentation
//!   delegate and the serialization states.
//! - `third_party/blink/public/common/service_worker/service_worker_router_rule.h`,
//!   with the operators of `service_worker_router_rule.cc`.
//!
//! The enums of the blink manifest mojom files (`display_mode.mojom`,
//! `manifest.mojom`, `manifest_launch_handler.mojom`,
//! `manifest_migration_behavior.mojom`) are not in `chromium-mojom`. They are
//! ported in [`manifest_types`].
//!
//! ## Not ported
//!
//! - `third_party/blink/common/loader/throttling_url_loader.cc`: the class
//!   `ThrottlingURLLoader` is ported in [`throttling_url_loader`]. It differs
//!   from C++ in these ways. `chromium-mojom` has no `Receiver` that can be
//!   unbound, paused or reset with a reason, so the client side is a
//!   `ClientTarget` of this crate that queues messages while paused and forwards
//!   to a `Remote` after unbind. The reset reason of
//!   `ResetWithReason` is not sent, since pipes carry no reason. The
//!   `DCHECK_IS_ON()` check `CheckThrottleWillNotCauseCorsPreflight` and the
//!   `TRACE_EVENT` calls are not ported. The `DeleteSoon` of throttles is
//!   replaced by `Rc` lifetimes. The body that is absent is replaced by a closed
//!   data pipe. A header name that is not UTF-8 closes the URL loader pipe. The
//!   factory, the redirect computation and the header conversion are supplied
//!   through the traits `ThrottlingUrlLoaderEnv` and `ThrottlingUrlLoaderFactory`.
//! - The blink helpers that `manifest.cc` and `manifest_invariants.cc` call,
//!   `IsValidFileHandlerMimeType` and `IsValidManifestDisplayMode`
//!   (`manifest/manifest_util.cc`), `IsValidCustomHandlerScheme`
//!   (`custom_handlers/protocol_handler_utils.cc`), `IsIsolatedAppScheme`
//!   (`scheme_registry.cc`) and `ContainsUnicodeControlOrFormat`
//!   (`renderer/platform/text/character.cc`), are defined in files outside this
//!   slice. They are the methods of [`manifest_builder::ManifestHelpers`], which
//!   the caller supplies.
//! - `liburlpattern::Part` is not in the tree. `SafeUrlPattern` takes the part
//!   type as a parameter `P`.
//! - `base::i18n::LanguageTag` (`base/i18n/language_tag.h` and `.cc`) is not
//!   ported. [`manifest_types::LanguageTag`] keeps the tag text only, without
//!   validation and without the canonical form.
//! - `PrintTo` (gtest printing) is not ported.
//! - `ENABLE_PROTECTED_MEDIA_IDENTIFIER_PERMISSION` is not defined anywhere in
//!   the source tree. `PermissionDescriptorInfoToPermissionType` takes the
//!   branch that is not defined: it returns no permission type for
//!   `PROTECTED_MEDIA_IDENTIFIER`.
//!
//! ## Tests not ported
//!
//! - `third_party/blink/common/loader/throttling_url_loader_unittest.cc`, 34
//!   tests, is not ported yet. The class they drive is ported, see above.
//! - `third_party/blink/common/manifest/manifest_unittest.cc`: all its tests are
//!   ported in `manifest_unittest.rs`, see above.
//! - `third_party/blink/common/messaging/message_port_descriptor_unittest.cc` is
//!   ported in `message_port_descriptor.rs`. Its three death tests are compiled
//!   in debug builds only, since the C++ `DCHECK`s they check are `debug_assert!`s.
//!
//! ## Differences from the C++
//!
//! - `CloneableMessage::encoded_message` is an owned `Vec<u8>`, not a view.
//!   `ShallowClone` copies the bytes, and `EnsureDataIsOwned` always copies.
//! - Strings are `Vec<u16>` (`std::u16string`) or `Vec<u8>` (binary), not Rust
//!   `String`, so that the bytes are kept as they are.
//! - An empty `UnguessableToken` is `None`, since the token has no default value.
//!   This applies to `CloneableMessage::sender_agent_cluster_id` and to
//!   `MessagePortDescriptor::id`.
//! - `ToPermissionStatus` and `PermissionDescriptorToPermissionType` panic, as
//!   the C++ `NOTREACHED` and `CHECK` end the process. Both say so under
//!   `# Panics`. The `NOTREACHED` in `IndexedDBKey::CompareTo` panics too, in a
//!   private method.
//! - `UrlLoaderThrottleDelegate` methods take `&self`, and the delegate is held
//!   by `Weak`. A dropped delegate is treated as unset.
//! - `IndexedDBKey::DebugString` formats numbers with Rust's `Display`.
//! - `MessagePortDescriptorPair::default()` creates a channel, as the C++
//!   default constructor does. `MessagePortDescriptorPair::new` takes the two
//!   ports.
//! - `MessagePortDescriptor` uses `dyn Any` as the `ExecutionContext` of the
//!   instrumentation delegate, since the blink execution context is not ported.
//! - The C++ `DCHECK`s of `message_port_descriptor.cc` are `debug_assert!`s, and
//!   their death tests are compiled only in debug builds.
//! - `Manifest` equality does not compare the cached origin, as the C++
//!   `operator==` does. The derived `PartialEq` of `ManifestData` is not
//!   provided, since it would compare the origin.
//!
pub mod cloneable_message;
pub mod indexeddb_key;
pub mod manifest;
pub mod manifest_builder;
pub mod manifest_invariants;
pub mod manifest_types;
#[cfg(test)]
mod manifest_unittest;
pub mod message_port_descriptor;
pub mod permission_utils;
pub mod safe_url_pattern;
pub mod service_worker_router_rule;
pub mod throttling_url_loader;
pub mod url_loader_throttle;
