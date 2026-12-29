// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/kcer/ssl_private_key_kcer.{h,cc}`.
//!
//! The C++ class signs TLS handshakes with a key that Kcer holds. The C++
//! `LogError` writes the Kcer error and the NSS error (`PR_GetError`). NSS is
//! not in the tree, so the NSS error state is the trait [`NssErrorState`],
//! which the caller supplies.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use chromeos_ash_s13::kcer::{
    CertRef, DataToSign, Error as KcerError, Kcer, KeyType, PrivateKeyHandle, Signature,
    SigningScheme, Token,
};
use net_base_s2::net_error_list::{
    ERR_CONTEXT_SHUT_DOWN, ERR_SSL_CLIENT_AUTH_SIGNATURE_FAILED, ERR_UNEXPECTED, OK,
};
use net_url_request_s3::ssl_private_key::{
    default_algorithm_preferences, SSLPrivateKey, SignCallback, EVP_PKEY_EC, EVP_PKEY_RSA,
};

/// The NSS error state that `LogError` reads: `PR_GetError()` and
/// `PR_ErrorToName()`. The caller supplies it, because no crate of this tree
/// has NSS.
pub trait NssErrorState {
    /// `PR_GetError()`: the error code of the calling thread.
    fn pr_get_error(&self) -> i32;

    /// `PR_ErrorToName(code)`: the name of the code, or `None` for a code that
    /// has no name.
    fn pr_error_to_name(&self, code: i32) -> Option<String>;
}

/// `LogError`: logs `message` with the Kcer error and the NSS error. A missing
/// NSS name is logged as the empty string.
fn log_error(message: &str, kcer_error: KcerError, nss: &dyn NssErrorState) {
    let err = nss.pr_get_error();
    let err_name = nss.pr_error_to_name(err).unwrap_or_default();
    chromeos_ash_s1::pa_log!(
        Error,
        "{}, kcer_error: {}, nss_error: {} ({})",
        message,
        kcer_error as i32,
        err,
        err_name
    );
}

/// `KcerKeyTypeToEvp`: the `EVP_PKEY_*` constant of a Kcer key type.
fn kcer_key_type_to_evp(key_type: KeyType) -> i32 {
    match key_type {
        KeyType::Rsa => EVP_PKEY_RSA,
        KeyType::Ecc => EVP_PKEY_EC,
    }
}

/// The `SSL_SIGN_*` value of a signing scheme. These are the TLS values of
/// `SigningScheme`.
fn signing_scheme_to_ssl(scheme: SigningScheme) -> u16 {
    scheme as u16
}

/// `static_cast<SigningScheme>(algorithm)`. Returns `None` for a value that is
/// not a `SigningScheme`. The C++ passes such a value to Kcer, which rejects
/// it, so [`SSLPrivateKeyKcer::sign`] answers with the same error that a failed
/// signature gets.
fn signing_scheme_from_ssl(algorithm: u16) -> Option<SigningScheme> {
    [
        SigningScheme::RsaPkcs1Sha1,
        SigningScheme::RsaPkcs1Sha256,
        SigningScheme::RsaPkcs1Sha384,
        SigningScheme::RsaPkcs1Sha512,
        SigningScheme::EcdsaSecp256r1Sha256,
        SigningScheme::EcdsaSecp384r1Sha384,
        SigningScheme::EcdsaSecp521r1Sha512,
        SigningScheme::RsaPssRsaeSha256,
        SigningScheme::RsaPssRsaeSha384,
        SigningScheme::RsaPssRsaeSha512,
    ]
    .into_iter()
    .find(|&scheme| signing_scheme_to_ssl(scheme) == algorithm)
}

/// `kcer::SSLPrivateKeyKcer`: an `SSLPrivateKey` whose signing is done by
/// Kcer.
pub struct SSLPrivateKeyKcer<P: 'static> {
    /// `kcer_`: the Kcer that works with `cert_`. The C++ `WeakPtr` is `Weak`.
    kcer: Weak<RefCell<dyn Kcer<KeyPermissions = P>>>,
    /// `cert_`: the certificate of the key. It is `None` when the C++ pointer is
    /// null.
    cert: Option<CertRef>,
    /// `algorithm_preferences_`: the supported algorithms, sorted by preference.
    algorithm_preferences: Vec<u16>,
    /// The token that the C++ `WeakPtr` of `this` stands for. The callbacks of
    /// Kcer hold a `Weak` to it, so they do nothing after this object is dropped.
    alive: Rc<()>,
    /// The NSS error state that `LogError` reads.
    nss: Rc<dyn NssErrorState>,
}

