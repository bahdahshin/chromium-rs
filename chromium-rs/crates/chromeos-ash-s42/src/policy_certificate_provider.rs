// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/network/policy_certificate_provider.h`.
//!
//! The header has only pure virtual methods, so it is a trait. The certificate
//! type (`net::X509Certificate`) and the ONC scope
//! (`chromeos::onc::CertificateScope`) are type parameters, because no crate
//! of the tree provides them as a trait of the form used here.

use std::collections::BTreeSet;
use std::rc::Rc;

/// `base::ScopedObservationTraits<ash::PolicyCertificateProvider, ash::PolicyCertificateProvider::Observer>`.
///
/// The C++ scoped observation is not in the crates, so the two functions of the
/// specialisation are here, and they call the trait methods.
pub struct ScopedObservationTraits;

impl ScopedObservationTraits {
    /// `AddObserver(source, observer)`: calls `AddPolicyProvidedCertsObserver`.
    pub fn add_observer<Certificate, Scope, P>(
        source: &mut P,
        observer: &Rc<dyn PolicyCertificateProviderObserver>,
    ) where
        P: PolicyCertificateProvider<Certificate, Scope> + ?Sized,
    {
        source.add_policy_provided_certs_observer(observer);
    }

    /// `RemoveObserver(source, observer)`: calls `RemovePolicyProvidedCertsObserver`.
    pub fn remove_observer<Certificate, Scope, P>(
        source: &mut P,
        observer: &Rc<dyn PolicyCertificateProviderObserver>,
    ) where
        P: PolicyCertificateProvider<Certificate, Scope> + ?Sized,
    {
        source.remove_policy_provided_certs_observer(observer);
    }
}

/// Observer of the policy-provided certificates.
pub trait PolicyCertificateProviderObserver {
    /// Called every time the list of policy-set server and authority
    /// certificates changes.
    fn on_policy_provided_certs_changed(&self);

    /// Called when the provider is being destroyed. Observers should unregister
    /// themselves. The default does nothing.
    fn on_policy_certificate_provider_destroying(&self) {}
}

/// Provides the server and authority certificates set by policy.
pub trait PolicyCertificateProvider<Certificate, Scope> {
    /// Adds an observer. The observer is kept as a weak reference.
    fn add_policy_provided_certs_observer(
        &mut self,
        observer: &Rc<dyn PolicyCertificateProviderObserver>,
    );

    /// Removes an observer.
    fn remove_policy_provided_certs_observer(
        &mut self,
        observer: &Rc<dyn PolicyCertificateProviderObserver>,
    );

    /// Returns all server and authority certificates parsed from ONC,
    /// independent of their trust bits.
    fn get_all_server_and_authority_certificates(&self, scope: &Scope) -> Vec<Certificate>;

    /// Returns all authority certificates parsed from ONC, independent of their
    /// trust bits.
    fn get_all_authority_certificates(&self, scope: &Scope) -> Vec<Certificate>;

    /// Returns the server and authority certificates that were parsed from ONC
    /// and were granted web trust.
    fn get_web_trusted_certificates(&self, scope: &Scope) -> Vec<Certificate>;

    /// Returns the server and authority certificates that were parsed from ONC
    /// and did not request or were not granted web trust.
    fn get_certificates_without_web_trust(&self, scope: &Scope) -> Vec<Certificate>;

    /// Lists extension IDs for which policy-provided certificates have been
    /// specified.
    fn get_extension_ids_with_policy_certificates(&self) -> &BTreeSet<String>;
}
