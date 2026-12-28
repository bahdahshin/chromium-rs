// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of Chromium's `chrome/updater/net` and `chrome/updater/policy`, and of
//! `net/cert/merkle_audit_proof`, `net/ssl/threaded_ssl_private_key`,
//! `net/filter/gzip_header` and `net/dns/host_resolver_mdns_task`. The modules
//! have the paths of the C++ files.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported
//!
//! - `chrome/updater/policy/policy_manager.{h,cc}`: [`chrome::updater::policy::policy_manager`].
//! - `chrome/updater/net/network_fetcher_libcurl.{h,cc}`: [`chrome::updater::net::network_fetcher_libcurl`].
//!   The libcurl easy handle is the trait `CurlEasy`, so the transfers run on
//!   any libcurl binding.
//! - `chrome/updater/net/fetcher_callback_adapter.{h,cc}`: [`chrome::updater::net::fetcher_callback_adapter`],
//!   including `MakePostRequestObserver` and `MakeFileDownloadObserver` as
//!   `make_post_request_observer` and `make_file_download_observer`.
//! - `net/dns/host_resolver_mdns_task.{h,cc}`: [`net::dns::host_resolver_mdns_task`].
//! - `net/cert/merkle_audit_proof.{h,cc}`: [`net::cert::merkle_audit_proof`].
//! - `net/ssl/threaded_ssl_private_key.{h,cc}`: [`net::ssl::threaded_ssl_private_key`].
//! - `net/filter/gzip_header.{h,cc}`: [`net::filter::gzip_header`].
//!
//! ## Not ported
//!
//! - `net/http/http_status_code_list.h`: the list is in
//!   `net_http_s1::http_status_code`, and this crate has no copy of it.
//! - `kUpdaterVersion`, the default user agent of `network_fetcher_libcurl`:
//!   it is not in the source tree. The user agent is a parameter of
//!   `LibcurlNetworkFetcher::create`.
//! - `kNetTaskSchedulerHostResolver`, the feature flag of the mDNS task: it is
//!   a `bool` parameter of `HostResolverMdnsTask::new`.
//!
//! ## Tests not ported
//!
//! - `chrome/updater/net/network_fetcher_libcurl_unittest.cc`: all 11 tests are
//!   ported in `network_fetcher_libcurl/tests.rs`, with the names in snake_case.
//!   They run against a fake libcurl binding, so the curl error and option
//!   values are the labels of the fake, not the libcurl values.
//! - `chrome/updater/policy/policy_manager_unittest.cc`: the four tests are
//!   ported (NoPolicies, InvalidPolicies, PolicyRead, WrongPolicyValueType).
//! - `net/cert/merkle_audit_proof_unittest.cc`: the test and the three death
//!   tests are ported as `should_panic` tests.
//! - `chrome/updater/net/fetcher_callback_adapter.cc` has no unit test in the
//!   C++ tree. Its two tests in this crate are new.
//! - `net/dns/host_resolver_mdns_task.cc` has no unit test in the C++ tree.
//!   Its four tests in this crate are new, with a fake MDNS client.
//!
//! ## Differences from the C++
//!
//! - `PolicyManager` takes the updater scope in [`chrome::updater::policy::policy_manager::PolicyManager::with_scope`].
//!   `PolicyManager::new` uses `UpdaterScope::User`, as `chrome-updater-s1`
//!   does for Linux, because the process-wide scope of C++ is not in this
//!   crate.
//! - `LibcurlNetworkFetcher` runs each transfer on its own `std::thread`. The
//!   `NetworkFetcher` callbacks are not `Send`, so they stay in a thread-local
//!   registry on the queue thread. Events from the transfer thread are posted
//!   to the queue through a `RemotePoster`, and each callback runs there.
//! - The curl constants and option values are associated constants and
//!   methods of the traits `CurlEasy` and `CurlInfo`, because no curl header is
//!   in the source tree. The curl write and header callbacks are arguments of
//!   `CurlEasy::perform` (a `CurlSink`), not options.
//! - The response body is converted with lossy UTF-8, since the update client
//!   callback takes a `String`. The response code is an `i32`.
//! - `LibcurlNetworkFetcher` does not log the `ErrorBuffer` text or the
//!   `VLOG`s.
//! - `MerkleAuditProof::nodes` are `Vec<Vec<u8>>`: the hashes are binary.
//! - `ThreadedSSLPrivateKey` posts its work through the
//!   [`net::ssl::threaded_ssl_private_key::SingleThreadTaskRunner`] trait,
//!   which the caller supplies. The delegate is `Send`, and the reply runs on
//!   the task runner's thread.
//! - The delegate of `ThreadedSSLPrivateKey` is kept behind a `Mutex`.
//!   `get_provider_name` and `get_algorithm_preferences` wait for a `sign` that
//!   runs on the task runner. C++ calls them at once, on any thread, without a
//!   lock.
//! - `HostResolverMdnsTask` takes the `Idna` converter and the feature flag as
//!   parameters, since the result constructors canonicalize names. It keeps
//!   its transactions with `Weak` back pointers, so there is no `Rc` cycle.
//!   `get_results` returns a `Vec` in query order.
//! - The TXT, PTR and SRV results of the mDNS task are read as lossy UTF-8.
//!   A record with missing rdata gives `ERR_UNEXPECTED`.
//! - The observers of `fetcher_callback_adapter` run their own callbacks
//!   directly, as the C++ `Impl` classes do. The `Make...` functions post the
//!   callbacks to the queue they were called on, as
//!   `base::BindPostTaskToCurrentDefault` does. A self-owned receiver keeps the
//!   observer alive until the remote end closes.
//! - `GZipHeader` cannot be copied, as in C++. The flags `FLAG_FTEXT` and
//!   `FLAG_RESERVED` are left out: the C++ code does not use them.
//! - `Z_DEFLATED` is 8, the value of the zlib constant, which is not in the
//!   source tree. RFC 1952 gives 8 for the deflate method.
//! - `CHECK` and `CHECK_LT` are `assert!`s with a `# Panics` note.
//! - Logging (`VLOG`) is left out.

pub mod chrome;
pub mod net;
