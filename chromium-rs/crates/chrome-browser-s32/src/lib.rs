// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `chrome/browser/ash` and
//! `chrome/browser/ui/ash/input_method`.
//!
//! ## State
//!
//! This crate has not been accepted, because three of its files are not
//! ported, and no reviewer has compared its files with the C++ yet.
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
//!
//! ## Not ported
//!
//! - `chrome/browser/ash/fusebox/fusebox_moniker.h` and `.cc`.
//! - `chrome/browser/ash/hats/hats_finch_helper.h` and `.cc`.
//! - `chrome/browser/ash/login/login_wizard.h`.
//! - `chrome/browser/ash/login/oobe_quick_start/connectivity/
//!   handshake_helpers.h` and `.cc`.
//!
//! ## Tests not ported
//!
//! - `chrome/browser/ash/fusebox/fusebox_moniker_unittest.cc`.
//! - `chrome/browser/ash/hats/hats_finch_helper_unittest.cc`.
//! - `chrome/browser/ash/login/oobe_quick_start/connectivity/
//!   handshake_helpers_unittest.cc`.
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

pub mod assistive_delegate;
pub mod assistive_input_denylist;
pub mod assistive_window_properties;
pub mod fido_assertion_info;
pub mod file_suggestion_provider;
pub mod ranker_example_util;
pub mod second_device_auth_broker;
#[cfg(test)]
mod second_device_auth_broker_tests;
pub mod url_utils;
