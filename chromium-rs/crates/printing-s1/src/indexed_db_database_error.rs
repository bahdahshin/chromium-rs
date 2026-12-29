// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/indexed_db/indexed_db_database_error.h` and `.cc`.

use chromium_mojom::third_party::blink::public::mojom::indexeddb::indexeddb::IDBException;

/// `content::indexed_db::DatabaseError`: an IndexedDB error code and message.
///
/// The message is UTF-16, as the C++ `std::u16string`, so it may hold unpaired
/// surrogates. The default is no error and an empty message.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DatabaseError {
    code: IDBException,
    message: Vec<u16>,
}

impl DatabaseError {
    /// `DatabaseError(code)`: an error with no message.
    pub fn from_code(code: IDBException) -> Self {
        Self {
            code,
            message: Vec::new(),
        }
    }

    /// `DatabaseError(code, const std::string& message)`. The message is UTF-8,
    /// and invalid bytes are replaced by U+FFFD, as `base::UTF8ToUTF16` does.
    pub fn from_utf8(code: IDBException, message: &[u8]) -> Self {
        Self {
            code,
            message: String::from_utf8_lossy(message).encode_utf16().collect(),
        }
    }

    /// `DatabaseError(code, const std::u16string& message)`.
    pub fn from_utf16(code: IDBException, message: Vec<u16>) -> Self {
        Self { code, message }
    }

    pub fn code(&self) -> IDBException {
        self.code
    }

    pub fn message(&self) -> &[u16] {
        &self.message
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_no_error() {
        let error = DatabaseError::default();
        assert_eq!(error.code(), IDBException::kNoError);
        assert!(error.message().is_empty());
    }

    #[test]
    fn messages() {
        let error = DatabaseError::from_code(IDBException::kDataError);
        assert_eq!(error.code(), IDBException::kDataError);
        assert!(error.message().is_empty());

        let error = DatabaseError::from_utf8(IDBException::kQuotaError, "a\u{e9}".as_bytes());
        let expected: Vec<u16> = "a\u{e9}".encode_utf16().collect();
        assert_eq!(error.message(), expected.as_slice());

        let error = DatabaseError::from_utf8(IDBException::kQuotaError, b"a\xFF");
        let expected: Vec<u16> = vec![u16::from(b'a'), 0xFFFD];
        assert_eq!(error.message(), expected.as_slice());

        let error = DatabaseError::from_utf16(IDBException::kAbortError, vec![0xD800]);
        assert_eq!(error.code(), IDBException::kAbortError);
        assert_eq!(error.message(), &[0xD800]);
    }
}
