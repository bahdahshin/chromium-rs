// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `chrome/browser/ash` and
//! `chrome/browser/ui/ash/input_method`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `chrome/browser/ash/file_suggest/file_suggestion_provider.h` and `.cc`:
//!   [`file_suggestion_provider`].
//! - `chrome/browser/ash/input_method/url_utils.h` and `.cc`: [`url_utils`],
//!   with its unit test file.
//! - `chrome/browser/ash/input_method/assistive_input_denylist.h` and `.cc`:
//!   [`assistive_input_denylist`], with its unit test file.
//! - `chrome/browser/ash/input_method/assistive_window_properties.h` and `.cc`:
//!   [`assistive_window_properties`].
//! - `chrome/browser/ui/ash/input_method/assistive_delegate.h`:
//!   [`assistive_delegate`].
//! - `chrome/browser/ash/login/oobe_quick_start/connectivity/
//!   fido_assertion_info.h` and `.cc`: [`fido_assertion_info`].
//! - `chrome/browser/ash/login/oobe_quick_start/second_device_auth_broker.h`
//!   and `.cc`, with its unit test file: [`second_device_auth_broker`].
//! - `chrome/browser/ash/power/ml/smart_dim/ranker_example_util.h` and `.cc`,
//!   with its unit test file: [`ranker_example_util`].
//! - `chrome/browser/ash/fusebox/fusebox_moniker.h` and `.cc`, with its unit
//!   test file: [`fusebox_moniker`].
//! - `chrome/browser/ash/hats/hats_finch_helper.h` and `.cc`, with its unit
//!   test file: [`hats_finch_helper`].
//! - `chrome/browser/ash/login/oobe_quick_start/connectivity/
//!   handshake_helpers.h` and `.cc`, with its unit test file:
//!   [`handshake_helpers`]. The messages of
//!   `connectivity/proto/aes_gcm_authentication_message.proto` are in
//!   [`aes_gcm_authentication_message`].
//! - `chrome/browser/ash/login/login_wizard.h`: [`login_wizard`].
//!
//! ## Not ported
//!
//! Every file of the slice is ported. Nothing is left open.
//!
//! ## Tests not ported
//!
//! None. Every unit test file of the slice is ported.
//!
//! ## Differences from the C++
//!
//! - The C++ registry of a host comes from the global public suffix list. That
//!   list is not in a crate, so the functions of [`url_utils`] and
//!   [`assistive_input_denylist`] take the graph as an argument. The tests use
//!   a [`net_base_s1`] `RuleList` with the public suffixes that they need, taken
//!   from `effective_tld_names.dat`.
//! - `std::u16string` fields are `Vec<u16>`.
//! - The C++ `base::WeakPtr` of the assistive delegate is a `std::rc::Weak`.
//! - [`second_device_auth_broker`]: the state lives in an `Rc<RefCell<..>>`,
//!   and the callbacks hold a `Weak` to it, as the C++ callbacks hold a
//!   `WeakPtr`. No borrow is held while a callback runs. The network is the
//!   trait `BrokerLoader`, which extends the `RequestLoader` of the endpoint
//!   fetcher, and it also supplies the API key and the OAuth client id. The
//!   attestation flow is the trait `AttestationFlow` of `chromeos-ash-s29`.
//! - The network traffic annotations keep their names only: the semantics and
//!   policy text of the C++ `net::DefineNetworkTrafficAnnotation` calls is
//!   not in the Rust.
//! - The durations of the C++ metrics come from `ScopedMockElapsedTimersForTest`.
//!   The Rust metrics measure the real time, so the tests check the number of
//!   samples of the duration histograms, not their value.
//! - The Rust broker has a `metrics_sink()` accessor, which gives the sink of
//!   its histograms. The C++ broker does not expose its metrics.
//! - The `QS_LOG` messages of the C++ are not written.
//! - [`ranker_example_util`]: no crate has `ranker_example.pb.h`, so
//!   `RankerExample` and `Feature` are small types of this crate, with the
//!   fields that the functions use. The `Feature` oneof is an enum.
//!   The test `SafeGetFeature` of the C++ is named `safe_get_feature_copies_the_feature`
//!   here, because a test cannot have the name of the function it calls.
//! - The `ash::GetChannel()` value of the C++ is converted to the `Channel` of
//!   `components-variations-s2`: the two enums have the same values.
//! - [`fusebox_moniker`]: the C++ constants `fusebox::kMonikerSubdir` and
//!   `fusebox::kMonikerFilenamePrefixWithTrailingSlash` come from
//!   `third_party/cros_system_api/dbus/service_constants.h`, which is not in the
//!   tree. They are the arguments of `MonikerMap::new`. The tests use the subdir
//!   `moniker` that the C++ test inputs need, and the prefix
//!   `/media/fuse/fusebox/moniker/` that the header comment gives. The static
//!   `ExtractToken` and `GetFilename` are methods, because they need the two
//!   constants. `ExtractTokenResult` is a top-level type, not nested. The
//!   `CHECK_CURRENTLY_ON(UI)` of the non-static methods is not written: the
//!   Rust value is owned by one caller. `CreateMoniker` draws its random
//!   numbers from `SystemRandom`, and `create_moniker_with_random` takes them
//!   from the caller. `token::from_string` of `chromium-base` takes upper case
//!   hexadecimal digits only.
//! - [`hats_finch_helper`]: the C++ reads the feature parameters of the global
//!   `FeatureList`. The Rust takes the `FeatureList` as the last argument of
//!   the constructor and of the static functions. The C++ `CHECK` of the
//!   feature (with `NotFatalUntil::M161`) is an `assert!`. `base::RandDouble`
//!   is `SystemRandom::double`. The `LOG(ERROR)` messages are not written. The
//!   `FromMillisecondsSinceUnixEpoch(double)` of the start date cuts the value
//!   to whole microseconds, and a NaN gives the null time. The tests use a
//!   copy of the in-memory pref store of
//!   `components-optimization-guide-s7`, because the one of
//!   `components-prefs-s2` is test-only.
//! - [`handshake_helpers`]: the AES-256-GCM is the trait `Aes256Gcm`, and the
//!   nonce source is `third_party_api::crypto::SecureRandom`. The tests use a
//!   fake AES-GCM that is not a cipher: it accepts exactly the key, nonce and
//!   additional data that sealed the message. The functions take the AES and
//!   the random source, and the C++ default arguments (`nonce`, `role`) are
//!   explicit arguments. `auth_token` and `auth_string` are bytes, `&[u8]` and
//!   `Vec<u8>`. The `QS_LOG` messages are not written.
//! - [`aes_gcm_authentication_message`]: no crate has the generated code of the
//!   `.proto` file, so the three messages are written here with the wire format
//!   of `SerializeToString` and `ParseFromString`, for the fields that the
//!   handshake uses.
//! - [`login_wizard`]: the C++ declares two functions without bodies. They are
//!   methods of the trait `LoginWizard`, and the objects that the C++ takes as
//!   pointers are associated types of `LoginWizardTypes`, passed in
//!   `WizardObjects`. The `scoped_refptr` arguments are the `Clone` associated
//!   types. Every object is passed by a shared reference.

pub mod aes_gcm_authentication_message;
pub mod assistive_delegate;
pub mod assistive_input_denylist;
pub mod assistive_window_properties;
pub mod fido_assertion_info;
pub mod file_suggestion_provider;
pub mod fusebox_moniker;
pub mod handshake_helpers;
#[cfg(test)]
mod handshake_helpers_tests;
pub mod hats_finch_helper;
pub mod login_wizard;
pub mod ranker_example_util;
pub mod second_device_auth_broker;
#[cfg(test)]
mod second_device_auth_broker_tests;
pub mod url_utils;
