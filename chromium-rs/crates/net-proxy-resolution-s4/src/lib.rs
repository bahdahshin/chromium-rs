// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of `net/proxy_resolution`, `net/ntlm`, `net/socket` and
//! `net/url_request` from Chromium.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files ported
//!
//! - `net/proxy_resolution/proxy_resolver_factory.{h,cc}`:
//!   [`proxy_resolver_factory`].
//! - `net/ntlm/ntlm_buffer_reader.{h,cc}`: [`ntlm_buffer_reader`], complete,
//!   including `ReadTargetInfo` and `ReadTargetInfoPayload`.
//! - `net/socket/bottleneck_buffer.{h,cc}`: [`bottleneck_buffer`], complete.
//!   The class takes the [`chromium_base::task::TaskQueue`] that runs its
//!   timers and callbacks. The C++ uses the current sequence.
//! - `net/proxy_resolution/multi_threaded_proxy_resolver.{h,cc}`:
//!   [`multi_threaded_proxy_resolver`]. Ported with an inherent API, not the
//!   `ProxyResolver` and `ProxyResolverFactory` traits. See "Differences" below.
//! - `net/url_request/url_request_error_job.{h,cc}`: [`url_request_error_job`],
//!   complete in its logic, with tests that use a fake `URLRequest`.
//! - `net/socket/socket_net_log_params.{h,cc}`: [`socket_net_log_params`].
//! - `net/socket/udp_net_log_parameters.{h,cc}`: [`udp_net_log_parameters`].
//!
//! ## Not ported
//!
//! Nothing in the listed C++ files is left unported. The proxy resolver
//! traits in `net-proxy-resolution-s1` cannot deliver an asynchronous result,
//! so [`multi_threaded_proxy_resolver`] does not implement them. It provides
//! the same behaviour through its own methods. That gap is documented in the
//! module, not a missing function.
//!
//! ## Tests not ported
//!
//! - `net/socket/bottleneck_buffer_unittest.cc`: `BottleneckBufferDeathTest.
//!   NullDataReadyCallbackCHECKs` and `NullSpaceAvailableCallbackCHECKs` are
//!   type-level necessities, not ported. Their callbacks are `impl Fn() +
//!   'static` arguments, so a null callback cannot be passed. The other tests
//!   of the file are ported in `bottleneck_buffer::tests`.
//! - `net/ntlm/ntlm_buffer_reader_unittest.cc`: all 59 tests of
//!   `NtlmBufferReaderTest` are ported: 42 in `ntlm_buffer_reader::reader_tests`
//!   and the 17 `ReadTargetInfo*` tests in `ntlm_buffer_reader::target_info_tests`.
//! - `net/proxy_resolution/multi_threaded_proxy_resolver_unittest.cc`: all 11
//!   tests are ported in `multi_threaded_proxy_resolver::tests`. The C++ mock
//!   expectations on the callback and the request being null have no
//!   counterpart, because the synchronous resolver trait takes no callback or
//!   request argument.
//!
//! The tests of the modules are in their own `#[cfg(test)]` modules.
//!
//! ## Differences from the C++
//!
//! - The `NtlmBufferReader` is generic over the lifetime of its buffer. The
//!   payload reader borrows the part of the message that the security buffer
//!   describes.
//! - `ReadAvPairHeader` returns the AV id as the raw `u16`, not as
//!   `TargetInfoAvId`, because the enum has no value for an unknown id.
//!   `ReadTargetInfo` keeps every pair, with the raw id, as [`ntlm_buffer_reader::RawAvPair`].
//!   `ReadTargetInfo` reads each payload in one step. The C++ copies it, then
//!   reads the fields it needs. The cursor ends at the same place.
//! - `ReadMessageType` does not write `message_type` when the value is not one
//!   of the three message types. The C++ writes the invalid value and returns
//!   false. The caller must discard the reader in both cases.
//! - `NetLogUDPDataTransfer` takes the bytes as a slice, and `byte_count` is
//!   kept as given. The C++ reads `byte_count` bytes from a pointer.
//! - `ProxyResolverFactory` is a trait, as in `net-proxy-resolution-s2`. Its
//!   base class state is `ProxyResolverFactoryBase`. Its request is the marker
//!   trait `ProxyResolverFactoryRequest`, which has no `get_load_state`, since
//!   the C++ request has none.
//! - `BottleneckBuffer` is used on one `TaskQueue`, which is not `Send`. Its
//!   sequence check records the thread at construction, and `push`, `pull`,
//!   `set_callbacks` and `reset` compare it. The C++ binds on first use.
//!   `push` and `pull` return `i32`. A count above `i32::MAX` is clamped, where
//!   the C++ uses `checked_cast`. Its callbacks run in posted tasks of the
//!   queue. Before `set_callbacks` no signal is dispatched.
//! - `MultiThreadedProxyResolver` does not implement `ProxyResolver`, and
//!   `MultiThreadedProxyResolverFactory` does not implement
//!   `ProxyResolverFactory`. `get_proxy_for_url` takes the results, callback
//!   and request as arguments and returns `ERR_IO_PENDING`, as the C++ does.
//!   `create_proxy_resolver` returns the request in place of the C++ return
//!   code, which is `ERR_IO_PENDING`. The traits cannot deliver the
//!   asynchronous result. The worker threads run a `Send`
//!   synchronous resolver, which the C++ does not have. The resolver is
//!   registered on a [`chromium_base::task::TaskQueue`]: its callbacks run on
//!   that queue, and the worker threads reply through a `RemotePoster`.
//! - The net log of a query must be `'static`, because a job outlives the call
//!   that started it. The worker's own net log events are kept in the job and
//!   replayed on the queue when the job completes, so they appear after the
//!   events of the caller, not while the worker runs. If the resolver is
//!   deleted while a query runs, the deletion waits for the worker, and then
//!   replays the events of that query on the deleting thread.
//! - An extra worker that failed to create its resolver still takes queries.
//!   A query that runs on it completes with `ERR_UNEXPECTED`.
//! - The `ProxyResolver` trait path has no `NetLog` for its waiting and
//!   submitted events. Only the inherent methods record them.
//! - `URLRequestErrorJob` is a [`URLRequestJob`] with hooks. The base class has
//!   no kill hook, so the owner of the job calls
//!   `URLRequestErrorJob::kill`, which the C++ class overrides.
//!
//! [`URLRequestJob`]: net_url_request_s3::url_request_job::URLRequestJob

pub mod bottleneck_buffer;
pub mod multi_threaded_proxy_resolver;
pub mod ntlm_buffer_reader;
pub mod proxy_resolver_factory;
pub mod socket_net_log_params;
pub mod udp_net_log_parameters;
pub mod url_request_error_job;
