// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `google_apis/youtube_music`, with the
//! other files of this slice.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported
//!
//! - `google_apis/youtube_music/youtube_music_api_response_types.h` and `.cc`,
//!   in [`youtube_music_api_response_types`].
//! - `google_apis/common/task_util.h` and `.cc`, in [`task_util`].
//! - `google_apis/gaia/oauth2_access_token_consumer.h` and `.cc`, in
//!   [`oauth2_access_token_consumer`].
//! - `google_apis/gcm/base/mcs_util.h` and `.cc`, in [`mcs_util`].
//! - `google_apis/gcm/engine/gcm_store.h` and `.cc`, in [`gcm_store`].
//! - `crypto/nss_util_chromeos.cc`, in [`nss_util_chromeos`].
//!
//! ## Not ported
//!
//! Left out: `ChromeOSTokenManager::IsCreated` of `crypto/nss_util_chromeos.cc`,
//! which asks whether the global manager exists. Rust has no global manager;
//! the caller owns the value. Logging (`LOG`, `DVLOG`, `PLOG`) is not written,
//! and neither are the thread checker and `ScopedAllowBlockingForNSS`.
//!
//! ## Tests not ported
//!
//! None. All four `TEST` of `google_apis/gcm/base/mcs_util_unittest.cc` are
//! ported in [`mcs_util`]: `BuildLoginRequest`, `ProtobufToTag`,
//! `PersistentIds` and `StreamIds`.
//!
//! ## Differences from the C++
//!
//! - The `int` fields of the response types are zero in a new object. The C++
//!   leaves them uninitialized.
//! - `ToString()` is `Display`. The C++ `%s` arguments are cut at the first NUL
//!   byte, as `c_str()` does; the Rust output does the same.
//! - The JSON conversion is written against `chromium_base::value::Value`, with
//!   the rules of `base::JSONValueConverter`: a missing key keeps the field, and
//!   a value of the wrong type fails the conversion.
//! - `mcs_proto` holds stand-ins for the messages of `mcs.proto` that
//!   `mcs_util` and `gcm_store` use. chromium-proto does not have them yet.
//!   Only the fields that this slice reads or sets are stored, and presence is
//!   kept only where the C++ checks it.
//! - `MCSMessage` (`google_apis/gcm/base/mcs_message.h`) is not ported yet.
//!   `GcmStore` takes it as the associated type `Message`.
//! - `GoogleServiceAuthError` is taken from `google-apis-gaia-s1`.
//! - `OAuth2AccessTokenConsumer::TokenResponse::Builder` is the type
//!   `TokenResponseBuilder`.
//! - `BuildLoginRequest`, `BuildStreamAck` and `BuildSelectiveAck` return the
//!   message by value, where the C++ returns a `std::unique_ptr`.
//! - `task_util` composes callbacks of one argument. Several arguments are
//!   passed as a tuple. A task runner is the trait `PostTaskRunner`.
//! - `nss_util_chromeos` has no global singleton. The state is the value
//!   `ChromeOsTokenManager`, which the caller owns, and the free functions are
//!   its methods. `ChromeOSTokenManager::Get` is `ChromeOsTokenManager::new`,
//!   and the test system slot of `ChromeOSTokenManagerDataForTesting` is the
//!   field `test_system_slot`. The NSS calls are the trait
//!   `ChromeOsNssLibrary`, since the NSS handle of `crypto-s1` is not public.
//!   Dropping the manager does not close the user databases. Each reset or
//!   close of a user does, as the C++ destructor of `ChromeOSUserData` does.
//! - In `nss_util_chromeos`, the work that the C++ runs on the thread pool runs
//!   at once on the calling thread, because NSS slot handles cannot move
//!   between threads. The reply, and each task that the C++ posts to the
//!   current sequence, is queued. `run_posted_tasks` runs the queue.

pub mod gcm_store;
pub mod mcs_proto;
pub mod mcs_util;
pub mod nss_util_chromeos;
pub mod oauth2_access_token_consumer;
pub mod task_util;
pub mod youtube_music_api_response_types;
