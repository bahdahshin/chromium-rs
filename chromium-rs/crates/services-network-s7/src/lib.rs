// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the `services/network/public/cpp` files of the network service
//! client library: `simple_url_loader`, `initiator_lock_compatibility`,
//! `loading_params`, and the `service_main` entry type.
//!
//! Covered files:
//! - `services/network/public/cpp/initiator_lock_compatibility.{h,cc}`
//! - `services/network/public/cpp/loading_params.{h,cc}`
//! - `services/service_manager/public/cpp/service_executable/service_main.h`
//! - `services/network/public/cpp/simple_url_loader.{h,cc}`, in
//!   [`simple_url_loader`] with its body handlers, the body reader, and the
//!   upload data pipe getter. The watcher that C++ takes from `mojo::SimpleWatcher`
//!   is the [`simple_watcher`] trait, which the caller supplies.
//!
//! ## State
//!
//! This crate has not been accepted, because 93 C++ tests of the simple URL
//! loader are not ported, and the loader was not fully compared with the C++.
//!
//! ## Not ported
//!
//! - Redirects. `OnReceiveRedirect` fails the request with `ERR_UNEXPECTED`. The
//!   mojom `URLRequestRedirectInfo` is an empty placeholder in the Rust
//!   bindings, so the new URL and the headers to remove cannot be read, and
//!   `FollowRedirect` cannot be sent. The `OnRedirectCallback` is stored, but it
//!   is never called.
//! - `base::Location` (`created_from`). It is only used for tracing.
//! - `WeakPtr` (`GetWeakPtr`). Callers do not hold a loader through a shared
//!   pointer, so none is handed out.
//! - Off-sequence file I/O. `SaveToFileBodyHandler` runs its file work on the
//!   loader's queue, not on a file sequence. `GetTaskPriority` and the
//!   priority argument are therefore not needed.
//! - `net::FileErrorToNetError` and `net::MapSystemError`. Every failure to
//!   create the download file is reported as `ERR_FILE_NOT_FOUND`, not the
//!   specific error.
//! - `OnReadyToStart`. A Rust `URLLoaderFactory` is an `Rc`, so the factory
//!   clone that starts the request in C++ is not needed.
//! - `SetTimeoutTickClockForTest`. The timeout runs on the clock of the
//!   `TaskQueue` given to `create`.
//! - Converting a `ResourceRequest` to the mojom `URLRequest`, and reading a
//!   response code from the mojom head. Neither conversion exists in any crate
//!   here, so both come from [`simple_url_loader::SimpleUrlLoaderEnvironment`],
//!   which the network service sets per thread. Without it, a request fails with
//!   `ERR_FAILED`.
//! - `kSimpleURLLoaderUseReadAndDiscardBodyOption` feature lookup. The caller
//!   sets it with `SimpleURLLoader::set_read_and_discard_body_enabled`.
//!
//! ## Tests not ported
//!
//! `initiator_lock_compatibility_unittest.cc` is fully ported, as
//! `initiator_lock_compatibility::tests`. `loading_params` has no C++ unit test
//! here. The 12 `simple_url_loader` tests in
//! `src/simple_url_loader/tests.rs` are new tests of the loader's own behavior,
//! not one-to-one ports. The C++ `simple_url_loader_unittest.cc` has 93 tests,
//! and none of them is ported by name. Each one is listed below with the reason.
//!
//! Every test below needs a real request, which needs a `ResourceRequest`
//! conversion, and no such conversion exists here. Many also need a running
//! network service or a test server. Those are not in any crate here.
//!
//! - Needs a redirect, which is not ported (see "Not ported"):
//!   `Redirect`, `RedirectFile`, `RedirectData`, `OnRedirectCallback`,
//!   `OnRedirectCallbackTwoRedirects`, `DeleteInOnRedirectCallback`,
//!   `UploadLongStringWithRedirect`, `RetryAfterRedirect`,
//!   `RedirectAfterReceivedResponse`, `TimeoutAfterRedirectTriggered`,
//!   `GetFinalURLAfterRedirect`.
//! - Needs a running network service and `EmbeddedTestServer`:
//!   `BasicRequest`, `GzipBody`, `OnResponseStartedCallback`,
//!   `DeleteInOnResponseStartedCallback`, `DestroyLoaderInOnComplete`,
//!   `DisconnectedURLLoader`, `HttpErrorStatusCodeResponse`,
//!   `HttpErrorStatusCodeResponseAllowed`, `EmptyResponseBody`,
//!   `BigResponseBody`, `ResponseBodyWithSizeMatchingLimit`,
//!   `ResponseBodyWithSizeBelowLimit`, `ResponseBodyWithSizeAboveLimit`,
//!   `ResponseBodyWithSizeAboveLimitPartialResponse`,
//!   `BigResponseBodyWithSizeMatchingLimit`, `BigResponseBodyWithSizeBelowLimit`,
//!   `BigResponseBodyWithSizeAboveLimit`,
//!   `BigResponseBodyWithSizeAboveLimitPartialResponse`,
//!   `NetErrorBeforeHeaders`, `NetErrorBeforeHeadersWithPartialResults`,
//!   `NetErrorAfterHeaders`, `NetErrorAfterHeadersWithPartialResults`,
//!   `TruncatedBody`, `TruncatedBodyWithPartialResults`,
//!   `DestroyServiceBeforeResponseStarts`, `GetFinalURL`,
//!   `DownloadProgressCallbackIncremental`, `OnDownloadProgressCallback`,
//!   `DeleteInDownloadProgressCallback`, `DeleteInDownloadProgressCallback2`.
//! - Needs a request, which needs the `ResourceRequest` conversion, and the
//!   C++ mock URLLoader fixture, which is not ported. Each one is a path
//!   that `simple_url_loader::Handle` implements, but the test does not run it:
//!   `ResponseCompleteBeforeReceivedResponse`,
//!   `ResponseCompleteAfterReceivedResponse`, `CloseClientPipeBeforeBodyStarts`,
//!   `CloseClientPipeOrder`, `ErrorAndCloseClientPipeBeforeBodyStarts`,
//!   `SuccessAndCloseClientPipeBeforeBodyComplete`,
//!   `SuccessAndCloseClientPipeAfterBodyComplete`, `DoubleReceivedResponse`,
//!   `DoubleBodyBufferReceived`, `UnexpectedMessageAfterBodyStarts`,
//!   `UnexpectedMessageAfterBodyStarts2`, `UnexpectedMessageAfterBodyComplete`,
//!   `MoreDataThanExpected`.
//! - Needs an upload, which needs the request conversion and a file or string
//!   in the request body: `UploadShortString`, `UploadLongString`,
//!   `UploadEmptyString`, `UploadShortStringWithRetry`,
//!   `UploadLongStringWithRetry`, `UploadFile`, `UploadFileRange`,
//!   `UploadFileWithPut`, `UploadFileWithRetry`, `UploadNonexistentFile`,
//!   `UploadFileCanceledWithRetry`, `OnUploadProgressCallback`.
//! - Needs retries against a real request: `RetryOn5xx`,
//!   `RetryOnNameNotResolved`, `NoRetryOn4xx`, `RetryOnNetworkChange`,
//!   `RetryWithUnboundFactory`.
//! - Needs a file on disk, a real download, and the file error mapping:
//!   `SimpleURLLoaderFileTest.OverwriteFile`, `FileCreateError`,
//!   `DownloadToSymlinkFails`, `DeleteLoaderDuringRequestDestroysFile`.
//!   The file functions are ported, but the request is not.
//! - Needs the stream consumer with a request, and the posted-task ordering
//!   of C++: `OnDataReceivedCompletesAsync`, `OnDataReceivedDestruction`,
//!   `OnRetryCompletesAsync`, `OnRetryDestruction`.
//! - Needs mock time with a request: `TimeoutTriggered`,
//!   `StreamResumeAfterTimeout`, `TimeoutNotTriggered`,
//!   `TimeNotSetAndTimeAdvanced`. The timeout itself is ported and tested
//!   by `timeout_fails_the_request`.
//!
//! ## Differences from the C++
//!
//! - `SimpleURLLoader` is one struct with a shared state, not an abstract class
//!   with a `SimpleURLLoaderImpl`. The callbacks are taken out of the state
//!   before they run, so no borrow is held during user code.
//! - The URLLoaderClient receiver holds a `Weak` to the state, so dropping the
//!   loader cancels the request, as the C++ destructor does.
//! - Retries reuse the `Rc<dyn URLLoaderFactory>` that was passed in, which
//!   replaces the factory clone.
//! - Upload strings over 256 KiB are streamed through a
//!   `StringUploadDataPipeGetter`. Smaller ones are copied into the request.
//! - Data-pipe readiness is not a Mojo signal. The caller provides a
//!   [`simple_watcher::SimpleWatcherFactory`], because Rust data pipes have no
//!   readiness watch.
//! - The file work for `SaveToFile` runs synchronously on the loader's queue.
//! - `FileWriter` refuses a symlink at the download path with a check of
//!   `std::fs::symlink_metadata`, in place of the `FLAG_NO_FOLLOW` open flag.
//! - The `DataPipeAllocationSize` values in [`loading_params`] are the same as
//!   C++, but `MAX_BYTES_TO_SNIFF` is copied from `net/base/mime_sniffer.h`,
//!   which no crate here has.
//! - No `unsafe` code, and no outside dependencies beyond the path crates.

pub mod initiator_lock_compatibility;
pub mod loading_params;
pub mod service_main;
pub mod simple_url_loader;
pub mod simple_watcher;
