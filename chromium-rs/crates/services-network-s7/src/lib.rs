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
//! This crate has not been accepted, because 67 of the 93 C++ tests of the
//! simple URL loader and its handling of redirects are not ported.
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
//! ## Tests ported
//!
//! `simple_url_loader::matrix_tests` ports 26 of the 93 tests of
//! `simple_url_loader_unittest.cc`. Each runs for every parameter set that the
//! C++ `INSTANTIATE_TEST_SUITE_P` gives it: the five download types, the three
//! read-and-discard settings, and, for `SimpleURLLoaderTest`, whether the
//! request is adopted (`adopt`). The network side is
//! `simple_url_loader::scripted_server`, a `URLLoaderFactory` that answers each
//! URL with the messages the C++ `EmbeddedTestServer` makes for that URL:
//! `OnReceiveResponse` with a body pipe, the body bytes, then `OnComplete`.
//! Ported: `BasicRequest`, `GzipBody`, `HttpErrorStatusCodeResponse`,
//! `HttpErrorStatusCodeResponseAllowed`, `EmptyResponseBody`,
//! `BigResponseBody`, `ResponseBodyWithSize*` (four), `BigResponseBodyWithSize*`
//! (four), `NetErrorBeforeHeaders`, `NetErrorBeforeHeadersWithPartialResults`,
//! `NetErrorAfterHeaders`, `NetErrorAfterHeadersWithPartialResults`,
//! `TruncatedBody`, `TruncatedBodyWithPartialResults`,
//! `DestroyServiceBeforeResponseStarts`, `GetFinalURL`,
//! `DestroyLoaderInOnComplete`, `DisconnectedURLLoader`, and the file tests
//! `OverwriteFile` and `DownloadToSymlinkFails`.
//!
//! `GzipBody` reports an encoded length of 20 bytes, which the script sets. It
//! is not the length of a gzip stream of the body. The loader does not decode
//! bodies, so the check only needs the encoded length to be smaller.
//!
//! The tests of `initiator_lock_compatibility_unittest.cc` are ported in
//! `initiator_lock_compatibility::tests`. `loading_params` has no C++ unit test.
//! The 12 tests in `simple_url_loader::tests` are the loader's own tests with
//! an adopted pipe; they are not ports of `simple_url_loader_unittest.cc`.
//!
//! ## Tests not ported
//!
//! 67 tests of `simple_url_loader_unittest.cc` are not ported yet, so this
//! crate is not complete.
//!
//! Sixteen need a redirect. The loader's redirect handling is not ported (see
//! "Not ported"), and the redirect message cannot carry its data here:
//! `URLRequestRedirectInfo` is an empty struct in the Rust bindings, because
//! the mojom source declares it with no fields and its contents come from a
//! C++ typemap. Named in `missing_from_dependencies` for the reviewer:
//! `chromium_mojom::services::network::public::mojom::url_loader::URLRequestRedirectInfo`.
//! `Redirect`, `RedirectFile`, `RedirectData`, `OnRedirectCallback`,
//! `OnRedirectCallbackTwoRedirects`, `DeleteInOnRedirectCallback`,
//! `OnRedirectCallbackReturnsExistingToBeRemovedHeaders`,
//! `OnRedirectCallbackReturnsNonExistingToBeRemovedHeaders`,
//! `UploadShortStringWithRedirect`, `UploadLongStringWithRedirect`,
//! `RetryAfterRedirect`, `RedirectAfterReceivedResponse`,
//! `GetFinalURLAfterRedirect`, `OnResponseStartedCallback` (its server URL
//! redirects), `TimeoutAfterRedirectTriggered`,
//! `CrossOriginRedirectStripsAuthorizationHeader`.
//!
//! The other 51 are not ported yet: `FileCreateError` needs
//! `net::FileErrorToNetError` (see "Not ported"). Also
//! `DeleteInOnResponseStartedCallback`, `DeleteLoaderDuringRequestDestroysFile`, `OnDataReceivedCompletesAsync`,
//! `OnDataReceivedDestruction`, `OnRetryCompletesAsync`, `OnRetryDestruction`,
//! `ResponseCompleteBeforeReceivedResponse`, `ResponseCompleteAfterReceivedResponse`,
//! `CloseClientPipeBeforeBodyStarts`, `CloseClientPipeOrder`,
//! `ErrorAndCloseClientPipeBeforeBodyStarts`, `SuccessAndCloseClientPipeBeforeBodyComplete`,
//! `SuccessAndCloseClientPipeAfterBodyComplete`, `DoubleReceivedResponse`,
//! `DoubleBodyBufferReceived`, `UnexpectedMessageAfterBodyStarts`,
//! `UnexpectedMessageAfterBodyStarts2`, `UnexpectedMessageAfterBodyComplete`,
//! `MoreDataThanExpected`, `DownloadProgressCallbackIncremental`,
//! `OnDownloadProgressCallback`, `DeleteInDownloadProgressCallback`,
//! `DeleteInDownloadProgressCallback2`, `OnUploadProgressCallback`,
//! `DeleteInOnUploadProgressCallback`, `RetryOn5xx`, `RetryOnNameNotResolved`,
//! `NoRetryOn4xx`, `RetryOnNetworkChange`, `RetryWithUnboundFactory`,
//! `TimeoutTriggered`, `StreamResumeAfterTimeout`, `TimeoutNotTriggered`,
//! `TimeNotSetAndTimeAdvanced`, `TimeoutAfterRetryNotTriggered`,
//! `TimeoutAfterRetryTriggered`, and the upload tests `UploadShortString`,
//! `UploadLongString`, `UploadEmptyString`, `UploadShortStringWithRetry`,
//! `UploadLongStringWithRetry`, `UploadFile`, `UploadFileRange`,
//! `UploadFileWithPut`, `UploadFileWithRetry`, `UploadNonexistentFile`,
//! `UploadFileCanceledBeforeLoaderStarted`, `UploadFileCanceledWithRetry`,
//! `UploadLongStringStartReadTwice`, `UploadLongStringReadPartOfUploadBodyBeforeRestartBodyRead`.
//!
//! Each of these is still to be ported in this crate. None is excluded for a
//! reason that is true under rule 13 yet.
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
//! - When a download to a file is destroyed, its consumer is told at once with an
//!   empty path. C++ tells it from a posted task, after the file is deleted.
//! - `FileWriter` refuses a symlink at the download path with a check of
//!   `std::fs::symlink_metadata`, in place of the `FLAG_NO_FOLLOW` open flag. The
//!   check is not atomic: a link made between the check and the open is followed.
//! - A partly downloaded file is deleted when its writer is dropped, as the C++
//!   destructor of `SaveToFileBodyHandler` does. A finished file is kept.
//! - Temporary download files have a random name and mode 0600 on Unix, as the
//!   `mkstemp` version in C++ makes them. The name is not the C++ one.
//! - A failed write to a download file is reported as `ERR_FAILED`. C++ maps the
//!   system error instead.
//! - The `DataPipeAllocationSize` values in [`loading_params`] are the same as
//!   C++, but `MAX_BYTES_TO_SNIFF` is copied from `net/base/mime_sniffer.h`,
//!   which no crate here has.
//! - The tests' network side is [`simple_url_loader::scripted_server`], a
//!   scripted `URLLoaderFactory`, not the C++ `EmbeddedTestServer` and not a
//!   network service. Only the messages the C++ server produces are scripted.
//! - No `unsafe` code, and no outside dependencies beyond the path crates.

pub mod initiator_lock_compatibility;
pub mod loading_params;
pub mod service_main;
pub mod simple_url_loader;
pub mod simple_watcher;
