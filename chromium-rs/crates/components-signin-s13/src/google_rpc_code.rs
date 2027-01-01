// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `private_ai::ParseGoogleRpcCode`, from
//! `components/private_ai/proto_utils/google_rpc_code.{h,cc}`.
//!
//! `rpc::GoogleRpcCode` is the enum of `components/private_ai/proto/google_rpc_code.proto`.
//! No crate has its generated code, so the enum is written here with the
//! entries of that file, in the same order and with the same values.

/// `rpc::GoogleRpcCode`, the canonical Google RPC status codes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum GoogleRpcCode {
    Ok = 0,
    Cancelled = 1,
    #[default]
    Unknown = 2,
    InvalidArgument = 3,
    DeadlineExceeded = 4,
    NotFound = 5,
    AlreadyExists = 6,
    PermissionDenied = 7,
    ResourceExhausted = 8,
    FailedPrecondition = 9,
    Aborted = 10,
    OutOfRange = 11,
    Unimplemented = 12,
    Internal = 13,
    Unavailable = 14,
    DataLoss = 15,
    Unauthenticated = 16,
}

/// The names of the entries, as in the `.proto` file.
const NAMES: [(&[u8], GoogleRpcCode); 17] = [
    (b"OK", GoogleRpcCode::Ok),
    (b"CANCELLED", GoogleRpcCode::Cancelled),
    (b"UNKNOWN", GoogleRpcCode::Unknown),
    (b"INVALID_ARGUMENT", GoogleRpcCode::InvalidArgument),
    (b"DEADLINE_EXCEEDED", GoogleRpcCode::DeadlineExceeded),
    (b"NOT_FOUND", GoogleRpcCode::NotFound),
    (b"ALREADY_EXISTS", GoogleRpcCode::AlreadyExists),
    (b"PERMISSION_DENIED", GoogleRpcCode::PermissionDenied),
    (b"RESOURCE_EXHAUSTED", GoogleRpcCode::ResourceExhausted),
    (b"FAILED_PRECONDITION", GoogleRpcCode::FailedPrecondition),
    (b"ABORTED", GoogleRpcCode::Aborted),
    (b"OUT_OF_RANGE", GoogleRpcCode::OutOfRange),
    (b"UNIMPLEMENTED", GoogleRpcCode::Unimplemented),
    (b"INTERNAL", GoogleRpcCode::Internal),
    (b"UNAVAILABLE", GoogleRpcCode::Unavailable),
    (b"DATA_LOSS", GoogleRpcCode::DataLoss),
    (b"UNAUTHENTICATED", GoogleRpcCode::Unauthenticated),
];

/// `rpc::GoogleRpcCode_Parse`: the entry whose name is exactly `name`.
fn google_rpc_code_parse(name: &[u8]) -> Option<GoogleRpcCode> {
    NAMES
        .iter()
        .find(|(entry_name, _)| *entry_name == name)
        .map(|(_, code)| *code)
}

/// `kGenericErrorPrefix`.
pub const GENERIC_ERROR_PREFIX: &[u8] = b"generic::";

/// The position of the first occurrence of `needle` in `haystack`, from
/// `start` on.
fn find_from(haystack: &[u8], needle: &[u8], start: usize) -> Option<usize> {
    if start > haystack.len() {
        return None;
    }
    haystack[start..]
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|offset| start + offset)
}

/// `private_ai::ParseGoogleRpcCode`. The reason is bytes, since it comes from
/// the server, and it is not required to be UTF-8.
///
/// The expected format is a string containing `generic::<code>`, with an
/// optional `:<message>`. For example
/// `[ORIGINAL ERROR] generic::unavailable: Fail to do something`. The code is
/// taken, in upper case, and looked up by name. Anything else is
/// [`GoogleRpcCode::Unknown`].
pub fn parse_google_rpc_code(reason: &[u8]) -> GoogleRpcCode {
    let Some(generic_start) = find_from(reason, GENERIC_ERROR_PREFIX, 0) else {
        return GoogleRpcCode::Unknown;
    };
    let code_start = generic_start + GENERIC_ERROR_PREFIX.len();
    let code_bytes = match reason[code_start..].iter().position(|&b| b == b':') {
        Some(colon) => &reason[code_start..code_start + colon],
        None => &reason[code_start..],
    };
    let code_upper = code_bytes.to_ascii_uppercase();
    google_rpc_code_parse(&code_upper).unwrap_or(GoogleRpcCode::Unknown)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(reason: &str) -> GoogleRpcCode {
        parse_google_rpc_code(reason.as_bytes())
    }

    #[test]
    fn valid_status_code() {
        let reason = "[ORIGINAL ERROR] generic::unavailable: Fail to do something";
        assert_eq!(parse(reason), GoogleRpcCode::Unavailable);
    }

    #[test]
    fn no_generic_prefix() {
        let reason = "[UNKNOWN] unauthenticated: request unauthorized";
        assert_eq!(parse(reason), GoogleRpcCode::Unknown);
    }

    #[test]
    fn no_colon() {
        let reason = "[UNKNOWN] generic::unauthenticated request unauthorized";
        assert_eq!(parse(reason), GoogleRpcCode::Unknown);
    }

    #[test]
    fn invalid_code() {
        let reason = "[UNKNOWN] generic::invalid_code: request unauthorized";
        assert_eq!(parse(reason), GoogleRpcCode::Unknown);
    }

    #[test]
    fn empty_reason() {
        assert_eq!(parse(""), GoogleRpcCode::Unknown);
    }

    #[test]
    fn only_prefix() {
        assert_eq!(parse("generic::"), GoogleRpcCode::Unknown);
    }

    #[test]
    fn code_without_prefix() {
        assert_eq!(parse("generic::OK: success"), GoogleRpcCode::Ok);
    }

    #[test]
    fn utf8_string() {
        // The ASCII error code is extracted from a UTF-8 string.
        let reason = "エラー generic::unavailable: ネットワークに接続できません";
        assert_eq!(parse(reason), GoogleRpcCode::Unavailable);
    }

    #[test]
    fn bytes_that_are_not_utf8() {
        // The reason is bytes. Bytes that are not UTF-8 around the code do not
        // change it.
        let mut reason = vec![0xff, 0xfe, b' '];
        reason.extend_from_slice(b"generic::internal:");
        reason.push(0xc3);
        assert_eq!(parse_google_rpc_code(&reason), GoogleRpcCode::Internal);
    }

    #[test]
    fn code_is_matched_in_upper_case() {
        assert_eq!(parse("generic::Data_Loss: x"), GoogleRpcCode::DataLoss);
        assert_eq!(parse("generic::not_found"), GoogleRpcCode::NotFound);
    }

    #[test]
    fn all_names_map_to_their_values() {
        assert_eq!(NAMES.len(), 17);
        for (index, (name, code)) in NAMES.iter().enumerate() {
            assert_eq!(*code as i32, index as i32);
            assert_eq!(google_rpc_code_parse(name), Some(*code));
        }
        assert_eq!(google_rpc_code_parse(b"ok"), None);
    }
}
