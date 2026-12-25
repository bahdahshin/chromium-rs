// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `net/extras`, `net/url_request` and
//! `net/log`: the referrer policy, the redirect info, the URL request job
//! factory, the storage access status cache, the device-bound session mode,
//! the cookie crypto delegate, and the `NetLogWithSource` class.
//!
//! C++ files covered:
//!
//! - `net/url_request/referrer_policy.h` and `net/url_request/referrer_policy.cc`
//!   as [`referrer_policy`]
//! - `net/url_request/redirect_info.h` and `net/url_request/redirect_info.cc` as
//!   [`redirect_info`]
//! - `net/url_request/url_request_job_factory.h` and
//!   `net/url_request/url_request_job_factory.cc` as [`url_request_job_factory`]
//! - `net/url_request/storage_access_status_cache.h` as
//!   [`storage_access_status_cache`]
//! - `net/url_request/device_bound_session_mode.h` as [`device_bound_session_mode`]
//! - `net/extras/sqlite/cookie_crypto_delegate.h` as [`cookie_crypto_delegate`]
//! - `net/log/net_log_with_source.h` and `net/log/net_log_with_source.cc` as
//!   [`net_log_with_source`]
//! - `net/extras/sqlite/sqlite_persistent_cookie_store.h` and
//!   `net/extras/sqlite/sqlite_persistent_cookie_store.cc`: only the helpers in
//!   [`sqlite_persistent_cookie_store`]. The store itself is not ported.
//!
//! ## Not ported
//!
//! - `net/extras/sqlite/sqlite_persistent_cookie_store.h` and `.cc`: the class
//!   `SQLitePersistentCookieStore`, its `Backend`, and the database schema,
//!   migration, load, batch and commit code. They need `CanonicalCookie`
//!   (`net/cookies/canonical_cookie.h`), the cookie enums
//!   (`net/cookies/cookie_constants.h`), `CookieMonster::PersistentCookieStore`
//!   (`net/cookies/cookie_monster.h`), `sql::Database` and `sql::Statement`
//!   (`sql/`), and `base::TaskPriority`. None of them is in a crate yet. The
//!   functions that do not need them are ported: `CookieKeyedLoadNetLogParams`,
//!   `RecordCookieLoadProblem` and `RecordCookieCommitProblem`, with their enums.
//!   `GetCookieStoreBackgroundSequencePriority` needs `base::TaskPriority`, and
//!   `HistogramCookieAge` needs `CanonicalCookie`.
//! - `net/url_request/redirect_info.cc`: `RedirectInfo::ComputeRedirectInfo`
//!   calls `URLRequestJob::ComputeReferrerForPolicy` (`url_request_job.cc`) and
//!   `SiteForCookies::FromUrl` (`net/cookies/site_for_cookies.cc`). The caller
//!   supplies both through [`redirect_info::RedirectInfoDeps`].
//! - `net/url_request/url_request_job_factory.cc`: `URLRequest`, `URLRequestJob`,
//!   `URLRequestErrorJob`, `URLRequestHttpJob` and `URLRequestInterceptor` are
//!   in other files. The caller supplies them through
//!   [`url_request_job_factory::UrlRequestView`],
//!   [`url_request_job_factory::RequestJobMaker`] and
//!   [`url_request_job_factory::URLRequestInterceptor`].
//! - `net/url_request/storage_access_status_cache.h`: the enum
//!   `cookie_util::StorageAccessStatus` is in `net/cookies/cookie_util.h`, which
//!   is not ported. The cache is generic over the status type.
//! - The `ThreadChecker` of `URLRequestJobFactory` (`DCHECK_CALLED_ON_VALID_THREAD`).
//! - The `DCHECK`, `CHECK` messages, logs and tracing. `DCHECK`s are
//!   `debug_assert!`.
//!
//! ## Tests not ported
//!
//! - `net/extras/sqlite/sqlite_persistent_cookie_store_unittest.cc` is not
//!   ported. It tests the store.
//! - `net/url_request/redirect_info_unittest.cc`: only `MethodForRedirect` is
//!   ported, with the same 20 cases. The other tests build URLs with `GURL`, and
//!   no crate has the URL parser. No `UrlFunctions` implementation exists yet.
//! - `net/url_request/url_request_job_factory_unittest.cc`: the two tests send
//!   `foo://bar` through a `URLRequest`. They need the URL parser and the
//!   request, so they are not ported. The invalid-URL case, the handler
//!   registration, and the trait defaults are ported.
//! - `net/url_request/storage_access_status_cache_unittest.cc` is ported in
//!   full. Its `EXPECT_CHECK_DEATH` cases are `#[should_panic]` tests, which
//!   run in a debug build, because the checks are `debug_assert!`.
//!
//! ## Differences from the C++
//!
//! - `NetLogWithSource` has no dummy NetLog. Its default value has no NetLog,
//!   and each method that would log does nothing, which is what the dummy did.
//! - `NetLogWithSource::AddByteTransferEvent(count, bytes)` uses only the bytes
//!   that the slice holds. A count that is too large or negative is cut to the
//!   slice. C++ reads past the end in that case. The span overload clamps the
//!   length to `i32::MAX`. C++ `checked_cast`s it, which crashes instead.
//! - `URLRequestJobFactory::SetInterceptorForTesting` is a field of the factory.
//!   In C++ it is a static that all factories share.
//! - `ComputeRedirectInfo` takes a [`redirect_info::RedirectRequest`] instead of
//!   thirteen arguments. Its default arguments are fields that the caller sets.
//! - `RedirectInfo::new_referrer` is bytes, as the C++ `std::string` is.
//! - `StorageAccessStatusCache` returns `None` from
//!   `get_status_for_third_party_context` when the cache is unset, and asserts
//!   in a debug build. C++ aborts.
//! - `SQLitePersistentCookieStore` helpers take a [`chromium_base::metrics::Histograms`]
//!   for the histograms, which C++ records globally.
//! - `net_log_with_source::NetLogWithSource` borrows its NetLog, and the global
//!   one is `NetLog::get()`.

pub mod cookie_crypto_delegate;
pub mod device_bound_session_mode;
pub mod net_log_with_source;
pub mod redirect_info;
pub mod referrer_policy;
pub mod sqlite_persistent_cookie_store;
pub mod storage_access_status_cache;
pub mod url_request_job_factory;
