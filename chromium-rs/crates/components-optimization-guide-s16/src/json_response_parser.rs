// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/json_response_parser.{h,cc}`.
//!
//! `ConvertToAnyWrappedProto` is declared in `on_device_model_execution_proto_descriptors.h`,
//! and its implementation file is not in the source tree. It is taken here as
//! the [`AnyWrappedProtoConverter`] trait. The C++ `ExtractProto` and
//! `ParseAsync` are ported in full around it.

use chromium_base::value::Value;
use chromium_proto::components::optimization_guide::proto::common_types::Any as ProtoAny;

use components_optimization_guide_s3::response_parser::{
    ParseResult, ResponseParser, ResponseParsingError, ResultCallback,
};

/// `ConvertToAnyWrappedProto(const base::Value&, const std::string& type_name)`:
/// returns the `proto::Any` for a JSON value, or `None` when the value does
/// not match the proto type.
pub trait AnyWrappedProtoConverter {
    fn convert_to_any_wrapped_proto(&self, object: &Value, type_name: &str) -> Option<ProtoAny>;
}

/// `ExtractProto` of the C++ anonymous namespace.
///
/// `parse_result` is `None` when the JSON did not parse.
fn extract_proto<C: AnyWrappedProtoConverter + ?Sized>(
    converter: &C,
    type_name: &str,
    parse_result: Option<&Value>,
) -> ParseResult {
    let Some(value) = parse_result else {
        return Err(ResponseParsingError::Failed);
    };
    converter
        .convert_to_any_wrapped_proto(value, type_name)
        .ok_or(ResponseParsingError::Failed)
}

/// `JsonResponseParser`: a `ResponseParser` that parses the JSON output of
/// the model and wraps it in a `proto::Any` of the given type.
pub struct JsonResponseParser<C: AnyWrappedProtoConverter> {
    proto_type: String,
    converter: C,
}

impl<C: AnyWrappedProtoConverter> JsonResponseParser<C> {
    /// `JsonResponseParser(std::string_view proto_type)`.
    pub fn new(proto_type: &str, converter: C) -> Self {
        Self {
            proto_type: proto_type.to_owned(),
            converter,
        }
    }
}

impl<C: AnyWrappedProtoConverter> ResponseParser for JsonResponseParser<C> {
    /// `ParseAsync`. The C++ `JSONReader::Read(..., JSON_PARSE_RFC)` rejects
    /// bytes that are not UTF-8, so such output is a parse failure here too.
    fn parse_async(&self, redacted_output: &[u8], result_callback: ResultCallback) {
        let parsed = std::str::from_utf8(redacted_output)
            .ok()
            .and_then(Value::from_json);
        result_callback(extract_proto(
            &self.converter,
            &self.proto_type,
            parsed.as_ref(),
        ));
    }

    /// `SuppressParsingIncompleteResponse`: the JSON parser can only parse
    /// complete responses.
    fn suppress_parsing_incomplete_response(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::components::optimization_guide::proto::features::compose::ComposeResponse;
    use chromium_proto::wire::Message;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// Stand-in for `ConvertToAnyWrappedProto` with `ComposeResponse` as the
    /// only known type: it reads `output` as a string.
    struct ComposeConverter;

    impl AnyWrappedProtoConverter for ComposeConverter {
        fn convert_to_any_wrapped_proto(
            &self,
            object: &Value,
            type_name: &str,
        ) -> Option<ProtoAny> {
            if type_name != "optimization_guide.proto.ComposeResponse" {
                return None;
            }
            let output = object.as_dict()?.get("output")?.as_str()?.to_owned();
            let response = ComposeResponse {
                output,
                unknown_fields: Vec::new(),
            };
            Some(ProtoAny {
                type_url: Some(format!("type.googleapis.com/{type_name}")),
                value: Some(response.encode()),
                unknown_fields: Vec::new(),
            })
        }
    }

    fn parse_with(parser: &JsonResponseParser<ComposeConverter>, text: &[u8]) -> ParseResult {
        let slot: Rc<RefCell<Option<ParseResult>>> = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&slot);
        parser.parse_async(
            text,
            Box::new(move |result| {
                *sink.borrow_mut() = Some(result);
            }),
        );
        let result = slot.borrow_mut().take();
        result.expect("the callback runs synchronously")
    }

    #[test]
    fn parses_compose_output() {
        let parser =
            JsonResponseParser::new("optimization_guide.proto.ComposeResponse", ComposeConverter);
        let response = parse_with(
            &parser,
            br#"{
        "output": "my output text"
      }"#,
        )
        .expect("parses");
        assert_eq!(
            response.type_url.as_deref(),
            Some("type.googleapis.com/optimization_guide.proto.ComposeResponse")
        );
        let resp =
            ComposeResponse::decode(response.value.as_deref().unwrap_or(&[])).expect("decodes");
        assert_eq!(resp.output, "my output text");
    }

    #[test]
    fn invalid_json_fails() {
        let parser =
            JsonResponseParser::new("optimization_guide.proto.ComposeResponse", ComposeConverter);
        assert_eq!(
            parse_with(&parser, b"{\"output\": "),
            Err(ResponseParsingError::Failed)
        );
    }

    #[test]
    fn invalid_utf8_fails() {
        let parser =
            JsonResponseParser::new("optimization_guide.proto.ComposeResponse", ComposeConverter);
        assert_eq!(
            parse_with(&parser, b"{\"output\": \"\xff\"}"),
            Err(ResponseParsingError::Failed)
        );
    }

    #[test]
    fn unknown_type_fails() {
        let parser = JsonResponseParser::new("optimization_guide.proto.Unknown", ComposeConverter);
        assert_eq!(
            parse_with(&parser, br#"{"output": "x"}"#),
            Err(ResponseParsingError::Failed)
        );
    }

    #[test]
    fn suppresses_incomplete_responses() {
        let parser = JsonResponseParser::new("t", ComposeConverter);
        assert!(parser.suppress_parsing_incomplete_response());
    }
}
