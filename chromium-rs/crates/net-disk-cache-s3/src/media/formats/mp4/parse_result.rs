// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/formats/mp4/parse_result.h`: the result of parsing an MP4
//! box, and the macro that returns early on a failure.

/// `ParseResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseResult {
    /// Parsing was successful.
    Ok,
    /// The data is invalid, usually unrecoverable.
    Error,
    /// More data is required to parse successfully.
    NeedMoreData,
}

/// `RETURN_IF_ERROR(expr)`: evaluates `expr`, a `ParseResult`, and returns it
/// from the enclosing function if it is not `Ok`. The C++ `DLOG(ERROR)` is not
/// ported.
#[macro_export]
macro_rules! mp4_return_if_error {
    ($expr:expr) => {
        let result: $crate::media::formats::mp4::parse_result::ParseResult = $expr;
        if result != $crate::media::formats::mp4::parse_result::ParseResult::Ok {
            return result;
        }
    };
}

#[cfg(test)]
mod tests {
    use super::ParseResult;

    fn step(result: ParseResult) -> ParseResult {
        mp4_return_if_error!(result);
        ParseResult::Ok
    }

    #[test]
    fn returns_the_first_failure() {
        assert_eq!(step(ParseResult::Ok), ParseResult::Ok);
        assert_eq!(step(ParseResult::Error), ParseResult::Error);
        assert_eq!(step(ParseResult::NeedMoreData), ParseResult::NeedMoreData);
    }
}
