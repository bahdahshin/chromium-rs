// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/ctap_authenticator_selection_request.h` and `.cc`: the
//! authenticatorSelection request, which has no parameters.

use components_cbor_s1::values::Value;
use device_fido_s1::fido_constants::CtapRequestCommand;

use crate::ctap2_device_operation::AsCtapRequestValuePair;

/// `CtapAuthenticatorSelectionRequest`: the request has no fields.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CtapAuthenticatorSelectionRequest;

/// `AsCTAPRequestValuePair(const CtapAuthenticatorSelectionRequest&)`: the
/// command, with no CBOR payload.
pub fn as_ctap_request_value_pair(
    _request: &CtapAuthenticatorSelectionRequest,
) -> (CtapRequestCommand, Option<Value>) {
    (CtapRequestCommand::AuthenticatorSelection, None)
}

impl AsCtapRequestValuePair for CtapAuthenticatorSelectionRequest {
    fn as_ctap_request_value_pair(&self) -> (CtapRequestCommand, Option<Value>) {
        as_ctap_request_value_pair(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_request_has_no_payload() {
        let (command, payload) = as_ctap_request_value_pair(&CtapAuthenticatorSelectionRequest);
        assert_eq!(command, CtapRequestCommand::AuthenticatorSelection);
        assert_eq!(payload, None);
    }
}
