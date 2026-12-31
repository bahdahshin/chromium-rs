// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of `net/ssl/ssl_config_service_defaults.h` and
//! `net/ssl/ssl_config_service_defaults.cc`: an SSL config service that always
//! returns the default settings.

use net_base_s4::ech_mode::EchMode;
use net_cert_s1::ssl_config_service::{ObserverList, SSLConfigService, SSLContextConfig};
use net_cert_s3::ech_mode_getter::EchModeGetter;

/// `net::SSLConfigServiceDefaults`: always returns the default `SSLConfig`
/// settings. It is mainly useful for unit tests.
pub struct SSLConfigServiceDefaults {
    /// Default value of the settings.
    default_config: SSLContextConfig,
    ech_mode_getter: Option<Box<dyn EchModeGetter>>,
    observers: ObserverList,
}

impl SSLConfigServiceDefaults {
    /// `SSLConfigServiceDefaults::SSLConfigServiceDefaults`. If `ech_mode_getter`
    /// is given, it is used to query the ECH policy. Otherwise `get_ech_mode`
    /// returns `EchMode::Opportunistic`.
    pub fn new(ech_mode_getter: Option<Box<dyn EchModeGetter>>) -> Self {
        Self {
            default_config: SSLContextConfig::default(),
            ech_mode_getter,
            observers: ObserverList::new(),
        }
    }
}

impl SSLConfigService for SSLConfigServiceDefaults {
    fn observers(&self) -> &ObserverList {
        &self.observers
    }

    /// `SSLConfigServiceDefaults::GetSSLContextConfig`: the default settings.
    fn get_ssl_context_config(&self) -> SSLContextConfig {
        self.default_config.clone()
    }

    /// `SSLConfigServiceDefaults::GetEchMode`: the policy of the
    /// `EchModeGetter`, or `Opportunistic` if there is none.
    fn get_ech_mode(&self, hostname: &str) -> EchMode {
        match &self.ech_mode_getter {
            Some(getter) => getter.get_ech_mode(hostname),
            None => EchMode::Opportunistic,
        }
    }

    /// `SSLConfigServiceDefaults::CanShareConnectionWithClientCerts`: always
    /// false.
    fn can_share_connection_with_client_certs(&self, _hostname: &str) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;
    use net_base_s4::ech_mode::EchMode;

    /// The ECH policy of the test: it checks the host name it is asked for,
    /// and counts the calls. The C++ mock expects exactly one call.
    struct FixedEchModeGetter {
        mode: EchMode,
        expected_hostname: &'static str,
        calls: Rc<Cell<u32>>,
    }

    impl EchModeGetter for FixedEchModeGetter {
        fn get_ech_mode(&self, hostname: &str) -> EchMode {
            assert_eq!(self.expected_hostname, hostname);
            self.calls.set(self.calls.get() + 1);
            self.mode
        }
    }

    #[test]
    fn get_ech_mode_passes_hostname() {
        // Test fallback logic without delegate.
        let service_without_delegate = SSLConfigServiceDefaults::new(None);
        assert_eq!(
            EchMode::Opportunistic,
            service_without_delegate.get_ech_mode("example.com")
        );

        // Test forwarding to delegate.
        let calls = Rc::new(Cell::new(0));
        let service_with_delegate =
            SSLConfigServiceDefaults::new(Some(Box::new(FixedEchModeGetter {
                mode: EchMode::Strict,
                expected_hostname: "example.com",
                calls: Rc::clone(&calls),
            })));
        assert_eq!(
            EchMode::Strict,
            service_with_delegate.get_ech_mode("example.com")
        );
        assert_eq!(1, calls.get());
    }
}
