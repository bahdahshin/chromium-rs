// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/ctap2_device_operation.h`: one request and one response
//! of a CTAP2 device.
//!
//! The request type implements [`AsCtapRequestValuePair`], the Rust form of the
//! C++ `AsCTAPRequestValuePair()` overloads that the template calls. The
//! response is parsed by a function that the caller passes in.
//!
//! Logging is left out, so the `FIDO_LOG` calls and the redacter that exists
//! only for them are not here.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use components_cbor_s1::reader::{Config, DecoderError, Reader};
use components_cbor_s1::values::{Value, ValueView};
use components_cbor_s1::writer::{Writer, DEFAULT_MAX_NESTING_DEPTH};
use device_fido_s1::fido_constants::{CtapDeviceResponseCode, CtapRequestCommand};
use device_fido_s6::ctap_get_assertion_request::CtapGetAssertionRequest;
use device_fido_s6::device_response_converter::{
    fix_invalid_utf8, get_response_code, CborPathPredicate,
};
use device_fido_s7::ctap_make_credential_request::CtapMakeCredentialRequest;

use crate::device_operation::{DeviceOperation, DeviceResponseCallback, GenericDeviceOperation};
use crate::fido_device::FidoDevice;

/// `AsCTAPRequestValuePair()`: a request as the CTAP command, and its CBOR
/// map. The command has no payload when the map is `None`.
pub trait AsCtapRequestValuePair {
    /// The command and the CBOR map of the request.
    fn as_ctap_request_value_pair(&self) -> (CtapRequestCommand, Option<Value>);
}

/// Encodes `value` as CBOR, with the default nesting limit. `None` if the value
/// cannot be encoded.
pub fn cbor_bytes(value: &Value) -> Option<Vec<u8>> {
    Writer::write(ValueView::from(value), DEFAULT_MAX_NESTING_DEPTH)
}

/// `Ctap2DeviceOperation::DeviceResponseParser`: converts the generic CBOR
/// structure of a response into the operation's response. `None` is the
/// payload of a response that has none. The parser returns `None` on error.
pub type DeviceResponseParser<Response> = Box<dyn FnOnce(Option<&Value>) -> Option<Response>>;

/// `Ctap2DeviceOperation<Request, Response>`: performs one request and reads one
/// response on a CTAP2 device.
///
/// The operation is held in an `Rc<RefCell<_>>` made by [`Ctap2DeviceOperation::new`],
/// since the device calls back into it with a `Weak` reference, as the C++
/// `WeakPtrFactory` does.
pub struct Ctap2DeviceOperation<Request, Response> {
    base: DeviceOperation<Request, Response>,
    weak_self: Weak<RefCell<Self>>,
    device_response_parser: Option<DeviceResponseParser<Response>>,
    string_fixup_predicate: Option<CborPathPredicate>,
}

impl<Request, Response> Ctap2DeviceOperation<Request, Response>
where
    Request: AsCtapRequestValuePair + 'static,
    Response: 'static,
{
    /// `Ctap2DeviceOperation(device, request, callback, parser, predicate)`.
    /// `string_fixup_predicate` says which strings may be truncated UTF-8, and
    /// `None` if none may.
    pub fn new(
        device: Rc<RefCell<dyn FidoDevice>>,
        request: Request,
        callback: DeviceResponseCallback<Response>,
        device_response_parser: DeviceResponseParser<Response>,
        string_fixup_predicate: Option<CborPathPredicate>,
    ) -> Rc<RefCell<Self>> {
        Rc::new_cyclic(|weak| {
            RefCell::new(Self {
                base: DeviceOperation::new(device, request, callback),
                weak_self: weak.clone(),
                device_response_parser: Some(device_response_parser),
                string_fixup_predicate,
            })
        })
    }

    /// `Start()`: encodes the request, and sends it to the device.
    pub fn start_operation(&mut self) {
        let (command, payload) = self.base.request().as_ctap_request_value_pair();
        let mut request_bytes = match payload {
            Some(value) => cbor_bytes(&value).unwrap_or_default(),
            None => Vec::new(),
        };
        request_bytes.insert(0, command as u8);

        let weak = self.weak_self.clone();
        let token = self.base.device().borrow_mut().device_transact(
            request_bytes,
            Box::new(move |device_response| {
                if let Some(operation) = weak.upgrade() {
                    Self::deliver(&operation, device_response);
                }
            }),
        );
        self.base.set_token(Some(token));
    }

    /// `OnResponseReceived()` and the callback that follows it. The callback
    /// runs after the borrow of the operation has ended, so that it may call
    /// back into the operation.
    fn deliver(operation: &Rc<RefCell<Self>>, device_response: Option<Vec<u8>>) {
        let (code, response) = operation.borrow_mut().handle_response(device_response);
        let callback = operation.borrow_mut().base.take_callback();
        if let Some(callback) = callback {
            callback(code, response);
        }
    }

    /// Reads the response of the device and parses it. The result is passed to
    /// the callback by [`Self::deliver`].
    fn handle_response(
        &mut self,
        device_response: Option<Vec<u8>>,
    ) -> (CtapDeviceResponseCode, Option<Response>) {
        self.base.set_token(None);

        let device_response = match device_response {
            Some(bytes) if !bytes.is_empty() => bytes,
            _ => return (CtapDeviceResponseCode::Ctap2ErrOther, None),
        };

        let mut response_code = get_response_code(&device_response);
        if response_code != CtapDeviceResponseCode::Success {
            return (response_code, None);
        }

        let cbor_bytes = device_response.get(1..).unwrap_or_default();
        let response = if !cbor_bytes.is_empty() {
            let mut error = DecoderError::CborNoError;
            let mut config = Config {
                error_code_out: Some(&mut error),
                allow_invalid_utf8: self.string_fixup_predicate.is_some(),
                ..Config::default()
            };
            let Some(mut cbor) = Reader::read_with_config(cbor_bytes, &mut config) else {
                return (CtapDeviceResponseCode::Ctap2ErrInvalidCbor, None);
            };
            if let Some(predicate) = self.string_fixup_predicate {
                if !fix_invalid_utf8(&mut cbor, predicate) {
                    return (CtapDeviceResponseCode::Ctap2ErrInvalidCbor, None);
                }
            }
            self.parse(Some(&cbor))
        } else {
            self.parse(None)
        };

        if response.is_none() {
            response_code = CtapDeviceResponseCode::Ctap2ErrInvalidCbor;
        }
        (response_code, response)
    }

    /// Runs the parser, which is run once.
    fn parse(&mut self, cbor: Option<&Value>) -> Option<Response> {
        let parser = self.device_response_parser.take()?;
        parser(cbor)
    }
}

