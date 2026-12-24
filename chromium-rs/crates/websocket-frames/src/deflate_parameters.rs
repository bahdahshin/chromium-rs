// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Parameters of the `permessage-deflate` extension (RFC 7692).
//!
//! Port of `net/websockets/websocket_deflate_parameters.{h,cc}`. The same
//! object is used for both the client request and the server response.

use std::fmt;

use crate::extension::{Parameter, WebSocketExtension};

const EXTENSION_NAME: &str = "permessage-deflate";
const SERVER_NO_CONTEXT_TAKEOVER: &str = "server_no_context_takeover";
const CLIENT_NO_CONTEXT_TAKEOVER: &str = "client_no_context_takeover";
const SERVER_MAX_WINDOW_BITS: &str = "server_max_window_bits";
const CLIENT_MAX_WINDOW_BITS: &str = "client_max_window_bits";

/// Whether the peer keeps its compression context between messages.
///
/// The C++ version takes this from `WebSocketDeflater`. That class is not
/// ported, so the enum is defined here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ContextTakeOverMode {
    DoNotTakeOver,
    #[default]
    TakeOver,
}

/// Returns true if `bits` is a valid `max_window_bits` value (8 to 15).
#[must_use]
pub const fn is_valid_window_bits(bits: u8) -> bool {
    matches!(bits, 8..=15)
}

/// The state of a `*_max_window_bits` parameter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum WindowBits {
    /// The parameter did not appear.
    #[default]
    Unspecified,
    /// The parameter appeared without a value. Only the client may do this.
    NoValue,
    /// The parameter appeared with a valid value.
    Value(u8),
}

impl WindowBits {
    fn is_specified(self) -> bool {
        self != Self::Unspecified
    }

    fn value(self) -> Option<u8> {
        match self {
            Self::Value(bits) => Some(bits),
            _ => None,
        }
    }

    /// The value to assume when the parameter is missing or has no value.
    fn permissive_bits(self) -> u8 {
        self.value().unwrap_or(15)
    }
}

/// Errors from reading or validating permessage-deflate parameters.
///
/// The `Display` text matches the C++ failure messages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeflateParametersError {
    /// The extension name is not `permessage-deflate`.
    ExtensionNameMismatch,
    /// A parameter appeared twice. The field is the parameter name.
    DuplicateParameter(String),
    /// A parameter had a bad value. The field is the parameter name.
    InvalidParameter(String),
    /// The extension has a parameter this implementation does not know.
    UnexpectedParameter,
    /// `client_max_window_bits` appeared without a value in a response.
    ClientMaxWindowBitsWithoutValue,
    /// A setter received a value outside 8 to 15.
    InvalidWindowBits,
}

impl fmt::Display for DeflateParametersError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ExtensionNameMismatch => f.write_str("extension name doesn't match"),
            Self::DuplicateParameter(name) => write!(
                f,
                "Received duplicate permessage-deflate extension parameter {name}"
            ),
            Self::InvalidParameter(name) => write!(f, "Received invalid {name} parameter"),
            Self::UnexpectedParameter => {
                f.write_str("Received an unexpected permessage-deflate extension parameter")
            }
            Self::ClientMaxWindowBitsWithoutValue => {
                f.write_str("client_max_window_bits must have value")
            }
            Self::InvalidWindowBits => f.write_str("max_window_bits must be between 8 and 15"),
        }
    }
}

impl std::error::Error for DeflateParametersError {}

/// Parses a `max_window_bits` value. The value must be decimal digits with
/// no leading zero, and it must be a valid window size.
fn parse_window_bits(value: &str) -> Option<u8> {
    if value.is_empty() || value.starts_with('0') || !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    // Overflowing values fail to parse and are rejected here.
    let bits: u8 = value.parse().ok()?;
    is_valid_window_bits(bits).then_some(bits)
}

/// The parameters of a `permessage-deflate` extension.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WebSocketDeflateParameters {
    server_context_take_over_mode: ContextTakeOverMode,
    client_context_take_over_mode: ContextTakeOverMode,
    server_max_window_bits: WindowBits,
    client_max_window_bits: WindowBits,
}

