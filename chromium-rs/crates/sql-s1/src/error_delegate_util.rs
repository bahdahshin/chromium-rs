// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sql/error_delegate_util.h` and `sql/error_delegate_util.cc`.

/// The parts of `base::FilePath` that [`get_corrupt_file_diagnostics_info`] uses.
/// `base::FilePath` is not ported, so the caller supplies it.
pub trait FilePath: Sized {
    /// `DirName()`: the path without its last component.
    fn dir_name(&self) -> Self;

    /// `BaseName()`: the last component of the path.
    fn base_name(&self) -> Self;

    /// `AsUTF8Unsafe()`: the bytes of the path. The C++ string may hold any bytes,
    /// so this is not checked as UTF-8.
    fn as_utf8_unsafe(&self) -> Vec<u8>;
}

/// `IsErrorCatastrophic`: whether SQLite's error code means that the database is
/// corrupted or unusable, so that recovery should run.
///
/// The C++ `NOTREACHED()` calls stop the program. This port panics in the same
/// cases:
///
/// # Panics
///
/// If `sqlite_error_code` is a code that SQLite uses only internally, that
/// Chrome's use should never produce, that is not an error, or that is not a
/// known SQLite result code.
pub fn is_error_catastrophic(sqlite_error_code: i32) -> bool {
    // SQLite result codes are documented at https://www.sqlite.org/rescode.html
    let primary_error_code = sqlite_error_code & 0xff;

    // Within each group, error codes are sorted by their numerical values. This
    // matches the order used by the SQLite documentation describing them.
    match primary_error_code {
        // Group of error codes that should never be returned by SQLite: INTERNAL,
        // EMPTY, FORMAT, NOTICE, WARNING and MOVED.
        2 | 16 | 24 | 27 | 28 | 29 => {
            panic!("SQLite returned result code marked for internal use: {sqlite_error_code}")
        }

        // Group of error codes that may only be returned by SQLite (given Chrome's
        // usage patterns) if a database is corrupted: ERROR, PERM, CORRUPT,
        // MISMATCH, NOLFS and NOTADB.
        1 | 3 | 11 | 20 | 22 | 26 => true,

        // Group of error codes that are not error codes: OK, ROW and DONE.
        0 | 100 | 101 => {
            panic!("Called with non-error result code {sqlite_error_code}")
        }

        // Group of error codes that should not be returned by SQLite given Chrome's
        // usage patterns: LOCKED, NOMEM, INTERRUPT, NOTFOUND, MISUSE, AUTH and
        // RANGE.
        6 | 7 | 9 | 12 | 21 | 23 | 25 => {
            panic!("SQLite returned error code that should not be returned: {sqlite_error_code}")
        }

        // Group of error codes that may be returned by SQLite given Chrome's usage
        // patterns, even without database corruption: ABORT, BUSY, READONLY, IOERR,
        // FULL, CANTOPEN, PROTOCOL, SCHEMA, TOOBIG and CONSTRAINT.
        4 | 5 | 8 | 10 | 13 | 14 | 15 | 17 | 18 | 19 => false,

        _ => panic!("SQLite returned unknown result code: {sqlite_error_code}"),
    }
}

