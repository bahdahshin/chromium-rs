// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/regional_capabilities/access/country_access_reason.h`: the
//! reasons for reading the country, and the key that records one.

/// `regional_capabilities::CountryAccessReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CountryAccessReason {
    SearchEngineChoiceServiceReprompting,
    SearchEngineChoiceServiceCacheChoiceScreenData,
    TemplateUrlServiceDatabaseMetadataCaching,
    ProfileInternalsDisplayInDebugUi,
    SearchEngineChoiceNotifyChoiceMadeDebug,
    RegionalCapabilitiesInternalsDisplayInDebugUi,
}

/// `regional_capabilities::CountryAccessKey`. The C++ constructor is private
/// and only its friends create keys. Rust has no friends, so the key is built
/// as a struct literal by code that holds the reason.
#[derive(Debug, PartialEq, Eq)]
pub struct CountryAccessKey {
    pub reason: CountryAccessReason,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_keeps_reason() {
        let key = CountryAccessKey {
            reason: CountryAccessReason::ProfileInternalsDisplayInDebugUi,
        };
        assert_eq!(
            key.reason,
            CountryAccessReason::ProfileInternalsDisplayInDebugUi
        );
    }
}
