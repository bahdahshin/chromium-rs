// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's net/url_request, and of the shared
//! headers that go with them: net/filter/source_stream.h,
//! net/ssl/ssl_private_key.h, net/cookies/cookie_setting_override.h,
//! net/device_bound_sessions/session_store.h and
//! net/network_error_logging/persistent_reporting_and_nel_store.h.
//!
//! ## State
//!
//! Every function was compared with the C++. `URLRequestJob` is tested with a
//! fake request and a fake subclass, because its C++ tests need classes that
//! are not ported.
//!
//! ## Not ported
//!
//! - `SessionStoreImpl` (session_store_impl.cc) and the `Session` and
//!   `SessionKey` types. `SessionStore::Create` takes the store factory.
//! - `URLRequest` itself. Only the trait with the calls the job makes is here.
//! - `HttpTransactionFactoryOverride::DisablesNetworkQualityEstimation` is a
//!   method of the request trait, not a separate function.
//! - The `GzipSourceStream`, `BrotliSourceStream` and other filters that
//!   `SetUpSourceStream` creates. No crate ports them yet.
//! - The subclasses of the job, such as `URLRequestTestJob` and
//!   `URLRequestRedirectJob`. They are in other files of net/url_request.
//!
//! ## Tests not ported
//!
//! The tests of `redirect_util_unittest.cc` are ported. In
//! `url_request_job_unittest.cc`, the nine `URLRequestJobComputeReferrer`
//! tests are ported. The twelve `URLRequestJobTest` tests are not, and each
//! one needs the `URLRequest` machinery and an HTTP transaction, which are
//! not ported:
//!
//! - `TransactionNoFilter`, `TransactionNoFilterWithInvalidLength`,
//!   `TransactionNotifiedWhenDone`, `SyncTransactionNotifiedWhenDone`,
//!   `SyncSlowTransaction`: the body is read through a `MockNetworkLayer`
//!   transaction, a `URLRequestContext` and `TestDelegate`.
//! - `RedirectTransactionNotifiedWhenDone`,
//!   `RedirectTransactionWithReferrerPolicyHeader`,
//!   `TransactionNotCachedWhenNetworkDelegateRedirects`: the redirects are
//!   followed by `URLRequest`, through an HTTP transaction.
//! - `EmptyBodySkipFilter`, `InvalidContentGZipTransaction`, `SlowFilterRead`,
//!   `SlowBrotliRead`: they need the gzip and brotli source streams, which
//!   are not ported, as well as the transaction.
//!
//! The tests of `session_store_unittest.cc` need `SessionStoreImpl` and the
//! test key service, which are not ported.
//!
//! ## Differences from the C++
//!
//! - `URLRequestJob::SetUpload` is `URLRequestJobHooks::set_upload`. It is
//!   generic over the upload stream's internal trait, so it is not callable
//!   through a trait object, and it needs `Self: Sized`.
//! - `URLRequestJob` holds the request as a `Weak<RefCell<dyn URLRequest>>`,
//!   as the C++ class holds a `raw_ptr`. A caller must not hold a borrow of
//!   the request while it calls into the job.
//! - The virtual methods of `URLRequestJob` are the `URLRequestJobHooks` trait.
//!   Its defaults are the C++ defaults. Methods that the C++ code calls
//!   `NOTREACHED` for do nothing here, or return `None`.
//! - `PostTask(NotifyDone)`: the job takes a `TaskRunnerForPriority`, the
//!   caller's choice of `SequencedTaskRunner` for a priority. `OnDone` posts
//!   a closure to it. The closure does nothing if the job was killed or
//!   dropped after the post, as the C++ weak pointer does. The C++ feature
//!   check `kNetTaskSchedulerURLRequestJob` is the caller's choice.
//! - `NotifyDone` is the same function for the posted closure and for the
//!   direct call. It takes the request and the `has_handled_response` cell,
//!   so that the closure can run without the job.
//! - `URLRequestJob::NotifyConnected` passes the `TransportInfo` of
//!   `net_http_s8` to the request.
//! - A redirect that also needs auth fails a `CHECK` in C++, and panics here.
//! - The job borrows the request while it notifies it. An implementation of
//!   `URLRequest` must not call into the job from inside a notification.
//! - A pending read of the source stream chain must complete inside
//!   `read_raw_data_complete`. In C++ a stream may complete at any time.
//! - The completion callback of a read through the source stream chain stores
//!   its result. The job acts on the result after the chain returns, not inside
//!   the callback. The order of the notifications is the same.
//! - Gathering the raw read stats happens inside the raw read, as in C++. It
//!   uses the request through a `Weak`.
//! - `base::ByteSize` is an `i64` count of bytes.
//! - `base::EnumSet<CookieSettingOverride>` is a `BTreeSet`.
//! - The BoringSSL constants in `ssl_private_key` are defined here. See the
//!   note in that module on which values are confirmed.
//! - `ComputeRedirectInfo` takes a `RedirectInfoDeps` value, which the caller
//!   gives. Its URL functions are `UrlFunctions`, which `url_parse_s1::Url`
//!   implements.
//! - `SynthesizeRedirectHeaders` takes the `ResponseHeadersDeps` that
//!   `HttpResponseHeaders::new` needs.
//! - `PersistentReportingAndNelStore` is a trait with the two store traits as
//!   supertraits. Both store traits have `Flush`, so a type implementing both
//!   has two `flush` methods, one per trait.
//!
//! ## Known C++ issues
//!
//! None found in these files.

pub mod cookie_setting_override;
pub mod persistent_reporting_and_nel_store;
pub mod redirect_util;
pub mod session_store;
pub mod source_stream;
pub mod ssl_private_key;
pub mod url_request_job;
