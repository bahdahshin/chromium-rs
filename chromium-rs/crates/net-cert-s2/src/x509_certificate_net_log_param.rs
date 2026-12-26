// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/x509_certificate_net_log_param.h` and
//! `net/cert/x509_certificate_net_log_param.cc`.
//!
//! `GetPEMEncodedChain` is a method of the C++ `X509Certificate` class, which is
//! in `x509_certificate.cc` and is not ported. The `X509Certificate` trait of
//! `net-ssl-s1` does not have it, so this crate defines it as
//! [`PemEncodedChain`]. The caller implements it.

use chromium_base::value::{List, Value};

/// The PEM encoding of a certificate chain, `X509Certificate::GetPEMEncodedChain`.
pub trait PemEncodedChain {
    /// Returns one PEM string for each certificate in the chain, leaf first.
    fn get_pem_encoded_chain(&self) -> Vec<String>;
}

/// Returns the PEM chain of a certificate as a list of strings, as
/// `NetLogX509CertificateList`.
pub fn net_log_x509_certificate_list(certificate: &dyn PemEncodedChain) -> Value {
    let certs: List = certificate
        .get_pem_encoded_chain()
        .into_iter()
        .map(Value::String)
        .collect();
    Value::List(certs)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Chain(Vec<String>);

    impl PemEncodedChain for Chain {
        fn get_pem_encoded_chain(&self) -> Vec<String> {
            self.0.clone()
        }
    }

    #[test]
    fn list_has_one_string_per_certificate() {
        let chain = Chain(vec!["leaf".to_string(), "root".to_string()]);
        assert_eq!(
            net_log_x509_certificate_list(&chain),
            Value::List(vec![
                Value::String("leaf".to_string()),
                Value::String("root".to_string()),
            ])
        );
    }

    #[test]
    fn empty_chain_gives_empty_list() {
        assert_eq!(
            net_log_x509_certificate_list(&Chain(vec![])),
            Value::List(vec![])
        );
    }
}