impl<Request, Response> GenericDeviceOperation for Ctap2DeviceOperation<Request, Response>
where
    Request: AsCtapRequestValuePair + 'static,
    Response: 'static,
{
    fn start(&mut self) {
        self.start_operation();
    }

    /// `Cancel()`: cancels the request in progress, if there is one. The
    /// callback still runs.
    fn cancel(&mut self) {
        if let Some(token) = self.base.token() {
            self.base.set_token(None);
            self.base.device().borrow_mut().cancel(token);
        }
    }
}

impl AsCtapRequestValuePair for CtapGetAssertionRequest {
    fn as_ctap_request_value_pair(&self) -> (CtapRequestCommand, Option<Value>) {
        device_fido_s6::ctap_get_assertion_request::as_ctap_request_value_pair(self)
    }
}

impl<K> AsCtapRequestValuePair for CtapMakeCredentialRequest<K> {
    fn as_ctap_request_value_pair(&self) -> (CtapRequestCommand, Option<Value>) {
        device_fido_s7::ctap_make_credential_request::as_ctap_request_value_pair(self)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;
    use crate::ctap_authenticator_selection_request::CtapAuthenticatorSelectionRequest;
    use crate::device_operation::GenericDeviceOperation;
    use crate::fido_device::test_support::FakeDevice;

    /// Starts a selection request, answers it with `response`, and returns the
    /// code and the response that the callback got.
    fn run<T: 'static>(
        response: Option<Vec<u8>>,
        parser: DeviceResponseParser<T>,
    ) -> (CtapDeviceResponseCode, Option<T>) {
        let device = FakeDevice::new();
        let results = Rc::new(RefCell::new(None));
        let sink = results.clone();
        let operation = Ctap2DeviceOperation::new(
            device.clone(),
            CtapAuthenticatorSelectionRequest,
            Box::new(move |code, value| *sink.borrow_mut() = Some((code, value))),
            parser,
            None,
        );
        operation.borrow_mut().start();
        let callback = device.borrow_mut().pending.take();
        if let Some(callback) = callback {
            callback(response);
        }
        let result = results.borrow_mut().take();
        result.expect("the callback should run once")
    }

    #[test]
    fn start_sends_the_command_byte_without_payload() {
        let device = FakeDevice::new();
        let operation = Ctap2DeviceOperation::new(
            device.clone(),
            CtapAuthenticatorSelectionRequest,
            Box::new(|_, _: Option<bool>| {}),
            Box::new(|_: Option<&Value>| Some(true)),
            None,
        );
        operation.borrow_mut().start();
        assert_eq!(device.borrow().sent, vec![vec![0x0B]]);
    }

    #[test]
    fn success_without_payload_gives_the_parser_none() {
        let parser: DeviceResponseParser<bool> =
            Box::new(|value: Option<&Value>| Some(value.is_none()));
        assert_eq!(
            run(Some(vec![0x00]), parser),
            (CtapDeviceResponseCode::Success, Some(true))
        );
    }

    #[test]
    fn cbor_payload_is_parsed() {
        let parser: DeviceResponseParser<i64> = Box::new(|value: Option<&Value>| {
            let map = value?.get_map();
            Some(map.get(&Value::Integer(1))?.get_integer())
        });
        // Success, then the map {1: 5}.
        assert_eq!(
            run(Some(vec![0x00, 0xA1, 0x01, 0x05]), parser),
            (CtapDeviceResponseCode::Success, Some(5))
        );
    }

    #[test]
    fn error_code_gives_no_response_and_skips_the_parser() {
        let parser: DeviceResponseParser<bool> = Box::new(|_: Option<&Value>| Some(false));
        assert_eq!(
            run(Some(vec![0x01]), parser),
            (CtapDeviceResponseCode::Ctap1ErrInvalidCommand, None)
        );
    }

    #[test]
    fn missing_response_is_an_other_error() {
        let parser: DeviceResponseParser<bool> = Box::new(|_: Option<&Value>| Some(true));
        assert_eq!(
            run(None, parser),
            (CtapDeviceResponseCode::Ctap2ErrOther, None)
        );
    }

    #[test]
    fn unparsable_cbor_is_invalid_cbor() {
        let parser: DeviceResponseParser<bool> = Box::new(|_: Option<&Value>| Some(true));
        assert_eq!(
            run(Some(vec![0x00, 0xFF]), parser),
            (CtapDeviceResponseCode::Ctap2ErrInvalidCbor, None)
        );
    }

    #[test]
    fn rejected_payload_is_invalid_cbor() {
        let parser: DeviceResponseParser<bool> = Box::new(|_: Option<&Value>| None);
        assert_eq!(
            run(Some(vec![0x00]), parser),
            (CtapDeviceResponseCode::Ctap2ErrInvalidCbor, None)
        );
    }
}
