// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of Chromium's `net/dns` and `net/http`: the DNS attempts, the
//! resolver reloader, and the bidirectional stream interface.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `net/dns/dns_attempt.h` and `net/dns/dns_attempt.cc`: [`dns_attempt`].
//! - `net/dns/dns_tcp_attempt.h` and `net/dns/dns_tcp_attempt.cc`:
//!   [`dns_tcp_attempt`].
//! - `net/dns/dns_reloader.h` and `net/dns/dns_reloader.cc`: [`dns_reloader`].
//! - `net/dns/dns_config_service.h` and `net/dns/dns_config_service.cc`:
//!   [`dns_config_service`]. `DnsConfigService::CreateSystemService` is not
//!   ported, see below.
//! - `net/dns/system_dns_config_change_notifier.h` and
//!   `net/dns/system_dns_config_change_notifier.cc`:
//!   [`system_dns_config_change_notifier`]. The default constructor is not
//!   ported, see below.
//! - `net/http/bidirectional_stream_impl.h` and
//!   `net/http/bidirectional_stream_impl.cc`: [`bidirectional_stream_impl`]. The
//!   `.cc` only has empty constructors and destructors, which Rust has by
//!   itself.
//!
//! ## Not ported
//!
//! - `DnsConfigService::CreateSystemService` (in `net/dns/dns_config_service.h`)
//!   and the default constructor `SystemDnsConfigChangeNotifier()`. The C++
//!   defines `CreateSystemService` only in the platform files such as
//!   `net/dns/dns_config_service_linux.cc`, and no slice ports those. Build the
//!   service yourself and pass it to `SystemDnsConfigChangeNotifier::new`.
//! - `net/dns/dns_reloader.cc` has Apple-only code, which is not ported.
//!
//! ## Tests not ported
//!
//! None of the tests of `net/dns/dns_config_service_unittest.cc` (13 tests) or
//! `net/dns/system_dns_config_change_notifier_unittest.cc` (11 tests) is left
//! out. They are in the modules `dns_config_service_unittest` and
//! `system_dns_config_change_notifier_unittest`, and they use
//! `test_dns_config_service`, the port of `net/dns/test_dns_config_service.h`
//! and `.cc`. That module is compiled for tests only.
//!
//! ## Differences from the C++
//!
//! - [`dns_attempt::DnsAttempt`] is a trait. The C++ base-class methods that
//!   are not virtual are the functions of [`dns_attempt`], and the default
//!   method `net_log_response_params`.
//! - `get_query` and `get_response` return shared pointers, and
//!   `get_socket_net_log_source` returns the source of the socket's NetLog
//!   instead of the whole `NetLogWithSource`. The attempt shares its state with
//!   the socket callbacks, so a method cannot return a borrow of it. `IsValid`
//!   is checked in `get_response`, as in C++.
//! - [`dns_config_service`]: the virtual methods of `DnsConfigService` are the
//!   trait [`dns_config_service::DnsConfigServicePlatform`]. The methods of the
//!   C++ base class are the default bodies of that trait, and `RefreshConfig`
//!   panics, as `NOTREACHED` does. `Watcher::Watch()` is the trait
//!   [`dns_config_service::Watch`]. The HOSTS work item's `ReadHosts` and
//!   `AddAdditionalHostsTo` are methods of [`dns_config_service::HostsWorkItem`],
//!   not virtual. The parser needs an IDNA, because `DnsHostsParser::parse_hosts`
//!   takes one, so the service and [`dns_config_service::HostsReader`] get it as
//!   an argument. Protected members of the C++ class are public here, because
//!   subclasses and tests of this crate call them. `Watcher::check_on_correct_sequence`
//!   and the other sequence checks do nothing: the service runs on one thread.
//! - [`system_dns_config_change_notifier`]: the C++ lock and the thread-safe
//!   posting are not needed on one thread, so the core is an `Rc`. The observers
//!   are kept in the order they were added. `AddObserver` takes the queue of the
//!   observer, which is the C++ current sequence. `Observer` methods take
//!   `&self`. `SetDnsConfigServiceForTesting` takes the queue that runs `done`.
//! - `DnsConfigService::HostsReader` is a [`dns_config_service::HostsReader`] on
//!   a [`net_cert_s5::serial_worker::SerialWorker`]. Its `OnWorkFinished` is
//!   `HostsReaderHooks::on_work_finished`. The result goes through an `Rc`
//!   shared with the work item, since the work item is a trait object.
//! - [`test_dns_config_service`] (`#[cfg(test)]` only): the C++ test subclasses
//!   are platforms here. `TestPlatform` gives `TestDnsConfigService`, and
//!   `HostsReadingPlatform` gives `HostsReadingTestDnsConfigService`.
//! - `DnsConfigService::Watcher` and `HostsReader`'s `WorkItem` keep weak or
//!   shared handles, so that no cycle keeps the service alive.
//! - `DnsTcpAttempt` reads into buffers that are filled once, and keeps its
//!   response buffer unfilled until the response is complete.
//! - [`dns_reloader`]: `res_ninit` and `res_nclose` are the
//!   [`dns_reloader::ResolverLibrary`] trait, since safe Rust with std only has
//!   no C library calls. Each thread registers its own observer with the
//!   network change notifier, instead of one registration per process.
//! - [`bidirectional_stream_impl`]: the header block of
//!   `quiche::HttpHeaderBlock` is the associated type `HeaderBlock` of
//!   `Delegate`. No crate has that type. `base::OneShotTimer` has no Rust type
//!   either, so it is the empty trait `OneShotTimer`.

pub mod bidirectional_stream_impl;
pub mod dns_attempt;
pub mod dns_config_service;
pub mod dns_reloader;
pub mod dns_tcp_attempt;
pub mod system_dns_config_change_notifier;

#[cfg(test)]
mod dns_config_service_unittest;
#[cfg(test)]
mod system_dns_config_change_notifier_unittest;
#[cfg(test)]
mod test_dns_config_service;