/// `GetCorruptFileDiagnosticsInfo`: a line that names the parent directory and
/// the file name of `corrupted_file_path`, for crash reports. The result is
/// `"Corrupted file: <dir>/<file>\n"`, with the bytes of the names as they are.
pub fn get_corrupt_file_diagnostics_info<P: FilePath>(corrupted_file_path: &P) -> Vec<u8> {
    let mut corrupted_file_info = b"Corrupted file: ".to_vec();
    corrupted_file_info.extend(corrupted_file_path.dir_name().base_name().as_utf8_unsafe());
    corrupted_file_info.push(b'/');
    corrupted_file_info.extend(corrupted_file_path.base_name().as_utf8_unsafe());
    corrupted_file_info.push(b'\n');
    corrupted_file_info
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sqlite_result_code_values::SqliteResultCode;

    /// A path made of text for each component, for the tests.
    #[derive(Clone, Debug, PartialEq)]
    struct TestPath(Vec<String>);

    impl FilePath for TestPath {
        fn dir_name(&self) -> Self {
            let mut parts = self.0.clone();
            parts.pop();
            TestPath(parts)
        }

        fn base_name(&self) -> Self {
            TestPath(self.0.last().cloned().into_iter().collect())
        }

        fn as_utf8_unsafe(&self) -> Vec<u8> {
            self.0.join("/").into_bytes()
        }
    }

    #[test]
    fn catastrophic_codes() {
        for code in [
            SqliteResultCode::ERROR.0,
            SqliteResultCode::PERMISSION.0,
            SqliteResultCode::CORRUPT.0,
            SqliteResultCode::TYPE_MISMATCH.0,
            SqliteResultCode::NO_LARGE_FILE_SUPPORT.0,
            SqliteResultCode::NOT_A_DATABASE.0,
        ] {
            assert!(is_error_catastrophic(code), "code {code}");
        }
    }

    #[test]
    fn catastrophic_extended_codes_use_the_primary_code() {
        // CORRUPT_INDEX and NOTADB extended codes keep their primary code.
        assert!(is_error_catastrophic(SqliteResultCode::CORRUPT_INDEX.0));
        assert!(is_error_catastrophic(SqliteResultCode::CORRUPT_SEQUENCE.0));
    }

    #[test]
    fn non_catastrophic_codes() {
        for code in [
            SqliteResultCode::ABORT.0,
            SqliteResultCode::BUSY.0,
            SqliteResultCode::READ_ONLY.0,
            SqliteResultCode::IO.0,
            SqliteResultCode::FULL_DISK.0,
            SqliteResultCode::CANT_OPEN.0,
            SqliteResultCode::LOCKING_PROTOCOL.0,
            SqliteResultCode::SCHEMA_CHANGED.0,
            SqliteResultCode::TOO_BIG.0,
            SqliteResultCode::CONSTRAINT.0,
        ] {
            assert!(!is_error_catastrophic(code), "code {code}");
        }
    }

    #[test]
    #[should_panic(expected = "SQLite returned result code marked for internal use: 2")]
    fn internal_code_panics() {
        is_error_catastrophic(SqliteResultCode::INTERNAL.0);
    }

    #[test]
    #[should_panic(expected = "Called with non-error result code 0")]
    fn ok_code_panics() {
        is_error_catastrophic(SqliteResultCode::OK.0);
    }

    #[test]
    #[should_panic(expected = "SQLite returned error code that should not be returned: 12")]
    fn not_found_code_panics() {
        is_error_catastrophic(SqliteResultCode::NOT_FOUND.0);
    }

    #[test]
    #[should_panic(expected = "SQLite returned unknown result code: 30")]
    fn unknown_code_panics() {
        is_error_catastrophic(30);
    }

    #[test]
    fn corrupt_file_diagnostics_info() {
        let path = TestPath(vec![
            "profile".to_owned(),
            "Databases".to_owned(),
            "db.sqlite".to_owned(),
        ]);
        assert_eq!(
            get_corrupt_file_diagnostics_info(&path),
            b"Corrupted file: Databases/db.sqlite\n".to_vec()
        );
    }

    /// A path whose components are arbitrary bytes.
    #[derive(Clone, Debug, PartialEq)]
    struct RawPath(Vec<Vec<u8>>);

    impl FilePath for RawPath {
        fn dir_name(&self) -> Self {
            let mut parts = self.0.clone();
            parts.pop();
            RawPath(parts)
        }

        fn base_name(&self) -> Self {
            RawPath(self.0.last().cloned().into_iter().collect())
        }

        fn as_utf8_unsafe(&self) -> Vec<u8> {
            self.0.concat()
        }
    }

    #[test]
    fn corrupt_file_diagnostics_info_keeps_non_utf8_bytes() {
        let path = RawPath(vec![vec![0xff, b'a'], vec![0xfe]]);
        let mut expected = b"Corrupted file: ".to_vec();
        expected.extend_from_slice(&[0xff, b'a', b'/', 0xfe, b'\n']);
        assert_eq!(get_corrupt_file_diagnostics_info(&path), expected);
    }
}
