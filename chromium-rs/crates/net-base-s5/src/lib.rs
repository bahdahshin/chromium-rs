// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `net/base`: the network change notifier, the
//! network and proxy delegates, the network interfaces, the connection endpoint
//! metadata and the privacy mode.
//!
//! C++ files covered:
//!
//! - `net/base/proxy_delegate.h` and `net/base/proxy_delegate.cc` as
//!   [`proxy_delegate`]
//! - `net/base/network_change_notifier.h` and
//!   `net/base/network_change_notifier.cc` as [`network_change_notifier`]
//! - `net/base/network_delegate.h` and `net/base/network_delegate.cc` as
//!   [`network_delegate`]
//! - `net/base/network_interfaces.h` and `net/base/network_interfaces.cc` as
//!   [`network_interfaces`]
//! - `net/base/connection_endpoint_metadata.h` and
//!   `net/base/connection_endpoint_metadata.cc` as
//!   [`connection_endpoint_metadata`]
//! - `net/base/privacy_mode.h` and `net/base/privacy_mode.cc` as [`privacy_mode`]
//! - `net/base/session_usage.h` as [`session_usage`]
//!
//! ## Not ported
//!
//! - `net/base/network_change_notifier.cc`: `GetNetworkInterfaceCache` and
//!   `GetNetworkInterfaceCacheInternal` are only compiled for Fuchsia. The file
//!   therefore counts only its other lines.
//! - The platform notifiers of `CreateIfNeeded`: `NetworkChangeNotifierLinux`,
//!   `NetworkChangeNotifierWin`, `NetworkChangeNotifierApple`,
//!   `NetworkChangeNotifierPassive` and `NetworkChangeNotifierFuchsia` are in
//!   other files. The caller passes the platform default as a closure.
//! - The default `SystemDnsConfigChangeNotifier` singleton, which C++ makes when
//!   it is given none. The caller always passes one.
//! - The Windows and Apple branches of `ConnectionTypeFromInterfaceList`: the
//!   Teredo, link-local and Apple tunnel exclusions. The Linux branch is ported,
//!   which excludes only "vmnet" interfaces.
//! - `GetNetworkList`, `GetWifiSSID`, `SetWifiOptions` and the Windows
//!   `EnsureWinsockInit`: they call the operating system, so they are the
//!   [`network_interfaces::NetworkInterfaceSource`] trait, which the caller
//!   supplies.
//! - `network_delegate.cc`: the `DCheckIncludedAndExcludedCookieLists` check in
//!   `AnnotateAndMoveUserBlockedCookies`, which is in `cookie_util`.
//! - Tracing (`TRACE_EVENT_INSTANT`, the perfetto track) and logging.
//!
//! ## Tests not ported
//!
//! - `net/base/network_interfaces_unittest.cc`: `GetNetworkList` and `GetWifiSSID`
//!   read the real network of the machine, so they are not ported. The
//!   `GetHostName` test reads the real host name. It is ported with an injected
//!   operating system call, which tests the logic.
//! - `net/base/network_change_notifier_unittest.cc`: the connection cost fixture
//!   and its two tests need the platform notifier from `CreateIfNeeded`. The
//!   tests that used the mock of `net/base/mock_network_change_notifier.h` are
//!   ported with a test backend that has the same settings. The Windows and Apple
//!   cases of the interface tests are ported with the Linux results.
//! - `net/base/connection_endpoint_metadata_unittest.cc` and
//!   `net/base/network_delegate_unittest.cc` are ported in full, with the same
//!   inputs and expected values. The delegate test uses a test cookie type that
//!   implements [`network_delegate::CookieAccessEntry`].
//!
//! ## Differences from the C++
//!
//! - The notifier is an `Rc<NetworkChangeNotifier>` with a
//!   [`network_change_notifier::NetworkChangeNotifierBackend`], which holds the
//!   C++ virtual methods. The global pointer and the observer lists are per
//!   thread, and the observers are held weakly. Observers are called at once,
//!   not on their own task runners.
//! - `CreateIfNeeded` and `CreateMockIfNeeded` return `Rc`. `SetFactory` returns
//!   whether the factory was set, where C++ aborts when one is set.
//! - The calculator timers run on a [`chromium_base::task::TaskQueue`] given to
//!   `NetworkChangeNotifier::new`.
//! - The classes of other files are associated types or traits: the request,
//!   the headers, the cookies, the origin and the SSL info of
//!   [`network_delegate::NetworkDelegate`], and the proxy resolution service of
//!   [`proxy_delegate::ProxyDelegate`]. `url::Origin` is an associated type,
//!   since no crate of this port is a dependency for it.
//! - The `DnsConfig` argument of `SystemDnsConfigChangeObserver` is left out.
//! - The `DCHECK`s are `debug_assert!`s. Where a `CHECK` could abort on data from
//!   the caller, the function says what it does instead.
//! - Enums are Rust enums, so the range checks of the name functions are not
//!   needed. The default arguments of the `ForTests` functions are explicit.
//! - `std::u16string` is `&[u16]` for the PAC script error, and
//!   `ProxyDelegate::set_proxy_resolution_service` takes a `Weak`, so the delegate
//!   does not keep the service alive.
//! - `NetworkChangeNotifier::DisableForTest` is the top-level `DisableForTest`.

pub mod connection_endpoint_metadata;
pub mod network_change_notifier;
pub mod network_delegate;
pub mod network_interfaces;
pub mod privacy_mode;
pub mod proxy_delegate;
pub mod session_usage;
