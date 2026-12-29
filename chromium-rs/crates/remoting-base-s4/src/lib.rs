// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the `remoting/base` and `remoting/signaling/content_description`
//! files of the slice `remoting-base-s4`:
//!
//! - `compound_buffer.{h,cc}` is [`compound_buffer`].
//! - `protobuf_http_client.{h,cc}` and `internal_headers.h` are
//!   [`protobuf_http_client`] and [`internal_headers`].
//! - `service_urls.{h,cc}` is [`service_urls`], and `fqdn.{h,cc}` is [`fqdn`].
//! - `corp_session_authz_service_client.{h,cc}` and
//!   `corp_session_authz_service_client_factory.{h,cc}` are
//!   [`corp_session_authz_service_client`] and
//!   [`corp_session_authz_service_client_factory`].
//! - `signaling/content_description.{h,cc}` is [`content_description`].
//!
//! Every C++ function of these files has a Rust counterpart, listed in
//! `PORTED.tsv`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The implementation of the client certificate observer,
//!   `url_loader_network_service_observer`, whose file is in no slice. The client
//!   takes it as the trait `protobuf_http_client::ClientCertObserver`: it makes one
//!   observer with the factory set by `set_create_client_cert_observer`, binds one
//!   pipe per request with `provide_certificate`, and attaches the other end. With
//!   no factory set, such a request gets no observer, so a client certificate
//!   request is not answered.
//! - The platform client certificate store. The default store callback is
//!   `None`, and an embedder sets one with
//!   [`protobuf_http_client::set_create_client_cert_store_callback`].
//! - The internal (`REMOTING_INTERNAL`) builds. [`internal_headers`] has the
//!   non-internal values only: the API key is "UNKNOWN API KEY", and the paths and
//!   verbs are empty. The request and response messages of those functions are an
//!   empty `DoNothing` message, which encodes to the same bytes as the empty
//!   protos of the stubs.
//! - The Corp endpoint is internal-only and is empty here (see
//!   [`service_urls::ServiceUrls`]).
//! - The `LOG(WARNING)` lines of `service_urls.cc`.
//!
//! ## Tests not ported
//!
//! - Stream tests (`StreamRequest*`, `StartStreamRequestAndDecodeMessages`,
//!   `InvalidStreamData_Ignored`, `SendHttpStatusOnly_*`,
//!   `SendStreamStatusAndHttpStatus_*`, `StreamReadyTimeout`): they run the
//!   class `ProtobufHttpStreamRequest`, whose implementation file
//!   `protobuf_http_stream_request.cc` is in no slice.
//! - Client certificate tests (`ProvideCertificateWithGlobalCallback`,
//!   `ProvideCertificateWithoutTaskRunner_DestroysStoreSynchronously`,
//!   `ProvideCertificateWithSameSequenceTaskRunner_DestroysStoreSynchronously`,
//!   `ProtobufHttpClientClientCertStoreTest.ProvideCertificateWithDedicatedTaskRunner`):
//!   they run the class `UrlLoaderNetworkServiceObserver`, whose implementation
//!   file `url_loader_network_service_observer.cc` is in no slice. Each one sends
//!   a certificate request to the observer's `OnCertificateRequested`, and checks
//!   the stores that the observer creates and destroys. This port has only the
//!   trait `protobuf_http_client::ClientCertObserver`, and a fake observer would
//!   only repeat the expected values, so they are not ported. The last test also
//!   needs a task runner on another thread, which this port does not have. The
//!   request side that these tests start, the pipe to the observer, is ported and
//!   tested by `provide_certificate_makes_one_observer_per_client_with_store_callback`.
//!
//! The test messages `EchoRequest` and `EchoResponse` of
//! `protobuf_http_client_test_messages.proto` are not in `chromium-proto`. The
//! tests use one message with a string in field 1 instead
//! (`protobuf_http_client::tests::Echo`). Both protos have that field, so the
//! wire format of the tests is the same.
//!
//! Of the unary tests of `protobuf_http_client_unittest.cc`, all 14 are ported,
//! and three of the four retry tests. The fakes for the token getter and the
//! network are in `protobuf_http_client::tests`.
//!
//! The factory unit test `CreatesClientUsingProvidedTokenGetterForRemoteAccess`
//! is ported. Its check of the request path is compiled only for the internal
//! build, so this port checks the other part: the request is sent, with the
//! token. `DropsRequestsAfterTokenGetterDestroyed` is ported too.
//!
//! ## Differences from the C++
//!
//! - No `base::SequenceBound` and no `WeakPtr`. The sequence of a client is a
//!   [`chromium_base::task::TaskQueue`], passed to [`ProtobufHttpClient::new`]
//!   and to the Corp client. The factory gives its queue to each client, as the
//!   C++ clients share the current sequence. The owner runs the queue.
//! - A token callback does not run inside the getter's `call_with_token`. It is
//!   posted to the queue, so a response callback that uses the getter (or the
//!   client) does not find it borrowed. The request therefore starts on the next
//!   run of the queue, not inside the call.
//! - The callbacks hold a `Weak` pointer to the client state. Cancelling replaces
//!   the pointer token, as `InvalidateWeakPtrs` does.
//! - The token getter is held as a `Weak<RefCell<dyn OAuthTokenGetter>>`, so the
//!   client does not keep it alive. A request that needs a token and finds the
//!   getter gone fails with `INTERNAL`.
//! - The global client certificate store configuration is thread-local, not a
//!   process global.
//! - The client certificate observer is always made on the client's queue. The
//!   task runner of the store configuration is read but not used, since this
//!   port runs on one thread and never needs another sequence.
//! - `fqdn` reads `/proc/sys/kernel/hostname` in place of `gethostname`.
//! - The response code is read from the status line of the response headers.
//! - `ServiceUrls` takes the command line as an argument. The Corp client builds
//!   it from the arguments of the process ([`service_urls::for_current_process`]).
//!   The first call creates the one instance, so the command line of that call
//!   is used. Its endpoints are chosen by `cfg(debug_assertions)` in place of
//!   `is_debug` and the build flags.
//! - The Corp client's callback conversion (`ConvertCallback`) is done inline in
//!   the closures of each method, not in a separate function.
//! - A `CompoundBuffer` piece that is not inside its `IOBuffer` is copied into a
//!   new buffer, since safe Rust cannot keep the span. `append` and `prepend`
//!   panic if the size is past the buffer (`span::first` in C++).

pub mod compound_buffer;
pub mod content_description;
pub mod corp_session_authz_service_client;
pub mod corp_session_authz_service_client_factory;
pub mod fqdn;
pub mod internal_headers;
pub mod protobuf_http_client;
pub mod service_urls;