impl<P: 'static> SSLPrivateKeyKcer<P> {
    /// `SSLPrivateKeyKcer(kcer, cert, key_type, supported_schemes)`, with the
    /// NSS error state that the log lines read.
    pub fn new(
        kcer: Weak<RefCell<dyn Kcer<KeyPermissions = P>>>,
        cert: Option<CertRef>,
        key_type: KeyType,
        supported_schemes: &BTreeSet<SigningScheme>,
        nss: Rc<dyn NssErrorState>,
    ) -> Self {
        // For the first step always assume that everything is supported (i.e.
        // PSS), that will be filtered based on the actual supported schemes.
        let mut algorithm_preferences = default_algorithm_preferences(
            kcer_key_type_to_evp(key_type),
            /*supports_pss=*/ true,
        );
        algorithm_preferences.retain(|&pref| {
            signing_scheme_from_ssl(pref).is_some_and(|scheme| supported_schemes.contains(&scheme))
        });
        SSLPrivateKeyKcer {
            kcer,
            cert,
            algorithm_preferences,
            alive: Rc::new(()),
            nss,
        }
    }

    /// `OnSigned`: passes the result to the callback. A Kcer error becomes
    /// `ERR_SSL_CLIENT_AUTH_SIGNATURE_FAILED`.
    fn on_signed(
        callback: SignCallback,
        result: Result<Signature, KcerError>,
        nss: &dyn NssErrorState,
    ) {
        match result {
            Err(kcer_error) => {
                log_error("Sign failed", kcer_error, nss);
                callback(ERR_SSL_CLIENT_AUTH_SIGNATURE_FAILED, &[]);
            }
            Ok(signature) => callback(OK, signature.value()),
        }
    }
}

impl<P: 'static> SSLPrivateKey for SSLPrivateKeyKcer<P> {
    /// `GetProviderName`. Returns the empty string when there is no
    /// certificate.
    fn get_provider_name(&self) -> String {
        match self.cert.as_ref().map(|cert| cert.get_token()) {
            Some(Token::User) => "chaps:UserToken".to_string(),
            Some(Token::Device) => "chaps:DeviceToken".to_string(),
            None => String::new(),
        }
    }

    /// `GetAlgorithmPreferences`.
    fn get_algorithm_preferences(&self) -> Vec<u16> {
        self.algorithm_preferences.clone()
    }

    /// `Sign`: signs `input` with Kcer. The callback gets `ERR_CONTEXT_SHUT_DOWN`
    /// when Kcer is gone, and `ERR_UNEXPECTED` when there is no certificate.
    fn sign(&self, algorithm: u16, input: &[u8], callback: SignCallback) {
        let Some(kcer) = self.kcer.upgrade() else {
            callback(ERR_CONTEXT_SHUT_DOWN, &[]);
            return;
        };
        let Some(cert) = self.cert.as_ref() else {
            callback(ERR_UNEXPECTED, &[]);
            return;
        };
        let Some(scheme) = signing_scheme_from_ssl(algorithm) else {
            // The C++ passes the value to Kcer, which fails the signature, and
            // the callback gets the same error. This port answers that error
            // without calling Kcer, and writes no log line.
            callback(ERR_SSL_CLIENT_AUTH_SIGNATURE_FAILED, &[]);
            return;
        };

        let alive: Weak<()> = Rc::downgrade(&self.alive);
        let nss = Rc::clone(&self.nss);
        let handle = PrivateKeyHandle::from_cert(cert);
        let data = DataToSign(input.to_vec());
        kcer.borrow_mut().sign(
            handle,
            scheme,
            data,
            Box::new(move |result: Result<Signature, KcerError>| {
                // The C++ callback is bound to a WeakPtr of this object. It
                // does nothing once the object is gone.
                if alive.upgrade().is_some() {
                    Self::on_signed(callback, result, nss.as_ref());
                }
            }),
        );
    }
}

#[cfg(test)]
mod tests;
