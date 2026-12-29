// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/trusted_vault/trusted_vault_service.{h,cc}`.

use components_feature_engagement_s1::keyed_service::KeyedService;
use components_trusted_vault_s1::trusted_vault_client::TrustedVaultClient;
use components_trusted_vault_s1::trusted_vault_server_constants::SecurityDomainId;

/// Owns the clients of the security domains. The client of the passkeys
/// domain may be absent, on the platforms where that domain is not managed
/// here.
pub struct TrustedVaultService<A> {
    chrome_sync_security_domain_client: Box<dyn TrustedVaultClient<AccountInfo = A>>,
    /// `None` on the platforms or configurations where the passkeys domain is
    /// not managed by the service.
    passkeys_security_domain_client: Option<Box<dyn TrustedVaultClient<AccountInfo = A>>>,
}

impl<A> TrustedVaultService<A> {
    /// `chrome_sync_security_domain_client` is required. The passkeys client
    /// may be `None`.
    ///
    /// The clients are taken as they are: there is no default for either.
    pub fn new(
        chrome_sync_security_domain_client: Box<dyn TrustedVaultClient<AccountInfo = A>>,
        passkeys_security_domain_client: Option<Box<dyn TrustedVaultClient<AccountInfo = A>>>,
    ) -> Self {
        Self {
            chrome_sync_security_domain_client,
            passkeys_security_domain_client,
        }
    }

    /// Returns the client of `security_domain`, or `None` when the domain has
    /// no client here.
    pub fn get_trusted_vault_client(
        &mut self,
        security_domain: SecurityDomainId,
    ) -> Option<&mut (dyn TrustedVaultClient<AccountInfo = A> + 'static)> {
        match security_domain {
            SecurityDomainId::ChromeSync => Some(self.chrome_sync_security_domain_client.as_mut()),
            SecurityDomainId::Passkeys => self.passkeys_security_domain_client.as_deref_mut(),
        }
    }
}

impl<A> KeyedService for TrustedVaultService<A> {}
