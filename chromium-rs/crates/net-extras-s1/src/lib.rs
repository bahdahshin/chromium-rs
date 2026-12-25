// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `net/extras`, `net/url_request` and
//! `net/log`: the referrer policy, the redirect info, the URL request job
//! factory, the storage access status cache, the device-bound session mode,
//! the cookie crypto delegate, the SQLite persistent cookie store, and the
//! `NetLogWithSource` class.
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
//!   `net/extras/sqlite/sqlite_persistent_cookie_store.cc` as
//!   [`sqlite_persistent_cookie_store`]. The base class
//!   `SQLitePersistentStoreBackendBase` (`sqlite_persistent_store_backend_base.cc`)
//!   is folded into its backend, because no crate has it.
//!
//! ## Not ported
//!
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
//!   ported. The store has its own tests, in [`sqlite_persistent_cookie_store`],
//!   with an in-memory database that knows the statements of the store. They
//!   check the same behaviour, but they are not the C++ cases.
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
//! - `SQLitePersistentCookieStore` records its histograms in a
//!   [`chromium_base::metrics::Histograms`] that the caller passes in. C++
//!   records them globally.
//! - The store has no task runners. Its background sequence is the calling
//!   thread, and the batch timer is [`SQLitePersistentCookieStore::commit_if_due`],
//!   which the caller calls. A load that waits for the crypto delegate runs from
//!   [`SQLitePersistentCookieStore::crypto_init_completed`]. `Flush` runs its
//!   callback after the commit, in the same call.
//! - The store's dependencies that are not ported are traits, supplied by the
//!   caller in [`sqlite_persistent_cookie_store::CookieStoreEnvironment`]:
//!   `sql::Database` (`third_party_api::sql::Database`) opens and runs the
//!   statements, and `CanonicalCookie::FromStorage`, `CookiePartitionKey` from
//!   storage and serialized, `CookieMonster::GetKey`, the cookie origin URL, the
//!   SHA-256 digest and the clock come from the same trait.
//! - `sql::Database::Raze` is `raze_and_poison` in the trait. The database is
//!   not used after a reset, so the difference does not matter.
//! - `sql::MetaTable::Init` is not in the trait. A database with no version
//!   (version 0) gets the current version and compatible version, which is what
//!   `Init` does when it creates the table. Otherwise the stored versions are
//!   kept.
//! - `CHECK` and `DCHECK` in the store: a failed `CHECK` that C++ would crash on,
//!   such as creating the schema over an existing table, is a `false` return.
//!   `DCHECK`s are `debug_assert!`s. `LOG` and `DLOG` are not written out. The
//!   UMA timers record the time from [`sqlite_persistent_cookie_store::CookieStoreEnvironment::now`].
//! - The SQL statements are the C++ text. The value of a cookie
//!   is passed to the environment as bytes, because it need not be UTF-8.
//! - An out-of-range `priority` gives `Medium`. The C++ expects none. An
//!   out-of-range `source_scheme` gives `Unset`, as C++ does.
//! - `DatabaseErrorCallback` runs the kill at once. C++ posts it to the
//!   background sequence.
//! - The thread-safety annotation `GUARDED_BY` of the backend's lock is not code.
//!   [`sqlite_persistent_cookie_store::Backend`] owns the state that the lock
//!   guarded, and its methods take `&mut self`, so no lock is needed.
//! - `NetLogWithSource` is kept by the store at `Load`, as C++ keeps it, and the
//!   store's events go to the NetLog that was passed in.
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