impl WebSocketDeflateParameters {
    /// Reads the parameters from an extension.
    ///
    /// Unlike the C++ version, this does not leave a partly filled object
    /// behind on failure. It returns the error instead.
    pub fn from_extension(extension: &WebSocketExtension) -> Result<Self, DeflateParametersError> {
        if extension.name() != EXTENSION_NAME {
            return Err(DeflateParametersError::ExtensionNameMismatch);
        }

        let mut params = Self::default();
        for parameter in extension.parameters() {
            let name = parameter.name();
            match name {
                SERVER_NO_CONTEXT_TAKEOVER => {
                    if params.server_context_take_over_mode == ContextTakeOverMode::DoNotTakeOver {
                        return Err(DeflateParametersError::DuplicateParameter(name.to_owned()));
                    }
                    if parameter.has_value() {
                        return Err(DeflateParametersError::InvalidParameter(name.to_owned()));
                    }
                    params.set_server_no_context_takeover();
                }
                CLIENT_NO_CONTEXT_TAKEOVER => {
                    if params.client_context_take_over_mode == ContextTakeOverMode::DoNotTakeOver {
                        return Err(DeflateParametersError::DuplicateParameter(name.to_owned()));
                    }
                    if parameter.has_value() {
                        return Err(DeflateParametersError::InvalidParameter(name.to_owned()));
                    }
                    params.set_client_no_context_takeover();
                }
                SERVER_MAX_WINDOW_BITS => {
                    if params.server_max_window_bits.is_specified() {
                        return Err(DeflateParametersError::DuplicateParameter(name.to_owned()));
                    }
                    let bits = parse_window_bits(parameter.value())
                        .ok_or_else(|| DeflateParametersError::InvalidParameter(name.to_owned()))?;
                    params.server_max_window_bits = WindowBits::Value(bits);
                }
                CLIENT_MAX_WINDOW_BITS => {
                    if params.client_max_window_bits.is_specified() {
                        return Err(DeflateParametersError::DuplicateParameter(name.to_owned()));
                    }
                    params.client_max_window_bits = if parameter.value().is_empty() {
                        WindowBits::NoValue
                    } else {
                        let bits = parse_window_bits(parameter.value()).ok_or_else(|| {
                            DeflateParametersError::InvalidParameter(name.to_owned())
                        })?;
                        WindowBits::Value(bits)
                    };
                }
                _ => return Err(DeflateParametersError::UnexpectedParameter),
            }
        }
        Ok(params)
    }

    /// Builds the extension that carries these parameters.
    #[must_use]
    pub fn as_extension(&self) -> WebSocketExtension {
        let mut extension = WebSocketExtension::new(EXTENSION_NAME);
        if self.server_context_take_over_mode == ContextTakeOverMode::DoNotTakeOver {
            extension.add(Parameter::new(SERVER_NO_CONTEXT_TAKEOVER));
        }
        if self.client_context_take_over_mode == ContextTakeOverMode::DoNotTakeOver {
            extension.add(Parameter::new(CLIENT_NO_CONTEXT_TAKEOVER));
        }
        if let Some(bits) = self.server_max_window_bits.value() {
            if let Some(parameter) = Parameter::with_value(SERVER_MAX_WINDOW_BITS, bits.to_string())
            {
                extension.add(parameter);
            }
        }
        match self.client_max_window_bits {
            WindowBits::Unspecified => {}
            WindowBits::NoValue => extension.add(Parameter::new(CLIENT_MAX_WINDOW_BITS)),
            WindowBits::Value(bits) => {
                if let Some(parameter) =
                    Parameter::with_value(CLIENT_MAX_WINDOW_BITS, bits.to_string())
                {
                    extension.add(parameter);
                }
            }
        }
        extension
    }

    /// Checks the parameters as a client request.
    ///
    /// The C++ version only has DCHECKs here. They hold for any value this
    /// type can hold, so this always returns true.
    #[must_use]
    pub fn is_valid_as_request(&self) -> bool {
        true
    }

    /// Checks the parameters as a server response. A response may not have
    /// `client_max_window_bits` without a value.
    pub fn is_valid_as_response(&self) -> Result<(), DeflateParametersError> {
        if self.client_max_window_bits == WindowBits::NoValue {
            return Err(DeflateParametersError::ClientMaxWindowBitsWithoutValue);
        }
        Ok(())
    }

    /// Returns true if `response` (a server response) is compatible with
    /// `self` (the client request). `self` should be a valid request and
    /// `response` a valid response.
    #[must_use]
    pub fn is_compatible_with(&self, response: &Self) -> bool {
        // If the request asked for no server context takeover, the response
        // must not keep it.
        if self.server_context_take_over_mode == ContextTakeOverMode::DoNotTakeOver
            && response.server_context_take_over_mode == ContextTakeOverMode::TakeOver
        {
            return false;
        }

        // client_no_context_takeover needs no check.

        if self.server_max_window_bits.is_specified() {
            if !response.server_max_window_bits.is_specified() {
                return false;
            }
            if let (Some(request_bits), Some(response_bits)) = (
                self.server_max_window_bits.value(),
                response.server_max_window_bits.value(),
            ) {
                if request_bits < response_bits {
                    return false;
                }
            }
        }

        // The server may add client_max_window_bits only if the client asked.
        if !self.client_max_window_bits.is_specified()
            && response.client_max_window_bits.is_specified()
        {
            return false;
        }

        true
    }

