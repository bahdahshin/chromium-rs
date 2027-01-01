// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `chromeos/components` and `remoting`.
//!
//! ## State
//!
//! This crate has not been accepted, because two constructors of the messaging
//! client are not ported, and most of its files have not been compared with
//! the C++.
//!
//! ## Files covered
//!
//! - `chromeos/components/certificate_provider/certificate_info.h` and `.cc`,
//!   in [`certificate_info`]. Fully ported.
//! - `chromeos/components/certificate_provider/thread_safe_certificate_map.h`
//!   and `.cc`, in [`thread_safe_certificate_map`]. Fully ported.
//! - `chromeos/components/onc/onc_parsed_certificates.h` and `.cc`, in
//!   [`onc_parsed_certificates`]. Fully ported, with the PEM decoding and the
//!   X.509 parsing behind the traits [`onc_parsed_certificates::X509CertificateFactory`]
//!   and `chromeos_components_s1::onc_utils::CertificateCodec`.
//! - `chromeos/components/quick_answers/utils/language_detector.h` and `.cc`,
//!   in [`language_detector`]. Fully ported.
//! - `remoting/host/chromeos/host_event_reporter_impl.h` and `.cc`, in
//!   [`host_event_reporter_impl`]. Fully ported. The CRD event messages it
//!   uses are in [`crd_record`].
//! - `chromeos/components/cdm_factory_daemon/cdm_storage_adapter.h` and `.cc`,
//!   in [`cdm_storage_adapter`]. Fully ported. The browser interfaces it
//!   adapts (`media::mojom::CdmStorage`, `media::mojom::CdmFile` and
//!   `media::mojom::FrameInterfaceFactory`), and the daemon's own
//!   `cdm::mojom::CdmStorage`, are traits in that module, since no crate
//!   generates them. The mojo receiver and the associated remotes belong to the
//!   caller.
//! - `remoting/signaling/ftl_messaging_client.h` and `.cc`, in
//!   [`ftl_messaging_client`]. Ported, except the constructor that takes a
//!   `ProtobufHttpClient`. The three requests of the client go through the
//!   trait [`ftl_messaging_client::FtlProtobufTransport`].
//!
//! ## Not ported
//!
//! - `FtlMessagingClient::FtlMessagingClient` (the public constructor of
//!   `ftl_messaging_client.cc`, which takes the token getter and the URL loader
//!   factory). It must start the receive stream through `ProtobufHttpClient`,
//!   and `ProtobufHttpStreamRequest` cannot be started through it yet.
//!   `remoting-base-s7` needs to make `url_loader` and `invalidator` of
//!   `ProtobufHttpRequestBase` public, make `get_url_loader_status` public, and
//!   add `download_as_stream` to `ProtobufUrlLoader`. Then
//!   `ProtobufHttpStreamRequest` can implement `ProtobufHttpRequestOps`, and a
//!   transport of `ProtobufHttpClient` can implement
//!   [`ftl_messaging_client::FtlProtobufTransport`].
//!
//! ## Tests not ported
//!
//! - In `onc_parsed_certificates_unittest.cc`, the subject and issuer common
//!   names are not checked: `AuthorityCerts` (`Test Root CA` and `127.0.0.1`),
//!   `AuthorityCertsScope` (`Test Root CA`), `UnknownTrustBitsIgnored`
//!   (issuer `Test Root CA`) and `ServerCertAndError` (issuer `lmao`). No crate
//!   parses X.509 names, and the factory here keeps the DER bytes only. The
//!   other assertions of these tests are ported.
//!
//! ## Differences from the C++
//!
//! - `CertificateInfo::certificate` is an `Option`, which is `None` where the
//!   C++ `scoped_refptr` is null. A `CertificateInfo` without a certificate
//!   is skipped by `ThreadSafeCertificateMap::update_certificates_for_extension`.
//! - `CertificateInfo` equality compares the DER bytes of the certificates,
//!   not their SHA-256 fingerprints. The two agree, since no two different
//!   encodings have the same SHA-256 hash in practice.
//! - `ThreadSafeCertificateMap::new` takes the `Primitives` that compute the
//!   SHA-256 fingerprints. The C++ constructor takes nothing. The fingerprints
//!   and the Subject Public Key Infos are ordered as the C++ `flat_map` orders
//!   them, so `get_certificates` returns the same order.
//! - `ServerOrAuthorityCertificate` holds its certificate without an `Option`,
//!   since parsing only keeps certificates that were created.
//! - In `OncParsedCertificates::new`, a list entry that is not a dictionary, or
//!   that has no GUID or no Type, is a parse error. The C++ DCHECKs these and
//!   then dereferences them. A trust bit that is not a string does not set
//!   "Web".
//! - `LanguageDetector` is used through `Rc`, and its replies hold a `Weak`
//!   reference to it, as the C++ `WeakPtr` does. The text classifier is
//!   shared through `Rc`, not held as a raw pointer.
//! - `LanguageTag` keeps the text of the tag. Validation of the tag is the
//!   job of [`language_detector::LanguageTagParser`], which is ICU.
//! - `HostEventReporterImpl` takes the monitor's observer through `Rc` and
//!   registers itself as a weak observer, so the C++ remove-on-destruction is
//!   the monitor dropping a dead `Weak`. The `session_id_` member of the C++
//!   class is only ever cleared, so it is not kept.
//! - The timestamp of `HostEventReporterImpl` is the wall clock from
//!   `std::time::SystemTime`.
//! - The unit tests of this crate build their certificates from DER bytes in
//!   the test code. The PEM files `client_1.pem` and `client_2.pem` are not in
//!   the source tree, so the tests do not load them.
//! - `FtlMessagingClient::new` takes the transport, the registration manager,
//!   the build information and the task queue. The C++ constructor takes the
//!   token getter and the URL loader factory instead. The build information
//!   replaces the `FtlServicesContext` lookup, as in `FtlRegistrationManager`.
//! - `FtlMessagingClient` keeps the registration manager as an
//!   `Rc<RefCell<dyn RegistrationManager>>`, and the signaling tracker as an
//!   optional shared pointer.
//! - `LOG`, `VLOG` and `DFATAL` calls are not ported. A send to an address
//!   without FTL information does nothing and drops its callback.
//! - A message whose sender registration ID is not UTF-8 is dropped, since
//!   `SignalingAddress` holds text. The C++ keeps the bytes.
//! - The stream opener holds a `Weak` pointer to the client. If the client is
//!   gone, the stream does not start and its callbacks are dropped.
//! - The unit tests of `ftl_messaging_client` use a fake transport that records
//!   the requests and lets a test complete them. The C++ tests run the real
//!   `ProtobufHttpClient` with a test responder. The logic of the client is the
//!   same.
//! - `CdmStorageAdapter::new` takes a `&dyn FrameInterfaceFactory`, so the
//!   `CHECK` on a null pointer is not needed. `read` and `write` panic if a file
//!   is already open, as their `CHECK` does.
//! - A success status from `open` without a file is reported as a failure. The
//!   C++ would bind a null remote.
//! - A callback that is dropped before it runs gets the failure values, as
//!   `mojo::WrapCallbackWithDefaultInvokeIfNotRun` does. The test
//!   `read_after_adapter_is_dropped_reports_failure` checks this.

pub mod cdm_storage_adapter;
pub mod certificate_info;
pub mod crd_record;
pub mod ftl_messaging_client;
pub mod host_event_reporter_impl;
pub mod language_detector;
pub mod onc_parsed_certificates;
pub mod thread_safe_certificate_map;
