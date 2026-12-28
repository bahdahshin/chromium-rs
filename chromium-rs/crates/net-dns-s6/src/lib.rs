// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the Linux DNS configuration and the DNS helper files of `net/dns`
//! and `net/filter`, and `net/http/proxy_client_socket`.
//!
//! Modules:
//! - `dns_config_service_linux`: `net/dns/dns_config_service_linux.{h,cc}`
//! - `dns_udp_attempt`: `net/dns/dns_udp_attempt.{h,cc}`
//! - `mdns_cache`: `net/dns/mdns_cache.{h,cc}`
//! - `fuzzed_source_stream`: `net/filter/fuzzed_source_stream.{h,cc}`
//! - `proxy_client_socket`: `net/http/proxy_client_socket.{h,cc}`
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The glibc `res_ninit` call of the default resolver reader. Safe Rust has no
//!   binding for it. `dns_config_service_linux::create_system_service` (the C++
//!   `DnsConfigService::CreateSystemService`) takes the resolver state from the
//!   caller as a `LinuxResolvReader`, and the file watches come from a
//!   `FilePathWatcherFactory`. The nsswitch file is read with `std::fs`.
//! - `LOG` and `DVLOG` calls. Where the C++ logs an error, the Rust comment says
//!   so.
//! - `DnsUDPAttempt` and `ProxyClientSocket` have no unit tests here, since the
//!   C++ has none for them.
//!
//! ## Tests not ported
//!
//! None. All 33 `TEST_F` of `dns_config_service_linux_unittest.cc` and all 11
//! `TEST_F` of `mdns_cache_unittest.cc` are ported under the same names.
//! `DestroyOnDifferentThread` is changed as described below.
//!
//! ## Differences from the C++
//!
//! - Threads: the C++ `SerialWorker` runs its work on a thread pool. Here it
//!   runs on a `chromium_base::task::TaskQueue` that is driven by the caller.
//!   The reads and their callbacks run when the queue runs.
//! - Ownership: C++ raw pointers and `base::WeakPtr` are `Rc`, `Weak` and
//!   `Rc<RefCell<..>>`. `DnsConfigService` is not `Send`, so
//!   `DestroyOnDifferentThread` creates, watches and drops the service on one
//!   thread of its own.
//! - Work items: the C++ `ConfigReader` reuses one `WorkItem`. Here each read
//!   creates a new work item that shares the readers.
//! - `ResState`: the glibc `__res_state` fields that the code reads are copied
//!   into a crate-local struct. It has `dnsrch`, `ndots`, `retrans` and
//!   `retry`, which `net_cert_s5::scoped_res_state::ResState` lacks. The
//!   nameserver list is then passed to `net_cert_s5::resolv_reader::get_nameservers`.
//! - Constants: `RES_*` values, `MAXNS` (3) and `MAXDNSRCH` (6) were compared
//!   with `/usr/include/resolv.h` and `bits/types/res_state.h` on the machine
//!   that made this port. `_PATH_NSSWITCH_CONF` is `/etc/nsswitch.conf`, as in
//!   `netdb.h`.
//! - Search domains: the C++ `std::string` holds bytes. `DnsConfig::search` is a
//!   `String`, so a domain that is not UTF-8 is dropped, and the config gets
//!   `unhandled_options`. The system resolver is then used.
//! - Read failure: `convert_res_state_to_dns_config` returns `None` where the
//!   C++ returns `nullptr`. A failed read is reported with `on_work_finished`
//!   returning false.
//! - `FuzzedSourceStream`: the C++ fills the caller's `IOBuffer` with `Fill`. In
//!   this crate only `net_base_s4::io_buffer::FillOnceIOBuffer` supports `fill`,
//!   and only once. If `fill` fails, the read completes with `ERR_FAILED`. The
//!   tests use `FillOnceIOBuffer` for this reason. The C++ `OnReadComplete`
//!   callback is `deliver` here.
//! - `FuzzedDataProvider`: the libFuzzer header is not in the tree, so the
//!   methods the stream uses are a trait in this crate.
//! - `DnsUDPAttempt`: the C++ keeps the start time of the attempt. This port
//!   does not keep it. `QueryForParse` adapts the `net_dns_s4` query to the
//!   `net_dns_s3` trait. Its `from_question` is `unreachable!`, since the
//!   parser only calls the other methods.
//! - `mdns_cache`: the code duplicates the `MDnsCache` of `net-dns-s4`. The two
//!   crates are separate, and this one is the port of `net/dns/mdns_cache.cc`.
//! - `ProxyClientSocket`: the C++ class is a base class. Here it is the trait
//!   `ProxyClientSocket`, with the tunnel and auth helpers as free functions.

pub mod dns_config_service_linux;
pub mod dns_udp_attempt;
pub mod fuzzed_source_stream;
pub mod mdns_cache;
pub mod proxy_client_socket;
