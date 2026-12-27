// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Parts of Chromium's `net/dns`, `net/cert` and `net/http` code, ported to
//! safe Rust.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `net/dns/dns_query.h` and `net/dns/dns_query.cc`: [`dns_query`], a DNS
//!   query message in the wire format. The whole file is ported, with its tests.
//! - `net/dns/httpssvc_metrics.h` and `net/dns/httpssvc_metrics.cc`:
//!   [`httpssvc_metrics`]. The whole file is ported, with its tests.
//! - `net/dns/mdns_client.h` and `net/dns/mdns_client.cc`: [`mdns_client`], the
//!   interfaces of the mDNS client, the interface list, the socket binding and
//!   the two default constructors, [`mdns_client::create_default_socket_factory`]
//!   and [`mdns_client::create_default_client`]. The defaults take the network
//!   interfaces and the UDP socket constructor from the caller, because no crate
//!   has them (see "Differences" below).
//! - `net/dns/mdns_client_impl.h` and `net/dns/mdns_client_impl.cc`:
//!   [`mdns_client_impl`], the mDNS client with its socket factory, connection,
//!   listeners and transactions. All classes are ported, and the cache is
//!   [`mdns_cache`]. The record conversion from net-dns-s3 to `RecordParsed` is in
//!   [`record_conversion`].
//! - `net/dns/mdns_cache.{h,cc}`: [`mdns_cache`], the cache of mDNS records.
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
//! - `NetLog` and the platform UDP socket. The C++ `CreateDefault` functions
//!   and `CreateAndBindMDnsSocket` create the platform's `UDPServerSocket`, and
//!   the mDNS code logs to `NetLog`. Neither is in any crate, so the caller gives
//!   the socket constructor, and nothing is logged.
//!
//! ## Tests not ported
//!
//! - `net/dns/mdns_client_unittest.cc`, 37 tests, all ported with the same
//!   packets and expected values: 36 in [`mdns_client_impl`], and
//!   `MDnsSocketTest.CreateSocket` (`MAYBE_CreateSocket`, enabled on Linux) in
//!   [`mdns_client`], with a fake socket in place of a real UDP socket and
//!   `NetLog`. `MDnsTest.RefreshQueryMaxTTL` reads the absolute due time of the
//!   earlier refresh that a listener scheduled, through a test-only record in
//!   [`mdns_client_impl`], because the chromium-base `TaskQueue` has no
//!   accessor for the due time of the next pending task.
//! - `net/cert/x509_util_nss_unittest.cc`, 23 tests. Thirteen are ported with the
//!   same inputs and expected values: `DupCERTCertificateList`,
//!   `DupCERTCertificateList_EmptyList`, `IsSameCertificate`,
//!   `DupCERTCertificate`, `CreateX509CertificateFromCERTCertificate_NoChain`,
//!   `CreateX509CertificateFromCERTCertificate_EmptyChain`,
//!   `CreateX509CertificateFromCERTCertificate_WithChain`,
//!   `CreateX509CertificateListFromCERTCertificates`,
//!   `CreateX509CertificateListFromCERTCertificates_EmptyList`, `GetDEREncoded`,
//!   `CalculateFingerprint256`, and, with other certificates,
//!   `CreateCERTCertificateListFromX509Certificate` and
//!   `CreateCERTCertificateListFromX509CertificateErrors`. They use the fake NSS and the fake
//!   `X509Certificate` factory of [`x509_util_nss`]. The fake factory keeps the
//!   DER bytes and does not parse them. `DupCERTCertificate` and
//!   `DupCERTCertificateList` check the object identity and the DER bytes, not
//!   the subject name, which the fake NSS does not parse. `IsSameCertificate`
//!   uses the factory's certificate in place of `X509Certificate::CreateFromBytes`.
//!   The others are not ported:
//!   - `CreateCERTCertificateFromBytes`, `CreateCERTCertificateFromBytesGarbage`,
//!     `GetValidityTimes` and `GetValidityTimesOptionalArgs` check what the NSS
//!     library parses from DER: subject names, validity times and whether garbage
//!     is rejected. The fake NSS does not parse DER.
//!   - `CreateCERTCertificateFromX509Certificate`,
//!     `CreateCERTCertificateListFromBytes`, `GetDefaultNickname`,
//!     `GetCERTNameDisplayName_CN`, `GetCERTNameDisplayName_O` and
//!     `ParseClientSubjectAltNames` check the names that the NSS library parses
//!     from certificate files.
//! - `net/http/http_auth_controller_unittest.cc`: all 8 tests are ported with the
//!   same inputs and expected values. `Logging` uses its own `NetLog` instead of
//!   the global one. The tests of a changed server certificate have the bytes of
//!   `ok_cert.pem` and `wildcard.pem` in `http_auth_controller/tests/certs.rs`.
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
//! - [`mdns_client_impl`]: the objects share state through `Rc` and `Weak`
//!   instead of raw pointers and `WeakPtr`. Callbacks run with no `RefCell` borrow
//!   held, so a listener or transaction callback can start or drop another one.
//!   The client's core is an `Rc<RefCell<Core>>` that a listener reaches through
//!   a `Weak`.
//! - [`mdns_client_impl`]: the cleanup timer is a `OneShotTimer` trait, and the
//!   clock is a `Clock` trait object. C++ `base::OneShotTimer` and
//!   `base::Clock` are used the same way. The default timer posts on a
//!   `TaskQueue`, which is also the default clock.
//! - [`mdns_client_impl`]: when a cache cleanup removes records, each record is
//!   still cached while the listeners are told about it, and it is removed after
//!   that, as in C++. The listeners of a packet are a snapshot: a listener that
//!   is added while the core tells the others about a packet is not told about
//!   that packet.
//! - [`mdns_client_impl`]: a transaction's owner is not borrowed by its callback.
//!   C++ `WeakPtr` checks are a flag that the owner clears when it is dropped.
//! - `MDnsTest.TransactionReentrantDeleteFromCache`: the test calls the start
//!   of the transaction's state, not `MDnsTransaction::start`, because the trait
//!   method borrows the owner for the whole call. The owner is dropped from its
//!   own cache callback during the start, and the start returns without a query,
//!   as in C++.
//! - `MDnsTest.TransactionReentrantDelete`: the owner drops the transaction in
//!   the callback that runs from a timer, outside `Start`. This matches C++.
//! - `MDnsTest.RefreshQueryMaxTTL`: the test-only record holds the absolute due
//!   time of the earlier of the two refreshes that a listener schedules together,
//!   `now + min(delay1, delay2)`. That is the time the next pending task runs.
//! - [`mdns_client_impl`]: `DatagramServerSocket` has `recv_from`, `send_to` and
//!   `get_local_address`. C++ `RecvFrom` takes an `IOBuffer` and a callback.
//!   Here a pending read returns `ERR_IO_PENDING` and the callback is a boxed
//!   `FnOnce`.
//! - `get_mdns_interfaces_to_bind` takes the `NetworkInterfaceSource` trait of
//!   net-base-s5, which stands for `GetNetworkList`.
//! - `create_and_bind_mdns_socket` takes a closure that creates the socket. The
//!   UDP server socket is not in any crate. `DatagramServerSocket` is a trait
//!   here, with the four calls that the mDNS code makes.
//! - `bind` returns `ERR_ADDRESS_INVALID` when an address family is neither
//!   IPv4 nor IPv6. The C++ endpoint is then invalid, and `Listen` fails. The
//!   exact error code C++ returns in that case is not checked.
//! - [`mdns_client_impl`]: `SocketHandler::start` returns `ERR_ADDRESS_INVALID`
//!   when the socket's family is neither IPv4 nor IPv6. C++ only checks this
//!   with a `DCHECK`. In a release build it sets an empty multicast endpoint and
//!   starts the read loop anyway.
//! - [`mdns_client_impl`]: `send_now` does nothing when no multicast address is
//!   set, which is the state before `start`. C++ sends to its empty endpoint in
//!   that state.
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
//! - [`http_auth_controller`]: `maybe_generate_auth_token` takes its callback as
//!   an `Option`. With `None`, nothing runs when the handler finishes, and the
//!   result is still returned or stored.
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
pub mod mdns_cache;
pub mod mdns_client;
pub mod mdns_client_impl;
pub mod record_conversion;
pub mod x509_util_nss;
