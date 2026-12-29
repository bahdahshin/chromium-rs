// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/update_client/protocol_handler.{h,cc}`.

use components_update_client_s1::protocol_parser::ProtocolParser;
use components_update_client_s1::protocol_parser_json::ProtocolParserJson;

use crate::protocol_serializer_json::ProtocolSerializerJson;

/// `ProtocolHandlerFactory`. The parser and serializer types are associated
/// types, since C++ returns them as `unique_ptr` to abstract classes.
pub trait ProtocolHandlerFactory {
    type Parser;
    type Serializer;

    fn create_parser(&self) -> Self::Parser;
    fn create_serializer(&self) -> Self::Serializer;
}

/// `ProtocolHandlerFactoryJSON`. The serializer has the default protocol
/// switches, see `ProtocolSerializerJson::new`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProtocolHandlerFactoryJson;

impl ProtocolHandlerFactory for ProtocolHandlerFactoryJson {
    type Parser = ProtocolParser<ProtocolParserJson>;
    type Serializer = ProtocolSerializerJson;

    fn create_parser(&self) -> Self::Parser {
        ProtocolParser::new(ProtocolParserJson)
    }

    fn create_serializer(&self) -> Self::Serializer {
        ProtocolSerializerJson::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol_serializer::ProtocolSerializer;
    use components_update_client_s1::protocol_definition::protocol_request;

    #[test]
    fn json_factory_creates_json_serializer() {
        let serializer = ProtocolHandlerFactoryJson.create_serializer();
        let request = protocol_request::Request {
            session_id: "{session}".to_string(),
            ..Default::default()
        };
        assert!(serializer.serialize(&request).contains("\"request\""));
    }
}
