// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of Chromium's HSTS and key pinning code: `net/http/transport_security_*`,
//! `net/cert/key_pinning_state*`, `net/cert/require_ct_delegate`,
//! `net/cert/strong_key_requirements`, `net/base/expiring_cache.h`,
//! `net/extras/preload_data/decoder`, and `net/dns/dns_names_util`.
//!
//! C++ files covered:
//!
//! - `net/base/expiring_cache.h` as [`expiring_cache`]
//! - `net/dns/dns_names_util.h` and `.cc` as [`dns_names_util`]
//! - `net/extras/preload_data/decoder.h` and `.cc` as [`decoder`]
//! - `net/cert/key_pinning_state.h` and `.cc` as [`key_pinning_state`]
//! - `net/cert/key_pinning_state_chrome.h` and `.cc` as [`key_pinning_state_chrome`],
//!   with `key_pinning_state_chrome_data.h` as [`key_pinning_state_chrome_data`]
//! - `net/cert/key_pinning_state_dynamic.h` and `.cc` as [`key_pinning_state_dynamic`]
//! - `net/cert/require_ct_delegate.h` and `.cc` as [`require_ct_delegate`]
//! - `net/cert/strong_key_requirements.h` and `.cc` as [`strong_key_requirements`]
//! - `net/http/transport_security_state.h` and `.cc` as [`transport_security_state`]
//! - `net/http/transport_security_persister.h` and `.cc` as
//!   [`transport_security_persister`]
//! - `net/http/transport_security_state_source.h` as [`transport_security_state_source`]
//! - `net/http/transport_security_state_pins_source.h` as
//!   [`transport_security_state_pins_source`]. It is not in the shared list of
//!   this slice, and it is needed by the key pinning code, so it is here.
//!
//! ## Not ported
//!
//! - The generated data is not in the tree: the HSTS preload trie
//!   (`transport_security_state_static.h`), the static pins
//!   (`transport_security_state_static_pins.h`, behind
//!   [`key_pinning_state_chrome_data::CompiledPinsData`]), the strong keys list
//!   (behind [`strong_key_requirements::PreloadedStrongKeysBuild`]), and the
//!   build time (`base::GetBuildTime()`). The HSTS source is set with
//!   [`transport_security_state::set_transport_security_state_source_for_testing`],
//!   and the build time with [`transport_security_state::TransportSecurityState::with_build_time`].
//! - `base::ImportantFileWriter` is not in the tree. [`transport_security_persister::ImportantFileWriter`]
//!   is the trait the persister needs.
//! - The `TransportSecurityPersister` constructor posts the file load to a
//!   background thread. The caller reads the file with
//!   [`transport_security_persister::load_state`] and calls
//!   [`transport_security_persister::complete_load`].
//! - The parser of the public key and of the certificate's SubjectPublicKeyInfo
//!   (BoringSSL and `net/cert/asn1_util`) is the trait
//!   [`strong_key_requirements::CertificateKeyParser`].
//! - `crypto::hash::Sha256` is the trait `third_party_api::crypto::Digest`.
//! - The `net/dns/public/dns_protocol.h` limits are written out in
//!   `dns_names_util.rs`, since that file is not ported yet.
//!
//! ## Tests not ported
//!
//! - `net/http/transport_security_state_unittest.cc`: the tests of dynamic state
//!   are ported. The others need the test sources of the preload list and of the
//!   pins, made by a tool.
//! - `net/http/transport_security_persister_unittest.cc` is not ported.
//! - `net/cert/key_pinning_state_chrome_unittest.cc` needs the test pins
//!   (`key_pinning_state_chrome_test_util`), which are generated. Not ported.
//! - `net/cert/key_pinning_state_dynamic_unittest.cc`,
//!   `net/cert/key_pinning_state_unittest.cc`,
//!   `net/cert/strong_key_requirements_unittest.cc`,
//!   `net/base/expiring_cache_unittest.cc` and
//!   `net/dns/dns_names_util_unittest.cc` are not ported one by one. The tests
//!   in `tests.rs` cover the same functions with values derived from the C++.
//!   Those tests use a test digest, not SHA-256, which does not change the
//!   results they check.
//!
//! ## Differences from the C++
//!
//! - Process-wide state of C++ is passed in or kept per thread: the HSTS source
//!   and the static pin overrides are thread-local, the strong keys overrides
//!   are fields of [`strong_key_requirements::StrongKeyRequirements`], and the
//!   feature list is a snapshot in each state.
//! - Names that C++ gives as bytes or as `std::string` are bytes where the data
//!   comes from the wire ([`dns_names_util::network_to_dotted_name`] returns
//!   `Vec<u8>`), and `&str` for host names.
//! - Where C++ has a CHECK or NOTREACHED on data, the port returns a failure
//!   instead of crashing.
//! - Comparisons of `char` in the preload decoder are signed, as in C++.
//! - `base::Time::Now()` is [`time_now`], the wall clock.

use std::time::{SystemTime, UNIX_EPOCH};

use chromium_base::time::{Time, TimeDelta};

/// `base::Time::Now()`: the wall clock. The C++ function has no crate here
/// yet, so it is defined here, once.
pub(crate) fn time_now() -> Time {
    let micros = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_micros()).unwrap_or(i64::MAX)
        });
    Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
}

pub mod decoder;
pub mod dns_names_util;
pub mod expiring_cache;
pub mod key_pinning_state;
pub mod key_pinning_state_chrome;
pub mod key_pinning_state_chrome_data;
pub mod key_pinning_state_dynamic;
pub mod require_ct_delegate;
pub mod strong_key_requirements;
pub mod transport_security_persister;
pub mod transport_security_state;
pub mod transport_security_state_pins_source;
pub mod transport_security_state_source;

#[cfg(test)]
mod tests;
