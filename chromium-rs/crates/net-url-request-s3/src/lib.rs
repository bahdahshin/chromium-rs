// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's net/url_request, and of the shared
//! headers that go with them: net/filter/source_stream.h,
//! net/ssl/ssl_private_key.h, net/cookies/cookie_setting_override.h and
//! net/device_bound_sessions/session_store.h.
//!
//! ## State
//!
//! This crate has not been accepted. Nobody has compared it with the C++, and
//! `URLRequestJob` has no C++ tests here.
//!
//! ## Not ported
//!
//! - `net/network_error_logging/persistent_reporting_and_nel_store.h`: the class
//!   has only the two base classes, `ReportingCache::PersistentReportingStore`
//!   and `NetworkErrorLoggingService::PersistentNelStore`, which are not ported.
//! - `URLRequestJob::NotifyConnected`: its argument is `TransportInfo`
//!   (net/base/transport_info.h), which is not ported.
//! - `SessionStoreImpl` (session_store_impl.cc) and the `Session` and
//!   `SessionKey` types. `SessionStore::Create` takes the store factory.
//! - `URLRequest` itself. Only the trait with the calls the job makes is here.
//! - `HttpTransactionFactoryOverride::DisablesNetworkQualityEstimation` is a
//!   method of the request trait, not a separate function.
//!
//! ## Tests not ported
//!
//! The tests of `redirect_util_unittest.cc` are ported. In
//! `url_request_job_unittest.cc`, every test needs a `URLRequest` and its test
//! context, which are not ported, so none is ported here. The tests of
//! `session_store_unittest.cc` need `SessionStoreImpl` and the test key service,
//! which are not ported.
//!
//! ## Differences from the C++
//!
//! - `URLRequestJob::SetUpload` is `URLRequestJobHooks::set_upload`. It is
//!   generic over the upload stream's internal trait, so it is not callable
//!   through a trait object, and it needs `Self: Sized`.
//!
//! - `URLRequestJob` holds the request as a `Weak<RefCell<dyn URLRequest>>`,
//!   as the C++ class holds a `raw_ptr`. A caller must not hold a borrow of
//!   the request while it calls into the job.
//! - The virtual methods of `URLRequestJob` are the `URLRequestJobHooks` trait.
//!   Its defaults are the C++ defaults. Methods that the C++ code calls
//!   `NOTREACHED` for do nothing here, or return `None`.
//! - `PostTask(NotifyDone)`: the task is not posted to a task runner. It is
//!   kept as a flag, and the owner runs it with `run_posted_notify_done`. A
//!   `Kill` before that cancels it, as the weak pointer does in C++.
//! - The completion callback of a read through the source stream chain stores
//!   its result. The job acts on the result after the chain returns, not inside
//!   the callback. The order of the notifications is the same.
//! - Gathering the raw read stats happens inside the raw read, as in C++. It
//!   uses the request through a `Weak`.
//! - `base::ByteSize` is an `i64` count of bytes.
//! - `base::EnumSet<CookieSettingOverride>` is a `BTreeSet`.
//! - The BoringSSL constants in `ssl_private_key` are defined here. The ML-DSA
//!   values are not verified against BoringSSL.
//! - `ComputeRedirectInfo` takes a `RedirectInfoDeps` value, which the caller
//!   gives. Its URL functions are `UrlFunctions`, which `url_parse_s1::Url`
//!   implements.
//! - `SynthesizeRedirectHeaders` takes the `ResponseHeadersDeps` that
//!   `HttpResponseHeaders::new` needs.
//!
//! ## Known C++ issues
//!
//! None found in these files.

pub mod cookie_setting_override;
pub mod redirect_util;
pub mod session_store;
pub mod source_stream;
pub mod ssl_private_key;
pub mod url_request_job;
