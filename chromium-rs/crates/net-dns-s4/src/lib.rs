// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Parts of Chromium's `net/dns`, `net/cert` and `net/http` code, ported to
//! safe Rust.
//!
//! ## State
//!
//! This crate has not been accepted, because the implementation of the mDNS
//! client and 36 of its 37 C++ tests are not ported, and six files were not
//! compared with the C++.
//!
//! ## C++ files covered
//!
//! - `net/dns/dns_query.h` and `net/dns/dns_query.cc`: [`dns_query`], a DNS
//!   query message in the wire format. The whole file is ported, with its tests.
//! - `net/dns/httpssvc_metrics.h` and `net/dns/httpssvc_metrics.cc`:
//!   [`httpssvc_metrics`]. The whole file is ported, with its tests.
//! - `net/dns/mdns_client.h` and `net/dns/mdns_client.cc`: [`mdns_client`], the
//!   interfaces of the mDNS client, the interface list and the socket binding.
//!   The two default constructors are not ported, so the file does not count
//!   (see below).
//! - `net/cert/x509_util_nss.h` and `net/cert/x509_util_nss.cc`:
//!   [`x509_util_nss`], the NSS certificate helpers. The whole file is ported,
//!   with an NSS trait, a trait for the `X509Certificate` constructors that
//!   net-ssl-s1 does not have, and a trait for `ImportUserCert`.
//! - `net/http/http_auth_controller.h` and `net/http/http_auth_controller.cc`:
//!   [`http_auth_controller`], the state of the HTTP authentication of one
//!   proxy or origin. The whole class is ported.
//!
//! ## Not ported
//!
//! - `net/dns/mdns_client_impl.{h,cc}`: `MDnsSocketFactoryImpl`,
//!   `MDnsConnection`, `MDnsClientImpl`, `MDnsListenerImpl` and
//!   `MDnsTransactionImpl`. They are not ported. The INDEX lists the files for
//!   this crate, but this crate has none of them. net-dns-14 has the same files
//!   partly. Porting them here needs two types that do not fit together:
//!   net-dns-14's `RecordParsed` reads records through its own
//!   `DnsRecordParser` trait, which reads one record at a time and does not
//!   read names inside rdata, and its A, PTR and NSEC rdata are test fakes.
//!   net-dns-s3 has a `DnsRecordParser` and the real A, PTR and NSEC rdata, but
//!   they use a different `RecordRdata` trait and a different record type, so
//!   they do not fit `RecordParsed` either. `net/dns/mdns_cache.{h,cc}` is in
//!   no crate, and the cache is part of the same port.
//! - `MDnsSocketFactory::CreateDefault` and `MDnsClient::CreateDefault` in
//!   `net/dns/mdns_client.cc`. They return `MDnsSocketFactoryImpl` and
//!   `MDnsClientImpl`, which are not ported (see above). So
//!   `net/dns/mdns_client.cc` is not complete, and the file does not count.
//!
//! ## Tests not ported
//!
//! - `net/dns/mdns_client_unittest.cc`, 37 tests. None of them is ported. 36
//!   of them drive `MDnsClientImpl` and `MDnsConnection` from
//!   `net/dns/mdns_client_impl.{h,cc}`, which are not ported (see above). They
//!   also use `MockMDnsSocketFactory` and `MockMDnsDatagramServerSocket` from
//!   `net/dns/mock_mdns_socket_factory.{h,cc}`, which no crate has. The 37th,
//!   `MDnsSocketTest.MAYBE_CreateSocket`, calls `CreateAndBindMDnsSocket` with
//!   `NetLog::Get()` and the real `UDPServerSocket` from
//!   `net/socket/udp_server_socket.cc`, which is in no crate. [`mdns_client`]
//!   tests the socket binding with a fake socket in
//!   `create_and_bind_sets_up_the_ipv4_socket`. That is not one of the 37 tests.
//! - `net/cert/x509_util_nss_unittest.cc`, 23 tests. Nine are ported with the
//!   same inputs and expected values: `DupCERTCertificateList`,
//!   `DupCERTCertificateList_EmptyList`, `CreateX509CertificateFromCERTCertificate_NoChain`,
//!   `CreateX509CertificateFromCERTCertificate_EmptyChain`,
//!   `CreateX509CertificateFromCERTCertificate_WithChain`,
//!   `CreateX509CertificateListFromCERTCertificates`,
//!   `CreateX509CertificateListFromCERTCertificates_EmptyList`, `GetDEREncoded`
//!   and `CalculateFingerprint256`. They use the fake NSS and the fake
//!   `X509Certificate` factory of [`x509_util_nss`]. The others are not ported:
//!   - `IsSameCertificate`: it compares NSS certificates with real
//!     `X509Certificate` objects from `X509Certificate::CreateFromBytes`. The
//!     class `X509Certificate` is declared in `net/cert/x509_certificate.h`,
//!     which is partly in net-ssl-s1, and its `.cc` file,
//!     `net/cert/x509_certificate.cc`, is in no slice. The functions are
//!     ported, and their own tests are in `x509_util_nss::tests`.
//!   - `CreateCERTCertificateFromBytes`, `CreateCERTCertificateFromBytesGarbage`,
//!     `DupCERTCertificate`, `GetValidityTimes` and `GetValidityTimesOptionalArgs`
//!     check what the NSS library parses: subject names, validity times and
//!     whether garbage is rejected. The fake NSS does not parse DER. The
//!     `DupCERTCertificate` test also checks the subject name after a release.
//!   - `CreateCERTCertificateFromX509Certificate`,
//!     `CreateCERTCertificateListFromX509Certificate`,
//!     `CreateCERTCertificateListFromX509CertificateErrors`,
//!     `CreateCERTCertificateListFromBytes`, `GetDefaultNickname`,
//!     `GetCERTNameDisplayName_CN`, `GetCERTNameDisplayName_O` and
//!     `ParseClientSubjectAltNames` read PEM files such as `ok_cert.pem` and
//!     `multi-root-chain1.pem` from `net/data`. That directory is not in the
//!     source tree.
//! - `net/http/http_auth_controller_unittest.cc`, 8 tests. Four are ported with
//!   the same inputs and expected values: `PermanentErrors`, `Logging`,
//!   `NoExplicitCredentialsAllowed` and `MatchesSchemeHostPort`, in
//!   [`http_auth_controller`]. The other four load `ok_cert.pem` or
//!   `wildcard.pem` from `net/data`, which is not in the source tree:
//!   `ConnectionBasedHandlerReusedWhenCertificateUnchanged`,
//!   `ConnectionBasedHandlerDroppedOnCertificateChange`,
//!   `ConnectionBasedHandlerDroppedOnCertificateChangeBeforeGenerate` and
//!   `NonConnectionBasedHandlerKeptOnCertificateChangeBeforeGenerate`.
//!
//! All 23 tests of `dns_query_unittest.cc` and all 6 tests of
//! `httpssvc_metrics_unittest.cc` are ported with the same inputs and expected
//! values.
//!
//! ## Differences from the C++
//!
//! - `DnsQuery` owns its buffer. C++ shares a ref-counted `IOBufferWithSize`
//!   with its caller. Copies are independent, as in C++. The accessors return
//!   `Option`, which is `None` for a buffer that is shorter than a query. `id`, `qname`, `qtype`, `question` and `clone_with_new_id` do this.
//!   `set_flags` returns `false` when there is no header.
//! - `DnsQuery::parse` treats a `valid_bytes` count past the end of the buffer as
//!   the whole buffer. C++ `first()` checks that count.
//! - `DnsQuery::new` takes the `FeatureList` as an argument. C++ reads the
//!   global feature list. It uses `features::USE_STRUCTURED_DNS_ERRORS` from
//!   net-base-s3.
//! - The OPT record of a query is cloned from the caller's record. C++ builds it
//!   again from the raw bytes. The result is the same, because the caller's
//!   record was parsed already.
//! - `DnsQuery::set_flags` stores the value in native byte order, as C++ does
//!   without a conversion. Its only caller sets `0`.
//! - `HttpssvcMetrics` records to a `chromium_base::metrics::Histograms` that
//!   the caller passes in, not to UMA. Times are recorded in milliseconds, but
//!   the medium-times bucketing and clamping of UMA are not applied. The exact
//!   linear ratio is recorded as is, without the overflow bucket.
//! - Errors and destructors: C++ `CHECK`s become `Option` results, or
//!   `debug_assert!`s where the C++ is a `DCHECK`. `HttpssvcMetrics` records its
//!   samples in `Drop`.
//! - `MDnsClient::create_listener` takes the delegate as
//!   `Rc<RefCell<dyn MDnsListenerDelegate>>`. C++ takes a raw pointer that the
//!   caller keeps alive. Callbacks must not borrow the delegate again while the
//!   client calls them.
//! - `get_mdns_interfaces_to_bind` takes the `NetworkInterfaceSource` trait of
//!   net-base-s5, which stands for `GetNetworkList`.
//! - `create_and_bind_mdns_socket` takes a closure that creates the socket. The
//!   UDP server socket is not in any crate. `DatagramServerSocket` is a trait
//!   here, with the four calls that the mDNS code makes.
//! - `bind` returns `ERR_ADDRESS_INVALID` when an address family is neither
//!   IPv4 nor IPv6. The C++ endpoint is then invalid, and `Listen` fails. The
//!   exact error code C++ returns in that case is not checked.
//! - `get_mdns_group_end_point` and `get_mdns_receive_end_point` are re-exported
//!   from net-cert-s2. They return `Option`, not an invalid endpoint.
//! - The NSS functions of `x509_util_nss` take an `NssLibrary` trait object. The
//!   certificate handle, `ScopedCERTCertificate`, is `Rc<dyn NssCertificate>`.
//!   `CERTName` is the plain struct `CertName`. Nicknames and names are byte
//!   vectors, because C++ strings may hold any bytes.
//! - `CalculateFingerprint256` takes a `Primitives` argument for SHA-256.
//! - `IsSameCertificate` has five overloads here, with distinct names. Pointer
//!   identity is checked with `std::ptr::addr_eq`, as C++ compares pointers.
//! - `CertType` is the type of net-cert-s4.
//! - `CreateCERTCertificateListFromX509Certificate` takes a `bool` here,
//!   `fail_on_invalid_intermediate`, instead of the C++ enum
//!   `InvalidIntermediateBehavior`. `GetValidityTimes` returns the pair of
//!   times, and `GetRFC822SubjectAltNames` and `GetUPNSubjectAltNames` return
//!   the names. C++ writes them to out-parameters.
//! - The `X509Certificate` calls that net-ssl-s1 does not have are the trait
//!   `X509Certificates`: `CreateFromBufferUnsafeOptions`,
//!   `CreateCertificateListFromBytes` and `GetPEMEncodedFromDER`. The overloads
//!   of `CreateX509CertificateFromCERTCertificate` take the chain as
//!   `Option<&dyn NssCertificate>` elements, so a null intermediate is
//!   reported as in C++, and they have distinct names.
//! - `ImportUserCert` calls the trait `MozillaSecurityManager`. Its preferred
//!   slot is an `Option<&dyn NssSlot>` that is only borrowed.
//! - `GetDEREncoded` and `GetPEMEncoded` take a certificate, not a null
//!   pointer, so the null case of C++ (`!cert`) is not represented. The
//!   empty-DER case is checked.
//! - The `DnsRcode` sample of [`httpssvc_metrics`] is recorded only when an
//!   HTTPS result has been saved.
//! - [`http_auth_controller`]: the controller is generic over the URL functions
//!   and borrows its factory, host resolver and NetLog for `'a`. It is owned by
//!   its caller, not reference-counted. The `HttpAuthCache` is passed to each
//!   call that reads or changes the cache, since the session owns the cache by
//!   value. The histograms are a `Histograms` that the caller passes in.
//! - [`http_auth_controller`]: the handler's asynchronous completion stores its
//!   result. The owner then calls `complete_generate_auth_token` with the cache,
//!   and that runs the caller's callback. C++ runs the callback from the
//!   handler's completion, which the cache cannot be reached from in Rust.
//! - [`http_auth_controller`]: `OnGenerateAuthTokenDone`, `TakeAuthInfo` and the
//!   other methods take their arguments as Rust values. `TakeAuthInfo` swaps
//!   with the caller's option, as C++ does. The C++ thread checks have no
//!   counterpart.
//! - [`http_auth_controller`]: an `Identity` whose scheme is unknown, or a
//!   challenge text that is not UTF-8, is handled as follows. A missing scheme
//!   makes the histogram and the stale-challenge update do nothing. The challenge
//!   text in `AuthChallengeInfo` is read with replacement characters.
//! - [`http_auth_controller`]: C++ handlers always have a scheme, so a handler
//!   whose `auth_scheme()` is `None` is a case of this port only. The challenge
//!   info is still filled, with an empty `scheme` string. The cache lookup is
//!   skipped, since the cache is keyed by scheme, and the default credentials
//!   step still runs. The handler loop does not choose such a handler, because
//!   it could not be disabled and the loop would choose it again.
//!
//! [`dns_query`]: crate::dns_query
//! [`http_auth_controller`]: crate::http_auth_controller
//! [`httpssvc_metrics`]: crate::httpssvc_metrics
//! [`mdns_client`]: crate::mdns_client
//! [`x509_util_nss`]: crate::x509_util_nss

pub mod dns_query;
pub mod http_auth_controller;
pub mod httpssvc_metrics;
pub mod mdns_client;
pub mod x509_util_nss;
