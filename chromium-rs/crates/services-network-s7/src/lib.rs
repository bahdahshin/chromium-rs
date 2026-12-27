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
//! This crate has not been accepted, because 53 of the 93 C++ tests of the
//! simple URL loader, among them those of file uploads and timeouts, are not
//! ported.
//!
//! ## Not ported
//!
//! - `base::Location` (`created_from`). It is only used for tracing.
//! - `WeakPtr` (`GetWeakPtr`). Callers do not hold a loader through a shared
//!   pointer, so none is handed out.
//! - Off-sequence file I/O. `SaveToFileBodyHandler` runs its file work on the
//!   loader's queue, not on a file sequence. `GetTaskPriority` and the
//!   priority argument are therefore not needed.
//! - `OnReadyToStart`. A Rust `URLLoaderFactory` is an `Rc`, so the factory
//!   clone that starts the request in C++ is not needed.
//! - `SetTimeoutTickClockForTest`. The timeout runs on the clock of the
//!   `TaskQueue` given to `create`.
//! - `FileWriter::Destroy`. The writer is dropped on the loader's queue, not
//!   posted to a file sequence.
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
//! `simple_url_loader::matrix_tests` ports 40 of the 93 tests of
//! `simple_url_loader_unittest.cc`. Each runs for every parameter set that the
//! C++ `INSTANTIATE_TEST_SUITE_P` gives it: the five download types, the three
//! read-and-discard settings, and, for `SimpleURLLoaderTest`, whether the
//! request is adopted (`adopt`). The `NoAdoptInProgressLoadTest` tests run
//! without adoption. The `TEST_F` fixtures run once, for a file download.
//! The network side is `simple_url_loader::scripted_server`, a
//! `URLLoaderFactory` that answers each URL with the messages the C++
//! `EmbeddedTestServer` makes for that URL. A reply can be a redirect, a
//! sequence of messages, or a closed pipe.
//!
//! Ported: `BasicRequest`, `GzipBody`, `Redirect`, `RedirectFile`,
//! `RedirectData`, `OnRedirectCallback`, `OnRedirectCallbackTwoRedirects`,
//! `DeleteInOnRedirectCallback`, `OnRedirectCallbackReturnsExistingToBeRemovedHeaders`,
//! `OnRedirectCallbackReturnsNonExistingToBeRemovedHeaders`,
//! `GetFinalURLAfterRedirect`, `OnResponseStartedCallback`,
//! `HttpErrorStatusCodeResponse`, `HttpErrorStatusCodeResponseAllowed`,
//! `EmptyResponseBody`, `BigResponseBody`, `ResponseBodyWithSize*` (four),
//! `BigResponseBodyWithSize*` (four), `NetErrorBeforeHeaders`,
//! `NetErrorBeforeHeadersWithPartialResults`, `NetErrorAfterHeaders`,
//! `NetErrorAfterHeadersWithPartialResults`, `TruncatedBody`,
//! `TruncatedBodyWithPartialResults`, `DestroyServiceBeforeResponseStarts`,
//! `GetFinalURL`, `DestroyLoaderInOnComplete`, `DisconnectedURLLoader`,
//! `RetryOn5xx`, `RetryOnNameNotResolved`, `NoRetryOn4xx`, and the file tests
//! `OverwriteFile`, `FileCreateError` and `DownloadToSymlinkFails`.
//!
//! `GzipBody` reports an encoded length of 20 bytes, which the script sets. It
//! is not the length of a gzip stream of the body. The loader does not decode
//! bodies, so the check only needs the encoded length to be smaller.
//!
//! `OnRedirectCallback` and the other redirect tests check the response code of
//! the redirect head, which the scripted server gives as raw status line bytes.
//!
//! The tests of `initiator_lock_compatibility_unittest.cc` are ported in
//! `initiator_lock_compatibility::tests`. `loading_params` has no C++ unit test.
//! The 12 tests in `simple_url_loader::tests` are the loader's own tests with
//! an adopted pipe; they are not ports of `simple_url_loader_unittest.cc`.
//!
//! ## Tests not ported
//!
//! 53 tests of `simple_url_loader_unittest.cc` are not ported yet. None of them
//! is excluded for a reason that is true under rule 13: each is still to be
//! ported, and the crate is not complete while they are open. The groups, with
//! what each needs:
//!
//! - Uploads (14): `UploadShortString`, `UploadLongString`, `UploadEmptyString`,
//!   `UploadShortStringWithRetry`, `UploadLongStringWithRetry`, `UploadFile`,
//!   `UploadFileRange`, `UploadFileWithPut`, `UploadFileWithRetry`,
//!   `UploadNonexistentFile`, `UploadFileCanceledBeforeLoaderStarted`,
//!   `UploadFileCanceledWithRetry`, `UploadLongStringStartReadTwice`,
//!   `UploadLongStringReadPartOfUploadBodyBeforeRestartBodyRead`. The scripted
//!   server does not read the upload body yet, and the file uploads need
//!   `FileUploadEventCallbacks`.
//! - Redirect with an upload (2): `UploadShortStringWithRedirect`,
//!   `UploadLongStringWithRedirect`. They need the upload body of the first
//!   request again after a 307 redirect.
//! - Event sequences (14): `ResponseCompleteBeforeReceivedResponse`,
//!   `ResponseCompleteAfterReceivedResponse`, `CloseClientPipeBeforeBodyStarts`,
//!   `CloseClientPipeOrder`, `ErrorAndCloseClientPipeBeforeBodyStarts`,
//!   `SuccessAndCloseClientPipeBeforeBodyComplete`,
//!   `SuccessAndCloseClientPipeAfterBodyComplete`, `DoubleReceivedResponse`,
//!   `RedirectAfterReceivedResponse`, `DoubleBodyBufferReceived`,
//!   `UnexpectedMessageAfterBodyStarts`, `UnexpectedMessageAfterBodyStarts2`,
//!   `UnexpectedMessageAfterBodyComplete`, `MoreDataThanExpected`. The scripted
//!   replies can send these messages in order, but a client pipe closed by the
//!   test is not modelled yet.
//! - Progress callbacks (6): `DownloadProgressCallbackIncremental`,
//!   `OnDownloadProgressCallback`, `DeleteInDownloadProgressCallback`,
//!   `DeleteInDownloadProgressCallback2`, `OnUploadProgressCallback`,
//!   `DeleteInOnUploadProgressCallback`. The first needs a body sent in several
//!   parts.
//! - Retries (3): `RetryOnNetworkChange`, `RetryWithUnboundFactory`,
//!   `RetryAfterRedirect`.
//! - Stream consumer (4): `OnDataReceivedCompletesAsync`,
//!   `OnDataReceivedDestruction`, `OnRetryCompletesAsync`, `OnRetryDestruction`.
//! - Timeouts on a mock clock (7): `TimeoutTriggered`, `StreamResumeAfterTimeout`,
//!   `TimeoutNotTriggered`, `TimeNotSetAndTimeAdvanced`,
//!   `TimeoutAfterRedirectTriggered`, `TimeoutAfterRetryNotTriggered`,
//!   `TimeoutAfterRetryTriggered`. They advance the mock clock of the queue.
//! - Other (3): `DeleteInOnResponseStartedCallback`,
//!   `DeleteLoaderDuringRequestDestroysFile` (a body pipe that the server keeps
//!   open never completes, and the test harness' watcher re-arms it at once, so
//!   the queue never becomes idle), and `CrossOriginRedirectStripsAuthorizationHeader`
//!   (it uses another fixture, `SimpleURLLoaderAuthorizationRedirectTest`).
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
//! - When a download to a file is destroyed, its consumer is told from a posted
//!   task, after the partial file is deleted, as C++ does. The task does nothing
//!   if the loader has been dropped by then.
//! - `OnReceiveRedirect` follows the redirect by default, as C++ does. The
//!   `net::RedirectInfo` is read from the mojom `URLRequestRedirectInfo`'s
//!   native value. A message without it fails the request with `ERR_UNEXPECTED`.
//!   `set_redirect_callback` takes the C++ callback with the redirect info.
//!   `set_on_redirect_callback` keeps the older signature, without the info.
//! - A response with headers whose status line cannot be read has response
//!   code -1, as C++ `HttpResponseHeaders::response_code()` gives. The response
//!   code of the head comes from the caller's environment. Without headers, the
//!   code is 200, as in C++.
//! - Errors of a download file follow C++. Creating the file maps the errno with
//!   `base::File::OSErrorToFileError` and `net::FileErrorToNetError`, and a
//!   temporary file with `net::MapSystemError`. The Linux errno values of the
//!   generic numbering are used, as x86-64 and AArch64 have them. The other
//!   architectures are not checked. A failed write maps the errno too. An errno
//!   of 0 becomes `ERR_FAILED`, where C++ would report success.
//! - `FLAG_NO_FOLLOW` is `O_NOFOLLOW` in the open itself, with the value of the
//!   target architecture, so no link can be followed between a check and the
//!   open. There is no separate metadata check: the atomic open makes it
//!   unnecessary. A symbolic link gives `ERR_FAILED`, as in C++.
//! - Temporary download files have a random name and mode 0600 on Unix, as the
//!   `mkstemp` version in C++ makes them. The name is not the C++ one.
//! - A partly downloaded file is deleted when its writer is dropped, as the C++
//!   destructor of `SaveToFileBodyHandler` does. A finished file is kept.
//! - The `DataPipeAllocationSize` values in [`loading_params`] are the same as
//!   C++, but `MAX_BYTES_TO_SNIFF` is copied from `net/base/mime_sniffer.h`,
//!   which no crate here has.
//! - The tests' network side is [`simple_url_loader::scripted_server`], a
//!   scripted `URLLoaderFactory`, not the C++ `EmbeddedTestServer` and not a
//!   network service. Only the messages the C++ server produces are scripted.
//!   A redirect to a URL that is not http or https fails with
//!   `ERR_UNKNOWN_URL_SCHEME`, as the URLRequest does.
//! - No `unsafe` code, and no outside dependencies beyond the path crates.

pub mod initiator_lock_compatibility;
pub mod loading_params;
pub mod service_main;
pub mod simple_url_loader;
pub mod simple_watcher;