    #[must_use]
    pub fn server_context_take_over_mode(&self) -> ContextTakeOverMode {
        self.server_context_take_over_mode
    }

    #[must_use]
    pub fn client_context_take_over_mode(&self) -> ContextTakeOverMode {
        self.client_context_take_over_mode
    }

    #[must_use]
    pub fn is_server_max_window_bits_specified(&self) -> bool {
        self.server_max_window_bits.is_specified()
    }

    /// The `server_max_window_bits` value, if one was given.
    #[must_use]
    pub fn server_max_window_bits(&self) -> Option<u8> {
        self.server_max_window_bits.value()
    }

    #[must_use]
    pub fn is_client_max_window_bits_specified(&self) -> bool {
        self.client_max_window_bits.is_specified()
    }

    /// The `client_max_window_bits` value, if one was given.
    #[must_use]
    pub fn client_max_window_bits(&self) -> Option<u8> {
        self.client_max_window_bits.value()
    }

    pub fn set_server_no_context_takeover(&mut self) {
        self.server_context_take_over_mode = ContextTakeOverMode::DoNotTakeOver;
    }

    pub fn set_client_no_context_takeover(&mut self) {
        self.client_context_take_over_mode = ContextTakeOverMode::DoNotTakeOver;
    }

    /// Sets `server_max_window_bits` to `bits`. Fails if `bits` is not 8 to 15.
    pub fn set_server_max_window_bits(&mut self, bits: u8) -> Result<(), DeflateParametersError> {
        if !is_valid_window_bits(bits) {
            return Err(DeflateParametersError::InvalidWindowBits);
        }
        self.server_max_window_bits = WindowBits::Value(bits);
        Ok(())
    }

    /// Sets `client_max_window_bits` without a value, as in a client request.
    pub fn set_client_max_window_bits_without_value(&mut self) {
        self.client_max_window_bits = WindowBits::NoValue;
    }

    /// Sets `client_max_window_bits` to `bits`. Fails if `bits` is not 8 to 15.
    pub fn set_client_max_window_bits(&mut self, bits: u8) -> Result<(), DeflateParametersError> {
        if !is_valid_window_bits(bits) {
            return Err(DeflateParametersError::InvalidWindowBits);
        }
        self.client_max_window_bits = WindowBits::Value(bits);
        Ok(())
    }

    /// The server window size to assume: the given value, or 15 if none.
    #[must_use]
    pub fn permissive_server_max_window_bits(&self) -> u8 {
        self.server_max_window_bits.permissive_bits()
    }

