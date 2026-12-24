// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Request type strings and linking, from `v2_handshake.cc`.

use chromium_base::feature::FeatureList;

use crate::constants::{
    CredentialRequestType, FidoRequestType, RequestType, DIGITAL_CREDENTIALS_HYBRID_LINKING,
};

/// `RequestTypeToString`: "mc", "ga", "dcp" or "dci".
pub fn request_type_to_string(request_type: RequestType) -> &'static str {
    match request_type {
        RequestType::Fido(FidoRequestType::MakeCredential) => "mc",
        RequestType::Fido(FidoRequestType::GetAssertion) => "ga",
        RequestType::Credential(CredentialRequestType::Presentation) => "dcp",
        RequestType::Credential(CredentialRequestType::Issuance) => "dci",
    }
}

/// `RequestTypeFromString`. Any unknown value is `GetAssertion`.
pub fn request_type_from_string(s: &str) -> RequestType {
    match s {
        "mc" => RequestType::Fido(FidoRequestType::MakeCredential),
        "dcp" => RequestType::Credential(CredentialRequestType::Presentation),
        "dci" => RequestType::Credential(CredentialRequestType::Issuance),
        _ => RequestType::Fido(FidoRequestType::GetAssertion),
    }
}

/// `ShouldOfferLinking`. WebAuthn never offers linking. Credential requests
/// offer it when the feature is on.
pub fn should_offer_linking(request_type: RequestType, features: &FeatureList) -> bool {
    match request_type {
        RequestType::Fido(_) => false,
        RequestType::Credential(_) => features.is_enabled(&DIGITAL_CREDENTIALS_HYBRID_LINKING),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_type_to_string_round_trips() {
        for t in [
            RequestType::Fido(FidoRequestType::MakeCredential),
            RequestType::Fido(FidoRequestType::GetAssertion),
        ] {
            assert_eq!(t, request_type_from_string(request_type_to_string(t)));
        }
        let presentation = RequestType::Credential(CredentialRequestType::Presentation);
        assert_eq!(
            presentation,
            request_type_from_string(request_type_to_string(presentation))
        );
        let get = RequestType::Fido(FidoRequestType::GetAssertion);
        assert_eq!(get, request_type_from_string("nonsense"));
        assert_eq!(get, request_type_from_string(""));
    }

    #[test]
    fn should_offer_linking_follows_the_feature() {
        let presentation = RequestType::Credential(CredentialRequestType::Presentation);
        let mut features = FeatureList::default();
        features.set_enabled(&DIGITAL_CREDENTIALS_HYBRID_LINKING, true);
        assert!(should_offer_linking(presentation, &features));

        let mut features = FeatureList::default();
        features.set_enabled(&DIGITAL_CREDENTIALS_HYBRID_LINKING, false);
        assert!(!should_offer_linking(presentation, &features));

        let features = FeatureList::default();
        assert!(!should_offer_linking(presentation, &features));
        for t in [
            RequestType::Fido(FidoRequestType::GetAssertion),
            RequestType::Fido(FidoRequestType::MakeCredential),
        ] {
            assert!(!should_offer_linking(t, &features));
        }
    }
}
