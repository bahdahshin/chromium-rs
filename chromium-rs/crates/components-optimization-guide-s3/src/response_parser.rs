// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/response_parser.{h,cc}`.

use chromium_proto::components::optimization_guide::proto::common_types::Any as ProtoAny;

/// `ResponseParsingError`: a reason why parsing a model response failed. The
/// values are kept as in C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ResponseParsingError {
    /// Response did not have the expected structure, or similar parsing errors.
    Failed = 1,
    /// Response potentially contained disallowed PII.
    RejectedPii = 2,
    /// The response configuration had an error that prevented parsing.
    InvalidConfiguration = 3,
}

/// `ResponseParser::Result`.
pub type ParseResult = Result<ProtoAny, ResponseParsingError>;

/// `ResponseParser::ResultCallback`.
pub type ResultCallback = Box<dyn FnOnce(ParseResult)>;

/// `ResponseParser`: a method for converting model responses to structured data.
///
/// The C++ constructor, destructor and the deleted copy operations are the
/// defaults of a Rust trait, so they are not written here.
pub trait ResponseParser {
    /// Parses redacted model output, returns parsed data via `result_callback`.
    ///
    /// The output is bytes, as the C++ `std::string` is.
    fn parse_async(&self, redacted_output: &[u8], result_callback: ResultCallback);

    /// Whether the parsing of an incomplete response is suppressed.
    fn suppress_parsing_incomplete_response(&self) -> bool;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// A parser that returns the output as the `proto::Any` value's bytes.
    struct EchoParser;

    impl ResponseParser for EchoParser {
        fn parse_async(&self, redacted_output: &[u8], result_callback: ResultCallback) {
            let any = ProtoAny {
                value: Some(redacted_output.to_vec()),
                ..ProtoAny::default()
            };
            result_callback(Ok(any));
        }

        fn suppress_parsing_incomplete_response(&self) -> bool {
            true
        }
    }

    #[test]
    fn parser_is_a_trait_object() {
        let parser: Box<dyn ResponseParser> = Box::new(EchoParser);
        let seen = Rc::new(RefCell::new(None));
        let seen_in_callback = seen.clone();
        parser.parse_async(
            b"abc",
            Box::new(move |result| {
                *seen_in_callback.borrow_mut() = Some(result);
            }),
        );
        let result = seen.borrow_mut().take();
        assert_eq!(
            result.and_then(Result::ok).and_then(|any| any.value),
            Some(b"abc".to_vec())
        );
        assert!(parser.suppress_parsing_incomplete_response());
    }

    #[test]
    fn error_values_are_kept() {
        assert_eq!(ResponseParsingError::Failed as i32, 1);
        assert_eq!(ResponseParsingError::RejectedPii as i32, 2);
        assert_eq!(ResponseParsingError::InvalidConfiguration as i32, 3);
    }
}
