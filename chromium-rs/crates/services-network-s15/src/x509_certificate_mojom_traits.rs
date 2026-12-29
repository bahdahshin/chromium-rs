// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/x509_certificate_mojom_traits.h` and
//! `.cc`: the `StructTraits` of `scoped_refptr<net::X509Certificate>`.
//!
//! The C++ `Read` creates the certificate with
//! `net::X509Certificate::CreateFromDERCertChainUnsafeOptions`. That function is
//! in no crate (`net-ssl-s1` has only the interface), so the creation is the
//! trait [`X509CertificateFactory`], which the caller supplies.
//!
//! A null certificate is `None` at the field of the caller, since the wire
//! struct cannot be null. The C++ `IsNull` and `SetToNull` are that `Option`.

use std::sync::Arc;

use chromium_mojom::services::network::public::mojom::x509_certificate as wire;
use net_cert_s3::x509_util::crypto_buffer_as_span;
use net_ssl_s1::x509_certificate::{UnsafeCreateOptions, X509Certificate};

/// The creation of a certificate from its DER chain, which the C++ class
/// `net::X509Certificate` does.
pub trait X509CertificateFactory {
    /// `CreateFromDERCertChainUnsafeOptions`. `None` where the C++ returns null.
    fn create_from_der_cert_chain_unsafe(
        &self,
        cert_chain: &[&[u8]],
        options: UnsafeCreateOptions,
    ) -> Option<Arc<dyn X509Certificate>>;
}

/// `StructTraits<X509CertificateDataView, scoped_refptr<X509Certificate>>::cert`.
pub fn cert_bytes(cert: &dyn X509Certificate) -> &[u8] {
    crypto_buffer_as_span(cert.cert_buffer().as_ref())
}

/// `StructTraits<...>::intermediates`: the DER bytes of each intermediate.
pub fn intermediates_bytes(cert: &dyn X509Certificate) -> Vec<&[u8]> {
    cert.intermediate_buffers()
        .iter()
        .map(|buffer| crypto_buffer_as_span(buffer.as_ref()))
        .collect()
}

/// `StructTraits<X509CertificateDataView, scoped_refptr<X509Certificate>>` as a
/// wire struct: the certificate and its intermediates.
pub fn x509_certificate_to_mojom(cert: &dyn X509Certificate) -> wire::X509Certificate {
    wire::X509Certificate {
        cert: cert_bytes(cert).to_vec(),
        intermediates: intermediates_bytes(cert)
            .into_iter()
            .map(<[u8]>::to_vec)
            .collect(),
    }
}

/// `StructTraits<X509CertificateDataView, scoped_refptr<X509Certificate>>::Read`.
///
/// The chain is the certificate and then its intermediates, with
/// `printable_string_is_utf8` set, so that a certificate parsed with that option
/// round trips. `None` where the C++ leaves `out` null.
pub fn x509_certificate_from_mojom(
    data: &wire::X509Certificate,
    factory: &dyn X509CertificateFactory,
) -> Option<Arc<dyn X509Certificate>> {
    let mut cert_chain: Vec<&[u8]> = Vec::with_capacity(data.intermediates.len() + 1);
    cert_chain.push(&data.cert);
    cert_chain.extend(data.intermediates.iter().map(Vec::as_slice));

    // Setting the `printable_string_is_utf8` option to be true here is necessary
    // to round-trip any X509Certificate objects that were parsed with this
    // option in the first place.
    // See https://crbug.com/770323 and https://crbug.com/788655.
    let options = UnsafeCreateOptions {
        printable_string_is_utf8: true,
    };
    factory.create_from_der_cert_chain_unsafe(&cert_chain, options)
}
