// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/platform/bindings/exception_code.h`.

/// `blink::ExceptionCode`: the number of an exception in the C++ bindings.
pub type ExceptionCode = i32;

/// `blink::DOMExceptionCode`: the DOMException names, with their legacy codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum DOMExceptionCode {
    NoError = 0,
    IndexSizeError = 1,
    HierarchyRequestError = 3,
    WrongDocumentError = 4,
    InvalidCharacterError = 5,
    NoModificationAllowedError = 7,
    NotFoundError = 8,
    NotSupportedError = 9,
    InUseAttributeError = 10,
    InvalidStateError = 11,
    SyntaxError = 12,
    InvalidModificationError = 13,
    NamespaceError = 14,
    InvalidAccessError = 15,
    TypeMismatchError = 17,
    SecurityError = 18,
    NetworkError = 19,
    AbortError = 20,
    URLMismatchError = 21,
    QuotaExceededError = 22,
    TimeoutError = 23,
    InvalidNodeTypeError = 24,
    DataCloneError = 25,
    EncodingError = 26,
    NotReadableError = 27,
    UnknownError = 28,
    ConstraintError = 29,
    DataError = 30,
    TransactionInactiveError = 31,
    ReadOnlyError = 32,
    VersionError = 33,
    OperationError = 34,
    NotAllowedError = 35,
    OptOutError = 36,
    PathExistsError = 37,
    PermissionDeniedError = 38,
    BreakError = 39,
    BufferOverrunError = 40,
    FramingError = 41,
    ParityError = 42,
    WebTransportError = 43,
    SmartCardError = 44,
    GPUPipelineError = 45,
    OverconstrainedError = 46,
    IdentityCredentialError = 47,
    WebSocketError = 48,
    ToolExecutionError = 49,
    NumOfCodes = 50,
}

impl DOMExceptionCode {
    /// `kLegacyErrorCodeMin`: the first legacy code. Same as `IndexSizeError`.
    pub const LEGACY_ERROR_CODE_MIN: ExceptionCode = 1;
    /// `kLegacyErrorCodeMax`: the last legacy code. Same as `DataCloneError`.
    pub const LEGACY_ERROR_CODE_MAX: ExceptionCode = 25;
}

/// `blink::ESErrorType`: the ECMAScript error objects.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ESErrorType {
    Error = 1000,
    RangeError = 1001,
    ReferenceError = 1002,
    SyntaxError = 1003,
    TypeError = 1004,
    WasmCompileError = 1005,
    WasmLinkError = 1006,
    WasmRuntimeError = 1007,
}

/// `blink::InternalExceptionType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum InternalExceptionType {
    RethrownException = 2000,
}

/// `IsDOMExceptionCode`: whether the code is one of the DOMException codes.
pub const fn is_dom_exception_code(exception_code: ExceptionCode) -> bool {
    1 <= exception_code && exception_code < DOMExceptionCode::NumOfCodes as ExceptionCode
}

/// `ToExceptionCode` for each enum that has an exception code.
pub trait ToExceptionCode {
    /// The exception code of this value.
    fn to_exception_code(self) -> ExceptionCode;
}

impl ToExceptionCode for DOMExceptionCode {
    fn to_exception_code(self) -> ExceptionCode {
        self as ExceptionCode
    }
}

impl ToExceptionCode for ESErrorType {
    fn to_exception_code(self) -> ExceptionCode {
        self as ExceptionCode
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dom_exception_codes_are_in_range() {
        assert!(!is_dom_exception_code(0));
        assert!(is_dom_exception_code(1));
        assert!(is_dom_exception_code(
            DOMExceptionCode::ToolExecutionError as ExceptionCode
        ));
        assert!(!is_dom_exception_code(
            DOMExceptionCode::NumOfCodes as ExceptionCode
        ));
        assert!(!is_dom_exception_code(-1));
        assert!(!is_dom_exception_code(1000));
    }

    #[test]
    fn numbers_match_the_cpp() {
        assert_eq!(
            DOMExceptionCode::LEGACY_ERROR_CODE_MIN,
            DOMExceptionCode::IndexSizeError as ExceptionCode
        );
        assert_eq!(
            DOMExceptionCode::LEGACY_ERROR_CODE_MAX,
            DOMExceptionCode::DataCloneError as ExceptionCode
        );
        assert_eq!(DOMExceptionCode::EncodingError as ExceptionCode, 26);
        assert_eq!(DOMExceptionCode::NumOfCodes as ExceptionCode, 50);
        assert_eq!(ESErrorType::Error.to_exception_code(), 1000);
        assert_eq!(ESErrorType::WasmRuntimeError.to_exception_code(), 1007);
        assert_eq!(
            InternalExceptionType::RethrownException as ExceptionCode,
            2000
        );
        assert_eq!(DOMExceptionCode::NotFoundError.to_exception_code(), 8);
    }
}
