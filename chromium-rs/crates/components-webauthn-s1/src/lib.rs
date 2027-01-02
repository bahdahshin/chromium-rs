//! Port of the Chromium slice `components-webauthn-s1`: the WebAuthn JSON
//! conversions and the helpers of the WebAuthn browser code, with the small
//! modules that the same files depend on.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `components/browser_apis/ui_controllers/toolbar/icon_handle.cc` keeps its
//!   provider in a reference-counted pointer. The Rust [`icon_handle::IconHandle`]
//!   keeps an `Rc`, so it is single-threaded, as the C++ is on the UI thread.
//! - `components/bidi_mapper/host/bidi_mapper_host_impl.cc` is not in this
//!   slice. [`bidi_mapper_host::create`] takes a [`bidi_mapper_host::BidiMapperHostFactory`]
//!   that starts the host, and the browser context belongs to that factory.
//! - The ChromeOS `PLATFORM_FEATURE_*` macros of `feature_entry_macros.h` are
//!   ported as functions, and they are not gated on ChromeOS.
//!
//! ## Tests not ported
//!
//! None. The 32 tests of the seven unit test files of the slice are ported:
//! 9 of `value_conversions_unittest.cc`, 9 of
//! `file_access_copy_or_move_delegate_factory_unittest.cc`, 4 of
//! `rate_limiter_slide_window_unittest.cc`, 3 of `nudge_cap_tracker_unittest.cc`,
//! 3 of `bidi_mapper_host_unittest.cc`, 2 of `icon_handle_unittest.cc` and 2 of
//! `synthetic_field_trial_helper_unittest.cc`.
//!
//! ## Differences from the C++
//!
//! - `value_conversions` returns `Result<_, String>` where the C++ returns a
//!   pair of a value and an error field name. The error is the field name,
//!   such as `"attestationObject"`, and the message is built from it.
//! - The `KeyLibrary` argument of the response parsers is generic, instead of
//!   the global key library of the C++.
//! - The request parser's `CHECK(!extensions.is_null())` is not needed, because
//!   the mojom extensions field is not optional in Rust.
//! - The origin is serialized by [`value_conversions`] itself: an opaque origin
//!   is `null`, and the default ports 80, 443 and 21 are omitted. This matches
//!   `url::Origin::Serialize`.
//! - `ToByteVector` has no step of its own: the base64url decoder already
//!   returns bytes, so `base64url_strict` gives the result directly.
//! - `InvalidMakeCredentialField` and `InvalidGetAssertionField` are one
//!   function, `invalid_field`, which formats the field name the same way.
//! - The destructor of `FileAccessCopyOrMoveDelegateFactory` is not needed: the
//!   instance lives in the registry until it is replaced or deleted, so it never
//!   drops while still registered.
//! - `rate_limiter_slide_window` keeps its state behind `Weak`, and the clock is
//!   a `Clock`, so the C++ destructor is a Rust `Drop` of the owned state.
//! - `file_access` keeps the process-wide instance in a `Mutex`, where the C++
//!   uses a raw static pointer.
//! - `continuous_search_config` is a `Mutex` in a `OnceLock`, not a static
//!   that is set once. Its module name differs from the C++ file name because
//!   the C++ file is `components/continuous_search/renderer/config.cc`.
//! - `dino_image` stores each row as bytes, and its width is `DINO_WIDTH_BYTES`.
//! - The randomized test of `rate_limiter_slide_window` takes its jitter from a
//!   fixed xorshift sequence in the range of 0 to 100 ms, where the C++ test
//!   draws from `base::RandIntInclusive`. It makes the same assertions.
//! - `bidi_mapper_host_unittest.cc` runs its three tests against a `FeatureList`
//!   value, not the process-wide feature state.
//! - A move of `NudgeCapTracker` keeps its recent nudge times. The C++ move
//!   constructor copies the cap and the duration only.

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

pub mod bidi_mapper_features;
pub mod bidi_mapper_host;
pub mod command_storage_read_status;
pub mod continuous_search_config;
pub mod decision_source;
pub mod dino_image;
pub mod feature_activation;
pub mod feature_entry_macros;
pub mod file_access_copy_or_move_delegate_factory;
pub mod icon_handle;
pub mod internal_authenticator;
pub mod nudge_cap_tracker;
pub mod proto_extras_lib;
pub mod rate_limiter_slide_window;
pub mod session_constants;
pub mod sharing_target_device_info;
pub mod synthetic_field_trial_helper;
pub mod value_conversions;
