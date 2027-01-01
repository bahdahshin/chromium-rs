// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `net/proxy_resolution`, with the other files
//! of this slice.
//!
//! C++ files covered:
//!
//! - `net/proxy_resolution/pac_file_fetcher.{h,cc}` in [`pac_file_fetcher`]
//! - `net/proxy_resolution/dhcp_pac_file_fetcher.{h,cc}` in
//!   [`dhcp_pac_file_fetcher`]
//! - `net/url_request/static_http_user_agent_settings.{h,cc}` in
//!   [`static_http_user_agent_settings`]
//! - `ipc/message_view.{h,cc}` in [`message_view`]
//! - `services/viz/public/cpp/compositing/region_capture_bounds_mojom_traits.h`
//!   in [`region_capture_bounds_mojom_traits`]
//! - `net/device_bound_sessions/jwk_utils.{h,cc}` in [`jwk_utils`]
//! - `net/proxy_resolution/proxy_config_service_linux.{h,cc}` in
//!   [`proxy_config_service_linux`]
//! - `base/nix/xdg_util.{h,cc}`: only `GetDesktopEnvironment` and the
//!   `base::Environment` trait, in [`xdg_util`]
//!
//! ## State
//!
//! This crate has not been accepted, because the tests of the Linux proxy
//! settings and of the key utilities are not ported, and a part has not been
//! compared with the C++.
//!
//! ## Not ported
//!
//! - `base/nix/xdg_util.{h,cc}`: the XDG directory functions, the app sandbox
//!   detection and the activation token are not ported. Only the desktop
//!   environment detection that the proxy service uses is.
//! - `net/device_bound_sessions/jwk_utils.cc`: see the tests below.
//!
//! ## Tests not ported
//!
//! - `net/device_bound_sessions/jwk_utils_unittest.cc`: the eleven tests
//!   `CreateJwkRS256`, `CreateJwkES256`, `CreateJwkES384`,
//!   `CreateJwkUnsupportedKey`, `CreateJwkThumbprintRS256`,
//!   `CreateJwkThumbprintES256`, `CreateJwkThumbprintES384`,
//!   `CreateJwkThumbprintUnsupportedKey`, `GetJwkThumbprintES256`,
//!   `GetJwkThumbprintKeyNotFound` and `GetJwkThumbprintInvalidSpki` are not
//!   ported yet. They run the JWK functions on real SubjectPublicKeyInfo data
//!   (and on the fixed keys of `crypto/test_support.cc` and
//!   `net/device_bound_sessions/test_support.cc`). The crate has no
//!   `KeyLibrary` that parses those keys, so the test needs one written
//!   before the tests can run.
//! - `net/proxy_resolution/proxy_config_service_linux_unittest.cc`: the eight
//!   `TEST_F`s `BasicGSettingsTest`, `BasicEnvTest`, `GSettingsNotification`,
//!   `KDEConfigParser`, `KDEHomePicker`, `KDEFileChanged`,
//!   `KDEMultipleKioslaverc` and `UnsetDesktopMarksFromSystem` are not ported
//!   yet. They use `ProxyRulesExpectation` from
//!   `net/proxy_resolution/proxy_config_service_common_unittest.{h,cc}`, which
//!   is not ported yet either. Only the helper tests of this crate exist.
//!   The proxy service itself is ported completely.
//!
//! ## Differences from the C++
//!
//! - `PacFileFetcher` and `DhcpPacFileFetcher` are traits. The C++ pointers to
//!   `URLRequestContext` and the `std::u16string*` output become a borrowed
//!   `&URLRequestContext` and a `&mut Vec<u16>`.
//! - `isolation_info()` of `PacFileFetcher` is a provided method that reads the
//!   field of [`pac_file_fetcher::PacFileFetcherBase`]. The transient isolation
//!   info uses `url_parse_s1::Url::default()` and an empty suffix list.
//! - `MessageView` is generic over the handle type, because
//!   `mojo::native::SerializedHandlePtr` is not in any crate yet.
//! - The region capture bounds conversions are functions, not
//!   `StructTraits` specialisations. Reading cannot fail, as in the C++, since
//!   the token and rectangle reads always return true.
//! - `jwk_utils` takes a `KeyLibrary` and a `Primitives` as parameters, where
//!   C++ uses the global BoringSSL-backed functions.
//! - `proxy_config_service_linux` is single threaded. The glib, notification
//!   and main threads of the C++ are one thread here: the posted tasks go to
//!   the [`proxy_config_service_linux::SequencedTaskRunner`] that the caller
//!   passes in. The debounce timers run on the `TaskQueue` from
//!   `ProxyConfigServiceLinux::timer_queue`.
//! - The GIO client and the inotify file descriptor are the traits
//!   `GSettingsBackend` and `InotifyBackend`, passed in through `Backends`.
//!   Without them the GNOME and KDE desktops get no setting getter, where the
//!   C++ always has one.
//! - The delegate takes the URL authority of the proxy code as
//!   `Rc<dyn ProxyDeps>`, since no global URL parser is passed around.
//! - Environment values and `kioslaverc` lines are read as UTF-8 text. Bytes
//!   that are not UTF-8 become U+FFFD in `kioslaverc`, and an environment
//!   variable that is not UTF-8 is unset.
//! - The suffix matching rewrite rebuilds a hostname rule from its text, since
//!   the rule trait has no `GenerateSuffixMatchingRule` method.
//! - The bypass rule parser uses `FeatureList::default()`, not the process
//!   feature list.

pub mod dhcp_pac_file_fetcher;
pub mod jwk_utils;
pub mod message_view;
pub mod pac_file_fetcher;
pub mod proxy_config_service_linux;
pub mod region_capture_bounds_mojom_traits;
pub mod static_http_user_agent_settings;
pub mod xdg_util;

#[cfg(test)]
mod proxy_config_service_linux_tests;
