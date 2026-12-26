// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/password_manager/core/browser`
//! and the blink audio files that they use.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported
//!
//! - `components/password_manager/core/browser/actor_login/actor_login_frame_util.{h,cc}`
//! - `components/password_manager/core/browser/password_manager_client.{h,cc}`
//! - `components/password_manager/core/browser/password_store/password_store_backend.h`
//! - `components/password_manager/core/browser/sync/password_proto_utils.{h,cc}`
//! - `components/password_manager/core/browser/remote_actor/remote_actor_credential_sharing_service.h`
//! - `components/password_manager/core/browser/remote_actor/remote_actor_request_helper.{h,cc}`
//! - `third_party/blink/renderer/platform/audio/audio_array.h`
//! - `third_party/blink/renderer/platform/audio/vector_math_scalar.h`
//!
//! ## Not ported
//!
//! - The Android-only members of `PasswordManagerClient` (`ShowPasswordManagerErrorMessage`,
//!   `ShowKeyboardReplacingSurface`, `NavigateToManagePasskeysPage`,
//!   `GetFirstCctPageLoadUkmRecorder`, `PotentialSaveFormSubmitted`,
//!   `GetWebAuthnCredManDelegateForDriver`, `MarkSharedCredentialsAsNotified`).
//!   They are compiled only for Android.
//! - The iOS-only parts of `IsValidFrameAndOriginToFill`. The Linux branch is ported.
//! - `Data()` of `AudioArray`. The Rust slice `as_span()` replaces the pointer.
//! - The `base::Location` arguments of the store backend methods, which are only
//!   for tracing.
//! - The 16-byte and 32-byte allocation alignment of `AudioArray`.
//!
//! ## Tests not ported
//!
//! All the C++ tests of the three test files of this slice are ported, the 13
//! tests of `password_proto_utils_unittest.cc` and the tests of the two others.
//! The three tests of `remote_actor_request_helper_unittest.cc` use
//! `IdentityTestEnvironment` and `TestURLLoaderFactory`, and no crate of this
//! tree ports those. They are ported with a fake `RemoteActorTransport`, so the
//! real token fetch and the real loader are not run. The `HttpError` test
//! checks that the request asks the transport for one retry on 5xx responses, and
//! does not test the retry itself, which is the transport's job.
//!
//! ## Differences from the C++
//!
//! - Functions that read `features::kActorLoginSyncsPasswordPermissions` have a
//!   `_with_features` variant that takes a `FeatureList`. The plain variant uses
//!   the default list, where the feature is enabled.
//! - `SameDomainOrHost` takes the public suffix list as an argument, because no
//!   crate of this tree ports the built-in list.
//! - Each `IsValidFrameAndOriginToFill` overload has its own name:
//!   `is_valid_frame_and_origin_to_fill` for the flags and
//!   `is_valid_frame_and_origin_to_fill_for_driver` for the driver.
//! - `PasswordManagerClient` is a trait. The embedder's classes that no crate of
//!   this tree has ported are associated types. The C++ default bodies are default
//!   methods. The `nullptr` defaults return `Option`.
//! - `password_client_tag_hash()` takes the hash primitives as an argument.
//! - Proto enum values that are out of range become the default enum value,
//!   because a Rust enum cannot hold an unknown value.
//! - The proto string fields are `String`s in `chromium_proto`, so a message
//!   whose string field is not UTF-8 fails to decode there. The C++ keeps such
//!   bytes, and `UTF8ToUTF16` replaces them with U+FFFD. The functions of this
//!   crate take the decoded `String`s.
//! - `CHECK` in `SpecificsFromStoredCredential` is an `assert_eq!` (see its
//!   `# Panics` section).
//! - `AudioArray` is a `Vec`, zeroed. `try_allocate` reports an allocation that
//!   fails, and `new` panics like the `CHECK`.
//! - `ClampTo`, `std::max` and the unrolled `Conv` loops keep the C++ results,
//!   including with NaN.
//! - The `base::Location` argument of `RemoveLoginAsync` and of the other store
//!   methods is not kept.
//! - `GetPasswordManager()` and `GetPasswordFeatureManager()` have a `_mut`
//!   overload for the non-const C++ call.

pub mod actor_login_frame_util;
pub mod audio_array;
pub mod password_manager_client;
pub mod password_proto_utils;
pub mod password_store_backend;
pub mod remote_actor_credential_sharing_service;
pub mod remote_actor_request_helper;
pub mod vector_math_scalar;
