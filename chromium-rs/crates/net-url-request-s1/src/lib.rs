// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of `net/url_request/url_request.h` and `url_request.cc`.
//! `url_request_context.h` and `url_request_context.cc` are partly ported in
//! [`url_request_context`].
//!
//! ## State
//!
//! This is a partial port. The file-level state is partial, so the files count
//! as not ported in `PORTED.tsv`. Every function that is ported was compared
//! with the C++. Each function that is not ported is marked `missing` there.
//!
//! The request is held as `Rc<RefCell<URLRequest>>`, because the job in
//! `net-url-request-s3` keeps a `Weak` to it.
//!
//! ## Not ported
//!
//! - `URLRequestContext` (url_request_context.h and .cc). The C++ class has about
//!   36 data members, with reporting and device bound sessions enabled. The
//!   struct holds 11 of the services: the host resolver, the SSL configuration
//!   service, the HTTP server properties, the transport security state, the SCT
//!   auditing delegate, the QUIC context, the HTTP user agent settings, the
//!   client socket factory, the cache encryption delegate, the device bound
//!   session service, and the net log. It also holds the flags and the bound
//!   network. The others are missing. Their traits have associated
//!   types or type parameters that this struct does not bind yet (certificate
//!   verifier, network delegate, proxy services, reporting, NEL, DNS attempt
//!   factory, transaction factory, auth factory, job factory, session store), or
//!   their crate is not a dependency (cookie store), or they would make a cycle
//!   (network quality estimator in `net-nqe-s2`). `CreateRequest`,
//!   `GetNetworkSessionParams`, `GetNetworkSessionContext` and
//!   `AssertNoURLRequests` need the request registry or the transaction factory
//!   and are missing. The destructor is partly done: it shuts down the host
//!   resolver, and it drops the device bound session service. The proxy
//!   resolution service, the reporting service, the network error logging
//!   service, the proxy delegate and the request check are missing.
//! - The request lifecycle: `Start`, `StartJob`, `RestartWithJob`, `Cancel`,
//!   `CancelWithError`, `CancelWithSSLError`, `DoCancel`, `Read`, `Redirect`,
//!   `FollowDeferredRedirect`, `ReceivedRedirect`, the `Notify*` functions,
//!   the continue and cancel calls for auth, certificates and local network
//!   access, `AbortAndCloseConnection`, `PrepareToRestart` and
//!   `RetryWithStorageAccess`. They call the network delegate and the
//!   context, which are not ported.
//! - The `Delegate` default bodies for `OnAuthRequired`,
//!   `OnCertificateRequested`, `OnSSLCertificateError`,
//!   `OnPlatformLocalNetworkAccessPermissionRequired` and `OnResponseStarted`.
//!   Their C++ defaults call the request's cancel methods, which are not
//!   ported. The trait does not declare them yet.
//! - The upload stream: `set_upload` and `has_upload`. `UploadDataStream` is
//!   generic over its internal reader, and `URLRequest` does not store one.
//! - `GetStateAsValue`, `LogBlockedBy`, `LogAndReportBlockedBy`,
//!   `LogUnblocked`, which need the net log output of the request. The
//!   `URL_REQUEST_SET_PRIORITY` event of `SetPriority` is also left out for
//!   this reason; the rest of `SetPriority` is ported.
//! - Load timing, error details, `CanSetCookie`, the MIME type, charset and
//!   response code getters, the callbacks for the request and response
//!   headers, the shared dictionary getter, `CalculateStorageAccessStatus`,
//!   `DefaultCanUseCookies`, `SetDefaultCookiePolicyToBlock`, `SetURLChain`,
//!   `set_isolation_info` and its variant, and `SetReferrer`.
//! - The cookie lists, the idempotency, the storage access status and the
//!   device bound session fields are stored, with their getters and setters.
//!   No lifecycle function fills them yet.
//! - `GetWeakPtr`. The request is shared with `Rc`, and the job's weak
//!   reference comes from the caller.
//! - `URLRequestJob` is in `net-url-request-s3`. The trait `URLRequest` that
//!   the job uses is not implemented for this struct yet.
//!
//! ## Tests not ported
//!
//! None of the tests of `url_request_unittest.cc` are ported yet. The file has
//! about 14,000 lines, and most of its tests need the context, a mock HTTP
//! transaction and a test delegate.
//!
//! ## Differences from the C++
//!
//! - The request is `Rc<RefCell<URLRequest>>`, not a stack or heap object
//!   with a raw pointer to the delegate. The delegate is a `Weak` to a
//!   `RefCell<dyn Delegate>`. A delegate that is gone gets no callbacks, as a
//!   null C++ pointer would not.
//! - The delegate methods take the request as `&Rc<RefCell<URLRequest>>`, so
//!   that they can call back into it after the request's borrow is released.
//! - `GetTotalReceivedBytes`, `GetTotalSentBytes` and `GetRawBodyBytes`
//!   return `i64`, not `base::ByteSize`, as the job's trait does.
//! - `URLRequestContext` holds its services as `Option<Box<dyn Trait>>` or
//!   `Option<Box<Struct>>`, and the getters return `Option<&T>`. There are no
//!   mutable getters: the C++ getters return non-const pointers from const
//!   methods, and callers that need `&mut` are not written yet. The setters
//!   are `pub`, not private with a friend builder, because the builder is in
//!   another crate. `URLRequestContext::new` has no pass key.
//! - `net_log` is an `Rc<NetLog>`, not a raw pointer that the context does not
//!   own. The caller keeps its own `Rc`.
//! - `URLRequest::new` takes the creation time, as the caller takes it from
//!   its clock.
//! - `set_method` and the other setters that are `DCHECK`ed in C++ use
//!   `debug_assert!`.
//! - `GetLoadState` returns the state and the parameter as UTF-16 code units.
//!   The C++ `base::UTF8ToUTF16` of the blocked-by name converts invalid UTF-8
//!   with replacement characters. Here the name is a `String`, so its bytes are
//!   already UTF-8.
//! - `ConvertRealLoadTimesToBlockingTimes` and `CreateNetLogWithSource` are
//!   private in C++, and are `pub` or private here as the caller needs.

pub mod url_request;
pub mod url_request_context;