    /// The client window size to assume: the given value, or 15 if none.
    #[must_use]
    pub fn permissive_client_max_window_bits(&self) -> u8 {
        self.client_max_window_bits.permissive_bits()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extension_parser::parse_websocket_extensions;

    fn check_extension(params: &WebSocketDeflateParameters, name: &str, value: &str) {
        let extension = params.as_extension();
        assert_eq!(extension.name(), "permessage-deflate");
        assert_eq!(
            extension.parameters().len(),
            1,
            "parameters must have one element"
        );
        assert_eq!(extension.parameters()[0].name(), name);
        assert_eq!(extension.parameters()[0].value(), value);
    }

    #[test]
    fn empty() {
        let r = WebSocketDeflateParameters::default();
        assert_eq!(
            r.server_context_take_over_mode(),
            ContextTakeOverMode::TakeOver
        );
        assert_eq!(
            r.client_context_take_over_mode(),
            ContextTakeOverMode::TakeOver
        );
        assert!(!r.is_server_max_window_bits_specified());
        assert!(!r.is_client_max_window_bits_specified());
        assert!(r.is_valid_as_request());
        assert!(r.is_valid_as_response().is_ok());
        let extension = r.as_extension();
        assert_eq!(extension.name(), "permessage-deflate");
        assert!(extension.parameters().is_empty());
    }

    #[test]
    fn server_context_takeover() {
        let mut r = WebSocketDeflateParameters::default();
        r.set_server_no_context_takeover();
        check_extension(&r, "server_no_context_takeover", "");
        assert!(r.is_valid_as_request());
        assert!(r.is_valid_as_response().is_ok());
    }

    #[test]
    fn client_context_takeover() {
        let mut r = WebSocketDeflateParameters::default();
        r.set_client_no_context_takeover();
        check_extension(&r, "client_no_context_takeover", "");
        assert!(r.is_valid_as_request());
        assert!(r.is_valid_as_response().is_ok());
    }

    #[test]
    fn server_max_window_bits() {
        let mut r = WebSocketDeflateParameters::default();
        r.set_server_max_window_bits(13).unwrap();
        check_extension(&r, "server_max_window_bits", "13");
        assert!(r.is_valid_as_request());
        assert!(r.is_valid_as_response().is_ok());
    }

    #[test]
    fn client_max_window_bits_without_value() {
        let mut r = WebSocketDeflateParameters::default();
        r.set_client_max_window_bits_without_value();
        check_extension(&r, "client_max_window_bits", "");
        assert!(r.is_valid_as_request());
        assert_eq!(
            r.is_valid_as_response().unwrap_err().to_string(),
            "client_max_window_bits must have value"
        );
    }

    #[test]
    fn client_max_window_bits_with_value() {
        let mut r = WebSocketDeflateParameters::default();
        r.set_client_max_window_bits(12).unwrap();
        check_extension(&r, "client_max_window_bits", "12");
        assert!(r.is_valid_as_request());
        assert!(r.is_valid_as_response().is_ok());
    }

    #[test]
    fn setters_reject_invalid_window_bits() {
        let mut r = WebSocketDeflateParameters::default();
        assert!(r.set_server_max_window_bits(7).is_err());
        assert!(r.set_server_max_window_bits(16).is_err());
        assert!(r.set_client_max_window_bits(0).is_err());
        assert!(!r.is_server_max_window_bits_specified());
        assert!(!r.is_client_max_window_bits_specified());
    }

    #[test]
    fn permissive_window_bits_default_to_15() {
        let mut r = WebSocketDeflateParameters::default();
        assert_eq!(r.permissive_server_max_window_bits(), 15);
        assert_eq!(r.permissive_client_max_window_bits(), 15);
        r.set_client_max_window_bits_without_value();
        assert_eq!(r.permissive_client_max_window_bits(), 15);
        r.set_client_max_window_bits(9).unwrap();
        assert_eq!(r.permissive_client_max_window_bits(), 9);
    }

    // (query appended to "permessage-deflate", expected result, failure message)
    fn initialize_cases() -> Vec<(&'static str, bool, &'static str)> {
        vec![
            ("", true, ""),
            ("; server_no_context_takeover", true, ""),
            ("; server_no_context_takeover=0", false, "Received invalid server_no_context_takeover parameter"),
            (
                "; server_no_context_takeover; server_no_context_takeover",
                false,
                "Received duplicate permessage-deflate extension parameter server_no_context_takeover",
            ),
            ("; client_no_context_takeover", true, ""),
            ("; client_no_context_takeover=0", false, "Received invalid client_no_context_takeover parameter"),
            (
                "; client_no_context_takeover; client_no_context_takeover",
                false,
                "Received duplicate permessage-deflate extension parameter client_no_context_takeover",
            ),
            ("; server_max_window_bits=8", true, ""),
            ("; server_max_window_bits=15", true, ""),
            (
                "; server_max_window_bits=15; server_max_window_bits=15",
                false,
                "Received duplicate permessage-deflate extension parameter server_max_window_bits",
            ),
            ("; server_max_window_bits=a", false, "Received invalid server_max_window_bits parameter"),
            ("; server_max_window_bits=09", false, "Received invalid server_max_window_bits parameter"),
            ("; server_max_window_bits=+9", false, "Received invalid server_max_window_bits parameter"),
            ("; server_max_window_bits=9a", false, "Received invalid server_max_window_bits parameter"),
            ("; server_max_window_bits", false, "Received invalid server_max_window_bits parameter"),
            ("; server_max_window_bits=7", false, "Received invalid server_max_window_bits parameter"),
            ("; server_max_window_bits=16", false, "Received invalid server_max_window_bits parameter"),
            ("; client_max_window_bits=8", true, ""),
            ("; client_max_window_bits=15", true, ""),
            (
                "; client_max_window_bits=15; client_max_window_bits=15",
                false,
                "Received duplicate permessage-deflate extension parameter client_max_window_bits",
            ),
            ("; client_max_window_bits=a", false, "Received invalid client_max_window_bits parameter"),
            ("; client_max_window_bits=09", false, "Received invalid client_max_window_bits parameter"),
            ("; client_max_window_bits=+9", false, "Received invalid client_max_window_bits parameter"),
            ("; client_max_window_bits=9a", false, "Received invalid client_max_window_bits parameter"),
            ("; client_max_window_bits", true, ""),
            ("; client_max_window_bits=7", false, "Received invalid client_max_window_bits parameter"),
            ("; client_max_window_bits=16", false, "Received invalid client_max_window_bits parameter"),
            (
                "; server_no_context_takeover; client_no_context_takeover; server_max_window_bits=12; client_max_window_bits=13",
                true,
                "",
            ),
            ("; hogefuga", false, "Received an unexpected permessage-deflate extension parameter"),
        ]
    }

    #[test]
    fn initialize() {
        for (query, expected, expected_failure_message) in initialize_cases() {
            let input = format!("permessage-deflate{query}");
            let extensions = parse_websocket_extensions(input.as_bytes());
            assert_eq!(extensions.len(), 1, "{query}");
            let extension = &extensions[0];

            let result = WebSocketDeflateParameters::from_extension(extension);
            match result {
                Ok(parameters) => {
                    assert!(expected, "{query}");
                    assert!(extension.equivalent(&parameters.as_extension()), "{query}");
                    assert_eq!("", expected_failure_message, "{query}");
                }
                Err(error) => {
                    assert!(!expected, "{query}");
                    assert_eq!(error.to_string(), expected_failure_message, "{query}");
                }
            }
        }
    }

    // (request query, response query, expected compatibility)
    const COMPATIBILITY_CASES: &[(&str, &str, bool)] = &[
        ("", "", true),
        // server_no_context_takeover
        ("", "; server_no_context_takeover", true),
        ("; server_no_context_takeover", "", false),
        (
            "; server_no_context_takeover",
            "; server_no_context_takeover",
            true,
        ),
        // client_no_context_takeover
        ("", "; client_no_context_takeover", true),
        ("; client_no_context_takeover", "", true),
        (
            "; client_no_context_takeover",
            "; client_no_context_takeover",
            true,
        ),
        // server_max_window_bits
        ("", "; server_max_window_bits=14", true),
        ("; server_max_window_bits=12", "", false),
        (
            "; server_max_window_bits=12",
            "; server_max_window_bits=12",
            true,
        ),
        (
            "; server_max_window_bits=12",
            "; server_max_window_bits=11",
            true,
        ),
        (
            "; server_max_window_bits=12",
            "; server_max_window_bits=13",
            false,
        ),
        // client_max_window_bits
        ("", "; client_max_window_bits=14", false),
        ("; client_max_window_bits", "", true),
        (
            "; client_max_window_bits",
            "; client_max_window_bits=15",
            true,
        ),
        ("; client_max_window_bits=12", "", true),
        (
            "; client_max_window_bits=12",
            "; client_max_window_bits=12",
            true,
        ),
        (
            "; client_max_window_bits=12",
            "; client_max_window_bits=11",
            true,
        ),
        (
            "; client_max_window_bits=12",
            "; client_max_window_bits=13",
            true,
        ),
    ];

    #[test]
    fn compatibility() {
        for (request_query, response_query, expected) in COMPATIBILITY_CASES {
            let request_input = format!("permessage-deflate{request_query}");
            let request_extensions = parse_websocket_extensions(request_input.as_bytes());
            assert_eq!(request_extensions.len(), 1);
            let request =
                WebSocketDeflateParameters::from_extension(&request_extensions[0]).unwrap();
            assert!(request.is_valid_as_request());

            let response_input = format!("permessage-deflate{response_query}");
            let response_extensions = parse_websocket_extensions(response_input.as_bytes());
            assert_eq!(response_extensions.len(), 1);
            let response =
                WebSocketDeflateParameters::from_extension(&response_extensions[0]).unwrap();
            assert!(response.is_valid_as_response().is_ok());

            assert_eq!(
                request.is_compatible_with(&response),
                *expected,
                "req = {request_query:?}, res = {response_query:?}"
            );
        }
    }

    #[test]
    fn wrong_extension_name_is_rejected() {
        let extension = WebSocketExtension::new("permessage-foo");
        assert_eq!(
            WebSocketDeflateParameters::from_extension(&extension),
            Err(DeflateParametersError::ExtensionNameMismatch)
        );
        assert_eq!(
            DeflateParametersError::ExtensionNameMismatch.to_string(),
            "extension name doesn't match"
        );
    }
}
