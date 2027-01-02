// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `net/base`, `net/socket`,
//! `net/url_request`, `net/server` and other files of slice 7.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported
//!
//! - `net/base/connection_migration_information.{h,cc}`
//! - `net/socket/stream_socket_close_reason.{h,cc}`
//! - `net/socket/udp_socket_global_limits.{h,cc}`
//! - `net/url_request/clear_site_data.{h,cc}`
//! - `net/server/http_server_request_info.{h,cc}`
//! - `net/base/url_unescape_iterator.{h,cc}`
//! - `net/base/url_search_params_view.{h,cc}`
//! - `net/base/net_errors_posix.cc`: `map_system_error`. The logging is not
//!   ported. The `EIO` branch for Fuchsia is not ported.
//! - `net/base/pickle.h`: the `WriteToPickle`, `ReadValueFromPickle`,
//!   `ReadValuesFromPickle`, `ReadPickleInto` and `CallWithPickleIterator`
//!   helpers, on the `PickleTraits` of `sandbox-linux-s3`.
//! - `net/base/scheduler/net_task_priority.{h,cc}`
//! - `net/base/scheduler/net_task_queues.{h,cc}`: the queues and the observer.
//!   The `base::sequence_manager` that they are created on is a trait,
//!   [`scheduler::net_task_queues::SequenceManager`]. No crate has it.
//! - `net/base/sockaddr_storage.{h,cc}`
//! - `net/extras/shared_dictionary/shared_dictionary_info.{h,cc}`
//! - `net/reporting/reporting_policy.{h,cc}`
//! - `net/ntlm/ntlm_constants.{h,cc}`
//! - `net/proxy_resolution/polling_proxy_config_service.{h,cc}`: see the
//!   differences below.
//!
//! ## Not ported
//!
//! - `PollingProxyConfigService::GetLatestProxyConfig` and its `Core` copy.
//!   They copy a `ProxyConfigWithAnnotation` into the caller's value, and
//!   neither that type nor `ProxyConfig` has a `Clone` in
//!   `net-proxy-resolution-s1`. The inherent method returns an `Rc` instead.
//! - `PollingProxyConfigService::Core::LazyInitializeOriginLoop`. No origin
//!   task runner exists in this crate. The [`polling_proxy_config_service::PollTaskRunner`] runs the poll.
//!
//! ## Tests not ported
//!
//! - The tests of `net/base/pickle_unittest.cc` are ported in full, with all
//!   26 tests. Differences: `multiset` and `multimap` become `Vec`, `char`
//!   becomes `i8`, `flat_set` becomes `BTreeSet`, the fuzz round trip is a
//!   test over fixed values, and the `url::Origin` pickle traits of
//!   `pickle_url_types.h` are a test-only newtype, `PickledOrigin`.
//! - `net/base/scheduler/net_task_queues_unittest.cc`: `SimplePosting` and
//!   `PostingToMultipleQueues` are ported, over a fake sequence manager that
//!   runs the queues by priority. The trace counters are not ported.
//! - `net/base/url_unescape_iterator_unittest.cc` and
//!   `net/base/url_search_params_view_unittest.cc` are ported in full, with
//!   all 19 tests of each file. The fuzz test
//!   `UrlUnescapeIteratorTest.SameOutputAsUnescapePercentEncodedUrl` is
//!   ported as a test over a fixed set of inputs. It does not fuzz.
//!   `UnescapePercentEncodedUrl` of the C++ is taken from
//!   `url_s2::url_util::decode_url_escape_sequences_to_string` in the test
//!   code, because the `net-base-s1` version takes `&str`.
//!
//! ## Differences from the C++
//!
//! - `OwnedUDPSocketCount` releases its count when it is dropped. The C++
//!   destructor does the same, and moving leaves nothing to release.
//! - `HttpServerRequestInfo` keeps the method, path, header names, header
//!   values and body as bytes, because the request comes from the network.
//! - `UrlUnescapeIterator` is a Rust iterator over bytes. Its `value()` and
//!   `increment()` panic where the C++ `CHECK`s fail.
//! - `UrlSearchParamsView::serialize_as_utf8` returns `Vec<u8>`. The decoded
//!   bytes are valid UTF-8 in practice, but the type keeps the bytes as they are.
//! - `PollingProxyConfigService` is not a `ProxyConfigService` trait object:
//!   its config is not `Clone` and not `Send`, so the poll runs on the same
//!   thread through [`polling_proxy_config_service::PollTaskRunner`]. `ProxyConfigWithAnnotation` is not
//!   `Send` because `net-base-s4` `SchemeHostPortMatcherRule` lacks a `Send`
//!   bound.
//! - `net_task_queues` does not record the trace counters of
//!   `OnWillProcessTask`. The histograms are recorded into
//!   `chromium_base::metrics::Histograms`, which stands in for UMA. The
//!   subsampling at 0.001 draws a random number, as in the C++. The tests
//!   record every sample with a sampler of their own.
//! - `ReportingPolicy::use_policy_for_testing` is thread-local, where the C++
//!   one is process-global.

pub mod clear_site_data;
pub mod connection_migration_information;
pub mod http_server_request_info;
pub mod net_errors_posix;
pub mod ntlm_constants;
pub mod pickle;
pub mod polling_proxy_config_service;
pub mod reporting_policy;
pub mod scheduler;
pub mod shared_dictionary_info;
pub mod sockaddr_storage;
pub mod stream_socket_close_reason;
pub mod udp_socket_global_limits;
pub mod url_search_params_view;
pub mod url_unescape_iterator;
